// SPDX-License-Identifier: AGPL-3.0-or-later

use async_graphql::{Context, Enum, SimpleObject, Subscription, Union};
use futures::stream::{BoxStream, StreamExt};
use tokio::sync::broadcast::error::RecvError;

use super::clips::ClipState;
use super::schema::{Ctx, EpisodeNumber};
use super::transcodes::TranscodeState;
use crate::auth::{User, load_user};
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
pub struct TranscodeChanged {
    id: String,
    video_id: i64,
    state: Option<TranscodeState>,
    progress: f32,
    error: Option<String>,
    bytes: Option<i64>,
    file: Option<String>,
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
    TranscodeChanged(TranscodeChanged),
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
        Event::TranscodeChanged { id, video_id, users, state, progress, error, bytes, file } => {
            users.contains(&me).then(|| {
                ServerEvent::TranscodeChanged(TranscodeChanged {
                    id,
                    video_id,
                    state: TranscodeState::parse(&state),
                    progress,
                    error,
                    bytes,
                    file,
                })
            })
        },
    }
}

#[derive(Default)]
pub struct EventSubscription;

#[Subscription]
impl EventSubscription {
    async fn events(&self, ctx: &Context<'_>) -> async_graphql::Result<BoxStream<'static, ServerEvent>> {
        let (state, user) = (ctx.state().clone(), ctx.user()?);
        let mut rx = state.events.subscribe();
        let mut viewer = Viewer::of(user, &state).await?;

        Ok(async_stream::stream! {
            loop {
                match rx.recv().await {
                    Ok(event) => {
                        // Libraries and permissions can change while the subscription is open.
                        if matches!(event, Event::ConfigChanged | Event::UsersChanged) {
                            match load_user(&state, viewer.me).await {
                                Ok(Some(user)) => {
                                    if let Ok(v) = Viewer::of(&user, &state).await {
                                        viewer = v;
                                    }
                                }
                                Ok(None) => break,
                                Err(_) => {}
                            }
                        }

                        if let Some(e) = translate(event, &viewer) {
                            yield e;
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                }
            }
        }
        .boxed())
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

    #[test]
    fn transcode_events_only_reach_requesters() {
        let changed = |users| Event::TranscodeChanged {
            id: "1-720p-none-0123456789abcdef".into(),
            video_id: 1,
            users,
            state: "ready".into(),
            progress: 1.0,
            error: None,
            bytes: Some(1234),
            file: Some("/api/media/1/transcodes/1-720p-none-0123456789abcdef".into()),
        };

        assert!(translate(changed(vec![2]), &viewer(true)).is_none());
        assert!(matches!(
            translate(changed(vec![1, 2]), &viewer(false)),
            Some(ServerEvent::TranscodeChanged(TranscodeChanged {
                video_id: 1,
                state: Some(TranscodeState::Ready),
                ..
            }))
        ));
    }
}
