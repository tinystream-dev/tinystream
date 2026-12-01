// SPDX-License-Identifier: MPL-2.0

use std::fmt;

/// Why a call into tinystream failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// The extension didn't ask for this in its `Cargo.toml`, or the admin didn't approve it.
    Denied(String),
    /// There's nothing with that name or ID.
    NotFound(String),
    /// tinystream understood the call but won't do it: a permission, a limit, or bad input.
    Refused(String),
    /// Something went wrong along the way, like the network or the database.
    Failed(String),
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HostError::Denied(m) => write!(f, "not allowed: {m}"),
            HostError::NotFound(m) => write!(f, "not found: {m}"),
            HostError::Refused(m) | HostError::Failed(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for HostError {}

/// An error as tinystream shows it: with its causes, on one line.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn shown(error: &anyhow::Error) -> String {
    format!("{error:#}")
}
