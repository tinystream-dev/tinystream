// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions reach in the running server.

use std::sync::Arc;

use futures::future::BoxFuture;

use super::runtime::Backend;
use super::runtime::bindings::tinystream::ext::library::{self, LibraryInfo, LibraryKind, Title};
use super::runtime::bindings::tinystream::ext::types::Error;
use crate::config::{self, LibraryKind as Kind};
use crate::metadata::ItemKind;
use crate::state::AppState;

/// Holds the server weakly: the server holds the runtime, which holds this.
pub struct Server(pub std::sync::Weak<AppState>);

impl Server {
    fn state(&self) -> Result<Arc<AppState>, Error> {
        self.0.upgrade().ok_or_else(|| Error::Failed("tinystream is shutting down".into()))
    }
}

fn provider(p: config::Provider) -> library::Provider {
    match p {
        config::Provider::Anilist => library::Provider::Anilist,
        config::Provider::Tmdb => library::Provider::Tmdb,
    }
}

impl Backend for Server {
    fn public_url(&self) -> Option<String> {
        self.0.upgrade()?.public_url()
    }

    fn libraries(&self) -> Vec<LibraryInfo> {
        let Some(state) = self.0.upgrade() else { return Vec::new() };
        state
            .config
            .current()
            .libraries
            .iter()
            .map(|l| LibraryInfo {
                name: l.name.clone(),
                kind: match l.kind {
                    Kind::Video => LibraryKind::Video,
                    Kind::Music => LibraryKind::Music,
                    Kind::Books => LibraryKind::Books,
                },
                provider: l.metadata_provider.map(provider),
            })
            .collect()
    }

    fn find_titles<'a>(&'a self, library: &'a str, query: &'a str) -> BoxFuture<'a, Result<Vec<Title>, Error>> {
        Box::pin(async move {
            let state = self.state()?;
            let found = state.config.current().library(library).map(|l| l.metadata_provider);
            let source = match found {
                None => return Err(Error::NotFound(format!("there's no library called {library}"))),
                Some(None) => return Err(Error::Refused(format!("{library} doesn't use AniList or TMDB"))),
                Some(Some(p)) => p,
            };

            let mut titles = Vec::new();
            for kind in [ItemKind::Show, ItemKind::Movie] {
                let found = state
                    .metadata
                    .search(&state, source, kind, query.trim(), None)
                    .await
                    .map_err(|e| Error::Failed(format!("{e:#}")))?;

                titles.extend(found.into_iter().map(|c| Title {
                    provider: provider(c.provider),
                    id: c.id,
                    name: c.title,
                    year: c.year.and_then(|y| i32::try_from(y).ok()),
                    overview: c.overview,
                    poster: c.poster,
                }));
            }

            Ok(titles)
        })
    }
}
