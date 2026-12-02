// SPDX-License-Identifier: MPL-2.0

//! Linking tinystream accounts to accounts somewhere else, like Discord. tinystream owns the page
//! people confirm a link on, and the table of linked identities. It needs `accounts = true` in the
//! extension's `Cargo.toml`.
//!
//! Each tinystream account links to at most one identity per extension, and each identity to one
//! tinystream account. Linking again replaces the old link.

use crate::{Result, User};

/// An account somewhere else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub id: String,
    /// What to call it on the confirm page, like a Discord username.
    pub name: String,
}

impl Identity {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self { id: id.into(), name: name.into() }
    }
}

/// A link that works once, for 10 minutes. Whoever opens it while signed in to tinystream links
/// `identity` to their account.
pub async fn link_url(identity: Identity) -> Result<String> {
    Ok(crate::sys::link_url(identity).await?)
}

/// The tinystream account linked to the identity with this ID.
pub async fn user_of(identity: &str) -> Result<Option<User>> {
    Ok(crate::sys::user_of(identity).await?)
}

/// The identity linked to `user`.
pub async fn identity_of(user: User) -> Result<Option<Identity>> {
    Ok(crate::sys::identity_of(user).await?)
}

pub async fn unlink(user: User) -> Result<()> {
    Ok(crate::sys::unlink(user).await?)
}
