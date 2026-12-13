// SPDX-License-Identifier: MPL-2.0

//! What the SDK calls into: tinystream through the `tinystream:ext` imports in a component, and
//! the [`TestHost`](crate::testing::TestHost) anywhere else.

/// `From` between a WIT enum and the SDK's own, which name the same cases.
#[cfg(target_arch = "wasm32")]
macro_rules! mirror {
    ($from:ty => $to:ty { $($case:ident),* $(,)? }) => {
        impl From<$from> for $to {
            fn from(value: $from) -> Self {
                type From = $from;
                type To = $to;
                match value {
                    $(From::$case => To::$case,)*
                }
            }
        }
    };
}

#[cfg(target_arch = "wasm32")]
pub mod bindings;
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
