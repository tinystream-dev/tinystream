// SPDX-License-Identifier: MPL-2.0

//! What the extension may use, from its manifest, checked as Cobia checks it.

use std::net::Ipv6Addr;

use serde_json::{Map, Value};
use url::Url;

use crate::HostError;

const WHERE: &str = "[package.metadata.cobia] in Cargo.toml";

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

fn setting_host(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(ip) = value.parse::<Ipv6Addr>() {
        return Some(url::Host::<String>::Ipv6(ip).to_string().trim_matches(['[', ']']).to_owned());
    }
    let url = if value.contains("://") { Url::parse(value) } else { Url::parse(&format!("http://{value}")) }.ok()?;
    let host = url.host_str()?.trim_matches(['[', ']']);
    (!host.contains('*')).then(|| host.to_owned())
}

/// The hosts listed under `capability`, with `setting:<name>` read from `settings`.
fn hosts(manifest: &Value, capability: &str, settings: &Map<String, Value>) -> Vec<String> {
    let patterns = manifest["capabilities"][capability].as_array().cloned().unwrap_or_default();
    patterns
        .iter()
        .filter_map(Value::as_str)
        .filter_map(|p| match p.strip_prefix("setting:") {
            Some(name) => setting_host(settings.get(name)?.as_str()?),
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn manifest() -> Value {
        json!({ "capabilities": { "http": ["setting:server"] } })
    }

    fn settings(value: &str) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("server".into(), json!(value));
        map
    }

    #[test]
    fn resolves_ipv6_urls_and_bare_hosts() {
        let m = manifest();

        let s = settings("http://[::1]:8080/api");
        assert_eq!(hosts(&m, "http", &s), ["::1"]);
        assert!(reach(&m, &s, "http", ["http", "https"], "http://[::1]:8080/api").is_ok());

        let s = settings("::1");
        assert_eq!(hosts(&m, "http", &s), ["::1"]);
        assert!(reach(&m, &s, "http", ["http", "https"], "http://[::1]/status").is_ok());

        let s = settings("[::1]:8080");
        assert_eq!(hosts(&m, "http", &s), ["::1"]);
        assert!(reach(&m, &s, "http", ["http", "https"], "http://[::1]:8080/api").is_ok());

        let s = settings("fe80::1");
        assert_eq!(hosts(&m, "http", &s), ["fe80::1"]);
        assert!(reach(&m, &s, "http", ["http", "https"], "http://[fe80::1]/").is_ok());
    }

    #[test]
    fn resolves_normal_urls_and_hosts() {
        let m = manifest();

        assert_eq!(hosts(&m, "http", &settings("https://api.example.com:8443/v1")), ["api.example.com"]);
        assert_eq!(hosts(&m, "http", &settings("example.com:8080")), ["example.com"]);
        assert_eq!(hosts(&m, "http", &settings("example.com/path")), ["example.com"]);
        assert_eq!(hosts(&m, "http", &settings("example.com")), ["example.com"]);
        assert_eq!(hosts(&m, "http", &settings("127.0.0.1")), ["127.0.0.1"]);
    }

    #[test]
    fn rejects_wildcards_from_settings() {
        let m = manifest();

        for value in ["*.example.com", "https://*.example.com/api"] {
            let s = settings(value);
            assert!(hosts(&m, "http", &s).is_empty(), "{value:?} should be rejected");
        }
    }
}
