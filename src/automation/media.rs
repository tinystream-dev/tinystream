// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::LazyLock;

use async_graphql::Enum;
use regex::Regex;
use serde::{Deserialize, Serialize};

use super::sources::Release;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "kebab-case")]
pub enum AddMediaKind {
    Show,
    Movie,
    Book,
    Music,
}

impl AddMediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Movie => "movie",
            Self::Book => "book",
            Self::Music => "music",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "show" => Some(Self::Show),
            "movie" => Some(Self::Movie),
            "book" => Some(Self::Book),
            "music" => Some(Self::Music),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMedia {
    pub kind: AddMediaKind,
    pub title: String,
    pub subtitle: Option<String>,
    pub year: Option<i64>,
    pub format: Option<String>,
}

static LEADING_BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:\[[^\]]+\]|\([^)]+\))\s*").unwrap());
static TRAILING_BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*(?:\[[^\]]+\]|\([^)]+\))\s*$").unwrap());
static YEAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b((?:19|20)\d{2})\b").unwrap());
static EPISODE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\bS\d{1,3}E\d{1,4}\b|\bS\d{1,3}\b|\b\d{1,2}x\d{1,4}\b|\bSeason\s*\d+\b|\bEpisode\s*\d+\b|\s-\s*\d{2,4}(?:\s|$|\[|\())").unwrap()
});
static VIDEO_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:2160p|1080p|720p|480p|4k|uhd|x26[45]|h\.?26[45]|hevc|av1|web-?dl|webrip|blu-?ray|bdrip|bdremux|remux|dvdrip|mkv|mp4)\b").unwrap()
});
static BOOK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:epub|kepub|fb2|mobi|azw3?|cbz|cbr|pdf|ebook|e-book|light\s*novel|web\s*novel|novel|ln|omnibus|j-novel|yen\s*press|seven\s*seas|cross\s*infinite)\b").unwrap()
});
static MUSIC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:flac|mp3|alac|aac|opus|ogg|wav|dsd|320\s*kbps|v0|24\s*bit|16\s*bit|hi-?res|cd\s*rip|web-?flac|ost|soundtrack|discography|album|single)\b").unwrap()
});
static VOLUME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:vol(?:ume)?s?\.?\s*\d+(?:\s*[-–~]\s*(?:vol(?:ume)?\.?\s*)?\d+)?|v\d{1,3}(?:\s*[-–~]\s*v?\d{1,3})?)\b").unwrap()
});
static FORMAT_BOOK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(kepub|epub|fb2(?:\.zip)?|mobi|azw3?|pdf|txt)\b").unwrap());
static FORMAT_MUSIC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(24\s*bit\s*flac|flac|alac|mp3\s*320|320\s*kbps|mp3|aac|opus|ogg|wav)\b").unwrap()
});
static FORMAT_VIDEO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(2160p|4k|1080p|720p|480p|blu-?ray|web-?dl|hevc|av1)\b").unwrap());
static CUT_VIDEO_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\s+-\s*\d{1,4}.*|\s+\b(?:S\d{1,3}(?:E\d{1,4})?|Season\s*\d+|2160p|1080p|720p|480p|4k|UHD|WEB-?DL|WEBRip|Blu-?Ray|BDRip|REMUX|x26[45]|H\.?26[45]|HEVC|AV1)\b.*)$").unwrap()
});
static CUT_BOOK_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\s+\b(?:epub|kepub|fb2|mobi|azw3?|pdf|digital|retail|ebook|e-book|light\s*novel|ln|eng|english)\b.*$",
    )
    .unwrap()
});
static CUT_MUSIC_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s+\b(?:flac|mp3|alac|aac|opus|ogg|wav|320\s*kbps|24\s*bit|16\s*bit|hi-?res|cd\s*rip|web-?flac|web|lossless)\b.*$").unwrap()
});
static FILE_EXT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\.(?:mkv|mp4|avi|epub|kepub|fb2|txt|zip|rar|7z|flac|mp3|m4a)$").unwrap());
static MULTI_SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{2,}").unwrap());

pub fn classify_release(release: &Release) -> AddMediaKind {
    if let Some(kind) = classify_categories(&release.categories) {
        return kind;
    }

    let title = &release.title;
    let is_video = VIDEO_RE.is_match(title);

    if !is_video && BOOK_RE.is_match(title) {
        return AddMediaKind::Book;
    }
    if !is_video && MUSIC_RE.is_match(title) {
        return AddMediaKind::Music;
    }
    if !is_video && VOLUME_RE.is_match(title) && !EPISODE_RE.is_match(title) {
        return AddMediaKind::Book;
    }
    if EPISODE_RE.is_match(title) {
        return AddMediaKind::Show;
    }
    if is_video && YEAR_RE.is_match(title) {
        return AddMediaKind::Movie;
    }

    AddMediaKind::Show
}

fn classify_categories(categories: &[String]) -> Option<AddMediaKind> {
    for raw in categories {
        let lower = raw.trim().to_ascii_lowercase();
        if let Ok(code) = lower.parse::<u32>() {
            match code {
                7000..=7999 => return Some(AddMediaKind::Book),
                3000..=3999 => return Some(AddMediaKind::Music),
                2000..=2999 => return Some(AddMediaKind::Movie),
                5000..=5999 => return Some(AddMediaKind::Show),
                _ => {},
            }
        }

        if matches!(lower.as_str(), "3_1" | "3_2" | "3_3")
            || lower.contains("book")
            || lower.contains("literature")
            || lower.contains("novel")
            || lower.contains("ebook")
            || lower.contains("epub")
        {
            return Some(AddMediaKind::Book);
        }

        if matches!(lower.as_str(), "2_1" | "2_2")
            || lower.contains("audio")
            || lower.contains("music")
            || lower.contains("lossless")
            || lower.contains("lossy")
            || lower.contains("soundtrack")
        {
            return Some(AddMediaKind::Music);
        }

        if lower.contains("movie") || lower.contains("film") {
            return Some(AddMediaKind::Movie);
        }

        if matches!(lower.as_str(), "1_1" | "1_2" | "1_3" | "1_4" | "4_1" | "4_2" | "4_3" | "4_4")
            || lower.contains("anime")
            || lower.contains("tv")
            || lower.contains("series")
            || lower.contains("show")
        {
            return Some(AddMediaKind::Show);
        }
    }

    None
}

pub fn parse_media_release(release: &Release) -> ParsedMedia {
    let kind = classify_release(release);
    let raw = release.title.trim();

    let format = match kind {
        AddMediaKind::Book => FORMAT_BOOK_RE.find(raw).map(|m| m.as_str().to_ascii_uppercase()),
        AddMediaKind::Music => FORMAT_MUSIC_RE.find(raw).map(|m| m.as_str().to_ascii_uppercase()),
        AddMediaKind::Show | AddMediaKind::Movie => FORMAT_VIDEO_RE.find(raw).map(|m| m.as_str().to_ascii_uppercase()),
    };

    let year = YEAR_RE.captures(raw).and_then(|c| c[1].parse::<i64>().ok()).filter(|&y| (1900..=2099).contains(&y));

    let volume =
        if kind == AddMediaKind::Book { VOLUME_RE.find(raw).map(|m| m.as_str().trim().to_string()) } else { None };

    let mut cleaned = FILE_EXT_RE.replace(raw, "").into_owned();
    while LEADING_BRACKETS.is_match(&cleaned) {
        cleaned = LEADING_BRACKETS.replace(&cleaned, "").into_owned();
    }
    while TRAILING_BRACKETS.is_match(&cleaned) {
        cleaned = TRAILING_BRACKETS.replace(&cleaned, "").into_owned();
    }

    // Replace dot/underscore separators when there are no spaces.
    if !cleaned.contains(' ') && (cleaned.contains('.') || cleaned.contains('_')) {
        cleaned = cleaned.replace(['.', '_'], " ");
    } else {
        cleaned = cleaned.replace('_', " ");
    }

    cleaned = match kind {
        AddMediaKind::Show | AddMediaKind::Movie => CUT_VIDEO_TAIL.replace(&cleaned, "").into_owned(),
        AddMediaKind::Book => CUT_BOOK_TAIL.replace(&cleaned, "").into_owned(),
        AddMediaKind::Music => CUT_MUSIC_TAIL.replace(&cleaned, "").into_owned(),
    };

    if kind == AddMediaKind::Book {
        cleaned = VOLUME_RE.replace(&cleaned, "").into_owned();
    }

    if let Some(y) = year {
        cleaned = cleaned.replace(&format!("({y})"), "").replace(&format!("[{y}]"), "");
        if kind != AddMediaKind::Book {
            let suffix = format!(" {y}");
            if cleaned.ends_with(&suffix) {
                cleaned.truncate(cleaned.len() - suffix.len());
            }
        }
    }

    let cleaned = MULTI_SPACE
        .replace_all(&cleaned, " ")
        .trim()
        .trim_matches(|c: char| matches!(c, '-' | '–' | '—' | ':' | '|' | '/'))
        .trim()
        .to_string();

    let (title, subtitle) = match kind {
        AddMediaKind::Music => {
            if let Some((artist, album)) = cleaned.split_once(" - ") {
                let artist = artist.trim();
                let album = album.trim();
                if !artist.is_empty() && !album.is_empty() {
                    (album.to_string(), Some(artist.to_string()))
                } else {
                    (cleaned, None)
                }
            } else {
                (cleaned, None)
            }
        },
        AddMediaKind::Book => {
            if let Some((left, right)) = cleaned.split_once(" by ") {
                let left = left.trim();
                let right = right.trim();
                if !left.is_empty() && !right.is_empty() {
                    let sub = match volume {
                        Some(v) => Some(format!("{right} · {v}")),
                        None => Some(right.to_string()),
                    };
                    (left.to_string(), sub)
                } else {
                    (cleaned, volume)
                }
            } else {
                (cleaned, volume)
            }
        },
        AddMediaKind::Show | AddMediaKind::Movie => (cleaned, None),
    };

    let title = if title.is_empty() { raw.to_string() } else { title };
    ParsedMedia { kind, title, subtitle, year, format }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(title: &str, categories: &[&str]) -> Release {
        Release {
            title: title.into(),
            source: "feed".into(),
            link: "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567".into(),
            info_hash: None,
            size: None,
            seeders: Some(5),
            leechers: Some(1),
            published: None,
            page: None,
            categories: categories.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    #[test]
    fn classifies_light_novels_and_books() {
        let r = rel("[J-Novel Club] Ascendance of a Bookworm Part 1 Vol. 01-03 (EPUB) [Digital]", &["3_1"]);
        let parsed = parse_media_release(&r);
        assert_eq!(parsed.kind, AddMediaKind::Book);
        assert_eq!(parsed.title, "Ascendance of a Bookworm Part 1");
        assert_eq!(parsed.subtitle.as_deref(), Some("Vol. 01-03"));
        assert_eq!(parsed.format.as_deref(), Some("EPUB"));

        let r2 = rel("Spice and Wolf Vol. 01-24 [Light Novel] [EPUB]", &[]);
        assert_eq!(classify_release(&r2), AddMediaKind::Book);
    }

    #[test]
    fn classifies_music_releases() {
        let r = rel("Kensuke Ushio - Chainsaw Man Original Soundtrack (2022) [FLAC 24bit]", &["2_1"]);
        let parsed = parse_media_release(&r);
        assert_eq!(parsed.kind, AddMediaKind::Music);
        assert_eq!(parsed.title, "Chainsaw Man Original Soundtrack");
        assert_eq!(parsed.subtitle.as_deref(), Some("Kensuke Ushio"));
        assert_eq!(parsed.year, Some(2022));
        assert_eq!(parsed.format.as_deref(), Some("FLAC"));

        let r2 = rel("Artist - Album Name [320kbps] [MP3]", &["3010"]);
        assert_eq!(classify_release(&r2), AddMediaKind::Music);
    }

    #[test]
    fn classifies_shows_and_movies() {
        let show = rel("[SubsPlease] Sousou no Frieren - 05 (1080p) [A1B2C3D4].mkv", &["1_2"]);
        let parsed_show = parse_media_release(&show);
        assert_eq!(parsed_show.kind, AddMediaKind::Show);
        assert_eq!(parsed_show.title, "Sousou no Frieren");
        assert_eq!(parsed_show.format.as_deref(), Some("1080P"));

        let movie = rel("Quiet.Forest.2024.1080p.BluRay.x264-GROUP.mkv", &["2040"]);
        let parsed_movie = parse_media_release(&movie);
        assert_eq!(parsed_movie.kind, AddMediaKind::Movie);
        assert_eq!(parsed_movie.title, "Quiet Forest");
        assert_eq!(parsed_movie.year, Some(2024));
    }
}
