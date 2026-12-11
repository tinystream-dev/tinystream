// SPDX-License-Identifier: AGPL-3.0-or-later

//! Video memory as IOSurfaces: mpv draws into them through a CGL context
//! (`CGLTexImageIOSurface2D`), and wgpu samples the same surfaces as Metal textures. VideoToolbox
//! hands its frames to that OpenGL as IOSurfaces too, so nothing is copied on the CPU.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use objc2_io_surface::{
    IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceHeight, kIOSurfacePixelFormat, kIOSurfaceWidth,
};
use objc2_metal::{MTLDevice, MTLPixelFormat, MTLTextureDescriptor, MTLTextureType, MTLTextureUsage};
use wgpu::hal::api::Metal;

use crate::platform::video::{Gl, Interop, Slot};

const GL_TEXTURE_RECTANGLE: c_uint = 0x84F5;
const GL_RGBA: c_uint = 0x1908;
const GL_BGRA: c_uint = 0x80E1;
const GL_UNSIGNED_INT_8_8_8_8_REV: c_uint = 0x8367;

const PFA_DOUBLE_BUFFER: c_int = 5;
const PFA_COLOR_SIZE: c_int = 8;
const PFA_ALPHA_SIZE: c_int = 11;
const PFA_ACCELERATED: c_int = 73;
const PFA_ALLOW_OFFLINE_RENDERERS: c_int = 96;
const PFA_OPENGL_PROFILE: c_int = 99;
const OPENGL_PROFILE_4_1_CORE: c_int = 0x4100;

/// `kCVPixelFormatType_32BGRA`.
const PIXEL_FORMAT_BGRA: i32 = i32::from_be_bytes(*b"BGRA");

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attributes: *const c_int, format: *mut *mut c_void, count: *mut c_int) -> c_int;
    fn CGLDestroyPixelFormat(format: *mut c_void) -> c_int;
    fn CGLCreateContext(format: *mut c_void, share: *mut c_void, context: *mut *mut c_void) -> c_int;
    fn CGLDestroyContext(context: *mut c_void) -> c_int;
    fn CGLSetCurrentContext(context: *mut c_void) -> c_int;
    fn CGLTexImageIOSurface2D(
        context: *mut c_void,
        target: c_uint,
        internal_format: c_uint,
        width: c_int,
        height: c_int,
        format: c_uint,
        kind: c_uint,
        surface: *const IOSurfaceRef,
        plane: c_uint,
    ) -> c_int;
}

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// `RTLD_DEFAULT`: every image loaded, OpenGL's included.
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

/// The CGL context mpv draws with, current on the render thread.
pub struct Cgl(*mut c_void);

impl Drop for Cgl {
    fn drop(&mut self) {
        unsafe {
            CGLSetCurrentContext(std::ptr::null_mut());
            CGLDestroyContext(self.0);
        }
    }
}

/// Shares IOSurfaces between OpenGL and wgpu's Metal device.
pub struct Surfaces {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
}

// SAFETY: Metal devices are thread-safe.
unsafe impl Send for Surfaces {}

impl Surfaces {
    pub fn new(device: &wgpu::Device) -> Result<Self, String> {
        // SAFETY: only used to clone the device out of; the guard is dropped at the end.
        let hal = unsafe { device.as_hal::<Metal>() }.ok_or("the GPU device isn't a Metal one")?;
        Ok(Self { device: hal.raw_device().clone() })
    }
}

/// Keeps an IOSurface alive until OpenGL is done with it.
struct Owned {
    _surface: CFRetained<IOSurfaceRef>,
}

// SAFETY: IOSurfaces may be used and released from any thread.
unsafe impl Send for Owned {}

impl Interop for Surfaces {
    type Context = Cgl;

    fn open(&self) -> Result<Cgl, String> {
        let attributes = [
            PFA_OPENGL_PROFILE,
            OPENGL_PROFILE_4_1_CORE,
            PFA_ACCELERATED,
            PFA_ALLOW_OFFLINE_RENDERERS,
            PFA_COLOR_SIZE,
            24,
            PFA_ALPHA_SIZE,
            8,
            PFA_DOUBLE_BUFFER,
            0,
        ];
        let (mut format, mut count) = (std::ptr::null_mut(), 0);
        let error = unsafe { CGLChoosePixelFormat(attributes.as_ptr(), &mut format, &mut count) };
        if error != 0 || format.is_null() {
            return Err(format!("no OpenGL pixel format for video (CGL error {error})"));
        }
        let mut context = std::ptr::null_mut();
        let error = unsafe { CGLCreateContext(format, std::ptr::null_mut(), &mut context) };
        unsafe { CGLDestroyPixelFormat(format) };
        if error != 0 || context.is_null() {
            return Err(format!("can't make an OpenGL context for video (CGL error {error})"));
        }
        let context = Cgl(context);
        let error = unsafe { CGLSetCurrentContext(context.0) };
        if error != 0 {
            return Err(format!("can't use the OpenGL context for video (CGL error {error})"));
        }
        Ok(context)
    }

    fn proc(_context: &Cgl, name: &CStr) -> *mut c_void {
        unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) }
    }

    fn hwdec(&self) -> &'static str {
        "videotoolbox"
    }

    fn slot(
        &self,
        context: &Cgl,
        gl: &Gl,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> Result<(Slot, wgpu::Texture), String> {
        let number = |value: i32| CFNumber::new_i32(value);
        let (w, h, bytes, format) = (number(width as i32), number(height as i32), number(4), number(PIXEL_FORMAT_BGRA));
        let properties = unsafe {
            CFDictionary::<CFString, CFNumber>::from_slices(
                &[kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat],
                &[&w, &h, &bytes, &format],
            )
        };
        let surface =
            unsafe { IOSurfaceRef::new(properties.as_opaque()) }.ok_or("can't allocate an IOSurface for video")?;

        let descriptor = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::BGRA8Unorm,
                width as usize,
                height as usize,
                false,
            )
        };
        descriptor.setUsage(MTLTextureUsage::ShaderRead);
        let raw = self
            .device
            .newTextureWithDescriptor_iosurface_plane(&descriptor, &surface, 0)
            .ok_or("Metal can't use the video IOSurface")?;

        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = unsafe {
            let hal = wgpu::hal::metal::Device::texture_from_raw(
                raw,
                wgpu::TextureFormat::Bgra8Unorm,
                MTLTextureType::Type2D,
                1,
                1,
                wgpu::hal::CopyExtent { width, height, depth: 1 },
                None,
            );
            device.create_texture_from_hal::<Metal>(
                hal,
                &wgpu::TextureDescriptor {
                    label: Some("tinystream video"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::TextureUses::RESOURCE,
            )
        };

        let mut gl_texture = 0;
        let error = unsafe {
            (gl.gen_textures)(1, &mut gl_texture);
            (gl.bind_texture)(GL_TEXTURE_RECTANGLE, gl_texture);
            CGLTexImageIOSurface2D(
                context.0,
                GL_TEXTURE_RECTANGLE,
                GL_RGBA,
                width as c_int,
                height as c_int,
                GL_BGRA,
                GL_UNSIGNED_INT_8_8_8_8_REV,
                &*surface,
                0,
            )
        };
        if error != 0 {
            unsafe { (gl.delete_textures)(1, &gl_texture) };
            return Err(format!("OpenGL can't use the video IOSurface (CGL error {error})"));
        }
        let owned = Owned { _surface: surface };
        let release = Box::new(move || drop(owned));
        let slot = Slot::new(gl, GL_TEXTURE_RECTANGLE, gl_texture, width, height, Some(release))?;
        Ok((slot, texture))
    }
}
