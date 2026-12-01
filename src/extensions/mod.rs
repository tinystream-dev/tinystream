// SPDX-License-Identifier: AGPL-3.0-or-later

//! Extensions: WebAssembly components the server runs, which plug into registries and call the
//! host API. Their data lives in the database whether or not this build can run them.

#![cfg_attr(not(feature = "extensions"), allow(dead_code))]

pub mod links;
pub mod logs;
pub mod manifest;
#[cfg(feature = "extensions")]
mod runtime;
pub mod settings;
pub mod store;
