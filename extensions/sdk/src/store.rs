// SPDX-License-Identifier: MPL-2.0

//! A key-value store of the extension's own, which other extensions can't see. It needs
//! `store = true` in the extension's `Cargo.toml`.
//!
//! Values are written as JSON; [`get_bytes`] and [`set_bytes`] keep bytes as they are.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::Result;

/// The value at `key`, if there is one.
pub async fn get<T: DeserializeOwned>(key: &str) -> Result<Option<T>> {
    match get_bytes(key).await? {
        Some(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        None => Ok(None),
    }
}

/// Puts `value` at `key`, replacing what was there.
pub async fn set<T: Serialize + ?Sized>(key: &str, value: &T) -> Result<()> {
    set_bytes(key, serde_json::to_vec(value)?).await
}

pub async fn get_bytes(key: &str) -> Result<Option<Vec<u8>>> {
    Ok(crate::sys::store_get(key).await?)
}

pub async fn set_bytes(key: &str, value: Vec<u8>) -> Result<()> {
    Ok(crate::sys::store_set(key, value).await?)
}

/// Removes what's at `key`, if anything.
pub async fn delete(key: &str) -> Result<()> {
    Ok(crate::sys::store_delete(key).await?)
}

/// Every key that starts with `prefix`, sorted.
pub async fn keys(prefix: &str) -> Result<Vec<String>> {
    Ok(crate::sys::store_keys(prefix).await?)
}
