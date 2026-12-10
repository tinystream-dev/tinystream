// SPDX-License-Identifier: AGPL-3.0-or-later

//! # tinystream desktop
//!
//! The native tinystream client: the web UI's desktop layout in iced, with video through libmpv and
//! subtitles through rustyass.

#![recursion_limit = "256"]

mod api;
mod app;
mod books;
mod browsing;
mod chrome;
mod clips;
mod gpu_time;
mod images;
mod keys;
mod music;
mod offline;
mod passkeys;
mod paths;
mod platform;
mod player;
mod route;
mod runner;
mod secrets;
mod servers;
mod session;
mod settings;
mod shell;
#[cfg(debug_assertions)]
mod snapshot;
#[cfg(test)]
mod test_support;
mod together;
mod ui;
mod updates;
mod window_state;

use std::process::ExitCode;

use iced_core::window;
use iced_winit::winit::event_loop::EventLoop;
use tracing_subscriber::EnvFilter;

use crate::app::{App, Message};
use crate::platform::Desktop;
use crate::route::Route;
use crate::runner::{Runner, UserEvent};
use crate::window_state::{MIN_SIZE, WindowState};

/// The Wayland app id and X11 class, matching the desktop entry (#96).
#[cfg(target_os = "linux")]
const APP_ID: &str = "dev.tinystream.app";

fn main() -> ExitCode {
    // The Windows console shows escape codes as they are.
    tracing_subscriber::fmt()
        .with_ansi(cfg!(not(windows)))
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn")),
        )
        .init();

    tracing::debug!(config = ?paths::config_dir(), state = ?paths::state_dir(), cache = ?paths::cache_dir(), "paths");

    let mut fonts = iced_wgpu::graphics::text::font_system().write().expect("font system");
    fonts.load_font(std::borrow::Cow::Borrowed(ui::text::GEIST));
    fonts.raw().db_mut().set_sans_serif_family("Geist");
    drop(fonts);

    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::error!("can't start the async runtime: {error}");
            return ExitCode::FAILURE;
        },
    };
    let flags = Flags::parse();
    // A path like `/title/12` opens that screen, as web links will (#92).
    let argument = flags.argument.clone();
    let route = argument.as_deref().and_then(Route::parse).unwrap_or(Route::Home);
    let state = WindowState::load();
    #[cfg(target_os = "linux")]
    let platform_specific =
        window::settings::PlatformSpecific { application_id: APP_ID.to_owned(), ..Default::default() };
    // Undecorated windows lose the shadow and Snap layouts otherwise.
    #[cfg(windows)]
    let platform_specific = window::settings::PlatformSpecific { undecorated_shadow: true, ..Default::default() };
    #[cfg(not(any(target_os = "linux", windows)))]
    let platform_specific = window::settings::PlatformSpecific::default();
    let settings = window::Settings {
        size: state.size(),
        maximized: state.maximized,
        min_size: Some(MIN_SIZE),
        decorations: false,
        platform_specific,
        ..window::Settings::default()
    };

    let mut app = App::new(route, state);
    app.runtime = Some(runtime.handle().clone());
    if let Some(path) = &flags.video {
        match path
            .canonicalize()
            .and_then(|path| if path.is_file() { Ok(path) } else { Err(std::io::Error::other("not a video file")) })
        {
            Ok(path) => app.local_file = Some(path),
            Err(error) => {
                tracing::error!("can't open local video: {error}");
                return ExitCode::FAILURE;
            },
        }
    }
    if let Some(link) = argument.filter(|arg| arg.contains("://")) {
        app.pending_link = Some(link);
    }
    if cfg!(debug_assertions) && flags.gallery {
        let mut gallery = ui::gallery::Gallery::default();
        gallery.style = flags.style;
        gallery.custom = flags.custom;
        gallery.still = flags.still;
        gallery.scroll = flags.scroll;
        match flags.scene.as_deref() {
            Some("dialog") => {
                gallery.update(ui::gallery::Message::Dialog(true), false);
            },
            Some("sheet") => {
                gallery.update(ui::gallery::Message::Sheet(true), false);
            },
            Some("toast") => {
                gallery.update(ui::gallery::Message::Toast, false);
            },
            _ => {},
        }
        app.gallery = Some(gallery);
    }
    #[cfg(debug_assertions)]
    if let Some(path) = &flags.snapshot {
        app.session.system_dark = !flags.light;
        if app.gallery.is_none()
            && let Some(scene) = &flags.scene
        {
            if let Err(error) = runtime.block_on(app.session.preview(scene)) {
                tracing::error!("can't prepare the snapshot: {error:#}");
                return ExitCode::FAILURE;
            }
            if matches!(scene.as_str(), "settings" | "credits") {
                app.history = route::History::new(Route::Settings);
                app.settings.tab = settings::Tab::Desktop;
            }
            if scene == "settings" {
                offline::preview(&mut app);
            }
            browsing::preview::prepare(&mut app, scene, flags.style, flags.custom, flags.still);
            app.history.set_scroll(flags.scroll);
            if scene == "credits" {
                app.overlay = Some(app::Overlay::Credits);
            }
            if scene == "account" {
                app.overlay = Some(app::Overlay::Account);
            }
            if scene == "shortcuts" {
                app.overlay = Some(app::Overlay::Shortcuts);
            }
        }
        return match snapshot::snapshot(&mut app, flags.size, flags.scale, flags.pointer, path, &flags.input()) {
            Ok(messages) => {
                tracing::debug!(?messages, "snapshot input");
                ExitCode::SUCCESS
            },
            Err(error) => {
                tracing::error!("can't take the snapshot: {error:#}");
                ExitCode::FAILURE
            },
        };
    }
    let event_loop = match EventLoop::<UserEvent>::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            tracing::error!("can't connect to the display: {error}");
            return ExitCode::FAILURE;
        },
    };

    let proxy = event_loop.create_proxy();
    let sender = proxy.clone();
    runtime.spawn(platform::Current::watch_button_layout(Box::new(move |layout| {
        let _ = sender.send_event(UserEvent::Message(Message::ButtonLayout(layout)));
    })));
    let sender = proxy.clone();
    runtime.spawn(platform::Current::watch_reduced_motion(Box::new(move |reduce| {
        let _ = sender.send_event(UserEvent::Message(Message::ReducedMotion(reduce)));
    })));

    let sender = proxy.clone();
    let integration = runtime.block_on(platform::Current::integration(
        std::env::args().skip(1).collect(),
        std::sync::Arc::new(move |command| {
            let _ = sender.send_event(UserEvent::Desktop(command));
        }),
    ));
    let integration = match integration {
        Ok(None) => return ExitCode::SUCCESS,
        Ok(Some(integration)) => Some(integration),
        Err(error) => {
            tracing::warn!("desktop services unavailable: {error}");
            None
        },
    };
    let mut runner = Runner::new(app, settings, proxy, runtime.handle().clone());
    runner.integration = integration;
    let result = event_loop.run_app(&mut runner);
    runtime.block_on(runner.finish());
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        },
    }
}

/// What the command line asks for: a route or link, and the development switches.
struct Flags {
    argument: Option<String>,
    video: Option<std::path::PathBuf>,
    /// `--gallery`: the design system's gallery instead of the app.
    gallery: bool,
    /// `--style flat|glass` and `--custom`, for the gallery.
    style: ui::Style,
    custom: bool,
    light: bool,
    still: Option<bool>,
    scroll: f32,
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    scene: Option<String>,
    /// `--snapshot <file.png>`, with `--size <w>x<h>`, `--scale <factor>` and `--pointer <x>,<y>`;
    /// `--drag <x>,<y>` presses at the pointer and holds it there.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    snapshot: Option<std::path::PathBuf>,
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    size: iced_core::Size<u32>,
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    scale: f32,
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pointer: Option<iced_core::Point>,
    click: bool,
    right_click: bool,
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    drag: Option<iced_core::Point>,
    key: Option<String>,
}

/// `<x>,<y>`.
fn point(p: &str) -> Option<iced_core::Point> {
    let (x, y) = p.split_once(',')?;
    Some(iced_core::Point::new(x.parse().ok()?, y.parse().ok()?))
}

impl Flags {
    #[cfg(debug_assertions)]
    fn input(&self) -> Vec<iced_core::Event> {
        use iced_core::{Event, keyboard, mouse};
        let mut events = Vec::new();
        if self.right_click {
            events.extend([
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
            ]);
        }
        if self.click {
            events.extend([
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
        }
        if let Some(position) = self.drag {
            events.extend([
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::CursorMoved { position }),
            ]);
        }
        // Several keys, one after another, are separated by commas (`Tab,Tab`).
        for key in self.key.iter().flat_map(|keys| keys.split(',')) {
            let named = match key {
                "Escape" => keyboard::key::Named::Escape,
                "Tab" => keyboard::key::Named::Tab,
                "ArrowDown" => keyboard::key::Named::ArrowDown,
                "ArrowUp" => keyboard::key::Named::ArrowUp,
                "Space" => keyboard::key::Named::Space,
                _ => keyboard::key::Named::Enter,
            };
            events.push(Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(named),
                modified_key: keyboard::Key::Named(named),
                physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::empty(),
                text: None,
                repeat: false,
            }));
        }
        events
    }

    fn parse() -> Self {
        let mut flags = Self {
            argument: None,
            video: None,
            gallery: false,
            style: ui::Style::Layered,
            custom: false,
            light: false,
            still: None,
            scroll: 0.0,
            scene: None,
            snapshot: None,
            size: iced_core::Size::new(1280, 800),
            scale: 1.0,
            pointer: None,
            click: false,
            right_click: false,
            drag: None,
            key: None,
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--video" => flags.video = Some(args.next().unwrap_or_default().into()),
                "--gallery" => flags.gallery = true,
                "--click" => flags.click = true,
                "--right-click" => flags.right_click = true,
                "--key" => flags.key = args.next(),
                "--custom" => flags.custom = true,
                "--light" => flags.light = true,
                "--reduce-motion" => flags.still = Some(true),
                "--scroll" => flags.scroll = args.next().and_then(|s| s.parse().ok()).unwrap_or(0.0),
                "--scene" => flags.scene = args.next(),
                "--style" => {
                    flags.style = match args.next().as_deref() {
                        Some("flat") => ui::Style::Flat,
                        Some("glass") => ui::Style::Glass,
                        _ => ui::Style::Layered,
                    }
                },
                "--snapshot" => flags.snapshot = args.next().map(Into::into),
                "--size" => {
                    if let Some((w, h)) = args.next().as_deref().and_then(|size| size.split_once('x')) {
                        flags.size = iced_core::Size::new(w.parse().unwrap_or(1280), h.parse().unwrap_or(800));
                    }
                },
                "--scale" => flags.scale = args.next().and_then(|s| s.parse().ok()).unwrap_or(1.0),
                "--pointer" => flags.pointer = args.next().as_deref().and_then(point),
                "--drag" => flags.drag = args.next().as_deref().and_then(point),
                _ => flags.argument = Some(arg),
            }
        }
        flags
    }
}
