// SPDX-License-Identifier: AGPL-3.0-or-later

use async_graphql::SimpleObject;
use rand::RngCore;
use sqlx::{SqliteConnection, SqlitePool};

use super::permissions::{self, Overrides};
use super::{User, token_hash};
use crate::db::now;
use crate::error::{ApiError, ApiResult};

#[derive(SimpleObject, sqlx::FromRow)]
pub struct Invite {
    pub id: i64,
    pub label: String,
    pub created_by: i64,
    pub created_at: i64,
    pub expires_at: i64,
    pub max_uses: i64,
    pub uses: i64,
    pub revoked: bool,
    /// What the accounts made with it start with; anything unset follows the defaults.
    #[sqlx(json)]
    pub scope: Overrides,
}

/// Everyone's invites, or only the ones `creator` made.
pub async fn list(db: &SqlitePool, creator: Option<i64>) -> ApiResult<Vec<Invite>> {
    Ok(sqlx::query_as(
        "SELECT id, label, created_by, created_at, expires_at, max_uses, uses, revoked, scope FROM invites
         WHERE ?1 IS NULL OR created_by = ?1 ORDER BY id DESC",
    )
    .bind(creator)
    .fetch_all(db)
    .await?)
}

/// Everyone who isn't an admin needs the `invite` permission, stays under their `invite_limit`,
/// and can only give what they have themselves.
pub async fn create(
    db: &SqlitePool,
    creator: &User,
    label: &str,
    max_uses: i64,
    hours: i64,
    scope: &Overrides,
) -> ApiResult<(Invite, String)> {
    let label = label.trim();
    if label.is_empty() || label.len() > 64 || label.chars().any(char::is_control) {
        return Err(ApiError::bad_request("give the invite a name (up to 64 characters)"));
    }
    if !(1..=1000).contains(&max_uses) || !(1..=8760).contains(&hours) {
        return Err(ApiError::bad_request("invites need 1–1000 uses and a lifetime of 1–8760 hours"));
    }
    let scope = if creator.is_admin {
        scope.clone()
    } else {
        if !creator.permissions.invite {
            return Err(ApiError::forbidden());
        }
        let defaults = permissions::stored_defaults(db).await?.unwrap_or_default();
        let scope = scope.delegated(&defaults, &creator.permissions).map_err(ApiError::bad_request)?;
        let limit = creator.permissions.invite_limit;
        if limit > 0 && open(db, creator.id).await? >= i64::from(limit) {
            return Err(ApiError::bad_request(format!(
                "you can have {limit} working {} at once; revoke one first",
                if limit == 1 { "invite" } else { "invites" }
            )));
        }
        scope
    };
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    let token = hex::encode(bytes);
    let created = now();
    let invite = sqlx::query_as(
        "INSERT INTO invites (token_hash, label, created_by, created_at, expires_at, max_uses, scope) VALUES (?, ?, ?, ?, ?, ?, ?)
         RETURNING id, label, created_by, created_at, expires_at, max_uses, uses, revoked, scope",
    )
    .bind(token_hash(&token))
    .bind(label)
    .bind(creator.id)
    .bind(created)
    .bind(created + hours * 3600)
    .bind(max_uses)
    .bind(scope.to_json())
    .fetch_one(db)
    .await?;
    Ok((invite, token))
}

/// When a working invite expires, how many accounts it can still make, and its scope.
pub async fn available(db: &SqlitePool, token: &str) -> ApiResult<Option<(i64, i64, Overrides)>> {
    if token.len() != 64 || !token.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Ok(None);
    }
    let mut db = db.acquire().await?;
    Ok(working(&mut db, token).await?.map(|(expires_at, remaining, scope, _)| (expires_at, remaining, scope)))
}

async fn working(db: &mut SqliteConnection, token: &str) -> ApiResult<Option<(i64, i64, Overrides, i64)>> {
    let row: Option<(i64, i64, String, i64, bool, String)> = sqlx::query_as(
        "SELECT i.expires_at, i.max_uses - i.uses, i.scope, i.id, u.is_admin, u.permissions
         FROM invites i JOIN users u ON u.id = i.created_by
         WHERE i.token_hash = ? AND i.revoked = 0 AND i.expires_at > ? AND i.uses < i.max_uses",
    )
    .bind(token_hash(token))
    .bind(now())
    .fetch_optional(&mut *db)
    .await?;
    let Some((expires_at, remaining, scope, id, is_admin, creator)) = row else { return Ok(None) };
    let scope = Overrides::parse(&scope);
    let scope = if is_admin {
        scope
    } else {
        let defaults = permissions::stored_defaults(db).await?.unwrap_or_default();
        let own = Overrides::parse(&creator).apply(&defaults);
        if !own.invite {
            return Ok(None);
        }
        let Ok(scope) = scope.delegated(&defaults, &own) else { return Ok(None) };
        scope
    };
    Ok(Some((expires_at, remaining, scope, id)))
}

/// Invites that can still make accounts.
async fn open(db: &SqlitePool, creator: i64) -> ApiResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COUNT(*) FROM invites WHERE created_by = ? AND revoked = 0 AND expires_at > ? AND uses < max_uses",
    )
    .bind(creator)
    .bind(now())
    .fetch_one(db)
    .await?)
}

/// Any invite, or only one `creator` made.
pub async fn revoke(db: &SqlitePool, id: i64, creator: Option<i64>) -> ApiResult<bool> {
    Ok(sqlx::query("UPDATE invites SET revoked = 1 WHERE id = ?1 AND (?2 IS NULL OR created_by = ?2)")
        .bind(id)
        .bind(creator)
        .execute(db)
        .await?
        .rows_affected()
        > 0)
}

pub async fn delete(db: &SqlitePool, id: i64) -> ApiResult<()> {
    sqlx::query("DELETE FROM invites WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}

pub async fn rename_library(db: &SqlitePool, old: &str, new: &str) -> ApiResult<()> {
    edit_libraries(db, |list| {
        let mut changed = false;

        for l in list.iter_mut().filter(|l| *l == old) {
            *l = new.to_string();
            changed = true;
        }

        changed
    })
    .await
}

pub async fn forget_library(db: &SqlitePool, name: &str) -> ApiResult<()> {
    edit_libraries(db, |list| {
        let before = list.len();
        list.retain(|l| l != name);
        list.len() != before
    })
    .await
}

async fn edit_libraries(db: &SqlitePool, edit: impl Fn(&mut Vec<String>) -> bool) -> ApiResult<()> {
    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT id, scope FROM invites").fetch_all(db).await?;

    for (id, json) in rows {
        let mut scope = Overrides::parse(&json);

        if scope.libraries.as_mut().is_some_and(&edit) {
            sqlx::query("UPDATE invites SET scope = ? WHERE id = ?").bind(scope.to_json()).bind(id).execute(db).await?;
        }
    }

    Ok(())
}

fn username_taken(username: &str) -> ApiError {
    ApiError::conflict(format!("{:?} is taken", username.trim()))
}

pub async fn check_username(db: &SqlitePool, username: &str) -> ApiResult<()> {
    let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE username = ?)")
        .bind(username.trim())
        .fetch_one(db)
        .await?;
    if taken {
        return Err(username_taken(username));
    }
    Ok(())
}

pub async fn redeem(db: &SqlitePool, token: &str, username: &str, hash: &str, handle: &str) -> ApiResult<i64> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let (_, _, scope, invite_id) =
        working(&mut tx, token).await?.ok_or_else(|| ApiError::bad_request("this invite doesn't work anymore"))?;
    sqlx::query("UPDATE invites SET uses = uses + 1 WHERE id = ?").bind(invite_id).execute(&mut *tx).await?;
    let id = sqlx::query_scalar(
        "INSERT INTO users (handle, username, password_hash, is_admin, permissions, created_at) VALUES (?, ?, ?, 0, ?, ?)
         ON CONFLICT(username) DO NOTHING RETURNING id",
    )
    .bind(handle)
    .bind(username.trim())
    .bind(hash)
    .bind(scope.to_json())
    .bind(now())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| username_taken(username))?;
    tx.commit().await?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::permissions::Permissions;

    fn admin() -> User {
        User {
            id: 1,
            handle: "admin".into(),
            username: "Admin".into(),
            is_admin: true,
            avatar: None,
            permissions: Permissions::everything(),
        }
    }

    async fn database() -> SqlitePool {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        initialize(db).await
    }

    async fn initialize(db: SqlitePool) -> SqlitePool {
        sqlx::raw_sql(
            "CREATE TABLE users (id INTEGER PRIMARY KEY, handle TEXT UNIQUE, username TEXT UNIQUE COLLATE NOCASE, password_hash TEXT, is_admin INTEGER, permissions TEXT, created_at INTEGER);
             INSERT INTO users VALUES (1, 'admin', 'Admin', 'hash', 1, '{}', 0);
             CREATE TABLE server_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);"
        ).execute(&db).await.unwrap();
        sqlx::raw_sql(include_str!("../../migrations/0016_invites.sql")).execute(&db).await.unwrap();
        sqlx::raw_sql(include_str!("../../migrations/0018_invite_scopes.sql")).execute(&db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn reusable_invites_stop_at_the_use_limit() {
        let db = database().await;
        let (invite, token) = create(&db, &admin(), "Family", 2, 24, &Overrides::default()).await.unwrap();
        assert_eq!(available(&db, &token).await.unwrap().unwrap().1, 2);
        redeem(&db, &token, "One", "hash", "one").await.unwrap();
        redeem(&db, &token, "Two", "hash", "two").await.unwrap();
        assert!(redeem(&db, &token, "Three", "hash", "three").await.is_err());
        assert!(available(&db, &token).await.unwrap().is_none());
        let row: (i64, String) = sqlx::query_as("SELECT is_admin, permissions FROM users WHERE username = 'One'")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(row, (0, "{}".into()));
        assert_eq!(list(&db, None).await.unwrap()[0].id, invite.id);
        let stored: String = sqlx::query_scalar("SELECT token_hash FROM invites").fetch_one(&db).await.unwrap();
        assert_ne!(stored, token);
    }

    #[tokio::test]
    async fn expired_revoked_and_unknown_links_create_no_accounts() {
        let db = database().await;
        let (expired, a) = create(&db, &admin(), "Expired", 5, 1, &Overrides::default()).await.unwrap();
        let (revoked, b) = create(&db, &admin(), "Revoked", 5, 1, &Overrides::default()).await.unwrap();
        sqlx::query("UPDATE invites SET expires_at = ? WHERE id = ?")
            .bind(now())
            .bind(expired.id)
            .execute(&db)
            .await
            .unwrap();
        assert!(revoke(&db, revoked.id, None).await.unwrap());
        for token in [a, b, "0".repeat(64), "bad".into()] {
            assert!(available(&db, &token).await.unwrap().is_none());
            assert!(redeem(&db, &token, "Guest", "hash", "guest").await.is_err());
        }
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users").fetch_one(&db).await.unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn taken_usernames_do_not_consume_invites() {
        let db = database().await;
        let (_, token) = create(&db, &admin(), "Friends", 1, 1, &Overrides::default()).await.unwrap();
        assert!(redeem(&db, &token, " admin ", "hash", "other").await.is_err());
        assert_eq!(available(&db, &token).await.unwrap().unwrap().1, 1);
        redeem(&db, &token, "Guest", "hash", "guest").await.unwrap();
    }

    #[tokio::test]
    async fn check_username_uses_the_same_normalization_as_redemption() {
        let db = database().await;
        let error = check_username(&db, " admin ").await.unwrap_err();
        assert_eq!(error.status, axum::http::StatusCode::CONFLICT);
        assert!(check_username(&db, "Guest").await.is_ok());
    }

    #[tokio::test]
    async fn simultaneous_redemptions_cannot_exceed_the_limit() {
        let dir = std::env::temp_dir().join(format!(
            "cobia-invite-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(dir.join("test.db"))
            .create_if_missing(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
            .busy_timeout(std::time::Duration::from_secs(10));
        let db =
            initialize(sqlx::sqlite::SqlitePoolOptions::new().max_connections(8).connect_with(options).await.unwrap())
                .await;
        let (_, token) = create(&db, &admin(), "Last spots", 5, 1, &Overrides::default()).await.unwrap();
        let mut jobs = tokio::task::JoinSet::new();
        for i in 0..16 {
            let db = db.clone();
            let token = token.clone();
            jobs.spawn(async move { redeem(&db, &token, &format!("User {i}"), "hash", &format!("handle-{i}")).await });
        }
        let mut successes = 0;
        while let Some(result) = jobs.join_next().await {
            successes += usize::from(result.unwrap().is_ok());
        }
        assert_eq!(successes, 5);
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE is_admin = 0").fetch_one(&db).await.unwrap();
        assert_eq!(count, 5);
        assert_eq!(list(&db, None).await.unwrap()[0].uses, 5);
        db.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn limits_must_be_positive_and_bounded() {
        let db = database().await;
        for (uses, hours) in [(0, 1), (-1, 1), (1001, 1), (1, 0), (1, 8761)] {
            assert!(create(&db, &admin(), "Invalid", uses, hours, &Overrides::default()).await.is_err());
        }
        assert!(create(&db, &admin(), " ", 1, 1, &Overrides::default()).await.is_err());
    }

    fn scope() -> Overrides {
        Overrides {
            all_libraries: Some(false),
            libraries: Some(vec!["Anime".into()]),
            request: Some(true),
            ..Default::default()
        }
    }

    async fn permissions_of(db: &SqlitePool, username: &str) -> Overrides {
        let json: String = sqlx::query_scalar("SELECT permissions FROM users WHERE username = ?")
            .bind(username)
            .fetch_one(db)
            .await
            .unwrap();
        Overrides::parse(&json)
    }

    #[tokio::test]
    async fn accounts_start_with_the_scope_and_follow_the_defaults_for_the_rest() {
        let db = database().await;
        let (invite, token) = create(&db, &admin(), "Anime friends", 2, 24, &scope()).await.unwrap();
        assert_eq!(invite.scope, scope());
        assert_eq!(available(&db, &token).await.unwrap().unwrap().2, scope());
        redeem(&db, &token, "Guest", "hash", "guest").await.unwrap();
        let got = permissions_of(&db, "Guest").await;
        assert_eq!(got, scope());
        assert_eq!(got.clip, None);
        let admin: i64 =
            sqlx::query_scalar("SELECT is_admin FROM users WHERE username = 'Guest'").fetch_one(&db).await.unwrap();
        assert_eq!(admin, 0);
    }

    #[tokio::test]
    async fn library_renames_and_removals_reach_invite_scopes() {
        let db = database().await;
        let both = Overrides { libraries: Some(vec!["Anime".into(), "Movies".into()]), ..Default::default() };
        create(&db, &admin(), "Both", 1, 1, &both).await.unwrap();
        create(&db, &admin(), "Unscoped", 1, 1, &Overrides::default()).await.unwrap();
        rename_library(&db, "Anime", "Shows").await.unwrap();
        forget_library(&db, "Movies").await.unwrap();
        let invites = list(&db, None).await.unwrap();
        assert_eq!(invites[1].scope.libraries, Some(vec!["Shows".to_string()]));
        assert_eq!(invites[0].scope, Overrides::default());
    }

    fn friend(permissions: Permissions) -> User {
        User { id: 2, handle: "friend".into(), username: "Friend".into(), is_admin: false, avatar: None, permissions }
    }

    async fn with_friend() -> SqlitePool {
        let db = database().await;
        sqlx::query("INSERT INTO users VALUES (2, 'friend', 'Friend', 'hash', 0, '{}', 0)").execute(&db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn only_people_with_the_permission_invite_and_only_within_it() {
        let db = with_friend().await;
        let none = Overrides::default();
        assert!(create(&db, &friend(Permissions::default()), "Nope", 1, 1, &none).await.is_err());
        let inviter = friend(Permissions { invite: true, ..Permissions::default() });
        create(&db, &inviter, "Fine", 1, 1, &none).await.unwrap();
        let more = Overrides { downloads: Some(true), ..Default::default() };
        assert!(create(&db, &inviter, "Too much", 1, 1, &more).await.is_err());
        create(&db, &admin(), "Admins can", 1, 1, &more).await.unwrap();
    }

    async fn set_defaults(db: &SqlitePool, defaults: &Permissions) {
        sqlx::query("INSERT OR REPLACE INTO server_settings VALUES ('permission-defaults', ?)")
            .bind(serde_json::to_string(defaults).unwrap())
            .execute(db)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn delegated_invites_keep_their_grants_when_defaults_expand() {
        let db = with_friend().await;
        let ceiling = Overrides {
            all_libraries: Some(false),
            libraries: Some(vec!["Anime".into()]),
            request_limit: Some(5),
            downloads: Some(false),
            invite: Some(true),
            ..Default::default()
        };
        sqlx::query("UPDATE users SET permissions = ? WHERE id = 2")
            .bind(ceiling.to_json())
            .execute(&db)
            .await
            .unwrap();
        let initial = Permissions { request: true, request_limit: 3, ..Permissions::default() };
        set_defaults(&db, &initial).await;
        let inviter = friend(ceiling.apply(&initial));
        let (_, token) = create(&db, &inviter, "Friends", 1, 1, &Overrides::default()).await.unwrap();

        let expanded = Permissions { request: true, downloads: true, invite: true, ..Permissions::default() };
        set_defaults(&db, &expanded).await;
        let (_, _, scope) = available(&db, &token).await.unwrap().unwrap();
        let granted = scope.apply(&expanded);
        assert!(granted.can_see("Anime"));
        assert!(!granted.can_see("Movies"));
        assert_eq!(granted.request_limit, 3);
        assert!(!granted.downloads);
        assert!(!granted.invite);

        redeem(&db, &token, "Guest", "hash", "guest").await.unwrap();
        assert_eq!(permissions_of(&db, "Guest").await, scope);
    }

    #[tokio::test]
    async fn existing_invites_resolve_omitted_values_at_redemption() {
        let db = with_friend().await;
        let (_, token) = create(&db, &admin(), "Existing", 1, 1, &Overrides::default()).await.unwrap();
        sqlx::query("UPDATE invites SET created_by = 2").execute(&db).await.unwrap();
        let defaults = Permissions { invite: true, ..Permissions::default() };
        set_defaults(&db, &defaults).await;
        redeem(&db, &token, "Guest", "hash", "guest").await.unwrap();
        assert!(!permissions_of(&db, "Guest").await.apply(&defaults).invite);
    }

    #[tokio::test]
    async fn the_invite_limit_counts_working_invites_only() {
        let db = with_friend().await;
        let inviter = friend(Permissions { invite: true, invite_limit: 1, ..Permissions::default() });
        let none = Overrides::default();
        let (first, _) = create(&db, &inviter, "First", 1, 1, &none).await.unwrap();
        assert!(create(&db, &inviter, "Second", 1, 1, &none).await.is_err());
        assert!(revoke(&db, first.id, Some(inviter.id)).await.unwrap());
        create(&db, &inviter, "Second", 1, 1, &none).await.unwrap();
    }

    #[tokio::test]
    async fn people_who_are_not_admins_only_see_and_revoke_their_own_invites() {
        let db = with_friend().await;
        let inviter = friend(Permissions { invite: true, ..Permissions::default() });
        let none = Overrides::default();
        let (mine, _) = create(&db, &inviter, "Mine", 1, 1, &none).await.unwrap();
        let (theirs, _) = create(&db, &admin(), "Theirs", 1, 1, &none).await.unwrap();
        let seen: Vec<i64> = list(&db, Some(inviter.id)).await.unwrap().iter().map(|i| i.id).collect();
        assert_eq!(seen, [mine.id]);
        assert_eq!(list(&db, None).await.unwrap().len(), 2);
        assert!(!revoke(&db, theirs.id, Some(inviter.id)).await.unwrap());
        assert!(revoke(&db, mine.id, Some(inviter.id)).await.unwrap());
        assert!(revoke(&db, theirs.id, None).await.unwrap());
    }
}
