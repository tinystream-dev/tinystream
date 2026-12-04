// SPDX-License-Identifier: AGPL-3.0-or-later

//! Random bytes for tokens, codes and salts, so each use only says how long it is and how it's
//! written.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;

pub fn bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    rand::rng().fill_bytes(&mut bytes);
    bytes
}

/// `N` random bytes as lowercase hex.
pub fn hex<const N: usize>() -> String {
    hex::encode(bytes::<N>())
}

/// `N` random bytes as unpadded URL-safe base64.
pub fn base64<const N: usize>() -> String {
    URL_SAFE_NO_PAD.encode(bytes::<N>())
}
