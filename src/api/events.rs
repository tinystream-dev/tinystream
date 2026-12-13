// SPDX-License-Identifier: AGPL-3.0-or-later

use std::future::Future;

use async_graphql::{Context, Enum, SimpleObject, Subscription, Union};
use futures::stream::{BoxStream, StreamExt};
use sqlx::SqlitePool;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;

use super::clips::ClipState;
use super::schema::{Ctx, EpisodeNumber};
use crate::auth::{User, load_user, session_active, token_hash};
use crate::error::ApiError;
use crate::events::Event;
use crate::notifications::Notification;
use crate::state::AppState;

#[derive(SimpleObject)]
pub struct ConfigChanged {
    error: Option<String>,
}

#[derive(SimpleObject)]
pub struct ScanStarted {
    library: String,
}

#[derive(SimpleObject)]
pub struct ScanFinished {
    library: String,
    titles: usize,
    videos: usize,
    skipped: usize,
}

#[derive(SimpleObject)]
pub struct LibraryChanged {
    library: String,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataStatus {
    Fetching,
    Updated,
    Failed,
}

#[derive(SimpleObject)]
pub struct MetadataChanged {
    title_id: i64,
    status: MetadataStatus,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangedList {
    Downloads,
    RenameSuggestions,
    Requests,

    Users,

    Notifications,

    Appearance,

    Playlists,
}

#[derive(SimpleObject)]
pub struct ListChanged {
    list: ChangedList,
}

#[derive(SimpleObject)]
pub struct SeriesChanged {
    series_id: i64,
}

#[derive(SimpleObject)]
pub struct EpisodesImported {
    library: String,
    show: String,
    title_id: Option<i64>,
    episodes: Vec<EpisodeNumber>,
}

#[derive(SimpleObject)]
pub struct NotificationReceived {
    notification: Notification,
}

#[derive(SimpleObject)]
pub struct ClipChanged {
    clip_id: i64,

    state: Option<ClipState>,

    progress: Option<f32>,
}

#[derive(SimpleObject)]
pub struct QueueChanged {
    by: Option<String>,
}

#[derive(SimpleObject)]
pub struct PlaybackChanged {
    client: String,
    track_id: Option<i64>,
    /// Seconds in, as of when it was sent.
    position: f64,
    paused: bool,
}

/// An extension's view changed; ask for it again.
#[derive(SimpleObject)]
pub struct ExtensionViewChanged {
    extension: String,
}

#[derive(Union)]
#[graphql(name = "Event")]
pub enum ServerEvent {
    ConfigChanged(ConfigChanged),
    ScanStarted(ScanStarted),
    ScanFinished(ScanFinished),
    LibraryChanged(LibraryChanged),
    MetadataChanged(MetadataChanged),
    ListChanged(ListChanged),
    SeriesChanged(SeriesChanged),
    EpisodesImported(EpisodesImported),
    NotificationReceived(NotificationReceived),
    ClipChanged(ClipChanged),
    QueueChanged(QueueChanged),
    PlaybackChanged(PlaybackChanged),
    ExtensionViewChanged(ExtensionViewChanged),
}

struct Viewer {
    me: i64,
    admin: bool,
    libraries: Vec<String>,
}

impl Viewer {
    async fn of(user: &User, state: &AppState) -> async_graphql::Result<Self> {
        Ok(Self { me: user.id, admin: user.is_admin, libraries: user.libraries(state).await? })
    }

    fn sees(&self, library: &str) -> bool {
        self.libraries.iter().any(|l| l == library)
    }
}

fn translate(event: Event, viewer: &Viewer) -> Option<ServerEvent> {
    let me = viewer.me;
    let list = |list| Some(ServerEvent::ListChanged(ListChanged { list }));
    let metadata = |title_id, status| Some(ServerEvent::MetadataChanged(MetadataChanged { title_id, status }));

    match event {
        Event::ConfigChanged => Some(ServerEvent::ConfigChanged(ConfigChanged { error: None })),
        // The previous settings stay in use, so only admins, who can fix the file, hear about it.
        Event::ConfigError { message } => {
            viewer.admin.then_some(ServerEvent::ConfigChanged(ConfigChanged { error: Some(message) }))
        },
        Event::ScanStarted { library } => {
            viewer.sees(&library).then_some(ServerEvent::ScanStarted(ScanStarted { library }))
        },
        Event::ScanFinished { library, items, media, skipped } => viewer
            .sees(&library)
            .then_some(ServerEvent::ScanFinished(ScanFinished { library, titles: items, videos: media, skipped })),
        Event::LibraryChanged { library } => {
            viewer.sees(&library).then_some(ServerEvent::LibraryChanged(LibraryChanged { library }))
        },
        Event::MetadataFetching { item_id } => metadata(item_id, MetadataStatus::Fetching),
        Event::MetadataUpdated { item_id } => metadata(item_id, MetadataStatus::Updated),
        Event::MetadataFailed { item_id } => metadata(item_id, MetadataStatus::Failed),
        Event::DownloadsChanged => list(ChangedList::Downloads),
        Event::RenamesChanged => list(ChangedList::RenameSuggestions),
        Event::RequestsChanged | Event::Requested { .. } | Event::RequestDecided { .. } => list(ChangedList::Requests),
        Event::UsersChanged => list(ChangedList::Users),
        Event::SessionsChanged { .. } => None,
        Event::SeriesChanged { series_id } => Some(ServerEvent::SeriesChanged(SeriesChanged { series_id })),
        Event::Imported { library, show, item_id, episodes } => viewer.sees(&library).then(|| {
            ServerEvent::EpisodesImported(EpisodesImported {
                library,
                show,
                title_id: item_id,
                episodes: episodes.into_iter().map(Into::into).collect(),
            })
        }),
        Event::Notified { user_id, notification } => {
            (user_id == me).then_some(ServerEvent::NotificationReceived(NotificationReceived { notification }))
        },
        Event::NotificationsChanged { user_id } => {
            (user_id == me).then_some(ServerEvent::ListChanged(ListChanged { list: ChangedList::Notifications }))
        },
        Event::AppearanceChanged { user_id } => user_id
            .is_none_or(|u| u == me)
            .then_some(ServerEvent::ListChanged(ListChanged { list: ChangedList::Appearance })),
        Event::QueueChanged { user_id, by } => {
            (user_id == me).then_some(ServerEvent::QueueChanged(QueueChanged { by }))
        },
        Event::PlaybackChanged { user_id, client, track_id, position, paused } => (user_id == me)
            .then_some(ServerEvent::PlaybackChanged(PlaybackChanged { client, track_id, position, paused })),
        Event::PlaylistsChanged => list(ChangedList::Playlists),
        Event::ExtensionViewChanged { extension, user_id } => user_id
            .is_none_or(|u| u == me)
            .then_some(ServerEvent::ExtensionViewChanged(ExtensionViewChanged { extension })),
        Event::ClipChanged { clip_id, users, state, progress } => users
            .contains(&me)
            .then(|| ServerEvent::ClipChanged(ClipChanged { clip_id, state: ClipState::parse(&state), progress })),
    }
}

fn stream<F, Fut>(
    db: SqlitePool,
    mut rx: broadcast::Receiver<Event>,
    mut viewer: Viewer,
    token_hash: String,
    reload: F,
) -> BoxStream<'static, ServerEvent>
where
    F: Fn(i64) -> Fut + Send + 'static,
    Fut: Future<Output = Result<Option<Viewer>, ()>> + Send,
{
    async_stream::stream! {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    if matches!(event, Event::SessionsChanged { user_id } if user_id == viewer.me) {
                        if matches!(session_active(&db, &token_hash).await, Ok(false)) {
                            break;
                        }
                        continue;
                    }

                    // Libraries and permissions can change while the subscription is open.
                    if matches!(event, Event::ConfigChanged | Event::UsersChanged) {
                        if matches!(event, Event::UsersChanged)
                            && matches!(session_active(&db, &token_hash).await, Ok(false))
                        {
                            break;
                        }

                        match reload(viewer.me).await {
                            Ok(Some(v)) => viewer = v,
                            Ok(None) => break,
                            Err(()) => {}
                        }
                    }

                    if let Some(e) = translate(event, &viewer) {
                        if matches!(session_active(&db, &token_hash).await, Ok(false)) {
                            break;
                        }
                        yield e;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    if matches!(session_active(&db, &token_hash).await, Ok(false)) {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            }
        }
    }
    .boxed()
}

#[derive(Default)]
pub struct EventSubscription;

#[Subscription]
impl EventSubscription {
    async fn events(&self, ctx: &Context<'_>) -> async_graphql::Result<BoxStream<'static, ServerEvent>> {
        let (state, user) = (ctx.state().clone(), ctx.user()?);
        let token_hash = ctx.session().token.as_deref().map(token_hash).ok_or_else(ApiError::unauthorized)?;
        let rx = state.events.subscribe();

        if !session_active(&state.db, &token_hash).await? {
            return Err(ApiError::unauthorized().into());
        }

        let viewer = Viewer::of(user, &state).await?;
        let db = state.db.clone();

        Ok(stream(db, rx, viewer, token_hash, move |id| {
            let state = state.clone();
            async move {
                match load_user(&state, id).await {
                    Ok(Some(user)) => match Viewer::of(&user, &state).await {
                        Ok(v) => Ok(Some(v)),
                        Err(_) => Err(()),
                    },
                    Ok(None) => Ok(None),
                    Err(_) => Err(()),
                }
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewer(admin: bool) -> Viewer {
        Viewer { me: 1, admin, libraries: vec!["Movies".into()] }
    }

    #[test]
    fn config_errors_only_reach_admins() {
        let error = || Event::ConfigError { message: "api-key = \"abc".into() };

        assert!(translate(error(), &viewer(false)).is_none());
        assert!(matches!(
            translate(error(), &viewer(true)),
            Some(ServerEvent::ConfigChanged(ConfigChanged { error: Some(_) }))
        ));
        assert!(matches!(
            translate(Event::ConfigChanged, &viewer(false)),
            Some(ServerEvent::ConfigChanged(ConfigChanged { error: None }))
        ));
    }

    #[test]
    fn library_events_only_reach_who_sees_the_library() {
        let events = |library: &str| {
            let library = library.to_string();
            [
                Event::ScanStarted { library: library.clone() },
                Event::ScanFinished { library: library.clone(), items: 1, media: 1, skipped: 0 },
                Event::LibraryChanged { library: library.clone() },
                Event::Imported { library, show: "Show".into(), item_id: None, episodes: vec![(1, 1)] },
            ]
        };

        for event in events("Hidden") {
            assert!(translate(event, &viewer(true)).is_none());
        }

        for event in events("Movies") {
            assert!(translate(event, &viewer(false)).is_some());
        }
    }

    #[test]
    fn stale_views_reach_whose_they_are() {
        let changed = |user_id| Event::ExtensionViewChanged { extension: "dev.example.probe".into(), user_id };

        assert!(translate(changed(Some(2)), &viewer(false)).is_none());
        assert!(matches!(
            translate(changed(Some(1)), &viewer(false)),
            Some(ServerEvent::ExtensionViewChanged(ExtensionViewChanged { extension })) if extension == "dev.example.probe"
        ));
        assert!(translate(changed(None), &viewer(false)).is_some());
    }

    async fn sessions_db(hash: &str, last_seen: i64) -> SqlitePool {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();

        sqlx::raw_sql(
            "CREATE TABLE sessions (token_hash TEXT PRIMARY KEY, user_id INTEGER NOT NULL, created_at INTEGER NOT NULL, last_seen INTEGER NOT NULL);",
        )
        .execute(&db)
        .await
        .unwrap();

        sqlx::query("INSERT INTO sessions (token_hash, user_id, created_at, last_seen) VALUES (?, 1, ?, ?)")
            .bind(hash)
            .bind(last_seen)
            .bind(last_seen)
            .execute(&db)
            .await
            .unwrap();

        db
    }

    #[tokio::test]
    async fn revoking_session_terminates_stream() {
        let hash = token_hash("secret-token");
        let db = sessions_db(&hash, crate::db::now()).await;
        let events = crate::events::Events::new();

        let mut s =
            stream(db.clone(), events.subscribe(), viewer(false), hash.clone(), |_| async { Ok(Some(viewer(false))) });

        events.send(Event::QueueChanged { user_id: 1, by: None });
        assert!(matches!(s.next().await, Some(ServerEvent::QueueChanged(_))));

        events.send(Event::SessionsChanged { user_id: 1 });
        events.send(Event::QueueChanged { user_id: 1, by: Some("still-signed-in".into()) });
        assert!(matches!(s.next().await, Some(ServerEvent::QueueChanged(_))));

        sqlx::query("DELETE FROM sessions WHERE token_hash = ?").bind(&hash).execute(&db).await.unwrap();
        events.send(Event::SessionsChanged { user_id: 1 });
        events.send(Event::QueueChanged { user_id: 1, by: Some("should-not-arrive".into()) });

        assert!(s.next().await.is_none());
    }

    #[tokio::test]
    async fn expired_session_terminates_stream() {
        let hash = token_hash("expired-token");
        let db = sessions_db(&hash, 0).await;
        let events = crate::events::Events::new();

        let mut s = stream(db, events.subscribe(), viewer(false), hash, |_| async { Ok(Some(viewer(false))) });

        events.send(Event::QueueChanged { user_id: 1, by: None });
        assert!(s.next().await.is_none());
    }
}
