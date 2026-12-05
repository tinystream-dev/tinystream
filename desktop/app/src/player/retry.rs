// SPDX-License-Identifier: AGPL-3.0-or-later

//! Picking playback up again from where it was after the stream breaks: a few tries, waiting 1,
//! 2, 4… seconds before each.

use std::time::{Duration, Instant};

/// How many times it tries before giving up.
pub const RETRIES: u32 = 5;

#[derive(Debug, Default)]
pub struct Retry {
    tries: u32,
    at: Option<Instant>,
}

impl Retry {
    /// Plans the next try, or returns false when it has tried enough already.
    pub fn schedule(&mut self) -> bool {
        if self.tries >= RETRIES {
            return false;
        }
        self.at = Some(Instant::now() + Duration::from_secs(1 << self.tries));
        self.tries += 1;
        true
    }

    /// Starts counting tries afresh, once playback goes well again or someone asks.
    pub fn reset(&mut self) {
        self.tries = 0;
    }

    /// Forgets a planned try, when the stream is rebuilt anyway.
    pub fn cancel(&mut self) {
        self.at = None;
    }

    /// Whether it's time for the planned try; true once.
    pub fn due(&mut self, now: Instant) -> bool {
        let due = self.at.is_some_and(|at| now >= at);
        if due {
            self.at = None;
        }
        due
    }

    #[cfg(test)]
    pub fn pending(&self) -> bool {
        self.at.is_some()
    }

    /// Makes a planned try due now.
    #[cfg(test)]
    pub fn hurry(&mut self) {
        if self.at.is_some() {
            self.at = Some(Instant::now());
        }
    }
}
