// SPDX-License-Identifier: AGPL-3.0-or-later

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::hooks;

/// The custom section a `.wasm` carries its manifest in, as JSON.
pub const SECTION: &str = "cobia:manifest";

/// The custom section name used by extensions built for TinyStream before the Cobia rename.
pub const LEGACY_SECTION: &str = "tinystream:manifest";

/// The `cobia:ext` version this server speaks.
pub const INTERFACES: &str = "0.1.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    #[serde(default)]
    pub capabilities: Capabilities,
    /// The server events it hooks into.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<Subscription>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subscription {
    /// The kind of event, like `imported`.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<Batch>,
}

/// Holds events back and hands them over together: events with the same value in the field `by`
/// wait until none came for `quiet`, or until the first has waited `at_most`. Durations are
/// written like `500ms`, `30s`, `5m` or `1h`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    pub by: String,
    pub quiet: String,
    pub at_most: String,
}

impl Batch {
    pub fn quiet(&self) -> Duration {
        duration(&self.quiet).unwrap_or_default()
    }

    pub fn at_most(&self) -> Duration {
        duration(&self.at_most).unwrap_or_default()
    }

    fn check(&self, kind: &str, fields: &[&str]) -> Result<(), String> {
        if !fields.contains(&self.by.as_str()) {
            return Err(format!(
                "it batches {kind} events by {:?}, but they can only be batched by {}",
                self.by,
                fields.join(", ")
            ));
        }

        let (Some(quiet), Some(at_most)) = (duration(&self.quiet), duration(&self.at_most)) else {
            return Err(format!("its {kind} batch should give durations like `5m` or `30s`"));
        };

        if at_most.is_zero() || quiet > at_most || at_most > Duration::from_secs(24 * 3600) {
            return Err(format!("its {kind} batch should be quiet for no longer than it waits at most, up to 24h"));
        }

        Ok(())
    }
}

fn duration(s: &str) -> Option<Duration> {
    let split = s.find(|c: char| !c.is_ascii_digit())?;
    let n: u64 = s[..split].parse().ok()?;

    match &s[split..] {
        "ms" => Some(Duration::from_millis(n)),
        "s" => Some(Duration::from_secs(n)),
        "m" => Some(Duration::from_secs(n.checked_mul(60)?)),
        "h" => Some(Duration::from_secs(n.checked_mul(3600)?)),
        _ => None,
    }
}

/// What an extension may use, beyond logs, timers and facts about the server, which every
/// extension gets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    /// Hosts it may reach over HTTP: `example.com`, `*.example.com` for any subdomain, or
    /// `setting:<name>` for the host in that setting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub http: Vec<String>,
    /// Hosts it may open WebSocket connections to, written the same way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub websocket: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub store: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub library: bool,
    /// What it may do as a user: `request`, `invite`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub users: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub accounts: bool,
}

/// What an admin allows an extension by installing it: its capabilities, and the kinds of server
/// events it hears about.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Approval {
    #[serde(flatten)]
    pub capabilities: Capabilities,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<String>,
}

impl Approval {
    /// What `self` asks for that `approved` doesn't cover.
    pub fn beyond(&self, approved: &Approval) -> Approval {
        Approval {
            capabilities: self.capabilities.beyond(&approved.capabilities),
            events: self.events.iter().filter(|e| !approved.events.contains(e)).cloned().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.capabilities.is_empty() && self.events.is_empty()
    }

    /// Everything in it, in plain words: its capabilities, then the events it hears about.
    pub fn describe(&self) -> Vec<String> {
        let mut out = self.capabilities.describe();
        out.extend(self.events.iter().map(|kind| hearing(kind)));
        out
    }

    pub fn hears(&self, kind: &str) -> bool {
        self.events.iter().any(|e| e == kind)
    }
}

/// Hearing about a kind of server event, in plain words.
fn hearing(kind: &str) -> String {
    match kind {
        "imported" => "hear when something is added to a library".into(),
        "scan-started" => "hear when a library scan starts".into(),
        "scan-finished" => "hear when a library scan finishes, and what it found".into(),
        "request-created" => "hear about people's requests, and who made them".into(),
        "request-approved" => "hear when a request is approved".into(),
        "request-declined" => "hear when a request is declined".into(),
        other => format!("hear about {other} events"),
    }
}

const KNOWN: [&str; 6] = ["http", "websocket", "store", "library", "users", "accounts"];
const OPERATIONS: [&str; 3] = ["request", "invite", "decide"];

impl Manifest {
    /// Reads a manifest written as one JSON object, or as several one after another, each giving
    /// different keys: the linker joins the parts the SDK's macros write into one section.
    pub fn parse(json: &[u8]) -> Result<Self, String> {
        let mut value = Map::new();
        for part in serde_json::Deserializer::from_slice(json).into_iter::<Value>() {
            let part = part.map_err(|e| format!("its manifest isn't valid JSON: {e}"))?;
            let Value::Object(part) = part else { return Err("its manifest should be a JSON object".into()) };
            for (key, v) in part {
                if value.insert(key.clone(), v).is_some() {
                    return Err(format!("its manifest gives {key} twice"));
                }
            }
        }
        let value = Value::Object(value);

        if let Some(capabilities) = value.get("capabilities").and_then(Value::as_object) {
            Capabilities::check_names(capabilities)?;
        }

        let manifest: Manifest = serde_json::from_value(value).map_err(|e| format!("its manifest is wrong: {e}"))?;
        manifest.check()?;
        Ok(manifest)
    }

    fn check(&self) -> Result<(), String> {
        let id_ok = (3..=64).contains(&self.id.len())
            && self.id.split('.').count() >= 2
            && self.id.split('.').all(|part| {
                !part.is_empty()
                    && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    && !part.starts_with('-')
            });

        if !id_ok {
            return Err(format!(
                "its ID {:?} should look like a reversed domain, like `dev.example.ntfy`, in lowercase",
                self.id
            ));
        }

        let name = self.name.trim();
        if name.is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
            return Err("its name should be 1 to 64 characters".into());
        }

        if self.version.is_empty() || self.version.len() > 32 || self.version.chars().any(char::is_whitespace) {
            return Err(format!("its version {:?} isn't a version", self.version));
        }

        for (i, sub) in self.events.iter().enumerate() {
            let Some((_, fields)) = hooks::KINDS.iter().find(|(kind, _)| *kind == sub.kind) else {
                return Err(format!("it hooks into {:?} events, which Cobia doesn't have", sub.kind));
            };
            if self.events[..i].iter().any(|other| other.kind == sub.kind) {
                return Err(format!("it subscribes to {} events twice", sub.kind));
            }
            if let Some(batch) = &sub.batch {
                batch.check(&sub.kind, fields)?;
            }
        }

        self.capabilities.check()
    }

    pub fn subscription(&self, kind: &str) -> Option<&Subscription> {
        self.events.iter().find(|sub| sub.kind == kind)
    }

    /// What installing it approves: everything it asks for.
    pub fn approval(&self) -> Approval {
        Approval {
            capabilities: self.capabilities.clone(),
            events: self.events.iter().map(|sub| sub.kind.clone()).collect(),
        }
    }
}

impl Capabilities {
    fn check_names(capabilities: &Map<String, Value>) -> Result<(), String> {
        let unknown: Vec<&str> = capabilities.keys().map(String::as_str).filter(|name| !KNOWN.contains(name)).collect();

        if unknown.is_empty() {
            Ok(())
        } else {
            Err(format!("it asks for capabilities this Cobia doesn't know: {}", unknown.join(", ")))
        }
    }

    fn check(&self) -> Result<(), String> {
        for host in self.http.iter().chain(&self.websocket) {
            if !valid_host(host) {
                return Err(format!("{host:?} isn't a host: write `example.com`, `*.example.com` or `setting:<name>`"));
            }
        }

        let unknown: Vec<&str> = self.users.iter().map(String::as_str).filter(|op| !OPERATIONS.contains(op)).collect();

        if !unknown.is_empty() {
            return Err(format!("it asks to do things as a user that Cobia doesn't offer: {}", unknown.join(", ")));
        }

        Ok(())
    }

    /// What `self` asks for that `approved` doesn't cover.
    pub fn beyond(&self, approved: &Capabilities) -> Capabilities {
        let missing = |wanted: &[String], have: &[String]| -> Vec<String> {
            wanted.iter().filter(|w| !have.contains(w)).cloned().collect()
        };

        Capabilities {
            http: missing(&self.http, &approved.http),
            websocket: missing(&self.websocket, &approved.websocket),
            store: self.store && !approved.store,
            library: self.library && !approved.library,
            users: missing(&self.users, &approved.users),
            accounts: self.accounts && !approved.accounts,
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Capabilities::default()
    }

    /// Everything in it, in plain words, like "connect to discord.com".
    pub fn describe(&self) -> Vec<String> {
        let mut out = Vec::new();

        for host in &self.http {
            out.push(format!("connect to {}", place(host)));
        }
        for host in &self.websocket {
            out.push(format!("keep connections open to {}", place(host)));
        }
        if self.store {
            out.push("keep data of its own on this server".into());
        }
        if self.library {
            out.push("look through your libraries".into());
        }
        for op in &self.users {
            out.push(match op.as_str() {
                "request" => "request titles as the people who link their accounts".into(),
                "invite" => "invite people as the people who link their accounts".into(),
                "decide" => "approve and decline requests as the people who link their accounts".into(),
                other => format!("{other} as the people who link their accounts"),
            });
        }
        if self.accounts {
            out.push("link people's accounts elsewhere to theirs here".into());
        }

        out
    }

    /// The capability a `cobia:ext` interface needs, or `None` for ones everyone gets.
    pub fn needed_for(interface: &str) -> Option<&'static str> {
        match interface {
            "http" => Some("http"),
            "websocket" => Some("websocket"),
            "store" => Some("store"),
            "library" => Some("library"),
            "users" => Some("users"),
            "accounts" => Some("accounts"),
            _ => None,
        }
    }

    pub fn has(&self, capability: &str) -> bool {
        match capability {
            "http" => !self.http.is_empty(),
            "websocket" => !self.websocket.is_empty(),
            "store" => self.store,
            "library" => self.library,
            "users" => !self.users.is_empty(),
            "accounts" => self.accounts,
            _ => false,
        }
    }
}

/// A host as the manifest writes it, in plain words.
fn place(host: &str) -> String {
    if let Some(setting) = host.strip_prefix("setting:") {
        let label = setting.replace(['_', '-'], " ");
        let mut chars = label.chars();
        let label: String = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
        format!("the host you enter in {label}")
    } else if let Some(domain) = host.strip_prefix("*.") {
        format!("any host under {domain}")
    } else {
        host.to_string()
    }
}

fn valid_host(host: &str) -> bool {
    if let Some(setting) = host.strip_prefix("setting:") {
        return !setting.is_empty() && setting.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    }

    let name = host.strip_prefix("*.").unwrap_or(host);
    !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !label.starts_with('-')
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

    fn manifest(capabilities: &str) -> Result<Manifest, String> {
        Manifest::parse(
            format!(
                r#"{{"id": "dev.example.bot", "name": "Bot", "version": "1.0.0", "capabilities": {capabilities}}}"#
            )
            .as_bytes(),
        )
    }

    #[test]
    fn reads_a_manifest() {
        let m = manifest(r#"{"http": ["discord.com", "setting:server"], "users": ["invite"], "store": true}"#).unwrap();
        assert_eq!(m.capabilities.http, ["discord.com", "setting:server"]);
        assert!(m.capabilities.store && !m.capabilities.accounts);
    }

    #[test]
    fn joins_a_manifest_written_in_parts() {
        let m = Manifest::parse(
            br#"{"events": [{"type": "imported"}]}{"id": "dev.example.bot", "name": "Bot", "version": "1"}"#,
        )
        .unwrap();
        assert_eq!((m.id.as_str(), m.events[0].kind.as_str()), ("dev.example.bot", "imported"));

        let e = Manifest::parse(br#"{"id": "dev.example.bot", "name": "Bot", "version": "1"}{"name": "Other"}"#)
            .unwrap_err();
        assert!(e.contains("name twice"), "{e}");
        assert!(Manifest::parse(br#"{"id": "dev.example.bot"}[]"#).unwrap_err().contains("JSON object"));
        assert!(Manifest::parse(b"").is_err());
    }

    #[test]
    fn names_unknown_capabilities() {
        let e = manifest(r#"{"http": ["a.com"], "filesystem": true, "raw-sql": true}"#).unwrap_err();
        assert!(e.contains("filesystem, raw-sql"), "{e}");

        let e = manifest(r#"{"users": ["invite", "delete"]}"#).unwrap_err();
        assert!(e.contains("delete"), "{e}");
    }

    #[test]
    fn refuses_odd_ids_and_hosts() {
        let e = Manifest::parse(br#"{"id": "Bot", "name": "Bot", "version": "1"}"#).unwrap_err();
        assert!(e.contains("reversed domain"), "{e}");
        assert!(manifest(r#"{"http": ["https://a.com/x"]}"#).is_err());
        assert!(manifest(r#"{"http": ["setting:"]}"#).is_err());
    }

    #[test]
    fn says_what_approval_is_missing() {
        let wanted = manifest(r#"{"http": ["a.com", "b.com"], "accounts": true}"#).unwrap().capabilities;
        let approved = Capabilities { http: vec!["a.com".into()], ..Default::default() };
        assert_eq!(
            wanted.beyond(&approved).describe(),
            ["connect to b.com", "link people's accounts elsewhere to theirs here"]
        );
        assert!(wanted.beyond(&wanted).is_empty());
    }

    #[test]
    fn says_what_it_asks_for_in_plain_words() {
        let wanted = manifest(
            r#"{"http": ["discord.com", "setting:server_url"], "websocket": ["*.discord.gg"], "store": true,
                "library": true, "users": ["request", "invite"]}"#,
        )
        .unwrap()
        .capabilities;

        assert_eq!(
            wanted.describe(),
            [
                "connect to discord.com",
                "connect to the host you enter in Server url",
                "keep connections open to any host under discord.gg",
                "keep data of its own on this server",
                "look through your libraries",
                "request titles as the people who link their accounts",
                "invite people as the people who link their accounts",
            ]
        );
    }

    #[test]
    fn approves_events_with_capabilities() {
        let m = Manifest::parse(
            br#"{"id": "dev.example.bot", "name": "Bot", "version": "1", "capabilities": {"store": true},
                "events": [{"type": "imported"}, {"type": "request-created"}]}"#,
        )
        .unwrap();
        let approval = m.approval();
        assert_eq!(
            approval.describe(),
            [
                "keep data of its own on this server",
                "hear when something is added to a library",
                "hear about people's requests, and who made them",
            ]
        );

        let before = Approval { capabilities: m.capabilities.clone(), events: vec!["imported".into()] };
        assert_eq!(approval.beyond(&before).describe(), ["hear about people's requests, and who made them"]);
        assert!(
            approval.beyond(&approval).is_empty() && approval.hears("imported") && !before.hears("request-created")
        );

        // Approvals from before events were approved read as none.
        let old: Approval = serde_json::from_str(r#"{"store": true}"#).unwrap();
        assert!(old.capabilities.store && old.events.is_empty());
        assert_eq!(
            serde_json::to_value(&approval).unwrap()["events"],
            serde_json::json!(["imported", "request-created"])
        );
    }

    #[test]
    fn reads_subscriptions() {
        let m = Manifest::parse(
            br#"{"id": "dev.example.bot", "name": "Bot", "version": "1", "events": [
                {"type": "imported", "batch": {"by": "item", "quiet": "5m", "at_most": "30m"}},
                {"type": "request-created"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(m.events[0].batch.as_ref().unwrap().by, "item");
        assert_eq!(m.events[1].kind, "request-created");
        assert_eq!(duration("30m"), Some(Duration::from_secs(1800)));
        assert_eq!(duration("250ms"), Some(Duration::from_millis(250)));
    }

    #[test]
    fn refuses_odd_subscriptions() {
        let events = |events: &str| {
            Manifest::parse(
                format!(r#"{{"id": "dev.example.bot", "name": "Bot", "version": "1", "events": {events}}}"#).as_bytes(),
            )
            .unwrap_err()
        };

        assert!(events(r#"[{"type": "exploded"}]"#).contains("exploded"));
        assert!(events(r#"[{"type": "imported"}, {"type": "imported"}]"#).contains("twice"));
        let e = events(r#"[{"type": "imported", "batch": {"by": "episodes", "quiet": "1m", "at_most": "5m"}}]"#);
        assert!(e.contains("library, show, item"), "{e}");
        let e = events(r#"[{"type": "imported", "batch": {"by": "item", "quiet": "5 min", "at_most": "5m"}}]"#);
        assert!(e.contains("durations"), "{e}");
        let e = events(r#"[{"type": "imported", "batch": {"by": "item", "quiet": "1h", "at_most": "5m"}}]"#);
        assert!(e.contains("no longer"), "{e}");
    }

    #[test]
    fn matches_hosts() {
        assert!(host_matches("discord.com", "Discord.com"));
        assert!(!host_matches("discord.com", "gateway.discord.com"));
        assert!(host_matches("*.discord.gg", "gateway.discord.gg"));
        assert!(!host_matches("*.discord.gg", "discord.gg"));
        assert!(!host_matches("*.discord.gg", "evildiscord.gg"));
    }
}
