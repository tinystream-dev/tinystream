// SPDX-License-Identifier: MPL-2.0

use ring::digest::{Context, SHA256};
use ring::signature::{Ed25519KeyPair, KeyPair};
use wasm_encoder::{CustomSection, Section};
use wasmparser::BinaryReader;

use super::PUBLIC_KEY_LEN;

pub const SECTION: &str = "tinystream:signature";
const CONTEXT: &[u8] = b"tinystream extension\0";
const VERSION: u8 = 1;
const ED25519: u8 = 1;
const SIGNATURE_LEN: usize = 64;
const HEADER_LEN: usize = 8;

pub struct Signature<'a> {
    pub key: &'a [u8],
    pub signature: &'a [u8],
}

impl<'a> Signature<'a> {
    fn parse(data: &'a [u8]) -> Result<Self, String> {
        if let [VERSION, ED25519, payload @ ..] = data
            && payload.len() == PUBLIC_KEY_LEN + SIGNATURE_LEN
        {
            let (key, signature) = payload.split_at(PUBLIC_KEY_LEN);
            Ok(Self { key, signature })
        } else {
            Err("it carries a signature this tinystream can't read".into())
        }
    }

    fn encode(&self) -> Vec<u8> {
        [&[VERSION, ED25519], self.key, self.signature].concat()
    }
}

pub struct Signed<'a> {
    pub message: Vec<u8>,
    pub signatures: Vec<Signature<'a>>,
}

impl<'a> Signed<'a> {
    /// Hash the original bytes, skipping only top-level signatures. Nested modules and
    /// non-canonical section lengths must be covered exactly as written.
    pub fn parse(wasm: &'a [u8]) -> Result<Self, String> {
        if !wasm.starts_with(b"\0asm") || wasm.len() < HEADER_LEN {
            return Err("it isn't a WebAssembly file".into());
        }
        let mut reader = BinaryReader::new(&wasm[HEADER_LEN..], 0);
        let mut signatures = Vec::new();
        let mut hash = Context::new(&SHA256);
        let mut start = 0;
        while !reader.eof() {
            let offset = wasm.len() - reader.bytes_remaining();
            let id = reader.read_u8().map_err(|e| e.to_string())?;
            let mut section = reader.read_reader().map_err(|e| e.to_string())?;
            if id == 0 && section.read_string().map_err(|e| e.to_string())? == SECTION {
                let data = section.read_bytes(section.bytes_remaining()).map_err(|e| e.to_string())?;
                signatures.push(Signature::parse(data)?);
                hash.update(&wasm[start..offset]);
                start = wasm.len() - reader.bytes_remaining();
            }
        }
        hash.update(&wasm[start..]);
        Ok(Self { message: [CONTEXT, hash.finish().as_ref()].concat(), signatures })
    }
}

pub fn sign(wasm: &[u8], pair: &Ed25519KeyPair) -> Result<Option<Vec<u8>>, String> {
    let signed = Signed::parse(wasm)?;
    let key = pair.public_key().as_ref();
    if signed.signatures.iter().any(|s| s.key == key) {
        return Ok(None);
    }
    let bytes = pair.sign(&signed.message);
    let data = Signature { key, signature: bytes.as_ref() }.encode();
    Ok(Some(custom_section(wasm, SECTION, &data)))
}

pub fn custom_section(wasm: &[u8], name: &str, data: &[u8]) -> Vec<u8> {
    let mut out = wasm.to_vec();
    CustomSection { name: name.into(), data: data.into() }.append_to(&mut out);
    out
}
