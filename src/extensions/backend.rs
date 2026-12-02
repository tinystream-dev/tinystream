// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions reach in the running server.

use std::sync::Arc;

use futures::future::BoxFuture;

use super::runtime::Backend;
use super::runtime::bindings::tinystream::ext::library::{self, LibraryInfo, LibraryKind, Title};
use super::runtime::bindings::tinystream::ext::types::Error;
use super::runtime::bindings::tinystream::ext::users::{Invite, NewInvite, NewRequest, Request, RequestState};
use crate::auth::permissions::Overrides;
use crate::auth::{invites, load_user};
use crate::config::{self, LibraryKind as Kind};
use crate::events::Event;
use crate::metadata::ItemKind;
use crate::state::AppState;

/// Holds the server weakly: the server holds the runtime, which holds this.
pub struct Server(pub std::sync::Weak<AppState>);

impl Server {
    fn state(&self) -> Result<Arc<AppState>, Error> {
        self.0.upgrade().ok_or_else(|| Error::Failed("tinystream is shutting down".into()))
    }

    async fn user(&self, state: &AppState, id: i64) -> Result<crate::auth::User, Error> {
        load_user(state, id).await?.ok_or_else(|| Error::NotFound(format!("there's no user {id}")))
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

            // Together, since extensions like the Discord bot suggest titles as people type.
            let (shows, movies) = futures::join!(
                state.metadata.search(&state, source, ItemKind::Show, query.trim(), None),
                state.metadata.search(&state, source, ItemKind::Movie, query.trim(), None),
            );

            let mut titles = Vec::new();
            for found in [shows, movies] {
                let found = found.map_err(|e| Error::Failed(format!("{e:#}")))?;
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

    fn request(&self, user: i64, request: NewRequest) -> BoxFuture<'_, Result<Request, Error>> {
        Box::pin(async move {
            #[cfg(feature = "torrent")]
            {
                let state = self.state()?;
                let user = self.user(&state, user).await?;
                let input = crate::api::automation::NewRequest {
                    library: request.library,
                    provider_id: request.title_id,
                    name: request.name,
                    year: request.year.map(i64::from),
                    poster: request.poster,
                    overview: request.overview,
                    note: request.note,
                };
                let id = crate::api::automation::create_request(&state, &user, input).await?;
                let st: String =
                    sqlx::query_scalar("SELECT state FROM requests WHERE id = ?").bind(id).fetch_one(&state.db).await?;
                Ok(Request { id, state: request_state(&st) })
            }

            #[cfg(not(feature = "torrent"))]
            {
                let _ = (user, request);
                Err(Error::Refused("this tinystream was built without requests (the `torrent` feature)".into()))
            }
        })
    }

    fn invite(&self, user: i64, invite: NewInvite) -> BoxFuture<'_, Result<Invite, Error>> {
        Box::pin(async move {
            let state = self.state()?;
            let creator = self.user(&state, user).await?;
            let scope = match invite.scope.as_deref() {
                Some(json) => scope(json)?,
                None => Overrides::default(),
            };

            let base = state.public_url().ok_or_else(|| Error::Refused(crate::mail::NO_PUBLIC_URL.into()))?;
            let (made, token) = invites::create(
                &state.db,
                &creator,
                &invite.label,
                i64::from(invite.max_uses),
                i64::from(invite.hours),
                &scope,
            )
            .await?;

            let url = format!("{}/invite#{token}", base.trim_end_matches('/'));
            Ok(Invite { id: made.id, url, expires_at: made.expires_at })
        })
    }

    fn get_request(&self, id: i64) -> BoxFuture<'_, Result<Option<Request>, Error>> {
        Box::pin(async move {
            let state = self.state()?;
            let found: Option<String> = sqlx::query_scalar("SELECT state FROM requests WHERE id = ?")
                .bind(id)
                .fetch_optional(&state.db)
                .await?;
            Ok(found.map(|st| Request { id, state: request_state(&st) }))
        })
    }

    fn decide(&self, user: i64, id: i64, approve: bool) -> BoxFuture<'_, Result<Request, Error>> {
        Box::pin(async move {
            #[cfg(feature = "torrent")]
            {
                let state = self.state()?;
                let user = self.user(&state, user).await?;
                crate::api::automation::decide(&state, &user, id, approve).await?;
                let st: String =
                    sqlx::query_scalar("SELECT state FROM requests WHERE id = ?").bind(id).fetch_one(&state.db).await?;
                Ok(Request { id, state: request_state(&st) })
            }

            #[cfg(not(feature = "torrent"))]
            {
                let _ = (user, id, approve);
                Err(Error::Refused("this tinystream was built without requests (the `torrent` feature)".into()))
            }
        })
    }

    fn view_changed(&self, extension: &str, user: Option<i64>) {
        if let Some(state) = self.0.upgrade() {
            state.events.send(Event::ExtensionViewChanged { extension: extension.to_string(), user_id: user });
        }
    }
}

fn request_state(state: &str) -> RequestState {
    match state {
        "approved" => RequestState::Approved,
        "declined" => RequestState::Declined,
        _ => RequestState::Pending,
    }
}

/// Reads permission overrides, refusing names it doesn't know: a misspelled limit would otherwise
/// leave the invite following the defaults.
fn scope(json: &str) -> Result<Overrides, Error> {
    let bad = |e: serde_json::Error| Error::Refused(format!("the scope isn't permission overrides: {e}"));
    let given: serde_json::Map<String, serde_json::Value> = serde_json::from_str(json).map_err(bad)?;
    let scope: Overrides = serde_json::from_value(serde_json::Value::Object(given.clone())).map_err(bad)?;
    let known = serde_json::to_value(&scope).map_err(bad)?;

    let unknown: Vec<&str> = given
        .iter()
        .filter(|(name, value)| !value.is_null() && known.get(name.as_str()).is_none())
        .map(|(name, _)| name.as_str())
        .collect();

    if unknown.is_empty() {
        Ok(scope)
    } else {
        Err(Error::Refused(format!("the scope has permissions tinystream doesn't know: {}", unknown.join(", "))))
    }
}
