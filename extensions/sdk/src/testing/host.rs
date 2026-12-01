// SPDX-License-Identifier: MPL-2.0

//! The fake tinystream that [`TestHost`](super::TestHost) runs extensions against. The SDK calls
//! into it as it calls into tinystream in a component.

use std::cell::RefCell;
use std::rc::Rc;

use crate::log::Level;

/// What a test's tinystream holds.
pub(crate) struct State {
    pub public_url: Option<String>,
    pub version: String,
    pub logs: Vec<(Level, String)>,
}

impl Default for State {
    fn default() -> Self {
        Self { public_url: Some("https://tinystream.test".into()), version: "0.0.0".into(), logs: Vec::new() }
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

pub(crate) fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let state = CURRENT.with(|current| current.borrow().clone());
    let state = state.expect("extensions call into tinystream only inside a TestHost when they aren't in tinystream");
    f(&mut state.borrow_mut())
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
