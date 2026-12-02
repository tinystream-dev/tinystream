// SPDX-License-Identifier: MPL-2.0

//! tinystream accounts, and what an extension does on their behalf, with their permissions and
//! limits. Each operation needs its name under `users` in the extension's `Cargo.toml`, like
//! `users = ["request", "invite", "decide"]`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Result;
use crate::metadata::Title;

/// A tinystream account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct User(i64);

impl User {
    pub fn from_id(id: i64) -> Self {
        Self(id)
    }

    pub fn id(self) -> i64 {
        self.0
    }

    /// Their username, and whether they're an admin, if the account still exists. It needs `users`
    /// or `accounts` in the extension's `Cargo.toml`.
    pub async fn account(self) -> Result<Option<Account>> {
        Ok(crate::sys::user(self.0).await?)
    }

    /// Asks for a show or movie on their behalf. It needs `"request"` under `users`.
    pub async fn request(self, request: NewRequest) -> Result<Requested> {
        Ok(crate::sys::request_title(self.0, request).await?)
    }

    /// Makes an invite on their behalf, which can't give more than they have. It needs `"invite"`
    /// under `users`.
    pub async fn invite(self, invite: NewInvite) -> Result<Invite> {
        Ok(crate::sys::create_invite(self.0, invite).await?)
    }

    /// Approves a pending request on their behalf, if they may manage requests. Whoever asked for
    /// it hears about it. It needs `"decide"` under `users`.
    pub async fn approve(self, request: i64) -> Result<Requested> {
        Ok(crate::sys::decide_request(self.0, request, true).await?)
    }

    /// Declines a pending request on their behalf, if they may manage requests. It needs
    /// `"decide"` under `users`.
    pub async fn decline(self, request: i64) -> Result<Requested> {
        Ok(crate::sys::decide_request(self.0, request, false).await?)
    }
}

/// The request with this ID, as it is now: someone may have decided it since it was made. It
/// needs `"request"` or `"decide"` under `users`.
pub async fn find_request(id: i64) -> Result<Option<Requested>> {
    Ok(crate::sys::get_request(id).await?)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub user: User,
    pub username: String,
    pub admin: bool,
}

/// A show or movie to ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRequest {
    pub library: String,
    /// The title's ID at the library's provider.
    pub title_id: String,
    pub name: String,
    pub year: Option<i32>,
    pub poster: Option<String>,
    pub overview: Option<String>,
    pub note: Option<String>,
}

impl NewRequest {
    /// Asks for `title`, found with [`metadata::find_titles`](crate::metadata::find_titles), in
    /// `library`.
    pub fn new(library: impl Into<String>, title: &Title) -> Self {
        Self {
            library: library.into(),
            title_id: title.id.clone(),
            name: title.name.clone(),
            year: title.year,
            poster: title.poster.clone(),
            overview: title.overview.clone(),
            note: None,
        }
    }

    /// A note for whoever approves it.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestState {
    Pending,
    Approved,
    Declined,
}

/// A request that was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Requested {
    pub id: i64,
    pub state: RequestState,
}

/// An invite to make. It works once, for a week, and gives the defaults, until told otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct NewInvite {
    pub label: String,
    /// How many accounts can be made with it, 1 to 1000.
    pub max_uses: u32,
    /// How long it works, 1 to 8760 hours.
    pub hours: u32,
    /// The permissions the new accounts start with, in the shape of the API's
    /// `PermissionOverridesInput`, like `{"libraries": ["Anime"]}`. `None` follows the defaults.
    pub scope: Option<Value>,
}

impl NewInvite {
    pub fn new(label: impl Into<String>) -> Self {
        Self { label: label.into(), max_uses: 1, hours: 24 * 7, scope: None }
    }

    pub fn uses(mut self, max_uses: u32) -> Self {
        self.max_uses = max_uses;
        self
    }

    pub fn hours(mut self, hours: u32) -> Self {
        self.hours = hours;
        self
    }

    pub fn scope(mut self, scope: Value) -> Self {
        self.scope = Some(scope);
        self
    }

    /// Lets the new accounts see only `libraries`.
    pub fn libraries<L: Into<String>>(self, libraries: impl IntoIterator<Item = L>) -> Self {
        let libraries: Vec<String> = libraries.into_iter().map(Into::into).collect();
        self.scope(serde_json::json!({ "libraries": libraries }))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub id: i64,
    pub url: String,
    /// Unix seconds.
    pub expires_at: i64,
}
