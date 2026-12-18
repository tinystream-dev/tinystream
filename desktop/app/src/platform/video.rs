// SPDX-License-Identifier: AGPL-3.0-or-later

//! mpv's frames in wgpu with no copy (#86). A thread of its own holds an OpenGL context on the GPU
//! wgpu's device is on, and mpv's OpenGL renderer draws there into a ring of three images whose
//! memory wgpu samples as it is. How that memory is shared is up to each platform's [`Interop`].
//!
//! Sync is as simple as it gets for now: `glFinish` before a frame is handed over.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::sync::{Arc, Condvar, Mutex};

use crate::platform::{SubtitleFrame, VideoFrame, VideoSurface};
use crate::player::subtitles::{Document, Overlay};

/// How many frames go round: the one on screen, the newest finished one and the one being drawn.
const RING: usize = 3;

/// One platform's way of letting OpenGL draw into memory that wgpu samples.
pub trait Interop: Send + 'static {
    /// The OpenGL context mpv draws with, made on the render thread and current there.
    type Context;

    fn open(&self) -> Result<Self::Context, String>;

    /// Looks up an OpenGL function in `context`.
    fn proc(context: &Self::Context, name: &CStr) -> *mut c_void;

    /// A DRM render node for VA-API to decode on, for mpv.
    fn render_node(_context: &Self::Context) -> Option<c_int> {
        None
    }

    /// mpv's `gpu-hwdec-interop`: which hardware decoder can hand frames to this OpenGL.
    fn hwdec(&self) -> &'static str;

    /// Makes one frame of the ring, `width` by `height`.
    fn slot(
        &self,
        context: &Self::Context,
        gl: &Gl,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> Result<(Slot, wgpu::Texture), String>;
}

pub struct Surface {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// The ring's textures, all of `size`.
    textures: Vec<wgpu::Texture>,
    overlays: Vec<Option<Arc<cobia_subtitle_renderer::Frame>>>,
    document: Option<Arc<Document>>,
    subtitle_revision: u64,
    subtitle_frame: SubtitleFrame,
    size: (u32, u32),
    wanted: (u32, u32),
    /// The newest finished frame and the one the UI took last, as indices into `textures`.
    ready: Option<usize>,
    shown: Option<usize>,
    /// Counts the frames rendered.
    frames: u64,
    shown_id: u64,
    /// mpv has a new frame.
    update: bool,
    /// Frames that reached the screen since mpv was last told.
    swaps: u32,
    quit: bool,
    failure: Option<String>,
}

struct Ring<'a> {
    shared: &'a Shared,
    gl: &'a Gl,
    wait_for_gpu: &'a dyn Fn() -> Result<(), String>,
    slots: Vec<Slot>,
    textures: Vec<wgpu::Texture>,
}

impl Ring<'_> {
    fn clear(&mut self) -> Result<(), String> {
        if self.slots.is_empty() {
            return Ok(());
        }
        {
            let mut state = self.shared.state.lock().unwrap();
            state.ready = None;
            state.shown = None;
            state.overlays.clear();
            state.textures.clear();
        }
        // Stop handing out frames before waiting. wgpu retains its reference to the shared
        // allocation for any frames the UI has already taken, even if the wait fails.
        let result = (self.wait_for_gpu)();
        unsafe { (self.gl.finish)() };
        for slot in self.slots.drain(..) {
            slot.free(self.gl);
        }
        self.textures.clear();
        result
    }
}

impl Drop for Ring<'_> {
    fn drop(&mut self) {
        if let Err(error) = self.clear() {
            tracing::warn!("can't finish retiring the video ring: {error}");
        }
    }
}

impl Surface {
    pub fn start(
        device: &wgpu::Device,
        mpv: &mpv::Mpv,
        wake: Arc<dyn Fn() + Send + Sync>,
        interop: impl Interop,
    ) -> Result<Self, String> {
        mpv.set_property("gpu-hwdec-interop", interop.hwdec()).map_err(|error| error.to_string())?;
        let shared = Arc::new(Shared { state: Mutex::default(), changed: Condvar::new() });
        let (thread_shared, mpv, device) = (shared.clone(), mpv.clone(), device.clone());
        // mpv needs its renderer before it opens a file, so this waits until it's there.
        let (ready, started) = std::sync::mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("video".into())
            .spawn(move || {
                if let Err(error) = render(&thread_shared, &mpv, &device, &interop, &*wake, &ready) {
                    tracing::error!("can't draw video: {error}");
                    thread_shared.state.lock().unwrap().failure = Some(error.clone());
                    let _ = ready.try_send(Err(error));
                    wake();
                }
            })
            .map_err(|error| error.to_string())?;
        let surface = Self { shared, thread: Some(thread) };
        started.recv().map_err(|_| "the video thread stopped".to_owned())??;
        Ok(surface)
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.shared.state.lock().unwrap().quit = true;
        self.shared.changed.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl VideoSurface for Surface {
    fn resize(&self, width: u32, height: u32) {
        let mut state = self.shared.state.lock().unwrap();
        if state.wanted != (width, height) {
            state.wanted = (width, height);
            self.shared.changed.notify_all();
        }
    }

    fn subtitles(&self, document: Option<Arc<Document>>) {
        let mut state = self.shared.state.lock().unwrap();
        state.document = document;
        state.subtitle_revision += 1;
        self.shared.changed.notify_all();
    }

    fn subtitle_frame(&self, frame: SubtitleFrame) {
        let mut state = self.shared.state.lock().unwrap();
        if state.subtitle_frame != frame {
            let previous = state.subtitle_frame;
            let clock_only = SubtitleFrame { time: frame.time, ..previous } == frame;
            state.subtitle_frame = frame;
            if state.document.is_some()
                && (!clock_only || frame.paused || previous.time.is_none() || frame.time.is_none())
            {
                state.subtitle_revision += 1;
                self.shared.changed.notify_all();
            }
        }
    }

    fn frame(&self) -> Option<VideoFrame> {
        let mut state = self.shared.state.lock().unwrap();
        if let Some(ready) = state.ready.take() {
            state.shown = Some(ready);
            state.shown_id = state.frames;
            // The frame that was shown is free to be drawn into again.
            self.shared.changed.notify_all();
        }
        let texture = state.textures.get(state.shown?)?.clone();
        Some(VideoFrame { texture, id: state.shown_id, subtitles: state.overlays.get(state.shown?).cloned().flatten() })
    }

    fn presented(&self) {
        self.shared.state.lock().unwrap().swaps += 1;
        self.shared.changed.notify_all();
    }

    fn failure(&self) -> Option<String> {
        self.shared.state.lock().unwrap().failure.clone()
    }
}

fn render<I: Interop>(
    shared: &Arc<Shared>,
    mpv: &mpv::Mpv,
    device: &wgpu::Device,
    interop: &I,
    wake: &(dyn Fn() + Send + Sync),
    ready: &std::sync::mpsc::SyncSender<Result<(), String>>,
) -> Result<(), String> {
    let gl_context = interop.open()?;
    let lookup = |name: &CStr| I::proc(&gl_context, name);
    let gl = Gl::load(&lookup)?;

    let init = mpv::GlInit { get_proc_address: &lookup, drm_render_fd: I::render_node(&gl_context) };
    let mut context = mpv::RenderContext::new_gl(mpv, init).map_err(|error| error.to_string())?;
    let update = shared.clone();
    context.set_update_callback(move || {
        update.state.lock().unwrap().update = true;
        update.changed.notify_all();
    });
    let _ = ready.try_send(Ok(()));

    let wait_for_gpu = || {
        device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(5)) })
            .map(|_| ())
            .map_err(|error| format!("waiting for video memory: {error}"))
    };
    let mut ring = Ring { shared, gl: &gl, wait_for_gpu: &wait_for_gpu, slots: Vec::new(), textures: Vec::new() };
    let mut redraw = false;
    let mut overlay = Overlay::default();
    let mut subtitle_revision = 0;
    loop {
        let (wanted, resize, swaps, frame, target, document) = {
            let mut state = shared.state.lock().unwrap();
            loop {
                if state.quit {
                    return Ok(());
                }
                let free = (0..ring.slots.len()).find(|i| state.ready != Some(*i) && state.shown != Some(*i));
                if state.subtitle_revision != subtitle_revision {
                    subtitle_revision = state.subtitle_revision;
                    redraw = true;
                }
                if state.swaps > 0 || state.wanted != state.size || ((state.update || redraw) && free.is_some()) {
                    break;
                }
                state = shared.changed.wait(state).unwrap();
            }
            let free = (0..ring.slots.len()).find(|i| state.ready != Some(*i) && state.shown != Some(*i));
            (
                state.wanted,
                state.wanted != state.size,
                std::mem::take(&mut state.swaps),
                std::mem::take(&mut state.update),
                free,
                state.document.clone(),
            )
        };

        for _ in 0..swaps {
            context.report_swap();
        }

        if resize {
            ring.clear()?;
            let (width, height) = wanted;
            if width > 0 && height > 0 {
                for _ in 0..RING {
                    let (slot, texture) = interop.slot(&gl_context, &gl, device, width, height)?;
                    ring.slots.push(slot);
                    ring.textures.push(texture);
                }
            }
            let mut state = shared.state.lock().unwrap();
            state.overlays = vec![None; ring.textures.len()];
            state.textures.clone_from(&ring.textures);
            state.size = wanted;
            // Draw the frame that's up again, at the new size.
            redraw = true;
            continue;
        }

        let update = frame && context.update();
        if !(update || redraw) {
            continue;
        }
        let Some(target) = target else {
            // Every slot is busy; draw once the UI takes the newest one.
            redraw = true;
            continue;
        };
        redraw = false;

        // A slot stops being shown before the UI starts its next frame. Finish the preceding
        // submission before OpenGL reuses its memory.
        wait_for_gpu()?;
        let slot = &ring.slots[target];
        context
            .render(slot.framebuffer as i32, slot.width as i32, slot.height as i32, slot.flip)
            .map_err(|error| error.to_string())?;
        unsafe { (gl.finish)() };

        let frame = shared.state.lock().unwrap().subtitle_frame;
        let subtitles = if document.is_none() {
            overlay.clear();
            None
        } else {
            frame.time.and_then(|time| {
                let (width, height) = (slot.width as i32, slot.height as i32);
                let [top, bottom, left, right] = frame.margins;
                overlay.render(
                    document,
                    [
                        width,
                        height,
                        frame.width.unwrap_or(width),
                        frame.height.unwrap_or(height),
                        top,
                        bottom,
                        left,
                        right,
                    ],
                    time,
                )
            })
        };
        let mut state = shared.state.lock().unwrap();
        state.overlays[target] = subtitles;
        state.ready = Some(target);
        state.frames += 1;
        if state.frames == 1 {
            tracing::debug!("first video frame drawn, {}×{}", slot.width, slot.height);
        }
        drop(state);
        wake();
    }
}

/// One frame of the ring, seen by OpenGL as a framebuffer.
pub struct Slot {
    pub width: u32,
    pub height: u32,
    pub texture: c_uint,
    pub framebuffer: c_uint,
    /// Draws upside down, for memory wgpu reads from the other end.
    pub flip: bool,
    /// Frees what the platform made for the frame besides the texture and framebuffer, with the
    /// OpenGL context current.
    pub release: Option<Box<dyn FnOnce() + Send>>,
}

impl Slot {
    /// Attaches `texture` to a new framebuffer, checking OpenGL can draw into it.
    pub fn new(
        gl: &Gl,
        target: c_uint,
        texture: c_uint,
        width: u32,
        height: u32,
        release: Option<Box<dyn FnOnce() + Send>>,
    ) -> Result<Self, String> {
        let mut framebuffer = 0;
        unsafe {
            (gl.gen_framebuffers)(1, &mut framebuffer);
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, framebuffer);
            (gl.framebuffer_texture_2d)(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, target, texture, 0);
            let status = (gl.check_framebuffer_status)(GL_FRAMEBUFFER);
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, 0);
            let slot = Slot { width, height, texture, framebuffer, flip: false, release };
            if status != GL_FRAMEBUFFER_COMPLETE {
                slot.free(gl);
                return Err(format!("OpenGL can't draw into shared video memory ({status:#x})"));
            }
            Ok(slot)
        }
    }

    fn free(self, gl: &Gl) {
        unsafe {
            (gl.delete_framebuffers)(1, &self.framebuffer);
            (gl.delete_textures)(1, &self.texture);
        }
        if let Some(release) = self.release {
            release();
        }
    }
}

/// Vulkan's memory is imported as plain 2D textures; macOS' IOSurfaces are rectangles.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const GL_TEXTURE_2D: c_uint = 0x0DE1;
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const GL_RGBA8: c_uint = 0x8058;
const GL_FRAMEBUFFER: c_uint = 0x8D40;
const GL_FRAMEBUFFER_COMPLETE: c_uint = 0x8CD5;
const GL_COLOR_ATTACHMENT0: c_uint = 0x8CE0;
const GL_NUM_EXTENSIONS: c_uint = 0x821D;
const GL_EXTENSIONS: c_uint = 0x1F03;

/// The OpenGL functions every ring needs.
pub struct Gl {
    pub finish: unsafe extern "system" fn(),
    pub gen_textures: unsafe extern "system" fn(c_int, *mut c_uint),
    pub delete_textures: unsafe extern "system" fn(c_int, *const c_uint),
    pub bind_texture: unsafe extern "system" fn(c_uint, c_uint),
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub tex_parameteri: unsafe extern "system" fn(c_uint, c_uint, c_int),
    gen_framebuffers: unsafe extern "system" fn(c_int, *mut c_uint),
    delete_framebuffers: unsafe extern "system" fn(c_int, *const c_uint),
    bind_framebuffer: unsafe extern "system" fn(c_uint, c_uint),
    framebuffer_texture_2d: unsafe extern "system" fn(c_uint, c_uint, c_uint, c_uint, c_int),
    check_framebuffer_status: unsafe extern "system" fn(c_uint) -> c_uint,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub extensions: Vec<String>,
}

impl Gl {
    /// Loads them with `lookup`, from the context that's current.
    pub fn load(lookup: &dyn Fn(&CStr) -> *mut c_void) -> Result<Self, String> {
        let get_integerv: unsafe extern "system" fn(c_uint, *mut c_int) =
            proc(lookup, c"glGetIntegerv").ok_or("OpenGL has no glGetIntegerv")?;
        let get_stringi: unsafe extern "system" fn(c_uint, c_uint) -> *const c_char =
            proc(lookup, c"glGetStringi").ok_or("OpenGL has no glGetStringi")?;
        let mut count = 0;
        unsafe { get_integerv(GL_NUM_EXTENSIONS, &mut count) };
        let extensions = (0..count.max(0) as c_uint)
            .filter_map(|i| {
                let name = unsafe { get_stringi(GL_EXTENSIONS, i) };
                (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned())
            })
            .collect();

        macro_rules! load {
            ($name:literal) => {
                proc(lookup, $name).ok_or_else(|| format!("OpenGL has no {}", $name.to_string_lossy()))?
            };
        }

        Ok(Self {
            finish: load!(c"glFinish"),
            gen_textures: load!(c"glGenTextures"),
            delete_textures: load!(c"glDeleteTextures"),
            bind_texture: load!(c"glBindTexture"),
            tex_parameteri: load!(c"glTexParameteri"),
            gen_framebuffers: load!(c"glGenFramebuffers"),
            delete_framebuffers: load!(c"glDeleteFramebuffers"),
            bind_framebuffer: load!(c"glBindFramebuffer"),
            framebuffer_texture_2d: load!(c"glFramebufferTexture2D"),
            check_framebuffer_status: load!(c"glCheckFramebufferStatus"),
            extensions,
        })
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn has(&self, extension: &str) -> bool {
        self.extensions.iter().any(|name| name == extension)
    }
}

/// `name` from `lookup`, as a function pointer of type `T`.
pub fn proc<T>(lookup: &dyn Fn(&CStr) -> *mut c_void, name: &CStr) -> Option<T> {
    let address = lookup(name);
    (!address.is_null()).then(|| unsafe { std::mem::transmute_copy(&address) })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn test_gl() -> Gl {
        unsafe extern "system" fn finish() {}
        unsafe extern "system" fn generate(_: c_int, _: *mut c_uint) {}
        unsafe extern "system" fn delete(_: c_int, _: *const c_uint) {}
        unsafe extern "system" fn bind(_: c_uint, _: c_uint) {}
        unsafe extern "system" fn parameter(_: c_uint, _: c_uint, _: c_int) {}
        unsafe extern "system" fn attach(_: c_uint, _: c_uint, _: c_uint, _: c_uint, _: c_int) {}
        unsafe extern "system" fn status(_: c_uint) -> c_uint {
            GL_FRAMEBUFFER_COMPLETE
        }
        Gl {
            finish,
            gen_textures: generate,
            delete_textures: delete,
            bind_texture: bind,
            tex_parameteri: parameter,
            gen_framebuffers: generate,
            delete_framebuffers: delete,
            bind_framebuffer: bind,
            framebuffer_texture_2d: attach,
            check_framebuffer_status: status,
            extensions: Vec::new(),
        }
    }

    #[test]
    fn resizing_unpublishes_frames_before_waiting_and_releases_slots_after() {
        let shared = Shared {
            state: Mutex::new(State { ready: Some(0), shown: Some(1), overlays: vec![None; RING], ..State::default() }),
            changed: Condvar::new(),
        };
        let gl = test_gl();
        let step = Arc::new(AtomicUsize::new(0));
        let wait_for_gpu = || {
            let state = shared.state.lock().unwrap();
            assert_eq!(state.ready, None);
            assert_eq!(state.shown, None);
            assert!(state.overlays.is_empty());
            assert_eq!(step.fetch_add(1, Ordering::SeqCst), 0);
            Ok(())
        };
        let release = step.clone();
        let slot = Slot::new(
            &gl,
            GL_TEXTURE_2D,
            1,
            640,
            360,
            Some(Box::new(move || assert_eq!(release.fetch_add(1, Ordering::SeqCst), 1))),
        )
        .unwrap();
        let mut ring =
            Ring { shared: &shared, gl: &gl, wait_for_gpu: &wait_for_gpu, slots: vec![slot], textures: vec![] };

        ring.clear().unwrap();
        drop(ring);
        assert_eq!(step.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn an_allocation_error_releases_previously_allocated_slots() {
        let shared = Shared { state: Mutex::default(), changed: Condvar::new() };
        let gl = test_gl();
        let released = Arc::new(AtomicUsize::new(0));
        let allocate = || -> Result<(), String> {
            let mut ring =
                Ring { shared: &shared, gl: &gl, wait_for_gpu: &|| Ok(()), slots: Vec::new(), textures: Vec::new() };
            for texture in 1..=RING as c_uint {
                let released = released.clone();
                let slot = Slot::new(
                    &gl,
                    GL_TEXTURE_2D,
                    texture,
                    640,
                    360,
                    Some(Box::new(move || {
                        released.fetch_add(1, Ordering::SeqCst);
                    })),
                )?;
                ring.slots.push(slot);
                if texture == 2 {
                    return Err("allocation failed".into());
                }
            }
            Ok(())
        };

        assert_eq!(allocate(), Err("allocation failed".into()));
        assert_eq!(released.load(Ordering::SeqCst), 2);
    }
}
