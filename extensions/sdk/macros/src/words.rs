// SPDX-License-Identifier: MPL-2.0

//! Turning Rust names and doc comments into what people read.

use syn::{Attribute, Expr, Lit, Meta};

/// The doc comment on an item, with its lines joined, or `None` without one.
pub fn doc(attrs: &[Attribute]) -> Option<String> {
    let lines: Vec<String> = attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .filter_map(|a| match &a.meta {
            Meta::NameValue(nv) => match &nv.value {
                Expr::Lit(lit) => match &lit.lit {
                    Lit::Str(s) => Some(s.value().trim().to_string()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        })
        .collect();

    let mut text = String::new();
    for line in lines {
        if line.is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
        } else {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push(' ');
            }
            text.push_str(&line);
        }
    }
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

const SHOUTED: [&str; 8] = ["api", "id", "ip", "url", "http", "https", "dns", "tls"];

/// A `snake_case` or `CamelCase` name as a label, like "API token" for `api_token`.
pub fn label(name: &str) -> String {
    let words = split(name);
    let words: Vec<String> = words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let lower = w.to_lowercase();
            if SHOUTED.contains(&lower.as_str()) {
                lower.to_uppercase()
            } else if i == 0 {
                let mut chars = lower.chars();
                chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
            } else {
                lower
            }
        })
        .collect();
    words.join(" ")
}

/// A `snake_case` or `CamelCase` name in `kebab-case`.
pub fn kebab(name: &str) -> String {
    split(name).iter().map(|w| w.to_lowercase()).collect::<Vec<_>>().join("-")
}

fn split(name: &str) -> Vec<String> {
    let name = name.strip_prefix("r#").unwrap_or(name);
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;

    for c in name.chars() {
        if c == '_' || c == '-' {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            previous_lower = false;
            continue;
        }
        if c.is_uppercase() && previous_lower && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        previous_lower = c.is_lowercase() || c.is_ascii_digit();
        word.push(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}
