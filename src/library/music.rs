// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use lofty::file::FileType;
use lofty::prelude::*;
use lofty::probe::Probe;
use regex::Regex;
use serde::Serialize;

use super::parse;
use crate::db::now;
use crate::events::Event;
use crate::state::AppState;

pub const AUDIO_EXTENSIONS: &[&str] =
    &["flac", "mp3", "m4a", "aac", "ogg", "oga", "opus", "wav", "aif", "aiff", "ape", "wv", "mpc"];

pub const COVER_NAMES: &[&str] = &["cover", "folder", "front", "album", "albumart", "poster"];

pub const VARIOUS_ARTISTS: &str = "Various Artists";

static DISC_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:cd|dis[ck]|side)\s*[-_.]?\s*(?P<n>\d{1,2})\b").unwrap());

static NUMBERED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:(?P<d>\d)[-.])?(?P<n>\d{1,3})(?:\s*[-._)]\s*|\s+)(?P<t>.+)$").unwrap());

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|a| a.eq_ignore_ascii_case(e)))
}

/// The folder a release lives in: the track's own, or its parent when the
/// track sits in a `CD1`/`Disc 2` folder.
pub fn release_dir(path: &Path) -> (PathBuf, Option<i64>) {
    let dir = path.parent().unwrap_or(Path::new("/"));
    let name = dir.file_name().unwrap_or_default().to_string_lossy();

    match DISC_FOLDER.captures(&name) {
        Some(c) => (dir.parent().unwrap_or(dir).to_path_buf(), c["n"].parse().ok()),
        None => (dir.to_path_buf(), None),
    }
}

pub fn artist_sort(name: &str) -> String {
    parse::sort_title(name)
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub artists: Vec<String>,
    pub artist_sort: Option<String>,
    pub album: String,
    pub album_artist: Option<String>,
    pub album_artists: Vec<String>,
    pub album_artist_sort: Option<String>,
    pub album_sort: Option<String>,
    pub composers: Vec<String>,
    pub compilation: bool,
    pub disc: Option<i64>,
    pub disc_subtitle: Option<String>,
    pub number: Option<i64>,
    pub year: Option<i64>,
    pub release_date: Option<String>,
    pub original_date: Option<String>,
    pub genres: Vec<String>,
    pub release_types: Vec<String>,
    pub labels: Vec<String>,
    pub mbid: Option<String>,
    pub album_mbid: Option<String>,
    pub artist_mbids: Vec<String>,
    pub album_artist_mbids: Vec<String>,
    pub bpm: Option<i64>,
    pub comment: Option<String>,
    pub lyrics: Option<String>,
    pub duration: f64,
    pub codec: &'static str,
    pub suffix: String,
    pub bitrate: Option<i64>,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub channels: Option<i64>,
    pub embedded_art: bool,
    pub rg_track_gain: Option<f64>,
    pub rg_track_peak: Option<f64>,
    pub rg_album_gain: Option<f64>,
    pub rg_album_peak: Option<f64>,
}

impl Tags {
    pub fn album_key(&self, path: &Path) -> String {
        match &self.album_mbid {
            Some(mb) => format!("mb:{}", mb.to_lowercase()),
            None => format!("{}\0{}", self.album.to_lowercase(), release_dir(path).0.display()),
        }
    }
}

fn clean(s: &str) -> Option<String> {
    let s = s.trim().trim_matches('\0').trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn leading_number(s: &str) -> Option<f64> {
    let s = s.trim();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+')).unwrap_or(s.len());
    s[..end].parse().ok()
}

fn year_of(date: &str) -> Option<i64> {
    let digits: String = date.chars().skip_while(|c| !c.is_ascii_digit()).take(4).collect();
    digits.parse().ok().filter(|y| (1000..=9999).contains(y))
}

fn codec_of(ty: FileType, bit_depth: Option<u8>) -> &'static str {
    match ty {
        FileType::Aac => "aac",
        FileType::Aiff | FileType::Wav => "pcm",
        FileType::Ape => "ape",
        FileType::Flac => "flac",
        FileType::Mpeg => "mp3",
        FileType::Mp4 if bit_depth.is_some() => "alac",
        FileType::Mp4 => "aac",
        FileType::Mpc => "musepack",
        FileType::Opus => "opus",
        FileType::Vorbis => "vorbis",
        FileType::Speex => "speex",
        FileType::WavPack => "wavpack",
        _ => "unknown",
    }
}

fn unique(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    values.into_iter().filter(|v| seen.insert(v.to_lowercase())).collect()
}

pub fn read(path: &Path) -> anyhow::Result<Tags> {
    let file = Probe::open(path)?.guess_file_type()?.read()?;
    let props = file.properties();
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let one = |key: ItemKey| tag.and_then(|t| t.get_string(key)).and_then(clean);

    let many = |key: ItemKey| -> Vec<String> {
        tag.map(|t| t.get_strings(key).filter_map(clean).collect()).unwrap_or_default()
    };

    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let named = NUMBERED.captures(&stem);
    let (dir, folder_disc) = release_dir(path);

    let artist_values = many(ItemKey::TrackArtist);
    let mut artists = many(ItemKey::TrackArtists);

    if artists.is_empty() {
        artists = artist_values.clone();
    }

    let artist = match artist_values.len() {
        0 => artists.join(", "),
        _ => artist_values.join(", "),
    };

    let album_artist_values = many(ItemKey::AlbumArtist);
    let mut album_artists = many(ItemKey::AlbumArtists);

    if album_artists.is_empty() {
        album_artists = album_artist_values.clone();
    }

    let album_artist = (!album_artist_values.is_empty()).then(|| album_artist_values.join(", "));

    let recorded = one(ItemKey::RecordingDate).or_else(|| one(ItemKey::Year));
    let released = one(ItemKey::ReleaseDate);
    let original = one(ItemKey::OriginalReleaseDate);
    let year = recorded.as_deref().or(released.as_deref()).or(original.as_deref()).and_then(year_of);

    let gain = |key| one(key).as_deref().and_then(leading_number);
    let r128 = |key| one(key).and_then(|v| v.trim().parse::<f64>().ok()).map(|q| q / 256.0 + 5.0);
    let bit_depth = props.bit_depth();

    Ok(Tags {
        title: one(ItemKey::TrackTitle)
            .or_else(|| named.as_ref().map(|c| c["t"].trim().to_string()))
            .unwrap_or_else(|| stem.clone()),
        artist: if artist.is_empty() { album_artist.clone().unwrap_or_default() } else { artist },
        artists: unique(artists),
        artist_sort: one(ItemKey::TrackArtistSortOrder),
        album: one(ItemKey::AlbumTitle)
            .unwrap_or_else(|| dir.file_name().unwrap_or_default().to_string_lossy().to_string()),
        album_artist,
        album_artists: unique(album_artists),
        album_artist_sort: one(ItemKey::AlbumArtistSortOrder),
        album_sort: one(ItemKey::AlbumTitleSortOrder),
        composers: unique(many(ItemKey::Composer)),
        compilation: one(ItemKey::FlagCompilation).is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")),
        disc: tag
            .and_then(|t| t.disk())
            .map(i64::from)
            .filter(|&d| d > 0)
            .or(folder_disc)
            .or_else(|| filename_disc(named.as_ref())),
        disc_subtitle: one(ItemKey::SetSubtitle),
        number: tag.and_then(|t| t.track()).map(i64::from).or_else(|| named.as_ref().and_then(|c| c["n"].parse().ok())),
        year,
        release_date: released.or(recorded),
        original_date: original,
        genres: unique(many(ItemKey::Genre).iter().flat_map(|g| g.split(';').filter_map(clean)).collect::<Vec<_>>()),
        release_types: unique(
            many(ItemKey::MusicBrainzReleaseType)
                .iter()
                .flat_map(|g| g.split(';').filter_map(clean))
                .collect::<Vec<_>>(),
        ),
        labels: unique(many(ItemKey::Label)),
        mbid: one(ItemKey::MusicBrainzRecordingId),
        album_mbid: one(ItemKey::MusicBrainzReleaseId),
        artist_mbids: many(ItemKey::MusicBrainzArtistId),
        album_artist_mbids: many(ItemKey::MusicBrainzReleaseArtistId),
        bpm: one(ItemKey::IntegerBpm)
            .or_else(|| one(ItemKey::Bpm))
            .as_deref()
            .and_then(leading_number)
            .map(|b| b as i64),
        comment: one(ItemKey::Comment),
        lyrics: one(ItemKey::Lyrics).or_else(|| one(ItemKey::UnsyncLyrics)),
        duration: props.duration().as_secs_f64(),
        codec: codec_of(file.file_type(), bit_depth),
        suffix: path.extension().unwrap_or_default().to_string_lossy().to_lowercase(),
        bitrate: props.audio_bitrate().or(props.overall_bitrate()).map(i64::from),
        sample_rate: props.sample_rate().map(i64::from),
        bit_depth: bit_depth.map(i64::from),
        channels: props.channels().map(i64::from),
        embedded_art: file.tags().iter().any(|t| !t.pictures().is_empty()),
        rg_track_gain: gain(ItemKey::ReplayGainTrackGain).or_else(|| r128(ItemKey::R128TrackGain)),
        rg_track_peak: gain(ItemKey::ReplayGainTrackPeak),
        rg_album_gain: gain(ItemKey::ReplayGainAlbumGain).or_else(|| r128(ItemKey::R128AlbumGain)),
        rg_album_peak: gain(ItemKey::ReplayGainAlbumPeak),
    })
}

/// The front cover inside a file, or any picture when there's no front.
pub fn embedded_cover(path: &Path) -> Option<(Vec<u8>, String)> {
    let file = Probe::open(path).ok()?.guess_file_type().ok()?.read().ok()?;
    let pictures: Vec<_> = file.tags().iter().flat_map(|t| t.pictures()).collect();

    let pic = pictures
        .iter()
        .find(|p| p.pic_type() == lofty::picture::PictureType::CoverFront)
        .or_else(|| pictures.first())?;

    let mime = pic.mime_type().map(|m| m.as_str().to_string()).unwrap_or_else(|| "image/jpeg".into());
    Some((pic.data().to_vec(), mime))
}

#[derive(Debug)]
struct Found {
    path: PathBuf,
    size: i64,
    mtime: i64,
}

fn walk(root: &Path, download_dirs: &[PathBuf], out: &mut Vec<Found>) -> std::io::Result<()> {
    let mut entries = std::fs::read_dir(root)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }

        let path = entry.path();
        let ft = entry.file_type()?;
        let sym_meta = if ft.is_symlink() { Some(std::fs::metadata(&path)?) } else { None };
        let is_dir = ft.is_dir() || sym_meta.as_ref().is_some_and(|m| m.is_dir());

        if is_dir {
            let skip = !download_dirs.is_empty() && {
                let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
                download_dirs.iter().any(|d| d == &canonical)
            };

            if !skip {
                walk(&path, download_dirs, out)?;
            }
        } else if is_audio(&path) {
            let (size, mtime) = match sym_meta {
                Some(m) => {
                    let mt = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                    (m.len() as i64, mt.map(|d| d.as_secs() as i64).unwrap_or(0))
                },
                None => super::scanner::file_info(&path),
            };
            out.push(Found { path, size, mtime });
        }
    }
    Ok(())
}

fn read_all(files: Vec<Found>) -> Vec<(Found, anyhow::Result<Tags>)> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
    let chunk = files.len().div_ceil(threads).max(1);
    let mut files = files;
    let mut chunks = Vec::new();

    while !files.is_empty() {
        let rest = files.split_off(chunk.min(files.len()));
        chunks.push(std::mem::replace(&mut files, rest));
    }

    std::thread::scope(|s| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|c| {
                s.spawn(move || {
                    c.into_iter()
                        .map(|f| {
                            let tags = read(&f.path);
                            (f, tags)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();

        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

fn filename_disc(named: Option<&regex::Captures<'_>>) -> Option<i64> {
    named?.name("d")?.as_str().parse().ok().filter(|&d| d > 0)
}

fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

async fn update_index_revision(
    tx: &mut sqlx::SqliteConnection,
    name: &str,
    written: usize,
    removed: usize,
) -> sqlx::Result<()> {
    if written > 0 || removed > 0 {
        sqlx::query(
            "INSERT INTO music_index_revisions (library, revision)
                 VALUES (?, MAX(CAST(unixepoch('subsec') * 1000 AS INTEGER),
                                COALESCE((SELECT MAX(revision) + 1 FROM music_index_revisions), 0)))
                 ON CONFLICT(library) DO UPDATE SET revision = excluded.revision",
        )
        .bind(name)
        .execute(tx)
        .await?;
    }
    Ok(())
}

pub async fn scan(state: &AppState, name: &str, root: &Path, download_dirs: Vec<PathBuf>) -> anyhow::Result<()> {
    if scan_catalog(&state.db, &state.events, name, root, download_dirs).await? {
        crate::music::loudness::wake(state);
    }
    Ok(())
}

async fn scan_catalog(
    db: &sqlx::SqlitePool,
    events: &crate::events::Events,
    name: &str,
    root: &Path,
    download_dirs: Vec<PathBuf>,
) -> anyhow::Result<bool> {
    let started = std::time::Instant::now();

    let found = {
        let root = root.to_path_buf();

        tokio::task::spawn_blocking(move || {
            let mut out = Vec::new();
            walk(&root, &download_dirs, &mut out)?;
            Ok::<_, std::io::Error>(out)
        })
        .await??
    };

    let known: Vec<(i64, String, i64, i64, String)> =
        sqlx::query_as("SELECT id, path, size, mtime, album_key FROM tracks WHERE library = ?")
            .bind(name)
            .fetch_all(db)
            .await?;

    if found.is_empty() && !known.is_empty() {
        tracing::warn!(
            "library {name:?}: {} has no music; if it's a drive that isn't mounted, that's why. \
             Keeping the {} tracks already scanned",
            root.display(),
            known.len()
        );

        return Ok(false);
    }

    let unchanged: HashMap<&str, (i64, i64, &str)> =
        known.iter().map(|(_, p, s, m, k)| (p.as_str(), (*s, *m, k.as_str()))).collect();
    let present: HashSet<String> = found.iter().map(|f| f.path.to_string_lossy().to_string()).collect();

    let (same, changed): (Vec<Found>, Vec<Found>) = found.into_iter().partition(|f| {
        unchanged.get(f.path.to_string_lossy().as_ref()).is_some_and(|&(s, m, _)| s == f.size && m == f.mtime)
    });

    let mut affected_albums: HashSet<String> = HashSet::new();
    for f in &changed {
        if let Some(&(_, _, old_key)) = unchanged.get(f.path.to_string_lossy().as_ref()) {
            affected_albums.insert(old_key.to_string());
        }
    }

    let gone: Vec<i64> = known
        .iter()
        .filter(|(_, p, ..)| !present.contains(p))
        .map(|(id, _, _, _, old_key)| {
            affected_albums.insert(old_key.clone());
            *id
        })
        .collect();

    if changed.is_empty() && gone.is_empty() {
        let albums: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM albums WHERE library = ?").bind(name).fetch_one(db).await?;
        tracing::info!(
            "scanned {name:?} in {:.1?}: {albums} albums, {} tracks (0 new, 0 removed), 0 skipped",
            started.elapsed(),
            same.len()
        );
        events.send(Event::ScanFinished {
            library: name.to_string(),
            items: albums as usize,
            media: same.len(),
            skipped: 0,
        });
        return Ok(false);
    }

    let read = tokio::task::spawn_blocking(move || read_all(changed)).await?;

    let ts = now();
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let mut skipped = Vec::new();
    let mut new_tracks = 0usize;

    for (f, tags) in &read {
        let t = match tags {
            Ok(t) => t,
            Err(e) => {
                skipped.push((f.path.clone(), format!("can't read its tags: {e}")));
                continue;
            },
        };

        let album_key = t.album_key(&f.path);
        affected_albums.insert(album_key.clone());

        let inserted: bool = sqlx::query_scalar(
            "INSERT INTO tracks (library, path, size, mtime, album_key, title, artist, artists, artist_sort, album,
                album_artist, album_artists, album_artist_sort, album_sort, composers, compilation, disc, disc_subtitle,
                number, year, release_date, original_date, genres, release_types, labels, mbid, album_mbid,
                artist_mbids, album_artist_mbids, bpm, comment, lyrics, duration, codec, suffix, bitrate, sample_rate,
                bit_depth, channels, embedded_art, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21,
                ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38, ?39, ?40, ?41,
                ?42, ?43, ?44, ?45)
             ON CONFLICT(path) DO UPDATE SET
                library = excluded.library, size = excluded.size, mtime = excluded.mtime,
                album_key = excluded.album_key, title = excluded.title, artist = excluded.artist,
                artists = excluded.artists, artist_sort = excluded.artist_sort, album = excluded.album,
                album_artist = excluded.album_artist, album_artists = excluded.album_artists,
                album_artist_sort = excluded.album_artist_sort, album_sort = excluded.album_sort,
                composers = excluded.composers, compilation = excluded.compilation, disc = excluded.disc,
                disc_subtitle = excluded.disc_subtitle, number = excluded.number, year = excluded.year,
                release_date = excluded.release_date, original_date = excluded.original_date,
                genres = excluded.genres, release_types = excluded.release_types, labels = excluded.labels,
                mbid = excluded.mbid, album_mbid = excluded.album_mbid, artist_mbids = excluded.artist_mbids,
                album_artist_mbids = excluded.album_artist_mbids, bpm = excluded.bpm, comment = excluded.comment,
                lyrics = excluded.lyrics, duration = excluded.duration, codec = excluded.codec,
                suffix = excluded.suffix, bitrate = excluded.bitrate, sample_rate = excluded.sample_rate,
                bit_depth = excluded.bit_depth, channels = excluded.channels, embedded_art = excluded.embedded_art,
                rg_track_gain = excluded.rg_track_gain, rg_track_peak = excluded.rg_track_peak,
                rg_album_gain = excluded.rg_album_gain, rg_album_peak = excluded.rg_album_peak,
                loudness = NULL, peak = NULL, analyzed = 0
             RETURNING added_at = ?45",
        )
        .bind(name)
        .bind(f.path.to_string_lossy().to_string())
        .bind(f.size)
        .bind(f.mtime)
        .bind(&album_key)
        .bind(&t.title)
        .bind(&t.artist)
        .bind(json(&t.artists))
        .bind(&t.artist_sort)
        .bind(&t.album)
        .bind(&t.album_artist)
        .bind(json(&t.album_artists))
        .bind(&t.album_artist_sort)
        .bind(&t.album_sort)
        .bind(json(&t.composers))
        .bind(t.compilation)
        .bind(t.disc)
        .bind(&t.disc_subtitle)
        .bind(t.number)
        .bind(t.year)
        .bind(&t.release_date)
        .bind(&t.original_date)
        .bind(json(&t.genres))
        .bind(json(&t.release_types))
        .bind(json(&t.labels))
        .bind(&t.mbid)
        .bind(&t.album_mbid)
        .bind(json(&t.artist_mbids))
        .bind(json(&t.album_artist_mbids))
        .bind(t.bpm)
        .bind(&t.comment)
        .bind(&t.lyrics)
        .bind(t.duration)
        .bind(t.codec)
        .bind(&t.suffix)
        .bind(t.bitrate)
        .bind(t.sample_rate)
        .bind(t.bit_depth)
        .bind(t.channels)
        .bind(t.embedded_art)
        .bind(t.rg_track_gain)
        .bind(t.rg_track_peak)
        .bind(t.rg_album_gain)
        .bind(t.rg_album_peak)
        .bind(ts)
        .fetch_one(&mut *tx)
        .await?;

        if inserted {
            new_tracks += 1;
        }
    }

    let changed = !read.is_empty() || !gone.is_empty();

    if changed {
        let scope = if known.is_empty() { None } else { Some(&affected_albums) };
        derive(&mut tx, name, ts, scope, &gone).await?;
        update_index_revision(&mut tx, name, read.len() - skipped.len(), gone.len()).await?;
    }

    sqlx::query("DELETE FROM skipped WHERE library = ? AND path NOT IN (SELECT path FROM tracks)")
        .bind(name)
        .execute(&mut *tx)
        .await?;

    for (path, reason) in &skipped {
        tracing::warn!("skipped {}: {reason}", path.display());

        sqlx::query("INSERT OR REPLACE INTO skipped (path, library, reason, seen_at) VALUES (?, ?, ?, ?)")
            .bind(path.to_string_lossy().to_string())
            .bind(name)
            .bind(reason)
            .bind(ts)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;

    let (tracks, albums): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM tracks WHERE library = ?1), (SELECT COUNT(*) FROM albums WHERE library = ?1)",
    )
    .bind(name)
    .fetch_one(db)
    .await?;

    tracing::info!(
        "scanned {name:?} in {:.1?}: {albums} albums, {tracks} tracks ({} read, {new_tracks} new, {} removed, {} unchanged), {} skipped",
        started.elapsed(),
        read.len(),
        gone.len(),
        same.len(),
        skipped.len(),
    );

    events.send(Event::ScanFinished {
        library: name.to_string(),
        items: albums as usize,
        media: tracks as usize,
        skipped: skipped.len(),
    });

    if changed {
        events.send(Event::LibraryChanged { library: name.to_string() });
    }

    Ok(true)
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    path: String,
    album_key: String,
    artist: String,
    artists: String,
    artist_sort: Option<String>,
    album: String,
    album_artist: Option<String>,
    album_artists: String,
    album_artist_sort: Option<String>,
    album_sort: Option<String>,
    composers: String,
    compilation: bool,
    disc: Option<i64>,
    disc_subtitle: Option<String>,
    year: Option<i64>,
    release_date: Option<String>,
    original_date: Option<String>,
    genres: String,
    release_types: String,
    labels: String,
    album_mbid: Option<String>,
    artist_mbids: String,
    album_artist_mbids: String,
    embedded_art: bool,
    added_at: i64,
}

fn list(s: &str) -> Vec<String> {
    serde_json::from_str(s).unwrap_or_default()
}

fn most_common<'a>(values: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut counts: Vec<(&str, usize)> = Vec::new();

    for v in values {
        match counts.iter_mut().find(|(k, _)| *k == v) {
            Some((_, n)) => *n += 1,
            None => counts.push((v, 1)),
        }
    }

    counts.into_iter().rev().max_by_key(|(_, n)| *n).map(|(v, _)| v)
}

#[derive(Default)]
struct ArtistInfo {
    name: String,
    sort: Option<String>,
    mbid: Option<String>,
}

struct TrackCredits {
    id: i64,
    artists: Vec<ArtistInfo>,
    composers: Vec<ArtistInfo>,
}

struct AlbumCredits {
    artist: String,
    compilation: bool,
    artists: Vec<ArtistInfo>,
    tracks: Vec<TrackCredits>,
}

impl AlbumCredits {
    fn artists(&self) -> impl Iterator<Item = &ArtistInfo> {
        self.artists.iter().chain(self.tracks.iter().flat_map(|t| t.artists.iter().chain(&t.composers)))
    }
}

fn artist_credits(names: Vec<String>, sort: Option<&String>, mbids: Vec<String>) -> Vec<ArtistInfo> {
    let sort = sort.filter(|_| names.len() == 1);
    names
        .into_iter()
        .enumerate()
        .map(|(i, name)| ArtistInfo { name, sort: sort.cloned(), mbid: mbids.get(i).cloned() })
        .collect()
}

fn album_credits(tracks: &[Row]) -> AlbumCredits {
    let first = &tracks[0];
    let tagged_artist = most_common(tracks.iter().filter_map(|t| t.album_artist.as_deref()));
    let flagged = tracks.iter().any(|t| t.compilation);
    let one_artist = tracks.iter().all(|t| t.artist == first.artist);

    let (artist, album_artists, compilation) = match tagged_artist {
        Some(a) => {
            let names = tracks
                .iter()
                .find(|t| t.album_artist.as_deref() == Some(a))
                .map(|t| list(&t.album_artists))
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| vec![a.to_string()]);

            (a.to_string(), names, flagged)
        },
        None if !flagged && one_artist && !first.artist.is_empty() => {
            let names = list(&first.artists);
            (first.artist.clone(), if names.is_empty() { vec![first.artist.clone()] } else { names }, false)
        },
        None => (VARIOUS_ARTISTS.to_string(), vec![VARIOUS_ARTISTS.to_string()], true),
    };

    let source = tracks.iter().find(|t| t.album_artist.as_deref() == Some(artist.as_str())).unwrap_or(first);

    let artists = artist_credits(album_artists, source.album_artist_sort.as_ref(), list(&source.album_artist_mbids));
    let tracks = tracks
        .iter()
        .map(|t| {
            let mut names = list(&t.artists);
            if names.is_empty() && !t.artist.is_empty() {
                names.push(t.artist.clone());
            }
            let artists = artist_credits(names, t.artist_sort.as_ref(), list(&t.artist_mbids));
            let composers = artist_credits(list(&t.composers), None, Vec::new());
            TrackCredits { id: t.id, artists, composers }
        })
        .collect();

    AlbumCredits { artist, compilation, artists, tracks }
}

async fn album_tracks(
    tx: &mut sqlx::SqliteConnection,
    library: &str,
    keys: Option<&HashSet<String>>,
) -> sqlx::Result<Vec<Row>> {
    let filter = if keys.is_some() { "AND album_key IN (SELECT value FROM json_each(?2))" } else { "" };
    let sql = format!(
        "SELECT id, path, album_key, artist, artists, artist_sort, album, album_artist, album_artists,
                album_artist_sort, album_sort, composers, compilation, disc, disc_subtitle, year, release_date,
                original_date, genres, release_types, labels, album_mbid, artist_mbids, album_artist_mbids,
                embedded_art, added_at
         FROM tracks WHERE library = ?1 {filter} ORDER BY album_key, disc, number, path"
    );
    let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(library);
    if let Some(keys) = keys {
        query = query.bind(json(keys));
    }
    query.fetch_all(tx).await
}

async fn previous_artist_keys(
    tx: &mut sqlx::SqliteConnection,
    library: &str,
    albums: &HashSet<String>,
) -> sqlx::Result<HashSet<String>> {
    let keys = sqlx::query_scalar(
        "WITH affected_albums AS (
             SELECT id FROM albums WHERE library = ?1 AND key IN (SELECT value FROM json_each(?2))
         )
         SELECT key FROM artists WHERE id IN (
             SELECT artist_id FROM album_artists WHERE album_id IN (SELECT id FROM affected_albums)
             UNION
             SELECT ta.artist_id FROM tracks t JOIN track_artists ta ON ta.track_id = t.id
             WHERE t.album_id IN (SELECT id FROM affected_albums)
         )",
    )
    .bind(library)
    .bind(json(albums))
    .fetch_all(tx)
    .await?;

    Ok(keys.into_iter().collect())
}

async fn related_album_keys(
    tx: &mut sqlx::SqliteConnection,
    library: &str,
    artists: &HashSet<String>,
) -> sqlx::Result<HashSet<String>> {
    let keys = sqlx::query_scalar(
        "WITH affected_artists AS (
             SELECT id FROM artists WHERE library = ?1 AND key IN (SELECT value FROM json_each(?2))
         )
         SELECT key FROM albums WHERE library = ?1 AND id IN (
             SELECT album_id FROM album_artists WHERE artist_id IN (SELECT id FROM affected_artists)
             UNION
             SELECT t.album_id FROM track_artists ta JOIN tracks t ON t.id = ta.track_id
             WHERE ta.artist_id IN (SELECT id FROM affected_artists)
         )",
    )
    .bind(library)
    .bind(json(artists))
    .fetch_all(tx)
    .await?;

    Ok(keys.into_iter().collect())
}

/// Works out albums and artists from the tracks' tags, and links them up.
/// An incremental derivation rebuilds affected albums and refreshes the artists they credit.
async fn derive(
    tx: &mut sqlx::SqliteConnection,
    library: &str,
    ts: i64,
    affected: Option<&HashSet<String>>,
    gone: &[i64],
) -> anyhow::Result<()> {
    let mut artist_keys = match affected {
        Some(keys) if keys.is_empty() => return Ok(()),
        Some(keys) => previous_artist_keys(tx, library, keys).await?,
        None => HashSet::new(),
    };

    for chunk in gone.chunks(500) {
        let ids = chunk.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM tracks WHERE id IN ({ids})"))).execute(&mut *tx).await?;
    }

    let rows = album_tracks(tx, library, affected).await?;
    let groups: Vec<_> =
        rows.chunk_by(|a, b| a.album_key == b.album_key).map(|tracks| (tracks, album_credits(tracks))).collect();

    let related_rows = if let Some(keys) = affected {
        artist_keys.extend(groups.iter().flat_map(|(_, credits)| credits.artists()).map(|a| a.name.to_lowercase()));
        let mut related = related_album_keys(tx, library, &artist_keys).await?;
        related.retain(|key| !keys.contains(key));
        album_tracks(tx, library, Some(&related)).await?
    } else {
        Vec::new()
    };

    let related_credits: Vec<_> = related_rows
        .chunk_by(|a, b| a.album_key == b.album_key)
        .map(|tracks| (tracks, album_credits(tracks)))
        .collect();

    // Preserve full derivation's album order when several credits supply different tags.
    let mut artists: HashMap<String, ArtistInfo> = HashMap::new();
    let mut credits: Vec<_> = groups.iter().chain(&related_credits).collect();
    if affected.is_some() {
        credits.sort_unstable_by_key(|(tracks, _)| &tracks[0].album_key);
    }
    for (_, album) in credits {
        for credit in album.artists() {
            let key = credit.name.to_lowercase();
            if affected.is_some() && !artist_keys.contains(&key) {
                continue;
            }

            let a = artists.entry(key).or_default();
            if a.name.is_empty() {
                a.name.clone_from(&credit.name);
            }
            if a.sort.is_none() {
                a.sort.clone_from(&credit.sort);
            }
            if a.mbid.is_none() {
                a.mbid.clone_from(&credit.mbid);
            }
        }
    }

    let mut keep_albums = Vec::new();

    for (tracks, credits) in &groups {
        let first = &tracks[0];
        let key = &first.album_key;
        let title = most_common(tracks.iter().map(|t| t.album.as_str())).unwrap_or(&first.album);

        let mut genres = Vec::new();
        let mut discs: Vec<(i64, String)> = Vec::new();

        for t in *tracks {
            for g in list(&t.genres) {
                if !genres.contains(&g) {
                    genres.push(g);
                }
            }
            if let (Some(d), Some(s)) = (t.disc, &t.disc_subtitle)
                && !discs.iter().any(|(n, _)| *n == d)
            {
                discs.push((d, s.clone()));
            }
        }

        let dir = release_dir(Path::new(&first.path)).0;
        let cover = tracks.iter().find(|t| t.embedded_art).map(|t| t.id);
        let sort_title = first.album_sort.clone().unwrap_or_else(|| parse::sort_title(title));
        let added = tracks.iter().map(|t| t.added_at).min().unwrap_or(ts);

        let album_id: i64 = sqlx::query_scalar(
            "INSERT INTO albums (library, key, title, sort_title, artist, year, release_date, original_date, genres,
                release_types, labels, disc_titles, compilation, mbid, dir, cover_track, added_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(library, key) DO UPDATE SET
                title = excluded.title, sort_title = excluded.sort_title, artist = excluded.artist,
                year = excluded.year, release_date = excluded.release_date, original_date = excluded.original_date,
                genres = excluded.genres, release_types = excluded.release_types, labels = excluded.labels,
                disc_titles = excluded.disc_titles, compilation = excluded.compilation, mbid = excluded.mbid,
                dir = excluded.dir, cover_track = excluded.cover_track,
                added_at = MIN(albums.added_at, excluded.added_at)
             RETURNING id",
        )
        .bind(library)
        .bind(key)
        .bind(title)
        .bind(&sort_title)
        .bind(&credits.artist)
        .bind(tracks.iter().filter_map(|t| t.year).min())
        .bind(tracks.iter().find_map(|t| t.release_date.clone()))
        .bind(tracks.iter().find_map(|t| t.original_date.clone()))
        .bind(json(&genres))
        .bind(
            tracks
                .iter()
                .map(|t| list(&t.release_types))
                .find(|l| !l.is_empty())
                .map(|l| json(&l))
                .unwrap_or("[]".into()),
        )
        .bind(tracks.iter().map(|t| list(&t.labels)).find(|l| !l.is_empty()).map(|l| json(&l)).unwrap_or("[]".into()))
        .bind(json(&discs))
        .bind(credits.compilation)
        .bind(&first.album_mbid)
        .bind(dir.to_string_lossy().to_string())
        .bind(cover)
        .bind(added)
        .fetch_one(&mut *tx)
        .await?;

        keep_albums.push(album_id);

        sqlx::query(
            "UPDATE tracks SET album_id = ? WHERE library = ? AND album_key = ? AND (album_id IS NULL OR album_id != ?)",
        )
        .bind(album_id)
        .bind(library)
        .bind(key)
        .bind(album_id)
        .execute(&mut *tx)
        .await?;
    }

    match affected {
        None => {
            let ids = keep_albums.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM albums WHERE library = ? AND id NOT IN ({})",
                if ids.is_empty() { "-1".to_string() } else { ids }
            )))
            .bind(library)
            .execute(&mut *tx)
            .await?;
        },
        Some(keys) => {
            let present_keys: HashSet<&str> = groups.iter().map(|(tracks, _)| tracks[0].album_key.as_str()).collect();
            let gone_keys: Vec<&str> = keys.iter().map(String::as_str).filter(|k| !present_keys.contains(k)).collect();
            for chunk in gone_keys.chunks(500) {
                let placeholders = std::iter::repeat_n("?", chunk.len()).collect::<Vec<_>>().join(",");
                let sql = format!("DELETE FROM albums WHERE library = ? AND key IN ({placeholders})");
                let mut q = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(library);
                for &k in chunk {
                    q = q.bind(k);
                }
                q.execute(&mut *tx).await?;
            }
        },
    }

    let mut artist_ids: HashMap<String, i64> = HashMap::new();

    for (key, a) in &artists {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO artists (library, key, name, sort_name, mbid, added_at) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT(library, key) DO UPDATE SET name = excluded.name, sort_name = excluded.sort_name,
                mbid = excluded.mbid
             RETURNING id",
        )
        .bind(library)
        .bind(key)
        .bind(&a.name)
        .bind(a.sort.as_deref().map(str::to_lowercase).unwrap_or_else(|| artist_sort(&a.name)))
        .bind(&a.mbid)
        .bind(ts)
        .fetch_one(&mut *tx)
        .await?;

        artist_ids.insert(key.clone(), id);
    }

    match affected {
        None => {
            let ids = artist_ids.values().map(i64::to_string).collect::<Vec<_>>().join(",");
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM artists WHERE library = ? AND id NOT IN ({})",
                if ids.is_empty() { "-1".to_string() } else { ids }
            )))
            .bind(library)
            .execute(&mut *tx)
            .await?;

            sqlx::query("DELETE FROM album_artists WHERE album_id IN (SELECT id FROM albums WHERE library = ?)")
                .bind(library)
                .execute(&mut *tx)
                .await?;

            sqlx::query("DELETE FROM track_artists WHERE track_id IN (SELECT id FROM tracks WHERE library = ?)")
                .bind(library)
                .execute(&mut *tx)
                .await?;
        },
        Some(_) => {
            for chunk in keep_albums.chunks(500) {
                let ids = chunk.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
                sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM album_artists WHERE album_id IN ({ids})")))
                    .execute(&mut *tx)
                    .await?;
            }
            let track_ids: Vec<i64> = groups.iter().flat_map(|(_, c)| c.tracks.iter().map(|t| t.id)).collect();
            for chunk in track_ids.chunks(500) {
                let ids = chunk.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
                sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM track_artists WHERE track_id IN ({ids})")))
                    .execute(&mut *tx)
                    .await?;
            }
        },
    }

    for (&album_id, (_, credits)) in keep_albums.iter().zip(&groups) {
        for (i, artist) in credits.artists.iter().enumerate() {
            sqlx::query("INSERT OR IGNORE INTO album_artists (album_id, artist_id, position) VALUES (?, ?, ?)")
                .bind(album_id)
                .bind(artist_ids[&artist.name.to_lowercase()])
                .bind(i as i64)
                .execute(&mut *tx)
                .await?;
        }

        for track in &credits.tracks {
            for (role, artists) in [("artist", &track.artists), ("composer", &track.composers)] {
                for (i, artist) in artists.iter().enumerate() {
                    sqlx::query(
                        "INSERT OR IGNORE INTO track_artists (track_id, artist_id, role, position) VALUES (?, ?, ?, ?)",
                    )
                    .bind(track.id)
                    .bind(artist_ids[&artist.name.to_lowercase()])
                    .bind(role)
                    .bind(i as i64)
                    .execute(&mut *tx)
                    .await?;
                }
            }
        }
    }

    if affected.is_some() {
        for album in keep_albums {
            crate::music::loudness::refresh_album(tx, album).await?;
        }

        sqlx::query(
            "DELETE FROM artists WHERE library = ?
               AND id NOT IN (SELECT artist_id FROM album_artists)
               AND id NOT IN (SELECT artist_id FROM track_artists)",
        )
        .bind(library)
        .execute(&mut *tx)
        .await?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Events;

    struct MusicLibrary(PathBuf);

    impl MusicLibrary {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("cobia-music-scan-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&root).unwrap();
            Self(root)
        }

        fn wav(&self, file: &str) -> PathBuf {
            let path = self.0.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();

            let mut wav = b"RIFF".to_vec();
            wav.extend(16036u32.to_le_bytes());
            wav.extend(b"WAVEfmt ");
            wav.extend(16u32.to_le_bytes());
            wav.extend(1u16.to_le_bytes()); // PCM
            wav.extend(1u16.to_le_bytes()); // mono
            wav.extend(8000u32.to_le_bytes());
            wav.extend(16000u32.to_le_bytes());
            wav.extend(2u16.to_le_bytes());
            wav.extend(16u16.to_le_bytes());
            wav.extend(b"data");
            wav.extend(16000u32.to_le_bytes());
            wav.resize(16044, 0);
            std::fs::write(&path, wav).unwrap();
            path
        }

        async fn scan(&self, db: &sqlx::SqlitePool, events: &Events) {
            scan_catalog(db, events, "Music", &self.0, Vec::new()).await.unwrap();
        }
    }

    impl Drop for MusicLibrary {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn music_db() -> sqlx::SqlitePool {
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn unchanged_scan_reports_catalog_totals_without_notifying_a_change() {
        let library = MusicLibrary::new();
        library.wav("Alpha/1.wav");
        library.wav("Beta/1.wav");
        library.wav("Beta/2.wav");
        let db = music_db().await;
        let events = Events::new();
        let mut rx = events.subscribe();

        for changed in [true, false] {
            library.scan(&db, &events).await;
            let Event::ScanFinished { library, items, media, skipped } = rx.try_recv().unwrap() else {
                panic!("expected ScanFinished");
            };
            assert_eq!(library, "Music");
            assert_eq!((items, media, skipped), (2, 3, 0));
            if changed {
                assert!(matches!(rx.try_recv(), Ok(Event::LibraryChanged { .. })));
            }
            assert!(rx.try_recv().is_err());
        }
    }

    #[tokio::test]
    async fn scan_refreshes_measured_album_loudness_when_tracks_change() {
        let library = MusicLibrary::new();
        library.wav("Album/01 - Quiet.wav");
        let louder = library.wav("Album/02 - Loud.wav");
        let db = music_db().await;
        let events = Events::new();
        library.scan(&db, &events).await;
        sqlx::query("UPDATE tracks SET loudness = CASE WHEN number = 1 THEN -30 ELSE -10 END, analyzed = 1")
            .execute(&db)
            .await
            .unwrap();
        let mut tx = db.begin().await.unwrap();
        let album: i64 = sqlx::query_scalar("SELECT id FROM albums").fetch_one(&mut *tx).await.unwrap();
        crate::music::loudness::refresh_album(&mut tx, album).await.unwrap();
        tx.commit().await.unwrap();
        let loudness: f64 = sqlx::query_scalar("SELECT loudness FROM albums").fetch_one(&db).await.unwrap();
        assert!((loudness + 12.967).abs() < 0.001);

        std::fs::remove_file(louder).unwrap();
        library.scan(&db, &events).await;
        let loudness: Option<f64> = sqlx::query_scalar("SELECT loudness FROM albums").fetch_one(&db).await.unwrap();
        assert_eq!(loudness, Some(-30.0));
        let track: (i64, f64) = sqlx::query_as("SELECT analyzed, loudness FROM tracks").fetch_one(&db).await.unwrap();
        assert_eq!(track, (1, -30.0));

        let new_track = library.wav("Album/3.wav");
        library.scan(&db, &events).await;
        let loudness: Option<f64> = sqlx::query_scalar("SELECT loudness FROM albums").fetch_one(&db).await.unwrap();
        assert_eq!(loudness, None);

        std::fs::remove_file(new_track).unwrap();
        library.scan(&db, &events).await;
        let loudness: Option<f64> = sqlx::query_scalar("SELECT loudness FROM albums").fetch_one(&db).await.unwrap();
        assert_eq!(loudness, Some(-30.0));
    }

    #[tokio::test]
    async fn incremental_artist_sort_matches_full_derivation_as_tags_change() {
        use lofty::config::WriteOptions;
        use lofty::tag::{Tag, TagType};

        for sort_key in [ItemKey::TrackArtistSortOrder, ItemKey::AlbumArtistSortOrder] {
            let library = MusicLibrary::new();
            let mut timestamp = 0;
            let mut write_track = |file, sort: Option<&str>| {
                let path = library.wav(file);
                let mut tag = Tag::new(TagType::Id3v2);
                tag.insert_text(ItemKey::TrackArtist, "Ada Smith".into());
                tag.insert_text(ItemKey::AlbumArtist, "Ada Smith".into());
                if let Some(sort) = sort {
                    tag.insert_text(sort_key, sort.into());
                }
                tag.save_to_path(&path, WriteOptions::default()).unwrap();
                timestamp += 1;
                std::fs::File::options()
                    .write(true)
                    .open(path)
                    .unwrap()
                    .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(timestamp))
                    .unwrap();
            };
            write_track("Alpha/1.wav", Some("Smith, Ada"));
            write_track("Beta/1.wav", None);

            let db = music_db().await;
            let events = Events::new();
            library.scan(&db, &events).await;
            let artist: (i64, String) =
                sqlx::query_as("SELECT id, sort_name FROM artists").fetch_one(&db).await.unwrap();
            assert_eq!(artist.1, "smith, ada");

            for (file, tag, expected) in [
                ("Beta/2.wav", None, "smith, ada"),
                ("Beta/1.wav", Some("Ada, Smith"), "smith, ada"),
                ("Alpha/1.wav", None, "ada, smith"),
                ("Alpha/1.wav", Some("Smith, Ada"), "smith, ada"),
                ("Beta/1.wav", None, "smith, ada"),
                ("Alpha/1.wav", None, "ada smith"),
                ("Beta/1.wav", Some("Ada, Smith"), "ada, smith"),
            ] {
                write_track(file, tag);
                library.scan(&db, &events).await;
                let incremental: (i64, String) =
                    sqlx::query_as("SELECT id, sort_name FROM artists").fetch_one(&db).await.unwrap();
                assert_eq!(incremental, (artist.0, expected.to_string()), "{sort_key:?} on {file} with {tag:?}");

                let mut tx = db.begin().await.unwrap();
                derive(&mut tx, "Music", now(), None, &[]).await.unwrap();
                let full: (i64, String) =
                    sqlx::query_as("SELECT id, sort_name FROM artists").fetch_one(&mut *tx).await.unwrap();
                assert_eq!(incremental, full);
                tx.rollback().await.unwrap();
            }

            std::fs::remove_file(library.0.join("Beta/1.wav")).unwrap();
            std::fs::remove_file(library.0.join("Beta/2.wav")).unwrap();
            library.scan(&db, &events).await;
            let remaining: (i64, String) =
                sqlx::query_as("SELECT id, sort_name FROM artists").fetch_one(&db).await.unwrap();
            assert_eq!(remaining, (artist.0, "ada smith".to_string()));
        }
    }

    #[tokio::test]
    async fn index_revision_advances_on_removal_and_retag_only_for_changed_libraries() {
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let mut tx = db.begin().await.unwrap();
        let mut last = 0;
        for (written, removed) in [(1, 0), (0, 1), (1, 0), (0, 0)] {
            update_index_revision(&mut tx, "Music", written, removed).await.unwrap();
            let revision: i64 =
                sqlx::query_scalar("SELECT revision FROM music_index_revisions WHERE library = 'Music'")
                    .fetch_one(&mut *tx)
                    .await
                    .unwrap();
            if written + removed > 0 {
                assert!(revision > last);
            } else {
                assert_eq!(revision, last);
            }
            last = revision;
        }
        update_index_revision(&mut tx, "Other", 1, 0).await.unwrap();
        let revision: i64 = sqlx::query_scalar("SELECT revision FROM music_index_revisions WHERE library = 'Music'")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(revision, last);
    }

    #[test]
    fn disc_folders_fold_into_the_release() {
        let (dir, disc) = release_dir(Path::new("/m/Artist/Album (2001)/CD2/01 Song.flac"));
        assert_eq!(dir, Path::new("/m/Artist/Album (2001)"));
        assert_eq!(disc, Some(2));
        let (dir, disc) = release_dir(Path::new("/m/Artist/Album/Disc 1/01.flac"));
        assert_eq!(dir, Path::new("/m/Artist/Album"));
        assert_eq!(disc, Some(1));
        let (dir, disc) = release_dir(Path::new("/m/Artist/Discovery/01.flac"));
        assert_eq!(dir, Path::new("/m/Artist/Discovery"));
        assert_eq!(disc, None);
    }

    #[test]
    fn numbered_file_names() {
        let c = NUMBERED.captures("03 - Song Name").unwrap();
        assert_eq!((&c["n"], &c["t"]), ("03", "Song Name"));
        let c = NUMBERED.captures("1-07 Song").unwrap();
        assert_eq!((&c["d"], &c["n"], &c["t"]), ("1", "07", "Song"));
        assert_eq!(filename_disc(Some(&c)), Some(1));
        assert_eq!(filename_disc(NUMBERED.captures("2-01 Part Two").as_ref()), Some(2));
        assert_eq!(filename_disc(NUMBERED.captures("0-01 Intro").as_ref()), None);
        assert_eq!(filename_disc(NUMBERED.captures("03 - Song Name").as_ref()), None);
        assert!(NUMBERED.captures("Song").is_none());
    }

    #[test]
    fn replaygain_values() {
        assert_eq!(leading_number("-6.54 dB"), Some(-6.54));
        assert_eq!(leading_number("+1.20 dB"), Some(1.2));
        assert_eq!(leading_number("0.988"), Some(0.988));
        assert_eq!(year_of("2004-05-01"), Some(2004));
        assert_eq!(year_of("abc"), None);
    }

    #[tokio::test]
    #[ignore]
    async fn bench_music_derive() {
        let albums = 200usize;
        let tracks_per_album = 10usize;
        let root = std::env::temp_dir().join(format!("cobia-bench-music-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = crate::db::open(&root.join("cobia.db")).await.unwrap();
        let ts = now();

        let mut tx = db.begin().await.unwrap();
        for a in 0..albums {
            let key = format!("album-{a:04}");
            let artist = format!("Artist {:03}", a % 50);
            let album = format!("Album {a:04}");
            let artists_json = format!("[\"{artist}\"]");
            for t in 1..=tracks_per_album {
                let path = format!("/music/{artist}/{album}/{t:02} Track.flac");
                sqlx::query(
                    "INSERT INTO tracks (library, path, size, mtime, album_key, title, artist, artists, album,
                        album_artist, album_artists, disc, number, year, genres, duration, codec, suffix, added_at)
                     VALUES ('Music', ?, 30000000, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, 2024, '[\"Electronic\"]', 210.0, 'flac', 'flac', ?)",
                )
                .bind(&path)
                .bind(ts)
                .bind(&key)
                .bind(format!("Track {t}"))
                .bind(&artist)
                .bind(&artists_json)
                .bind(&album)
                .bind(&artist)
                .bind(&artists_json)
                .bind(t as i64)
                .bind(ts)
                .execute(&mut *tx)
                .await
                .unwrap();
            }
        }
        tx.commit().await.unwrap();

        // 1. Initial full derive (200 albums, 2,000 tracks)
        let t0 = std::time::Instant::now();
        let mut tx = db.begin().await.unwrap();
        derive(&mut tx, "Music", ts, None, &[]).await.unwrap();
        tx.commit().await.unwrap();
        let d_full = t0.elapsed();

        // 2. Simulate 1 track added to album-0000 and incremental re-derive
        let affected = HashSet::from(["album-0000".to_string()]);
        let t0 = std::time::Instant::now();
        let mut tx = db.begin().await.unwrap();
        sqlx::query(
            "INSERT INTO tracks (library, path, size, mtime, album_key, title, artist, artists, album,
                album_artist, album_artists, disc, number, year, genres, duration, codec, suffix, added_at)
             VALUES ('Music', '/music/Artist 000/Album 0000/11 Bonus.flac', 30000000, ?, 'album-0000', 'Bonus',
                'Artist 000', '[\"Artist 000\"]', 'Album 0000', 'Artist 000', '[\"Artist 000\"]', 1, 11, 2024,
                '[\"Electronic\"]', 210.0, 'flac', 'flac', ?)",
        )
        .bind(ts)
        .bind(ts)
        .execute(&mut *tx)
        .await
        .unwrap();
        derive(&mut tx, "Music", ts, Some(&affected), &[]).await.unwrap();
        tx.commit().await.unwrap();
        let d_inc = t0.elapsed();

        println!("\n=== Music Catalog Derive Benchmarks ({albums} albums, {} tracks) ===", albums * tracks_per_album);
        println!("1. initial full derive:              {:.2}ms", d_full.as_secs_f64() * 1000.0);
        println!("2. incremental derive (+1 track):    {:.2}ms", d_inc.as_secs_f64() * 1000.0);

        db.close().await;
        let _ = std::fs::remove_dir_all(&root);
    }
}
