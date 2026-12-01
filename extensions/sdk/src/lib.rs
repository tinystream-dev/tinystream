// SPDX-License-Identifier: MPL-2.0

mod error;
pub mod log;
pub mod server;
#[doc(hidden)]
pub mod sys;
#[cfg(not(target_arch = "wasm32"))]
pub mod testing;

pub use anyhow::{Context, Error, Result, anyhow, bail, ensure};
pub use url::Url;

pub use crate::error::HostError;
