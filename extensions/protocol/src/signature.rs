// SPDX-License-Identifier: MPL-2.0

//! How signatures sit in an extension. As in wasmsign2, each one is a custom section, so one
//! `.wasm` can carry several: its author's, and those of the maintainers who reviewed it. A
//! signature covers the whole file except its signature sections, so adding one never breaks the
//! others.
//!
//! A signature section holds a version byte, an algorithm byte, the 32-byte Ed25519 public key,
//! and the 64-byte signature of [`CONTEXT`] followed by the SHA-256 of [`signed`]'s parts.

use std::ops::Range;

/// The custom section each signature sits in, at the top level of the component.
pub const SECTION: &str = "tinystream:signature";

/// What's signed starts with this, so a signature can't be taken for one over anything else.
pub const CONTEXT: &[u8] = b"tinystream extension\0";

const VERSION: u8 = 1;
const ED25519: u8 = 1;
pub const KEY: usize = 32;
pub const SIGNATURE: usize = 64;

/// A signature section's contents.
pub struct Signature<'a> {
    pub key: &'a [u8],
    pub signature: &'a [u8],
}

impl<'a> Signature<'a> {
    /// Reads a signature section's contents, or `None` when it's in a version or algorithm this
    /// doesn't know.
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        let [VERSION, ED25519, rest @ ..] = data else { return None };
        (rest.len() == KEY + SIGNATURE).then(|| {
            let (key, signature) = rest.split_at(KEY);
            Self { key, signature }
        })
    }

    pub fn encode(key: &[u8], signature: &[u8]) -> Vec<u8> {
        [&[VERSION, ED25519], key, signature].concat()
    }
}

/// A top-level section of a WebAssembly file.
pub struct Section<'a> {
    pub range: Range<usize>,
    /// A custom section's name and contents.
    pub custom: Option<(&'a str, &'a [u8])>,
}

impl<'a> Section<'a> {
    /// The contents, when it's a signature section.
    pub fn signature(&self) -> Option<&'a [u8]> {
        match self.custom {
            Some((SECTION, data)) => Some(data),
            _ => None,
        }
    }
}

/// The top-level sections of a WebAssembly file.
pub fn sections(wasm: &[u8]) -> Result<Vec<Section<'_>>, String> {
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

        let custom = if id == 0 {
            let mut name_at = at;
            let len = read_leb(wasm, &mut name_at)?;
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

/// The parts of `wasm` a signature covers, in order: its header, then every section that isn't a
/// signature. Hash them one after another, after [`CONTEXT`].
pub fn signed<'a>(wasm: &'a [u8], sections: &'a [Section<'a>]) -> impl Iterator<Item = &'a [u8]> {
    std::iter::once(&wasm[..8])
        .chain(sections.iter().filter(|s| s.signature().is_none()).map(|s| &wasm[s.range.clone()]))
}

/// `wasm` with a custom section added to its end.
pub fn append_section(wasm: &[u8], name: &str, data: &[u8]) -> Vec<u8> {
    let mut section = Vec::new();
    write_leb(name.len(), &mut section);
    section.extend_from_slice(name.as_bytes());
    section.extend_from_slice(data);

    let mut out = wasm.to_vec();
    out.push(0);
    write_leb(section.len(), &mut out);
    out.extend_from_slice(&section);
    out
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

fn write_leb(mut n: usize, out: &mut Vec<u8>) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The smallest component: the magic number and the component layer's version.
    const EMPTY: &[u8] = b"\0asm\x0d\0\x01\0";

    #[test]
    fn signatures_are_left_out_of_what_they_sign() {
        let data = Signature::encode(&[7; KEY], &[9; SIGNATURE]);
        let wasm = append_section(&append_section(EMPTY, "other", b"x"), SECTION, &data);
        let sections = sections(&wasm).unwrap();
        assert_eq!(sections.len(), 2);
        let found = Signature::parse(sections[1].signature().unwrap()).unwrap();
        assert_eq!((found.key, found.signature), (&[7; KEY][..], &[9; SIGNATURE][..]));
        let parts: Vec<&[u8]> = signed(&wasm, &sections).collect();
        assert_eq!(parts, [&wasm[..8], &wasm[sections[0].range.clone()]]);
    }

    #[test]
    fn unknown_signatures_and_broken_files_are_refused() {
        assert!(Signature::parse(&[2, 1]).is_none());
        assert!(sections(b"nope").is_err());
        assert!(sections(&[EMPTY, &[0, 9, 1]].concat()).is_err());
    }
}
