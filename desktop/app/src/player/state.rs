// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use iced_widget::image::Handle;

use super::{PREVIEW_STEP, RETRIES};

#[derive(Default)]
pub(super) struct Retry {
    pub attempts: u32,
    pub at: Option<Instant>,
}

impl Retry {
    pub fn schedule(&mut self, now: Instant) -> bool {
        if self.attempts >= RETRIES {
            return false;
        }
        self.at = Some(now + Duration::from_secs(1 << self.attempts));
        self.attempts += 1;
        true
    }

    pub fn due(&mut self, now: Instant) -> bool {
        self.at.take_if(|at| now >= *at).is_some()
    }
}

#[derive(Default)]
pub(super) enum Lazy<T> {
    #[default]
    Unrequested,
    Pending,
    Loaded(Option<T>),
}

impl<T> Lazy<T> {
    pub fn begin(&mut self) -> bool {
        if !matches!(self, Self::Unrequested) {
            return false;
        }
        *self = Self::Pending;
        true
    }

    pub fn get(&self) -> Option<&T> {
        match self {
            Self::Loaded(value) => value.as_ref(),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Previews {
    pub frames: HashMap<u32, Handle>,
    wanted: Option<(u32, Instant)>,
    pending: HashSet<u32>,
    shown: Option<u32>,
    pub failed: bool,
}

impl Previews {
    pub fn hover(&mut self, at: f64, now: Instant) {
        let step = (at / PREVIEW_STEP as f64).floor() as u32 * PREVIEW_STEP;
        if self.wanted.is_none_or(|(wanted, _)| wanted != step) {
            self.wanted = Some((step, now));
        }
    }

    pub fn tick(&mut self, now: Instant) -> Option<u32> {
        let (step, since) = self.wanted?;
        if self.failed || now.duration_since(since) < Duration::from_millis(60) {
            return None;
        }
        if self.frames.contains_key(&step) {
            self.shown = Some(step);
            return None;
        }
        Some(step)
    }

    pub fn begin(&mut self, step: u32) -> bool {
        !self.failed && !self.frames.contains_key(&step) && self.pending.insert(step)
    }

    pub fn loaded(&mut self, step: u32, handle: Option<Handle>) {
        self.pending.remove(&step);
        if let Some(handle) = handle {
            self.frames.insert(step, handle);
            self.shown = Some(step);
        } else {
            self.failed = true;
        }
    }

    pub fn shown(&self) -> Option<&Handle> {
        self.frames.get(&self.shown?)
    }
}
