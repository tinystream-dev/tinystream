// SPDX-License-Identifier: AGPL-3.0-or-later

use std::time::Instant;

use iced_core::keyboard::{Key, key};

use super::{Engine, HUD, Hud, HudKind, Prefs, VOLUME_SAVE};

pub(super) struct Controls {
    pub idle_since: Instant,
    pub hud: Option<Hud>,
    pub drag: Option<f64>,
    pub volume: f64,
    pub muted: bool,
    pub volume_open: bool,
    pub volume_changed: Option<Instant>,
}

impl Controls {
    pub fn new(prefs: &Prefs, muted: bool) -> Self {
        Self {
            idle_since: Instant::now(),
            hud: None,
            drag: None,
            volume: prefs.f64("volume").unwrap_or(1.0).clamp(0.0, 1.0),
            muted,
            volume_open: false,
            volume_changed: None,
        }
    }

    pub fn tick(&mut self, now: Instant) {
        if self.hud.as_ref().is_some_and(|hud| now.duration_since(hud.at) >= HUD) {
            self.hud = None;
        }
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.volume = volume.clamp(0.0, 1.0);
        self.muted = false;
        self.volume_changed = Some(Instant::now());
    }

    pub fn audible_volume(&self) -> f64 {
        if self.muted { 0.0 } else { self.volume }
    }

    pub fn apply_volume(&self, engine: Option<&Engine>) {
        // mpv's volume is cubic; the web's (and this one's) is the plain amplitude.
        if let Some(engine) = engine {
            engine.set("volume", self.audible_volume().cbrt() * 100.0);
        }
    }

    /// Remembers the volume once it's been left alone a moment, or now with `now`.
    pub fn remember_volume(&mut self, prefs: &mut Prefs, now: bool) {
        if self.volume_changed.is_some_and(|at| now || at.elapsed() >= VOLUME_SAVE) {
            self.volume_changed = None;
            prefs.set("volume", self.volume.to_string());
        }
    }

    pub fn poke(&mut self) {
        self.idle_since = Instant::now();
    }

    pub fn flash(&mut self, kind: HudKind) {
        // Seeks the same way add up.
        let kind = match (&self.hud, kind) {
            (Some(Hud { kind: HudKind::Seek(before), .. }), HudKind::Seek(by)) if before.signum() == by.signum() => {
                HudKind::Seek(before + by)
            },
            (_, kind) => kind,
        };
        self.hud = Some(Hud { kind, at: Instant::now() });
    }

    pub fn key<M>(&mut self, key: &Key, toggle: M, seek_by: fn(f64) -> M, mute: M) -> Option<M> {
        let message = match key.as_ref() {
            Key::Named(key::Named::Space) | Key::Character("k" | "K") => toggle,
            Key::Named(key::Named::ArrowLeft) => seek_by(-5.0),
            Key::Named(key::Named::ArrowRight) => seek_by(5.0),
            Key::Character("m" | "M") => {
                self.flash(HudKind::Volume(if self.muted { self.volume } else { 0.0 }));
                mute
            },
            _ => return None,
        };
        self.poke();
        Some(message)
    }

    pub fn seek_target(&mut self, to: f64, duration: f64) -> f64 {
        self.poke();
        to.max(0.0).min(if duration > 0.0 { duration } else { f64::INFINITY })
    }
}
