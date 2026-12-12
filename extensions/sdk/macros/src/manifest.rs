// SPDX-License-Identifier: MPL-2.0

//! The manifest, from `Cargo.toml`: name, version, license, description and authors from
//! `[package]`, the ID and capabilities from `[package.metadata.tinystream]`.

use std::path::PathBuf;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use serde_json::json;
use syn::{Error, LitByteStr, Result};
use tinystream_ext_protocol::WHERE;
use tinystream_ext_protocol::manifest::{Manifest, SECTION};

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

    let mut capabilities = metadata.clone();
    let id = capabilities
        .remove("id")
        .ok_or_else(|| fail(format!("give the extension an ID in {WHERE}, like `id = \"dev.example.ntfy\"`")))?;
    let name =
        capabilities.remove("name").unwrap_or_else(|| toml::Value::String(env("CARGO_PKG_NAME").unwrap_or_default()));
    let authors: Vec<_> = env("CARGO_PKG_AUTHORS")
        .unwrap_or_default()
        .split(':')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(String::from)
        .collect();
    let json = json!({
        "id": id,
        "name": name,
        "version": env("CARGO_PKG_VERSION").unwrap_or_default(),
        "authors": authors,
        "license": env("CARGO_PKG_LICENSE"),
        "description": env("CARGO_PKG_DESCRIPTION"),
        "capabilities": capabilities,
    });
    let manifest = Manifest::parse(json.to_string().as_bytes()).map_err(|e| fail(format!("{WHERE}: {e}")))?;
    serde_json::to_string(&manifest).map_err(fail)
}

/// A part of the manifest, embedded in the component's `tinystream:manifest` section. The linker
/// joins the parts each `#[export]` writes, and tinystream reads them as one manifest.
pub fn section(json: &str) -> TokenStream {
    let bytes = LitByteStr::new(json.as_bytes(), Span::call_site());
    let len = json.len();
    quote! {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            #[unsafe(link_section = #SECTION)]
            static MANIFEST: [u8; #len] = *#bytes;
        };
    }
}
