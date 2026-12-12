// SPDX-License-Identifier: AGPL-3.0-or-later

use serde::{Deserialize, Serialize};
#[cfg(all(test, feature = "extensions"))]
pub use tinystream_ext_protocol::manifest::SECTION;
pub use tinystream_ext_protocol::manifest::{Capabilities, Manifest};

pub const INTERFACES: &str = "0.1.0";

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

impl From<&Manifest> for Approval {
    fn from(manifest: &Manifest) -> Self {
        Self {
            capabilities: manifest.capabilities.clone(),
            events: manifest.events.iter().map(|sub| sub.kind.as_str().to_string()).collect(),
        }
    }
}

trait CapabilityApproval {
    fn beyond(&self, approved: &Self) -> Self;
    fn is_empty(&self) -> bool;
    fn describe(&self) -> Vec<String>;
}

impl CapabilityApproval for Capabilities {
    /// What `self` asks for that `approved` doesn't cover.
    fn beyond(&self, approved: &Capabilities) -> Capabilities {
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

    fn is_empty(&self) -> bool {
        *self == Capabilities::default()
    }

    /// Everything in it, in plain words, like "connect to discord.com".
    fn describe(&self) -> Vec<String> {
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tinystream_ext_protocol::host_matches;
    use tinystream_ext_protocol::manifest::duration;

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
        let approval = Approval::from(&m);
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
        assert_eq!(m.events[0].batch.as_ref().unwrap().by.as_str(), "item");
        assert_eq!(m.events[1].kind.as_str(), "request-created");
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
        let e = events(r#"[{"type": "imported", "batch": {"by": "user", "quiet": "1m", "at_most": "5m"}}]"#);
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
