// SPDX-License-Identifier: MPL-2.0

//! The fake tinystream that [`TestHost`](super::TestHost) runs extensions against. The SDK calls
//! into it as it calls into tinystream in a component.

use std::cell::RefCell;
use std::rc::Rc;
use std::task::Waker;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use crate::log::Level;

/// When a test's clock starts: 2026-01-01, midnight UTC.
const START: Duration = Duration::from_secs(1_767_225_600);

/// What a test's tinystream holds.
pub(crate) struct State {
    /// The virtual time, since the Unix epoch.
    pub now: Duration,
    /// Futures waiting for the clock, and when they're done.
    pub sleepers: Vec<(Duration, Waker)>,
    /// The extension's settings, which `setting:` hosts are read from.
    pub settings: Map<String, Value>,
    pub public_url: Option<String>,
    pub version: String,
    pub logs: Vec<(Level, String)>,
}

impl State {
    pub fn new() -> Self {
        Self {
            now: START,
            sleepers: Vec::new(),
            settings: Map::new(),
            public_url: Some("https://tinystream.test".into()),
            version: "0.0.0".into(),
            logs: Vec::new(),
        }
    }

    /// Moves the clock to `to`, waking whatever waited for it.
    pub fn set_now(&mut self, to: Duration) {
        self.now = self.now.max(to);
        let now = self.now;
        for (_, waker) in self.sleepers.extract_if(.., |(until, _)| *until <= now) {
            waker.wake();
        }
    }

    pub fn next_sleeper(&self) -> Option<Duration> {
        self.sleepers.iter().map(|(until, _)| *until).min()
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

pub(crate) fn install(state: Rc<RefCell<State>>) {
    CURRENT.with(|current| *current.borrow_mut() = Some(state));
}

/// Takes `state` out, unless another test host took its place.
pub(crate) fn uninstall(state: &Rc<RefCell<State>>) {
    CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        if current.as_ref().is_some_and(|c| Rc::ptr_eq(c, state)) {
            *current = None;
        }
    });
}

fn current() -> Option<Rc<RefCell<State>>> {
    CURRENT.with(|current| current.borrow().clone())
}

pub(crate) fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let state = current().expect("outside tinystream, extensions call into it only from a TestHost's test");
    f(&mut state.borrow_mut())
}

/// Moves the clock to the end of the first sleep, when something sleeps. The executor does it once
/// everything waits.
pub(crate) fn wake_next_sleeper() -> bool {
    let Some(state) = current() else { return false };
    let mut state = state.borrow_mut();
    match state.next_sleeper() {
        Some(until) => {
            state.set_now(until);
            true
        },
        None => false,
    }
}

pub fn now() -> SystemTime {
    UNIX_EPOCH + with(|s| s.now)
}

pub fn log(level: Level, message: &str) {
    with(|s| s.logs.push((level, message.to_string())));
}

pub fn public_url() -> Option<String> {
    with(|s| s.public_url.clone())
}

pub fn version() -> String {
    with(|s| s.version.clone())
}
