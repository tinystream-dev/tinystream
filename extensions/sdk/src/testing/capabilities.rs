// SPDX-License-Identifier: MPL-2.0

//! What the extension may use, from its manifest, checked as tinystream checks it.

use serde_json::{Map, Value};
use url::Url;

use crate::HostError;

const WHERE: &str = "[package.metadata.tinystream] in Cargo.toml";

/// Whether the manifest asks for `capability`.
pub fn has(manifest: &Value, capability: &str) -> bool {
    match manifest["capabilities"].get(capability) {
        Some(Value::Bool(on)) => *on,
        Some(Value::Array(list)) => !list.is_empty(),
        _ => false,
    }
}

/// Errors unless the manifest asks for `capability`.
pub fn require(manifest: &Value, capability: &str) -> Result<(), HostError> {
    if has(manifest, capability) {
        Ok(())
    } else {
        Err(HostError::Denied(format!("this extension wasn't allowed `{capability}`: add it to {WHERE}")))
    }
}

/// Errors unless the manifest lists `operation` under `users`.
pub fn require_operation(manifest: &Value, operation: &str) -> Result<(), HostError> {
    let listed = manifest["capabilities"]["users"].as_array().is_some_and(|ops| ops.iter().any(|op| op == operation));
    if listed {
        Ok(())
    } else {
        Err(HostError::Denied(format!(
            "this extension wasn't allowed to {operation} as a user: add {operation:?} to `users` in {WHERE}"
        )))
    }
}

/// The hosts listed under `capability`, with `setting:<name>` read from `settings`.
fn hosts(manifest: &Value, capability: &str, settings: &Map<String, Value>) -> Vec<String> {
    let patterns = manifest["capabilities"][capability].as_array().cloned().unwrap_or_default();
    patterns
        .iter()
        .filter_map(Value::as_str)
        .filter_map(|p| match p.strip_prefix("setting:") {
            Some(name) => {
                let value = settings.get(name)?.as_str()?.trim();
                let host = match Url::parse(value) {
                    Ok(url) => url.host_str()?.to_string(),
                    Err(_) => value.split(['/', ':']).next()?.to_string(),
                };
                (!host.is_empty()).then_some(host)
            },
            None => Some(p.to_string()),
        })
        .collect()
}

fn host_matches(pattern: &str, host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    match pattern.strip_prefix("*.") {
        Some(domain) => host.strip_suffix(&domain.to_ascii_lowercase()).is_some_and(|rest| rest.ends_with('.')),
        None => host == pattern.to_ascii_lowercase(),
    }
}

/// Reads `url`, and errors unless its scheme is one of `schemes` and its host is listed under
/// `capability`.
pub fn reach(
    manifest: &Value,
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
    if !hosts(manifest, capability, settings).iter().any(|p| host_matches(p, host)) {
        return Err(HostError::Denied(format!(
            "this extension wasn't allowed to reach {host}: list it under `{capability}` in {WHERE}"
        )));
    }
    Ok(parsed)
}
