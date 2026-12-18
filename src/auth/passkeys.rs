// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::uri::Authority;
use axum::http::{HeaderMap, Uri, header};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use serde_json::json;
use sha2::{Digest, Sha256};
use url::{Origin, Url};
use webauthn_rs::DEFAULT_AUTHENTICATOR_TIMEOUT;
use webauthn_rs::prelude::*;

use crate::error::{ApiError, ApiResult};

pub struct RelyingParty {
    webauthn: Webauthn,
    origin: Url,
}

impl RelyingParty {
    pub fn id(&self) -> &str {
        self.origin.host_str().unwrap()
    }
}

enum Pending {
    Register { user_id: i64, name: String, state: SecurityKeyRegistration },
    Login { user_id: i64, state: SecurityKeyAuthentication },
    Decoy,
}

pub struct Challenges {
    pending: Mutex<HashMap<String, (Instant, Url, Pending)>>,
    /// Picks the made-up key a decoy asks for, so the same account always gets the same one.
    decoy: [u8; 32],
}

impl Default for Challenges {
    fn default() -> Self {
        let mut decoy = [0u8; 32];
        rand::rng().fill_bytes(&mut decoy);
        Self { pending: Mutex::default(), decoy }
    }
}

const TTL: Duration = Duration::from_secs(300);

/// Challenges kept at once. Starting a sign-in needs no account, so past this the oldest go.
const MAX_PENDING: usize = 1000;

pub const LOGIN_FAILED: &str = "that passkey didn't work";
const MAX_NAME_CHARS: usize = 64;

pub fn validate_name(name: Option<&str>) -> ApiResult<String> {
    let Some(raw) = name else { return Ok("Passkey".into()) };
    let trimmed = raw.trim();

    if trimmed.is_empty() {
        return Ok("Passkey".into());
    }

    if trimmed.len() > MAX_NAME_CHARS * 4 || trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(ApiError::bad_request("pick a passkey name (up to 64 characters)"));
    }

    if trimmed.chars().any(char::is_control) {
        return Err(ApiError::bad_request("passkey names can't contain control characters"));
    }

    Ok(trimmed.to_string())
}

impl Challenges {
    fn put(&self, rp: &RelyingParty, pending: Pending) -> String {
        let mut bytes = [0u8; 16];
        rand::rng().fill_bytes(&mut bytes);
        let id = hex::encode(bytes);
        let mut map = self.pending.lock().unwrap();
        map.retain(|_, (t, _, _)| t.elapsed() < TTL);

        while map.len() >= MAX_PENDING {
            let Some(oldest) = map.iter().min_by_key(|(_, (t, _, _))| *t).map(|(k, _)| k.clone()) else { break };
            map.remove(&oldest);
        }

        map.insert(id.clone(), (Instant::now(), rp.origin.clone(), pending));
        id
    }

    fn take(&self, rp: &RelyingParty, id: &str) -> Option<Pending> {
        let (t, origin, p) = self.pending.lock().unwrap().remove(id)?;
        (origin == rp.origin && t.elapsed() < TTL).then_some(p)
    }

    pub fn revoke_for_user(&self, user_id: i64) {
        self.pending.lock().unwrap().retain(|_, (_, _, pending)| match pending {
            Pending::Register { user_id: id, .. } | Pending::Login { user_id: id, .. } => *id != user_id,
            Pending::Decoy => true,
        });
    }

    fn decoy_key(&self, account: &str) -> Vec<u8> {
        let half = |i: u8| Sha256::new().chain_update(self.decoy).chain_update([i]).chain_update(account).finalize();
        [half(0), half(1)].concat()
    }
}

fn page_origin(headers: &HeaderMap) -> Option<Url> {
    let mut values = headers.get_all(header::ORIGIN).iter();
    let origin = Url::parse(values.next()?.to_str().ok()?).ok()?;
    let host = origin.domain()?;
    let secure = origin.scheme() == "https"
        || (origin.scheme() == "http" && (host == "localhost" || host.ends_with(".localhost")));

    (secure
        && values.next().is_none()
        && origin.path() == "/"
        && origin.query().is_none()
        && origin.fragment().is_none()
        && origin.username().is_empty()
        && origin.password().is_none())
    .then_some(origin)
}

fn request_origin(headers: &HeaderMap, uri: &Uri, trusted_proxy: bool, page_scheme: &str) -> Option<Origin> {
    let forwarded = |name| trusted_proxy.then(|| super::forwarded_header(headers, name)).flatten();
    let host = forwarded("x-forwarded-host")
        .or_else(|| uri.authority().map(Authority::as_str))
        .or_else(|| headers.get(header::HOST)?.to_str().ok())?;
    let host: Authority = host.parse().ok()?;
    if host.as_str().contains('@') {
        return None;
    }

    let scheme = forwarded("x-forwarded-proto").or_else(|| uri.scheme_str()).unwrap_or(page_scheme);
    Url::parse(&format!("{scheme}://{host}")).ok().map(|url| url.origin())
}

pub fn verified_origin(headers: &HeaderMap, uri: &Uri, trusted_proxy: bool, public_url: Option<&str>) -> Option<Url> {
    let origin = page_origin(headers)?;
    let public_origin = public_url.and_then(|url| Url::parse(url).ok()).map(|url| url.origin());
    let page = origin.origin();
    let request = request_origin(headers, uri, trusted_proxy, origin.scheme());
    (request.as_ref() == Some(&page) || public_origin.as_ref() == Some(&page)).then_some(origin)
}

pub fn webauthn_for(origin: Option<&Url>) -> ApiResult<RelyingParty> {
    let origin = origin
        .ok_or_else(|| ApiError::bad_request("passkeys need an allowed secure page (https, or http://localhost)"))?;
    let webauthn = WebauthnBuilder::new(origin.host_str().unwrap(), origin)
        .and_then(|b| b.rp_name("Cobia").danger_set_user_presence_only_security_keys(true).build())
        .map_err(webauthn_err)?;
    Ok(RelyingParty { webauthn, origin: origin.clone() })
}

fn webauthn_err(e: WebauthnError) -> ApiError {
    ApiError::bad_request(format!("the passkey didn't check out: {e}"))
}

pub fn start_registration(
    challenges: &Challenges,
    rp: &RelyingParty,
    user_id: i64,
    handle: Uuid,
    username: &str,
    name: String,
    existing: Vec<SecurityKey>,
) -> ApiResult<(String, CreationChallengeResponse)> {
    let exclude = existing.iter().map(|k| k.cred_id().clone()).collect();

    let (ccr, state) = rp
        .webauthn
        .start_securitykey_registration(handle, username, username, Some(exclude), None, None)
        .map_err(webauthn_err)?;

    let id = challenges.put(rp, Pending::Register { user_id, name, state });
    Ok((id, ccr))
}

pub fn finish_registration(
    challenges: &Challenges,
    rp: &RelyingParty,
    user_id: i64,
    challenge: &str,
    credential: &RegisterPublicKeyCredential,
) -> ApiResult<(String, SecurityKey)> {
    match challenges.take(rp, challenge) {
        Some(Pending::Register { user_id: u, name, state }) if u == user_id => {
            let key = rp.webauthn.finish_securitykey_registration(credential, &state).map_err(webauthn_err)?;
            Ok((name, key))
        },
        _ => Err(ApiError::bad_request("that took too long; try again")),
    }
}

pub fn start_login(
    challenges: &Challenges,
    rp: &RelyingParty,
    user_id: i64,
    keys: &[SecurityKey],
) -> ApiResult<(String, RequestChallengeResponse)> {
    let (rcr, state) = rp.webauthn.start_securitykey_authentication(keys).map_err(webauthn_err)?;
    let id = challenges.put(rp, Pending::Login { user_id, state });
    Ok((id, rcr))
}

/// A challenge like [`start_login`]'s for an account that doesn't exist or has no passkeys, so
/// those can't be told apart from one that has. It asks for one made-up key, the same each time
/// for the same `account`, and no key can answer it.
pub fn start_decoy_login(
    challenges: &Challenges,
    rp: &RelyingParty,
    account: &str,
) -> ApiResult<(String, RequestChallengeResponse)> {
    let mut challenge = [0u8; 32];
    rand::rng().fill_bytes(&mut challenge);

    let rcr = serde_json::from_value(json!({
        "publicKey": {
            "challenge": URL_SAFE_NO_PAD.encode(challenge),
            "timeout": DEFAULT_AUTHENTICATOR_TIMEOUT.as_millis() as u64,
            "rpId": rp.id(),
            "allowCredentials": [{ "type": "public-key", "id": URL_SAFE_NO_PAD.encode(challenges.decoy_key(account)) }],
            "userVerification": "discouraged",
            "hints": ["security-key"],
        },
    }))
    .map_err(|e| ApiError::bad_request(format!("can't start a passkey sign-in: {e}")))?;

    Ok((challenges.put(rp, Pending::Decoy), rcr))
}

pub fn finish_login(
    challenges: &Challenges,
    rp: &RelyingParty,
    challenge: &str,
    credential: &PublicKeyCredential,
) -> ApiResult<(i64, AuthenticationResult)> {
    match challenges.take(rp, challenge) {
        Some(Pending::Login { user_id, state }) => {
            let result = rp.webauthn.finish_securitykey_authentication(credential, &state).map_err(|e| {
                tracing::debug!("a passkey sign-in failed: {e}");
                ApiError::bad_request(LOGIN_FAILED)
            })?;
            Ok((user_id, result))
        },
        Some(Pending::Decoy) => Err(ApiError::bad_request(LOGIN_FAILED)),
        _ => Err(ApiError::bad_request("that took too long; try again")),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn headers(origin: &str, host: &str) -> HeaderMap {
        HeaderMap::from_iter([(header::ORIGIN, origin.parse().unwrap()), (header::HOST, host.parse().unwrap())])
    }

    pub(crate) fn party(origin: &str) -> RelyingParty {
        webauthn_for(Some(&Url::parse(origin).unwrap())).unwrap()
    }

    pub(crate) fn stored_key(id: &str) -> SecurityKey {
        let coordinate = [0u8; 32];
        serde_json::from_value(json!({
            "cred": {
                "cred_id": id,
                "cred": { "type_": "ES256", "key": { "EC_EC2": { "curve": "SECP256R1", "x": coordinate, "y": coordinate } } },
                "transports": ["usb"],
                "counter": 0,
                "user_verified": false,
                "backup_eligible": false,
                "backup_state": false,
                "registration_policy": "discouraged",
                "extensions": {},
                "attestation": { "data": "None", "metadata": "None" },
                "attestation_format": "none",
            },
        }))
        .unwrap()
    }

    fn allowed(rcr: &RequestChallengeResponse) -> serde_json::Value {
        serde_json::to_value(rcr).unwrap()["publicKey"]["allowCredentials"].clone()
    }

    #[test]
    fn decoys_ask_for_the_same_key_each_time() {
        let challenges = Challenges::default();
        let rp = party("https://cobia.example");
        let (first, a) = start_decoy_login(&challenges, &rp, "username:alice").unwrap();
        let (second, again) = start_decoy_login(&challenges, &rp, "username:alice").unwrap();
        let (_, other) = start_decoy_login(&challenges, &rp, "username:bob").unwrap();

        assert_ne!(first, second);
        assert_eq!(allowed(&a), allowed(&again));
        assert_ne!(allowed(&a), allowed(&other));
        assert_ne!(a.public_key.challenge, again.public_key.challenge);
        assert_eq!(a.public_key.rp_id, "cobia.example");
        assert!(matches!(challenges.take(&rp, &first), Some(Pending::Decoy)));
    }

    #[test]
    fn challenges_stay_capped() {
        let challenges = Challenges::default();
        let rp = party("https://cobia.example");
        let first = challenges.put(&rp, Pending::Decoy);

        for _ in 0..MAX_PENDING {
            challenges.put(&rp, Pending::Decoy);
        }

        assert_eq!(challenges.pending.lock().unwrap().len(), MAX_PENDING);
        assert!(challenges.take(&rp, &first).is_none());
    }

    #[test]
    fn revoke_for_user_clears_only_that_users_pending_challenges() {
        let challenges = Challenges::default();
        let rp = party("https://cobia.example");
        let (reg_alice, _) =
            start_registration(&challenges, &rp, 1, Uuid::new_v4(), "alice", "Key".into(), Vec::new()).unwrap();
        let (reg_bob, _) =
            start_registration(&challenges, &rp, 2, Uuid::new_v4(), "bob", "Key".into(), Vec::new()).unwrap();
        let (decoy, _) = start_decoy_login(&challenges, &rp, "username:charlie").unwrap();

        challenges.revoke_for_user(1);

        assert!(challenges.take(&rp, &reg_alice).is_none());
        assert!(matches!(challenges.take(&rp, &reg_bob), Some(Pending::Register { user_id: 2, .. })));
        assert!(matches!(challenges.take(&rp, &decoy), Some(Pending::Decoy)));
    }

    #[test]
    fn passkey_origin_matches_the_effective_request_or_public_url() {
        let uri = "/api/graphql".parse().unwrap();
        let local = headers("http://localhost:3000", "localhost:3000");
        assert!(verified_origin(&local, &uri, false, None).is_some());
        let direct = headers("https://cobia.example", "cobia.example:443");
        assert!(verified_origin(&direct, &uri, false, None).is_some());
        let other_port = headers("https://cobia.example:8443", "cobia.example:443");
        assert!(verified_origin(&other_port, &uri, false, None).is_none());
        let insecure = headers("http://cobia.example", "cobia.example");
        assert!(verified_origin(&insecure, &uri, false, None).is_none());

        let mut proxied = headers("https://cobia.example", "localhost:3000");
        proxied.append("x-forwarded-host", "other.example, cobia.example".parse().unwrap());
        proxied.append("x-forwarded-proto", "http, https".parse().unwrap());
        assert!(verified_origin(&proxied, &uri, false, None).is_none());
        assert!(verified_origin(&proxied, &uri, true, None).is_some());
        proxied.append("x-forwarded-proto", "http".parse().unwrap());
        assert!(verified_origin(&proxied, &uri, true, None).is_none());
        assert!(verified_origin(&proxied, &uri, false, Some("https://cobia.example/")).is_some());

        let h2 = "https://cobia.example/api/graphql".parse().unwrap();
        proxied.remove(header::HOST);
        assert!(verified_origin(&proxied, &h2, false, None).is_some());
    }

    #[test]
    fn passkey_challenges_bind_the_full_origin() {
        let challenges = Challenges::default();
        let rp = party("https://cobia.example");
        let other_port = party("https://cobia.example:8443");
        let first = challenges.put(&rp, Pending::Decoy);
        let second = challenges.put(&rp, Pending::Decoy);

        assert_eq!(rp.id(), other_port.id());
        assert!(challenges.take(&other_port, &first).is_none());
        assert!(matches!(challenges.take(&rp, &second), Some(Pending::Decoy)));
    }

    #[test]
    fn validate_name_trims_and_rejects_invalid_values() {
        assert_eq!(validate_name(None).unwrap(), "Passkey");
        assert_eq!(validate_name(Some("   ")).unwrap(), "Passkey");
        assert_eq!(validate_name(Some("  Laptop Key  ")).unwrap(), "Laptop Key");
        assert_eq!(validate_name(Some(&"a".repeat(MAX_NAME_CHARS))).unwrap().len(), MAX_NAME_CHARS);
        assert!(validate_name(Some(&"a".repeat(MAX_NAME_CHARS + 1))).is_err());
        assert!(validate_name(Some("Laptop\nKey")).is_err());
        assert!(validate_name(Some("Laptop\x1b[31mKey")).is_err());
    }
}
