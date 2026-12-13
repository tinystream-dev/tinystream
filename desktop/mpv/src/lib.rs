// SPDX-License-Identifier: AGPL-3.0-or-later

//! A small safe wrapper over libmpv: the client handle, its properties, commands and events, the
//! OpenGL render context and stream callbacks.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fmt;
use std::ptr::{self, NonNull};
use std::sync::{Arc, Mutex};

use mpv_sys::*;

/// An error code from libmpv.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub c_int);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ptr = unsafe { mpv_error_string(self.0) };
        if ptr.is_null() {
            return write!(f, "mpv: error {}", self.0);
        }
        let text = unsafe { CStr::from_ptr(ptr) };
        write!(f, "mpv: {}", text.to_string_lossy())
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

fn check(code: c_int) -> Result<()> {
    if code < 0 { Err(Error(code)) } else { Ok(()) }
}

fn cstring(text: &str) -> Result<CString> {
    CString::new(text).map_err(|_| Error(MPV_ERROR_INVALID_PARAMETER))
}

unsafe fn lossy_cstr(ptr: *const c_char) -> String {
    if ptr.is_null() { String::new() } else { unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned() }
}

/// The core. Dropping the last [`Mpv`] (and every [`RenderContext`] made from it) terminates it.
struct Core {
    handle: NonNull<mpv_handle>,
    /// What mpv may call until it's destroyed: wakeup callbacks and protocols' openers.
    callbacks: Mutex<Vec<Box<dyn Send + Sync>>>,
    /// Held while taking an event: only one thread may wait at once, and the event is only valid
    /// until the next wait.
    events: Mutex<()>,
}

// libmpv's client API is thread-safe.
unsafe impl Send for Core {}
unsafe impl Sync for Core {}

impl Drop for Core {
    fn drop(&mut self) {
        unsafe { mpv_terminate_destroy(self.handle.as_ptr()) };
    }
}

/// A client handle to an mpv core.
#[derive(Clone)]
pub struct Mpv {
    core: Arc<Core>,
}

impl Mpv {
    /// Creates a core with `options` set before it's initialized (the ones that can't change later,
    /// like `vo`), and initializes it. mpv reads no config files and takes no input of its own.
    pub fn new(options: &[(&str, &str)]) -> Result<Mpv> {
        let handle = NonNull::new(unsafe { mpv_create() }).ok_or(Error(MPV_ERROR_NOMEM))?;
        let core = Arc::new(Core { handle, callbacks: Mutex::new(Vec::new()), events: Mutex::new(()) });

        for (name, value) in options {
            let (name, value) = (cstring(name)?, cstring(value)?);
            check(unsafe { mpv_set_option_string(handle.as_ptr(), name.as_ptr(), value.as_ptr()) })?;
        }

        check(unsafe { mpv_initialize(handle.as_ptr()) })?;
        Ok(Mpv { core })
    }

    fn handle(&self) -> *mut mpv_handle {
        self.core.handle.as_ptr()
    }

    /// Runs a command, like `["loadfile", url]`, and waits for it.
    pub fn command(&self, args: &[&str]) -> Result<()> {
        let args = args.iter().map(|arg| cstring(arg)).collect::<Result<Vec<_>>>()?;
        let mut pointers: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(ptr::null());
        check(unsafe { mpv_command(self.handle(), pointers.as_mut_ptr()) })
    }

    /// Runs a command without waiting; its result arrives as [`Event::CommandReply`] with `id`.
    pub fn command_async(&self, id: u64, args: &[&str]) -> Result<()> {
        let args = args.iter().map(|arg| cstring(arg)).collect::<Result<Vec<_>>>()?;
        let mut pointers: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(ptr::null());
        check(unsafe { mpv_command_async(self.handle(), id, pointers.as_mut_ptr()) })
    }

    pub fn set_property(&self, name: &str, value: impl SetProperty) -> Result<()> {
        let name = cstring(name)?;
        value.set(self, &name)
    }

    pub fn get_property<T: GetProperty>(&self, name: &str) -> Result<T> {
        let name = cstring(name)?;
        T::get(self, &name)
    }

    /// Reports changes to a property as [`Event::PropertyChange`] with `id`, starting with its
    /// current value.
    pub fn observe_property(&self, id: u64, name: &str, format: Format) -> Result<()> {
        let name = cstring(name)?;
        check(unsafe { mpv_observe_property(self.handle(), id, name.as_ptr(), format as mpv_format) })
    }

    pub fn unobserve_property(&self, id: u64) -> Result<()> {
        check(unsafe { mpv_unobserve_property(self.handle(), id) })
    }

    /// Sends mpv's log at `level` (like `"warn"`, or `"no"` to stop) as [`Event::Log`].
    pub fn request_log_messages(&self, level: &str) -> Result<()> {
        let level = cstring(level)?;
        check(unsafe { mpv_request_log_messages(self.handle(), level.as_ptr()) })
    }

    /// Waits up to `timeout` seconds (0 to poll, negative to wait forever) for the next event.
    pub fn wait_event(&self, timeout: f64) -> Option<Event> {
        let _waiting = self.core.events.lock().unwrap();
        let event = unsafe { mpv_wait_event(self.handle(), timeout).as_ref()? };
        unsafe { Event::from_raw(event) }
    }

    /// Calls `wake` (from any of mpv's threads) whenever events are waiting. It mustn't call back
    /// into mpv.
    pub fn set_wakeup_callback(&self, wake: impl Fn() + Send + Sync + 'static) {
        unsafe extern "C" fn trampoline(data: *mut c_void) {
            if let Some(wake) = unsafe { (data as *const Box<dyn Fn() + Send + Sync>).as_ref() } {
                wake();
            }
        }

        let wake: Box<Box<dyn Fn() + Send + Sync>> = Box::new(Box::new(wake));
        let data = (&raw const *wake).cast_mut().cast();
        unsafe { mpv_set_wakeup_callback(self.handle(), Some(trampoline), data) };

        // mpv doesn't say when it stops calling the one before, so they all live as long as the
        // core.
        self.core.callbacks.lock().unwrap().push(wake);
    }

    /// Makes `protocol://…` URLs open through `open`, which gets the whole URL and returns the
    /// stream to read, or `None` if it can't be opened.
    pub fn add_protocol(
        &self,
        protocol: &str,
        open: impl Fn(&str) -> Option<Box<dyn Stream>> + Send + Sync + 'static,
    ) -> Result<()> {
        let protocol = cstring(protocol)?;
        let open: Box<Box<Open>> = Box::new(Box::new(open));
        let data = (&raw const *open).cast_mut().cast();
        check(unsafe { mpv_stream_cb_add_ro(self.handle(), protocol.as_ptr(), data, Some(open_stream)) })?;
        self.core.callbacks.lock().unwrap().push(open);
        Ok(())
    }
}

/// The formats a property can be read or observed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Format {
    None = MPV_FORMAT_NONE,
    String = MPV_FORMAT_STRING,
    Flag = MPV_FORMAT_FLAG,
    Int64 = MPV_FORMAT_INT64,
    Double = MPV_FORMAT_DOUBLE,
}

/// A value a property can be set to.
pub trait SetProperty {
    #[doc(hidden)]
    fn set(self, mpv: &Mpv, name: &CStr) -> Result<()>;
}

/// A type a property can be read as.
pub trait GetProperty: Sized {
    #[doc(hidden)]
    fn get(mpv: &Mpv, name: &CStr) -> Result<Self>;
}

macro_rules! plain_property {
    ($type:ty, $format:expr, $raw:ty, $to:expr, $from:expr) => {
        impl SetProperty for $type {
            fn set(self, mpv: &Mpv, name: &CStr) -> Result<()> {
                let mut raw: $raw = $to(self);
                check(unsafe { mpv_set_property(mpv.handle(), name.as_ptr(), $format, (&raw mut raw).cast()) })
            }
        }

        impl GetProperty for $type {
            fn get(mpv: &Mpv, name: &CStr) -> Result<Self> {
                let mut raw: $raw = Default::default();
                check(unsafe { mpv_get_property(mpv.handle(), name.as_ptr(), $format, (&raw mut raw).cast()) })?;
                Ok($from(raw))
            }
        }
    };
}

plain_property!(bool, MPV_FORMAT_FLAG, c_int, c_int::from, |raw| raw != 0);
plain_property!(i64, MPV_FORMAT_INT64, i64, |value| value, |raw| raw);
plain_property!(f64, MPV_FORMAT_DOUBLE, f64, |value| value, |raw| raw);

impl SetProperty for &str {
    fn set(self, mpv: &Mpv, name: &CStr) -> Result<()> {
        let value = cstring(self)?;
        check(unsafe { mpv_set_property_string(mpv.handle(), name.as_ptr(), value.as_ptr()) })
    }
}

impl SetProperty for String {
    fn set(self, mpv: &Mpv, name: &CStr) -> Result<()> {
        self.as_str().set(mpv, name)
    }
}

impl GetProperty for String {
    fn get(mpv: &Mpv, name: &CStr) -> Result<Self> {
        let mut raw: *mut c_char = ptr::null_mut();
        check(unsafe { mpv_get_property(mpv.handle(), name.as_ptr(), MPV_FORMAT_STRING, (&raw mut raw).cast()) })?;
        if raw.is_null() {
            return Err(Error(MPV_ERROR_PROPERTY_UNAVAILABLE));
        }
        let value = unsafe { CStr::from_ptr(raw) }.to_string_lossy().into_owned();
        unsafe { mpv_free(raw.cast()) };
        Ok(value)
    }
}

/// A structured value, like `track-list` or `demuxer-cache-state`.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    None,
    String(String),
    Flag(bool),
    Int64(i64),
    Double(f64),
    Array(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    unsafe fn from_raw(node: &mpv_node) -> Node {
        unsafe {
            match node.format {
                MPV_FORMAT_STRING => {
                    if node.u.string.is_null() {
                        Node::None
                    } else {
                        Node::String(lossy_cstr(node.u.string))
                    }
                },
                MPV_FORMAT_FLAG => Node::Flag(node.u.flag != 0),
                MPV_FORMAT_INT64 => Node::Int64(node.u.int64),
                MPV_FORMAT_DOUBLE => Node::Double(node.u.double_),
                MPV_FORMAT_NODE_ARRAY | MPV_FORMAT_NODE_MAP => {
                    let Some(list) = node.u.list.as_ref() else {
                        return Node::None;
                    };
                    if list.num <= 0 {
                        return if node.format == MPV_FORMAT_NODE_ARRAY {
                            Node::Array(Vec::new())
                        } else {
                            Node::Map(Vec::new())
                        };
                    }
                    let Ok(len) = usize::try_from(list.num) else {
                        return Node::None;
                    };
                    if list.values.is_null() {
                        return Node::None;
                    }
                    let values = std::slice::from_raw_parts(list.values, len);
                    if node.format == MPV_FORMAT_NODE_ARRAY {
                        Node::Array(values.iter().map(|value| Node::from_raw(value)).collect())
                    } else {
                        if list.keys.is_null() {
                            return Node::None;
                        }
                        let keys = std::slice::from_raw_parts(list.keys, values.len());
                        Node::Map(
                            keys.iter()
                                .zip(values)
                                .filter(|(key, _)| !key.is_null())
                                .map(|(&key, value)| (lossy_cstr(key), Node::from_raw(value)))
                                .collect(),
                        )
                    }
                },
                _ => Node::None,
            }
        }
    }

    /// The value under `key`, in a map.
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Node::Double(value) => Some(value),
            Node::Int64(value) => Some(value as f64),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Node::Int64(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Node::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Node::Flag(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> &[Node] {
        match self {
            Node::Array(values) => values,
            _ => &[],
        }
    }
}

impl GetProperty for Node {
    fn get(mpv: &Mpv, name: &CStr) -> Result<Self> {
        let mut raw = mpv_node { u: mpv_node_u { int64: 0 }, format: MPV_FORMAT_NONE };
        check(unsafe { mpv_get_property(mpv.handle(), name.as_ptr(), MPV_FORMAT_NODE, (&raw mut raw).cast()) })?;
        let node = unsafe { Node::from_raw(&raw) };
        unsafe { mpv_free_node_contents(&mut raw) };
        Ok(node)
    }
}

/// A property's value in an event.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Unavailable, or observed with [`Format::None`].
    None,
    String(String),
    Flag(bool),
    Int64(i64),
    Double(f64),
}

impl Value {
    unsafe fn from_raw(format: mpv_format, data: *mut c_void) -> Value {
        if data.is_null() {
            return Value::None;
        }
        unsafe {
            match format {
                MPV_FORMAT_STRING => {
                    let string = *(data as *const *const c_char);
                    if string.is_null() { Value::None } else { Value::String(lossy_cstr(string)) }
                },
                MPV_FORMAT_FLAG => Value::Flag(*(data as *const c_int) != 0),
                MPV_FORMAT_INT64 => Value::Int64(*(data as *const i64)),
                MPV_FORMAT_DOUBLE => Value::Double(*(data as *const f64)),
                _ => Value::None,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Eof,
    Stop,
    Quit,
    Error(Error),
    Redirect,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Shutdown,
    Log {
        prefix: String,
        level: String,
        text: String,
    },
    CommandReply {
        id: u64,
        result: Result<()>,
    },
    StartFile,
    EndFile(EndReason),
    FileLoaded,
    VideoReconfig,
    AudioReconfig,
    Seek,
    PlaybackRestart,
    PropertyChange {
        id: u64,
        name: String,
        value: Value,
    },
    /// Events were dropped because nobody took them.
    QueueOverflow,
    /// Anything else mpv sends, by its `mpv_event_id`.
    Other(c_int),
}

impl Event {
    unsafe fn from_raw(event: &mpv_event) -> Option<Event> {
        Some(match event.event_id {
            MPV_EVENT_NONE => return None,
            MPV_EVENT_SHUTDOWN => Event::Shutdown,
            MPV_EVENT_LOG_MESSAGE => {
                let message = unsafe { (event.data as *const mpv_event_log_message).as_ref()? };
                Event::Log {
                    prefix: unsafe { lossy_cstr(message.prefix) },
                    level: unsafe { lossy_cstr(message.level) },
                    text: unsafe { lossy_cstr(message.text) },
                }
            },
            MPV_EVENT_COMMAND_REPLY => Event::CommandReply { id: event.reply_userdata, result: check(event.error) },
            MPV_EVENT_START_FILE => Event::StartFile,
            MPV_EVENT_END_FILE => {
                let end = unsafe { (event.data as *const mpv_event_end_file).as_ref()? };
                Event::EndFile(match end.reason {
                    MPV_END_FILE_REASON_EOF => EndReason::Eof,
                    MPV_END_FILE_REASON_STOP => EndReason::Stop,
                    MPV_END_FILE_REASON_QUIT => EndReason::Quit,
                    MPV_END_FILE_REASON_REDIRECT => EndReason::Redirect,
                    _ => EndReason::Error(Error(end.error)),
                })
            },
            MPV_EVENT_FILE_LOADED => Event::FileLoaded,
            MPV_EVENT_VIDEO_RECONFIG => Event::VideoReconfig,
            MPV_EVENT_AUDIO_RECONFIG => Event::AudioReconfig,
            MPV_EVENT_SEEK => Event::Seek,
            MPV_EVENT_PLAYBACK_RESTART => Event::PlaybackRestart,
            MPV_EVENT_PROPERTY_CHANGE => {
                let property = unsafe { (event.data as *const mpv_event_property).as_ref()? };
                Event::PropertyChange {
                    id: event.reply_userdata,
                    name: unsafe { lossy_cstr(property.name) },
                    value: unsafe { Value::from_raw(property.format, property.data) },
                }
            },
            MPV_EVENT_QUEUE_OVERFLOW => Event::QueueOverflow,
            other => Event::Other(other),
        })
    }
}

/// A stream mpv reads through [`Mpv::add_protocol`], on its own threads.
pub trait Stream: Send {
    /// Reads into `buf`, blocking until at least a byte is there; 0 is the end of the stream.
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize>;

    /// Moves to `offset` from the start, returning it.
    fn seek(&mut self, offset: u64) -> std::io::Result<u64>;

    /// The stream's length, if it's known.
    fn size(&mut self) -> Option<u64>;

    /// Whether [`Stream::seek`] works. mpv only seeks a stream that can't within what it has
    /// cached.
    fn seekable(&self) -> bool {
        true
    }

    /// Something that makes a blocked [`Stream::read`] return early (with an error), called from
    /// another thread when mpv gives up on the stream.
    fn canceler(&self) -> Option<Box<dyn Fn() + Send + Sync>> {
        None
    }
}

type Open = dyn Fn(&str) -> Option<Box<dyn Stream>> + Send + Sync;

struct Cookie {
    stream: Box<dyn Stream>,
    cancel: Option<Box<dyn Fn() + Send + Sync>>,
}

unsafe extern "C" fn open_stream(user_data: *mut c_void, uri: *mut c_char, info: *mut mpv_stream_cb_info) -> c_int {
    if user_data.is_null() || uri.is_null() || info.is_null() {
        return MPV_ERROR_INVALID_PARAMETER;
    }
    let open = unsafe { &*(user_data as *const Box<Open>) };
    let uri = unsafe { CStr::from_ptr(uri) }.to_string_lossy();

    let Some(stream) = open(&uri) else {
        return MPV_ERROR_LOADING_FAILED;
    };

    let cancel = stream.canceler();
    let seekable = stream.seekable();
    let cookie = Box::into_raw(Box::new(Cookie { stream, cancel }));

    unsafe {
        *info = mpv_stream_cb_info {
            cookie: cookie.cast(),
            read_fn: Some(read_stream),
            seek_fn: if seekable { Some(seek_stream) } else { None },
            size_fn: Some(stream_size),
            close_fn: Some(close_stream),
            cancel_fn: Some(cancel_stream),
        };
    }

    0
}

// mpv calls `cancel_fn` from another thread while a read may be running, so each function reaches
// only its own field of the cookie.

unsafe extern "C" fn read_stream(cookie: *mut c_void, buf: *mut c_char, size: u64) -> i64 {
    if cookie.is_null() {
        return -1;
    }
    if size == 0 {
        return 0;
    }
    if buf.is_null() {
        return -1;
    }
    let Ok(len) = isize::try_from(size).map(|len| len as usize) else {
        return -1;
    };
    let stream = unsafe { &mut (*(cookie as *mut Cookie)).stream };
    let buf = unsafe { std::slice::from_raw_parts_mut(buf.cast::<u8>(), len) };
    stream.read(buf).ok().and_then(|read| i64::try_from(read).ok()).unwrap_or(-1)
}

unsafe extern "C" fn seek_stream(cookie: *mut c_void, offset: i64) -> i64 {
    if cookie.is_null() {
        return MPV_ERROR_GENERIC as i64;
    }
    let stream = unsafe { &mut (*(cookie as *mut Cookie)).stream };
    let Ok(offset) = u64::try_from(offset) else {
        return MPV_ERROR_GENERIC as i64;
    };
    stream.seek(offset).ok().and_then(|position| i64::try_from(position).ok()).unwrap_or(MPV_ERROR_GENERIC as i64)
}

unsafe extern "C" fn stream_size(cookie: *mut c_void) -> i64 {
    if cookie.is_null() {
        return MPV_ERROR_GENERIC as i64;
    }
    let stream = unsafe { &mut (*(cookie as *mut Cookie)).stream };
    stream.size().map_or(MPV_ERROR_UNSUPPORTED as i64, |size| i64::try_from(size).unwrap_or(MPV_ERROR_GENERIC as i64))
}

unsafe extern "C" fn cancel_stream(cookie: *mut c_void) {
    if cookie.is_null() {
        return;
    }
    if let Some(cancel) = unsafe { &(*(cookie as *const Cookie)).cancel } {
        cancel();
    }
}

unsafe extern "C" fn close_stream(cookie: *mut c_void) {
    if cookie.is_null() {
        return;
    }
    drop(unsafe { Box::from_raw(cookie as *mut Cookie) });
}

/// What [`RenderContext::new_gl`] needs.
pub struct GlInit<'a> {
    /// Looks up an OpenGL function in the context that's current, like `eglGetProcAddress`.
    pub get_proc_address: &'a dyn Fn(&CStr) -> *mut c_void,
    /// A DRM render node for VA-API to decode on: the one of the GPU the context is on. mpv keeps
    /// using it, so it must stay open as long as the [`RenderContext`].
    pub drm_render_fd: Option<c_int>,
}

/// mpv's renderer, drawing video into the app's OpenGL framebuffers. Everything on it, dropping it
/// too, has to happen on the thread with its OpenGL context current.
pub struct RenderContext {
    context: NonNull<mpv_render_context>,
    // Both are read by mpv after creation; the core outlives the context.
    _drm: Box<mpv_opengl_drm_params_v2>,
    update: Option<Box<Box<dyn Fn() + Send + Sync>>>,
    _core: Arc<Core>,
}

unsafe impl Send for RenderContext {}

impl RenderContext {
    /// Creates the renderer on the OpenGL context that's current. Use only one per core, with `vo`
    /// set to `libmpv`.
    pub fn new_gl(mpv: &Mpv, init: GlInit<'_>) -> Result<RenderContext> {
        unsafe extern "C" fn get_proc_address(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
            if ctx.is_null() || name.is_null() {
                return ptr::null_mut();
            }
            let lookup = unsafe { &*(ctx as *const &dyn Fn(&CStr) -> *mut c_void) };
            lookup(unsafe { CStr::from_ptr(name) })
        }

        let mut opengl = mpv_opengl_init_params {
            get_proc_address: Some(get_proc_address),
            get_proc_address_ctx: (&raw const init.get_proc_address).cast_mut().cast(),
        };

        let mut drm = Box::new(mpv_opengl_drm_params_v2 {
            fd: -1,
            crtc_id: -1,
            connector_id: -1,
            atomic_request_ptr: ptr::null_mut(),
            render_fd: init.drm_render_fd.unwrap_or(-1),
        });

        let mut params = vec![
            mpv_render_param {
                type_: MPV_RENDER_PARAM_API_TYPE,
                data: MPV_RENDER_API_TYPE_OPENGL.as_ptr().cast_mut().cast(),
            },
            mpv_render_param { type_: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS, data: (&raw mut opengl).cast() },
        ];

        if init.drm_render_fd.is_some() {
            params.push(mpv_render_param { type_: MPV_RENDER_PARAM_DRM_DISPLAY_V2, data: (&raw mut *drm).cast() });
        }

        params.push(mpv_render_param { type_: MPV_RENDER_PARAM_INVALID, data: ptr::null_mut() });

        let mut context = ptr::null_mut();
        check(unsafe { mpv_render_context_create(&mut context, mpv.handle(), params.as_mut_ptr()) })?;

        Ok(RenderContext {
            context: NonNull::new(context).ok_or(Error(MPV_ERROR_GENERIC))?,
            _drm: drm,
            update: None,
            _core: mpv.core.clone(),
        })
    }

    /// Calls `update` (from any of mpv's threads) when there's a new frame to render. It mustn't
    /// call back into mpv; wake the render thread instead, which then calls
    /// [`RenderContext::update`].
    pub fn set_update_callback(&mut self, update: impl Fn() + Send + Sync + 'static) {
        unsafe extern "C" fn trampoline(data: *mut c_void) {
            if let Some(update) = unsafe { (data as *const Box<dyn Fn() + Send + Sync>).as_ref() } {
                update();
            }
        }

        let update: Box<Box<dyn Fn() + Send + Sync>> = Box::new(Box::new(update));
        let data = (&raw const *update).cast_mut().cast();
        // mpv calls it under a lock it takes here too, so the one before is done with after this.
        unsafe { mpv_render_context_set_update_callback(self.context.as_ptr(), Some(trampoline), data) };
        self.update = Some(update);
    }

    /// Whether a new frame is waiting to be rendered.
    pub fn update(&self) -> bool {
        unsafe { mpv_render_context_update(self.context.as_ptr()) & MPV_RENDER_UPDATE_FRAME != 0 }
    }

    /// Renders the current frame into framebuffer `fbo` (0 for the default one) of `width` by
    /// `height`, upside down when `flip` (for the default framebuffer).
    pub fn render(&self, fbo: i32, width: i32, height: i32, flip: bool) -> Result<()> {
        let mut target = mpv_opengl_fbo { fbo, w: width, h: height, internal_format: 0 };
        let mut flip = c_int::from(flip);
        let mut params = [
            mpv_render_param { type_: MPV_RENDER_PARAM_OPENGL_FBO, data: (&raw mut target).cast() },
            mpv_render_param { type_: MPV_RENDER_PARAM_FLIP_Y, data: (&raw mut flip).cast() },
            mpv_render_param { type_: MPV_RENDER_PARAM_INVALID, data: ptr::null_mut() },
        ];
        check(unsafe { mpv_render_context_render(self.context.as_ptr(), params.as_mut_ptr()) })
    }

    /// Tells mpv the rendered frame reached the screen, for its timing.
    pub fn report_swap(&self) {
        unsafe { mpv_render_context_report_swap(self.context.as_ptr()) };
    }
}

impl Drop for RenderContext {
    fn drop(&mut self) {
        // The update callback, the DRM parameters and the core are dropped after.
        unsafe { mpv_render_context_free(self.context.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_from_raw_handles_null_pointers_and_empty_lists() {
        let null_string = mpv_node { u: mpv_node_u { string: ptr::null_mut() }, format: MPV_FORMAT_STRING };
        assert_eq!(unsafe { Node::from_raw(&null_string) }, Node::None);

        let text = CString::new("hello").unwrap();
        let valid_string = mpv_node { u: mpv_node_u { string: text.as_ptr().cast_mut() }, format: MPV_FORMAT_STRING };
        assert_eq!(unsafe { Node::from_raw(&valid_string) }, Node::String("hello".into()));

        let null_array = mpv_node { u: mpv_node_u { list: ptr::null_mut() }, format: MPV_FORMAT_NODE_ARRAY };
        assert_eq!(unsafe { Node::from_raw(&null_array) }, Node::None);

        let mut empty_list = mpv_node_list { num: 0, values: ptr::null_mut(), keys: ptr::null_mut() };
        let empty_array = mpv_node { u: mpv_node_u { list: &raw mut empty_list }, format: MPV_FORMAT_NODE_ARRAY };
        assert_eq!(unsafe { Node::from_raw(&empty_array) }, Node::Array(Vec::new()));

        let empty_map = mpv_node { u: mpv_node_u { list: &raw mut empty_list }, format: MPV_FORMAT_NODE_MAP };
        assert_eq!(unsafe { Node::from_raw(&empty_map) }, Node::Map(Vec::new()));

        let mut missing_values_list = mpv_node_list { num: 1, values: ptr::null_mut(), keys: ptr::null_mut() };
        let missing_values =
            mpv_node { u: mpv_node_u { list: &raw mut missing_values_list }, format: MPV_FORMAT_NODE_ARRAY };
        assert_eq!(unsafe { Node::from_raw(&missing_values) }, Node::None);

        let mut values = [mpv_node { u: mpv_node_u { int64: 7 }, format: MPV_FORMAT_INT64 }];
        let mut missing_keys_list = mpv_node_list { num: 1, values: values.as_mut_ptr(), keys: ptr::null_mut() };
        let missing_keys = mpv_node { u: mpv_node_u { list: &raw mut missing_keys_list }, format: MPV_FORMAT_NODE_MAP };
        assert_eq!(unsafe { Node::from_raw(&missing_keys) }, Node::None);

        let key = CString::new("width").unwrap();
        let mut map_values = [
            mpv_node { u: mpv_node_u { int64: 1920 }, format: MPV_FORMAT_INT64 },
            mpv_node { u: mpv_node_u { int64: 1080 }, format: MPV_FORMAT_INT64 },
        ];
        let mut map_keys = [key.as_ptr().cast_mut(), ptr::null_mut()];
        let mut partial_map_list =
            mpv_node_list { num: 2, values: map_values.as_mut_ptr(), keys: map_keys.as_mut_ptr() };
        let partial_map = mpv_node { u: mpv_node_u { list: &raw mut partial_map_list }, format: MPV_FORMAT_NODE_MAP };
        assert_eq!(unsafe { Node::from_raw(&partial_map) }, Node::Map(vec![("width".into(), Node::Int64(1920))]));
    }

    #[test]
    fn value_from_raw_handles_null_pointers() {
        for format in [MPV_FORMAT_STRING, MPV_FORMAT_FLAG, MPV_FORMAT_INT64, MPV_FORMAT_DOUBLE] {
            assert_eq!(unsafe { Value::from_raw(format, ptr::null_mut()) }, Value::None);
        }

        let mut null_inner: *const c_char = ptr::null();
        assert_eq!(unsafe { Value::from_raw(MPV_FORMAT_STRING, (&raw mut null_inner).cast()) }, Value::None);

        let text = CString::new("ok").unwrap();
        let mut valid_inner: *const c_char = text.as_ptr();
        assert_eq!(
            unsafe { Value::from_raw(MPV_FORMAT_STRING, (&raw mut valid_inner).cast()) },
            Value::String("ok".into())
        );

        let mut number: i64 = 42;
        assert_eq!(unsafe { Value::from_raw(MPV_FORMAT_INT64, (&raw mut number).cast()) }, Value::Int64(42));
    }

    #[test]
    fn event_from_raw_handles_null_data() {
        for event_id in [MPV_EVENT_LOG_MESSAGE, MPV_EVENT_END_FILE, MPV_EVENT_PROPERTY_CHANGE] {
            let raw = mpv_event { event_id, error: 0, reply_userdata: 1, data: ptr::null_mut() };
            assert_eq!(unsafe { Event::from_raw(&raw) }, None);
        }

        let mut log = mpv_event_log_message {
            prefix: ptr::null(),
            level: ptr::null(),
            text: ptr::null(),
            log_level: MPV_LOG_LEVEL_WARN,
        };
        let log_event =
            mpv_event { event_id: MPV_EVENT_LOG_MESSAGE, error: 0, reply_userdata: 0, data: (&raw mut log).cast() };
        assert_eq!(
            unsafe { Event::from_raw(&log_event) },
            Some(Event::Log { prefix: String::new(), level: String::new(), text: String::new() })
        );

        let name = CString::new("pause").unwrap();
        let mut property = mpv_event_property { name: name.as_ptr(), format: MPV_FORMAT_FLAG, data: ptr::null_mut() };
        let prop_event = mpv_event {
            event_id: MPV_EVENT_PROPERTY_CHANGE,
            error: 0,
            reply_userdata: 9,
            data: (&raw mut property).cast(),
        };
        assert_eq!(
            unsafe { Event::from_raw(&prop_event) },
            Some(Event::PropertyChange { id: 9, name: "pause".into(), value: Value::None })
        );
    }

    struct StubStream {
        read_result: std::io::Result<usize>,
        read_calls: Arc<std::sync::atomic::AtomicUsize>,
        seek_result: std::io::Result<u64>,
        size_result: Option<u64>,
    }

    impl Stream for StubStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.read_calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            match &self.read_result {
                Ok(count) => {
                    let written = (*count).min(buf.len());
                    buf[..written].fill(0x5A);
                    Ok(*count)
                },
                Err(error) => Err(std::io::Error::new(error.kind(), error.to_string())),
            }
        }

        fn seek(&mut self, _offset: u64) -> std::io::Result<u64> {
            match &self.seek_result {
                Ok(position) => Ok(*position),
                Err(error) => Err(std::io::Error::new(error.kind(), error.to_string())),
            }
        }

        fn size(&mut self) -> Option<u64> {
            self.size_result
        }
    }

    #[test]
    fn stream_callbacks_guard_null_zero_and_overflow_boundaries() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        assert_eq!(unsafe { read_stream(ptr::null_mut(), ptr::null_mut(), 8) }, -1);
        assert_eq!(unsafe { seek_stream(ptr::null_mut(), 0) }, MPV_ERROR_GENERIC as i64);
        assert_eq!(unsafe { stream_size(ptr::null_mut()) }, MPV_ERROR_GENERIC as i64);

        let read_calls = Arc::new(AtomicUsize::new(0));
        let cookie = Box::into_raw(Box::new(Cookie {
            stream: Box::new(StubStream {
                read_result: Ok(4),
                read_calls: Arc::clone(&read_calls),
                seek_result: Ok(u64::MAX),
                size_result: Some(i64::MAX as u64 + 1),
            }),
            cancel: None,
        }))
        .cast::<c_void>();

        assert_eq!(unsafe { read_stream(cookie, ptr::null_mut(), 0) }, 0);
        assert_eq!(read_calls.load(Ordering::Relaxed), 0);
        assert_eq!(unsafe { read_stream(cookie, ptr::null_mut(), 4) }, -1);
        assert_eq!(read_calls.load(Ordering::Relaxed), 0);

        let mut buf = [0 as c_char; 8];
        assert_eq!(unsafe { read_stream(cookie, buf.as_mut_ptr(), u64::MAX) }, -1);
        assert_eq!(read_calls.load(Ordering::Relaxed), 0);
        assert_eq!(unsafe { read_stream(cookie, buf.as_mut_ptr(), 4) }, 4);
        assert_eq!(read_calls.load(Ordering::Relaxed), 1);
        assert_eq!(&buf[..4], &[0x5A as c_char; 4]);

        assert_eq!(unsafe { seek_stream(cookie, -1) }, MPV_ERROR_GENERIC as i64);
        assert_eq!(unsafe { seek_stream(cookie, 16) }, MPV_ERROR_GENERIC as i64);
        assert_eq!(unsafe { stream_size(cookie) }, MPV_ERROR_GENERIC as i64);

        unsafe { close_stream(cookie) };

        let oversized_read_cookie = Box::into_raw(Box::new(Cookie {
            stream: Box::new(StubStream {
                read_result: Ok(usize::MAX),
                read_calls: Arc::new(AtomicUsize::new(0)),
                seek_result: Ok(i64::MAX as u64),
                size_result: Some(i64::MAX as u64),
            }),
            cancel: None,
        }))
        .cast::<c_void>();

        if u64::try_from(usize::MAX).is_ok_and(|value| i64::try_from(value).is_err()) {
            assert_eq!(unsafe { read_stream(oversized_read_cookie, buf.as_mut_ptr(), 4) }, -1);
        }
        assert_eq!(unsafe { seek_stream(oversized_read_cookie, 0) }, i64::MAX);
        assert_eq!(unsafe { stream_size(oversized_read_cookie) }, i64::MAX);

        unsafe { close_stream(oversized_read_cookie) };

        let unknown_size_cookie = Box::into_raw(Box::new(Cookie {
            stream: Box::new(StubStream {
                read_result: Ok(0),
                read_calls: Arc::new(AtomicUsize::new(0)),
                seek_result: Ok(0),
                size_result: None,
            }),
            cancel: None,
        }))
        .cast::<c_void>();

        assert_eq!(unsafe { stream_size(unknown_size_cookie) }, MPV_ERROR_UNSUPPORTED as i64);
        unsafe { close_stream(unknown_size_cookie) };
    }
}
