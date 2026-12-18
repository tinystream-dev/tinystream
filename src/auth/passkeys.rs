// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, header};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use serde_json::json;
use sha2::{Digest, Sha256};
use url::Url;
use webauthn_rs::DEFAULT_AUTHENTICATOR_TIMEOUT;
use webauthn_rs::prelude::*;

use crate::error::{ApiError, ApiResult};

enum Pending {
    Register { user_id: i64, name: String, state: PasskeyRegistration },
    Login { user_id: i64, state: PasskeyAuthentication },
    Decoy,
}

pub struct Challenges {
    pending: Mutex<HashMap<String, (Instant, Pending)>>,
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
    fn put(&self, pending: Pending) -> String {
        let mut bytes = [0u8; 16];
        rand::rng().fill_bytes(&mut bytes);
        let id = hex::encode(bytes);
        let mut map = self.pending.lock().unwrap();
        map.retain(|_, (t, _)| t.elapsed() < TTL);

        while map.len() >= MAX_PENDING {
            let Some(oldest) = map.iter().min_by_key(|(_, (t, _))| *t).map(|(k, _)| k.clone()) else { break };
            map.remove(&oldest);
        }

        map.insert(id.clone(), (Instant::now(), pending));
        id
    }

    fn take(&self, id: &str) -> Option<Pending> {
        let (t, p) = self.pending.lock().unwrap().remove(id)?;
        (t.elapsed() < TTL).then_some(p)
    }

    pub fn revoke_for_user(&self, user_id: i64) {
        self.pending.lock().unwrap().retain(|_, (_, pending)| match pending {
            Pending::Register { user_id: id, .. } | Pending::Login { user_id: id, .. } => *id != user_id,
            Pending::Decoy => true,
        });
    }

    fn decoy_key(&self, account: &str) -> Vec<u8> {
        let half = |i: u8| Sha256::new().chain_update(self.decoy).chain_update([i]).chain_update(account).finalize();
        [half(0), half(1)].concat()
    }
}

fn origin(headers: &HeaderMap) -> ApiResult<(String, Url)> {
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .and_then(|o| Url::parse(o).ok())
        .ok_or_else(|| ApiError::bad_request("passkeys need a browser request with an Origin"))?;

    let rp_id = origin.host_str().ok_or_else(|| ApiError::bad_request("the page's origin has no host"))?.to_string();
    Ok((rp_id, origin))
}

pub fn webauthn_for(headers: &HeaderMap) -> ApiResult<Webauthn> {
    let (rp_id, origin) = origin(headers)?;

    WebauthnBuilder::new(&rp_id, &origin)
        .and_then(|b| b.rp_name("Cobia").build())
        .map_err(|e| ApiError::bad_request(format!("passkeys need a secure page (https, or http://localhost): {e}")))
}

fn webauthn_err(e: WebauthnError) -> ApiError {
    ApiError::bad_request(format!("the passkey didn't check out: {e}"))
}

pub fn start_registration(
    challenges: &Challenges,
    wa: &Webauthn,
    user_id: i64,
    handle: Uuid,
    username: &str,
    name: String,
    existing: Vec<Passkey>,
) -> ApiResult<(String, CreationChallengeResponse)> {
    let exclude = existing.iter().map(|k| k.cred_id().clone()).collect();

    let (ccr, state) =
        wa.start_passkey_registration(handle, username, username, Some(exclude)).map_err(webauthn_err)?;

    let id = challenges.put(Pending::Register { user_id, name, state });
    Ok((id, ccr))
}

pub fn finish_registration(
    challenges: &Challenges,
    wa: &Webauthn,
    user_id: i64,
    challenge: &str,
    credential: &RegisterPublicKeyCredential,
) -> ApiResult<(String, Passkey)> {
    match challenges.take(challenge) {
        Some(Pending::Register { user_id: u, name, state }) if u == user_id => {
            let key = wa.finish_passkey_registration(credential, &state).map_err(webauthn_err)?;
            Ok((name, key))
        },
        _ => Err(ApiError::bad_request("that took too long; try again")),
    }
}

pub fn start_login(
    challenges: &Challenges,
    wa: &Webauthn,
    user_id: i64,
    keys: &[Passkey],
) -> ApiResult<(String, RequestChallengeResponse)> {
    let (rcr, state) = wa.start_passkey_authentication(keys).map_err(webauthn_err)?;
    let id = challenges.put(Pending::Login { user_id, state });
    Ok((id, rcr))
}

/// A challenge like [`start_login`]'s for an account that doesn't exist or has no passkeys, so
/// those can't be told apart from one that has. It asks for one made-up key, the same each time
/// for the same `account`, and no key can answer it.
pub fn start_decoy_login(
    challenges: &Challenges,
    headers: &HeaderMap,
    account: &str,
) -> ApiResult<(String, RequestChallengeResponse)> {
    let (rp_id, _) = origin(headers)?;
    let mut challenge = [0u8; 32];
    rand::rng().fill_bytes(&mut challenge);

    let rcr = serde_json::from_value(json!({
        "publicKey": {
            "challenge": URL_SAFE_NO_PAD.encode(challenge),
            "timeout": DEFAULT_AUTHENTICATOR_TIMEOUT.as_millis() as u64,
            "rpId": rp_id,
            "allowCredentials": [{ "type": "public-key", "id": URL_SAFE_NO_PAD.encode(challenges.decoy_key(account)) }],
            "userVerification": "required",
        },
    }))
    .map_err(|e| ApiError::bad_request(format!("can't start a passkey sign-in: {e}")))?;

    Ok((challenges.put(Pending::Decoy), rcr))
}

pub fn finish_login(
    challenges: &Challenges,
    wa: &Webauthn,
    challenge: &str,
    credential: &PublicKeyCredential,
) -> ApiResult<(i64, AuthenticationResult)> {
    match challenges.take(challenge) {
        Some(Pending::Login { user_id, state }) => {
            let result = wa.finish_passkey_authentication(credential, &state).map_err(|e| {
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
mod tests {
    use super::*;

    fn headers() -> HeaderMap {
        HeaderMap::from_iter([(header::ORIGIN, "https://cobia.example".parse().unwrap())])
    }

    fn allowed(rcr: &RequestChallengeResponse) -> serde_json::Value {
        serde_json::to_value(rcr).unwrap()["publicKey"]["allowCredentials"].clone()
    }

    #[test]
    fn decoys_ask_for_the_same_key_each_time() {
        let challenges = Challenges::default();
        let (first, a) = start_decoy_login(&challenges, &headers(), "username:alice").unwrap();
        let (second, again) = start_decoy_login(&challenges, &headers(), "username:alice").unwrap();
        let (_, other) = start_decoy_login(&challenges, &headers(), "username:bob").unwrap();

        assert_ne!(first, second);
        assert_eq!(allowed(&a), allowed(&again));
        assert_ne!(allowed(&a), allowed(&other));
        assert_ne!(a.public_key.challenge, again.public_key.challenge);
        assert_eq!(a.public_key.rp_id, "cobia.example");
        assert!(matches!(challenges.take(&first), Some(Pending::Decoy)));
    }

    #[test]
    fn passwordless_ceremonies_require_user_verification() {
        let challenges = Challenges::default();
        let wa = webauthn_for(&headers()).unwrap();
        let coordinate = [0u8; 32];
        let legacy: Passkey = serde_json::from_value(json!({
            "cred": {
                "cred_id": "YQ",
                "cred": { "type_": "ES256", "key": { "EC_EC2": { "curve": "SECP256R1", "x": coordinate, "y": coordinate } } },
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
        .unwrap();

        let (_, registration) =
            start_registration(&challenges, &wa, 1, Uuid::new_v4(), "alice", "Key".into(), vec![legacy.clone()])
                .unwrap();
        let registration = serde_json::to_value(registration).unwrap();
        assert_eq!(registration["publicKey"]["authenticatorSelection"]["userVerification"], "required");
        assert_eq!(registration["publicKey"]["excludeCredentials"][0]["id"], "YQ");

        let (_, sign_in) = start_login(&challenges, &wa, 1, &[legacy]).unwrap();
        let sign_in = serde_json::to_value(sign_in).unwrap();
        assert_eq!(sign_in["publicKey"]["userVerification"], "required");
        assert_eq!(sign_in["publicKey"]["allowCredentials"][0]["id"], "YQ");

        let (_, decoy) = start_decoy_login(&challenges, &headers(), "username:alice").unwrap();
        assert_eq!(serde_json::to_value(decoy).unwrap()["publicKey"]["userVerification"], "required");
    }

    #[test]
    fn challenges_stay_capped() {
        let challenges = Challenges::default();
        let first = challenges.put(Pending::Decoy);

        for _ in 0..MAX_PENDING {
            challenges.put(Pending::Decoy);
        }

        assert_eq!(challenges.pending.lock().unwrap().len(), MAX_PENDING);
        assert!(challenges.take(&first).is_none());
    }

    #[test]
    fn revoke_for_user_clears_only_that_users_pending_challenges() {
        let challenges = Challenges::default();
        let wa = webauthn_for(&headers()).unwrap();
        let (reg_alice, _) =
            start_registration(&challenges, &wa, 1, Uuid::new_v4(), "alice", "Key".into(), Vec::new()).unwrap();
        let (reg_bob, _) =
            start_registration(&challenges, &wa, 2, Uuid::new_v4(), "bob", "Key".into(), Vec::new()).unwrap();
        let (decoy, _) = start_decoy_login(&challenges, &headers(), "username:charlie").unwrap();

        challenges.revoke_for_user(1);

        assert!(challenges.take(&reg_alice).is_none());
        assert!(matches!(challenges.take(&reg_bob), Some(Pending::Register { user_id: 2, .. })));
        assert!(matches!(challenges.take(&decoy), Some(Pending::Decoy)));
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
