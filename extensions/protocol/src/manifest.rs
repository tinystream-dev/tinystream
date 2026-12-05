// SPDX-License-Identifier: MPL-2.0

//! What a manifest's ID and hosts may look like.

/// Whether `id` looks like a reversed domain in lowercase, like `dev.example.ntfy`.
pub fn valid_id(id: &str) -> bool {
    (3..=64).contains(&id.len())
        && id.split('.').count() >= 2
        && id.split('.').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// Whether `host` is one an extension may ask to reach: `example.com`, `*.example.com` for any
/// subdomain, or `setting:<name>` for the host in one of its settings.
pub fn valid_host(host: &str) -> bool {
    if let Some(setting) = host.strip_prefix("setting:") {
        return !setting.is_empty() && setting.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    }

    let name = host.strip_prefix("*.").unwrap_or(host);
    !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// Whether `pattern`, written as in the manifest but with any `setting:` already replaced, covers
/// `host`.
pub fn host_matches(pattern: &str, host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();

    match pattern.strip_prefix("*.") {
        Some(domain) => host.strip_suffix(&domain.to_ascii_lowercase()).is_some_and(|rest| rest.ends_with('.')),
        None => host == pattern.to_ascii_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_reversed_domains() {
        assert!(valid_id("dev.example.ntfy"));
        assert!(!valid_id("ntfy"));
        assert!(!valid_id("Dev.Example"));
        assert!(!valid_id("dev..ntfy"));
        assert!(!valid_id("dev.-ntfy"));
    }

    #[test]
    fn hosts_are_names_wildcards_or_settings() {
        assert!(valid_host("ntfy.sh"));
        assert!(valid_host("*.example.com"));
        assert!(valid_host("setting:server"));
        assert!(!valid_host("setting:"));
        assert!(!valid_host("https://ntfy.sh"));
        assert!(!valid_host(&"a.".repeat(130)));
    }

    #[test]
    fn wildcards_cover_subdomains_only() {
        assert!(host_matches("*.example.com", "api.example.com"));
        assert!(!host_matches("*.example.com", "example.com"));
        assert!(!host_matches("*.example.com", "badexample.com"));
        assert!(host_matches("Example.com", "example.com."));
    }
}
