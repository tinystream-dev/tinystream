// SPDX-License-Identifier: AGPL-3.0-or-later

//! One mpv client per player: the options the app always sets, the user's `mpv.conf` under them,
//! what to load for direct play or a transcode, and mpv's events as the player's messages.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mpv::{Event, Format, Mpv, Node, Value};

use super::stream::{self, Opener};
use crate::api::Api;
use crate::platform::SubtitleFrame;
use crate::ui::video::Screen;

/// What the app controls, set again after `mpv.conf` so it can't be overridden.
const FORCED: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    // VA-API on AMD and Intel, NVDEC on NVIDIA through CUDA interop.
    ("hwdec", "auto-safe"),
    // rustyass draws text subtitles (#87), and there's no OSD.
    ("sid", "no"),
    ("secondary-sid", "no"),
    ("sub-auto", "no"),
    ("sub-visibility", "yes"),
    ("osd-level", "0"),
    ("input-default-bindings", "no"),
    ("input-builtin-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("terminal", "no"),
    ("resume-playback", "no"),
    ("save-position-on-quit", "no"),
    // A transcode's timestamps are the file's own, from wherever it started.
    ("rebase-start-time", "no"),
    ("keep-open", "yes"),
    ("idle", "yes"),
    ("audio-client-name", "Cobia"),
    // About a minute ahead and half a minute behind, like the web's BUFFER_AHEAD/KEEP_BEHIND; the
    // byte limits leave room for that at a 4K remux's bitrate.
    ("cache", "yes"),
    ("cache-secs", "60"),
    ("demuxer-readahead-secs", "60"),
    ("demuxer-max-bytes", "800MiB"),
    ("demuxer-max-back-bytes", "400MiB"),
    ("demuxer-seekable-cache", "yes"),
];

/// What plays when there's no `mpv.conf`: mpv's defaults, which integrated GPUs keep up with, and
/// debanding for the gradients anime is full of.
const DEFAULTS: &[(&str, &str)] = &[("deband", "yes")];

/// Where the user's own mpv options go.
pub fn config_file() -> Option<PathBuf> {
    crate::paths::config_dir().map(|dir| dir.join("mpv.conf"))
}

/// What's played: the file as it is, or a transcode to `height` from `start`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    Direct,
    Transcode { height: u32, start: f64 },
}

impl Source {
    /// The server path for media `base` (like `api/media/12`), with `audio` the track to keep.
    pub fn path(self, base: &str, audio: Option<i64>, audio_codec: Option<&str>) -> String {
        match self {
            Source::Direct => format!("{base}/file"),
            Source::Transcode { height, start } => {
                let mut path = format!("{base}/stream?start={start:.3}&video=transcode&height={height}");
                if let Some(audio) = audio {
                    path.push_str(&format!("&audio={audio}"));
                }
                // mpv plays anything, but the transcode's MP4 only carries some codecs as they are.
                let copy = audio_codec
                    .is_some_and(|codec| matches!(codec, "aac" | "ac3" | "eac3" | "opus" | "flac" | "mp3" | "alac"));
                path.push_str(if copy { "&audioMode=copy" } else { "&audioMode=aac" });
                path
            },
        }
    }
}

/// What mpv says, for the player.
#[derive(Debug, Clone)]
pub enum Update {
    /// Where playback is, in the file's own time.
    Time(f64),
    Paused(bool),
    /// Waiting for data (or a seek) rather than playing.
    Waiting(bool),
    /// Playback reached the end of what was loaded.
    Eof(bool),
    /// How far ahead of the playhead is cached, in file time.
    Cached(f64),
    /// The picture's display size changed (`dwidth`/`dheight`).
    Size(i64, i64),
    /// How long the file is, once it's known.
    Duration(f64),
    /// A file is ready, with mpv's audio tracks as (mpv id, FFmpeg stream index).
    Loaded(Vec<(i64, i64)>),
    /// The first frame after loading or seeking is up.
    Restarted,
    /// Loading or playing failed, with why.
    Failed(String),
}

/// Observed property ids.
const TIME: u64 = 1;
const PAUSE: u64 = 2;
const WAITING: u64 = 3;
const SEEKING: u64 = 4;
const EOF: u64 = 5;
const CACHED: u64 = 6;
const WIDTH: u64 = 7;
const HEIGHT: u64 = 8;
const DURATION: u64 = 9;
const PARAMS: u64 = 10;
const DIMENSIONS: u64 = 11;

#[derive(Default)]
struct Observations {
    seeking: bool,
    waiting: bool,
    frame: SubtitleFrame,
}

impl Observations {
    fn property(&mut self, id: u64, value: &Value) {
        let number = |key| match value {
            Value::Node(node) => node.get(key)?.as_i64()?.try_into().ok(),
            _ => None,
        };
        match id {
            PAUSE => self.frame.paused = *value == Value::Flag(true),
            SEEKING => self.seeking = *value == Value::Flag(true),
            WAITING => self.waiting = *value == Value::Flag(true),
            // During a seek mpv reports the target while still drawing the old picture.
            TIME if !self.seeking => {
                self.frame.time = match value {
                    Value::Double(at) if at.is_finite() => Some(*at),
                    _ => None,
                };
            },
            PARAMS => {
                self.frame.width = number("w");
                self.frame.height = number("h");
            },
            DIMENSIONS => self.frame.margins = ["mt", "mb", "ml", "mr"].map(|key| number(key).unwrap_or(0)),
            _ => {},
        }
    }
}

pub struct Engine {
    mpv: Option<Mpv>,
    opener: Option<Opener>,
    alive: Arc<AtomicBool>,
}

impl Engine {
    pub fn new(api: Api, runtime: tokio::runtime::Handle) -> Result<Self, String> {
        Self::with_config(api, runtime, config_file())
    }

    pub(super) fn with_config(
        api: Api,
        runtime: tokio::runtime::Handle,
        config: Option<PathBuf>,
    ) -> Result<Self, String> {
        let mpv = Self::configured(config)?;
        let opener = Opener::new(api, runtime);
        let open = opener.clone();
        mpv.add_protocol(stream::PROTOCOL, move |uri| open.open(uri)).map_err(|error| error.to_string())?;

        Ok(Self { mpv: Some(mpv), opener: Some(opener), alive: Arc::new(AtomicBool::new(true)) })
    }

    pub(crate) fn local() -> Result<Self, String> {
        Ok(Self { mpv: Some(Self::configured(config_file())?), opener: None, alive: Arc::new(AtomicBool::new(true)) })
    }

    fn configured(config: Option<PathBuf>) -> Result<Mpv, String> {
        let mut options: Vec<(&str, String)> = FORCED.iter().map(|&(name, value)| (name, value.to_owned())).collect();
        match config.as_ref().and_then(|file| file.parent()) {
            Some(dir) if config.as_ref().is_some_and(|file| file.is_file()) => {
                options.push(("config", "yes".into()));
                options.push(("config-dir", dir.to_string_lossy().into_owned()));
            },
            _ => options.extend(DEFAULTS.iter().map(|&(name, value)| (name, value.to_owned()))),
        }
        let options: Vec<(&str, &str)> = options.iter().map(|(name, value)| (*name, value.as_str())).collect();
        let mpv = Mpv::new(&options).map_err(|error| error.to_string())?;
        for (name, value) in FORCED {
            if let Err(error) = mpv.set_property(name, *value) {
                tracing::debug!("can't set mpv's {name} again: {error}");
            }
        }

        for (id, name, format) in [
            (SEEKING, "seeking", Format::Flag),
            (PARAMS, "video-params", Format::Node),
            (DIMENSIONS, "osd-dimensions", Format::Node),
            (TIME, "time-pos", Format::Double),
            (PAUSE, "pause", Format::Flag),
            (WAITING, "paused-for-cache", Format::Flag),
            (EOF, "eof-reached", Format::Flag),
            (CACHED, "demuxer-cache-time", Format::Double),
            (WIDTH, "dwidth", Format::Int64),
            (HEIGHT, "dheight", Format::Int64),
            (DURATION, "duration", Format::Double),
        ] {
            mpv.observe_property(id, name, format).map_err(|error| error.to_string())?;
        }
        mpv.request_log_messages("warn").map_err(|error| error.to_string())?;

        Ok(mpv)
    }

    pub fn mpv(&self) -> &Mpv {
        self.mpv.as_ref().expect("live engine")
    }

    /// Whether the engine is still around, for what runs beside it.
    pub fn alive(&self) -> Arc<AtomicBool> {
        self.alive.clone()
    }

    /// What sends mpv's news to `send`, from a thread of its own, until the engine is dropped.
    pub fn listener(
        &self,
        screen: Option<&Arc<Screen>>,
    ) -> impl FnOnce(Box<dyn Fn(Update) + Send>) + Send + 'static + use<> {
        let failure = self.opener.as_ref().map(|opener| opener.failure.clone()).unwrap_or_default();
        let (mpv, alive) = (self.mpv().clone(), self.alive.clone());
        let screen = screen.map(Arc::downgrade).unwrap_or_default();
        move |send| listen(mpv, alive, failure, screen, send)
    }

    /// Plays `path` on the server from `start` seconds.
    pub fn load(&self, path: &str, start: f64, paused: bool) {
        let options = format!("start={start:.3},pause={}", if paused { "yes" } else { "no" });
        self.command(&["loadfile", &stream::url(path), "replace", "-1", &options]);
    }

    /// Plays `file`, kept on this computer, from `start` seconds.
    pub fn load_file(&self, file: &std::path::Path, start: f64, paused: bool) {
        let Ok(url) = url::Url::from_file_path(file) else { return };
        let options = format!("start={start:.3},pause={}", if paused { "yes" } else { "no" });
        self.command(&["loadfile", url.as_str(), "replace", "-1", &options]);
    }

    pub fn frame_step(&self, back: bool) {
        self.command(&[if back { "frame-back-step" } else { "frame-step" }]);
    }

    pub fn seek(&self, to: f64) {
        self.command(&["seek", &format!("{to:.3}"), "absolute"]);
    }

    pub fn bitmap_subtitle(&self, index: Option<i64>) {
        let id = self.mpv().get_property::<Node>("track-list").ok().and_then(|tracks| {
            tracks
                .as_array()
                .iter()
                .find(|track| {
                    track.get("type").and_then(Node::as_str) == Some("sub")
                        && track.get("ff-index").and_then(Node::as_i64) == index
                })
                .and_then(|track| track.get("id").and_then(Node::as_i64))
        });
        match id.filter(|_| index.is_some()) {
            Some(id) => self.set("sid", id),
            None => self.set("sid", "no"),
        }
    }

    pub fn set<T: mpv::SetProperty>(&self, name: &str, value: T) {
        if let Err(error) = self.mpv().set_property(name, value) {
            tracing::debug!("can't set mpv's {name}: {error}");
        }
    }

    /// The cached stretches of file time that can be seeked into without loading anything.
    pub fn seekable(&self) -> Vec<(f64, f64)> {
        let Ok(state) = self.mpv().get_property::<Node>("demuxer-cache-state") else { return Vec::new() };
        let ranges = state.get("seekable-ranges").map(Node::as_array).unwrap_or_default();
        ranges.iter().filter_map(|range| Some((range.get("start")?.as_f64()?, range.get("end")?.as_f64()?))).collect()
    }

    pub(super) fn command(&self, args: &[&str]) {
        if let Err(error) = self.mpv().command_async(0, args) {
            tracing::warn!("mpv {}: {error}", args[0]);
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        if let Some(opener) = &self.opener {
            opener.close();
        }
        let mpv = self.mpv.take().expect("live engine");
        if let Err(error) = std::thread::Builder::new().name("mpv stop".into()).spawn(move || {
            let _ = mpv.command(&["stop"]);
        }) {
            tracing::warn!("can't start mpv shutdown thread: {error}");
        }
    }
}

fn listen(
    mpv: Mpv,
    alive: Arc<AtomicBool>,
    failure: Arc<std::sync::Mutex<Option<String>>>,
    screen: std::sync::Weak<Screen>,
    send: Box<dyn Fn(Update) + Send>,
) {
    let spawned = std::thread::Builder::new().name("mpv events".into()).spawn(move || {
        let (mut width, mut height) = (0, 0);
        let mut time = None;
        let mut sent = Instant::now();
        let mut observed = Observations::default();
        while alive.load(Ordering::Relaxed) {
            let Some(event) = mpv.wait_event(0.25) else {
                // Time moves on its own; it's sent a few times a second rather than every frame.
                if let Some(at) = time.take() {
                    send(Update::Time(at));
                }
                continue;
            };
            let previous = observed.frame;
            match &event {
                Event::PropertyChange { id, value, .. } => observed.property(*id, value),
                Event::Seek => observed.seeking = true,
                Event::StartFile => observed.frame.time = None,
                _ => {},
            }
            match event {
                Event::Shutdown => break,
                Event::PropertyChange { id: TIME, value: Value::Double(at), .. } => {
                    time = Some(at);
                    if sent.elapsed() >= Duration::from_millis(200) {
                        sent = Instant::now();
                        send(Update::Time(at));
                        time = None;
                    }
                },
                Event::PropertyChange { id: PAUSE, value: Value::Flag(paused), .. } => send(Update::Paused(paused)),
                Event::PropertyChange { id: WAITING | SEEKING, .. } => {
                    send(Update::Waiting(observed.waiting || observed.seeking));
                },
                Event::PropertyChange { id: EOF, value, .. } => send(Update::Eof(value == Value::Flag(true))),
                Event::PropertyChange { id: CACHED, value: Value::Double(at), .. } => send(Update::Cached(at)),
                Event::PropertyChange { id: DURATION, value: Value::Double(length), .. } => {
                    send(Update::Duration(length))
                },
                Event::PropertyChange { id: WIDTH | HEIGHT, name, value, .. } => {
                    let value = if let Value::Int64(value) = value { value } else { 0 };
                    if name == "dwidth" {
                        width = value
                    } else {
                        height = value
                    }
                    if width > 0 && height > 0 {
                        send(Update::Size(width, height));
                    }
                },
                Event::FileLoaded => {
                    *failure.lock().unwrap() = None;
                    send(Update::Loaded(audio_tracks(&mpv)));
                },
                Event::PlaybackRestart => {
                    if let Ok(decoder) = mpv.get_property::<String>("hwdec-current") {
                        tracing::debug!("decoding with {decoder}");
                    }
                    if let Ok(at) = mpv.get_property::<f64>("time-pos") {
                        observed.seeking = mpv.get_property::<bool>("seeking").unwrap_or(false);
                        observed.property(TIME, &Value::Double(at));
                        send(Update::Time(at));
                    }
                    send(Update::Restarted);
                },
                Event::EndFile(mpv::EndReason::Error(error)) => {
                    let why = failure.lock().unwrap().take().unwrap_or_else(|| error.to_string());
                    send(Update::Failed(why));
                },
                Event::Log { prefix, level, text } => {
                    let text = text.trim_end();
                    match level.as_str() {
                        "fatal" | "error" => tracing::warn!("mpv {prefix}: {text}"),
                        _ => tracing::debug!("mpv {prefix}: {text}"),
                    }
                },
                _ => {},
            }
            if observed.frame != previous
                && let Some(screen) = screen.upgrade()
            {
                screen.subtitle_frame(observed.frame);
            }
        }
    });
    if let Err(error) = spawned {
        tracing::error!("can't follow mpv: {error}");
    }
}

/// mpv's audio tracks, as (its id, the FFmpeg stream index the server's `index` is).
fn audio_tracks(mpv: &Mpv) -> Vec<(i64, i64)> {
    let Ok(tracks) = mpv.get_property::<Node>("track-list") else { return Vec::new() };
    tracks
        .as_array()
        .iter()
        .filter(|track| track.get("type").and_then(Node::as_str) == Some("audio"))
        .filter_map(|track| Some((track.get("id")?.as_i64()?, track.get("ff-index")?.as_i64()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_the_engine_cancels_a_stream_before_headers_arrive() {
        use tokio::io::AsyncReadExt;
        use tokio::net::TcpListener;

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let origin = format!("http://{}/", listener.local_addr().unwrap()).parse().unwrap();
        let (started, request) = std::sync::mpsc::channel();
        let server = runtime.spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut headers = Vec::new();
            while !headers.ends_with(b"\r\n\r\n") {
                headers.push(socket.read_u8().await.unwrap());
            }
            started.send(()).unwrap();
            tokio::time::timeout(Duration::from_secs(3), socket.read_u8()).await
        });
        let engine = Engine::with_config(Api::new(origin, None).unwrap(), runtime.handle().clone(), None).unwrap();
        engine.load("api/media/1/file", 0.0, true);
        request.recv_timeout(Duration::from_secs(3)).unwrap();

        let before = Instant::now();
        drop(engine);
        assert!(before.elapsed() < Duration::from_secs(1), "the UI waited for mpv to stop");
        let error = runtime.block_on(server).unwrap().expect("the client left the request open").unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn subtitle_clock_holds_the_picture_during_a_seek() {
        let mut state = Observations::default();
        state.property(TIME, &Value::Double(3.0));
        state.property(SEEKING, &Value::Flag(true));
        state.property(TIME, &Value::Double(10.0));
        state.property(TIME, &Value::None);
        assert_eq!(state.frame.time, Some(3.0));
        state.property(SEEKING, &Value::Flag(false));
        state.property(TIME, &Value::Double(10.04));
        assert_eq!(state.frame.time, Some(10.04));
        state.property(TIME, &Value::Double(f64::NAN));
        assert_eq!(state.frame.time, None);
    }

    #[test]
    fn subtitle_layout_drops_missing_or_invalid_dimensions() {
        let mut state = Observations::default();
        let map = |fields: &[(&str, i64)]| {
            Value::Node(Node::Map(fields.iter().map(|&(key, n)| (key.to_owned(), Node::Int64(n))).collect()))
        };
        state.property(PARAMS, &map(&[("w", 640), ("h", 360)]));
        state.property(DIMENSIONS, &map(&[("mt", 4), ("ml", 2), ("mb", 6), ("mr", 8)]));
        assert_eq!((state.frame.width, state.frame.height), (Some(640), Some(360)));
        assert_eq!(state.frame.margins, [4, 6, 2, 8]);
        state.property(PARAMS, &map(&[("w", i64::MAX)]));
        state.property(DIMENSIONS, &Value::None);
        assert_eq!(state.frame, SubtitleFrame::default());
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs a test server, a video with two audio tracks, and a hardware decoder"]
    fn direct_play_seeks_tracks_and_transcodes() {
        use crate::platform::{Current, Desktop};
        use crate::player::{Message, Quality};

        let origin = std::env::var("COBIA_TEST_SERVER").expect("set COBIA_TEST_SERVER").parse().unwrap();
        let token = std::env::var("COBIA_TEST_TOKEN").ok().map(crate::api::Token);
        let id = std::env::var("COBIA_TEST_VIDEO_ID").unwrap_or_else(|_| "1".into()).parse().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let api = Api::new(origin, token).unwrap();
        let data =
            runtime.block_on(api.request::<crate::api::Playback>(crate::api::playback::Variables { id })).unwrap();
        let pb = data.video.unwrap();
        assert!(pb.media.audio.len() >= 2, "the test video needs two audio tracks");
        let audio = pb.media.audio[1].index;
        let engine = Engine::with_config(api.clone(), runtime.handle().clone(), None).unwrap();
        engine.set("volume", 0.0);
        let instance =
            iced_wgpu::wgpu::Instance::new(iced_wgpu::wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = futures::executor::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, _queue) = Current::request_device(&adapter, &Default::default()).unwrap();
        let surface = Current::video(&device, engine.mpv(), Arc::new(|| {})).unwrap();
        surface.resize(320, 180);
        let (send, recv) = std::sync::mpsc::channel();
        engine.listener(None)(Box::new(move |update| {
            let _ = send.send(update);
        }));
        let mut player = crate::player::tests::player();
        player.api = api;
        player.id = id;
        player.base = format!("api/media/{id}");
        player.pb = Some(pb);
        player.engine = Some(engine);
        player.audio = Some(audio);
        let wait = |player: &mut crate::player::Player, at: f64, loading: bool| {
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut loaded = !loading;
            loop {
                assert!(surface.failure().is_none(), "{:?}", surface.failure());
                if surface.frame().is_some() {
                    surface.presented();
                }
                if let Ok(update) = recv.recv_timeout(Duration::from_millis(20)) {
                    if let Update::Failed(error) = &update {
                        panic!("{error}");
                    }
                    if matches!(update, Update::Loaded(_)) {
                        loaded = true;
                    }
                    let restarted = matches!(update, Update::Restarted);
                    player.update(Message::Mpv(update), &mut Vec::new());
                    if restarted && loaded {
                        assert!((player.time - at).abs() < 2.0, "wanted {at}s, got {}s", player.time);
                        return;
                    }
                }
                assert!(Instant::now() < deadline, "playback did not reach {at}s");
            }
        };
        player.play_from(12.0, false);
        wait(&mut player, 12.0, true);
        assert_ne!(player.engine.as_ref().unwrap().mpv().get_property::<String>("hwdec-current").unwrap(), "no");
        player.update(Message::Audio(audio), &mut Vec::new());
        let aid = player.mpv_audio(audio).unwrap();
        assert_eq!(player.engine.as_ref().unwrap().mpv().get_property::<i64>("aid").unwrap(), aid);
        player.update(Message::Seek(50.0), &mut Vec::new());
        wait(&mut player, 50.0, false);
        player.update(Message::Toggle, &mut Vec::new());
        assert!(!player.playing);
        player.update(Message::Quality(Quality::Height(720)), &mut Vec::new());
        wait(&mut player, 50.0, true);
        assert!(player.engine.as_ref().unwrap().mpv().get_property::<bool>("pause").unwrap());
        let deadline = Instant::now() + Duration::from_secs(20);
        while !player.engine.as_ref().unwrap().seekable().iter().any(|&(start, end)| start <= 55.0 && end >= 55.0) {
            assert!(Instant::now() < deadline, "the transcode did not cache 55s");
            std::thread::sleep(Duration::from_millis(20));
        }
        let cached_source = player.source;
        player.update(Message::Seek(55.0), &mut Vec::new());
        assert_eq!(player.source, cached_source, "a cached seek rebuilt the transcode");
        wait(&mut player, 55.0, false);
        player.update(Message::Seek(5.0), &mut Vec::new());
        assert_eq!(player.source, Source::Transcode { height: 720, start: 5.0 });
        wait(&mut player, 5.0, true);
        player.update(Message::Quality(Quality::Auto), &mut Vec::new());
        wait(&mut player, 5.0, true);
        assert_ne!(player.engine.as_ref().unwrap().mpv().get_property::<String>("hwdec-current").unwrap(), "no");
        assert_eq!(
            player.engine.as_ref().unwrap().mpv().get_property::<i64>("aid").unwrap(),
            player.mpv_audio(audio).unwrap()
        );
        player.can_clip = true;
        let at = player.time;
        player.update(Message::MakeClip, &mut Vec::new());
        wait(&mut player, 0.0, true);
        let before = player.time;
        player.update(Message::Editor(super::super::clip::Message::Step(false)), &mut Vec::new());
        let deadline = Instant::now() + Duration::from_secs(5);
        while player.time <= before {
            if surface.frame().is_some() {
                surface.presented();
            }
            if let Ok(update) = recv.recv_timeout(Duration::from_millis(20)) {
                player.update(Message::Mpv(update), &mut Vec::new());
            }
            assert!(Instant::now() < deadline, "frame stepping did not advance the preview");
        }
        player.update(Message::Editor(super::super::clip::Message::Close), &mut Vec::new());
        wait(&mut player, at, true);
        assert!(!player.playing);
    }

    #[test]
    fn user_config_tunes_picture_without_overriding_playback() {
        let dir = crate::test_support::Directory::new("mpv-config");
        let config = dir.0.join("mpv.conf");
        std::fs::write(
            &config,
            "vo=null\nsid=auto\nosd-level=3\ninput-default-bindings=yes\nrebase-start-time=yes\ndeband=no\n",
        )
        .unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let api = Api::new("http://127.0.0.1/".parse().unwrap(), None).unwrap();
        let engine = Engine::with_config(api, runtime.handle().clone(), Some(config)).unwrap();
        assert_eq!(engine.mpv().get_property::<String>("vo").unwrap(), "libmpv");
        assert_eq!(engine.mpv().get_property::<String>("sid").unwrap(), "no");
        assert_eq!(engine.mpv().get_property::<i64>("osd-level").unwrap(), 0);
        assert!(!engine.mpv().get_property::<bool>("input-default-bindings").unwrap());
        assert!(!engine.mpv().get_property::<bool>("rebase-start-time").unwrap());
        assert!(!engine.mpv().get_property::<bool>("deband").unwrap());
    }

    #[test]
    fn mpv_has_every_option_the_app_sets() {
        for &(name, value) in FORCED.iter().chain(DEFAULTS) {
            assert!(Mpv::new(&[(name, value)]).is_ok(), "mpv has no {name}={value}");
        }
    }

    #[test]
    fn transcodes_keep_codecs_mp4_carries() {
        let base = "api/media/12";
        assert_eq!(Source::Direct.path(base, Some(1), Some("truehd")), "api/media/12/file");
        assert_eq!(
            Source::Transcode { height: 720, start: 61.5 }.path(base, Some(2), Some("eac3")),
            "api/media/12/stream?start=61.500&video=transcode&height=720&audio=2&audioMode=copy"
        );
        assert_eq!(
            Source::Transcode { height: 480, start: 0.0 }.path(base, None, Some("dts")),
            "api/media/12/stream?start=0.000&video=transcode&height=480&audioMode=aac"
        );
    }
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires Vulkan/OpenGL external memory; verifies PGS and VobSub without libass"]
    fn embedded_bitmaps_render_by_stream_index_without_libass() {
        use iced_wgpu::wgpu;

        use crate::platform::{Current, Desktop};
        use crate::test_support::texture_pixels;
        let engine = Engine::local().unwrap();
        engine.set("ao", "null");
        engine.set("pause", true);
        assert!(engine.mpv().get_property::<String>("libass-version").is_err());
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = futures::executor::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) = Current::request_device(&adapter, &Default::default()).unwrap();
        let surface = Current::video(&device, engine.mpv(), Arc::new(|| {})).unwrap();
        surface.resize(320, 180);
        engine
            .mpv()
            .command(&[
                "loadfile",
                concat!(env!("CARGO_MANIFEST_DIR"), "/../mpv/tests/data/bitmap.mkv"),
                "replace",
                "-1",
                "pause=yes,start=0.5",
            ])
            .unwrap();
        let wait = |after| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                assert!(surface.failure().is_none(), "{:?}", surface.failure());
                if let Some(frame) = surface.frame() {
                    surface.presented();
                    if frame.id > after {
                        return frame;
                    }
                }
                assert!(Instant::now() < deadline, "bitmap frame didn't arrive");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let mut frame = wait(0);
        let baseline = texture_pixels(&device, &queue, &frame.texture);
        for index in [1, 2] {
            engine.bitmap_subtitle(Some(index));
            let tracks = engine.mpv().get_property::<Node>("track-list").unwrap();
            let id = tracks
                .as_array()
                .iter()
                .find(|track| track.get("ff-index").and_then(Node::as_i64) == Some(index))
                .unwrap()
                .get("id")
                .and_then(Node::as_i64)
                .unwrap();
            assert_eq!(engine.mpv().get_property::<i64>("sid").unwrap(), id);
            engine.mpv().command(&["seek", "0.5", "absolute+exact"]).unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                frame = wait(frame.id);
                let pixels = texture_pixels(&device, &queue, &frame.texture);
                let white = (80..100)
                    .flat_map(|y| (100..200).map(move |x| (y * 320 + x) * 4))
                    .filter(|&i| pixels[i..i + 3].iter().all(|c| *c > 230))
                    .count();
                if white > 1500 {
                    assert_ne!(pixels, baseline);
                    break;
                }
                assert!(Instant::now() < deadline, "bitmap stream {index} didn't draw its rectangle");
            }
            engine.bitmap_subtitle(None);
            assert_eq!(engine.mpv().get_property::<String>("sid").unwrap(), "no");
        }
    }
}
