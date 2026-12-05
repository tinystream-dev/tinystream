// SPDX-License-Identifier: MPL-2.0

//! Signing extensions, as tinystream checks them: see `tinystream_ext_protocol::signature` for
//! where a signature sits and what it covers.

use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use tinystream_ext_protocol::signature::{self, CONTEXT, SECTION, Signature, append_section, sections, signed};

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
    if sections.iter().filter_map(signature::Section::signature).filter_map(Signature::parse).any(|s| s.key == public) {
        return Ok(None);
    }

    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    for part in signed(wasm, &sections) {
        hash.update(part);
    }
    let message = [CONTEXT, hash.finish().as_ref()].concat();
    let data = Signature::encode(public, pair.sign(&message).as_ref());
    Ok(Some(append_section(wasm, SECTION, &data)))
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
        let sections = sections(&twice).unwrap();
        let signatures: Vec<Signature> =
            sections.iter().filter_map(signature::Section::signature).filter_map(Signature::parse).collect();
        assert_eq!(signatures.len(), 2);

        // Both sign the same message, so the second signature didn't break the first.
        let message_of = |s: &Signature| s.signature.to_vec();
        let verify = |pair: &Ed25519KeyPair, signature: &[u8]| {
            let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
            hash.update(EMPTY);
            let message = [CONTEXT, hash.finish().as_ref()].concat();
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pair.public_key().as_ref())
                .verify(&message, signature)
                .is_ok()
        };
        assert!(verify(&author, &message_of(&signatures[0])));
        assert!(verify(&reviewer, &message_of(&signatures[1])));
    }

    #[test]
    fn refuses_what_isnt_webassembly() {
        assert!(sign(b"not wasm", &pair(1)).is_err());
        assert!(sign(b"\0asm\x0d\0\x01\0\x00\x05", &pair(1)).is_err());
    }
}
