// SPDX-License-Identifier: AGPL-3.0-or-later

//! Signatures on extensions: who signed one, and whether they hold. Where a signature sits and
//! what it covers is `tinystream_ext_protocol::signature`, which `cargo tinystream sign` writes
//! by. Keys are written in base64.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha256};
use tinystream_ext_protocol::signature::{CONTEXT, KEY, Section, Signature, sections, signed};
#[cfg(test)]
use tinystream_ext_protocol::signature::{SECTION, append_section};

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

/// What a signature signs: the file without its signature sections.
fn message(wasm: &[u8], sections: &[Section]) -> Vec<u8> {
    let mut hash = Sha256::new();
    for part in signed(wasm, sections) {
        hash.update(part);
    }
    [CONTEXT, &hash.finalize()].concat()
}

/// The keys of the file's signatures, each once, in the order they're in. Errors when one doesn't
/// match the file, which means it changed after it was signed; they're meant for the admin.
#[cfg(feature = "extensions")]
pub fn verify(wasm: &[u8]) -> Result<Vec<String>, String> {
    use ring::signature::{ED25519 as ALGORITHM, UnparsedPublicKey};

    let sections = sections(wasm)?;
    let signatures: Vec<&[u8]> = sections.iter().filter_map(Section::signature).collect();

    if signatures.is_empty() {
        return Ok(Vec::new());
    }

    let message = message(wasm, &sections);
    let mut keys = Vec::new();
    for data in signatures {
        let Some(Signature { key, signature }) = Signature::parse(data) else {
            return Err("it carries a signature this tinystream can't read".into());
        };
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
    append_section(wasm, SECTION, &Signature::encode(key.public_key().as_ref(), key.sign(&message).as_ref()))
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

        let more = append_section(&signed, "tinystream:manifest", b"{}");
        assert!(verify(&more).unwrap_err().contains("changed after it was signed"));

        let mut flipped = signed.clone();
        flipped[probe.len() / 2] ^= 1;
        assert!(verify(&flipped).unwrap_err().contains("changed after it was signed"));

        let mut garbled = signed;
        let last = garbled.len() - 1;
        garbled[last] ^= 1;
        assert!(verify(&garbled).unwrap_err().contains("changed after it was signed"));

        let odd = append_section(probe, SECTION, &[2, 1, 0]);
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
