// SPDX-License-Identifier: MPL-2.0

//! Signing extensions, as tinystream checks them: each signature sits in a top-level
//! `tinystream:signature` custom section holding a version byte (1), an algorithm byte (1, for
//! Ed25519), the 32-byte public key, and the 64-byte signature of `tinystream extension\0`
//! followed by the SHA-256 of the file without its signature sections.

use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use tinystream_ext_protocol::signing::sign;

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
        let signed = tinystream_ext_protocol::signing::Signed::parse(&twice).unwrap();
        assert_eq!(signed.signatures.len(), 2);

        let digest = ring::digest::digest(&ring::digest::SHA256, EMPTY);
        let message = [b"tinystream extension\0".as_slice(), digest.as_ref()].concat();
        for (pair, signature) in [author, reviewer].iter().zip(signed.signatures) {
            assert_eq!(signature.key, pair.public_key().as_ref());
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, signature.key)
                .verify(&message, signature.signature)
                .unwrap();
        }
    }

    #[test]
    fn refuses_what_isnt_webassembly() {
        assert!(sign(b"not wasm", &pair(1)).is_err());
        assert!(sign(b"\0asm\x0d\0\x01\0\x00\x05", &pair(1)).is_err());
    }
}
