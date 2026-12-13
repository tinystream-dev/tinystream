// SPDX-License-Identifier: AGPL-3.0-or-later

//! The views extensions show in tinystream's clients, built only from tinystream's components.

use std::collections::HashSet;

use serde_json::Value;
use url::Url;

use super::forms::{self, Field, Kind};

const MOST_NODES: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Normal,
    Primary,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Component {
    Section { title: Option<String>, description: Option<String> },
    List,
    Row { label: String, detail: Option<String> },
    Text(String),
    Notice { level: NoticeLevel, text: String },
    Button { label: String, action: String, style: ButtonStyle },
    Input { field: Field, value: Option<Value> },
}

/// A node of a view, which is a flat list: `parent` is the index of the node it sits in.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub parent: Option<u32>,
    pub component: Component,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Refresh,
    Replace(Vec<Node>),
    Navigate(String),
    Toast(String),
}

/// Checks a view an extension made: each node sits in one before it that can hold others, and
/// its inputs are fields of their own that show no secrets. Errors are meant for the admin.
pub fn check(view: &[Node], libraries: &[String]) -> Result<(), String> {
    if view.len() > MOST_NODES {
        return Err(format!("its view has more than {MOST_NODES} parts"));
    }

    let mut inputs = HashSet::new();
    for (i, node) in view.iter().enumerate() {
        if let Some(parent) = node.parent {
            let holder = view.get(parent as usize).filter(|_| (parent as usize) < i);
            match holder.map(|p| &p.component) {
                Some(Component::Section { .. } | Component::List | Component::Row { .. }) => {},
                Some(_) => return Err(format!("part {i} of its view sits in part {parent}, which can't hold others")),
                None => {
                    return Err(format!("part {i} of its view sits in part {parent}, which doesn't come before it"));
                },
            }
        }

        if let Component::Input { field, value } = &node.component {
            if !inputs.insert(field.name.as_str()) {
                return Err(format!("its view has two inputs called {}", field.name));
            }
            forms::check_form(std::slice::from_ref(field), libraries)?;
            match value {
                Some(_) if field.kind == Kind::Secret => {
                    return Err(format!("its view shows the secret input {}'s value", field.name));
                },
                Some(value) => forms::check_value(field, value, libraries)
                    .map_err(|e| format!("its view's input {} is wrong: {e}", field.name))?,
                None => {},
            }
        }
    }

    Ok(())
}

pub fn validate_navigate_target(to: &str) -> Result<(), String> {
    let invalid = || "its navigate target must be an internal path or an http/https URL".to_string();

    if to.is_empty() || to != to.trim() || to.chars().any(char::is_control) {
        return Err(invalid());
    }

    if to.starts_with('/') {
        if to.starts_with("//") || to.starts_with("/\\") {
            return Err(invalid());
        }
        return Ok(());
    }

    let url = Url::parse(to).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err(invalid());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn node(parent: Option<u32>, component: Component) -> Node {
        Node { parent, component }
    }

    fn input(name: &str, kind: Kind, value: Option<Value>) -> Component {
        let field = Field { name: name.into(), label: name.into(), help: None, kind, default: None, required: false };
        Component::Input { field, value }
    }

    #[test]
    fn takes_a_view() {
        let view = [
            node(None, Component::Section { title: Some("Discord".into()), description: None }),
            node(Some(0), Component::List),
            node(Some(1), Component::Row { label: "Linked as".into(), detail: Some("alice".into()) }),
            node(
                Some(2),
                Component::Button { label: "Unlink".into(), action: "unlink".into(), style: ButtonStyle::Danger },
            ),
            node(Some(0), input("dms", Kind::Toggle, Some(json!(true)))),
        ];
        check(&view, &[]).unwrap();
    }

    #[test]
    fn refuses_odd_views() {
        let text = || Component::Text("hi".into());
        let e = check(&[node(Some(0), text())], &[]).unwrap_err();
        assert!(e.contains("doesn't come before it"), "{e}");
        let e = check(&[node(None, text()), node(Some(0), text())], &[]).unwrap_err();
        assert!(e.contains("can't hold others"), "{e}");
        let e = check(&[node(None, input("token", Kind::Secret, Some(json!("hunter2"))))], &[]).unwrap_err();
        assert!(e.contains("secret"), "{e}");
        let e = check(&[node(None, input("n", Kind::Toggle, Some(json!("yes"))))], &[]).unwrap_err();
        assert!(e.contains("on or off"), "{e}");
        let twice = [node(None, input("a", Kind::Text, None)), node(None, input("a", Kind::Text, None))];
        assert!(check(&twice, &[]).unwrap_err().contains("two inputs"));
    }

    #[test]
    fn validates_navigate_targets() {
        for valid in [
            "/",
            "/requests",
            "/requests/42?tab=pending#top",
            "http://example.com",
            "https://example.com/auth?code=123#done",
            "http://localhost:8080/callback",
        ] {
            validate_navigate_target(valid).unwrap_or_else(|e| panic!("expected {valid:?} to be valid, got: {e}"));
        }

        for invalid in [
            "",
            "   ",
            " /requests",
            "/requests ",
            " https://example.com",
            "https://example.com ",
            "/requests\nfoo",
            "/requests\x00",
            "/requests\x7f",
            "https://example.com/\r\nfoo",
            "//evil.example",
            "//evil.example/path",
            "/\\evil.example",
            "/\\evil.example/path",
            "javascript:alert(1)",
            "JAVASCRIPT:alert(1)",
            "java\tscript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "file:///etc/passwd",
            "relative/path",
            "not a url",
            "https://",
        ] {
            assert!(validate_navigate_target(invalid).is_err(), "expected {invalid:?} to be rejected");
        }
    }
}
