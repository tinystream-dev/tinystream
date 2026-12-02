// SPDX-License-Identifier: MPL-2.0

//! What's in the libraries. It needs `library = true` in the extension's `Cargo.toml`.

use crate::{Library, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryKind {
    Video,
    Music,
    Books,
}

/// Where a library's shows and movies get their metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Anilist,
    Tmdb,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryInfo {
    pub name: Library,
    pub kind: LibraryKind,
    pub provider: Option<Provider>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Show,
    Movie,
}

/// A show or movie in a library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: i64,
    pub library: Library,
    pub kind: ItemKind,
    pub title: String,
    pub year: Option<i32>,
    pub overview: Option<String>,
    /// A picture's URL.
    pub poster: Option<String>,
    pub provider: Option<Provider>,
    /// Its ID at its provider.
    pub provider_id: Option<String>,
}

pub async fn libraries() -> Result<Vec<LibraryInfo>> {
    Ok(crate::sys::libraries().await?)
}

/// The show or movie with this ID.
pub async fn item(id: i64) -> Result<Option<Item>> {
    Ok(crate::sys::item(id).await?)
}

/// Shows and movies whose title matches `query`, best first, from every library.
pub async fn search(query: &str) -> Result<Vec<Item>> {
    Ok(crate::sys::search(query, None).await?)
}

/// Shows and movies in `library` whose title matches `query`, best first.
pub async fn search_in(library: &str, query: &str) -> Result<Vec<Item>> {
    Ok(crate::sys::search(query, Some(library)).await?)
}
