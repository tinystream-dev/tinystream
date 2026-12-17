// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::Arc;
use std::time::Instant;

use iced_core::widget::operation::scrollable::AbsoluteOffset;
use iced_core::widget::operation::{self, Animation, Operation};
use iced_core::{Event, Size, event, keyboard, mouse};
use iced_widget::Element;

use crate::chrome::{self, ButtonLayout, Chrome};
use crate::keys::{Keys, Shortcut};
use crate::route::{History, Route};
use crate::shell;
use crate::window_state::WindowState;

/// Something drawn over the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    Search,
    Shortcuts,
    Notifications,
    Account,
    Credits,
}

struct TitleTheme {
    generation: u64,
    id: u64,
    _engine: crate::music::engine::Engine,
}

pub struct App {
    pub history: History,
    pub browsing: crate::browsing::Browsing,
    pub books: crate::books::Books,
    pub music: crate::music::Music,
    title_theme: Option<TitleTheme>,
    pub settings: crate::settings::Settings,
    pub clips: crate::clips::Clips,
    pub downloads: crate::offline::Downloads,
    /// The tracks last fetched ahead of the music.
    ahead: Vec<i64>,
    /// Whether the server couldn't be reached last time, to show what's downloaded when that
    /// starts.
    offline: bool,
    /// Passing notices, bottom right (`toast()`).
    pub toasts: Vec<crate::ui::overlay::Toast>,
    toast_serial: u64,
    pub chrome: Chrome,
    pub overlay: Option<Overlay>,
    pub query: String,
    pub session: crate::session::Session,
    /// The design system's gallery, shown instead of everything else (`--gallery`).
    pub gallery: Option<crate::ui::gallery::Gallery>,
    /// Whether the desktop asks for less motion.
    pub reduce_motion: bool,
    /// When the route last changed, and from where, while the pages are still crossing over.
    pub transition: Option<(Instant, Route)>,
    /// The video playing, while a `/watch` route is open.
    pub player: Option<crate::player::Player>,
    /// The watch-together room, while a `/together` route is open.
    pub together: Option<crate::together::Together>,
    /// A room link to join once saved servers are known.
    pending_host: Option<i64>,
    /// A clip to change once its video's player is ready, as (video, clip).
    pending_edit: Option<(i64, i64)>,
    pub pending_join: Option<(url::Url, String)>,
    rooms: u64,
    pub local_file: Option<std::path::PathBuf>,
    pub local_video: Option<crate::player::local::Viewer>,
    players: u64,
    video_active: bool,
    pub hidden: bool,
    pub tray_available: bool,
    pending_route: Option<(url::Url, Route)>,
    pub pending_link: Option<String>,
    pub unknown_link: Option<String>,
    /// Where async work runs, for what needs it on other threads (mpv's streams).
    pub runtime: Option<tokio::runtime::Handle>,
    keys: Keys,
    window_state: WindowState,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// The window's size changed, along with how the compositor shows it.
    Resized {
        size: Size,
        maximized: bool,
        fullscreen: bool,
    },
    CloseRequested,
    Quit,
    OpenLink(String),
    AccountLinkBlocked,
    LinkChoice(u8),
    Shown,
    HideRequested,
    Chrome(chrome::Message),
    ButtonLayout(ButtonLayout),
    Shortcut(Shortcut),
    Navigate(Route),
    HostRoom(i64),
    Scrolled(f32),
    Overlay(Option<Overlay>),
    Query(String),
    Submit,
    SearchStep(i32),
    SearchHover(usize),
    Focus(bool),
    Session(crate::session::Message),
    Gallery(crate::ui::gallery::Message),
    ReducedMotion(bool),
    /// For the player with this serial.
    Player(u64, crate::player::Message),
    /// For the room with this serial.
    Together(u64, crate::together::Message),
    LocalVideo(crate::player::local::Message),
    Browsing(u64, crate::browsing::Message),
    Settings(crate::settings::Message),
    Books(u64, crate::books::Message),
    Music(u64, crate::music::Message),
    Clips(u64, crate::clips::Message),
    Offline(crate::offline::Message),
    /// Change a clip of this video in the player's editor, as (video, clip).
    EditClip(i64, i64),
    DismissToast(u64),
}

/// Sends the app a message from any thread.
pub type Sender = Arc<dyn Fn(Message) + Send + Sync>;

/// What the event loop does for the app after an update.
pub enum Effect {
    Window(chrome::Action),
    Operate(Box<dyn Operation>),
    Exit,
    Hide,
    SaveWindow(WindowState),
    Task(futures::future::BoxFuture<'static, Message>),
    Live(Option<crate::api::Api>, u64),
    Request(futures::future::BoxFuture<'static, Message>),
    Scale(f32),
    PictureInPicture(bool),
    VideoActivity(bool),
    PipWindow(chrome::Action),
    /// Starts something that sends messages for as long as it likes, like mpv's events.
    Listen(Box<dyn FnOnce(Sender) + Send>),
    Copy(String),
}

pub const SCROLL: &str = "page";

impl App {
    pub fn new(route: Route, window_state: WindowState) -> Self {
        let mut chrome = Chrome::default();
        chrome.maximized = window_state.maximized;

        Self {
            history: History::new(route),
            browsing: crate::browsing::Browsing::default(),
            books: crate::books::Books::default(),
            music: crate::music::Music::default(),
            title_theme: None,
            settings: crate::settings::Settings::default(),
            clips: crate::clips::Clips::default(),
            downloads: crate::offline::Downloads::default(),
            ahead: Vec::new(),
            offline: false,
            toasts: Vec::new(),
            toast_serial: 0,
            chrome,
            overlay: None,
            query: String::new(),
            session: crate::session::Session::default(),
            gallery: None,
            reduce_motion: false,
            transition: None,
            player: None,
            together: None,
            pending_join: None,
            pending_host: None,
            pending_edit: None,
            rooms: 0,
            local_file: None,
            local_video: None,
            players: 0,
            video_active: false,
            hidden: false,
            tray_available: false,
            pending_route: None,
            pending_link: None,
            unknown_link: None,
            runtime: None,
            keys: Keys::default(),
            window_state,
        }
    }

    pub fn update(&mut self, message: Message, effects: &mut Vec<Effect>) {
        self.browsing.reduce_motion = self.session.look().reduce_motion;
        self.handle(message, effects);
        if self.session.loaded()
            && let Some(link) = self.pending_link.take()
        {
            self.open_link(&link, effects);
        }
        if self.session.loaded()
            && let Some((server, code)) = self.pending_join.take()
        {
            self.join_room(server, code, effects);
        }
        if self.session.screen == crate::session::Screen::Ready
            && !self.session.busy
            && self.pending_route.as_ref().is_some_and(|(server, _)| {
                self.session.api.as_ref().is_some_and(|api| crate::route::same_server(server, &api.origin))
            })
            && let Some((_, route)) = self.pending_route.take()
        {
            self.navigate(route, effects);
        }
        self.follow_route(effects);
        if let Some(id) = self.pending_host {
            if !matches!(self.history.current().route, Route::Watch(video, _) if video == id as u64) {
                self.pending_host = None;
            } else if let Some(player) = &mut self.player
                && player.pb.is_some()
            {
                self.pending_host = None;
                if player.can_together {
                    player.update(crate::player::Message::Together, effects);
                }
            }
        }
        if let Some((video, clip)) = self.pending_edit {
            if !matches!(self.history.current().route, Route::Watch(id, _) if id == video as u64) {
                self.pending_edit = None;
            } else if let Some(player) = &mut self.player
                && player.pb.is_some()
            {
                self.pending_edit = None;
                player.edit_existing(clip, effects);
            }
        }
        if self.session.screen == crate::session::Screen::Ready
            && let Some(api) = self.session.api.clone()
        {
            self.browsing.follow(&self.history.current().route, &api, effects);
            self.music.blocked =
                self.local_video.is_some() || self.clips.open.as_ref().and_then(|o| o.player.as_ref()).is_some();
            let music_library = matches!(&self.history.current().route, Route::Library(name) if self.browsing.libraries().iter().any(|l| &l.name == name && l.kind == "MUSIC"));
            if !matches!(self.history.current().route, Route::Listen(_)) || self.music.room_code.is_none() {
                self.music.follow(self.session.generation, &self.history.current().route, &api, music_library, effects);
            }
            self.books.follow(self.session.generation, &self.history.current().route, &api, effects);
            self.books.can_quote = self.browsing.viewer().is_some_and(|v| v.permissions.clip)
                && self
                    .browsing
                    .data(&crate::browsing::Key::Shell)
                    .and_then(|d| d.server.as_ref())
                    .is_some_and(|s| s.clips);
            self.books.can_edit = self.browsing.viewer().is_some_and(|v| v.permissions.edit_metadata);
            let origin = self
                .browsing
                .data(&crate::browsing::Key::Shell)
                .and_then(|d| d.server.as_ref()?.public_url.clone())
                .unwrap_or_else(|| api.origin.as_str().to_owned());
            let context = crate::clips::Context {
                api: &api,
                runtime: self.runtime.clone(),
                who: self.who(),
                origin: origin.clone(),
            };
            self.clips.follow(self.session.generation, &self.history.current().route, context, effects);
            if let Some(player) = &mut self.player {
                player.origin = origin;
            }
        }
        if self.session.screen == crate::session::Screen::Ready
            && self.history.current().route == Route::Settings
            && let Some(api) = self.session.api.clone()
        {
            self.settings.follow(
                self.session.generation,
                self.session.revision,
                self.browsing.viewer().is_some_and(|u| u.is_admin),
                self.browsing.can().invite,
                self.browsing.can().manage_extensions,
                self.browsing.features(),
                &api,
                effects,
            );
        }
        self.follow_title_theme();
        self.follow_downloads(effects);
        if !self.shell_shortcuts_available() {
            self.keys = Keys::default();
        }
        let active = self.player.as_ref().is_some_and(crate::player::Player::playback_active);
        if active != self.video_active {
            self.video_active = active;
            effects.push(Effect::VideoActivity(active));
        }
    }

    fn handle(&mut self, message: Message, effects: &mut Vec<Effect>) {
        if matches!(&message, Message::Quit | Message::CloseRequested | Message::HideRequested) {
            self.books.flush(effects);
            self.music.save(effects);
        }
        match message {
            Message::Music(_, crate::music::Message::Offline(message)) => self.downloads.update(message, effects),
            Message::Music(generation, message) => {
                if generation != self.session.generation {
                    return;
                }
                let route = self.music.update(message, effects);
                for notice in std::mem::take(&mut self.music.notices) {
                    self.toast(notice, None, crate::ui::overlay::Tone::Ok, effects);
                }
                if let Some(route) = route {
                    self.navigate(route, effects);
                }
            },
            Message::Books(generation, message) => {
                if generation != self.session.generation {
                    return;
                }
                let unauthorized = matches!(&message,
                    crate::books::Message::Detail(_,Err(e)) | crate::books::Message::Document(_,Err(e)) | crate::books::Message::Saved(_,_,Err(e)) | crate::books::Message::Changed(_,Err(e)) if e.unauthorized);
                if unauthorized {
                    self.handle(
                        Message::Session(crate::session::Message::Live(generation, crate::api::Live::Unauthorized)),
                        effects,
                    );
                    return;
                }
                if matches!(
                    &message,
                    crate::books::Message::Saved(_, _, Ok(())) | crate::books::Message::Changed(_, Ok(()))
                ) {
                    self.browsing
                        .invalidate(|k| matches!(k, crate::browsing::Key::BookHome | crate::browsing::Key::Books(_)));
                }
                if let Some(route) = self.books.update(message, effects) {
                    self.navigate(route, effects);
                }
            },
            Message::Clips(generation, message) => {
                if generation != self.session.generation {
                    return;
                }
                let unauthorized = matches!(&message, crate::clips::Message::Rendering(Err(e)) | crate::clips::Message::Listed(_, _, Err(e)) | crate::clips::Message::Fetched(_, _, Err(e)) | crate::clips::Message::Changed(_, _, Err(e)) if e.unauthorized);
                if unauthorized {
                    self.handle(
                        Message::Session(crate::session::Message::Live(generation, crate::api::Live::Unauthorized)),
                        effects,
                    );
                    return;
                }
                let Some(api) = self.session.api.clone() else { return };
                if let Some(out) = self.clips.update(message, &api, effects) {
                    self.clips_ask(out, effects);
                }
            },
            Message::EditClip(video, clip) => {
                self.pending_edit = Some((video, clip));
                self.navigate(Route::Watch(video as u64, None), effects);
            },
            Message::DismissToast(id) => self.toasts.retain(|toast| toast.id != id),
            Message::Offline(message) => self.downloads.update(message, effects),
            Message::Settings(message) => {
                if matches!(&message, crate::settings::Message::Loaded(g,_,_,_) | crate::settings::Message::Done(g,_) if *g != self.session.generation)
                {
                    return;
                }
                let unauthorized = matches!(&message, crate::settings::Message::Loaded(_,_,_,Err(e)) | crate::settings::Message::Done(_,Err(e)) if e.unauthorized);
                if unauthorized {
                    self.handle(
                        Message::Session(crate::session::Message::Live(
                            self.session.generation,
                            crate::api::Live::Unauthorized,
                        )),
                        effects,
                    );
                    return;
                }
                // What extensions answer only changes their own views.
                if matches!(&message, crate::settings::Message::Done(_, Ok(v))
                    if !crate::settings::extensions::theirs(v) && !crate::settings::manage::ours(v))
                {
                    self.browsing.invalidate(|_| true);
                    self.session.refresh(effects);
                }
                if let Some(api) = self.session.api.clone() {
                    self.settings.update(message, &api, effects);
                }
                if let Some(message) = self.settings.extensions.toast.take() {
                    self.toast(message, None, crate::ui::overlay::Tone::Quiet, effects);
                }
                if let Some(message) = self.settings.manage.toast.take() {
                    self.toast(message, None, crate::ui::overlay::Tone::Quiet, effects);
                }
                if let Some(to) = self.settings.extensions.navigate.take() {
                    if let Some(route) = Route::parse(&to) {
                        self.navigate(route, effects);
                    } else if url::Url::parse(&to).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
                        use crate::platform::Desktop as _;
                        effects.push(Effect::Listen(Box::new(move |_| {
                            tokio::spawn(async move {
                                let _ = crate::platform::Current::open_url(to).await;
                            });
                        })));
                    }
                }
            },
            Message::Browsing(generation, message) => {
                if generation != self.session.generation {
                    return;
                }
                if matches!(message, crate::browsing::Message::Follow(_)) {
                    self.overlay = None;
                }
                if matches!(message, crate::browsing::Message::Act(_)) && self.overlay == Some(Overlay::Search) {
                    self.overlay = None;
                }
                let unauthorized = matches!(&message, crate::browsing::Message::Loaded(_, _, _, Err(e)) | crate::browsing::Message::Mutated(_, Err(e)) | crate::browsing::Message::InboxSettled(Err(e)) if e.unauthorized);
                if unauthorized {
                    self.handle(
                        Message::Session(crate::session::Message::Live(generation, crate::api::Live::Unauthorized)),
                        effects,
                    );
                    return;
                }
                if let Some(api) = self.session.api.clone()
                    && let Some(route) = self.browsing.update(message, &api, &self.history.current().route, effects)
                {
                    self.navigate(route, effects);
                }
            },
            Message::LocalVideo(message) => {
                use crate::player::local::Message as Local;
                match message {
                    Local::Fullscreen => {
                        effects.push(Effect::Window(chrome::Action::Fullscreen(!self.chrome.fullscreen)))
                    },
                    Local::Close if self.chrome.fullscreen => {
                        effects.push(Effect::Window(chrome::Action::Fullscreen(false)))
                    },
                    Local::Close => effects.push(Effect::Exit),
                    message => {
                        if let Some(viewer) = &mut self.local_video {
                            viewer.update(message);
                        }
                    },
                }
            },
            Message::Together(serial, message) => {
                let Some(together) = self.together.as_mut().filter(|together| together.serial == serial) else {
                    return;
                };
                together.update(message, effects);
                self.follow_room(effects);
            },
            Message::Player(serial, message) => {
                if matches!(message, crate::player::Message::Saved) {
                    self.browsing.invalidate(|k| {
                        matches!(
                            k,
                            crate::browsing::Key::Home
                                | crate::browsing::Key::Title(_)
                                | crate::browsing::Key::Library(_)
                        )
                    });
                }
                let Some(player) = self.player.as_mut().filter(|player| player.serial == serial) else { return };
                if let Some(out) = player.update(message, effects) {
                    self.player_asks(out, effects);
                }
            },
            Message::Focus(reverse) => {
                let operation: Box<dyn Operation> = if reverse {
                    Box::new(operation::focusable::focus_previous())
                } else {
                    Box::new(operation::focusable::focus_next())
                };
                effects.push(Effect::Operate(operation));
            },
            Message::Session(message) => {
                let generation = self.session.generation;
                let focus = self.session.focus_target();
                if let crate::session::Message::Live(g, ref live) = message
                    && g == generation
                {
                    self.browsing.live(live);
                    self.clips.live(live);
                    if matches!(live, crate::api::Live::Connected) {
                        self.downloads.reconnected(effects);
                    }
                    self.music.live(live, effects);
                    if matches!(live, crate::api::Live::Connected)
                        || matches!(live, crate::api::Live::Event(e) if matches!(&e.events, crate::api::events::EventsEvents::ClipChanged(_) | crate::api::events::EventsEvents::ListChanged(_)))
                    {
                        self.books.reload(effects);
                    }
                    if let crate::api::Live::Event(event) = live
                        && let crate::api::events::EventsEvents::ClipChanged(change) = &event.events
                        && let Some(player) = &mut self.player
                    {
                        let rendering = matches!(change.state, Some(crate::api::events::ClipState::RENDERING));
                        player.clip_changed(change.clip_id, change.progress.filter(|_| rendering), effects);
                    }
                    // Watching a clip finish rendering is news enough; no need for a notification
                    // too.
                    if let crate::api::Live::Event(event) = live
                        && let crate::api::events::EventsEvents::NotificationReceived(received) = &event.events
                        && matches!(received.notification.kind, crate::api::events::NotificationKind::CLIP_READY)
                        && let Some(clip) = self.player.as_ref().and_then(crate::player::Player::rendering)
                        && received.notification.link.as_deref() == Some(Route::Clip(clip as u64).to_string().as_str())
                        && let Some(api) = self.session.api.clone()
                    {
                        let read = crate::browsing::Action::Read(Some(vec![received.notification.id]));
                        let route = self.history.current().route.clone();
                        self.browsing.update(crate::browsing::Message::Act(read), &api, &route, effects);
                    }
                    if matches!(live, crate::api::Live::Connected)
                        || matches!(live,crate::api::Live::Event(e) if matches!(&e.events,crate::api::events::EventsEvents::ConfigChanged(_) | crate::api::events::EventsEvents::ListChanged(_) | crate::api::events::EventsEvents::ClipChanged(_)))
                    {
                        self.settings.invalidate();
                    }
                    if let crate::api::Live::Event(event) = live
                        && let crate::api::events::EventsEvents::ExtensionViewChanged(changed) = &event.events
                    {
                        self.settings.extensions.stale(&changed.extension);
                    }
                }
                self.session.update(message, effects);
                if (self.session.focus_target() != focus || self.session.generation != generation)
                    && let Some(target) = self.session.focus_target()
                {
                    effects.push(Effect::Operate(Box::new(operation::focusable::focus(target.into()))));
                }
                if self.session.generation != generation {
                    if let Some(player) = &mut self.player {
                        player.pip = false;
                    }
                    effects.push(Effect::PictureInPicture(false));
                    self.music = crate::music::Music::default();
                    self.browsing.reset(self.session.generation);
                    self.settings = crate::settings::Settings::default();
                    self.clips = crate::clips::Clips::default();
                    self.history = History::new(Route::Home);
                    self.overlay = None;
                    self.query.clear();
                    self.keys = Keys::default();
                    self.restore_scroll(effects);
                }
            },
            Message::Resized { size, maximized, fullscreen } => {
                self.chrome.maximized = maximized;
                self.chrome.fullscreen = fullscreen;
                if let Some(player) = &mut self.player {
                    player.fullscreen = fullscreen;
                }
                if !fullscreen {
                    self.clips.expanded = false;
                }
                self.window_state.maximized = maximized;
                if !maximized && !fullscreen && size.width > 0.0 && size.height > 0.0 {
                    self.window_state.width = size.width;
                    self.window_state.height = size.height;
                }
            },
            Message::Shown => {
                self.hidden = false;
                self.follow_room(effects);
            },
            Message::LinkChoice(choice) => {
                if let Some(link) = self.unknown_link.take()
                    && let Ok(url) = url::Url::parse(&link)
                {
                    if choice == 1 {
                        self.pending_route = Route::parse(&format!(
                            "{}{}",
                            url.path(),
                            url.query().map(|q| format!("?{q}")).unwrap_or_default()
                        ))
                        .map(|route| (url.clone(), route));
                        self.session.update(crate::session::Message::Add, effects);
                        self.session.address = if url.scheme() == "cobia" {
                            url.authority().to_string()
                        } else {
                            url.origin().ascii_serialization()
                        };
                    } else if choice == 2 {
                        if let Some((server, code)) = crate::together::link(&link) {
                            self.join_room(server, code, effects);
                        } else if let Some(Route::Listen(code)) = Route::parse(url.path()) {
                            self.join_listen(url, code, effects);
                        }
                    }
                }
            },
            Message::OpenLink(link) => self.pending_link = Some(link),
            Message::AccountLinkBlocked => {
                self.toast("Sign out to use this link.".into(), None, crate::ui::overlay::Tone::Quiet, effects);
            },
            Message::HideRequested if self.tray_available && self.session.config.show_tray => self.hide(effects),
            Message::HideRequested => {},
            Message::CloseRequested
                if self.tray_available
                    && self.session.config.show_tray
                    && (self.together.is_some() || self.music.player.playing || self.music.room_code.is_some()) =>
            {
                self.hide(effects)
            },
            Message::CloseRequested | Message::Quit => {
                if let Some(player) = &mut self.player {
                    player.save(effects);
                }
                effects.push(Effect::SaveWindow(self.window_state));
                effects.push(Effect::Exit);
            },
            Message::Chrome(chrome::Message::Control(chrome::Control::Close)) => {
                self.handle(Message::CloseRequested, effects);
            },
            Message::Chrome(message) => effects.extend(self.chrome.update(message).map(Effect::Window)),
            Message::ButtonLayout(layout) => self.chrome.layout = layout,
            Message::Shortcut(shortcut) if self.allows_shortcut(&shortcut) => self.shortcut(shortcut, effects),
            Message::Shortcut(_) => {},
            Message::HostRoom(id) => {
                self.pending_host = Some(id);
                self.navigate(Route::Watch(id as u64, None), effects);
            },
            Message::Navigate(route) => self.navigate(route, effects),
            Message::Scrolled(y) => self.history.set_scroll(y),
            Message::Overlay(overlay) => self.open(overlay, effects),
            Message::Query(query) => {
                self.browsing.search(query.clone(), effects);
                self.query = query;
            },
            Message::Gallery(message) => {
                if let Some(gallery) = &mut self.gallery
                    && let Some(operation) = gallery.update(message, self.reduce_motion)
                {
                    effects.push(Effect::Operate(operation));
                }
            },
            Message::ReducedMotion(reduce) => {
                self.reduce_motion = reduce;
                self.session.reduce_motion = reduce;
            },
            Message::SearchHover(index) => self.browsing.search_index = index,
            Message::SearchStep(step) => {
                let count = crate::browsing::palette(self).len();
                if count > 0 {
                    self.browsing.search_index =
                        (self.browsing.search_index as i32 + step).rem_euclid(count as i32) as usize;
                    let items = crate::browsing::palette(self);
                    let mut group = "";
                    let mut y = 0.0f32;
                    for item in items.iter().take(self.browsing.search_index + 1) {
                        if item.group != group {
                            group = item.group;
                            y += 32.0;
                        }
                        y += 54.0;
                    }
                    effects.push(Effect::Operate(Box::new(operation::scrollable::scroll_to(
                        "palette-results".into(),
                        AbsoluteOffset { x: None, y: Some((y - 220.0).max(0.0)) },
                        Animation::Instant,
                    ))));
                }
            },
            Message::Submit => {
                if let Some(item) = crate::browsing::palette(self).get(self.browsing.search_index) {
                    self.handle(item.message(self.session.generation), effects);
                }
            },
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        shell::view(self)
    }

    pub fn window_state(&self) -> WindowState {
        self.window_state
    }

    pub fn ui_scale(&self) -> f32 {
        self.window_state.ui_scale
    }

    /// Starts the player when a video's route opens, and stops it (keeping its place) when it
    /// closes, or another video's opens.
    fn follow_title_theme(&mut self) {
        use crate::browsing::Key;
        use crate::music::engine::Engine;
        use crate::music::model::Item;

        if let Route::Title(id) = self.history.current().route
            && self.session.screen == crate::session::Screen::Ready
            && self.session.config.theme_songs
            && !self.hidden
            && !self.music.player.playing
            && self.music.room_code.is_none()
            && self.player.is_none()
            && self.local_video.is_none()
            && self.browsing.data(&Key::Title(id as i64)).is_some_and(|data| data.title.is_some())
            && let (Some(api), Some(runtime)) = (self.session.api.as_ref(), self.runtime.as_ref())
        {
            let generation = self.session.generation;
            if self.title_theme.as_ref().is_some_and(|theme| theme.generation == generation && theme.id == id) {
                return;
            }

            self.title_theme = None;
            let path = format!("/api/titles/{id}/theme");
            let engine = Engine::play_once(
                api.clone(),
                runtime.clone(),
                Item { key: path.clone(), path, size: 0, ext: "mp3".into(), gain: 1.0, crossfade: 0.0 },
            );
            self.title_theme = Some(TitleTheme { generation, id, _engine: engine });
        } else {
            self.title_theme = None;
        }
    }

    fn follow_route(&mut self, effects: &mut Vec<Effect>) {
        if self.hidden {
            return;
        }
        if let Route::Together(code) = &self.history.current().route {
            if self.player.as_ref().is_some_and(|player| player.room.is_none())
                && let Some(mut player) = self.player.take()
            {
                player.save(effects);
            }
            if self.together.as_ref().is_none_or(|together| &together.code != code)
                && self.session.screen == crate::session::Screen::Ready
                && let Some(api) = self.session.api.clone()
            {
                self.rooms += 1;
                self.together = Some(crate::together::Together::new(self.rooms, api, code.clone(), effects));
            }
            return;
        }
        if self.together.take().is_some()
            && self.player.as_ref().is_some_and(|player| player.room.is_some())
            && let Some(mut player) = self.player.take()
        {
            player.save(effects);
        }
        let watching = match self.history.current().route {
            Route::Watch(id, start) if self.session.screen == crate::session::Screen::Ready => Some((id as i64, start)),
            _ => None,
        };
        let keep_pip = self.player.as_ref().is_some_and(|player| player.pip)
            && self.session.screen == crate::session::Screen::Ready;
        if self.player.as_ref().is_some_and(|player| Some(player.id) != watching.map(|(id, _)| id))
            && !(keep_pip && watching.is_none())
            && let Some(mut player) = self.player.take()
        {
            player.save(effects);
            if watching.is_none() && self.chrome.fullscreen {
                effects.push(Effect::Window(chrome::Action::Fullscreen(false)));
            }
        }
        let (Some((id, start)), None) = (watching, &self.player) else { return };
        let Some(api) = self.session.api.clone() else { return };
        let server = self.session.config.active.unwrap_or_default();
        let user = self.session.config.active().and_then(|server| server.user.as_ref()).map_or(0, |user| user.id);
        self.players += 1;
        let mut player = crate::player::Player::new(
            self.players,
            id,
            start.map(f64::from),
            api,
            (server, user),
            self.runtime.clone(),
            effects,
        );
        player.hardware_decoding(self.session.config.hardware_decoding);
        player.quality = self
            .session
            .config
            .default_quality
            .filter(|h| [1080, 720, 480].contains(h))
            .map_or(crate::player::Quality::Auto, crate::player::Quality::Height);
        player.fullscreen = self.chrome.fullscreen;
        player.pip = keep_pip;
        self.player = Some(player);
    }

    /// Keeps downloads on the server in use and the settings, and fetches the track playing and the
    /// next few ahead while music plays.
    fn follow_downloads(&mut self, effects: &mut Vec<Effect>) {
        let api = self.session.api.as_ref().filter(|api| api.token.is_some());
        self.downloads.follow(self.session.config.offline_downloads, api, effects);
        if self.history.current().route == Route::Settings {
            let origins = self.session.config.servers.iter().filter_map(|s| crate::offline::origin(&s.url)).collect();
            self.downloads.measure(origins, effects);
        }
        if self.session.offline && !self.offline {
            let route = &self.history.current().route;
            if !matches!(route, Route::Watch(..) | Route::Album(_) | Route::Playlist(_) | Route::Offline) {
                self.navigate(Route::Offline, effects);
            }
        }
        self.offline = self.session.offline;
        if self.session.connection.is_some() {
            self.downloads.allow(self.browsing.can().offline_downloads, effects);
        }
        let s = &*self.music.player;
        let ahead: Vec<i64> = match s.current() {
            Some(_) if s.playing && s.room.is_none() && self.music.room_code.is_none() && self.downloads.ready() => {
                s.queue.iter().skip(s.index).take(1 + crate::offline::AHEAD).map(|e| e.track.id).collect()
            },
            _ => Vec::new(),
        };
        if !ahead.is_empty() && ahead != self.ahead {
            let keys = ahead.iter().copied().map(crate::offline::Key::Track).collect();
            self.downloads.update(crate::offline::Message::Cache(keys), effects);
        }
        self.ahead = ahead;
    }

    fn hide(&mut self, effects: &mut Vec<Effect>) {
        if let Some(player) = &mut self.player {
            player.save(effects);
            if let Some(room) = &player.room {
                room.client.detach();
            }
        }
        self.player = None;
        self.local_video = None;
        self.hidden = true;
        effects.push(Effect::SaveWindow(self.window_state));
        effects.push(Effect::Hide);
    }

    fn open_link(&mut self, link: &str, effects: &mut Vec<Effect>) {
        let Ok(url) = url::Url::parse(link) else {
            if let Some(route) = Route::parse(link) {
                self.navigate(route, effects);
            }
            return;
        };
        if !matches!(url.scheme(), "http" | "https" | "cobia")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return;
        }
        if matches!(url.path(), "/invite" | "/reset") {
            self.session.update(crate::session::Message::Link(link.into()), effects);
            return;
        }
        let path = format!("{}{}", url.path(), url.query().map(|q| format!("?{q}")).unwrap_or_default());
        let Some(route) = Route::parse(&path) else { return };
        let saved = self
            .session
            .config
            .servers
            .iter()
            .find(|saved| url::Url::parse(&saved.url).is_ok_and(|origin| crate::route::same_server(&url, &origin)))
            .map(|saved| saved.id);
        if saved.is_none() {
            self.unknown_link = Some(link.into());
            return;
        }
        if let Route::Listen(code) = route {
            self.join_listen(url, code, effects);
            return;
        }
        if let Route::Together(code) = route {
            let mut server = url.clone();
            server.set_path("/");
            server.set_query(None);
            server.set_fragment(None);
            self.pending_join = Some((server, code));
            return;
        }
        self.pending_route = Some((url, route));
        if let Some(id) = saved
            && self.session.config.active != Some(id)
        {
            self.session.update(crate::session::Message::Switch(id), effects);
        }
    }

    fn join_listen(&mut self, mut server: url::Url, code: String, effects: &mut Vec<Effect>) {
        let insecure = server.query_pairs().any(|(k, v)| k == "insecure" && v == "1");
        server.set_path("/");
        server.set_query(None);
        server.set_fragment(None);
        if server.scheme() == "cobia" {
            let Ok(origin) =
                url::Url::parse(&format!("{}://{}/", if insecure { "http" } else { "https" }, server.authority()))
            else {
                return;
            };
            server = origin;
        }
        let api = self
            .session
            .api
            .as_ref()
            .filter(|a| crate::route::same_server(&server, &a.origin))
            .cloned()
            .or_else(|| crate::api::Api::new(server, None).ok());
        if let Some(api) = api {
            self.music.follow(self.session.generation, &Route::Listen(code.clone()), &api, false, effects);
            self.navigate(Route::Listen(code), effects);
        }
    }

    /// Joins the room `code` on `server`: signed in when it's the server in use, otherwise as a
    /// guest. Links to rooms (#92) come in here.
    pub fn join_room(&mut self, server: url::Url, code: String, effects: &mut Vec<Effect>) {
        let same = |origin: &url::Url| crate::route::same_server(&server, origin);
        let api = match self.session.api.as_ref().filter(|api| same(&api.origin)) {
            Some(api) => api.clone(),
            None => {
                let saved = self
                    .session
                    .config
                    .servers
                    .iter()
                    .filter_map(|saved| url::Url::parse(&saved.url).ok())
                    .find(|origin| same(origin));
                let origin = match saved {
                    Some(origin) => origin,
                    None if server.scheme() == "cobia" => {
                        let Ok(origin) = url::Url::parse(&format!("https://{}/", server.authority())) else { return };
                        origin
                    },
                    None => server,
                };
                let Ok(api) = crate::api::Api::new(origin, None) else { return };
                api
            },
        };
        self.rooms += 1;
        self.together = Some(crate::together::Together::new(self.rooms, api, code.clone(), effects));
        self.navigate(Route::Together(code), effects);
    }

    /// Starts the room's player for the episode it's on, again for each new one, and keeps it
    /// up to date with the room.
    fn follow_room(&mut self, effects: &mut Vec<Effect>) {
        if self.hidden {
            return;
        }
        let Some(together) = &mut self.together else { return };
        if together.snap.terminal_error.is_some() {
            if let Some(mut player) = self.player.take() {
                player.save(effects);
            }
            return;
        }
        let Some(state) = together.snap.room.as_ref() else { return };
        let media_id = state.media_id;
        if together.snap.ended {
            // Whoever ended it carries on alone, right where they were.
            if together.is_host() {
                if let Some(player) = &mut self.player {
                    player.leave_room();
                }
                self.history.replace(Route::Watch(media_id as u64, None));
                self.together = None;
            }
            return;
        }
        if self.player.as_ref().is_some_and(|player| player.room.is_none() || player.id != media_id)
            && let Some(mut player) = self.player.take()
        {
            player.save(effects);
        }
        let snap = together.snap.clone();
        if let Some(player) = &mut self.player {
            player.room_changed(snap, effects);
            return;
        }
        let Some(room) = together.room() else { return };
        let api = together.api.clone();
        let signed_in = room.signed_in;
        let server = if signed_in { self.session.config.active.unwrap_or_default() } else { 0 };
        let user = if signed_in {
            self.session.config.active().and_then(|server| server.user.as_ref()).map_or(0, |user| user.id)
        } else {
            0
        };
        self.players += 1;
        let mut player = crate::player::Player::in_room(
            self.players,
            media_id,
            room,
            api,
            (server, user),
            self.runtime.clone(),
            effects,
        );
        player.hardware_decoding(self.session.config.hardware_decoding);
        player.quality = self
            .session
            .config
            .default_quality
            .filter(|h| [1080, 720, 480].contains(h))
            .map_or(crate::player::Quality::Auto, crate::player::Quality::Height);
        player.fullscreen = self.chrome.fullscreen;
        player.room_changed(snap, effects);
        self.player = Some(player);
    }

    fn player_asks(&mut self, out: crate::player::Out, effects: &mut Vec<Effect>) {
        use crate::player::Out;
        match out {
            Out::Back { title } => {
                if self.chrome.fullscreen {
                    effects.push(Effect::Window(chrome::Action::Fullscreen(false)));
                }
                if self.history.can_go_back() {
                    self.shortcut(Shortcut::Back, effects);
                } else {
                    self.history.replace(title.map_or(Route::Home, |title| Route::Title(title as u64)));
                }
            },
            Out::Go(id) => self.history.replace(Route::Watch(id as u64, None)),
            Out::Fullscreen => {
                if let Some(player) = &mut self.player
                    && player.pip
                {
                    player.pip = false;
                    self.history.replace(Route::Watch(player.id as u64, None));
                    effects.push(Effect::PictureInPicture(false));
                }
                effects.push(Effect::Window(chrome::Action::Fullscreen(!self.chrome.fullscreen)));
            },
            Out::PictureInPicture(on) => {
                if on && self.chrome.fullscreen {
                    effects.push(Effect::Window(chrome::Action::Fullscreen(false)));
                }
                if !on && let Some(player) = &self.player {
                    self.history.replace(Route::Watch(player.id as u64, None));
                }
                effects.push(Effect::PictureInPicture(on));
            },
            Out::PipWindow(action) => effects.push(Effect::PipWindow(action)),
            Out::Clip(id) => self.navigate(Route::Clip(id as u64), effects),
            Out::Together(code) => self.history.replace(Route::Together(code)),
            Out::Copy(text) => effects.push(Effect::Copy(text)),
            Out::Clips(out) => self.clips_ask(out, effects),
        }
    }

    fn clips_ask(&mut self, out: crate::clips::Out, effects: &mut Vec<Effect>) {
        use crate::clips::Out;
        match out {
            // The dialog comes and goes in place, as the web's `?clip=` does.
            Out::Open(id) => self.replace_keeping_scroll(Route::Clip(id as u64)),
            Out::Close => {
                if matches!(self.history.current().route, Route::Clip(_)) {
                    self.replace_keeping_scroll(Route::Clips);
                }
            },
            Out::Toast(title, body, tone) => self.toast(title, body, tone, effects),
            Out::Copy(text, title, body) => {
                effects.push(Effect::Copy(text));
                self.toast(title, body, crate::ui::overlay::Tone::Ok, effects);
            },
            Out::PipWindow(action) => effects.push(Effect::PipWindow(action)),
            Out::Fullscreen if self.clips.pip() => {
                self.clips.expanded = !self.clips.expanded;
                effects.push(Effect::PipWindow(chrome::Action::Fullscreen(self.clips.expanded)));
            },
            Out::Fullscreen => {
                self.clips.expanded = !self.chrome.fullscreen;
                effects.push(Effect::Window(chrome::Action::Fullscreen(!self.chrome.fullscreen)));
            },
            Out::PictureInPicture(on) => {
                self.clips.expanded = false;
                effects.push(Effect::PictureInPicture(on));
            },
            Out::Navigate(route) => self.navigate(route, effects),
        }
    }

    fn replace_keeping_scroll(&mut self, route: Route) {
        let scroll = self.history.current().scroll;
        self.history.replace(route);
        self.history.set_scroll(scroll);
    }

    /// Shows a passing notice for a few seconds.
    fn toast(
        &mut self,
        title: String,
        body: Option<String>,
        tone: crate::ui::overlay::Tone,
        effects: &mut Vec<Effect>,
    ) {
        self.toast_serial += 1;
        let id = self.toast_serial;
        self.toasts.push(crate::ui::overlay::Toast { id, title, body, tone });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
        effects.push(Effect::Task(Box::pin(async move {
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            Message::DismissToast(id)
        })));
    }

    /// The saved server in use and who's signed in to it, for what players remember.
    fn who(&self) -> (u64, i64) {
        let server = self.session.config.active.unwrap_or_default();
        let user = self.session.config.active().and_then(|server| server.user.as_ref()).map_or(0, |user| user.id);
        (server, user)
    }

    /// Whether something on screen moves without being asked to, so frames have to keep coming.
    pub fn animating(&self) -> bool {
        if self.books.animating()
            || self.player.as_ref().is_some_and(|player| player.animating())
            || self.clips.open.as_ref().and_then(|open| open.player.as_ref()).is_some_and(|player| player.animating())
        {
            return true;
        }
        let crossing = self
            .transition
            .as_ref()
            .is_some_and(|(start, _)| crate::ui::effects::page_transition(start.elapsed()).is_some());
        crossing && !self.session.look().reduce_motion
            || self
                .gallery
                .as_ref()
                .is_some_and(|gallery| !gallery.look(self.reduce_motion).reduce_motion && gallery.animating())
    }

    /// Handles shell shortcuts, including search and Escape while a text field has focus.
    pub fn listen(&mut self, event: &Event, status: event::Status) -> Option<Message> {
        if (self.music.fullscreen || self.music.expanded)
            && status != event::Status::Captured
            && let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event
        {
            use keyboard::key::Named;
            let message = match key {
                keyboard::Key::Named(Named::Escape) => Some(crate::music::Message::Collapse),
                keyboard::Key::Named(Named::Space)
                    if self.music.fullscreen && !modifiers.control() && !modifiers.alt() && !modifiers.logo() =>
                {
                    Some(crate::music::Message::Toggle)
                },
                keyboard::Key::Named(Named::ArrowRight) if self.music.fullscreen && modifiers.shift() => {
                    Some(crate::music::Message::Next)
                },
                keyboard::Key::Named(Named::ArrowLeft) if self.music.fullscreen && modifiers.shift() => {
                    Some(crate::music::Message::Previous)
                },
                _ => None,
            };
            if let Some(message) = message {
                return Some(Message::Music(self.session.generation, message));
            }
        }
        if status != event::Status::Captured
            && matches!(self.history.current().route, Route::Read(..))
            && let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event
            && let Some(message) = self.books.key(key, *modifiers)
        {
            return Some(Message::Books(self.session.generation, message));
        }
        if self.browsing.dialog.is_some()
            && matches!(
                event,
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                })
            )
        {
            return Some(Message::Browsing(self.session.generation, crate::browsing::Message::Dialog(None)));
        }
        if let Some(message) = self.clip_key(event, status) {
            return Some(message);
        }
        let watching = matches!(self.history.current().route, Route::Watch(..) | Route::Together(_));
        self.listen_in(event, status, watching, false)
    }

    pub fn listen_in(&mut self, event: &Event, status: event::Status, watching: bool, pip: bool) -> Option<Message> {
        if pip && self.clips.pip() {
            let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else { return None };
            if status == event::Status::Captured {
                return None;
            }
            let open = self.clips.open.as_mut()?;
            return open
                .player
                .as_mut()?
                .key(key, *modifiers)
                .map(|m| Message::Clips(self.session.generation, crate::clips::Message::Player(open.id, m)));
        }
        if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event
            && modifiers.command()
            && matches!(key.as_ref(), keyboard::Key::Character("q" | "Q"))
        {
            return Some(Message::Quit);
        }
        if let Some(viewer) = &self.local_video {
            return match event {
                Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                    if status != event::Status::Captured
                        && !modifiers.control()
                        && !modifiers.alt()
                        && !modifiers.logo() =>
                {
                    viewer.key(key).map(Message::LocalVideo)
                },
                _ => None,
            };
        }
        if let Event::Keyboard(keyboard::Event::KeyPressed { key, modified_key, modifiers, .. }) = event
            && let Some(shortcut) =
                crate::keys::zoom(modified_key, *modifiers).or_else(|| crate::keys::zoom(key, *modifiers))
        {
            return Some(Message::Shortcut(shortcut));
        }
        if self.overlay == Some(Overlay::Search)
            && let Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) = event
        {
            match key {
                keyboard::Key::Named(keyboard::key::Named::ArrowDown) => return Some(Message::SearchStep(1)),
                keyboard::Key::Named(keyboard::key::Named::ArrowUp) => return Some(Message::SearchStep(-1)),
                _ => {},
            }
        }
        let shell_shortcuts = self.shell_shortcuts_available();
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if *key == keyboard::Key::Named(keyboard::key::Named::Tab) =>
            {
                Some(Message::Focus(modifiers.shift()))
            },
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if modifiers.command()
                    && matches!(key.as_ref(), keyboard::Key::Character("k" | "K"))
                    && self.allows_shortcut(&Shortcut::ToggleSearch) =>
            {
                Some(Message::Shortcut(Shortcut::ToggleSearch))
            },
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. })
                if *key == keyboard::Key::Named(keyboard::key::Named::Escape)
                    && self.overlay.is_some()
                    && status != event::Status::Captured =>
            {
                Some(Message::Overlay(None))
            },
            _ if status == event::Status::Captured => None,
            Event::Keyboard(keyboard::Event::KeyPressed { key, modified_key, modifiers, .. })
                if watching && self.overlay.is_none() && !self.keys.leading() && self.player.is_some() =>
            {
                let fullscreen = self.chrome.fullscreen;
                let player = self.player.as_mut()?;
                match player.key(key, modified_key, *modifiers, fullscreen) {
                    Some(message) => Some(Message::Player(player.serial, message)),
                    None if player.clipping.is_some() || !shell_shortcuts => None,
                    None => self.keys.press(modified_key, *modifiers, Instant::now()).map(Message::Shortcut),
                }
            },
            Event::Mouse(mouse::Event::CursorMoved { .. }) if watching && self.player.is_some() => {
                let player = self.player.as_ref()?;
                Some(Message::Player(player.serial, crate::player::Message::Poke))
            },
            Event::Keyboard(keyboard::Event::KeyPressed { modified_key: key, modifiers, .. }) if shell_shortcuts => {
                self.keys.press(key, *modifiers, Instant::now()).map(Message::Shortcut)
            },
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) if shell_shortcuts => {
                Some(Message::Shortcut(Shortcut::Back))
            },
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) if shell_shortcuts => {
                Some(Message::Shortcut(Shortcut::Forward))
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                Some(Message::Chrome(chrome::Message::Release))
            },
            _ => None,
        }
    }

    fn shell_shortcuts_available(&self) -> bool {
        self.overlay.is_none() && self.shell_input_available()
    }

    fn shell_input_available(&self) -> bool {
        self.session.screen == crate::session::Screen::Ready
            && self.session.removing.is_none()
            && self.browsing.dialog.is_none()
            && self.unknown_link.is_none()
            && !self.gallery.as_ref().is_some_and(|g| g.modal_open())
            && !self.music.fullscreen
            && !self.music.expanded
    }

    fn allows_shortcut(&self, shortcut: &Shortcut) -> bool {
        match shortcut {
            Shortcut::Zoom(_) => true,
            Shortcut::ToggleSearch if self.overlay == Some(Overlay::Search) => self.shell_input_available(),
            _ => self.shell_shortcuts_available(),
        }
    }

    /// Keys for the open clip's player, as `ClipPlayer.tsx` listens for them.
    fn clip_key(&mut self, event: &Event, status: event::Status) -> Option<Message> {
        let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else { return None };
        if status == event::Status::Captured
            || self.overlay.is_some()
            || self.clips.pip()
            || !matches!(self.history.current().route, Route::Clip(_))
        {
            return None;
        }
        let generation = self.session.generation;
        let open = self.clips.open.as_mut()?;
        if open.confirm {
            return None;
        }
        if self.clips.expanded && *key == keyboard::Key::Named(keyboard::key::Named::Escape) {
            return Some(Message::Clips(
                generation,
                crate::clips::Message::Player(open.id, crate::player::clip_player::Message::Fullscreen),
            ));
        }
        let id = open.id;
        let message = open.player.as_mut()?.key(key, *modifiers)?;
        Some(Message::Clips(generation, crate::clips::Message::Player(id, message)))
    }

    fn shortcut(&mut self, shortcut: Shortcut, effects: &mut Vec<Effect>) {
        match shortcut {
            Shortcut::Zoom(direction) => {
                if self.window_state.zoom(direction) {
                    effects.push(Effect::Scale(self.ui_scale()));
                }
            },
            Shortcut::ToggleSearch => self.toggle(Overlay::Search, effects),
            Shortcut::Search => self.open(Some(Overlay::Search), effects),
            Shortcut::ToggleShortcuts => self.toggle(Overlay::Shortcuts, effects),
            Shortcut::Notifications => self.open(Some(Overlay::Notifications), effects),
            Shortcut::Go(route) => self.navigate(route, effects),
            Shortcut::Back => {
                self.overlay = None;
                let from = self.history.current().route.clone();
                if self.history.back().is_some() {
                    self.transition = (!self.session.look().reduce_motion).then(|| (Instant::now(), from));
                    self.restore_scroll(effects);
                }
            },
            Shortcut::Forward => {
                self.overlay = None;
                let from = self.history.current().route.clone();
                if self.history.forward().is_some() {
                    self.transition = (!self.session.look().reduce_motion).then(|| (Instant::now(), from));
                    self.restore_scroll(effects);
                }
            },
        }
    }

    fn toggle(&mut self, overlay: Overlay, effects: &mut Vec<Effect>) {
        self.open((self.overlay != Some(overlay)).then_some(overlay), effects);
    }

    fn open(&mut self, overlay: Option<Overlay>, effects: &mut Vec<Effect>) {
        self.overlay = overlay;
        if overlay == Some(Overlay::Search) {
            self.query.clear();
            self.browsing.search(String::new(), effects);
            effects.push(Effect::Operate(Box::new(operation::focusable::focus(shell::SEARCH.into()))));
        }
    }

    fn navigate(&mut self, route: Route, effects: &mut Vec<Effect>) {
        self.overlay = None;
        let from = self.history.current().route.clone();
        if self.history.push(route) {
            if !self.session.look().reduce_motion {
                self.transition = Some((Instant::now(), from));
            }
            self.restore_scroll(effects);
        }
    }

    fn restore_scroll(&self, effects: &mut Vec<Effect>) {
        let offset = AbsoluteOffset { x: None, y: Some(self.history.current().scroll) };

        effects.push(Effect::Operate(Box::new(operation::scrollable::scroll_to(
            SCROLL.into(),
            offset,
            Animation::Instant,
        ))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: &str, modifiers: keyboard::Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(key.into()),
            modified_key: keyboard::Key::Character(key.into()),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    #[test]
    fn video_activity_follows_pause_end_and_detached_navigation() {
        use crate::player::Message as PlayerMessage;
        let mut app = App::new(Route::Watch(1, None), WindowState::default());
        app.session.screen = crate::session::Screen::Ready;
        app.player = Some(crate::player::tests::player());
        let serial = app.player.as_ref().unwrap().serial;
        let mut effects = Vec::new();
        app.update(Message::Player(serial, PlayerMessage::Poke), &mut effects);
        assert!(effects.iter().any(|effect| matches!(effect, Effect::VideoActivity(true))));
        effects.clear();
        app.update(Message::Player(serial, PlayerMessage::Toggle), &mut effects);
        assert!(effects.iter().any(|effect| matches!(effect, Effect::VideoActivity(false))));
        effects.clear();
        app.update(Message::Player(serial, PlayerMessage::Toggle), &mut effects);
        app.player.as_mut().unwrap().pip = true;
        effects.clear();
        app.update(Message::Navigate(Route::Home), &mut effects);
        assert!(app.player.is_some());
        assert!(!effects.iter().any(|effect| matches!(effect, Effect::VideoActivity(_))));
        app.player.as_mut().unwrap().time = 1799.0;
        effects.clear();
        app.player.as_mut().unwrap().ended = true;
        app.update(Message::Player(serial, PlayerMessage::Tick), &mut effects);
        assert!(effects.iter().any(|effect| matches!(effect, Effect::VideoActivity(false))));
    }

    #[test]
    fn clip_pip_shortcuts_only_handle_uncaptured_keys_in_the_pip_window() {
        use crate::player::clip_player::{ClipPlayer, Message as ClipMessage};
        let mut app = App::new(Route::Clip(1), WindowState::default());
        app.session.screen = crate::session::Screen::Ready;
        let api = crate::api::Api::new("http://localhost:9876/".parse().unwrap(), None).unwrap();
        let mut effects = vec![];
        app.clips.follow(
            app.session.generation,
            &Route::Clip(1),
            crate::clips::Context { api: &api, runtime: None, who: (0, 0), origin: String::new() },
            &mut effects,
        );
        let mut player = ClipPlayer::new(api, None, "", true, (0, 0), Arc::new(|_| Message::Quit), &mut effects);
        player.pip = true;
        app.clips.open.as_mut().unwrap().player = Some(player);

        let toggle = key("k", keyboard::Modifiers::empty());
        assert!(app.listen(&toggle, event::Status::Ignored).is_none());
        assert!(app.listen_in(&toggle, event::Status::Captured, true, true).is_none());
        assert!(matches!(
            app.listen_in(&toggle, event::Status::Ignored, true, true),
            Some(Message::Clips(_, crate::clips::Message::Player(1, ClipMessage::Toggle)))
        ));
        for (character, expected) in [("k", Shortcut::ToggleSearch), ("=", Shortcut::Zoom(1))] {
            let event = key(character, keyboard::Modifiers::COMMAND);
            assert!(matches!(app.listen(&event, event::Status::Captured), Some(Message::Shortcut(s)) if s == expected));
        }
        let quit = key("q", keyboard::Modifiers::COMMAND);
        assert!(matches!(app.listen(&quit, event::Status::Ignored), Some(Message::Quit)));
    }

    #[test]
    fn search_toggles_while_typing() {
        let mut app = App::new(Route::Home, WindowState::default());
        app.session.screen = crate::session::Screen::Ready;
        let mut effects = Vec::new();
        app.update(Message::Overlay(Some(Overlay::Search)), &mut effects);

        let message = app.listen(&key("k", keyboard::Modifiers::COMMAND), event::Status::Captured).unwrap();
        app.update(message, &mut effects);

        assert_eq!(app.overlay, None);
    }

    #[test]
    fn typing_does_not_trigger_navigation() {
        let mut app = App::new(Route::Home, WindowState::default());

        assert!(app.listen(&key("g", keyboard::Modifiers::empty()), event::Status::Captured).is_none());
        assert!(app.listen(&key("c", keyboard::Modifiers::empty()), event::Status::Ignored).is_none());
    }

    #[test]
    fn shell_shortcuts_only_run_in_the_active_shell() {
        let mut app = App::new(Route::Downloads, WindowState::default());
        let press =
            |app: &mut App, character, modifiers| app.listen(&key(character, modifiers), event::Status::Ignored);
        let bare = keyboard::Modifiers::empty();
        let blocked = |app: &mut App| {
            for character in ["/", "?", "n", "g", "h"] {
                assert!(press(app, character, bare).is_none(), "{character} reached the shell");
            }
            assert!(press(app, "k", keyboard::Modifiers::COMMAND).is_none());
            app.update(Message::Shortcut(Shortcut::Go(Route::Home)), &mut Vec::new());
            assert_eq!(app.history.current().route, Route::Downloads);
        };

        blocked(&mut app);
        app.session.screen = crate::session::Screen::Ready;
        app.overlay = Some(Overlay::Credits);
        blocked(&mut app);
        app.overlay = None;
        app.browsing.dialog = Some(crate::browsing::Dialog::Match(1));
        blocked(&mut app);
        app.browsing.dialog = None;
        app.music.fullscreen = true;
        blocked(&mut app);
        app.music.fullscreen = false;
        app.music.expanded = true;
        blocked(&mut app);
        app.music.expanded = false;

        assert!(press(&mut app, "h", bare).is_none());
        assert!(matches!(press(&mut app, "/", bare), Some(Message::Shortcut(Shortcut::Search))));
        assert!(press(&mut app, "g", bare).is_none());
        assert!(matches!(press(&mut app, "h", bare), Some(Message::Shortcut(Shortcut::Go(Route::Home)))));
    }

    #[test]
    fn shifted_slash_opens_shortcuts() {
        let mut app = App::new(Route::Home, WindowState::default());
        app.session.screen = crate::session::Screen::Ready;
        let mut event = key("/", keyboard::Modifiers::SHIFT);
        if let Event::Keyboard(keyboard::Event::KeyPressed { modified_key, .. }) = &mut event {
            *modified_key = keyboard::Key::Character("?".into());
        }

        assert!(matches!(
            app.listen(&event, event::Status::Ignored),
            Some(Message::Shortcut(Shortcut::ToggleShortcuts))
        ));
    }

    #[test]
    fn zoom_shortcuts_work_while_typing_and_in_dialogs() {
        let state = WindowState::default();
        let mut app = App::new(Route::Home, state);
        app.overlay = Some(Overlay::Credits);
        let mut effects = Vec::new();
        let mut plus = key("=", keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT);
        if let Event::Keyboard(keyboard::Event::KeyPressed { modified_key, .. }) = &mut plus {
            *modified_key = keyboard::Key::Character("+".into());
        }
        for event in [plus, key("=", keyboard::Modifiers::COMMAND)] {
            let message = app.listen(&event, event::Status::Captured).unwrap();
            app.update(message, &mut effects);
        }
        assert_eq!(app.ui_scale(), 1.25);
        assert!(matches!(effects.last(), Some(Effect::Scale(1.25))));
        let message = app.listen(&key("-", keyboard::Modifiers::COMMAND), event::Status::Captured).unwrap();
        app.update(message, &mut effects);
        assert_eq!(app.ui_scale(), 1.1);
        let message = app.listen(&key("0", keyboard::Modifiers::COMMAND), event::Status::Captured).unwrap();
        app.update(message, &mut effects);
        assert_eq!(app.ui_scale(), 1.0);
        assert_eq!(app.window_state.size(), state.size());
        assert_eq!(app.overlay, Some(Overlay::Credits));
        assert!(app.listen(&key("+", keyboard::Modifiers::empty()), event::Status::Captured).is_none());
        assert!(
            app.listen(&key("0", keyboard::Modifiers::COMMAND | keyboard::Modifiers::ALT), event::Status::Captured)
                .is_none()
        );
    }
}

#[cfg(test)]
mod desktop_tests {
    use super::*;

    #[test]
    fn room_close_requires_a_tray_and_explicit_quit_always_exits() {
        let mut app = App::new(Route::Home, WindowState::default());
        let api = crate::api::Api::new("http://localhost:9876/".parse().unwrap(), None).unwrap();
        let mut effects = vec![];
        app.together = Some(crate::together::Together::new(1, api, "ROOM".into(), &mut effects));
        app.history.replace(Route::Together("ROOM".into()));
        effects.clear();
        app.handle(Message::CloseRequested, &mut effects);
        assert!(effects.iter().any(|e| matches!(e, Effect::Exit)));
        effects.clear();
        app.tray_available = true;
        app.handle(Message::CloseRequested, &mut effects);
        assert!(app.hidden);
        assert!(app.together.is_some());
        assert!(effects.iter().any(|e| matches!(e, Effect::Hide)));
        effects.clear();
        app.handle(Message::Quit, &mut effects);
        assert!(effects.iter().any(|e| matches!(e, Effect::Exit)));
        effects.clear();
        app.hidden = false;
        app.session.config.show_tray = false;
        app.handle(Message::CloseRequested, &mut effects);
        assert!(effects.iter().any(|e| matches!(e, Effect::Exit)));
    }

    #[test]
    fn links_preserve_watch_time_and_prompt_before_contacting_unknown_servers() {
        let mut app = App::new(Route::Home, WindowState::default());
        let mut effects = vec![];
        app.open_link("https://example.org/watch/42?t=12", &mut effects);
        assert!(app.unknown_link.is_some());
        assert!(effects.is_empty());
        app.handle(Message::LinkChoice(1), &mut effects);
        assert_eq!(app.pending_route.as_ref().map(|(_, route)| route), Some(&Route::Watch(42, Some(12))));
        assert_eq!(app.session.address, "https://example.org");
        app.unknown_link = Some("cobia://example.org/together/ROOM".into());
        app.handle(Message::LinkChoice(2), &mut effects);
        assert_eq!(app.history.current().route, Route::Together("ROOM".into()));
        assert!(app.together.is_some());
        app.unknown_link = None;
        app.open_link("https://user:password@example.org/title/1", &mut effects);
        assert!(app.unknown_link.is_none());
    }
}

#[cfg(test)]
mod music_link_tests {
    use super::*;
    #[test]
    fn an_unknown_listening_link_can_join_as_a_guest_without_switching_servers() {
        let mut app = App::new(Route::Home, WindowState::default());
        let mut effects = vec![];
        app.unknown_link = Some("cobia://music.example/listen/ROOM".into());
        app.handle(Message::LinkChoice(2), &mut effects);
        assert_eq!(app.history.current().route, Route::Listen("ROOM".into()));
        assert_eq!(app.music.room_code.as_deref(), Some("ROOM"));
        assert!(app.session.config.servers.is_empty());
    }
}
