// SPDX-License-Identifier: MPL-2.0

use super::bindings::tinystream::ext as wit;
use crate::log::Level;

pub fn log(level: Level, message: &str) {
    let level = match level {
        Level::Debug => wit::log::Level::Debug,
        Level::Info => wit::log::Level::Info,
        Level::Warn => wit::log::Level::Warn,
        Level::Error => wit::log::Level::Error,
    };
    wit::log::write(level, message);
}

pub fn public_url() -> Option<String> {
    wit::server::public_url()
}

pub fn version() -> String {
    wit::server::version()
}
