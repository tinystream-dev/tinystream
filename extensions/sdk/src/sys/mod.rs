// SPDX-License-Identifier: MPL-2.0

//! What the SDK calls into: tinystream through the `tinystream:ext` imports in a component, and
//! the [`TestHost`](crate::testing::TestHost) anywhere else.

#[cfg(target_arch = "wasm32")]
pub mod bindings;
#[cfg(target_arch = "wasm32")]
mod convert;
#[cfg(target_arch = "wasm32")]
pub mod exports;
#[cfg(target_arch = "wasm32")]
mod wasm;

#[cfg(target_arch = "wasm32")]
pub use exports::current as running;
#[cfg(target_arch = "wasm32")]
pub use wasm::*;

#[cfg(not(target_arch = "wasm32"))]
pub use crate::testing::host::*;
