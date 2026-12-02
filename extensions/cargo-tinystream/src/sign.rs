// SPDX-License-Identifier: MPL-2.0

//! Signing extensions, as tinystream checks them: each signature sits in a top-level
//! `tinystream:signature` custom section holding a version byte (1), an algorithm byte (1, for
//! Ed25519), the 32-byte public key, and the 64-byte signature of `tinystream extension\0`
//! followed by the SHA-256 of the file without its signature sections.

use std::ops::Range;
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};

const SECTION: &str = "tinystream:signature";
const CONTEXT: &[u8] = b"tinystream extension\0";

fn default_key() -> Result<PathBuf, String> {
    Ok(crate::config_dir()?.join("signing.key"))
}

pub fn key(args: &[String]) -> Result<(), String> {
    let (positional, given) = crate::parse(args, &[], &["force"])?;
    if !positional.is_empty() {
        return Err("`key` takes no paths".into());
    }
    let path = default_key()?;
    if path.exists() && crate::option(&given, "force").is_none() {
        let pair = load(&path)?;
        println!("There's a key already, at {}. Its public half:", path.display());
        println!("{}", STANDARD.encode(pair.public_key().as_ref()));
        println!("Make a new one with --force; extensions signed with the old one will need confirming.");
        return Ok(());
    }

    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(|_| "can't make a key")?;
    crate::write_private(&path, pkcs8.as_ref())?;
    let pair = load(&path)?;
    println!("Made a key at {}. Keep it safe: tinystream servers pin it on first install.", path.display());
    println!("Its public half, which admins see:");
    println!("{}", STANDARD.encode(pair.public_key().as_ref()));
    Ok(())
}

fn load(path: &std::path::Path) -> Result<Ed25519KeyPair, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("can't read the key at {}: {e}; make one with `cargo tinystream key`", path.display()))?;
    Ed25519KeyPair::from_pkcs8(&bytes).map_err(|_| format!("{} isn't an Ed25519 key", path.display()))
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (positional, given) = crate::parse(args, &["key"], &[])?;
    let file = match positional.as_slice() {
        [] => crate::build::last_built()?,
        [file] => PathBuf::from(file),
        _ => return Err("`sign` signs one file".into()),
    };
    let key = match crate::option(&given, "key") {
        Some(path) => PathBuf::from(path),
        None => default_key()?,
    };

    let pair = load(&key)?;
    let wasm = std::fs::read(&file).map_err(|e| format!("can't read {}: {e}", file.display()))?;
    let public = STANDARD.encode(pair.public_key().as_ref());

    match sign(&wasm, &pair)? {
        Some(signed) => {
            std::fs::write(&file, signed).map_err(|e| format!("can't write {}: {e}", file.display()))?;
            println!("Signed {} with {public}", file.display());
        },
        None => println!("{} is signed with {public} already", file.display()),
    }
    Ok(())
}

/// `wasm` with a signature by `pair` added to its end, or `None` when it has one by `pair` already.
fn sign(wasm: &[u8], pair: &Ed25519KeyPair) -> Result<Option<Vec<u8>>, String> {
    let sections = sections(wasm)?;
    let public = pair.public_key().as_ref();
    let signed = sections.iter().any(|s| s.signature.is_some_and(|data| data.get(2..34) == Some(public)));
    if signed {
        return Ok(None);
    }

    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    hash.update(&wasm[..8]);
    for section in sections.iter().filter(|s| s.signature.is_none()) {
        hash.update(&wasm[section.range.clone()]);
    }
    let message = [CONTEXT, hash.finish().as_ref()].concat();

    let mut data = vec![1, 1];
    data.extend_from_slice(public);
    data.extend_from_slice(pair.sign(&message).as_ref());

    let mut section = Vec::new();
    leb(SECTION.len(), &mut section);
    section.extend_from_slice(SECTION.as_bytes());
    section.extend_from_slice(&data);

    let mut out = wasm.to_vec();
    out.push(0);
    leb(section.len(), &mut out);
    out.extend_from_slice(&section);
    Ok(Some(out))
}

fn leb(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

struct Section<'a> {
    range: Range<usize>,
    /// What's in it, when it's a signature section.
    signature: Option<&'a [u8]>,
}

fn read_leb(wasm: &[u8], at: &mut usize) -> Result<usize, String> {
    let mut n: u64 = 0;
    for shift in (0..35).step_by(7) {
        let byte = *wasm.get(*at).ok_or("it ends in the middle of a section")?;
        *at += 1;
        n |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return usize::try_from(n).map_err(|_| "it has a section too big to read".into());
        }
    }
    Err("it has a section whose size can't be read".into())
}

/// The top-level sections of a WebAssembly file.
fn sections(wasm: &[u8]) -> Result<Vec<Section<'_>>, String> {
    if wasm.len() < 8 || &wasm[..4] != b"\0asm" {
        return Err("it isn't a WebAssembly file".into());
    }

    let mut out = Vec::new();
    let mut at = 8;
    while at < wasm.len() {
        let start = at;
        let id = wasm[at];
        at += 1;
        let size = read_leb(wasm, &mut at)?;
        let end = at.checked_add(size).filter(|end| *end <= wasm.len()).ok_or("it ends in the middle of a section")?;

        let mut signature = None;
        if id == 0 {
            let mut name_at = at;
            let len = read_leb(wasm, &mut name_at)?;
            let name_end =
                name_at.checked_add(len).filter(|e| *e <= end).ok_or("it has a custom section with no name")?;
            if &wasm[name_at..name_end] == SECTION.as_bytes() {
                signature = Some(&wasm[name_end..end]);
            }
        }

        out.push(Section { range: start..end, signature });
        at = end;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The smallest component: the magic number and the component layer's version.
    const EMPTY: &[u8] = b"\0asm\x0d\0\x01\0";

    fn pair(seed: u8) -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
    }

    #[test]
    fn signs_over_what_isnt_a_signature() {
        let (author, reviewer) = (pair(1), pair(2));
        let once = sign(EMPTY, &author).unwrap().unwrap();
        assert_eq!(sign(&once, &author).unwrap(), None);

        let twice = sign(&once, &reviewer).unwrap().unwrap();
        let signatures: Vec<&[u8]> = sections(&twice).unwrap().iter().filter_map(|s| s.signature).collect();
        assert_eq!(signatures.len(), 2);

        // Both sign the same message, so the second signature didn't break the first.
        let message_of = |data: &[u8]| data[34..].to_vec();
        let verify = |pair: &Ed25519KeyPair, signature: &[u8]| {
            let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
            hash.update(EMPTY);
            let message = [CONTEXT, hash.finish().as_ref()].concat();
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pair.public_key().as_ref())
                .verify(&message, signature)
                .is_ok()
        };
        assert!(verify(&author, &message_of(signatures[0])));
        assert!(verify(&reviewer, &message_of(signatures[1])));
    }

    #[test]
    fn refuses_what_isnt_webassembly() {
        assert!(sign(b"not wasm", &pair(1)).is_err());
        assert!(sign(b"\0asm\x0d\0\x01\0\x00\x05", &pair(1)).is_err());
    }
}
