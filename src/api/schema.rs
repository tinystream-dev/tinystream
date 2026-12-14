// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::Arc;

use async_graphql::{Context, InputObject, MergedObject, MergedSubscription, Schema, SchemaBuilder, SimpleObject};
use axum::http::HeaderMap;

use super::appearance::{AppearanceMutation, AppearanceQuery};
use super::auth::{AuthMutation, AuthQuery};
#[cfg(feature = "torrent")]
use super::automation::{AutomationMutation, AutomationQuery};
use super::books::{BookMutation, BookQuery};
use super::clips::{ClipMutation, ClipQuery};
use super::discovery::DiscoveryQuery;
use super::email::{EmailMutation, EmailQuery};
use super::events::EventSubscription;
use super::extension_admin::{ExtensionAdminMutation, ExtensionAdminQuery};
use super::extensions::{ExtensionMutation, ExtensionQuery};
use super::invites::{InviteMutation, InviteQuery};
use super::library::{LibraryMutation, LibraryQuery};
use super::listen::{ListenMutation, ListenQuery};
use super::music::{MusicMutation, MusicQuery};
use super::notifications::{NotificationMutation, NotificationQuery};
use super::settings::{SettingsMutation, SettingsQuery};
use super::subtitles::{SubtitleMutation, SubtitleQuery};
use super::together::{RoomMutation, RoomQuery};
use super::users::{UserMutation, UserQuery};
use crate::auth::User;
use crate::auth::permissions::Permissions;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

#[cfg(feature = "torrent")]
#[derive(MergedObject, Default)]
pub struct Query(
    AuthQuery,
    InviteQuery,
    EmailQuery,
    ExtensionQuery,
    ExtensionAdminQuery,
    UserQuery,
    LibraryQuery,
    MusicQuery,
    BookQuery,
    DiscoveryQuery,
    RoomQuery,
    ListenQuery,
    ClipQuery,
    SubtitleQuery,
    NotificationQuery,
    SettingsQuery,
    AppearanceQuery,
    AutomationQuery,
);

#[cfg(not(feature = "torrent"))]
#[derive(MergedObject, Default)]
pub struct Query(
    AuthQuery,
    InviteQuery,
    EmailQuery,
    ExtensionQuery,
    ExtensionAdminQuery,
    UserQuery,
    LibraryQuery,
    MusicQuery,
    BookQuery,
    DiscoveryQuery,
    RoomQuery,
    ListenQuery,
    ClipQuery,
    SubtitleQuery,
    NotificationQuery,
    SettingsQuery,
    AppearanceQuery,
);

#[cfg(feature = "torrent")]
#[derive(MergedObject, Default)]
pub struct Mutation(
    AuthMutation,
    InviteMutation,
    EmailMutation,
    ExtensionMutation,
    ExtensionAdminMutation,
    UserMutation,
    LibraryMutation,
    MusicMutation,
    BookMutation,
    RoomMutation,
    ListenMutation,
    ClipMutation,
    SubtitleMutation,
    NotificationMutation,
    SettingsMutation,
    AppearanceMutation,
    AutomationMutation,
);

#[cfg(not(feature = "torrent"))]
#[derive(MergedObject, Default)]
pub struct Mutation(
    AuthMutation,
    InviteMutation,
    EmailMutation,
    ExtensionMutation,
    ExtensionAdminMutation,
    UserMutation,
    LibraryMutation,
    MusicMutation,
    BookMutation,
    RoomMutation,
    ListenMutation,
    ClipMutation,
    SubtitleMutation,
    NotificationMutation,
    SettingsMutation,
    AppearanceMutation,
);

#[derive(MergedSubscription, Default)]
pub struct Subscription(EventSubscription);

pub type AppSchema = Schema<Query, Mutation, Subscription>;

/// How much one request may ask for. Every field counts once, aliases included, so one request
/// can't ask for the same thing hundreds of times.
const COMPLEXITY: usize = 400;

/// What a field that reads a media file or does a lot of searching costs toward [`COMPLEXITY`].
pub(super) const SLOW: usize = 25;

fn limited() -> SchemaBuilder<Query, Mutation, Subscription> {
    Schema::build(Query::default(), Mutation::default(), Subscription::default())
        .limit_depth(16)
        .limit_complexity(COMPLEXITY)
}

pub fn build(state: Arc<AppState>) -> AppSchema {
    let stats_loader =
        async_graphql::dataloader::DataLoader::new(super::library::StatsLoader(state.db.clone()), tokio::spawn)
            .delay(std::time::Duration::ZERO);
    let item_loader =
        async_graphql::dataloader::DataLoader::new(super::library::ItemRowLoader(state.db.clone()), tokio::spawn)
            .delay(std::time::Duration::ZERO);
    limited().data(state).data(stats_loader).data(item_loader).finish()
}

#[cfg(test)]
pub fn sdl() -> String {
    Schema::build(Query::default(), Mutation::default(), Subscription::default()).finish().sdl()
}

pub struct Session {
    pub user: Option<User>,
    pub token: Option<String>,
    pub headers: HeaderMap,
    pub ip: Option<std::net::IpAddr>,
    pub secure: bool,
}

pub trait Ctx {
    fn state(&self) -> &Arc<AppState>;
    fn session(&self) -> &Session;

    fn maybe_user(&self) -> Option<&User> {
        self.session().user.as_ref()
    }

    fn user(&self) -> ApiResult<&User> {
        self.maybe_user().ok_or_else(ApiError::unauthorized)
    }
    fn admin(&self) -> ApiResult<&User> {
        let user = self.user()?;
        if user.is_admin { Ok(user) } else { Err(ApiError::forbidden()) }
    }

    fn allowed(&self, can: impl FnOnce(&Permissions) -> bool) -> ApiResult<&User> {
        let user = self.user()?;
        if can(&user.permissions) { Ok(user) } else { Err(ApiError::forbidden()) }
    }

    fn access(&self) -> ApiResult<Arc<Access>> {
        Ok(Arc::new(Access::User(self.user()?.clone())))
    }
}

impl Ctx for Context<'_> {
    fn state(&self) -> &Arc<AppState> {
        self.data_unchecked::<Arc<AppState>>()
    }

    fn session(&self) -> &Session {
        self.data_unchecked::<Session>()
    }
}

#[derive(Debug, Clone)]
pub enum Access {
    User(User),

    Room { code: String, host: User, item_id: i64 },
}

impl Access {
    pub fn person(&self) -> &User {
        match self {
            Access::User(u) => u,
            Access::Room { host, .. } => host,
        }
    }

    pub fn user(&self) -> Option<&User> {
        match self {
            Access::User(u) => Some(u),
            Access::Room { .. } => None,
        }
    }

    pub fn room(&self) -> Option<&str> {
        match self {
            Access::User(_) => None,
            Access::Room { code, .. } => Some(code),
        }
    }

    pub fn sees(&self, item_id: i64, library: &str) -> bool {
        match self {
            Access::User(u) => u.permissions.can_see(library),
            Access::Room { item_id: room_item, .. } => *room_item == item_id,
        }
    }
}

#[derive(SimpleObject, InputObject, Debug, Clone, Copy, PartialEq, Eq)]
#[graphql(input_name = "EpisodeNumberInput")]
pub struct EpisodeNumber {
    pub season: u32,
    pub episode: u32,
}

impl From<(u32, u32)> for EpisodeNumber {
    fn from((season, episode): (u32, u32)) -> Self {
        Self { season, episode }
    }
}

impl From<EpisodeNumber> for (u32, u32) {
    fn from(n: EpisodeNumber) -> Self {
        (n.season, n.episode)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_graphql::extensions::{Extension, ExtensionContext, ExtensionFactory, NextExecute};
    use async_graphql::parser::parse_query;
    use async_graphql::parser::types::{DocumentOperations, ExecutableDocument};
    use async_graphql::{Request, Response, ValidationMode, Value};

    /// Checks requests without running them.
    struct DryRun;

    impl ExtensionFactory for DryRun {
        fn create(&self) -> Arc<dyn Extension> {
            Arc::new(DryRun)
        }
    }

    #[async_graphql::async_trait::async_trait]
    impl Extension for DryRun {
        async fn execute(&self, _: &ExtensionContext<'_>, _: Option<&str>, _: NextExecute<'_>) -> Response {
            Response::new(Value::Null)
        }
    }

    /// Every request the apps make, by where it's from.
    fn client_requests() -> Vec<(String, Request)> {
        let root = env!("CARGO_MANIFEST_DIR");
        let mut out = Vec::new();

        for app in ["web", "mobile"] {
            let generated = std::fs::read_to_string(format!("{root}/{app}/src/gql/graphql.ts")).unwrap();

            for part in generated.split("new TypedDocumentString(`").skip(1) {
                let doc = part.split('`').next().unwrap();
                let first = doc.trim_start();

                if ["query", "mutation", "subscription"].iter().any(|k| first.starts_with(k)) {
                    let name = first.split(['(', '{', ' ']).nth(1).unwrap_or_default();
                    out.push((format!("{app} {name}"), Request::new(doc)));
                }
            }
        }

        let mut desktop = std::fs::read_to_string(format!("{root}/packages/shared/fragments.graphql")).unwrap();

        for entry in std::fs::read_dir(format!("{root}/desktop/app/graphql")).unwrap() {
            desktop.push_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap());
        }

        let doc = parse_query(&desktop).unwrap();
        let DocumentOperations::Multiple(operations) = &doc.operations else { unreachable!() };

        for (name, operation) in operations {
            let mut one = Request::new("");
            one.set_parsed_query(ExecutableDocument {
                operations: DocumentOperations::Multiple([(name.clone(), operation.clone())].into()),
                fragments: doc.fragments.clone(),
            });
            out.push((format!("desktop {name}"), one.operation_name(name.as_str())));
        }

        out
    }

    async fn check(req: Request) -> Result<(), String> {
        let schema = super::limited().validation_mode(ValidationMode::Fast).extension(DryRun).finish();

        match schema.execute(req).await.errors.first() {
            Some(e) => Err(e.message.clone()),
            None => Ok(()),
        }
    }

    #[tokio::test]
    async fn the_apps_requests_fit_the_limits() {
        let requests = client_requests();
        assert!(requests.len() > 100);

        for (name, req) in requests {
            check(req).await.unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }

    #[tokio::test]
    async fn asking_for_the_same_thing_many_times_is_too_much() {
        let aliased = |field: &str, n: usize| (0..n).map(|i| format!("a{i}: {field} ")).collect::<String>();
        assert!(check(Request::new(format!("{{ {} }}", aliased("viewer { id }", 20)))).await.is_ok());
        assert!(check(Request::new(format!("{{ {} }}", aliased("viewer { id }", 500)))).await.is_err());
        assert!(
            check(Request::new(format!("{{ {} }}", aliased("search(query: \"a\") { __typename }", 20)))).await.is_err()
        );
    }

    #[cfg(all(feature = "torrent", feature = "metadata"))]
    #[test]
    fn schema_file_is_current() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/packages/shared/schema.graphql");
        let sdl = super::sdl();

        if std::env::var_os("COBIA_WRITE_SCHEMA").is_some() {
            std::fs::write(path, &sdl).unwrap();
            return;
        }

        let current = std::fs::read_to_string(path).unwrap_or_default();

        assert!(
            current == sdl,
            "packages/shared/schema.graphql is out of date; run `COBIA_WRITE_SCHEMA=1 cargo test schema_file_is_current`, \
             then `bun run codegen` in web/"
        );
    }
}
