// SPDX-License-Identifier: AGPL-3.0-or-later

pub mod catalog;
pub mod comic;
pub mod document;
pub mod epub;
pub mod fb2;
pub mod markup;
pub mod online;
pub mod series;
pub mod txt;

use std::collections::HashMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use bytes::Bytes;
use document::Document;

use crate::auth::User;
use crate::library::served_type;
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Epub,
    Fb2,
    Txt,
    Comic,
}

impl Format {
    pub fn of(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().to_lowercase();

        if name.ends_with(".epub") || name.ends_with(".kepub") {
            Some(Self::Epub)
        } else if name.ends_with(".fb2") || name.ends_with(".fb2.zip") {
            Some(Self::Fb2)
        } else if name.ends_with(".txt") {
            Some(Self::Txt)
        } else if name.ends_with(".cbz") {
            Some(Self::Comic)
        } else {
            None
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Epub => "epub",
            Self::Fb2 => "fb2",
            Self::Txt => "txt",
            Self::Comic => "cbz",
        }
    }
}

/// What a book says about itself.
#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub title: String,
    pub sort_title: Option<String>,
    pub authors: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub language: Option<String>,
    pub isbn: Option<String>,
    pub genres: Vec<String>,
    /// Where its cover is in it.
    pub cover: Option<String>,
}

/// Subjects as genres: library headings ("Whales -- Fiction") cut down, and
/// the ones about people and places dropped.
pub fn genres(subjects: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();

    for s in subjects.iter().flat_map(|s| s.split([';', '/'])) {
        let s = s.split(" -- ").next().unwrap_or_default().trim();

        if s.is_empty() || s.len() > 32 || s.contains(['(', ',']) {
            continue;
        }

        let mut s = s.to_string();
        if let Some(first) = s.get(..1) {
            s.replace_range(..1, &first.to_uppercase());
        }

        if !out.iter().any(|o| o.eq_ignore_ascii_case(&s)) {
            out.push(s);
        }
    }

    out.truncate(6);
    out
}

/// A book, read through.
pub struct Book {
    pub format: Format,
    pub meta: Meta,
    pub document: Document,
    /// A FictionBook's pictures, which are in it rather than beside it.
    pictures: HashMap<String, (String, Vec<u8>)>,
    json: OnceLock<Bytes>,
}

impl Book {
    pub fn read(path: &Path) -> anyhow::Result<Self> {
        let format = Format::of(path).ok_or_else(|| anyhow::anyhow!("not a book"))?;

        let mut book = match format {
            Format::Epub => {
                let mut epub = epub::Epub::open(path)?;
                let document = epub.document();
                Self { format, meta: epub.meta, document, pictures: HashMap::new(), json: OnceLock::new() }
            },
            Format::Fb2 => {
                let fb2 = fb2::open(path)?;
                Self { format, meta: fb2.meta, document: fb2.document, pictures: fb2.pictures, json: OnceLock::new() }
            },
            Format::Txt => {
                let (meta, document) = txt::open(path)?;
                Self { format, meta, document, pictures: HashMap::new(), json: OnceLock::new() }
            },
            Format::Comic => {
                let comic = comic::open(path)?;
                Self {
                    format,
                    meta: comic.meta,
                    document: comic.document,
                    pictures: HashMap::new(),
                    json: OnceLock::new(),
                }
            },
        };

        if book.meta.title.trim().is_empty() {
            book.meta.title = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        }

        book.meta.genres = genres(&book.meta.genres);
        Ok(book)
    }

    /// The document as the readers take it, made once.
    pub fn json(&self) -> Bytes {
        self.json.get_or_init(|| serde_json::to_vec(&self.document).unwrap_or_default().into()).clone()
    }

    /// A file in the book (a picture, mostly), and what to serve it as.
    pub fn resource(&self, path: &Path, name: &str) -> Option<(String, Vec<u8>)> {
        let data = match self.format {
            Format::Epub => epub::Epub::open(path).ok()?.resource(name)?,
            Format::Fb2 => self.pictures.get(name)?.1.clone(),
            Format::Txt => return None,
            Format::Comic => comic::page(path, name)?,
        };

        Some((resource_type(name, &data), data))
    }
}

/// Readers only show a book's pictures, so anything else goes out as something a browser won't
/// open. SVG stays SVG; the route sandboxes it.
fn resource_type(name: &str, data: &[u8]) -> String {
    if mime_guess::from_path(name).first_raw() == Some("image/svg+xml") {
        "image/svg+xml".into()
    } else {
        served_type(Path::new(name), data)
    }
}

/// The picture on a book's cover, read without reading the rest of it where that can be helped.
pub fn cover(path: &Path) -> Option<(String, Vec<u8>)> {
    match Format::of(path)? {
        Format::Epub => {
            let mut epub = epub::Epub::open(path).ok()?;
            let name = match epub.meta.cover.clone() {
                Some(name) => name,
                None => {
                    epub.document();
                    epub.meta.cover.clone()?
                },
            };
            let data = epub.resource(&name)?;
            Some((mime_guess::from_path(&name).first_or_octet_stream().to_string(), data))
        },
        Format::Fb2 => {
            let mut fb2 = fb2::open(path).ok()?;
            fb2.pictures.remove(&fb2.meta.cover?)
        },
        Format::Comic => {
            let name = comic::open(path).ok()?.meta.cover?;
            let data = comic::page(path, &name)?;
            Some((served_type(Path::new(&name), &data), data))
        },
        Format::Txt => None,
    }
}

/// The most one file in a book's zip may unpack to, so a broken or hostile book can't fill memory.
const UNZIPPED_MAX: u64 = 256 << 20;

/// Reads a file out of a book's zip, trusting the size the zip says it has only up to a point.
fn unzip<R: Read>(file: zip::read::ZipFile<'_, R>) -> io::Result<Vec<u8>> {
    let size = file.size();
    read_at_most(file, size, UNZIPPED_MAX)
}

fn read_at_most(file: impl Read, declared: u64, max: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(declared.min(max).min(16 << 20) as usize);
    file.take(max + 1).read_to_end(&mut out)?;

    if out.len() as u64 > max {
        return Err(io::Error::other(format!("a file in the book unpacks to more than {} MB", max >> 20)));
    }

    Ok(out)
}

const KEEP: usize = 4;

/// The last few books opened, so turning back to one doesn't read it all again.
#[derive(Default)]
pub struct Books {
    open: Mutex<Vec<(PathBuf, i64, Arc<Book>)>>,
    pub online: online::Lookups,
}

impl Books {
    pub async fn get(&self, path: &Path, mtime: i64) -> anyhow::Result<Arc<Book>> {
        {
            let mut open = self.open.lock().unwrap();

            if let Some(i) = open.iter().position(|(p, m, _)| p == path && *m == mtime) {
                let entry = open.remove(i);
                let book = entry.2.clone();
                open.push(entry);
                return Ok(book);
            }
        }

        let p = path.to_path_buf();
        let book = Arc::new(tokio::task::spawn_blocking(move || Book::read(&p)).await??);
        let mut open = self.open.lock().unwrap();
        open.retain(|(p, ..)| p != path);
        open.push((path.to_path_buf(), mtime, book.clone()));

        if open.len() > KEEP {
            open.remove(0);
        }

        Ok(book)
    }
}

/// The book libraries someone can see.
pub fn libraries(state: &AppState, user: &User) -> Vec<String> {
    state
        .config
        .current()
        .libraries
        .iter()
        .filter(|l| l.is_books() && user.permissions.can_see(&l.name))
        .map(|l| l.name.clone())
        .collect()
}

pub fn spawn(state: Arc<AppState>) {
    online::spawn(state);
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_pictures_keep_their_type() {
        let png = [0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0];

        assert_eq!(super::resource_type("OEBPS/x.xhtml", b"<script>"), "application/octet-stream");
        assert_eq!(super::resource_type("OEBPS/x.html", &png), "image/png");
        assert_eq!(super::resource_type("OEBPS/style.css", b"p {}"), "application/octet-stream");
        assert_eq!(super::resource_type("OEBPS/x.svg", b"<svg/>"), "image/svg+xml");
        assert_eq!(super::resource_type("cover", &png), "image/png");
    }

    #[test]
    fn unzipping_stops_at_the_limit_whatever_the_zip_says() {
        let data = [7u8; 100];
        assert_eq!(super::read_at_most(&data[..], u64::MAX, 100).unwrap().len(), 100);
        assert!(super::read_at_most(&data[..], 10, 99).is_err());
        assert!(super::read_at_most(std::io::repeat(0), 0, 1 << 20).is_err());
    }

    #[test]
    fn tidies_subjects() {
        let subjects = [
            "Whaling -- Fiction",
            "Sea stories",
            "Ahab, Captain (Fictitious character) -- Fiction",
            "sea Stories",
            "fantasy",
        ];
        assert_eq!(super::genres(&subjects.map(String::from)), ["Whaling", "Sea stories", "Fantasy"]);
    }
}
