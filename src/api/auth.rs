// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::Arc;

use async_graphql::{Context, Json, Object, SimpleObject};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use serde_json::Value;
use sqlx::SqlitePool;
use webauthn_rs::prelude::{PublicKeyCredential, RegisterPublicKeyCredential, SecurityKey, Uuid};

use super::schema::Ctx;
use crate::auth::{self, User, passkeys};
use crate::config::SignInStyle;
use crate::db::now;
use crate::error::{ApiError, ApiResult};
use crate::media::hw::Capabilities;
use crate::state::AppState;

async fn user_count(state: &AppState) -> ApiResult<i64> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM users").fetch_one(&state.db).await?)
}

async fn save_password(db: &SqlitePool, user_id: i64, hash: &str, keep_token: Option<&str>) -> ApiResult<()> {
    let mut tx = db.begin().await?;

    auth::resets::set_password(&mut tx, user_id, hash).await?;

    match keep_token {
        Some(token) => {
            sqlx::query("DELETE FROM sessions WHERE user_id = ? AND token_hash != ?")
                .bind(user_id)
                .bind(auth::token_hash(token))
                .execute(&mut *tx)
                .await?;
        },
        None => {
            sqlx::query("DELETE FROM sessions WHERE user_id = ?").bind(user_id).execute(&mut *tx).await?;
        },
    }

    tx.commit().await?;
    Ok(())
}

fn profiles_on(state: &AppState) -> bool {
    state.sign_in_style() == SignInStyle::Profiles
}

async fn account(
    state: &AppState,
    username: Option<String>,
    profile: Option<String>,
) -> ApiResult<Option<(i64, String)>> {
    let (column, value) = match (username, profile) {
        (Some(u), None) => ("username", u.trim().to_string()),
        (None, Some(p)) if profiles_on(state) => ("handle", p),
        (None, Some(_)) => return Ok(None),
        _ => return Err(ApiError::bad_request("sign in with either a username or a profile")),
    };

    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT id, password_hash FROM users WHERE {column} = ?")))
        .bind(value)
        .fetch_optional(&state.db)
        .await?)
}

fn passkey_account(username: Option<&str>, profile: Option<&str>) -> ApiResult<String> {
    match (username, profile) {
        (Some(username), None) => {
            auth::validate_username(username)?;
            Ok(format!("username:{}", username.trim().to_ascii_lowercase()))
        },
        (None, Some(profile)) => {
            Uuid::parse_str(profile).map_err(|_| ApiError::bad_request("pick a sign-in profile"))?;
            Ok(format!("profile:{profile}"))
        },
        _ => Err(ApiError::bad_request("sign in with either a username or a profile")),
    }
}

async fn keys_of(db: &sqlx::SqlitePool, user_id: i64) -> ApiResult<Vec<(i64, SecurityKey)>> {
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, credential FROM passkeys WHERE user_id = ?").bind(user_id).fetch_all(db).await?;

    Ok(rows.into_iter().filter_map(|(id, c)| Some((id, serde_json::from_str(&c).ok()?))).collect())
}

async fn update_used_passkey(
    db: &sqlx::SqlitePool,
    user_id: i64,
    cred_id: &[u8],
    mut update: impl FnMut(&mut SecurityKey),
) -> ApiResult<bool> {
    for (id, mut key) in keys_of(db, user_id).await? {
        if key.cred_id().as_ref() == cred_id {
            update(&mut key);

            let updated = sqlx::query("UPDATE passkeys SET credential = ?, last_used = ? WHERE id = ? AND user_id = ?")
                .bind(serde_json::to_string(&key).unwrap_or_default())
                .bind(now())
                .bind(id)
                .bind(user_id)
                .execute(db)
                .await?;

            if updated.rows_affected() > 0 {
                return Ok(true);
            }
        }
    }

    Ok(false)
}

/// Spends one of the caller's guesses at a password; see [`auth::throttle`].
pub(super) fn guess(ctx: &Context<'_>) -> ApiResult<()> {
    ctx.state().throttle.guess(ctx.session().ip).map_err(|e| ApiError::new(StatusCode::TOO_MANY_REQUESTS, e))
}

pub(super) fn right(ctx: &Context<'_>) {
    ctx.state().throttle.right(ctx.session().ip);
}

pub(super) async fn sign_in(ctx: &Context<'_>, user_id: i64) -> ApiResult<SignedIn> {
    let state = ctx.state();
    let token = auth::create_session(state, user_id).await?;
    ctx.append_http_header(header::SET_COOKIE, auth::session_cookie(&token, ctx.session().secure));
    let user = auth::load_user(state, user_id).await?.ok_or_else(ApiError::unauthorized)?;
    Ok(SignedIn { user, token })
}

#[derive(SimpleObject)]
pub struct SignedIn {
    user: User,

    token: String,
}

#[derive(SimpleObject)]
pub struct PasskeyChallenge {
    challenge: String,

    options: Json<Value>,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct SignInProfile {
    key: String,
    avatar: Option<String>,

    passkey: bool,
}

#[derive(SimpleObject, sqlx::FromRow)]
pub struct Passkey {
    id: i64,
    name: String,
    created_at: i64,
    last_used: Option<i64>,
}

pub(super) async fn passkeys(state: &AppState, user_id: i64) -> ApiResult<Vec<Passkey>> {
    Ok(sqlx::query_as("SELECT id, name, created_at, last_used FROM passkeys WHERE user_id = ? ORDER BY created_at")
        .bind(user_id)
        .fetch_all(&state.db)
        .await?)
}

pub struct Server;

#[Object]
impl Server {
    async fn setup_required(&self, ctx: &Context<'_>) -> ApiResult<bool> {
        Ok(user_count(ctx.state()).await? == 0)
    }

    async fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    async fn sign_in_style(&self, ctx: &Context<'_>) -> SignInStyle {
        ctx.state().sign_in_style()
    }

    async fn clips(&self, ctx: &Context<'_>) -> bool {
        ctx.state().config.current().clips.enabled
    }

    async fn subtitles(&self, ctx: &Context<'_>) -> bool {
        ctx.state().config.current().subtitles.configured()
    }

    async fn downloads(&self) -> bool {
        cfg!(feature = "torrent")
    }

    async fn smtp(&self) -> bool {
        cfg!(feature = "smtp")
    }

    async fn email(&self, ctx: &Context<'_>) -> bool {
        crate::mail::available(&ctx.state().config.current().smtp)
    }

    /// Where links to this server should point, for whoever's signed in; `None` means wherever
    /// they opened it.
    async fn public_url(&self, ctx: &Context<'_>) -> Option<String> {
        ctx.maybe_user()?;
        ctx.state().public_url()
    }

    async fn sources(&self, ctx: &Context<'_>) -> usize {
        ctx.state().config.current().sources.iter().filter(|s| s.enabled).count()
    }

    async fn transcoding(&self, ctx: &Context<'_>) -> Capabilities {
        ctx.state().media.hw.capabilities()
    }
}

#[derive(Default)]
pub struct AuthQuery;

#[Object]
impl AuthQuery {
    async fn viewer(&self, ctx: &Context<'_>) -> Option<User> {
        ctx.maybe_user().cloned()
    }

    async fn server(&self) -> Server {
        Server
    }

    async fn sign_in_profiles(&self, ctx: &Context<'_>) -> ApiResult<Vec<SignInProfile>> {
        let state = ctx.state();

        if !profiles_on(state) {
            return Ok(Vec::new());
        }

        Ok(sqlx::query_as(
            "SELECT u.handle AS key,
                    CASE WHEN a.updated_at IS NULL THEN NULL
                         ELSE '/api/sign-in/' || u.handle || '/avatar?v=' || a.updated_at END AS avatar,
                    EXISTS (SELECT 1 FROM passkeys p WHERE p.user_id = u.id) AS passkey
             FROM users u LEFT JOIN avatars a ON a.user_id = u.id ORDER BY u.handle",
        )
        .fetch_all(&state.db)
        .await?)
    }
}

pub async fn profile_avatar(
    State(state): State<Arc<AppState>>,
    Path(key): Path<String>,
    headers: HeaderMap,
) -> ApiResult<impl IntoResponse> {
    let id: Option<i64> = match profiles_on(&state) {
        true => sqlx::query_scalar("SELECT id FROM users WHERE handle = ?").bind(key).fetch_optional(&state.db).await?,
        false => None,
    };

    super::users::avatar_image(&state, id.ok_or_else(|| ApiError::not_found("picture"))?, &headers).await
}

#[derive(Default)]
pub struct AuthMutation;

#[Object]
impl AuthMutation {
    async fn setup(&self, ctx: &Context<'_>, username: String, password: String) -> ApiResult<SignedIn> {
        let state = ctx.state();
        auth::validate_credentials(&username, &password)?;
        let hash = auth::hash_password(password).await?;
        let mut tx = state.db.begin().await?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users").fetch_one(&mut *tx).await?;

        if count > 0 {
            return Err(ApiError::conflict("this server is already set up; sign in instead"));
        }

        let id: i64 = sqlx::query_scalar(
            "INSERT INTO users (handle, username, password_hash, is_admin, created_at) VALUES (?, ?, ?, 1, ?) RETURNING id",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(username.trim())
        .bind(hash)
        .bind(now())
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        tracing::info!("created the admin account {:?}", username.trim());
        sign_in(ctx, id).await
    }

    async fn sign_in(
        &self,
        ctx: &Context<'_>,
        username: Option<String>,
        profile: Option<String>,
        password: String,
    ) -> ApiResult<SignedIn> {
        let message = if profile.is_some() { "wrong password" } else { "wrong username or password" };
        let wrong = || ApiError::new(StatusCode::UNAUTHORIZED, message);
        guess(ctx)?;

        if password.len() > auth::MAX_PASSWORD_BYTES {
            return Err(wrong());
        }

        let Some((id, hash)) = account(ctx.state(), username, profile).await? else {
            auth::verify_nobody(password).await;
            return Err(wrong());
        };

        if !auth::verify_password(password, hash).await {
            return Err(wrong());
        }

        right(ctx);
        sign_in(ctx, id).await
    }

    async fn sign_out(&self, ctx: &Context<'_>) -> ApiResult<bool> {
        if let Some(t) = &ctx.session().token {
            auth::delete_session(ctx.state(), t).await?;
        }

        ctx.append_http_header(header::SET_COOKIE, auth::clear_cookie(ctx.session().secure));
        Ok(true)
    }

    async fn start_passkey_sign_in(
        &self,
        ctx: &Context<'_>,
        username: Option<String>,
        profile: Option<String>,
    ) -> ApiResult<PasskeyChallenge> {
        let who = passkey_account(username.as_deref(), profile.as_deref())?;
        let state = ctx.state();
        let headers = &ctx.session().headers;
        let wa = passkeys::webauthn_for(headers)?;
        guess(ctx)?;

        let user_id = account(state, username, profile).await?.map(|(id, _)| id);

        let keys = match user_id {
            Some(id) => keys_of(&state.db, id).await?,
            None => Vec::new(),
        };

        let (challenge, options) = match user_id {
            Some(user_id) if !keys.is_empty() => {
                let keys: Vec<SecurityKey> = keys.into_iter().map(|(_, k)| k).collect();
                passkeys::start_login(&state.passkeys, &wa, user_id, &keys)?
            },
            _ => passkeys::start_decoy_login(&state.passkeys, &wa, &who)?,
        };

        Ok(PasskeyChallenge { challenge, options: Json(serde_json::to_value(options).unwrap_or_default()) })
    }

    async fn finish_passkey_sign_in(
        &self,
        ctx: &Context<'_>,
        challenge: String,
        credential: Json<PublicKeyCredential>,
    ) -> ApiResult<SignedIn> {
        let state = ctx.state();
        let wa = passkeys::webauthn_for(&ctx.session().headers)?;
        let (user_id, result) = passkeys::finish_login(&state.passkeys, &wa, &challenge, &credential)?;

        if !update_used_passkey(&state.db, user_id, result.cred_id().as_ref(), |key| {
            key.update_credential(&result);
        })
        .await?
        {
            return Err(ApiError::bad_request(passkeys::LOGIN_FAILED));
        }

        right(ctx);
        sign_in(ctx, user_id).await
    }

    async fn change_password(&self, ctx: &Context<'_>, current: String, new: String) -> ApiResult<bool> {
        let (state, user) = (ctx.state(), ctx.user()?);
        auth::validate_credentials(&user.username, &new)?;

        let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
            .bind(user.id)
            .fetch_one(&state.db)
            .await?;

        guess(ctx)?;

        if !auth::verify_password(current, hash).await {
            return Err(ApiError::bad_request("your current password isn't right"));
        }

        right(ctx);

        let hash = auth::hash_password(new).await?;
        save_password(&state.db, user.id, &hash, ctx.session().token.as_deref()).await?;
        Ok(true)
    }

    async fn start_passkey_registration(&self, ctx: &Context<'_>, name: Option<String>) -> ApiResult<PasskeyChallenge> {
        let (state, user) = (ctx.state(), ctx.user()?);
        let wa = passkeys::webauthn_for(&ctx.session().headers)?;
        let existing = keys_of(&state.db, user.id).await?.into_iter().map(|(_, k)| k).collect();
        let handle = Uuid::parse_str(&user.handle).map_err(|e| ApiError::from(anyhow::anyhow!(e)))?;
        let name = passkeys::validate_name(name.as_deref())?;

        let (challenge, options) =
            passkeys::start_registration(&state.passkeys, &wa, user.id, handle, &user.username, name, existing)?;

        Ok(PasskeyChallenge { challenge, options: Json(serde_json::to_value(options).unwrap_or_default()) })
    }

    async fn finish_passkey_registration(
        &self,
        ctx: &Context<'_>,
        challenge: String,
        credential: Json<RegisterPublicKeyCredential>,
    ) -> ApiResult<Vec<Passkey>> {
        let (state, user) = (ctx.state(), ctx.user()?);
        let wa = passkeys::webauthn_for(&ctx.session().headers)?;
        let (name, key) = passkeys::finish_registration(&state.passkeys, &wa, user.id, &challenge, &credential)?;

        sqlx::query("INSERT INTO passkeys (user_id, name, credential, created_at) VALUES (?, ?, ?, ?)")
            .bind(user.id)
            .bind(&name)
            .bind(serde_json::to_string(&key).map_err(|e| ApiError::from(anyhow::anyhow!(e)))?)
            .bind(now())
            .execute(&state.db)
            .await?;

        tracing::info!("{} added a passkey ({name})", user.username);
        passkeys(state, user.id).await
    }

    async fn delete_passkey(&self, ctx: &Context<'_>, id: i64) -> ApiResult<Vec<Passkey>> {
        let (state, user) = (ctx.state(), ctx.user()?);

        sqlx::query("DELETE FROM passkeys WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(user.id)
            .execute(&state.db)
            .await?;

        state.passkeys.revoke_for_user(user.id);
        passkeys(state, user.id).await
    }
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqlitePoolOptions;

    use super::*;

    async fn database() -> SqlitePool {
        let db = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();

        sqlx::raw_sql(
            "CREATE TABLE users (id INTEGER PRIMARY KEY, username TEXT, password_hash TEXT);
             CREATE TABLE sessions (token_hash TEXT PRIMARY KEY, user_id INTEGER);
             INSERT INTO users VALUES (1, 'Alice', 'old'), (2, 'Bob', 'other');",
        )
        .execute(&db)
        .await
        .unwrap();

        sqlx::raw_sql(include_str!("../../migrations/0017_password_resets.sql")).execute(&db).await.unwrap();
        sqlx::query("UPDATE users SET email = 'home@example.com'").execute(&db).await.unwrap();

        for (token, user_id) in [("current", 1), ("other", 1), ("alice", 2)] {
            sqlx::query("INSERT INTO sessions VALUES (?, ?)")
                .bind(auth::token_hash(token))
                .bind(user_id)
                .execute(&db)
                .await
                .unwrap();
        }

        db
    }

    #[tokio::test]
    async fn invalid_passkey_account_is_rejected_before_accessing_the_throttle() {
        use async_graphql::{EmptySubscription, Schema};

        let schema = Schema::build(AuthQuery, AuthMutation, EmptySubscription).finish();
        for (input, message) in [
            ("", "sign in with either a username or a profile"),
            (r#"(username: " ")"#, "pick a username (up to 64 characters)"),
            (r#"(profile: "invalid")"#, "pick a sign-in profile"),
            (r#"(username: "alice", profile: "invalid")"#, "sign in with either a username or a profile"),
        ] {
            let response = schema.execute(format!("mutation {{ startPasskeySignIn{input} {{ challenge }} }}")).await;
            assert_eq!(response.errors.len(), 1);
            assert_eq!(response.errors[0].message, message);
        }
    }

    #[tokio::test]
    async fn changing_password_signs_out_other_sessions() {
        let db = database().await;
        save_password(&db, 1, "new", Some("current")).await.unwrap();

        let hash: String =
            sqlx::query_scalar("SELECT password_hash FROM users WHERE id = 1").fetch_one(&db).await.unwrap();
        assert_eq!(hash, "new");

        let sessions: Vec<(String, i64)> =
            sqlx::query_as("SELECT token_hash, user_id FROM sessions ORDER BY user_id, token_hash")
                .fetch_all(&db)
                .await
                .unwrap();
        let mut expected = vec![(auth::token_hash("current"), 1), (auth::token_hash("alice"), 2)];
        expected.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        assert_eq!(sessions, expected);
    }

    #[tokio::test]
    async fn changing_password_revokes_only_that_accounts_reset_links() {
        let db = database().await;
        let alice = auth::resets::create(&db, 1, "home@example.com").await.unwrap().unwrap();
        let bob = auth::resets::create(&db, 2, "home@example.com").await.unwrap().unwrap();
        save_password(&db, 1, "new", Some("current")).await.unwrap();

        assert!(auth::resets::available(&db, &alice).await.unwrap().is_none());
        assert_eq!(auth::resets::available(&db, &bob).await.unwrap().as_deref(), Some("Bob"));
    }

    #[tokio::test]
    async fn changing_password_without_token_signs_out_all_user_sessions() {
        let db = database().await;
        save_password(&db, 1, "newer", None).await.unwrap();

        let sessions: Vec<(String, i64)> =
            sqlx::query_as("SELECT token_hash, user_id FROM sessions ORDER BY user_id, token_hash")
                .fetch_all(&db)
                .await
                .unwrap();
        assert_eq!(sessions, vec![(auth::token_hash("alice"), 2)]);
    }

    #[tokio::test]
    async fn update_used_passkey_returns_false_when_credential_is_deleted() {
        let dir = std::env::temp_dir().join(format!("cobia-passkey-770-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::db::open(&dir.join("cobia.db")).await.unwrap();

        let user_id: i64 = sqlx::query_scalar(
            "INSERT INTO users (handle, username, password_hash, is_admin, created_at) VALUES (?, ?, ?, 1, ?) RETURNING id",
        )
        .bind(Uuid::new_v4().to_string())
        .bind("alice")
        .bind("hash")
        .bind(now())
        .fetch_one(&db)
        .await
        .unwrap();

        let matched = update_used_passkey(&db, user_id, b"missing-cred", |_| {}).await.unwrap();
        assert!(!matched);

        db.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
