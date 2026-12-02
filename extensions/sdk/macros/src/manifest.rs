// SPDX-License-Identifier: MPL-2.0

//! The manifest, from `Cargo.toml`: name, version, license, description and authors from
//! `[package]`, the ID and capabilities from `[package.metadata.tinystream]`.

use std::path::PathBuf;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use serde_json::{Map, Value, json};
use syn::{Error, LitByteStr, Result};

const WHERE: &str = "[package.metadata.tinystream] in Cargo.toml";

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn fail(message: impl std::fmt::Display) -> Error {
    Error::new(Span::call_site(), message)
}

/// Where the extension's `Cargo.toml` is.
pub fn path() -> Result<PathBuf> {
    let dir = env("CARGO_MANIFEST_DIR").ok_or_else(|| fail("build extensions with cargo"))?;
    Ok(PathBuf::from(dir).join("Cargo.toml"))
}

/// The extension's manifest, as JSON.
pub fn read() -> Result<String> {
    let path = path()?;
    let text = std::fs::read_to_string(&path).map_err(|e| fail(format!("can't read {}: {e}", path.display())))?;
    let toml: toml::Table = text.parse().map_err(|e| fail(format!("can't read {}: {e}", path.display())))?;

    let metadata = toml
        .get("package")
        .and_then(|p| p.get("metadata"))
        .and_then(|m| m.get("tinystream"))
        .and_then(|t| t.as_table())
        .ok_or_else(|| fail(format!("give the extension an ID in {WHERE}, like `id = \"dev.example.ntfy\"`")))?;

    let mut manifest = Map::new();
    let mut capabilities = Map::new();

    for (key, value) in metadata {
        match key.as_str() {
            "id" => {
                let id = value.as_str().ok_or_else(|| fail(format!("the `id` in {WHERE} should be text")))?;
                check_id(id)?;
                manifest.insert("id".into(), json!(id));
            },
            "name" => {
                let name = value.as_str().ok_or_else(|| fail(format!("the `name` in {WHERE} should be text")))?;
                manifest.insert("name".into(), json!(name));
            },
            "http" | "websocket" => {
                let hosts = strings(key, value)?;
                for host in &hosts {
                    check_host(key, host)?;
                }
                capabilities.insert(key.clone(), json!(hosts));
            },
            "users" => {
                let operations = strings(key, value)?;
                if let Some(odd) = operations.iter().find(|op| !matches!(op.as_str(), "request" | "invite" | "decide"))
                {
                    return Err(fail(format!(
                        "`users` in {WHERE} lists what the extension does as a user, `request`, `invite` or `decide`, not {odd:?}"
                    )));
                }
                capabilities.insert(key.clone(), json!(operations));
            },
            "store" | "library" | "accounts" => {
                let on = value.as_bool().ok_or_else(|| fail(format!("`{key}` in {WHERE} should be true or false")))?;
                if on {
                    capabilities.insert(key.clone(), json!(true));
                }
            },
            other => {
                return Err(fail(format!(
                    "{WHERE} has `{other}`, but takes `id`, `name`, and the capabilities `http`, `websocket`, \
                     `store`, `library`, `users` and `accounts`"
                )));
            },
        }
    }

    if !manifest.contains_key("id") {
        return Err(fail(format!("give the extension an ID in {WHERE}, like `id = \"dev.example.ntfy\"`")));
    }
    if !manifest.contains_key("name") {
        manifest.insert("name".into(), json!(env("CARGO_PKG_NAME").unwrap_or_default()));
    }
    manifest.insert("version".into(), json!(env("CARGO_PKG_VERSION").unwrap_or_default()));
    if let Some(description) = env("CARGO_PKG_DESCRIPTION") {
        manifest.insert("description".into(), json!(description));
    }
    if let Some(license) = env("CARGO_PKG_LICENSE") {
        manifest.insert("license".into(), json!(license));
    }
    if let Some(authors) = env("CARGO_PKG_AUTHORS") {
        let authors: Vec<&str> = authors.split(':').map(str::trim).filter(|a| !a.is_empty()).collect();
        manifest.insert("authors".into(), json!(authors));
    }
    manifest.insert("capabilities".into(), Value::Object(capabilities));

    Ok(Value::Object(manifest).to_string())
}

fn strings(key: &str, value: &toml::Value) -> Result<Vec<String>> {
    let odd = || fail(format!("`{key}` in {WHERE} should be a list of text"));
    let list = value.as_array().ok_or_else(odd)?;
    list.iter().map(|v| v.as_str().map(String::from).ok_or_else(odd)).collect()
}

fn check_id(id: &str) -> Result<()> {
    let ok = (3..=64).contains(&id.len())
        && id.split('.').count() >= 2
        && id.split('.').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        });

    if ok {
        Ok(())
    } else {
        Err(fail(format!("the ID {id:?} should look like a reversed domain, like `dev.example.ntfy`, in lowercase")))
    }
}

fn check_host(key: &str, host: &str) -> Result<()> {
    let ok = if let Some(setting) = host.strip_prefix("setting:") {
        !setting.is_empty() && setting.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    } else {
        let name = host.strip_prefix("*.").unwrap_or(host);
        !name.is_empty()
            && name.split('.').all(|label| {
                !label.is_empty()
                    && !label.starts_with('-')
                    && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
    };

    if ok {
        Ok(())
    } else {
        Err(fail(format!(
            "{host:?} in `{key}` isn't a host: write `example.com`, `*.example.com` for any subdomain, or \
             `setting:<name>` for the host in a setting"
        )))
    }
}

/// A part of the manifest, embedded in the component's `tinystream:manifest` section. The linker
/// joins the parts each `#[export]` writes, and tinystream reads them as one manifest.
pub fn section(json: &str) -> TokenStream {
    let bytes = LitByteStr::new(json.as_bytes(), Span::call_site());
    let len = json.len();
    quote! {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            #[unsafe(link_section = "tinystream:manifest")]
            static MANIFEST: [u8; #len] = *#bytes;
        };
    }
}
