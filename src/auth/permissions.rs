// SPDX-License-Identifier: AGPL-3.0-or-later

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::config::{Config, RequestMode};
use crate::error::ApiResult;
use crate::state::AppState;

const DEFAULTS_KEY: &str = "permission-defaults";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, async_graphql::SimpleObject, async_graphql::InputObject)]
#[graphql(input_name = "PermissionsInput")]
#[serde(rename_all = "camelCase", default)]
pub struct Permissions {
    pub all_libraries: bool,

    pub libraries: Vec<String>,

    pub request: bool,

    pub auto_approve: bool,

    pub request_limit: u32,

    pub manage_requests: bool,

    pub manage_shows: bool,

    pub downloads: bool,

    pub edit_metadata: bool,

    pub watch_together: bool,

    pub share_links: bool,

    pub clip: bool,

    pub clip_max_length: u32,

    pub clip_limit: u32,

    pub clip_storage: u32,

    pub clip_links: bool,

    pub offline_downloads: bool,

    pub invite: bool,

    pub invite_limit: u32,

    pub manage_extensions: bool,
}

impl Default for Permissions {
    fn default() -> Self {
        Self {
            all_libraries: true,
            libraries: Vec::new(),
            request: false,
            auto_approve: false,
            request_limit: 0,
            manage_requests: false,
            manage_shows: false,
            downloads: false,
            edit_metadata: false,
            watch_together: true,
            share_links: false,
            clip: true,
            clip_max_length: 60,
            clip_limit: 50,
            clip_storage: 2048,
            clip_links: false,
            offline_downloads: false,
            invite: false,
            invite_limit: 0,
            manage_extensions: false,
        }
    }
}

impl Permissions {
    pub fn everything() -> Self {
        Self {
            all_libraries: true,
            libraries: Vec::new(),
            request: true,
            auto_approve: true,
            request_limit: 0,
            manage_requests: true,
            manage_shows: true,
            downloads: true,
            edit_metadata: true,
            watch_together: true,
            share_links: true,
            clip: true,
            clip_max_length: 0,
            clip_limit: 0,
            clip_storage: 0,
            clip_links: true,
            offline_downloads: true,
            invite: true,
            invite_limit: 0,
            manage_extensions: true,
        }
    }

    fn from_config(config: &Config) -> Self {
        let mode = config.requests.mode.unwrap_or_default();

        Self {
            request: mode != RequestMode::Off,
            auto_approve: mode == RequestMode::Auto,
            request_limit: config.requests.max_open.unwrap_or(0),
            ..Self::default()
        }
    }

    pub fn can_see(&self, library: &str) -> bool {
        self.all_libraries || self.libraries.iter().any(|l| l == library)
    }
}

#[derive(
    Debug, Clone, Default, PartialEq, Serialize, Deserialize, async_graphql::SimpleObject, async_graphql::InputObject,
)]
#[graphql(name = "PermissionOverrides", input_name = "PermissionOverridesInput")]
#[serde(rename_all = "camelCase")]
pub struct Overrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_libraries: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub libraries: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_approve: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manage_requests: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manage_shows: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_metadata: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch_together: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_links: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_max_length: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_storage: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_links: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline_downloads: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manage_extensions: Option<bool>,
}

impl Overrides {
    pub fn parse(json: &str) -> Self {
        serde_json::from_str(json).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn apply(&self, d: &Permissions) -> Permissions {
        Permissions {
            all_libraries: self.all_libraries.unwrap_or(d.all_libraries),
            libraries: self.libraries.clone().unwrap_or_else(|| d.libraries.clone()),
            request: self.request.unwrap_or(d.request),
            auto_approve: self.auto_approve.unwrap_or(d.auto_approve),
            request_limit: self.request_limit.unwrap_or(d.request_limit),
            manage_requests: self.manage_requests.unwrap_or(d.manage_requests),
            manage_shows: self.manage_shows.unwrap_or(d.manage_shows),
            downloads: self.downloads.unwrap_or(d.downloads),
            edit_metadata: self.edit_metadata.unwrap_or(d.edit_metadata),
            watch_together: self.watch_together.unwrap_or(d.watch_together),
            share_links: self.share_links.unwrap_or(d.share_links),
            clip: self.clip.unwrap_or(d.clip),
            clip_max_length: self.clip_max_length.unwrap_or(d.clip_max_length),
            clip_limit: self.clip_limit.unwrap_or(d.clip_limit),
            clip_storage: self.clip_storage.unwrap_or(d.clip_storage),
            clip_links: self.clip_links.unwrap_or(d.clip_links),
            offline_downloads: self.offline_downloads.unwrap_or(d.offline_downloads),
            invite: self.invite.unwrap_or(d.invite),
            invite_limit: self.invite_limit.unwrap_or(d.invite_limit),
            manage_extensions: self.manage_extensions.unwrap_or(d.manage_extensions),
        }
    }

    /// Resolve a non-admin invite to a concrete scope. Explicit values must be within
    /// the creator's permissions. Inherited values are bounded by those permissions.
    pub fn delegated(&self, defaults: &Permissions, own: &Permissions) -> Result<Self, &'static str> {
        const EXCESS: &str = "an invite can't give more than you have yourself";

        if self.invite == Some(true) {
            return Err("only admins can let invited people invite others");
        }

        let flag = |given, default, have: bool| match given {
            Some(true) if !have => Err(EXCESS),
            Some(value) => Ok(Some(value)),
            None => Ok(Some(default && have)),
        };
        // Zero means unlimited.
        let limit = |given, default, have| match given {
            Some(n) if have != 0 && (n == 0 || n > have) => Err(EXCESS),
            Some(n) => Ok(Some(n)),
            None if have == 0 => Ok(Some(default)),
            None if default == 0 => Ok(Some(have)),
            None => Ok(Some(std::cmp::min(default, have))),
        };
        let libraries = match &self.libraries {
            Some(libraries) if libraries.iter().any(|name| !own.can_see(name)) => return Err(EXCESS),
            Some(libraries) => libraries.clone(),
            None if self.all_libraries.is_none() && defaults.all_libraries && !own.all_libraries => {
                own.libraries.clone()
            },
            None => defaults.libraries.iter().filter(|name| own.can_see(name)).cloned().collect(),
        };

        Ok(Self {
            all_libraries: flag(self.all_libraries, defaults.all_libraries, own.all_libraries)?,
            libraries: Some(libraries),
            request: flag(self.request, defaults.request, own.request)?,
            auto_approve: flag(self.auto_approve, defaults.auto_approve, own.auto_approve)?,
            request_limit: limit(self.request_limit, defaults.request_limit, own.request_limit)?,
            manage_requests: flag(self.manage_requests, defaults.manage_requests, own.manage_requests)?,
            manage_shows: flag(self.manage_shows, defaults.manage_shows, own.manage_shows)?,
            downloads: flag(self.downloads, defaults.downloads, own.downloads)?,
            edit_metadata: flag(self.edit_metadata, defaults.edit_metadata, own.edit_metadata)?,
            watch_together: flag(self.watch_together, defaults.watch_together, own.watch_together)?,
            share_links: flag(self.share_links, defaults.share_links, own.share_links)?,
            clip: flag(self.clip, defaults.clip, own.clip)?,
            clip_max_length: limit(self.clip_max_length, defaults.clip_max_length, own.clip_max_length)?,
            clip_limit: limit(self.clip_limit, defaults.clip_limit, own.clip_limit)?,
            clip_storage: limit(self.clip_storage, defaults.clip_storage, own.clip_storage)?,
            clip_links: flag(self.clip_links, defaults.clip_links, own.clip_links)?,
            offline_downloads: flag(self.offline_downloads, defaults.offline_downloads, own.offline_downloads)?,
            invite: Some(false),
            invite_limit: limit(self.invite_limit, defaults.invite_limit, own.invite_limit)?,
            manage_extensions: flag(self.manage_extensions, defaults.manage_extensions, own.manage_extensions)?,
        })
    }
}

pub fn effective(is_admin: bool, overrides: &Overrides, defaults: &Permissions) -> Permissions {
    if is_admin { Permissions::everything() } else { overrides.apply(defaults) }
}

pub(super) async fn stored_defaults<'e>(
    db: impl sqlx::Executor<'e, Database = sqlx::Sqlite>,
) -> ApiResult<Option<Permissions>> {
    let stored: Option<String> = sqlx::query_scalar("SELECT value FROM server_settings WHERE key = ?")
        .bind(DEFAULTS_KEY)
        .fetch_optional(db)
        .await?;
    Ok(stored.map(|json| serde_json::from_str(&json).unwrap_or_default()))
}

pub async fn defaults(state: &AppState) -> ApiResult<Permissions> {
    if let Ok(guard) = state.permission_defaults.read()
        && let Some(cached) = guard.as_ref()
    {
        return Ok(cached.clone());
    }

    if let Some(stored) = stored_defaults(&state.db).await? {
        if let Ok(mut guard) = state.permission_defaults.write() {
            *guard = Some(stored.clone());
        }
        return Ok(stored);
    }

    let seeded = Permissions::from_config(&state.config.current());
    set_defaults(state, &seeded).await?;
    Ok(seeded)
}

pub async fn set_defaults(state: &AppState, p: &Permissions) -> ApiResult<()> {
    write_defaults(&state.db, p).await
}

async fn write_defaults(db: &SqlitePool, p: &Permissions) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO server_settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(DEFAULTS_KEY)
    .bind(serde_json::to_string(p).map_err(anyhow::Error::from)?)
    .execute(db)
    .await?;

    if let Ok(mut guard) = state.permission_defaults.write() {
        *guard = Some(p.clone());
    }

    Ok(())
}

async fn edit_libraries(db: &SqlitePool, edit: impl Fn(&mut Vec<String>) -> bool) -> ApiResult<()> {
    let stored: Option<String> = sqlx::query_scalar("SELECT value FROM server_settings WHERE key = ?")
        .bind(DEFAULTS_KEY)
        .fetch_optional(db)
        .await?;

    if let Some(json) = stored {
        let mut d: Permissions = serde_json::from_str(&json).unwrap_or_default();

        if edit(&mut d.libraries) {
            write_defaults(db, &d).await?;
        }
    }

    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT id, permissions FROM users").fetch_all(db).await?;

    for (id, json) in rows {
        let mut o = Overrides::parse(&json);

        if o.libraries.as_mut().is_some_and(&edit) {
            sqlx::query("UPDATE users SET permissions = ? WHERE id = ?").bind(o.to_json()).bind(id).execute(db).await?;
        }
    }

    Ok(())
}

pub async fn rename_library(state: &AppState, old: &str, new: &str) -> ApiResult<()> {
    edit_libraries(&state.db, |list| {
        let mut changed = false;

        for l in list.iter_mut().filter(|l| *l == old) {
            *l = new.to_string();
            changed = true;
        }

        changed
    })
    .await?;

    super::invites::rename_library(&state.db, old, new).await
}

pub async fn forget_library(state: &AppState, name: &str) -> ApiResult<()> {
    forget_library_in(&state.db, name).await
}

async fn forget_library_in(db: &SqlitePool, name: &str) -> ApiResult<()> {
    edit_libraries(db, |list| {
        let before = list.len();
        list.retain(|l| l != name);
        list.len() != before
    })
    .await?;

    super::invites::forget_library(db, name).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> Permissions {
        Permissions {
            all_libraries: false,
            libraries: vec!["Anime".into()],
            request: true,
            request_limit: 5,
            clip_max_length: 0,
            invite: true,
            invite_limit: 3,
            ..Permissions::default()
        }
    }

    #[test]
    fn invites_give_only_what_their_creator_has() {
        let fits = |o: Overrides| o.delegated(&Permissions::default(), &own()).is_ok();
        assert!(fits(Overrides::default()));
        assert!(fits(Overrides { request: Some(true), downloads: Some(false), ..Default::default() }));
        assert!(!fits(Overrides { downloads: Some(true), ..Default::default() }));
        assert!(fits(Overrides { libraries: Some(vec!["Anime".into()]), ..Default::default() }));
        assert!(!fits(Overrides { libraries: Some(vec!["Movies".into()]), ..Default::default() }));
        assert!(!fits(Overrides { all_libraries: Some(true), ..Default::default() }));
        assert!(fits(Overrides { all_libraries: Some(false), ..Default::default() }));
    }

    #[test]
    fn opting_out_of_all_libraries_keeps_the_default_list() {
        let own = own();
        let defaults = Permissions::default();
        let scope = Overrides { all_libraries: Some(false), ..Default::default() };
        let granted = scope.delegated(&defaults, &own).unwrap().apply(&defaults);
        assert!(!granted.can_see("Anime"));
    }

    #[test]
    fn limits_can_only_be_tighter_and_zero_means_none() {
        let fits = |o: Overrides| o.delegated(&Permissions::default(), &own()).is_ok();
        assert!(fits(Overrides { request_limit: Some(5), ..Default::default() }));
        assert!(fits(Overrides { request_limit: Some(1), ..Default::default() }));
        assert!(!fits(Overrides { request_limit: Some(6), ..Default::default() }));
        assert!(!fits(Overrides { request_limit: Some(0), ..Default::default() }));
        assert!(fits(Overrides { clip_max_length: Some(0), ..Default::default() }));
        assert!(fits(Overrides { clip_max_length: Some(9999), ..Default::default() }));
    }

    #[test]
    fn only_admins_hand_out_the_invite_permission() {
        assert!(
            Overrides { invite: Some(true), ..Default::default() }.delegated(&Permissions::default(), &own()).is_err()
        );
        assert!(
            Overrides { invite: Some(false), invite_limit: Some(1), ..Default::default() }
                .delegated(&Permissions::default(), &own())
                .is_ok()
        );
    }

    #[tokio::test]
    async fn forget_library_prunes_defaults_users_and_invites() {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE server_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE users (id INTEGER PRIMARY KEY, handle TEXT UNIQUE, username TEXT UNIQUE COLLATE NOCASE, password_hash TEXT, is_admin INTEGER, permissions TEXT NOT NULL DEFAULT '{}', created_at INTEGER);
             INSERT INTO users VALUES (1, 'admin', 'Admin', 'hash', 1, '{}', 0);",
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::raw_sql(include_str!("../../migrations/0016_invites.sql")).execute(&db).await.unwrap();
        sqlx::raw_sql(include_str!("../../migrations/0018_invite_scopes.sql")).execute(&db).await.unwrap();

        let defaults = Permissions {
            all_libraries: false,
            libraries: vec!["Anime".into(), "Movies".into()],
            ..Permissions::default()
        };
        write_defaults(&db, &defaults).await.unwrap();

        let both = Overrides { libraries: Some(vec!["Anime".into(), "Movies".into()]), ..Default::default() };
        sqlx::query("INSERT INTO users VALUES (2, 'alice', 'Alice', 'hash', 0, ?, 0)")
            .bind(both.to_json())
            .execute(&db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO users VALUES (3, 'bob', 'Bob', 'hash', 0, '{}', 0)").execute(&db).await.unwrap();

        let admin = crate::auth::User {
            id: 1,
            handle: "admin".into(),
            username: "Admin".into(),
            is_admin: true,
            avatar: None,
            permissions: Permissions::everything(),
        };
        crate::auth::invites::create(&db, &admin, "Both", 1, 1, &both).await.unwrap();
        crate::auth::invites::create(&db, &admin, "Unscoped", 1, 1, &Overrides::default()).await.unwrap();

        forget_library_in(&db, "Movies").await.unwrap();

        let stored_defaults: String = sqlx::query_scalar("SELECT value FROM server_settings WHERE key = ?")
            .bind(DEFAULTS_KEY)
            .fetch_one(&db)
            .await
            .unwrap();
        let stored_defaults: Permissions = serde_json::from_str(&stored_defaults).unwrap();
        assert_eq!(stored_defaults.libraries, vec!["Anime".to_string()]);

        let alice: String =
            sqlx::query_scalar("SELECT permissions FROM users WHERE id = 2").fetch_one(&db).await.unwrap();
        assert_eq!(Overrides::parse(&alice).libraries, Some(vec!["Anime".to_string()]));

        let bob: String =
            sqlx::query_scalar("SELECT permissions FROM users WHERE id = 3").fetch_one(&db).await.unwrap();
        assert_eq!(Overrides::parse(&bob), Overrides::default());

        let invites = crate::auth::invites::list(&db, None).await.unwrap();
        assert_eq!(invites[1].scope.libraries, Some(vec!["Anime".to_string()]));
        assert_eq!(invites[0].scope, Overrides::default());
    }
}
