// SPDX-License-Identifier: AGPL-3.0-or-later

//! An OpenGL context through WGL, on a hidden window of its own, checked to be on the GPU wgpu's
//! Vulkan device is on.

use std::ffi::{CStr, c_void};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetDC, HDC, ReleaseDC};
use windows::Win32::Graphics::OpenGL::{
    ChoosePixelFormat, HGLRC, PFD_DOUBLEBUFFER, PFD_DRAW_TO_WINDOW, PFD_MAIN_PLANE, PFD_SUPPORT_OPENGL, PFD_TYPE_RGBA,
    PIXELFORMATDESCRIPTOR, SetPixelFormat, wglCreateContext, wglDeleteContext, wglGetProcAddress, wglMakeCurrent,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_OWNDC, CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WINDOW_EX_STYLE, WNDCLASSW,
    WS_OVERLAPPEDWINDOW,
};
use windows::core::{PCSTR, w};

use crate::platform::vulkan;

pub struct Wgl {
    window: HWND,
    dc: HDC,
    context: HGLRC,
    opengl32: windows::Win32::Foundation::HMODULE,
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, message, w, l) }
}

impl vulkan::Context for Wgl {
    fn open(uuid: &[u8; 16]) -> Result<Self, String> {
        let class = w!("tinystream-gl");
        let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let description = WNDCLASSW {
            style: CS_OWNDC,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Registering again fails harmlessly once the class exists.
        unsafe { RegisterClassW(&description) };
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                w!("tinystream video"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }
        .map_err(|e| format!("can't make a window for OpenGL: {e}"))?;

        let dc = unsafe { GetDC(Some(window)) };
        let format = PIXELFORMATDESCRIPTOR {
            nSize: size_of::<PIXELFORMATDESCRIPTOR>() as u16,
            nVersion: 1,
            dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
            iPixelType: PFD_TYPE_RGBA,
            cColorBits: 32,
            cAlphaBits: 8,
            iLayerType: PFD_MAIN_PLANE.0 as u8,
            ..Default::default()
        };
        let close = |error: String| {
            unsafe {
                ReleaseDC(Some(window), dc);
                let _ = DestroyWindow(window);
            }
            Err(error)
        };
        let chosen = unsafe { ChoosePixelFormat(dc, &format) };
        if chosen == 0 || unsafe { SetPixelFormat(dc, chosen, &format) }.is_err() {
            return close("OpenGL has no pixel format for its window".into());
        }
        let context = match unsafe { wglCreateContext(dc) } {
            Ok(context) => context,
            Err(error) => return close(format!("can't open OpenGL: {error}")),
        };
        if let Err(error) = unsafe { wglMakeCurrent(dc, context) } {
            unsafe {
                let _ = wglDeleteContext(context);
            }
            return close(format!("can't use OpenGL: {error}"));
        }
        let opengl32 = unsafe { GetModuleHandleW(w!("opengl32.dll")) }.unwrap_or_default();
        let wgl = Wgl { window, dc, context, opengl32 };

        match vulkan::device_uuid(&|name| wgl.proc(name)) {
            Some(found) if found == *uuid => Ok(wgl),
            found => {
                tracing::debug!("OpenGL is on {found:02x?}, not {uuid:02x?}");
                Err("OpenGL isn't on the GPU the window is drawn with".into())
            },
        }
    }

    fn proc(&self, name: &CStr) -> *mut c_void {
        let name = PCSTR(name.as_ptr().cast());
        // wglGetProcAddress only knows what came after OpenGL 1.1, and some drivers answer small
        // numbers instead of null for what it doesn't know.
        let address = unsafe { wglGetProcAddress(name) }.map_or(0, |f| f as usize);
        if address > 3 && address != usize::MAX {
            return address as *mut c_void;
        }
        unsafe { GetProcAddress(self.opengl32, name) }.map_or(std::ptr::null_mut(), |f| f as *mut c_void)
    }
}

impl Drop for Wgl {
    fn drop(&mut self) {
        unsafe {
            let _ = wglMakeCurrent(HDC::default(), HGLRC::default());
            let _ = wglDeleteContext(self.context);
            ReleaseDC(Some(self.window), self.dc);
            let _ = DestroyWindow(self.window);
        }
    }
}
