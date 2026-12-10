// SPDX-License-Identifier: AGPL-3.0-or-later

//! A surfaceless OpenGL context through EGL, on the GPU wgpu's Vulkan device is on.

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::ptr;
use std::sync::{LazyLock, Mutex};

use crate::platform::vulkan;

const EGL_NONE: c_int = 0x3038;
const EGL_EXTENSIONS: c_int = 0x3055;
const EGL_SURFACE_TYPE: c_int = 0x3033;
const EGL_RENDERABLE_TYPE: c_int = 0x3040;
const EGL_OPENGL_BIT: c_int = 0x0008;
const EGL_OPENGL_API: c_uint = 0x30A2;
const EGL_PLATFORM_DEVICE_EXT: c_uint = 0x313F;
const EGL_PLATFORM_SURFACELESS_MESA: c_uint = 0x31DD;
const EGL_DRM_RENDER_NODE_FILE_EXT: c_int = 0x3377;
const EGL_DEVICE_EXT: c_int = 0x322C;

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetPlatformDisplay(platform: c_uint, native: *mut c_void, attribs: *const isize) -> *mut c_void;
    fn eglInitialize(display: *mut c_void, major: *mut c_int, minor: *mut c_int) -> c_uint;
    fn eglBindAPI(api: c_uint) -> c_uint;
    fn eglQueryString(display: *mut c_void, name: c_int) -> *const c_char;
    fn eglChooseConfig(
        display: *mut c_void,
        attribs: *const c_int,
        configs: *mut *mut c_void,
        size: c_int,
        count: *mut c_int,
    ) -> c_uint;
    fn eglCreateContext(
        display: *mut c_void,
        config: *mut c_void,
        share: *mut c_void,
        attribs: *const c_int,
    ) -> *mut c_void;
    fn eglMakeCurrent(display: *mut c_void, draw: *mut c_void, read: *mut c_void, context: *mut c_void) -> c_uint;
    fn eglDestroyContext(display: *mut c_void, context: *mut c_void) -> c_uint;
    fn eglTerminate(display: *mut c_void) -> c_uint;
    fn eglGetProcAddress(name: *const c_char) -> *mut c_void;
}

type QueryDevices = unsafe extern "C" fn(c_int, *mut *mut c_void, *mut c_int) -> c_uint;
type QueryDeviceString = unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char;
type QueryDisplay = unsafe extern "C" fn(*mut c_void, c_int, *mut isize) -> c_uint;

fn render_node(string: QueryDeviceString, device: *mut c_void) -> Option<String> {
    let node = unsafe { string(device, EGL_DRM_RENDER_NODE_FILE_EXT) };
    (!node.is_null()).then(|| unsafe { CStr::from_ptr(node) }.to_string_lossy().into_owned())
}

static DISPLAYS: LazyLock<Mutex<HashMap<usize, usize>>> = LazyLock::new(Mutex::default);

struct Display(*mut c_void);

impl Display {
    fn open(platform: c_uint, native: *mut c_void) -> Option<Self> {
        let raw = unsafe { eglGetPlatformDisplay(platform, native, ptr::null()) };
        if raw.is_null() {
            return None;
        }
        let mut displays = DISPLAYS.lock().unwrap();
        let users = displays.entry(raw as usize).or_default();
        if *users == 0 && unsafe { eglInitialize(raw, ptr::null_mut(), ptr::null_mut()) } != 1 {
            displays.remove(&(raw as usize));
            return None;
        }
        *users += 1;
        Some(Self(raw))
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let mut displays = DISPLAYS.lock().unwrap();
        let users = displays.get_mut(&(self.0 as usize)).unwrap();
        *users -= 1;
        if *users == 0 {
            displays.remove(&(self.0 as usize));
            unsafe { eglTerminate(self.0) };
        }
    }
}

/// A surfaceless OpenGL context, current on the thread that made it.
pub struct Egl {
    display: Display,
    context: *mut c_void,
    render_node: Option<String>,
    /// The render node, open for VA-API to decode on the same GPU.
    node: Option<File>,
}

impl vulkan::Context for Egl {
    fn open(uuid: &[u8; 16]) -> Result<Self, String> {
        let client = unsafe { eglQueryString(ptr::null_mut(), EGL_EXTENSIONS) };
        let client = if client.is_null() { "" } else { unsafe { CStr::from_ptr(client) }.to_str().unwrap_or("") };
        let has = |name: &str| client.split(' ').any(|extension| extension == name);

        // Mesa's surfaceless display supports VA-API image imports. Device displays also work
        // on drivers without that platform, including NVIDIA's.
        let mut candidates = Vec::new();
        if has("EGL_MESA_platform_surfaceless") {
            candidates.push((EGL_PLATFORM_SURFACELESS_MESA, ptr::null_mut(), None));
        }
        let string: Option<QueryDeviceString> = proc(c"eglQueryDeviceStringEXT");
        if has("EGL_EXT_device_enumeration") && has("EGL_EXT_platform_device") {
            let query: Option<QueryDevices> = proc(c"eglQueryDevicesEXT");
            if let (Some(query), Some(string)) = (query, string) {
                let mut devices = [ptr::null_mut(); 16];
                let mut count = 0;
                unsafe { query(devices.len() as c_int, devices.as_mut_ptr(), &mut count) };
                for &device in &devices[..count.clamp(0, 16) as usize] {
                    candidates.push((EGL_PLATFORM_DEVICE_EXT, device, render_node(string, device)));
                }
            }
        }

        for (platform, native, node) in candidates {
            let Some(mut egl) = (unsafe { Self::open(platform, native) }) else {
                tracing::debug!("no OpenGL context on EGL device {node:?}");
                continue;
            };
            egl.render_node = node.or_else(|| egl.device().and_then(|device| render_node(string?, device)));
            match vulkan::device_uuid(&|name| egl.proc(name)) {
                Some(found) if found == *uuid => {
                    egl.node = egl
                        .render_node
                        .as_deref()
                        .and_then(|path| File::options().read(true).write(true).open(path).ok());
                    return Ok(egl);
                },
                found => tracing::debug!("EGL device {:?} is {found:02x?}, not {uuid:02x?}", egl.render_node),
            }
        }
        Err("no OpenGL on the GPU the window is drawn with".into())
    }

    fn proc(&self, name: &CStr) -> *mut c_void {
        unsafe { eglGetProcAddress(name.as_ptr()) }
    }

    fn render_node(&self) -> Option<c_int> {
        self.node.as_ref().map(AsRawFd::as_raw_fd)
    }
}

impl Egl {
    unsafe fn open(platform: c_uint, native: *mut c_void) -> Option<Self> {
        unsafe {
            let display = Display::open(platform, native)?;
            if eglBindAPI(EGL_OPENGL_API) != 1 {
                return None;
            }
            // Any surface type: there's no window here, which is what EGL picks otherwise.
            let attribs = [EGL_SURFACE_TYPE, 0, EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT, EGL_NONE];
            let (mut config, mut count) = (ptr::null_mut(), 0);
            eglChooseConfig(display.0, attribs.as_ptr(), &mut config, 1, &mut count);
            let context = if count == 1 {
                eglCreateContext(display.0, config, ptr::null_mut(), [EGL_NONE].as_ptr())
            } else {
                ptr::null_mut()
            };
            if context.is_null() || eglMakeCurrent(display.0, ptr::null_mut(), ptr::null_mut(), context) != 1 {
                if !context.is_null() {
                    eglDestroyContext(display.0, context);
                }
                return None;
            }
            Some(Egl { display, context, render_node: None, node: None })
        }
    }

    fn device(&self) -> Option<*mut c_void> {
        let query: QueryDisplay = proc(c"eglQueryDisplayAttribEXT")?;
        let mut device = 0isize;
        (unsafe { query(self.display.0, EGL_DEVICE_EXT, &mut device) } == 1 && device != 0)
            .then_some(device as *mut c_void)
    }
}

impl Drop for Egl {
    fn drop(&mut self) {
        unsafe {
            eglMakeCurrent(self.display.0, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            eglDestroyContext(self.display.0, self.context);
        }
    }
}

fn proc<T>(name: &CStr) -> Option<T> {
    let address = unsafe { eglGetProcAddress(name.as_ptr()) };
    (!address.is_null()).then(|| unsafe { std::mem::transmute_copy(&address) })
}
