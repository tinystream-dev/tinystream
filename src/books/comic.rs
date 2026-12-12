// SPDX-License-Identifier: AGPL-3.0-or-later

//! Comic book archives (CBZ): their pictures in reading order, one page each,
//! and what a ComicInfo.xml in them says. Positions in a comic count pages.

use std::cmp::Ordering;
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::Path;

use anyhow::Context;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ImageReader, Limits};
use quick_xml::Reader;
use quick_xml::events::Event;
use zip::ZipArchive;

use super::Meta;
use super::document::{Block, Chapter, Document, Kind};
use super::markup::{attr, entity};

const PAGES: [&str; 7] = ["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp"];

/// How much of a page is read to find its size, which every format says near its start.
const HEADER: u64 = 256 << 10;

pub struct Comic {
    pub meta: Meta,
    pub document: Document,
}

/// What ComicInfo.xml says about one page, by its place in reading order.
#[derive(Debug, Default, Clone)]
struct PageInfo {
    image: usize,
    kind: Option<String>,
    bookmark: Option<String>,
    size: Option<(u32, u32)>,
}

#[derive(Debug, Default)]
struct Info {
    meta: Meta,
    rtl: bool,
    pages: Vec<PageInfo>,
}

pub fn open(path: &Path) -> anyhow::Result<Comic> {
    comic(ZipArchive::new(File::open(path)?).context("not a zip file")?)
}

fn comic<R: Read + Seek>(mut zip: ZipArchive<R>) -> anyhow::Result<Comic> {
    let pages = pages(&zip);

    if pages.is_empty() {
        anyhow::bail!("there are no pictures in it");
    }

    let info = info_file(&zip)
        .and_then(|name| read(&mut zip, &name, u64::MAX))
        .map(|xml| info(&String::from_utf8_lossy(&xml)));
    let Info { mut meta, rtl, pages: described } = info.unwrap_or_default();
    let mut blocks = Vec::with_capacity(pages.len());

    for (i, name) in pages.iter().enumerate() {
        let size = described.iter().find(|p| p.image == i).and_then(|p| p.size).or_else(|| {
            let head = read(&mut zip, name, HEADER)?;
            ImageReader::new(Cursor::new(head)).with_guessed_format().ok()?.into_dimensions().ok()
        });

        blocks.push(Block {
            k: Kind::Img,
            at: i as u64,
            s: Vec::new(),
            l: 0,
            c: true,
            src: Some(name.clone()),
            alt: None,
            w: size.map(|s| s.0),
            h: size.map(|s| s.1),
        });
    }

    let cover = described.iter().find(|p| p.kind.as_deref() == Some("FrontCover")).map_or(0, |p| p.image);
    meta.cover = pages.get(cover).or(pages.first()).cloned();

    let mut chapters: Vec<Chapter> = described
        .iter()
        .filter(|p| p.image < pages.len())
        .filter_map(|p| Some((p.image, p.bookmark.clone()?)))
        .map(|(i, title)| Chapter { title, block: i as u32, at: i as u64, depth: 0 })
        .collect();

    if chapters.is_empty() {
        chapters = folders(&pages);
    }

    chapters.sort_by_key(|c| c.block);
    let document = Document { length: pages.len() as u64, chapters, blocks, rtl };
    Ok(Comic { meta, document })
}

/// A page, as it is in the archive.
pub fn page(path: &Path, name: &str) -> Option<Vec<u8>> {
    let mut zip = ZipArchive::new(File::open(path).ok()?).ok()?;
    pages(&zip).iter().any(|p| p == name).then(|| read(&mut zip, name, u64::MAX))?
}

/// A page `width` pixels wide, as a JPEG; `None` when it's no wider already, or not something this
/// can decode.
pub fn thumbnail(data: &[u8], width: u32) -> Option<Vec<u8>> {
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let picture = reader.decode().ok()?;

    if picture.width() <= width {
        return None;
    }

    let height = (u64::from(picture.height()) * u64::from(width) / u64::from(picture.width())).max(1) as u32;
    let small = picture.resize_exact(width, height, FilterType::Triangle).into_rgb8();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 82).encode_image(&small).ok()?;
    Some(out)
}

/// The pictures in the archive, in reading order.
fn pages<R: Read + Seek>(zip: &ZipArchive<R>) -> Vec<String> {
    let mut out: Vec<String> = names(zip)
        .into_iter()
        .filter(|n| !n.ends_with('/'))
        .filter(|n| !n.split('/').any(|part| part.starts_with('.') || part == "__MACOSX"))
        .filter(|n| n.rsplit_once('.').is_some_and(|(_, ext)| PAGES.iter().any(|p| p.eq_ignore_ascii_case(ext))))
        .collect();

    out.sort_by(|a, b| natural(a, b));
    out
}

fn names<R: Read + Seek>(zip: &ZipArchive<R>) -> Vec<String> {
    zip.file_names().flatten().map(|n| n.into_owned()).collect()
}

fn info_file<R: Read + Seek>(zip: &ZipArchive<R>) -> Option<String> {
    let mut found: Vec<String> = names(zip)
        .into_iter()
        .filter(|n| n.rsplit('/').next().is_some_and(|f| f.eq_ignore_ascii_case("comicinfo.xml")))
        .filter(|n| !n.contains("__MACOSX"))
        .collect();

    found.sort_by_key(|n| n.matches('/').count());
    found.into_iter().next()
}

fn read<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str, at_most: u64) -> Option<Vec<u8>> {
    let file = zip.by_name(name).ok()?;

    if at_most == u64::MAX {
        return super::unzip(file).map_err(|e| tracing::warn!("{name}: {e}")).ok();
    }

    let mut out = Vec::new();
    file.take(at_most).read_to_end(&mut out).ok()?;
    Some(out)
}

/// Names compared as people read them: "page 2" before "page 10", whatever the case.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());

    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();

                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }

                    digits
                };

                let (x, y) = (number(&mut a), number(&mut b));
                let (xt, yt) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                let order = xt.len().cmp(&yt.len()).then_with(|| xt.cmp(yt));

                if order != Ordering::Equal {
                    return order;
                }
            },
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());

                if order != Ordering::Equal {
                    return order;
                }

                a.next();
                b.next();
            },
        }
    }
}

/// A chapter for each folder the pages are in, when they're in more than one.
fn folders(pages: &[String]) -> Vec<Chapter> {
    let folder = |p: &str| p.rsplit_once('/').map(|(d, _)| d.to_string());
    let mut out: Vec<Chapter> = Vec::new();
    let mut last: Option<Option<String>> = None;

    for (i, p) in pages.iter().enumerate() {
        let here = folder(p);

        if last.as_ref() != Some(&here) {
            let title = here.as_deref().map(|d| d.rsplit('/').next().unwrap_or(d).replace('_', " ").trim().to_string());
            out.push(Chapter { title: title.unwrap_or_default(), block: i as u32, at: i as u64, depth: 0 });
            last = Some(here);
        }
    }

    if out.len() < 2 {
        return Vec::new();
    }

    for (n, c) in out.iter_mut().enumerate() {
        if c.title.is_empty() {
            c.title = format!("Part {}", n + 1);
        }
    }

    out
}

fn info(xml: &str) -> Info {
    let mut r = Reader::from_str(xml);
    let c = r.config_mut();
    c.check_end_names = false;
    c.allow_unmatched_ends = true;

    let mut out = Info::default();
    let mut text = String::new();
    let mut fields: Vec<(String, String)> = Vec::new();

    loop {
        match r.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Start(e)) => {
                if e.local_name().as_ref().eq_ignore_ascii_case(b"page") {
                    out.pages.extend(page_info(&e));
                }

                text.clear();
            },
            Ok(Event::Empty(e)) => {
                if e.local_name().as_ref().eq_ignore_ascii_case(b"page") {
                    out.pages.extend(page_info(&e));
                }
            },
            Ok(Event::Text(t)) => text.push_str(&t.decode().unwrap_or_default()),
            Ok(Event::CData(t)) => text.push_str(&t.decode().unwrap_or_default()),
            Ok(Event::GeneralRef(g)) => text.push_str(&entity(&g.decode().unwrap_or_default()).unwrap_or_default()),
            Ok(Event::End(e)) => {
                let value = text.trim().to_string();
                text.clear();

                if !value.is_empty() {
                    fields.push((String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase(), value));
                }
            },
            _ => {},
        }
    }

    let get = |name: &str| fields.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());
    let list = |name: &str| -> Vec<String> {
        let value = get(name).unwrap_or_default();
        value.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
    };
    let m = &mut out.meta;

    m.title = get("title").unwrap_or_default();
    m.series = get("series");
    m.series_index = get("number").and_then(|n| n.parse().ok()).or_else(|| {
        // Western comics put the year their run began here; manga, which volume it is.
        get("volume").and_then(|v| v.parse::<f64>().ok()).filter(|v| *v < 1000.0)
    });

    if m.title.is_empty()
        && let Some(series) = &m.series
    {
        m.title = match (get("volume").filter(|_| get("number").is_none()), m.series_index) {
            (Some(_), Some(n)) => format!("{series}, Vol. {n}"),
            (None, Some(n)) => format!("{series} #{n}"),
            _ => series.clone(),
        };
    }

    let mut authors: Vec<String> = Vec::new();

    for role in ["writer", "penciller", "inker", "coverartist"] {
        for name in list(role) {
            if !authors.iter().any(|a| a.eq_ignore_ascii_case(&name)) {
                authors.push(name);
            }
        }
    }

    m.authors = authors;
    m.description = get("summary");
    m.publisher = get("publisher").or_else(|| get("imprint"));
    m.language = get("languageiso");
    m.genres = list("genre");

    m.published = get("year").filter(|y| y.len() == 4).map(|y| {
        let part = |name: &str| get(name).and_then(|v| v.parse::<u8>().ok()).filter(|n| (1..=31).contains(n));

        match (part("month").filter(|m| *m <= 12), part("day")) {
            (Some(month), Some(day)) => format!("{y}-{month:02}-{day:02}"),
            (Some(month), None) => format!("{y}-{month:02}"),
            _ => y,
        }
    });

    out.rtl = get("manga").is_some_and(|m| m.eq_ignore_ascii_case("YesAndRightToLeft"));
    out
}

fn page_info(e: &quick_xml::events::BytesStart) -> Option<PageInfo> {
    let image = attr(e, "image")?.trim().parse().ok()?;
    let dimension = |name: &str| attr(e, name).and_then(|v| v.trim().parse::<u32>().ok()).filter(|v| *v > 0);

    Some(PageInfo {
        image,
        kind: attr(e, "type"),
        bookmark: attr(e, "bookmark").map(|b| b.trim().to_string()).filter(|b| !b.is_empty()),
        size: dimension("imagewidth").zip(dimension("imageheight")),
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;

    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbImage::new(w, h).write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    fn cbz(files: &[(&str, Vec<u8>)]) -> ZipArchive<Cursor<Vec<u8>>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));

        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }

        ZipArchive::new(zip.finish().unwrap()).unwrap()
    }

    #[test]
    fn sorts_like_people_do() {
        let mut names = ["p10.jpg", "p2.jpg", "P1.jpg", "p02b.jpg", "cover.jpg"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["cover.jpg", "P1.jpg", "p2.jpg", "p02b.jpg", "p10.jpg"]);
        assert_eq!(natural("Vol 1/Ch 9/01.png", "Vol 1/Ch 10/01.png"), Ordering::Less);
    }

    #[test]
    fn reads_pages_in_order_with_their_sizes() {
        let file = cbz(&[
            ("010.png", png(4, 3)),
            ("002.png", png(2, 3)),
            ("__MACOSX/._002.png", vec![0; 10]),
            (".hidden.png", png(1, 1)),
            ("notes.txt", b"scanned by someone".to_vec()),
            ("001.png", png(2, 3)),
        ]);

        assert_eq!(pages(&file), ["001.png", "002.png", "010.png"]);
        let c = comic(file).unwrap();
        let names: Vec<_> = c.document.blocks.iter().map(|b| b.src.clone().unwrap()).collect();
        assert_eq!(names, ["001.png", "002.png", "010.png"]);
        assert_eq!((c.document.blocks[2].w, c.document.blocks[2].h), (Some(4), Some(3)));
        assert_eq!(c.document.length, 3);
        assert_eq!(c.document.blocks[1].at, 1);
        assert_eq!(c.meta.cover.as_deref(), Some("001.png"));
        assert!(c.document.chapters.is_empty());
        assert!(!c.document.rtl);
    }

    #[test]
    fn folders_are_chapters() {
        let file = cbz(&[
            ("Vol 1/Chapter_10/01.png", png(1, 1)),
            ("Vol 1/Chapter_9/02.png", png(1, 1)),
            ("Vol 1/Chapter_9/01.png", png(1, 1)),
        ]);

        let c = comic(file).unwrap();
        let chapters: Vec<_> = c.document.chapters.iter().map(|c| (c.title.as_str(), c.at)).collect();
        assert_eq!(chapters, [("Chapter 9", 0), ("Chapter 10", 2)]);
    }

    #[test]
    fn comic_info_says_the_rest() {
        let xml = r#"<?xml version="1.0"?>
<ComicInfo xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <Series>Dungeon Meshi</Series>
  <Volume>3</Volume>
  <Summary>Laios &amp; company go &lt;deeper&gt;.</Summary>
  <Year>2016</Year><Month>8</Month>
  <Writer>Ryoko Kui</Writer>
  <Penciller>Ryoko Kui, Someone Else</Penciller>
  <Publisher>Kadokawa</Publisher>
  <Genre>Fantasy, Comedy</Genre>
  <LanguageISO>ja</LanguageISO>
  <Manga>YesAndRightToLeft</Manga>
  <Pages>
    <Page Image="0" Type="FrontCover" ImageWidth="1200" ImageHeight="1800" />
    <Page Image="1" Bookmark="Chapter 15: Red Dragon" />
  </Pages>
</ComicInfo>"#;

        let file = cbz(&[("ComicInfo.xml", xml.as_bytes().to_vec()), ("a.png", png(2, 3)), ("b.png", png(6, 4))]);
        let c = comic(file).unwrap();

        assert_eq!(c.meta.title, "Dungeon Meshi, Vol. 3");
        assert_eq!((c.meta.series.as_deref(), c.meta.series_index), (Some("Dungeon Meshi"), Some(3.0)));
        assert_eq!(c.meta.authors, ["Ryoko Kui", "Someone Else"]);
        assert_eq!(c.meta.description.as_deref(), Some("Laios & company go <deeper>."));
        assert_eq!(c.meta.published.as_deref(), Some("2016-08"));
        assert_eq!(c.meta.genres, ["Fantasy", "Comedy"]);
        assert_eq!(c.meta.language.as_deref(), Some("ja"));
        assert!(c.document.rtl);
        assert_eq!((c.document.blocks[0].w, c.document.blocks[0].h), (Some(1200), Some(1800)));
        assert_eq!((c.document.blocks[1].w, c.document.blocks[1].h), (Some(6), Some(4)));
        assert_eq!(c.document.chapters.len(), 1);
        assert_eq!((c.document.chapters[0].title.as_str(), c.document.chapters[0].at), ("Chapter 15: Red Dragon", 1));
    }

    #[test]
    fn western_volumes_are_years() {
        let i = info("<ComicInfo><Series>Saga</Series><Volume>2012</Volume><Number>7</Number></ComicInfo>");
        assert_eq!((i.meta.title.as_str(), i.meta.series_index), ("Saga #7", Some(7.0)));
        let i = info("<ComicInfo><Series>Saga</Series><Volume>2012</Volume></ComicInfo>");
        assert_eq!((i.meta.title.as_str(), i.meta.series_index), ("Saga", None));
    }

    #[test]
    fn thumbnails_only_shrink() {
        let small = thumbnail(&png(400, 600), 100).unwrap();
        let decoded = image::load_from_memory(&small).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (100, 150));
        assert!(thumbnail(&png(80, 120), 100).is_none());
        assert!(thumbnail(b"not a picture", 100).is_none());
    }

    #[test]
    fn archives_without_pictures_are_not_comics() {
        let file = cbz(&[("readme.txt", b"hi".to_vec())]);
        assert!(comic(file).is_err());
    }
}
