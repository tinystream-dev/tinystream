// SPDX-License-Identifier: MPL-2.0

use std::time::Duration;

use serde_json::{Map, Value};
use url::Url;

pub mod manifest;
#[cfg(feature = "wasm")]
pub mod signing;

pub const PUBLIC_KEY_LEN: usize = 32;
pub const WHERE: &str = "[package.metadata.tinystream] in Cargo.toml";

#[derive(Debug, Clone)]
pub struct Retry {
    pub first: Duration,
    pub longest: Duration,
    pub until: Duration,
}

impl Default for Retry {
    fn default() -> Self {
        Self {
            first: Duration::from_secs(10),
            longest: Duration::from_secs(3600),
            until: Duration::from_secs(24 * 3600),
        }
    }
}

impl Retry {
    pub fn delay(&self, previous_attempts: u32) -> Duration {
        self.first.saturating_mul(1 << previous_attempts.min(20)).min(self.longest)
    }
}

pub fn valid_invite(uses: i64, hours: i64) -> bool {
    (1..=1000).contains(&uses) && (1..=8760).contains(&hours)
}

pub fn valid_identity(id: &str, name: &str) -> bool {
    const LIMIT: usize = 256;
    !id.is_empty() && id.len() <= LIMIT && !name.trim().is_empty() && name.len() <= LIMIT
}

pub fn resolve<'a>(patterns: impl IntoIterator<Item = &'a str>, settings: &Map<String, Value>) -> Vec<String> {
    patterns
        .into_iter()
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

pub fn allowed(hosts: &[String], url: &Url) -> bool {
    url.host_str().is_some_and(|host| hosts.iter().any(|p| host_matches(p, host.trim_matches(['[', ']']))))
}

pub fn host_matches(pattern: &str, host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    match pattern.strip_prefix("*.") {
        Some(domain) => host.strip_suffix(&domain.to_ascii_lowercase()).is_some_and(|rest| rest.ends_with('.')),
        None => host == pattern.to_ascii_lowercase(),
    }
}

/// Bridge generated WIT enums, with exhaustive matching on the source.
#[macro_export]
macro_rules! mirror_enum {
    ($from:path => $to:path { $($variant:ident $(($value:ident))?),+ $(,)? }) => {
        impl From<$from> for $to {
            fn from(value: $from) -> Self {
                use $from as Source;
                match value {
                    $(Source::$variant $(($value))? => Self::$variant $(($value.into()))?),+
                }
            }
        }
    };
}

/// Destructure every field so adding a field on either side fails at compile time.
#[macro_export]
macro_rules! mirror_record {
    ($from:path => $to:path { $($field:ident),+ $(,)? }) => {
        impl From<$from> for $to {
            fn from(value: $from) -> Self {
                use $from as Source;
                let Source { $($field),+ } = value;
                Self { $($field: $field.into()),+ }
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn resolves_only_configured_hosts() {
        let settings = json!({"base": " https://example.com:8443/path ", "empty": "", "bare": "test.example"});
        let hosts = resolve(
            ["setting:base", "setting:empty", "setting:missing", "setting:bare", "*.example.net"],
            settings.as_object().unwrap(),
        );
        assert_eq!(hosts, ["example.com", "test.example", "*.example.net"]);
        assert!(allowed(&hosts, &Url::parse("https://a.example.net./").unwrap()));
        assert!(!allowed(&hosts, &Url::parse("https://example.net/").unwrap()));
    }

    #[test]
    fn retry_delay_is_bounded() {
        let retry = Retry::default();
        assert_eq!(retry.delay(0), retry.first);
        assert_eq!(retry.delay(1), retry.first * 2);
        assert_eq!(retry.delay(u32::MAX), retry.longest);
    }

    #[test]
    fn checks_limits_at_the_boundary() {
        assert!(valid_invite(1000, 8760));
        assert!(!valid_invite(0, 1));
        assert!(!valid_invite(1, 8761));
        assert!(valid_identity("id", &"é".repeat(128)));
        assert!(!valid_identity("id", &"é".repeat(129)));
        assert!(!valid_identity("id", " "));
    }
}
