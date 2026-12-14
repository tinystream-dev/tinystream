// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::Arc;

use async_graphql::{Context, InputObject, Object, Upload};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};
use sqlx::{SqliteConnection, SqlitePool};
use webauthn_rs::prelude::Uuid;

use super::auth::{Passkey, passkeys};
use super::schema::Ctx;
use crate::auth::permissions::{self, Overrides, Permissions};
use crate::auth::{self, User};
use crate::clips;
use crate::db::now;
use crate::error::{ApiError, ApiResult};
use crate::events::Event;
use crate::state::AppState;

fn own_or_admin<'a>(ctx: &'a Context<'_>, user: &User) -> ApiResult<&'a User> {
    let me = ctx.user()?;
    if me.id == user.id || me.is_admin { Ok(me) } else { Err(ApiError::forbidden()) }
}

#[Object]
impl User {
    async fn id(&self) -> i64 {
        self.id
    }

    async fn username(&self) -> &str {
        &self.username
    }

    async fn is_admin(&self) -> bool {
        self.is_admin
    }

    async fn avatar(&self) -> Option<String> {
        self.avatar.map(|v| format!("/api/users/{}/avatar?v={v}", self.id))
    }

    async fn permissions(&self, ctx: &Context<'_>) -> ApiResult<&Permissions> {
        own_or_admin(ctx, self)?;
        Ok(&self.permissions)
    }

    async fn overrides(&self, ctx: &Context<'_>) -> ApiResult<Overrides> {
        ctx.admin()?;

        let json: String = sqlx::query_scalar("SELECT permissions FROM users WHERE id = ?")
            .bind(self.id)
            .fetch_one(&ctx.state().db)
            .await?;

        Ok(Overrides::parse(&json))
    }

    async fn created_at(&self, ctx: &Context<'_>) -> ApiResult<i64> {
        own_or_admin(ctx, self)?;

        Ok(sqlx::query_scalar("SELECT created_at FROM users WHERE id = ?")
            .bind(self.id)
            .fetch_one(&ctx.state().db)
            .await?)
    }

    async fn last_seen(&self, ctx: &Context<'_>) -> ApiResult<Option<i64>> {
        ctx.admin()?;

        Ok(sqlx::query_scalar("SELECT MAX(last_seen) FROM sessions WHERE user_id = ?")
            .bind(self.id)
            .fetch_one(&ctx.state().db)
            .await?)
    }

    async fn passkeys(&self, ctx: &Context<'_>) -> ApiResult<Vec<Passkey>> {
        if ctx.user()?.id != self.id {
            return Err(ApiError::forbidden());
        }
        passkeys(ctx.state(), self.id).await
    }

    async fn email(&self, ctx: &Context<'_>) -> ApiResult<Option<String>> {
        if ctx.user()?.id != self.id {
            return Err(ApiError::forbidden());
        }

        Ok(sqlx::query_scalar("SELECT email FROM users WHERE id = ?").bind(self.id).fetch_one(&ctx.state().db).await?)
    }
}

async fn load(state: &AppState, id: i64) -> ApiResult<User> {
    auth::load_user(state, id).await?.ok_or_else(|| ApiError::not_found("account"))
}

#[derive(Default)]
pub struct UserQuery;

#[Object]
impl UserQuery {
    async fn users(&self, ctx: &Context<'_>) -> ApiResult<Vec<User>> {
        let state = ctx.state();
        ctx.user()?;
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM users ORDER BY created_at").fetch_all(&state.db).await?;
        let mut out = Vec::with_capacity(ids.len());

        for id in ids {
            out.extend(auth::load_user(state, id).await?);
        }

        Ok(out)
    }

    async fn user(&self, ctx: &Context<'_>, id: i64) -> ApiResult<Option<User>> {
        ctx.user()?;
        auth::load_user(ctx.state(), id).await
    }

    /// Admins and people who can invite, who pick an invite's scope on top of these.
    async fn permission_defaults(&self, ctx: &Context<'_>) -> ApiResult<Permissions> {
        ctx.allowed(|p| p.invite)?;
        permissions::defaults(ctx.state()).await
    }
}

#[derive(InputObject)]
pub struct NewUser {
    username: String,
    password: String,
    #[graphql(default)]
    is_admin: bool,
    #[graphql(default)]
    permissions: Overrides,
}

#[derive(InputObject)]
pub struct UserPatch {
    username: Option<String>,
    is_admin: Option<bool>,

    password: Option<String>,

    permissions: Option<Overrides>,
}

async fn admin_count(conn: &mut SqliteConnection) -> ApiResult<i64> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE is_admin = 1").fetch_one(conn).await?)
}

async fn apply_user_patch(
    db: &SqlitePool,
    actor_id: i64,
    id: i64,
    input: UserPatch,
) -> ApiResult<Option<(String, String)>> {
    let new_username = input.username.as_deref().map(str::trim);

    if let Some(new) = new_username {
        auth::validate_username(new)?;
    }

    let password_hash = match input.password {
        Some(password) => {
            auth::validate_password(&password)?;
            Some(auth::hash_password(password).await?)
        },
        None => None,
    };

    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;

    let (old_username, was_admin): (String, bool) = sqlx::query_as("SELECT username, is_admin FROM users WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::not_found("account"))?;

    let rename = new_username.filter(|n| *n != old_username);

    if let Some(is_admin) = input.is_admin {
        if was_admin && !is_admin && admin_count(&mut tx).await? <= 1 {
            return Err(ApiError::bad_request("there has to be at least one admin"));
        }

        if id == actor_id && !is_admin {
            return Err(ApiError::bad_request("ask another admin to take away your admin rights"));
        }
    }

    if let Some(new) = rename {
        sqlx::query("UPDATE users SET username = ? WHERE id = ?").bind(new).bind(id).execute(&mut *tx).await.map_err(
            |e| match e.as_database_error() {
                Some(db) if db.is_unique_violation() => ApiError::conflict(format!("{new:?} is taken")),
                _ => e.into(),
            },
        )?;
    }

    if let Some(is_admin) = input.is_admin {
        sqlx::query("UPDATE users SET is_admin = ? WHERE id = ?").bind(is_admin).bind(id).execute(&mut *tx).await?;
    }

    if let Some(overrides) = input.permissions {
        sqlx::query("UPDATE users SET permissions = ? WHERE id = ?")
            .bind(overrides.to_json())
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }

    if let Some(hash) = password_hash {
        auth::resets::set_password(&mut tx, id, &hash).await?;

        if id != actor_id {
            sqlx::query("DELETE FROM sessions WHERE user_id = ?").bind(id).execute(&mut *tx).await?;
        }
    }

    tx.commit().await?;
    Ok(rename.map(|new| (old_username, new.to_string())))
}

const AVATAR_MAX: usize = 512 * 1024;

fn image_type(data: &[u8]) -> ApiResult<&'static str> {
    if data.len() > AVATAR_MAX {
        return Err(ApiError::bad_request("that picture is too big (512 KB at most)"));
    }
    match data {
        [0x89, b'P', b'N', b'G', ..] => Ok("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Ok("image/jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Ok("image/webp"),
        [b'G', b'I', b'F', b'8', ..] => Ok("image/gif"),
        _ => Err(ApiError::bad_request("pictures have to be PNG, JPEG, WebP or GIF")),
    }
}

fn avatar_owner(ctx: &Context<'_>, user_id: Option<i64>) -> ApiResult<i64> {
    let me = ctx.user()?;

    match user_id {
        Some(id) if id != me.id => ctx.admin().map(|_| id),
        _ => Ok(me.id),
    }
}

#[derive(Default)]
pub struct UserMutation;

#[Object]
impl UserMutation {
    async fn create_user(&self, ctx: &Context<'_>, input: NewUser) -> ApiResult<User> {
        let (state, admin) = (ctx.state(), ctx.admin()?);
        auth::validate_credentials(&input.username, &input.password)?;
        let hash = auth::hash_password(input.password).await?;

        let id: i64 = sqlx::query_scalar(
            "INSERT INTO users (handle, username, password_hash, is_admin, permissions, created_at) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT(username) DO NOTHING RETURNING id",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(input.username.trim())
        .bind(hash)
        .bind(input.is_admin)
        .bind(input.permissions.to_json())
        .bind(now())
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::conflict(format!("{:?} is taken", input.username.trim())))?;

        tracing::info!("{} created the account {:?}", admin.username, input.username.trim());
        state.events.send(Event::UsersChanged);
        load(state, id).await
    }

    async fn update_user(&self, ctx: &Context<'_>, id: i64, input: UserPatch) -> ApiResult<User> {
        let (state, admin) = (ctx.state(), ctx.admin()?);

        if let Some((old, new)) = apply_user_patch(&state.db, admin.id, id, input).await? {
            tracing::info!("{} renamed {old:?} to {new:?}", admin.username);
        }

        state.events.send(Event::UsersChanged);
        load(state, id).await
    }

    async fn delete_user(&self, ctx: &Context<'_>, id: i64) -> ApiResult<i64> {
        let (state, admin) = (ctx.state(), ctx.admin()?);

        if id == admin.id {
            return Err(ApiError::bad_request("you can't delete your own account"));
        }

        let mut tx = state.db.begin().await?;
        let clip_ids: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM clips WHERE owner_id = ?").bind(id).fetch_all(&mut *tx).await?;
        sqlx::query("DELETE FROM schemes WHERE owner_id = ? AND published = 0").bind(id).execute(&mut *tx).await?;
        let deleted = sqlx::query("DELETE FROM users WHERE id = ?").bind(id).execute(&mut *tx).await?.rows_affected();

        if deleted == 0 {
            return Err(ApiError::not_found("user"));
        }

        tx.commit().await?;

        state.passkeys.revoke_for_user(id);
        state.together.forget_host(id);
        state.music.listen.forget_host(id);

        for clip_id in clip_ids {
            state.clips.cancel(clip_id);

            if let Ok(f) = clips::file(state, id, clip_id) {
                clips::remove_files(&f);
            }
        }

        state.events.send(Event::UsersChanged);
        Ok(id)
    }

    async fn set_permission_defaults(&self, ctx: &Context<'_>, permissions: Permissions) -> ApiResult<Permissions> {
        let (state, admin) = (ctx.state(), ctx.admin()?);
        permissions::set_defaults(state, &permissions).await?;
        tracing::info!("{} changed the default permissions", admin.username);
        state.events.send(Event::UsersChanged);
        Ok(permissions)
    }

    async fn set_avatar(&self, ctx: &Context<'_>, image: Upload, user_id: Option<i64>) -> ApiResult<User> {
        let state = ctx.state();
        let id = avatar_owner(ctx, user_id)?;
        let data = image.value(ctx).map_err(|e| ApiError::bad_request(e.to_string()))?.content.to_vec();
        let mime = image_type(&data)?;

        sqlx::query(
            "INSERT INTO avatars (user_id, mime, data, updated_at) VALUES (?, ?, ?, ?)
             ON CONFLICT(user_id) DO UPDATE SET mime = excluded.mime, data = excluded.data, updated_at = excluded.updated_at",
        )
        .bind(id)
        .bind(mime)
        .bind(&data)
        .bind(now())
        .execute(&state.db)
        .await?;

        state.events.send(Event::UsersChanged);
        load(state, id).await
    }

    async fn remove_avatar(&self, ctx: &Context<'_>, user_id: Option<i64>) -> ApiResult<User> {
        let state = ctx.state();
        let id = avatar_owner(ctx, user_id)?;
        sqlx::query("DELETE FROM avatars WHERE user_id = ?").bind(id).execute(&state.db).await?;
        state.events.send(Event::UsersChanged);
        load(state, id).await
    }
}

pub async fn avatar(
    State(state): State<Arc<AppState>>,
    _: User,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    avatar_image(&state, id, &headers).await
}

pub(super) async fn avatar_image(state: &AppState, id: i64, headers: &HeaderMap) -> ApiResult<Response> {
    const CACHE: &str = "private, max-age=31536000, immutable";
    let (mime, data): (String, Vec<u8>) = sqlx::query_as("SELECT mime, data FROM avatars WHERE user_id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("picture"))?;

    let etag = format!("\"av-{}\"", hex::encode(&Sha256::digest(&data)[..12]));

    if super::etag_matches(headers, &etag) {
        return Ok(
            (StatusCode::NOT_MODIFIED, [(header::ETAG, etag), (header::CACHE_CONTROL, CACHE.into())]).into_response()
        );
    }

    Ok(([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, CACHE.into()), (header::ETAG, etag)], data)
        .into_response())
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqlitePoolOptions;

    use super::*;

    async fn database() -> SqlitePool {
        let db = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();

        sqlx::raw_sql(
            "CREATE TABLE users (
                id INTEGER PRIMARY KEY,
                handle TEXT NOT NULL UNIQUE,
                username TEXT NOT NULL UNIQUE COLLATE NOCASE,
                password_hash TEXT NOT NULL,
                is_admin INTEGER NOT NULL DEFAULT 0,
                permissions TEXT NOT NULL DEFAULT '{}',
                created_at INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE sessions (
                token_hash TEXT PRIMARY KEY,
                user_id INTEGER NOT NULL
             );
             INSERT INTO users (id, handle, username, password_hash, is_admin, permissions) VALUES
                (1, 'h1', 'Admin', 'hash-1', 1, '{}'),
                (2, 'h2', 'Guest', 'hash-2', 0, '{}');
             INSERT INTO sessions VALUES ('s1', 1), ('s2', 2);",
        )
        .execute(&db)
        .await
        .unwrap();

        sqlx::raw_sql(include_str!("../../migrations/0017_password_resets.sql")).execute(&db).await.unwrap();
        sqlx::query("UPDATE users SET email = 'home@example.com'").execute(&db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn invalid_password_leaves_user_unchanged() {
        let db = database().await;

        let err = apply_user_patch(
            &db,
            1,
            2,
            UserPatch {
                username: Some("Renamed".into()),
                is_admin: Some(true),
                password: Some("abc".into()),
                permissions: Some(Overrides { clip: Some(true), ..Default::default() }),
            },
        )
        .await
        .unwrap_err();

        assert_eq!(err.status, StatusCode::BAD_REQUEST);

        let row: (String, bool, String, String) =
            sqlx::query_as("SELECT username, is_admin, permissions, password_hash FROM users WHERE id = 2")
                .fetch_one(&db)
                .await
                .unwrap();
        assert_eq!(row, ("Guest".into(), false, "{}".into(), "hash-2".into()));

        let sessions: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE user_id = 2").fetch_one(&db).await.unwrap();
        assert_eq!(sessions, 1);
    }

    #[tokio::test]
    async fn demoting_last_admin_leaves_username_unchanged() {
        let db = database().await;

        let err = apply_user_patch(
            &db,
            2,
            1,
            UserPatch {
                username: Some("RenamedAdmin".into()),
                is_admin: Some(false),
                password: None,
                permissions: None,
            },
        )
        .await
        .unwrap_err();

        assert_eq!(err.message, "there has to be at least one admin");

        let row: (String, bool) =
            sqlx::query_as("SELECT username, is_admin FROM users WHERE id = 1").fetch_one(&db).await.unwrap();
        assert_eq!(row, ("Admin".into(), true));
    }

    #[tokio::test]
    async fn taken_username_rolls_back_all_fields() {
        let db = database().await;

        let err = apply_user_patch(
            &db,
            1,
            2,
            UserPatch {
                username: Some("admin".into()),
                is_admin: Some(true),
                password: Some("validpass".into()),
                permissions: Some(Overrides { clip: Some(true), ..Default::default() }),
            },
        )
        .await
        .unwrap_err();

        assert_eq!(err.status, StatusCode::CONFLICT);

        let row: (String, bool, String, String) =
            sqlx::query_as("SELECT username, is_admin, permissions, password_hash FROM users WHERE id = 2")
                .fetch_one(&db)
                .await
                .unwrap();
        assert_eq!(row, ("Guest".into(), false, "{}".into(), "hash-2".into()));

        let sessions: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE user_id = 2").fetch_one(&db).await.unwrap();
        assert_eq!(sessions, 1);
    }

    #[tokio::test]
    async fn admin_password_change_revokes_the_accounts_reset_links() {
        let db = database().await;
        let admin = auth::resets::create(&db, 1, "home@example.com").await.unwrap().unwrap();
        let guest = auth::resets::create(&db, 2, "home@example.com").await.unwrap().unwrap();
        let input =
            UserPatch { username: None, is_admin: None, password: Some("new password".into()), permissions: None };
        apply_user_patch(&db, 1, 2, input).await.unwrap();

        assert!(auth::resets::available(&db, &guest).await.unwrap().is_none());
        assert_eq!(auth::resets::available(&db, &admin).await.unwrap().as_deref(), Some("Admin"));
    }

    #[tokio::test]
    async fn concurrent_mutual_demotion_keeps_one_admin() {
        let dir = std::env::temp_dir().join(format!("tinystream-users-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tinystream.db");
        let db = crate::db::open(&file).await.unwrap();

        sqlx::raw_sql(
            "INSERT INTO users (id, handle, username, password_hash, is_admin, created_at) VALUES
                (1, 'h1', 'Admin1', 'hash-1', 1, 0),
                (2, 'h2', 'Admin2', 'hash-2', 1, 0);",
        )
        .execute(&db)
        .await
        .unwrap();

        let demote = || UserPatch { username: None, is_admin: Some(false), password: None, permissions: None };
        let (first, second) =
            tokio::join!(apply_user_patch(&db, 1, 2, demote()), apply_user_patch(&db, 2, 1, demote()));

        let (ok, err) = match (first, second) {
            (Ok(_), Err(e)) | (Err(e), Ok(_)) => ((), e),
            other => panic!("expected one demotion to succeed and one to fail, got {other:?}"),
        };
        let () = ok;
        assert_eq!(err.message, "there has to be at least one admin");

        let admins: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE is_admin = 1").fetch_one(&db).await.unwrap();
        assert_eq!(admins, 1);

        db.close().await;
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
