// SPDX-License-Identifier: AGPL-3.0-or-later

pub mod invites;
pub mod passkeys;
pub mod permissions;
pub mod resets;
pub mod throttle;

use std::net::IpAddr;
use std::sync::Arc;

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{HeaderMap, header};
use permissions::{Overrides, Permissions};
use rand::RngCore;
use serde::Serialize;
use sha2::{Digest, Sha256};
use url::Url;

use crate::config::Network;
use crate::db::now;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub const COOKIE: &str = "cobia_session";
const SESSION_DAYS: i64 = 365;
pub const MAX_PASSWORD_BYTES: usize = 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub handle: String,
    pub username: String,
    pub is_admin: bool,

    pub avatar: Option<i64>,

    pub permissions: Permissions,
}

pub async fn load_user(state: &AppState, id: i64) -> ApiResult<Option<User>> {
    let row: Option<(i64, String, String, bool, String, Option<i64>)> = sqlx::query_as(
        "SELECT u.id, u.handle, u.username, u.is_admin, u.permissions, a.updated_at
         FROM users u LEFT JOIN avatars a ON a.user_id = u.id WHERE u.id = ?",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;

    let Some((id, handle, username, is_admin, overrides, avatar)) = row else { return Ok(None) };

    let permissions = if is_admin {
        Permissions::everything()
    } else {
        permissions::effective(false, &Overrides::parse(&overrides), &permissions::defaults(state).await?)
    };

    Ok(Some(User { id, handle, username, is_admin, avatar, permissions }))
}

pub async fn hash_password(password: String) -> anyhow::Result<String> {
    if password.len() > MAX_PASSWORD_BYTES {
        anyhow::bail!("password exceeds {MAX_PASSWORD_BYTES} bytes");
    }

    tokio::task::spawn_blocking(move || {
        let mut bytes = [0u8; 16];
        rand::rng().fill_bytes(&mut bytes);
        let salt = SaltString::encode_b64(&bytes).map_err(|e| anyhow::anyhow!("{e}"))?;

        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| anyhow::anyhow!("can't hash password: {e}"))
    })
    .await?
}

pub async fn verify_password(password: String, hash: String) -> bool {
    if password.len() > MAX_PASSWORD_BYTES {
        return false;
    }

    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash)
            .map(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
            .unwrap_or(false)
    })
    .await
    .unwrap_or(false)
}

/// Made like [`hash_password`] makes hashes, but of no password.
const NOBODY: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$MfUAPN9rz8bYZd4miP+MRg$cIYyMcZzn3pTs65vLpzm1qh9RHQ/gm9OaKFoDKWWCI8";

/// Takes as long as [`verify_password`], so a username that doesn't exist can't be told from a
/// wrong password.
pub async fn verify_nobody(password: String) {
    verify_password(password, NOBODY.into()).await;
}

pub fn validate_credentials(username: &str, password: &str) -> ApiResult<()> {
    validate_username(username)?;
    validate_password(password)
}

pub fn validate_password(password: &str) -> ApiResult<()> {
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(ApiError::bad_request(format!("passwords can be at most {MAX_PASSWORD_BYTES} bytes")));
    }

    if password.chars().count() < 4 {
        return Err(ApiError::bad_request("passwords need at least 4 characters"));
    }

    Ok(())
}

pub fn validate_username(username: &str) -> ApiResult<()> {
    let u = username.trim();

    if u.is_empty() || u.len() > 64 {
        return Err(ApiError::bad_request("pick a username (up to 64 characters)"));
    }

    if u.chars().any(|c| c.is_control()) {
        return Err(ApiError::bad_request("usernames can't contain control characters"));
    }

    Ok(())
}

pub(crate) fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub async fn create_session(state: &AppState, user_id: i64) -> ApiResult<String> {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    let token = hex::encode(bytes);

    sqlx::query("INSERT INTO sessions (token_hash, user_id, created_at, last_seen) VALUES (?, ?, ?, ?)")
        .bind(token_hash(&token))
        .bind(user_id)
        .bind(now())
        .bind(now())
        .execute(&state.db)
        .await?;

    Ok(token)
}

pub fn session_cookie(token: &str, secure: bool) -> String {
    let suffix = if secure { "; Secure" } else { "" };
    format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{suffix}", SESSION_DAYS * 24 * 3600)
}

pub fn clear_cookie(secure: bool) -> String {
    let suffix = if secure { "; Secure" } else { "" };
    format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{suffix}")
}

fn header_host(headers: &HeaderMap, trusted: bool) -> Option<String> {
    let raw = trusted
        .then(|| {
            headers
                .get_all("x-forwarded-host")
                .iter()
                .next_back()
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit(',').next())
                .map(str::trim)
                .filter(|v| !v.is_empty())
        })
        .flatten()
        .or_else(|| headers.get(header::HOST).and_then(|v| v.to_str().ok()).map(str::trim).filter(|v| !v.is_empty()))?;

    let url = Url::parse(&format!("http://{raw}")).ok()?;
    (url.path() == "/" && url.query().is_none() && url.fragment().is_none() && url.username().is_empty())
        .then(|| url.host_str().map(str::to_string))
        .flatten()
}

pub fn is_https(headers: &HeaderMap, peer: Option<IpAddr>, network: &Network, public_url: Option<&str>) -> bool {
    let trusted = peer.is_some_and(|ip| network.trusts_proxy(ip));

    if trusted
        && let Some(proto) = headers
            .get_all("x-forwarded-proto")
            .iter()
            .next_back()
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .map(str::trim)
            .filter(|v| !v.is_empty())
    {
        return proto.eq_ignore_ascii_case("https");
    }

    let Some(public) = public_url.and_then(|u| Url::parse(u).ok()) else {
        return false;
    };

    if !public.scheme().eq_ignore_ascii_case("https") {
        return false;
    }

    let Some(pub_host) = public.host_str() else {
        return false;
    };

    match header_host(headers, trusted) {
        Some(req_host) => req_host.eq_ignore_ascii_case(pub_host),
        None => true,
    }
}

pub fn token_from(headers: &HeaderMap) -> Option<String> {
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
        && let Some(t) = auth.strip_prefix("Bearer ")
    {
        return Some(t.trim().to_string());
    }
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|kv| kv.trim().strip_prefix(&format!("{COOKIE}=")).map(str::to_string))
}

pub async fn delete_session(state: &AppState, token: &str) -> ApiResult<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?").bind(token_hash(token)).execute(&state.db).await?;
    Ok(())
}

pub async fn user_from_token(state: &AppState, token: &str) -> ApiResult<Option<User>> {
    let hash = token_hash(token);
    let current = now();

    let row: Option<(i64, i64, String, String, bool, String, Option<i64>)> = sqlx::query_as(
        "SELECT s.last_seen, u.id, u.handle, u.username, u.is_admin, u.permissions, a.updated_at
         FROM sessions s
         JOIN users u ON u.id = s.user_id
         LEFT JOIN avatars a ON a.user_id = u.id
         WHERE s.token_hash = ? AND s.last_seen > ?",
    )
    .bind(&hash)
    .bind(current - SESSION_DAYS * 24 * 3600)
    .fetch_optional(&state.db)
    .await?;

    let Some((last_seen, id, handle, username, is_admin, overrides, avatar)) = row else { return Ok(None) };

    if current - last_seen > 3600 {
        sqlx::query("UPDATE sessions SET last_seen = ? WHERE token_hash = ?")
            .bind(current)
            .bind(&hash)
            .execute(&state.db)
            .await?;
    }

    let permissions = if is_admin {
        Permissions::everything()
    } else {
        permissions::effective(false, &Overrides::parse(&overrides), &permissions::defaults(state).await?)
    };

    Ok(Some(User { id, handle, username, is_admin, avatar, permissions }))
}

impl FromRequestParts<Arc<AppState>> for User {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Arc<AppState>) -> Result<Self, Self::Rejection> {
        let token = token_from(&parts.headers).ok_or_else(ApiError::unauthorized)?;
        user_from_token(state, &token).await?.ok_or_else(ApiError::unauthorized)
    }
}

impl User {
    pub async fn libraries(&self, state: &AppState) -> ApiResult<Vec<String>> {
        let config = state.config.current();
        Ok(config.libraries.iter().map(|l| l.name.clone()).filter(|l| self.permissions.can_see(l)).collect())
    }

    pub async fn can_access(&self, state: &AppState, library: &str) -> ApiResult<()> {
        if self.libraries(state).await?.iter().any(|l| l == library) {
            Ok(())
        } else {
            Err(ApiError::not_found("title"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn nobodys_hash_costs_what_a_real_one_does() {
        let real = hash_password("hunter2".into()).await.unwrap();
        let (real, nobody) = (PasswordHash::new(&real).unwrap(), PasswordHash::new(NOBODY).unwrap());

        assert_eq!(nobody.algorithm, real.algorithm);
        assert_eq!(nobody.version, real.version);
        assert_eq!(nobody.params, real.params);
        assert_eq!(nobody.hash.unwrap().len(), real.hash.unwrap().len());
        assert!(!verify_password(String::new(), NOBODY.into()).await);
    }

    #[test]
    fn cookies_include_secure_only_when_requested() {
        assert_eq!(
            session_cookie("tok", false),
            format!("{COOKIE}=tok; Path=/; HttpOnly; SameSite=Lax; Max-Age={}", SESSION_DAYS * 24 * 3600)
        );
        assert_eq!(
            session_cookie("tok", true),
            format!("{COOKIE}=tok; Path=/; HttpOnly; SameSite=Lax; Max-Age={}; Secure", SESSION_DAYS * 24 * 3600)
        );
        assert_eq!(clear_cookie(false), format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"));
        assert_eq!(clear_cookie(true), format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0; Secure"));
    }

    #[test]
    fn https_detection_respects_trusted_proxies_and_public_url() {
        use axum::http::HeaderValue;

        let network = Network { trusted_proxies: vec!["172.16.0.0/12".into()], ..Network::default() };
        let loopback = Some("127.0.0.1".parse().unwrap());
        let proxy = Some("172.18.0.2".parse().unwrap());
        let untrusted = Some("192.168.1.20".parse().unwrap());

        let mut h = HeaderMap::new();
        h.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        assert!(is_https(&h, loopback, &network, None));
        assert!(is_https(&h, proxy, &network, None));
        assert!(!is_https(&h, untrusted, &network, None));
        assert!(!is_https(&h, None, &network, None));

        h.insert("x-forwarded-proto", HeaderValue::from_static("http, HTTPS"));
        assert!(is_https(&h, proxy, &network, None));

        h.insert("x-forwarded-proto", HeaderValue::from_static("https, http"));
        assert!(!is_https(&h, proxy, &network, Some("https://media.example.com")));

        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_static("media.example.com:443"));
        assert!(is_https(&h, untrusted, &network, Some("https://media.example.com")));
        assert!(!is_https(&h, untrusted, &network, Some("http://media.example.com")));

        h.insert(header::HOST, HeaderValue::from_static("192.168.1.5:3000"));
        assert!(!is_https(&h, untrusted, &network, Some("https://media.example.com")));

        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_static("127.0.0.1:3000"));
        h.insert("x-forwarded-host", HeaderValue::from_static("box.tail123.ts.net"));
        assert!(is_https(&h, loopback, &network, Some("https://box.tail123.ts.net")));
        assert!(!is_https(&h, untrusted, &network, Some("https://box.tail123.ts.net")));

        assert!(is_https(&HeaderMap::new(), untrusted, &network, Some("https://media.example.com")));
        assert!(!is_https(&HeaderMap::new(), loopback, &network, None));
    }

    #[tokio::test]
    async fn password_length_limit_is_enforced() {
        let at_limit = "a".repeat(MAX_PASSWORD_BYTES);
        let over_limit = "a".repeat(MAX_PASSWORD_BYTES + 1);

        assert!(validate_credentials("alice", &at_limit).is_ok());
        assert!(validate_credentials("alice", &over_limit).is_err());
        assert!(hash_password(over_limit.clone()).await.is_err());
        assert!(!verify_password(over_limit, NOBODY.into()).await);
    }
}
