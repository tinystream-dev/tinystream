// SPDX-License-Identifier: MPL-2.0

//! What the extension may use, from its manifest, checked as tinystream checks it.

use serde_json::{Map, Value};
use tinystream_ext_protocol::manifest::Manifest;
use tinystream_ext_protocol::{WHERE, allowed, resolve};
use url::Url;

use crate::HostError;

/// Whether the manifest asks for `capability`.
pub fn has(manifest: &Manifest, capability: &str) -> bool {
    manifest.capabilities.has(capability)
}

/// Errors unless the manifest asks for `capability`.
pub fn require(manifest: &Manifest, capability: &str) -> Result<(), HostError> {
    if has(manifest, capability) {
        Ok(())
    } else {
        Err(HostError::Denied(format!("this extension wasn't allowed `{capability}`: add it to {WHERE}")))
    }
}

/// Errors unless the manifest lists `operation` under `users`.
pub fn require_operation(manifest: &Manifest, operation: &str) -> Result<(), HostError> {
    let listed = manifest.capabilities.users.iter().any(|op| op == operation);
    if listed {
        Ok(())
    } else {
        Err(HostError::Denied(format!(
            "this extension wasn't allowed to {operation} as a user: add {operation:?} to `users` in {WHERE}"
        )))
    }
}

/// Reads `url`, and errors unless its scheme is one of `schemes` and its host is listed under
/// `capability`.
pub fn reach(
    manifest: &Manifest,
    settings: &Map<String, Value>,
    capability: &str,
    schemes: [&str; 2],
    url: &str,
) -> Result<Url, HostError> {
    let parsed = Url::parse(url).map_err(|e| HostError::Refused(format!("{url:?} isn't a URL: {e}")))?;
    if !schemes.contains(&parsed.scheme()) {
        return Err(HostError::Refused(format!("only {} URLs work here", schemes.join(" and "))));
    }

    let host = parsed.host_str().unwrap_or_default().trim_matches(['[', ']']);
    let patterns = manifest.capabilities.list(capability).unwrap_or_default().iter().map(String::as_str);
    if !allowed(&resolve(patterns, settings), &parsed) {
        return Err(HostError::Denied(format!(
            "this extension wasn't allowed to reach {host}: list it under `{capability}` in {WHERE}"
        )));
    }
    Ok(parsed)
}
