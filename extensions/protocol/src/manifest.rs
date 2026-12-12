// SPDX-License-Identifier: MPL-2.0

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const SECTION: &str = "tinystream:manifest";

macro_rules! names {
    ($name:ident { $($variant:ident => $wire:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $wire)] $variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $wire),+ }
            }

            pub const fn variant(self) -> &'static str {
                match self { $(Self::$variant => stringify!($variant)),+ }
            }
        }
    };
}

names!(EventKind {
    Imported => "imported",
    ScanStarted => "scan-started",
    ScanFinished => "scan-finished",
    RequestCreated => "request-created",
    RequestApproved => "request-approved",
    RequestDeclined => "request-declined",
});

names!(BatchBy { Library => "library", Show => "show", Item => "item", User => "user" });

impl BatchBy {
    pub fn key(self, kind: &str, value: &Value) -> String {
        format!("{kind}:{}={value}", self.as_str())
    }
}

impl EventKind {
    pub fn batch_fields(self) -> &'static [BatchBy] {
        use BatchBy::*;
        match self {
            Self::Imported => &[Library, Show, Item],
            Self::ScanStarted | Self::ScanFinished => &[Library],
            Self::RequestCreated | Self::RequestApproved | Self::RequestDeclined => &[Library, User],
        }
    }

    pub fn field(self, name: &str) -> Result<BatchBy, String> {
        let fields = self.batch_fields();
        fields.iter().copied().find(|f| f.as_str() == name).ok_or_else(|| {
            let names = fields.iter().map(|f| f.as_str()).collect::<Vec<_>>().join(", ");
            format!("{} events can only be batched by {names}, not {name:?}", self.as_str())
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    #[serde(default)]
    pub capabilities: Capabilities,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<Subscription>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subscription {
    #[serde(rename = "type")]
    pub kind: EventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<Batch>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    pub by: BatchBy,
    pub quiet: String,
    pub at_most: String,
}

pub fn duration(text: &str) -> Option<Duration> {
    let split = text.find(|c: char| !c.is_ascii_digit())?;
    let n: u64 = text[..split].parse().ok()?;
    match &text[split..] {
        "ms" => Some(Duration::from_millis(n)),
        "s" => Some(Duration::from_secs(n)),
        "m" => Some(Duration::from_secs(n.checked_mul(60)?)),
        "h" => Some(Duration::from_secs(n.checked_mul(3600)?)),
        _ => None,
    }
}

impl Batch {
    pub fn window(&self) -> Result<(Duration, Duration), String> {
        let (Some(quiet), Some(limit)) = (duration(&self.quiet), duration(&self.at_most)) else {
            return Err("write durations like `500ms`, `30s`, `5m` or `1h`".into());
        };
        if limit.is_zero() || quiet > limit || limit > Duration::from_secs(24 * 3600) {
            return Err("a batch waits at most up to 24h, and is quiet for no longer than that".into());
        }
        Ok((quiet, limit))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Capabilities {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub http: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub websocket: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub users: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub store: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub library: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub accounts: bool,
}

impl Capabilities {
    pub const NAMES: &'static [&'static str] = &["accounts", "http", "library", "store", "users", "websocket"];

    pub fn list(&self, name: &str) -> Option<&[String]> {
        match name {
            "http" => Some(&self.http),
            "websocket" => Some(&self.websocket),
            "users" => Some(&self.users),
            _ => None,
        }
    }

    pub fn has(&self, name: &str) -> bool {
        match name {
            "store" => self.store,
            "library" => self.library,
            "accounts" => self.accounts,
            _ => self.list(name).is_some_and(|values| !values.is_empty()),
        }
    }
}

fn valid_host(host: &str) -> bool {
    if let Some(setting) = host.strip_prefix("setting:") {
        return !setting.is_empty() && setting.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    }
    let name = host.strip_prefix("*.").unwrap_or(host);
    name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

impl Manifest {
    /// Each export contributes an object. The linker concatenates them without a separator.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut object = Map::new();
        for part in serde_json::Deserializer::from_slice(bytes).into_iter::<Value>() {
            let Value::Object(fields) = part.map_err(|e| format!("its manifest isn't valid JSON: {e}"))? else {
                return Err("its manifest should be a JSON object".into());
            };
            for (key, value) in fields {
                if object.insert(key.clone(), value).is_some() {
                    return Err(format!("its manifest gives {key} twice"));
                }
            }
        }
        if let Some(Value::Object(caps)) = object.get("capabilities") {
            let unknown: Vec<_> =
                caps.keys().map(String::as_str).filter(|k| !Capabilities::NAMES.contains(k)).collect();
            if !unknown.is_empty() {
                return Err(format!("it asks for capabilities this tinystream doesn't know: {}", unknown.join(", ")));
            }
        }
        let manifest: Self =
            serde_json::from_value(Value::Object(object)).map_err(|e| format!("its manifest is wrong: {e}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), String> {
        let id = &self.id;
        if !(3..=64).contains(&id.len())
            || !id.contains('.')
            || !id.split('.').all(|part| {
                !part.is_empty()
                    && !part.starts_with('-')
                    && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            })
        {
            return Err(format!(
                "its ID {id:?} should look like a reversed domain, like `dev.example.ntfy`, in lowercase"
            ));
        }
        let name = self.name.trim();
        if !(1..=64).contains(&name.len()) || name.chars().any(char::is_control) {
            return Err("its name should be 1 to 64 characters".into());
        }
        if !(1..=32).contains(&self.version.len()) || self.version.chars().any(char::is_whitespace) {
            return Err(format!("its version {:?} isn't a version", self.version));
        }
        for (i, event) in self.events.iter().enumerate() {
            if self.events[..i].iter().any(|e| e.kind == event.kind) {
                return Err(format!("it subscribes to {} events twice", event.kind.as_str()));
            }
            if let Some(batch) = &event.batch {
                event.kind.field(batch.by.as_str())?;
                batch.window()?;
            }
        }
        let caps = &self.capabilities;
        for host in caps.http.iter().chain(&caps.websocket) {
            if !valid_host(host) {
                return Err(format!("{host:?} isn't a host: write `example.com`, `*.example.com` or `setting:<name>`"));
            }
        }
        for op in &caps.users {
            if !matches!(op.as_str(), "request" | "invite" | "decide") {
                return Err(format!("it asks to do something as a user that tinystream doesn't offer: {op}"));
            }
        }
        Ok(())
    }

    pub fn subscription(&self, kind: &str) -> Option<&Subscription> {
        self.events.iter().find(|s| s.kind.as_str() == kind)
    }
}

#[cfg(feature = "wasm")]
pub fn read_manifest(wasm: &[u8]) -> Result<Manifest, String> {
    use wasmparser::{Encoding, Parser, Payload};

    let mut bytes = None;
    for (index, payload) in Parser::new(0).parse_all(wasm).enumerate() {
        let payload = payload.map_err(|e| format!("it isn't a WebAssembly file: {e}"))?;
        match payload {
            Payload::Version { encoding: Encoding::Module, .. } if index == 0 => {
                return Err("it's a WebAssembly module, not a component; build it for wasm32-wasip2".into());
            },
            Payload::CustomSection(section) if section.name() == SECTION => {
                if bytes.replace(section.data()).is_some() {
                    return Err("it has more than one manifest".into());
                }
            },
            _ => {},
        }
    }
    Manifest::parse(bytes.ok_or_else(|| format!("it has no manifest (a `{SECTION}` custom section)"))?)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_listed_batch_fields_are_accepted() {
        for kind in EventKind::ALL {
            for field in BatchBy::ALL {
                let value = json!({
                    "id": "test.host", "name": "Host", "version": "1",
                    "events": [{"type": kind, "batch": {"by": field, "quiet": "500ms", "at_most": "24h"}}],
                });
                let result = Manifest::parse(value.to_string().as_bytes());
                assert_eq!(result.is_ok(), kind.batch_fields().contains(field), "{kind:?} by {field:?}");
            }
            assert!(kind.field("missing").is_err());
        }
    }

    #[test]
    fn batch_keys_preserve_types_and_escape_values() {
        let key = |value| BatchBy::Library.key("request-created", &value);
        assert_ne!(key(Value::Null), key(json!("null")));
        assert_eq!(key(json!("a\"b")), r#"request-created:library="a\"b""#);
    }

    #[test]
    fn refuses_excessive_or_overflowing_windows() {
        for at_most in ["0s", "499ms", "25h", "18446744073709551615h"] {
            let batch = Batch { by: BatchBy::Item, quiet: "500ms".into(), at_most: at_most.into() };
            assert!(batch.window().is_err(), "{at_most}");
        }
    }
}
