// SPDX-License-Identifier: MPL-2.0

//! Shows and movies that the libraries' metadata providers know, whether a library has them or
//! not, like the ones people can request. It needs `library = true` in the extension's
//! `Cargo.toml`.

use crate::Result;
use crate::library::Provider;

/// A show or movie a metadata provider knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    pub provider: Provider,
    /// Its ID at the provider.
    pub id: String,
    pub name: String,
    pub year: Option<i32>,
    pub overview: Option<String>,
    /// A picture's URL.
    pub poster: Option<String>,
}

/// Titles that `library`'s provider knows and that match `query`, best first.
pub async fn find_titles(library: &str, query: &str) -> Result<Vec<Title>> {
    Ok(crate::sys::find_titles(library, query).await?)
}
