// SPDX-License-Identifier: MPL-2.0

//! Facts about the tinystream server the extension runs in.

use url::Url;

/// Where people open tinystream, like `https://media.example.com`, when it's known.
pub fn public_url() -> Option<Url> {
    crate::sys::public_url().and_then(|url| Url::parse(&url).ok())
}

/// tinystream's version, like `0.41.0`.
pub fn version() -> String {
    crate::sys::version()
}
