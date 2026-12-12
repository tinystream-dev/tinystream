// SPDX-License-Identifier: AGPL-3.0-or-later

//! A rendered clip, played through its own mpv with the player's controls, cut down to what a short
//! file needs (`ClipPlayer.tsx`): no tracks, quality, chapters or episodes.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use iced_core::Length::Fill;
use iced_core::keyboard::{Key, Modifiers};
use iced_core::{Alignment, Color, ContentFit, Padding, mouse};
use iced_widget::image::Handle;
use iced_widget::{Element, Stack, Widget, column, container, image, mouse_area, row, space};

use super::controls::Controls;
use super::engine::{Engine, Update};
use super::tracks::Prefs;
use super::view::{chrome_button, clock, downwards, hud_view, media_spinner, volume_control};
use super::{HudKind, IDLE, timeline};
use crate::api::Api;
use crate::app::{Effect, Message as AppMessage};
use crate::ui::Look;
use crate::ui::icon::Icon;
use crate::ui::text::{self as type_, text};
use crate::ui::video::{Screen, video};

/// How long the controls stay after the pointer stops, here (`2000` in `ClipPlayer.tsx`).
const CLIP_IDLE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub enum Message {
    Mpv(Update),
    Tick,
    Toggle,
    Seek(f64),
    Drag(f64),
    SeekBy(f64),
    Volume(f64),
    Mute,
    VolumeHover(bool),
    Poke,
    Fullscreen,
    PictureInPicture,
}

/// What the clip player asks of whatever holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    Fullscreen,
    PictureInPicture,
}

pub struct ClipPlayer {
    engine: Option<Engine>,
    screen: Option<Arc<Screen>>,
    /// Where the volume is remembered; a preview that starts muted leaves it alone.
    prefs: Option<Prefs>,
    pub pip: bool,
    pub playing: bool,
    pub time: f64,
    pub duration: f64,
    cached: f64,
    pub waiting: bool,
    pub started: bool,
    pub error: Option<String>,
    controls: Controls,
    aspect: Option<f32>,
}

impl ClipPlayer {
    /// Starts playing the file at `path` on the server (a clip's `file`), muted for a preview.
    /// `wrap` makes the player's messages the app's, from mpv's own threads.
    pub fn new(
        api: Api,
        runtime: Option<tokio::runtime::Handle>,
        path: &str,
        muted: bool,
        (server, user): (u64, i64),
        wrap: Arc<dyn Fn(Message) -> AppMessage + Send + Sync>,
        effects: &mut Vec<Effect>,
    ) -> Self {
        let engine = runtime.and_then(|runtime| {
            Engine::new(api, runtime).inspect_err(|error| tracing::error!("can't start mpv: {error}")).ok()
        });
        let prefs = Prefs::load(server, user);
        let mut player = Self {
            screen: engine.as_ref().map(|engine| Screen::new(engine.mpv.clone())),
            error: engine.is_none().then(|| "the video player couldn't start".to_owned()),
            engine,
            controls: Controls::new(&prefs, muted),
            prefs: (!muted).then_some(prefs),
            pip: false,
            playing: true,
            time: 0.0,
            duration: 0.0,
            cached: 0.0,
            waiting: true,
            started: false,
            aspect: None,
        };
        player.apply_volume();
        if let Some(engine) = &player.engine {
            // A clip plays once, and stays on its last frame.
            engine.load(path.trim_start_matches('/'), 0.0, false);
            let listener = engine.listener();
            let alive = engine.alive();
            effects.push(Effect::Listen(Box::new(move |send| {
                let updates = (send.clone(), wrap.clone());
                listener(Box::new(move |update| (updates.0)((updates.1)(Message::Mpv(update)))));
                let _ = std::thread::Builder::new().name("clip clock".into()).spawn(move || {
                    while alive.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(250));
                        send(wrap(Message::Tick));
                    }
                });
            })));
        }
        player
    }

    pub fn idle(&self) -> bool {
        self.controls.idle_since.elapsed() >= CLIP_IDLE
    }

    pub fn show_chrome(&self) -> bool {
        !self.playing
            || !self.idle()
            || self.error.is_some()
            || self.controls.drag.is_some()
            || self.controls.volume_open
    }

    fn failure(&self) -> Option<String> {
        self.error.clone().or_else(|| self.screen.as_ref().and_then(|screen| screen.failure()))
    }

    /// Whether something on screen moves by itself, so frames have to keep coming.
    pub fn animating(&self) -> bool {
        self.failure().is_none()
            && (self.controls.hud.is_some()
                || self.waiting
                || self.controls.idle_since.elapsed() < IDLE + Duration::from_millis(300))
    }

    pub fn update(&mut self, message: Message) -> Option<Out> {
        match message {
            Message::Mpv(update) => match update {
                Update::Time(at) if self.controls.drag.is_none() => self.time = at,
                Update::Paused(paused) => self.playing = !paused,
                Update::Waiting(waiting) => self.waiting = waiting,
                Update::Eof(true) => self.playing = false,
                Update::Cached(at) => self.cached = at,
                Update::Size(width, height) if width > 0 && height > 0 => {
                    self.aspect = Some(width as f32 / height as f32)
                },
                Update::Duration(length) => self.duration = length,
                Update::Restarted => {
                    self.waiting = false;
                    self.started = true;
                },
                Update::Failed(why) => {
                    self.error = Some(why);
                    self.waiting = false;
                },
                _ => {},
            },
            Message::Tick => self.controls.tick(Instant::now()),
            Message::Toggle => {
                let playing = self.toggle();
                self.controls.flash(if playing { HudKind::Play } else { HudKind::Pause });
            },
            Message::Drag(at) => self.controls.drag = Some(at),
            Message::Seek(to) => {
                self.controls.drag = None;
                self.seek(to);
            },
            Message::SeekBy(by) => {
                self.seek(self.time + by);
                self.controls.flash(HudKind::Seek(by));
            },
            Message::Volume(volume) => {
                self.controls.set_volume(volume);
                self.apply_volume();
            },
            Message::Mute => {
                self.controls.muted = !self.controls.muted;
                self.apply_volume();
            },
            Message::VolumeHover(open) => self.controls.volume_open = open,
            Message::Poke => self.controls.poke(),
            Message::Fullscreen => return Some(Out::Fullscreen),
            Message::PictureInPicture => {
                self.pip = !self.pip;
                return Some(Out::PictureInPicture);
            },
        }
        None
    }

    /// Plays or pauses; returns whether it's now playing. Played again from its end, it starts
    /// over.
    fn toggle(&mut self) -> bool {
        let want = !self.playing;
        if want && self.duration > 0.0 && self.time >= self.duration - 0.1 {
            self.seek(0.0);
        }
        if let Some(engine) = &self.engine {
            engine.set("pause", !want);
        }
        self.playing = want;
        want
    }

    fn seek(&mut self, to: f64) {
        let to = self.controls.seek_target(to, self.duration);
        self.time = to;
        if let Some(engine) = &self.engine {
            engine.seek(to);
        }
    }

    fn apply_volume(&mut self) {
        self.controls.apply_volume(self.engine.as_ref());
        if let Some(prefs) = &mut self.prefs {
            prefs.set("volume", self.controls.volume.to_string());
        }
    }

    /// What a key does here (`ClipPlayer.tsx`'s keys).
    pub fn key(&mut self, key: &Key, modifiers: Modifiers) -> Option<Message> {
        if modifiers.control() || modifiers.alt() || modifiers.logo() {
            return None;
        }
        if let Some(message) = self.controls.key(key, Message::Toggle, Message::SeekBy, Message::Mute) {
            return Some(message);
        }
        let message = match key.as_ref() {
            Key::Character("f" | "F") => Message::Fullscreen,
            Key::Character("p" | "P") if self.prefs.is_some() => Message::PictureInPicture,
            _ => return None,
        };
        self.controls.poke();
        Some(message)
    }

    /// The clip filling what it's given, with `poster` until its first frame, and the controls
    /// along the bottom while they're wanted.
    pub fn view<'a>(&'a self, poster: Option<&Handle>, fullscreen: bool, look: &Look) -> Element<'a, Message> {
        let l = *look;
        let mut layers: Vec<Element<'a, Message>> = Vec::new();
        if let Some(screen) = &self.screen {
            layers.push(video(screen, self.aspect).radius(12.0).boxed());
        }
        if !self.started
            && let Some(poster) = poster
        {
            layers.push(image(poster.clone()).width(Fill).height(Fill).content_fit(ContentFit::Contain).boxed());
        }
        let failure = self.failure();
        if self.waiting && failure.is_none() {
            layers.push(container(media_spinner(look)).center(Fill).boxed());
        }
        if failure.is_some() {
            layers.push(
                container(text("This clip can't play here", type_::SM, l.media_ink.scale_alpha(0.7)))
                    .center(Fill)
                    .padding(24)
                    .boxed(),
            );
        }
        if let Some(hud) = &self.controls.hud {
            layers.push(hud_view(&hud.kind, hud.at, look));
        }
        let chrome = self.show_chrome();
        if chrome {
            layers.push(self.controls(fullscreen, look));
        }
        let shade = l.media_shade;
        let stage = container(Stack::with_children(layers).width(Fill).height(Fill))
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style { background: Some(shade.into()), ..container::Style::default() });
        let stage =
            mouse_area(stage).on_press(Message::Toggle).on_double_click(Message::Fullscreen).on_move(|_| Message::Poke);
        if chrome { stage.boxed() } else { stage.interaction(mouse::Interaction::Hidden).boxed() }
    }

    fn controls<'a>(&'a self, fullscreen: bool, look: &Look) -> Element<'a, Message> {
        let ink = look.media_ink;
        let shown = self.controls.drag.unwrap_or(self.time);
        let bar = timeline::timeline(
            shown,
            self.duration,
            (self.time.min(self.cached), self.cached),
            &[],
            ink,
            (|_| Message::Poke, Message::Drag, Message::Seek),
        );
        let volume = volume_control(&self.controls, 1.0, look, Message::Mute, Message::Volume, Message::VolumeHover);
        let buttons = row![
            chrome_button(
                (if self.playing { Icon::Pause } else { Icon::Play }, 20.0, true),
                if self.playing { "Pause (k)" } else { "Play (k)" },
                Some(Message::Toggle),
                false,
                1.0,
                look,
            ),
            volume,
            container(
                row![
                    text(clock(self.time), type_::S13, ink.scale_alpha(0.8)),
                    text(format!("/ {}", clock(self.duration)), type_::S13, ink.scale_alpha(0.4)),
                ]
                .spacing(4)
            )
            .padding(Padding { left: 8.0, ..Padding::ZERO }),
            space().width(Fill),
            chrome_button(
                (Icon::Minimize, 20.0, false),
                "Picture in picture (p)",
                self.prefs.as_ref().map(|_| Message::PictureInPicture),
                false,
                1.0,
                look
            ),
            chrome_button(
                (if fullscreen { Icon::Minimize } else { Icon::Maximize }, 20.0, false),
                if fullscreen { "Exit full screen (f)" } else { "Full screen (f)" },
                Some(Message::Fullscreen),
                false,
                1.0,
                look,
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        let shade = look.media_shade;
        container(
            container(column![bar.boxed(), buttons].spacing(4))
                .width(Fill)
                .padding(Padding { top: 56.0, right: 12.0, bottom: 8.0, left: 12.0 })
                .style(move |_| container::Style {
                    background: Some(downwards(&[
                        (0.0, Color::TRANSPARENT),
                        (0.5, shade.scale_alpha(0.4)),
                        (1.0, shade.scale_alpha(0.8)),
                    ])),
                    ..container::Style::default()
                }),
        )
        .align_bottom(Fill)
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip_player() -> ClipPlayer {
        let api = Api::new("http://127.0.0.1/".parse().unwrap(), None).unwrap();
        let mut player = ClipPlayer::new(
            api,
            None,
            "/api/clips/1/video",
            true,
            (0, 0),
            Arc::new(|_| AppMessage::Quit),
            &mut Vec::new(),
        );
        player.error = None;
        player
    }

    #[test]
    fn picture_in_picture_keeps_playback_position_and_returns() {
        let mut player = clip_player();
        player.time = 4.25;
        assert_eq!(player.update(Message::PictureInPicture), Some(Out::PictureInPicture));
        assert!(player.pip);
        assert_eq!(player.time, 4.25);
        assert_eq!(player.update(Message::PictureInPicture), Some(Out::PictureInPicture));
        assert!(!player.pip);
        assert!(player.playing);
    }

    #[test]
    fn a_finished_clip_plays_again_from_the_start() {
        let mut player = clip_player();
        player.update(Message::Mpv(Update::Duration(12.0)));
        player.update(Message::Mpv(Update::Time(12.0)));
        player.update(Message::Mpv(Update::Eof(true)));
        assert!(!player.playing);
        player.update(Message::Toggle);
        assert!(player.playing);
        assert_eq!(player.time, 0.0);
    }

    #[test]
    fn a_muted_preview_never_changes_the_remembered_volume() {
        let mut player = clip_player();
        assert!(player.prefs.is_none());
        player.update(Message::Volume(0.3));
        assert!(!player.controls.muted);
        assert_eq!(player.controls.volume, 0.3);
        assert!(matches!(player.key(&Key::Character("f".into()), Modifiers::empty()), Some(Message::Fullscreen)));
        assert!(player.key(&Key::Character("f".into()), Modifiers::CTRL).is_none());
    }
}
