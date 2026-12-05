// SPDX-License-Identifier: MPL-2.0

//! What tinystream and its extensions agree on, kept in one place so the server, the SDK's test
//! host and `cargo tinystream` can't drift apart: what a manifest may say, the limits tinystream
//! keeps to, and how a signature sits in a component.

pub mod limits;
pub mod manifest;
pub mod signature;
