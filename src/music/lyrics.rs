// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tokio::sync::Mutex as AsyncMutex;

use super::catalog::Track;
use crate::db::now;
use crate::state::AppState;

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Milliseconds in, for synced lyrics.
    pub start: Option<i64>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    File,
    Embedded,
    Online,
}

#[derive(Debug, Clone)]
pub struct Lyrics {
    pub synced: bool,
    pub lines: Vec<Line>,
    pub source: Source,
}

#[derive(Default)]
pub struct Fetches(Mutex<HashMap<String, Weak<AsyncMutex<()>>>>);

impl Fetches {
    fn for_path(&self, path: &str) -> Arc<AsyncMutex<()>> {
        let mut locks = self.0.lock().unwrap();
        locks.retain(|_, lock| lock.strong_count() > 0);

        if let Some(lock) = locks.get(path).and_then(Weak::upgrade) {
            return lock;
        }

        let lock = Arc::new(AsyncMutex::new(()));
        locks.insert(path.to_owned(), Arc::downgrade(&lock));
        lock
    }
}

fn timestamp(tag: &str) -> Option<i64> {
    let (m, rest) = tag.split_once(':')?;
    let m: i64 = m.trim().parse().ok()?;
    let secs: f64 = rest.trim().replace(',', ".").parse().ok()?;
    (secs >= 0.0).then(|| m * 60_000 + (secs * 1000.0).round() as i64)
}

/// LRC, or plain text when it has no timestamps.
pub fn parse(text: &str) -> (bool, Vec<Line>) {
    let mut offset = 0i64;
    let mut timed: Vec<Line> = Vec::new();
    let mut plain = Vec::new();

    for raw in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
        let mut rest = raw.trim();
        let mut starts = Vec::new();

        while let Some(body) = rest.strip_prefix('[') {
            let Some(end) = body.find(']') else { break };
            let tag = &body[..end];

            if let Some(ms) = timestamp(tag) {
                starts.push(ms);
            } else {
                let Some((key, value)) = tag.split_once(':') else { break };
                match key.trim().to_ascii_lowercase().as_str() {
                    "offset" => offset = value.trim().parse().unwrap_or(0),
                    "ar" | "al" | "ti" | "au" | "by" | "length" | "re" | "ve" | "la" => {},
                    _ => break,
                }
            }

            rest = body[end + 1..].trim_start();
        }

        let words = strip_word_times(rest);

        if starts.is_empty() {
            if !rest.is_empty() || raw.trim().is_empty() {
                plain.push(Line { start: None, text: words });
            }
        } else {
            for s in starts {
                timed.push(Line { start: Some(s), text: words.clone() });
            }
        }
    }

    if timed.is_empty() {
        while plain.last().is_some_and(|l| l.text.is_empty()) {
            plain.pop();
        }

        return (false, plain);
    }

    for l in &mut timed {
        l.start = l.start.map(|s| (s - offset).max(0));
    }

    timed.sort_by_key(|l| l.start);
    (true, timed)
}

/// Drops the per-word `<mm:ss.xx>` marks of enhanced LRC.
fn strip_word_times(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;

    while let Some(i) = rest.find('<') {
        match rest[i..].find('>') {
            Some(j) if timestamp(&rest[i + 1..i + j]).is_some() => {
                out.push_str(&rest[..i]);
                rest = &rest[i + j + 1..];
            },
            _ => {
                out.push_str(&rest[..=i]);
                rest = &rest[i + 1..];
            },
        }
    }

    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn usable(text: &str, source: Source) -> Option<Lyrics> {
    let (synced, lines) = parse(text);
    lines.iter().any(|l| !l.text.is_empty()).then_some(Lyrics { synced, lines, source })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

#[derive(Serialize)]
struct Lookup<'a> {
    track_name: &'a str,
    artist_name: String,
    album_name: &'a str,
    duration: i64,
}

impl<'a> From<&'a Track> for Lookup<'a> {
    fn from(track: &'a Track) -> Self {
        let album_artist =
            track.album_artist.as_deref().filter(|a| !a.is_empty() && *a != crate::library::music::VARIOUS_ARTISTS);

        Self {
            track_name: &track.title,
            artist_name: track
                .artists()
                .into_iter()
                .next()
                .unwrap_or_else(|| album_artist.unwrap_or(&track.artist).into()),
            album_name: &track.album,
            duration: track.duration.round() as i64,
        }
    }
}

async fn look_up(
    http: &reqwest::Client,
    base: &str,
    query: &Lookup<'_>,
) -> anyhow::Result<(Option<String>, Option<String>)> {
    let res = http.get(format!("{base}/api/get")).query(query).send().await?;

    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok((None, None));
    }

    let found: Found = res.error_for_status()?.json().await?;
    Ok((found.synced_lyrics.filter(|s| !s.trim().is_empty()), found.plain_lyrics.filter(|s| !s.trim().is_empty())))
}

/// A track's lyrics: a `.lrc` next to it, then its tags, then online.
/// Synced lyrics win over plain ones wherever they come from.
pub async fn get(state: &AppState, track: &Track) -> anyhow::Result<Option<Lyrics>> {
    let sidecar = Path::new(&track.path).with_extension("lrc");
    let file = tokio::fs::read_to_string(&sidecar).await.ok().and_then(|t| usable(&t, Source::File));

    if file.as_ref().is_some_and(|l| l.synced) {
        return Ok(file);
    }

    let embedded = if track.has_lyrics {
        let text: Option<String> =
            sqlx::query_scalar("SELECT lyrics FROM tracks WHERE id = ?").bind(track.id).fetch_one(&state.db).await?;

        text.and_then(|t| usable(&t, Source::Embedded))
    } else {
        None
    };

    if embedded.as_ref().is_some_and(|l| l.synced) {
        return Ok(embedded);
    }

    let local = file.or(embedded);
    let config = state.config.current();

    if !config.music.online_lyrics {
        return Ok(local);
    }

    let base = config.music.lyrics_url.trim().trim_end_matches('/');
    let (synced, plain) =
        online(&state.db, &state.music.lyrics, base, track, async |query| look_up(&state.http, base, query).await)
            .await?;

    if let Some(l) = synced.as_deref().and_then(|t| usable(t, Source::Online)) {
        return Ok(Some(l));
    }

    Ok(local.or_else(|| plain.as_deref().and_then(|t| usable(t, Source::Online))))
}

async fn online(
    db: &SqlitePool,
    fetches: &Fetches,
    base: &str,
    track: &Track,
    fetch: impl AsyncFnOnce(&Lookup<'_>) -> anyhow::Result<(Option<String>, Option<String>)>,
) -> anyhow::Result<(Option<String>, Option<String>)> {
    let query = Lookup::from(track);
    let lookup = hex::encode(Sha256::digest(serde_json::to_vec(&(base, &query))?));
    let lock = fetches.for_path(&track.path);
    let _guard = lock.lock().await;
    let cached: Option<(i64, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT fetched_at, synced, plain FROM lyrics WHERE track_path = ? AND lookup = ?")
            .bind(&track.path)
            .bind(&lookup)
            .fetch_optional(db)
            .await?;

    if let Some((at, synced, plain)) = &cached
        && *at > now() - 30 * 86400
    {
        return Ok((synced.clone(), plain.clone()));
    }

    match fetch(&query).await {
        Ok((synced, plain)) => {
            let result = sqlx::query(
                "INSERT INTO lyrics (track_path, synced, plain, fetched_at, lookup) VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT(track_path) DO UPDATE SET synced = excluded.synced, plain = excluded.plain,
                    fetched_at = excluded.fetched_at, lookup = excluded.lookup",
            )
            .bind(&track.path)
            .bind(&synced)
            .bind(&plain)
            .bind(now())
            .bind(&lookup)
            .execute(db)
            .await;

            if let Err(e) = result {
                tracing::debug!("caching lyrics for {}: {e:#}", track.path);
            }

            Ok((synced, plain))
        },
        Err(e) => {
            tracing::debug!("looking up lyrics for {}: {e:#}", track.path);
            Ok(cached.map(|(_, synced, plain)| (synced, plain)).unwrap_or_default())
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn online_lyrics_cache_tracks_lookup_metadata_for_hits_and_misses() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO tracks (id, library, path, size, mtime, album_key, title, artist, album, duration,
                                 codec, suffix, added_at)
             VALUES (1, 'music', '/track.flac', 1, 1, 'album', 'First', 'Artist', 'Album', 60, 'flac', 'flac', 1)",
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO lyrics (track_path, plain, fetched_at) VALUES ('/track.flac', 'old lyrics', ?)")
            .bind(now())
            .execute(&db)
            .await
            .unwrap();
        let fetches = Fetches::default();
        let base = "https://lyrics.example";

        for (title, plain) in [("First", Some("first lyrics")), ("Missing", None), ("Third", Some("third lyrics"))] {
            sqlx::query("UPDATE tracks SET title = ? WHERE id = 1").bind(title).execute(&db).await.unwrap();
            let track = super::super::catalog::track(&db, 1).await.unwrap().unwrap();
            let expected = (None, plain.map(str::to_string));
            let lyrics = online(&db, &fetches, base, &track, async |query| {
                assert_eq!(query.track_name, title);
                Ok(expected.clone())
            })
            .await
            .unwrap();
            assert_eq!(lyrics, expected);

            sqlx::query("UPDATE tracks SET mtime = mtime + 1 WHERE id = 1").execute(&db).await.unwrap();
            let rescanned = super::super::catalog::track(&db, 1).await.unwrap().unwrap();
            let cached =
                online(&db, &fetches, base, &rescanned, async |_| panic!("unchanged lookup should stay cached"))
                    .await
                    .unwrap();
            assert_eq!(cached, expected);
        }
    }

    #[test]
    fn synced_lyrics_keep_the_first_line_after_a_bom() {
        for prefix in ["", "\u{feff}"] {
            for suffix in ["", "\n[00:04.00]Second"] {
                let (synced, lines) = parse(&format!("{prefix}[00:01.00]First{suffix}"));
                assert!(synced);
                assert_eq!(lines.len(), if suffix.is_empty() { 1 } else { 2 });
                assert_eq!((lines[0].start, lines[0].text.as_str()), (Some(1000), "First"));
            }
        }
    }

    #[test]
    fn lrc() {
        let (synced, lines) = parse("[ar:Someone]\n[00:12.50]First\n[00:05.00][00:20.00]Chorus\n[offset:+500]\n");
        assert!(synced);
        let starts: Vec<_> = lines.iter().map(|l| (l.start.unwrap(), l.text.as_str())).collect();
        assert_eq!(starts, [(4500, "Chorus"), (12000, "First"), (19500, "Chorus")]);
    }

    #[test]
    fn enhanced_lrc_and_plain() {
        let (_, lines) = parse("[00:01.00]<00:01.00>Hello <00:01.50>there");
        assert_eq!(lines[0].text, "Hello there");
        let (synced, lines) = parse("Just\nwords\n\n");
        assert!(!synced);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn plain_lyrics_keep_bracketed_text_and_skip_metadata() {
        let (synced, lines) = parse("[ar:Artist]\n[Verse 1]\n[Call] and response [Echo]\n[Chorus]");
        assert!(!synced);
        let text: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(text, ["[Verse 1]", "[Call] and response [Echo]", "[Chorus]"]);

        let (synced, lines) = parse("[ti:Song]\n[00:01][Chorus]\n[offset:100]");
        assert!(synced);
        assert_eq!((lines[0].start, lines[0].text.as_str()), (Some(900), "[Chorus]"));
    }
}
