// SPDX-License-Identifier: AGPL-3.0-or-later

//! Video memory allocated in Vulkan and drawn into by OpenGL: wgpu's device is opened with what
//! sharing it needs, the memory is exported (`VK_KHR_external_memory_fd`, or `_win32` on Windows)
//! and imported into OpenGL (`GL_EXT_memory_object_fd`/`_win32`), and the same images are wrapped
//! back into wgpu textures. That works on Mesa, NVIDIA and Windows' drivers alike.

use std::ffi::{CStr, c_int, c_uint, c_void};

use ash::{khr, vk};
use wgpu::hal::api::Vulkan;

use super::video::{GL_RGBA8, GL_TEXTURE_2D, Gl, Interop, Slot, proc};

#[cfg(unix)]
const EXTENSIONS: [&CStr; 2] = [khr::external_memory_fd::NAME, khr::external_semaphore_fd::NAME];
#[cfg(windows)]
const EXTENSIONS: [&CStr; 2] = [khr::external_memory_win32::NAME, khr::external_semaphore_win32::NAME];

#[cfg(unix)]
const HANDLE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;
#[cfg(windows)]
const HANDLE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;

#[cfg(unix)]
const GL_MEMORY: &str = "GL_EXT_memory_object_fd";
#[cfg(windows)]
const GL_MEMORY: &str = "GL_EXT_memory_object_win32";

const GL_TEXTURE_TILING_EXT: c_uint = 0x9580;
const GL_DEDICATED_MEMORY_OBJECT_EXT: c_uint = 0x9581;
const GL_OPTIMAL_TILING_EXT: c_uint = 0x9584;
#[cfg(unix)]
const GL_HANDLE_TYPE: c_uint = 0x9586;
#[cfg(windows)]
const GL_HANDLE_TYPE: c_uint = 0x9587;
pub const GL_DEVICE_UUID_EXT: c_uint = 0x9597;

/// Opens wgpu's device with what mpv's frames need to reach wgpu without a copy (#86): Vulkan
/// memory and semaphores that OpenGL can import.
pub fn request_device(
    adapter: &wgpu::Adapter,
    descriptor: &wgpu::DeviceDescriptor<'_>,
) -> Option<(wgpu::Device, wgpu::Queue)> {
    // SAFETY: the hal adapter is only used to open the device below, while `adapter` is alive.
    let hal = unsafe { adapter.as_hal::<Vulkan>() }?;

    let capabilities = hal.physical_device_capabilities();
    let missing: Vec<_> = EXTENSIONS.into_iter().filter(|name| !capabilities.supports_extension(name)).collect();
    if !missing.is_empty() {
        tracing::warn!("the GPU driver lacks {missing:?}; video will need a slower path");
        return None;
    }

    // SAFETY: the callback only adds extensions the device supports, and removes nothing.
    let device = unsafe {
        hal.open_with_callback(
            descriptor.required_features,
            &descriptor.required_limits,
            &descriptor.memory_hints,
            Some(Box::new(|args| {
                for name in EXTENSIONS {
                    if !args.extensions.contains(&name) {
                        args.extensions.push(name);
                    }
                }
            })),
        )
    };
    let device = match device {
        Ok(device) => device,
        Err(error) => {
            tracing::warn!("can't open the Vulkan device with external memory: {error}");
            return None;
        },
    };
    drop(hal);

    // SAFETY: `device` was opened from this adapter with the descriptor's features.
    match unsafe { adapter.create_device_from_hal(device, descriptor) } {
        Ok(device) => {
            tracing::info!("Vulkan device opened with external memory and semaphores");
            Some(device)
        },
        Err(error) => {
            tracing::warn!("can't use the Vulkan device with external memory: {error}");
            None
        },
    }
}

/// An OpenGL context on a given GPU, current on the thread that made it.
pub trait Context: Sized {
    /// Opens one on the GPU Vulkan calls `uuid`.
    fn open(uuid: &[u8; 16]) -> Result<Self, String>;

    fn proc(&self, name: &CStr) -> *mut c_void;

    /// A DRM render node for VA-API to decode on, for mpv.
    fn render_node(&self) -> Option<c_int> {
        None
    }
}

/// The GPU an OpenGL context in `lookup` draws with, as Vulkan names it (`GL_EXT_memory_object`).
pub fn device_uuid(lookup: &dyn Fn(&CStr) -> *mut c_void) -> Option<[u8; 16]> {
    let get: unsafe extern "system" fn(c_uint, c_uint, *mut u8) = proc(lookup, c"glGetUnsignedBytei_vEXT")?;
    let mut uuid = [0; 16];
    unsafe { get(GL_DEVICE_UUID_EXT, 0, uuid.as_mut_ptr()) };
    (uuid != [0; 16]).then_some(uuid)
}

/// Shares Vulkan memory with an OpenGL context of type `C`.
pub struct Shared<C> {
    instance: ash::Instance,
    physical: vk::PhysicalDevice,
    device: ash::Device,
    #[cfg(unix)]
    memory: khr::external_memory_fd::Device,
    #[cfg(windows)]
    memory: khr::external_memory_win32::Device,
    uuid: [u8; 16],
    hwdec: &'static str,
    context: std::marker::PhantomData<fn() -> C>,
}

/// The context, and the functions that import memory into it.
pub struct Imports<C> {
    context: C,
    create_memory_objects: unsafe extern "system" fn(c_int, *mut c_uint),
    delete_memory_objects: unsafe extern "system" fn(c_int, *const c_uint),
    memory_object_parameteriv: unsafe extern "system" fn(c_uint, c_uint, *const c_int),
    #[cfg(unix)]
    import_memory: unsafe extern "system" fn(c_uint, u64, c_uint, c_int),
    #[cfg(windows)]
    import_memory: unsafe extern "system" fn(c_uint, u64, c_uint, *mut c_void),
    tex_storage_mem_2d: unsafe extern "system" fn(c_uint, c_int, c_uint, c_int, c_int, c_uint, u64),
    get_error: unsafe extern "system" fn() -> c_uint,
}

impl<C: Context> Shared<C> {
    pub fn new(device: &wgpu::Device) -> Result<Self, String> {
        // SAFETY: only used to clone handles out of; the guard is dropped at the end.
        let hal = unsafe { device.as_hal::<Vulkan>() }.ok_or("the GPU device isn't a Vulkan one")?;
        if !hal.enabled_device_extensions().contains(&EXTENSIONS[0]) {
            return Err(format!("the GPU driver can't share memory with OpenGL ({})", EXTENSIONS[0].to_string_lossy()));
        }
        let instance = hal.shared_instance().raw_instance().clone();
        let physical = hal.raw_physical_device();
        let raw = hal.raw_device().clone();
        #[cfg(unix)]
        let memory = khr::external_memory_fd::Device::new(&instance, &raw);
        #[cfg(windows)]
        let memory = khr::external_memory_win32::Device::new(&instance, &raw);

        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        unsafe { instance.get_physical_device_properties2(physical, &mut properties) };
        let hwdec = match properties.properties.vendor_id {
            0x10DE => "cuda",
            #[cfg(target_os = "linux")]
            0x1002 | 0x8086 => "vaapi",
            #[cfg(windows)]
            0x1002 | 0x8086 => "dxva2-dxinterop",
            _ => "auto",
        };
        let uuid = id.device_uuid;

        Ok(Self { instance, physical, device: raw, memory, uuid, hwdec, context: std::marker::PhantomData })
    }

    fn memory_type(&self, bits: u32) -> Option<u32> {
        let properties = unsafe { self.instance.get_physical_device_memory_properties(self.physical) };
        properties
            .memory_types_as_slice()
            .iter()
            .enumerate()
            .find(|(i, kind)| {
                bits & (1 << i) != 0 && kind.property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
            })
            .map(|(i, _)| i as u32)
    }
}

// SAFETY: the Vulkan handles are only used from the render thread once it has them.
unsafe impl<C> Send for Shared<C> {}

impl<C: Context + 'static> Interop for Shared<C> {
    type Context = Imports<C>;

    fn open(&self) -> Result<Imports<C>, String> {
        let context = C::open(&self.uuid)?;
        let lookup = |name: &CStr| context.proc(name);
        let gl = Gl::load(&lookup)?;
        if !gl.has(GL_MEMORY) {
            return Err(format!("OpenGL can't use memory from Vulkan ({GL_MEMORY})"));
        }

        macro_rules! load {
            ($name:literal) => {
                proc(&lookup, $name).ok_or_else(|| format!("OpenGL has no {}", $name.to_string_lossy()))?
            };
        }

        Ok(Imports {
            create_memory_objects: load!(c"glCreateMemoryObjectsEXT"),
            delete_memory_objects: load!(c"glDeleteMemoryObjectsEXT"),
            memory_object_parameteriv: load!(c"glMemoryObjectParameterivEXT"),
            #[cfg(unix)]
            import_memory: load!(c"glImportMemoryFdEXT"),
            #[cfg(windows)]
            import_memory: load!(c"glImportMemoryWin32HandleEXT"),
            tex_storage_mem_2d: load!(c"glTexStorageMem2DEXT"),
            get_error: load!(c"glGetError"),
            context,
        })
    }

    fn proc(imports: &Imports<C>, name: &CStr) -> *mut c_void {
        imports.context.proc(name)
    }

    fn render_node(imports: &Imports<C>) -> Option<c_int> {
        imports.context.render_node()
    }

    fn hwdec(&self) -> &'static str {
        self.hwdec
    }

    fn slot(
        &self,
        imports: &Imports<C>,
        gl: &Gl,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> Result<(Slot, wgpu::Texture), String> {
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(HANDLE);
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R8G8B8A8_UNORM)
            .extent(vk::Extent3D { width, height, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(
                vk::ImageUsageFlags::COLOR_ATTACHMENT
                    | vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::TRANSFER_SRC
                    | vk::ImageUsageFlags::TRANSFER_DST,
            )
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut external);
        let image =
            unsafe { self.device.create_image(&info, None) }.map_err(|error| format!("vkCreateImage: {error}"))?;

        let requirements = unsafe { self.device.get_image_memory_requirements(image) };
        let Some(kind) = self.memory_type(requirements.memory_type_bits) else {
            unsafe { self.device.destroy_image(image, None) };
            return Err("no GPU memory for video frames".into());
        };
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(HANDLE);
        let allocation = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(kind)
            .push_next(&mut export)
            .push_next(&mut dedicated);
        let memory = match unsafe { self.device.allocate_memory(&allocation, None) } {
            Ok(memory) => memory,
            Err(error) => {
                unsafe { self.device.destroy_image(image, None) };
                return Err(format!("vkAllocateMemory: {error}"));
            },
        };
        let handle = unsafe { self.device.bind_image_memory(image, memory, 0) }.and_then(|()| unsafe {
            #[cfg(unix)]
            let handle =
                self.memory.get_memory_fd(&vk::MemoryGetFdInfoKHR::default().memory(memory).handle_type(HANDLE));
            #[cfg(windows)]
            let handle = self.memory.get_memory_win32_handle(
                &vk::MemoryGetWin32HandleInfoKHR::default().memory(memory).handle_type(HANDLE),
            );
            handle
        });
        let handle = match handle {
            Ok(handle) => handle,
            Err(error) => {
                unsafe {
                    self.device.destroy_image(image, None);
                    self.device.free_memory(memory, None);
                }
                return Err(format!("can't share video memory: {error}"));
            },
        };

        // wgpu owns the image and its memory from here, and frees them once the GPU is done.
        let descriptor = wgpu::TextureDescriptor {
            label: Some("tinystream video"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        };
        let texture = {
            let hal = unsafe { device.as_hal::<Vulkan>() }.ok_or("the GPU device isn't a Vulkan one")?;
            let raw = unsafe {
                hal.texture_from_raw(
                    image,
                    &wgpu::hal::TextureDescriptor {
                        label: descriptor.label,
                        size: descriptor.size,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: descriptor.dimension,
                        format: descriptor.format,
                        usage: wgpu::TextureUses::RESOURCE | wgpu::TextureUses::COPY_SRC,
                        memory_flags: wgpu::hal::MemoryFlags::empty(),
                        view_formats: Vec::new(),
                    },
                    None,
                    wgpu::hal::vulkan::TextureMemory::Dedicated(memory),
                )
            };
            drop(hal);
            unsafe { device.create_texture_from_hal::<Vulkan>(raw, &descriptor, wgpu::TextureUses::RESOURCE) }
        };

        let (mut memory_object, mut gl_texture) = (0, 0);
        let (imported, stored) = unsafe {
            while (imports.get_error)() != 0 {}
            (imports.create_memory_objects)(1, &mut memory_object);
            let dedicated = 1;
            (imports.memory_object_parameteriv)(memory_object, GL_DEDICATED_MEMORY_OBJECT_EXT, &dedicated);
            // OpenGL owns a descriptor from here, but a Windows handle stays ours to close.
            #[cfg(unix)]
            (imports.import_memory)(memory_object, requirements.size, GL_HANDLE_TYPE, handle);
            #[cfg(windows)]
            (imports.import_memory)(memory_object, requirements.size, GL_HANDLE_TYPE, handle as *mut c_void);
            let imported = (imports.get_error)();
            (gl.gen_textures)(1, &mut gl_texture);
            (gl.bind_texture)(GL_TEXTURE_2D, gl_texture);
            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_TILING_EXT, GL_OPTIMAL_TILING_EXT as c_int);
            (imports.tex_storage_mem_2d)(GL_TEXTURE_2D, 1, GL_RGBA8, width as c_int, height as c_int, memory_object, 0);
            let stored = (imports.get_error)();
            // Closed only once the texture has its memory, in case the driver resolves it lazily.
            #[cfg(windows)]
            super::windows::close_handle(handle as *mut c_void);
            (imported, stored)
        };
        if imported != 0 || stored != 0 {
            unsafe {
                (gl.delete_textures)(1, &gl_texture);
                (imports.delete_memory_objects)(1, &memory_object);
            }
            return Err(format!(
                "OpenGL can't use the video memory ({imported:#x} importing it, {stored:#x} making a texture of it)"
            ));
        }
        let delete = imports.delete_memory_objects;
        let release = Box::new(move || unsafe { delete(1, &memory_object) });
        let slot = Slot::new(gl, GL_TEXTURE_2D, gl_texture, width, height, Some(release))?;
        Ok((slot, texture))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use crate::platform::{Current, Desktop, VideoSurface};

    #[test]
    #[ignore = "needs Vulkan/OpenGL external memory and a hardware decoder"]
    fn shares_decoded_frames_with_vulkan_across_players() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = futures::executor::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) = super::request_device(&adapter, &Default::default()).unwrap();
        let clip = std::env::var("TINYSTREAM_TEST_VIDEO")
            .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../mpv/tests/data/testsrc.mp4").into());
        let open = || {
            let mpv = mpv::Mpv::new(&[("vo", "libmpv"), ("ao", "null"), ("hwdec", "auto-safe"), ("keep-open", "yes")])
                .unwrap();
            let surface = Current::video(&device, &mpv, Arc::new(|| {})).unwrap();
            surface.resize(64, 36);
            mpv.request_log_messages("error").unwrap();
            mpv.command(&["loadfile", &clip]).unwrap();
            (mpv, surface)
        };
        let pixels = |mpv: &mpv::Mpv, surface: &dyn VideoSurface, after: u64| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                assert!(surface.failure().is_none(), "{:?}", surface.failure());
                while let Some(event) = mpv.wait_event(0.0) {
                    match event {
                        mpv::Event::EndFile(mpv::EndReason::Error(error)) => panic!("{error}"),
                        mpv::Event::Log { text, .. }
                            if text.contains("Mapping hardware") || text.contains("import surface") =>
                        {
                            panic!("{text}")
                        },
                        _ => {},
                    }
                }
                if let Some(frame) = surface.frame().filter(|frame| frame.id > after) {
                    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                        label: None,
                        size: 256 * 36,
                        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    });
                    let mut encoder = device.create_command_encoder(&Default::default());
                    encoder.copy_texture_to_buffer(
                        frame.texture.as_image_copy(),
                        wgpu::TexelCopyBufferInfo {
                            buffer: &buffer,
                            layout: wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(256),
                                rows_per_image: None,
                            },
                        },
                        wgpu::Extent3d { width: 64, height: 36, depth_or_array_layers: 1 },
                    );
                    queue.submit([encoder.finish()]);
                    let (send, recv) = std::sync::mpsc::channel();
                    buffer.map_async(wgpu::MapMode::Read, .., move |result| send.send(result).unwrap());
                    device
                        .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(5)) })
                        .unwrap();
                    recv.recv().unwrap().unwrap();
                    let colored = buffer
                        .get_mapped_range(..)
                        .unwrap()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|pixel| pixel[0].abs_diff(pixel[1]) > 32 || pixel[1].abs_diff(pixel[2]) > 32)
                        .count();
                    surface.presented();
                    if colored > 100 {
                        assert_ne!(mpv.get_property::<String>("hwdec-current").unwrap(), "no");
                        return frame.id;
                    }
                }
                assert!(Instant::now() < deadline, "no colored frame reached Vulkan");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let (first_mpv, first) = open();
        pixels(&first_mpv, &*first, 0);
        let (second_mpv, second) = open();
        let before = pixels(&second_mpv, &*second, 0);
        drop(first);
        drop(first_mpv);
        second_mpv.command(&["loadfile", &clip]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !matches!(second_mpv.wait_event(0.1), Some(mpv::Event::FileLoaded)) {
            assert!(Instant::now() < deadline, "second file did not load");
        }
        // A frame the first load queued before it ended doesn't count as the reload's.
        let loaded = second.frame().map_or(before, |frame| frame.id.max(before));
        let mut before = pixels(&second_mpv, &*second, loaded);
        for size in [(128, 72), (64, 36)] {
            second.resize(size.0, size.1);
            let deadline = Instant::now() + Duration::from_secs(5);
            while second.frame().is_none_or(|frame| frame.texture.width() != size.0) {
                assert!(Instant::now() < deadline, "video textures were not resized");
                second.presented();
                std::thread::sleep(Duration::from_millis(10));
            }
            before = pixels(&second_mpv, &*second, before);
        }
    }
}
