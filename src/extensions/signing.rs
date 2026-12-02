// SPDX-License-Identifier: AGPL-3.0-or-later

//! Signatures on extensions. As in wasmsign2, each one sits in a custom section, so one `.wasm`
//! can carry several: its author's, and those of the maintainers who reviewed it. A signature
//! covers the whole file except its signature sections, so adding one never breaks the others.
//!
//! A signature section holds a version byte (1), an algorithm byte (1, for Ed25519), the 32-byte
//! public key, and the 64-byte signature of `CONTEXT` followed by the SHA-256 of the file without
//! its signature sections. Keys are written in base64.

use std::ops::Range;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha256};

/// The custom section each signature sits in, at the top level of the component.
pub const SECTION: &str = "tinystream:signature";

const CONTEXT: &[u8] = b"tinystream extension\0";
const VERSION: u8 = 1;
const ED25519: u8 = 1;
const KEY: usize = 32;
const SIGNATURE: usize = 64;

/// tinystream maintainers who review extensions, and their public keys. A release adds new keys
/// and drops revoked ones.
const MAINTAINERS: &[(&str, &str)] = &[];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Maintainer {
    pub name: String,
    pub key: String,
}

/// The maintainers this server trusts.
pub fn maintainers() -> Vec<Maintainer> {
    MAINTAINERS.iter().map(|(name, key)| Maintainer { name: name.to_string(), key: key.to_string() }).collect()
}

/// Who a file's signatures come from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signers {
    /// Keys that aren't a maintainer's, which can only be an author's.
    pub authors: Vec<String>,
    /// The names of the maintainers who signed it.
    pub maintainers: Vec<String>,
}

impl Signers {
    /// Sorts `keys`, the keys of a file's valid signatures, into authors and maintainers.
    pub fn of(keys: &[String], maintainers: &[Maintainer]) -> Self {
        let mut signers = Self::default();
        for key in keys {
            match maintainers.iter().find(|m| &m.key == key) {
                Some(m) => signers.maintainers.push(m.name.clone()),
                None => signers.authors.push(key.clone()),
            }
        }
        signers
    }

    /// The author key it's signed with: `pinned` when it's among them, or else the first.
    pub fn author(&self, pinned: Option<&str>) -> Option<&str> {
        let pinned = pinned.and_then(|p| self.authors.iter().find(|a| *a == p));
        pinned.or(self.authors.first()).map(String::as_str)
    }
}

/// Whether `key` is a public key, written in base64.
pub fn valid_key(key: &str) -> bool {
    STANDARD.decode(key).is_ok_and(|bytes| bytes.len() == KEY)
}

struct Section<'a> {
    range: Range<usize>,
    /// A custom section's name and contents.
    custom: Option<(&'a str, &'a [u8])>,
}

fn leb(wasm: &[u8], at: &mut usize) -> Result<usize, String> {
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
        let size = leb(wasm, &mut at)?;
        let end = at.checked_add(size).filter(|end| *end <= wasm.len()).ok_or("it ends in the middle of a section")?;

        let custom = if id == 0 {
            let mut name_at = at;
            let len = leb(wasm, &mut name_at)?;
            let name_end =
                name_at.checked_add(len).filter(|e| *e <= end).ok_or("it has a custom section with no name")?;
            let name = std::str::from_utf8(&wasm[name_at..name_end])
                .map_err(|_| "it has a custom section with an odd name")?;
            Some((name, &wasm[name_end..end]))
        } else {
            None
        };

        out.push(Section { range: start..end, custom });
        at = end;
    }

    Ok(out)
}

/// What a signature signs: the file without its signature sections.
fn message(wasm: &[u8], sections: &[Section]) -> Vec<u8> {
    let mut hash = Sha256::new();
    hash.update(&wasm[..8]);
    for section in sections.iter().filter(|s| !matches!(s.custom, Some((SECTION, _)))) {
        hash.update(&wasm[section.range.clone()]);
    }
    [CONTEXT, &hash.finalize()].concat()
}

/// The keys of the file's signatures, each once, in the order they're in. Errors when one doesn't
/// match the file, which means it changed after it was signed; they're meant for the admin.
#[cfg(feature = "extensions")]
pub fn verify(wasm: &[u8]) -> Result<Vec<String>, String> {
    use ring::signature::{ED25519 as ALGORITHM, UnparsedPublicKey};

    let sections = sections(wasm)?;
    let signatures: Vec<&[u8]> = sections
        .iter()
        .filter_map(|s| match s.custom {
            Some((SECTION, data)) => Some(data),
            _ => None,
        })
        .collect();

    if signatures.is_empty() {
        return Ok(Vec::new());
    }

    let message = message(wasm, &sections);
    let mut keys = Vec::new();
    for data in signatures {
        let [VERSION, ED25519, rest @ ..] = data else {
            return Err("it carries a signature this tinystream can't read".into());
        };
        if rest.len() != KEY + SIGNATURE {
            return Err("it carries a signature this tinystream can't read".into());
        }

        let (key, signature) = rest.split_at(KEY);
        let encoded = STANDARD.encode(key);
        if UnparsedPublicKey::new(&ALGORITHM, key).verify(&message, signature).is_err() {
            return Err(format!("it was changed after it was signed: the signature by {encoded} doesn't match it"));
        }
        if !keys.contains(&encoded) {
            keys.push(encoded);
        }
    }

    Ok(keys)
}

/// Adds a signature by `key` to the end of `wasm`.
#[cfg(all(test, feature = "extensions"))]
pub fn sign(wasm: &[u8], key: &ring::signature::Ed25519KeyPair) -> Vec<u8> {
    use ring::signature::KeyPair;

    let message = message(wasm, &sections(wasm).unwrap());
    let mut data = vec![VERSION, ED25519];
    data.extend_from_slice(key.public_key().as_ref());
    data.extend_from_slice(key.sign(&message).as_ref());

    custom_section(wasm, SECTION, &data)
}

/// `wasm` with a custom section added to its end.
#[cfg(test)]
pub fn custom_section(wasm: &[u8], name: &str, data: &[u8]) -> Vec<u8> {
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

    let mut section = Vec::new();
    leb(name.len(), &mut section);
    section.extend_from_slice(name.as_bytes());
    section.extend_from_slice(data);

    let mut out = wasm.to_vec();
    out.push(0);
    leb(section.len(), &mut out);
    out.extend_from_slice(&section);
    out
}

/// The public key of a key made from `seed`, in base64.
#[cfg(all(test, feature = "extensions"))]
pub fn key(seed: u8) -> (ring::signature::Ed25519KeyPair, String) {
    use ring::signature::KeyPair;

    let pair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
    let public = STANDARD.encode(pair.public_key().as_ref());
    (pair, public)
}

#[cfg(all(test, feature = "extensions"))]
mod tests {
    use super::*;
    use crate::extensions::fixtures::fixture;

    fn maintainer(seed: u8, name: &str) -> Maintainer {
        Maintainer { name: name.into(), key: key(seed).1 }
    }

    #[test]
    fn reads_who_signed() {
        let Some(probe) = fixture("probe") else { return };
        let (author, author_key) = key(1);
        let (reviewer, _) = key(2);
        let maintainers = [maintainer(2, "Phrolova")];

        assert_eq!(verify(probe).unwrap(), Vec::<String>::new());
        assert_eq!(Signers::of(&[], &maintainers), Signers::default());

        let by_author = sign(probe, &author);
        let keys = verify(&by_author).unwrap();
        let signers = Signers::of(&keys, &maintainers);
        assert_eq!(signers.authors, std::slice::from_ref(&author_key));
        assert!(signers.maintainers.is_empty());

        let reviewed = sign(probe, &reviewer);
        assert_eq!(Signers::of(&verify(&reviewed).unwrap(), &maintainers).maintainers, ["Phrolova"]);

        // A maintainer co-signs what the author signed, and both signatures hold.
        let both = sign(&by_author, &reviewer);
        let signers = Signers::of(&verify(&both).unwrap(), &maintainers);
        assert_eq!(signers.authors, std::slice::from_ref(&author_key));
        assert_eq!(signers.maintainers, ["Phrolova"]);
        assert_eq!(signers.author(None), Some(author_key.as_str()));
    }

    #[test]
    fn refuses_what_changed_after_signing() {
        let Some(probe) = fixture("probe") else { return };
        let (author, _) = key(1);
        let signed = sign(probe, &author);

        let more = custom_section(&signed, "tinystream:manifest", b"{}");
        assert!(verify(&more).unwrap_err().contains("changed after it was signed"));

        let mut flipped = signed.clone();
        flipped[probe.len() / 2] ^= 1;
        assert!(verify(&flipped).unwrap_err().contains("changed after it was signed"));

        let mut garbled = signed;
        let last = garbled.len() - 1;
        garbled[last] ^= 1;
        assert!(verify(&garbled).unwrap_err().contains("changed after it was signed"));

        let odd = custom_section(probe, SECTION, &[2, 1, 0]);
        assert!(verify(&odd).unwrap_err().contains("can't read"));
        assert!(verify(b"not wasm at all").is_err());
    }

    #[test]
    fn picks_the_pinned_author() {
        let Some(probe) = fixture("probe") else { return };
        let (first, first_key) = key(1);
        let (second, second_key) = key(3);
        let keys = verify(&sign(&sign(probe, &first), &second)).unwrap();
        let signers = Signers::of(&keys, &[]);

        assert_eq!(signers.author(None), Some(first_key.as_str()));
        assert_eq!(signers.author(Some(&second_key)), Some(second_key.as_str()));
        assert_eq!(signers.author(Some("someone else")), Some(first_key.as_str()));
        assert!(valid_key(&first_key) && !valid_key("AAAA") && !valid_key("not base64!"));
    }
}
