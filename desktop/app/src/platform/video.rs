// SPDX-License-Identifier: AGPL-3.0-or-later

//! mpv's frames in wgpu with no copy (#86). A thread of its own holds an OpenGL context on the GPU
//! wgpu's device is on, and mpv's OpenGL renderer draws there into a ring of three images whose
//! memory wgpu samples as it is. How that memory is shared is up to each platform's [`Interop`].
//!
//! Sync is as simple as it gets for now: `glFinish` before a frame is handed over.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::sync::{Arc, Condvar, Mutex};

use crate::platform::{VideoFrame, VideoSurface};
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
    overlays: Vec<Option<Arc<tinystream_subtitle_renderer::Frame>>>,
    document: Option<Arc<Document>>,
    subtitle_revision: u64,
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

impl Surface {
    pub fn start(
        device: &wgpu::Device,
        mpv: &mpv::Mpv,
        wake: Arc<dyn Fn() + Send + Sync>,
        interop: impl Interop,
    ) -> Result<Self, String> {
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

    mpv.set_property("gpu-hwdec-interop", interop.hwdec()).map_err(|error| error.to_string())?;
    let init = mpv::GlInit { get_proc_address: &lookup, drm_render_fd: I::render_node(&gl_context) };
    let mut context = mpv::RenderContext::new_gl(mpv, init).map_err(|error| error.to_string())?;
    let update = shared.clone();
    context.set_update_callback(move || {
        update.state.lock().unwrap().update = true;
        update.changed.notify_all();
    });
    let _ = ready.try_send(Ok(()));

    let mut slots: Vec<Slot> = Vec::new();
    let mut redraw = false;
    let mut overlay = Overlay::default();
    let mut subtitle_revision = 0;
    let mut time = None;
    loop {
        let (wanted, swaps, frame, target, document) = {
            let mut state = shared.state.lock().unwrap();
            loop {
                if state.quit {
                    drop(state);
                    for slot in slots.drain(..) {
                        slot.free(&gl);
                    }
                    drop(context);
                    return Ok(());
                }
                let free = (0..slots.len()).find(|i| state.ready != Some(*i) && state.shown != Some(*i));
                if state.subtitle_revision != subtitle_revision {
                    subtitle_revision = state.subtitle_revision;
                    redraw = true;
                }
                if state.swaps > 0 || state.wanted != state.size || ((state.update || redraw) && free.is_some()) {
                    break;
                }
                state = shared.changed.wait(state).unwrap();
            }
            let free = (0..slots.len()).find(|i| state.ready != Some(*i) && state.shown != Some(*i));
            (
                state.wanted,
                std::mem::take(&mut state.swaps),
                std::mem::take(&mut state.update),
                free,
                state.document.clone(),
            )
        };

        for _ in 0..swaps {
            context.report_swap();
        }

        if wanted != (slots.first().map_or((0, 0), |slot| (slot.width, slot.height))) {
            for slot in slots.drain(..) {
                slot.free(&gl);
            }
            let (width, height) = wanted;
            let mut textures = Vec::new();
            if width > 0 && height > 0 {
                for _ in 0..RING {
                    let (slot, texture) = interop.slot(&gl_context, &gl, device, width, height)?;
                    slots.push(slot);
                    textures.push(texture);
                }
            }
            let mut state = shared.state.lock().unwrap();
            state.overlays = vec![None; textures.len()];
            state.textures = textures;
            state.size = wanted;
            state.ready = None;
            state.shown = None;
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
        device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(5)) })
            .map_err(|error| format!("waiting for video memory: {error}"))?;
        let slot = &slots[target];
        context
            .render(slot.framebuffer as i32, slot.width as i32, slot.height as i32, slot.flip)
            .map_err(|error| error.to_string())?;
        unsafe { (gl.finish)() };

        // While seeking, mpv redraws the picture it had but reports the seek's target.
        if !mpv.get_property::<bool>("seeking").unwrap_or(false) {
            time = mpv.get_property::<f64>("time-pos").ok().filter(|time| time.is_finite());
        }
        let subtitles = if document.is_none() {
            overlay.clear();
            None
        } else {
            time.and_then(|time| {
                let params = mpv.get_property::<mpv::Node>("video-params").ok();
                let dimensions = mpv.get_property::<mpv::Node>("osd-dimensions").ok();
                let value = |node: &Option<mpv::Node>, key: &str, fallback: i32| {
                    node.as_ref()
                        .and_then(|node| node.get(key))
                        .and_then(mpv::Node::as_i64)
                        .and_then(|v| i32::try_from(v).ok())
                        .unwrap_or(fallback)
                };
                let (width, height) = (slot.width as i32, slot.height as i32);
                overlay.render(
                    document,
                    [
                        width,
                        height,
                        value(&params, "w", width),
                        value(&params, "h", height),
                        value(&dimensions, "mt", 0),
                        value(&dimensions, "mb", 0),
                        value(&dimensions, "ml", 0),
                        value(&dimensions, "mr", 0),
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
