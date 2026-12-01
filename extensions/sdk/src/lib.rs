// SPDX-License-Identifier: MPL-2.0

mod error;
pub mod form;
pub mod log;
pub mod server;
mod settings;
#[doc(hidden)]
#[path = "private.rs"]
pub mod __private;
#[doc(hidden)]
pub mod sys;
#[cfg(not(target_arch = "wasm32"))]
pub mod testing;

pub use anyhow::{Context, Error, Result, anyhow, bail, ensure};
pub use url::Url;

pub use crate::error::HostError;
pub use crate::settings::{Choices, Library, Map, PerLibrary, Secret, Setting, Settings};
