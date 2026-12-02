// SPDX-License-Identifier: MPL-2.0

//! Lines for the extension's log, which admins read on its page. The [`debug!`](crate::debug),
//! [`info!`](crate::info), [`warn!`](crate::warn) and [`error!`](crate::error) macros write them
//! like `format!`.

use std::fmt::Display;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

/// Writes `message` to the log.
pub fn write(level: Level, message: impl Display) {
    crate::sys::log(level, &message.to_string());
}

/// Writes a debug line to the log, like `format!`.
#[macro_export]
macro_rules! debug {
    ($($arg:tt)+) => { $crate::log::write($crate::log::Level::Debug, ::std::format_args!($($arg)+)) };
}

/// Writes a line to the log, like `format!`.
#[macro_export]
macro_rules! info {
    ($($arg:tt)+) => { $crate::log::write($crate::log::Level::Info, ::std::format_args!($($arg)+)) };
}

/// Writes a warning to the log, like `format!`.
#[macro_export]
macro_rules! warn {
    ($($arg:tt)+) => { $crate::log::write($crate::log::Level::Warn, ::std::format_args!($($arg)+)) };
}

/// Writes an error to the log, like `format!`.
#[macro_export]
macro_rules! error {
    ($($arg:tt)+) => { $crate::log::write($crate::log::Level::Error, ::std::format_args!($($arg)+)) };
}
