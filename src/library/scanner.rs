// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use notify::{RecursiveMode, Watcher};
use tokio::sync::mpsc;

use super::parse::{self, FileKind};
use crate::config::{Config, LibraryKind};
use crate::db::now;
use crate::events::Event;
use crate::media::VideoRevision;
use crate::state::AppState;

#[derive(PartialEq)]
pub enum Request {
    Prune,
    Scan(String),
}

type ScanTarget = (String, String, LibraryKind);

fn scan_targets(config: &Config) -> Vec<ScanTarget> {
    config.libraries.iter().map(|l| (l.name.clone(), l.path.clone(), l.kind)).collect()
}

#[derive(Clone)]
pub struct Scanner {
    tx: mpsc::UnboundedSender<Request>,
}

impl Scanner {
    pub fn new() -> (Self, mpsc::UnboundedReceiver<Request>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self { tx }, rx)
    }

    pub fn request(&self, library: &str) {
        let _ = self.tx.send(Request::Scan(library.to_string()));
    }

    fn reconcile(&self, previous: &[ScanTarget], current: &[ScanTarget]) {
        let _ = self.tx.send(Request::Prune);

        for target in current {
            if !previous.contains(target) {
                self.request(&target.0);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Show,
    Movie,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Show => "show",
            Kind::Movie => "movie",
        }
    }
}

#[derive(Debug)]
struct FoundItem {
    path: PathBuf,
    kind: Kind,
    title: String,
    year: Option<i64>,
    media: Vec<FoundMedia>,
}

#[derive(Debug)]
struct FoundMedia {
    path: PathBuf,
    ep: Option<parse::EpisodeNumber>,
    season: Option<u32>,
    revision: VideoRevision,
}

#[derive(Default)]
struct Walk {
    download_dirs: Vec<PathBuf>,
    items: Vec<FoundItem>,
    skipped: Vec<(PathBuf, String)>,
    failures: Vec<PathBuf>,
}

impl Walk {
    fn unreadable(&mut self, path: &Path) {
        self.failures.push(path.to_path_buf());
        self.skip(path, "incomplete scan: can't read this folder or entry; existing catalog kept");
    }

    fn ensure_complete(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.failures.is_empty(),
            "incomplete scan; keeping the existing catalog because these paths could not be read: {}",
            self.failures.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        );
        Ok(())
    }

    fn skip(&mut self, path: &Path, reason: impl Into<String>) {
        self.skipped.push((path.to_path_buf(), reason.into()));
    }
}

fn sorted_entries(dir: &Path) -> std::io::Result<Vec<std::fs::DirEntry>> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    Ok(entries)
}

fn is_hidden(entry: &std::fs::DirEntry) -> bool {
    entry.file_name().to_string_lossy().starts_with('.')
}

fn meta_info(m: &std::fs::Metadata) -> (i64, i64) {
    let mtime = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    (m.len() as i64, mtime.map(|d| d.as_secs() as i64).unwrap_or(0))
}

pub(super) fn file_info(path: &Path) -> (i64, i64) {
    std::fs::metadata(path).map(|m| meta_info(&m)).unwrap_or((0, 0))
}

#[cfg(feature = "torrent")]
fn download_dirs(state: &AppState, config: &crate::config::Config) -> Vec<PathBuf> {
    crate::automation::engine::download_dirs(state, config)
}

#[cfg(not(feature = "torrent"))]
fn download_dirs(_state: &AppState, _config: &crate::config::Config) -> Vec<PathBuf> {
    Vec::new()
}

fn is_download_dir(path: &Path, download_dirs: &[PathBuf]) -> bool {
    if download_dirs.is_empty() {
        return false;
    }
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    download_dirs.iter().any(|d| d == &path)
}

fn walk(root: &Path, download_dirs: &[PathBuf]) -> std::io::Result<Walk> {
    let mut walk = Walk { download_dirs: download_dirs.to_vec(), ..Default::default() };
    let mut title_dirs = Vec::new();

    for entry in sorted_entries(root)? {
        let path = entry.path();

        if is_hidden(&entry) || is_download_dir(&path, download_dirs) {
            continue;
        }

        let Ok(ft) = entry.file_type() else {
            walk.unreadable(&path);
            continue;
        };

        let is_dir = if ft.is_dir() {
            true
        } else if ft.is_symlink() {
            let Ok(meta) = std::fs::metadata(&path) else {
                walk.unreadable(&path);
                continue;
            };
            meta.is_dir()
        } else {
            false
        };

        if !is_dir {
            if matches!(parse::file_kind(&path), FileKind::Video) {
                walk.skip(&path, "video at the library root; put it in a folder: `Title (Year)/file` for a movie, `Show/Season 01/… S01E01` for a show");
            }

            continue;
        }

        title_dirs.push(path);
    }

    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
    if title_dirs.len() < 4 || threads <= 1 {
        for dir in &title_dirs {
            walk_title_folder(dir, &mut walk);
        }
        return Ok(walk);
    }

    let chunk_size = title_dirs.len().div_ceil(threads).max(1);
    let partials: Vec<Walk> = std::thread::scope(|s| {
        let handles: Vec<_> = title_dirs
            .chunks(chunk_size)
            .map(|chunk| {
                s.spawn(move || {
                    let mut sub = Walk { download_dirs: download_dirs.to_vec(), ..Default::default() };
                    for dir in chunk {
                        walk_title_folder(dir, &mut sub);
                    }
                    sub
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("walk worker")).collect()
    });

    for sub in partials {
        walk.items.extend(sub.items);
        walk.skipped.extend(sub.skipped);
        walk.failures.extend(sub.failures);
    }

    Ok(walk)
}

fn walk_title_folder(dir: &Path, walk: &mut Walk) {
    let Ok(entries) = sorted_entries(dir) else {
        return walk.unreadable(dir);
    };

    let name = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
    let (title, year) = parse::title_and_year(&name);

    let mut seasons = Vec::new();
    let mut other_dirs = Vec::new();
    let mut videos = Vec::new();

    for entry in entries {
        if is_hidden(&entry) {
            continue;
        }

        let path = entry.path();

        let Ok(metadata) = std::fs::metadata(&path) else {
            walk.unreadable(&path);
            continue;
        };
        if metadata.is_dir() {
            if is_download_dir(&path, &walk.download_dirs) {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().to_string();

            match parse::season_number(&dir_name) {
                Some(n) => seasons.push((n, path)),
                None => other_dirs.push(path),
            }
        } else if matches!(parse::file_kind(&path), FileKind::Video) {
            videos.push((path, VideoRevision::from_metadata(&metadata)));
        }
    }

    if !seasons.is_empty() {
        for (v, _) in &videos {
            walk.skip(v, "video outside a season folder; move it into e.g. `Season 01`");
        }

        for d in &other_dirs {
            walk.skip(d, "folder isn't a season folder (expected a name like `Season 01`, `S01` or `Specials`)");
        }

        let mut media = Vec::new();
        let mut seen: HashMap<(u32, u32), PathBuf> = HashMap::new();

        for (folder_season, season_dir) in seasons {
            walk_season_folder(&season_dir, folder_season, &mut media, &mut seen, walk);
        }

        if media.is_empty() {
            return walk.skip(dir, "show has season folders but no playable episodes or extras");
        }

        walk.items.push(FoundItem { path: dir.to_path_buf(), kind: Kind::Show, title, year, media });
    } else if videos
        .iter()
        .filter(|(v, _)| parse::episode_number(&v.file_stem().unwrap_or_default().to_string_lossy()).is_some())
        .count()
        >= 2
    {
        walk.skip(
            dir,
            "looks like a show, but the episodes aren't in a season folder; move them into e.g. `Season 01`",
        );
    } else if !videos.is_empty() {
        let (samples, mut mains): (Vec<_>, Vec<_>) = videos
            .into_iter()
            .partition(|(v, _)| parse::is_sample(&v.file_stem().unwrap_or_default().to_string_lossy()));

        for (s, _) in &samples {
            walk.skip(s, "sample file");
        }

        if mains.is_empty() {
            return walk.skip(dir, "movie folder only contains samples");
        }

        mains.sort_by_key(|(_, revision)| std::cmp::Reverse(revision.size));
        let (main, revision) = mains.remove(0);

        for (extra, _) in &mains {
            walk.skip(
                extra,
                format!(
                    "extra video in a movie folder; only the largest file ({}) is used",
                    main.file_name().unwrap_or_default().to_string_lossy()
                ),
            );
        }

        for d in &other_dirs {
            walk.skip(d, "folders inside a movie folder are ignored");
        }

        walk.items.push(FoundItem {
            path: dir.to_path_buf(),
            kind: Kind::Movie,
            title,
            year,
            media: vec![FoundMedia { path: main, ep: None, season: None, revision }],
        });
    } else {
        walk.skip(dir, "no season folders and no videos inside; not a show or a movie");
    }
}

fn walk_season_folder(
    dir: &Path,
    folder_season: u32,
    media: &mut Vec<FoundMedia>,
    seen: &mut HashMap<(u32, u32), PathBuf>,
    walk: &mut Walk,
) {
    let Ok(entries) = sorted_entries(dir) else {
        return walk.unreadable(dir);
    };

    for entry in entries {
        if is_hidden(&entry) {
            continue;
        }

        let path = entry.path();

        let Ok(metadata) = std::fs::metadata(&path) else {
            walk.unreadable(&path);
            continue;
        };
        if metadata.is_dir() {
            if is_download_dir(&path, &walk.download_dirs) {
                continue;
            }
            if !entry.file_type().is_ok_and(|ft| ft.is_symlink()) {
                walk_extras(&path, folder_season, media, walk);
            }

            continue;
        }

        match parse::file_kind(&path) {
            FileKind::Video => {},
            FileKind::Quiet => continue,
            FileKind::Other => {
                tracing::debug!("ignoring {} (not a video)", path.display());
                continue;
            },
        }

        let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();

        if parse::is_sample(&stem) {
            walk.skip(&path, "sample file");
            continue;
        }

        let Some(mut ep) = parse::episode_number(&stem) else {
            if folder_season == 0 {
                let revision = VideoRevision::from_metadata(&metadata);
                media.push(FoundMedia { path, ep: None, season: Some(0), revision });
                continue;
            }

            walk.skip(&path, "no SxxEyy episode number in the file name (e.g. `Show S01E05.mkv`)");
            continue;
        };

        if ep.season != folder_season {
            tracing::debug!(
                "{} says season {} but lives in a season {} folder; the folder wins",
                path.display(),
                ep.season,
                folder_season
            );

            ep.season = folder_season;
        }

        if let Some(first) = seen.get(&(ep.season, ep.episode)) {
            walk.skip(
                &path,
                format!(
                    "duplicate of S{:02}E{:02} ({})",
                    ep.season,
                    ep.episode,
                    first.file_name().unwrap_or_default().to_string_lossy()
                ),
            );

            continue;
        }

        seen.insert((ep.season, ep.episode), path.clone());
        let revision = VideoRevision::from_metadata(&metadata);
        media.push(FoundMedia { path, ep: Some(ep), season: Some(folder_season), revision });
    }
}

fn walk_extras(dir: &Path, season: u32, media: &mut Vec<FoundMedia>, walk: &mut Walk) {
    let Ok(entries) = sorted_entries(dir) else {
        return walk.unreadable(dir);
    };

    for entry in entries {
        if is_hidden(&entry) {
            continue;
        }

        let path = entry.path();

        let Ok(metadata) = std::fs::metadata(&path) else {
            walk.unreadable(&path);
            continue;
        };
        if metadata.is_dir() {
            if is_download_dir(&path, &walk.download_dirs) {
                continue;
            }
            if !entry.file_type().is_ok_and(|ft| ft.is_symlink()) {
                walk_extras(&path, season, media, walk);
            }
        } else if matches!(parse::file_kind(&path), FileKind::Video) {
            if parse::is_sample(&path.file_stem().unwrap_or_default().to_string_lossy()) {
                walk.skip(&path, "sample file");
                continue;
            }

            let revision = VideoRevision::from_metadata(&metadata);
            media.push(FoundMedia { path, ep: None, season: Some(season), revision });
        }
    }
}

pub fn spawn_worker(state: Arc<AppState>, mut rx: mpsc::UnboundedReceiver<Request>) {
    tokio::spawn(async move {
        while let Some(first) = rx.recv().await {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let mut pending = vec![first];

            while let Ok(more) = rx.try_recv() {
                if !pending.contains(&more) {
                    pending.push(more);
                }
            }

            for request in pending {
                let Request::Scan(library) = request else {
                    if let Err(e) = prune_removed_libraries(&state.db, &state.config.current().libraries).await {
                        tracing::error!("pruning library catalogs failed: {e:#}");
                    }
                    continue;
                };

                if let Err(e) = scan_library(&state, &library).await {
                    tracing::error!("scanning {library:?} failed: {e:#}");
                }
            }
        }
    });
}

async fn scan_library(state: &Arc<AppState>, name: &str) -> anyhow::Result<()> {
    let config = state.config.current();
    let Some(library) = config.library(name) else { return Ok(()) };

    let root = match library.resolved_path(state.config.config_dir()) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("library {name:?}: {e:#}");
            return Ok(());
        },
    };

    if !root.is_dir() {
        tracing::error!(
            "library {name:?}: {} doesn't exist or isn't a folder; keeping what was already scanned",
            root.display()
        );

        return Ok(());
    }

    state.events.send(Event::ScanStarted { library: name.to_string() });

    if library.is_music() {
        return super::music::scan(state, name, &root, download_dirs(state, &config)).await;
    }

    if library.is_books() {
        return super::books::scan(state, name, &root, download_dirs(state, &config)).await;
    }

    let started = std::time::Instant::now();

    let walk = {
        let root = root.clone();
        let download_dirs = download_dirs(state, &config);
        tokio::task::spawn_blocking(move || walk(&root, &download_dirs)).await??
    };

    if let Err(error) = walk.ensure_complete() {
        for path in &walk.failures {
            sqlx::query("INSERT OR REPLACE INTO skipped (path, library, reason, seen_at) VALUES (?, ?, ?, ?)")
                .bind(path.to_string_lossy().as_ref())
                .bind(name)
                .bind("incomplete scan: path could not be read; existing catalog kept")
                .bind(now())
                .execute(&state.db)
                .await?;
        }
        state.events.send(Event::ScanFinished {
            library: name.to_string(),
            items: walk.items.len(),
            media: 0,
            skipped: walk.skipped.len(),
        });
        return Err(error);
    }
    let db = &state.db;

    let existing: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM items WHERE library = ?").bind(name).fetch_one(db).await?;

    if walk.items.is_empty() && existing > 0 {
        tracing::warn!(
            "library {name:?}: {} is empty; if it's a drive that isn't mounted, that's why. \
             Keeping the {existing} titles already scanned",
            root.display()
        );

        return Ok(());
    }

    apply_scan(db, &state.events, name, &walk, started).await?;
    state.metadata.wake();
    crate::media::probe::fill_missing_durations(state.clone(), name.to_string());
    Ok(())
}

async fn apply_scan(
    db: &sqlx::SqlitePool,
    events: &crate::events::Events,
    name: &str,
    walk: &Walk,
    started: std::time::Instant,
) -> anyhow::Result<()> {
    let ts = now();

    // Pre-load current catalog state outside any write transaction so no-op and small incremental
    // scans never contend on SQLite's writer lock.
    let existing_items_rows: Vec<(i64, String, String, String, Option<i64>)> =
        sqlx::query_as("SELECT id, path, kind, folder_title, folder_year FROM items WHERE library = ?")
            .bind(name)
            .fetch_all(db)
            .await?;
    let existing_items: HashMap<String, (i64, String, String, Option<i64>)> =
        existing_items_rows.into_iter().map(|(id, path, kind, title, year)| (path, (id, kind, title, year))).collect();

    #[derive(sqlx::FromRow)]
    struct ExistingMedia {
        id: i64,
        item_id: i64,
        path: String,
        season: Option<i64>,
        episode: Option<i64>,
        episode_end: Option<i64>,
        #[sqlx(flatten)]
        revision: VideoRevision,
    }

    let existing_media_rows: Vec<ExistingMedia> = sqlx::query_as(
        "SELECT m.id, m.item_id, m.path, m.season, m.episode, m.episode_end, m.size, m.mtime, m.mtime_nanos
             FROM media m JOIN items i ON i.id = m.item_id WHERE i.library = ?",
    )
    .bind(name)
    .fetch_all(db)
    .await?;
    let existing_media: HashMap<_, _> = existing_media_rows.iter().map(|m| (m.path.as_str(), m)).collect();

    let previous_skipped: HashMap<String, String> =
        sqlx::query_as::<_, (String, String)>("SELECT path, reason FROM skipped WHERE library = ?")
            .bind(name)
            .fetch_all(db)
            .await?
            .into_iter()
            .collect();

    let mut media_count = 0usize;
    let mut keep_item_ids: HashSet<i64> = HashSet::with_capacity(walk.items.len());
    let mut keep_media_ids: HashSet<i64> = HashSet::with_capacity(existing_media.len());

    let mut items_to_upsert: Vec<usize> = Vec::new();
    let mut media_to_upsert: Vec<(usize, Option<i64>, usize)> = Vec::new();

    for (item_idx, item) in walk.items.iter().enumerate() {
        let item_path = item.path.to_string_lossy();
        let existing_id = match existing_items.get(item_path.as_ref()) {
            Some((id, kind, title, year)) => {
                keep_item_ids.insert(*id);
                if kind != item.kind.as_str() || title != &item.title || year != &item.year {
                    items_to_upsert.push(item_idx);
                }
                Some(*id)
            },
            None => {
                items_to_upsert.push(item_idx);
                None
            },
        };

        for (m_idx, m) in item.media.iter().enumerate() {
            media_count += 1;
            let (season, episode, episode_end) = match m.ep {
                Some(ep) => (m.season.map(i64::from), Some(ep.episode as i64), ep.episode_end.map(|e| e as i64)),
                None => (m.season.map(i64::from), None, None),
            };
            let m_path = m.path.to_string_lossy();
            let unchanged = existing_id.is_some()
                && existing_media.get(m_path.as_ref()).is_some_and(|row| {
                    if Some(row.item_id) == existing_id
                        && row.season == season
                        && row.episode == episode
                        && row.episode_end == episode_end
                        && row.revision == m.revision
                    {
                        keep_media_ids.insert(row.id);
                        true
                    } else {
                        false
                    }
                });

            if !unchanged {
                media_to_upsert.push((item_idx, existing_id, m_idx));
            }
        }
    }

    let delete_item_ids: Vec<i64> =
        existing_items.values().map(|(id, ..)| *id).filter(|id| !keep_item_ids.contains(id)).collect();
    let delete_media_ids: Vec<i64> = existing_media_rows
        .iter()
        .filter(|m| keep_item_ids.contains(&m.item_id) && !keep_media_ids.contains(&m.id))
        .map(|m| m.id)
        .collect();

    let skipped_changed = walk.skipped.len() != previous_skipped.len()
        || walk.skipped.iter().any(|(p, r)| previous_skipped.get(p.to_string_lossy().as_ref()) != Some(r));

    let mut new_media = 0usize;
    let mut removed_media = 0u64;
    let mut removed = 0u64;

    let media_changed = !media_to_upsert.is_empty();
    if !items_to_upsert.is_empty()
        || media_changed
        || !delete_item_ids.is_empty()
        || !delete_media_ids.is_empty()
        || skipped_changed
    {
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
        let last_media_id: i64 =
            sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM media").fetch_one(&mut *tx).await?;
        let mut resolved_item_ids: HashMap<usize, i64> = HashMap::with_capacity(items_to_upsert.len());

        for item_idx in items_to_upsert {
            let item = &walk.items[item_idx];
            let path = item.path.to_string_lossy().to_string();

            let item_id: i64 = sqlx::query_scalar(
                "INSERT INTO items (library, kind, path, folder_title, folder_year, title, sort_title, year, added_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?4, ?6, ?5, ?7, ?7)
                 ON CONFLICT(path) DO UPDATE SET
                    library = excluded.library,
                    kind = excluded.kind,
                    folder_title = excluded.folder_title,
                    folder_year = excluded.folder_year,
                    title = CASE WHEN items.match_state IN ('pending', 'unmatched') THEN excluded.title ELSE items.title END,
                    sort_title = CASE WHEN items.match_state IN ('pending', 'unmatched') THEN excluded.sort_title ELSE items.sort_title END
                 RETURNING id",
            )
            .bind(name)
            .bind(item.kind.as_str())
            .bind(&path)
            .bind(&item.title)
            .bind(item.year)
            .bind(parse::sort_title(&item.title))
            .bind(ts)
            .fetch_one(&mut *tx)
            .await?;

            resolved_item_ids.insert(item_idx, item_id);
        }

        let mut upserted_media_ids: HashSet<i64> = HashSet::with_capacity(media_to_upsert.len());

        for (item_idx, existing_id, m_idx) in media_to_upsert {
            let item_id = existing_id.unwrap_or_else(|| resolved_item_ids[&item_idx]);
            let m = &walk.items[item_idx].media[m_idx];
            let (season, episode, episode_end) = match m.ep {
                Some(ep) => (m.season.map(i64::from), Some(ep.episode as i64), ep.episode_end.map(|e| e as i64)),
                None => (m.season.map(i64::from), None, None),
            };

            let id: i64 = sqlx::query_scalar(
                "INSERT INTO media (item_id, path, season, episode, episode_end, size, mtime, mtime_nanos, added_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(path) DO UPDATE SET
                    item_id = excluded.item_id,
                    season = excluded.season,
                    episode = excluded.episode,
                    episode_end = excluded.episode_end,
                    duration = CASE
                        WHEN media.size = excluded.size AND media.mtime = excluded.mtime
                             AND media.mtime_nanos IS excluded.mtime_nanos THEN media.duration
                        ELSE NULL
                    END,
                    size = excluded.size,
                    mtime = excluded.mtime,
                    mtime_nanos = excluded.mtime_nanos
                 RETURNING id",
            )
            .bind(item_id)
            .bind(m.path.to_string_lossy().to_string())
            .bind(season)
            .bind(episode)
            .bind(episode_end)
            .bind(m.revision.size)
            .bind(m.revision.mtime)
            .bind(m.revision.mtime_nanos)
            .bind(ts)
            .fetch_one(&mut *tx)
            .await?;

            if id > last_media_id {
                new_media += 1;
            }
            upserted_media_ids.insert(id);
        }

        let stale_media: Vec<i64> =
            delete_media_ids.into_iter().filter(|id| !upserted_media_ids.contains(id)).collect();
        for chunk in stale_media.chunks(500) {
            let ids = chunk.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            removed_media += sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM media WHERE id IN ({ids})")))
                .execute(&mut *tx)
                .await?
                .rows_affected();
        }

        for chunk in delete_item_ids.chunks(500) {
            let ids = chunk.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            removed += sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM items WHERE id IN ({ids})")))
                .execute(&mut *tx)
                .await?
                .rows_affected();
        }

        if skipped_changed {
            sqlx::query("DELETE FROM skipped WHERE library = ?").bind(name).execute(&mut *tx).await?;

            for (path, reason) in &walk.skipped {
                let path = path.to_string_lossy().to_string();

                if previous_skipped.get(&path) == Some(reason) {
                    tracing::debug!("skipped {path}: {reason}");
                } else {
                    tracing::warn!("skipped {path}: {reason}");
                }

                sqlx::query("INSERT OR REPLACE INTO skipped (path, library, reason, seen_at) VALUES (?, ?, ?, ?)")
                    .bind(&path)
                    .bind(name)
                    .bind(reason)
                    .bind(ts)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        tx.commit().await?;
    }

    super::clear_local_art_cache();

    let shows = walk.items.iter().filter(|i| i.kind == Kind::Show).count();
    let movies = walk.items.len() - shows;

    tracing::info!(
        "scanned {name:?} in {:.1?}: {shows} shows, {movies} movies, {media_count} files ({new_media} new, {removed_media} files removed, {removed} titles removed), {} skipped",
        started.elapsed(),
        walk.skipped.len(),
    );

    events.send(Event::ScanFinished {
        library: name.to_string(),
        items: walk.items.len(),
        media: media_count,
        skipped: walk.skipped.len(),
    });

    if media_changed || removed_media > 0 || removed > 0 {
        events.send(Event::LibraryChanged { library: name.to_string() });
    }

    Ok(())
}

async fn prune_removed_libraries(db: &sqlx::SqlitePool, libraries: &[crate::config::Library]) -> anyhow::Result<()> {
    let mut tx = db.begin().await?;

    for (table, kind) in [
        ("items", Some(LibraryKind::Video)),
        ("tracks", Some(LibraryKind::Music)),
        ("albums", Some(LibraryKind::Music)),
        ("artists", Some(LibraryKind::Music)),
        ("books", Some(LibraryKind::Books)),
        ("skipped", None),
    ] {
        let names: Vec<_> =
            libraries.iter().filter(|lib| kind.is_none_or(|k| lib.kind == k)).map(|lib| &lib.name).collect();
        let sql = format!("DELETE FROM {table} WHERE library NOT IN (SELECT value FROM json_each(?))");
        let deleted =
            sqlx::query(sqlx::AssertSqlSafe(sql)).bind(serde_json::to_string(&names)?).execute(&mut *tx).await?;

        if table == "items" && deleted.rows_affected() > 0 {
            tracing::info!("forgot {} titles from libraries removed from config.toml", deleted.rows_affected());
        }
    }

    tx.commit().await?;
    Ok(())
}

pub fn spawn_triggers(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut rx = state.config.subscribe();
        let mut previous = Vec::new();
        let mut previous_watch = None;
        let mut watchers: Option<notify::RecommendedWatcher> = None;
        let (fs_tx, mut fs_rx) = mpsc::unbounded_channel::<PathBuf>();
        let mut interval_task: Option<tokio::task::JoinHandle<()>> = None;
        let mut previous_interval = None;

        loop {
            let config = rx.borrow_and_update().clone();
            let config_dir = state.config.config_dir().to_path_buf();

            let current = scan_targets(&config);

            if current != previous || previous_watch != Some(config.scan.watch) {
                state.scanner.reconcile(&previous, &current);
                previous_watch = Some(config.scan.watch);
                watchers = None;

                if config.scan.watch {
                    watchers = watch_libraries(&config, &config_dir, fs_tx.clone());
                }

                previous = current;
            }

            if previous_interval != Some(config.scan.interval) {
                if let Some(t) = interval_task.take() {
                    t.abort();
                }

                if let Some(every) = config.scan.interval.filter(|d| !d.is_zero()) {
                    let state = state.clone();

                    interval_task = Some(tokio::spawn(async move {
                        loop {
                            tokio::time::sleep(*every).await;

                            for lib in &state.config.current().libraries {
                                state.scanner.request(&lib.name);
                            }
                        }
                    }));
                }

                previous_interval = Some(config.scan.interval);
            }

            tokio::select! {
                changed = rx.changed() => if changed.is_err() { break },
                Some(path) = fs_rx.recv() => {

                    let mut paths = vec![path];
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    while let Ok(p) = fs_rx.try_recv() { paths.push(p); }
                    let config = state.config.current();

                    let download_dirs = download_dirs(&state, &config);

                    paths.retain(|p| {
                        let p = p.canonicalize().unwrap_or_else(|_| p.clone());
                        !download_dirs.iter().any(|d| p.starts_with(d))
                    });

                    let mut hit = HashSet::new();

                    for lib in &config.libraries {
                        if let Ok(root) = lib.resolved_path(&config_dir)
                            && paths.iter().any(|p| p.starts_with(&root))
                        {
                            hit.insert(lib.name.clone());
                        }
                    }

                    for name in hit {
                        tracing::debug!("files changed in {name:?}; rescanning");
                        state.scanner.request(&name);
                    }
                }
            }
        }

        drop(watchers);
    });
}

fn watch_libraries(
    config: &crate::config::Config,
    config_dir: &Path,
    tx: mpsc::UnboundedSender<PathBuf>,
) -> Option<notify::RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res
            && !matches!(event.kind, notify::EventKind::Access(_))
        {
            for p in event.paths {
                let _ = tx.send(p);
            }
        }
    })
    .map_err(|e| tracing::warn!("can't watch libraries for changes: {e}"))
    .ok()?;

    for lib in &config.libraries {
        let Ok(root) = lib.resolved_path(config_dir) else { continue };

        if let Err(e) = watcher.watch(&root, RecursiveMode::Recursive) {
            tracing::warn!(
                "can't watch {} for changes ({e}); use `[scan] interval` to rescan periodically",
                root.display()
            );
        }
    }

    Some(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn changing_kind_rescans_and_retires_only_the_old_catalog() {
        let mut config = crate::config::Config::default();
        for (name, kind) in [("Mixed", "video"), ("Movies", "video"), ("Books", "books")] {
            config.libraries.push(
                serde_json::from_value(serde_json::json!({
                    "name": name, "path": name, "kind": kind
                }))
                .unwrap(),
            );
        }
        let previous = scan_targets(&config);
        config.libraries[0].kind = LibraryKind::Music;
        let (scanner, mut rx) = Scanner::new();
        scanner.reconcile(&previous, &scan_targets(&config));
        assert!(matches!(rx.try_recv(), Ok(Request::Prune)));
        assert!(matches!(rx.try_recv(), Ok(Request::Scan(name)) if name == "Mixed"));
        assert!(rx.try_recv().is_err());

        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        for table in ["items", "tracks", "albums", "artists", "books", "skipped", "reading"] {
            sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                "CREATE TABLE {table} (library TEXT);
                INSERT INTO {table} VALUES ('Mixed'), ('Movies'), ('Books'), ('Removed');"
            )))
            .execute(&db)
            .await
            .unwrap();
        }
        prune_removed_libraries(&db, &config.libraries).await.unwrap();
        for (table, expected) in [
            ("items", "Movies"),
            ("tracks", "Mixed"),
            ("albums", "Mixed"),
            ("artists", "Mixed"),
            ("books", "Books"),
            ("skipped", "Mixed,Movies,Books"),
            ("reading", "Mixed,Movies,Books,Removed"),
        ] {
            let sql = format!("SELECT group_concat(library) FROM {table}");
            let names: String = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(&db).await.unwrap();
            assert_eq!(names, expected, "{table}");
        }
    }

    struct Library(PathBuf);

    impl Library {
        fn new(files: &[&str]) -> Self {
            let root = std::env::temp_dir().join(format!("cobia-scan-{}", uuid::Uuid::new_v4()));

            for file in files {
                let path = root.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, b"video").unwrap();
            }

            Self(root)
        }

        fn scan(&self) -> Walk {
            walk(&self.0, &[]).unwrap()
        }
    }

    impl Drop for Library {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn episode_removal_notifies_once() {
        let library = Library::new(&["Show/Season 01/Show S01E01.mkv", "Show/Season 01/Show S01E02.mkv"]);
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let events = crate::events::Events::new();
        apply_scan(&db, &events, "Shows", &library.scan(), std::time::Instant::now()).await.unwrap();
        std::fs::remove_file(library.0.join("Show/Season 01/Show S01E02.mkv")).unwrap();
        let mut rx = events.subscribe();
        for changed in [true, false] {
            apply_scan(&db, &events, "Shows", &library.scan(), std::time::Instant::now()).await.unwrap();
            assert!(matches!(rx.try_recv(), Ok(Event::ScanFinished { items: 1, media: 1, .. })));
            if changed {
                assert!(matches!(rx.try_recv(), Ok(Event::LibraryChanged { .. })));
            }
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn unreadable_regions_make_the_scan_non_authoritative() {
        let library = Library::new(&["Good/Season 01/Good S01E01.mkv"]);
        for season in [false, true] {
            let mut scan = library.scan();
            let missing = library.0.join("Unavailable");
            if season {
                walk_season_folder(&missing, 2, &mut Vec::new(), &mut HashMap::new(), &mut scan);
            } else {
                walk_title_folder(&missing, &mut scan);
            }
            assert_eq!(scan.items.len(), 1);
            assert!(scan.ensure_complete().unwrap_err().to_string().contains("keeping the existing catalog"));
        }
        assert!(library.scan().ensure_complete().is_ok());
    }

    #[test]
    fn download_roots_are_excluded_at_every_depth() {
        let library = Library::new(&[
            "Staging/Movie.mkv",
            "Show/Season 02/Show S02E01.mkv",
            "Show/Season 01/Staging/temp.mkv",
            "Show/Season 01/Extras/Staging/temp.mkv",
            "Show/Season 01/Extras/Regular.mkv",
            "Show/Season 01/Show S01E01.mkv",
        ]);
        let dirs = ["Staging", "Show/Season 02", "Show/Season 01/Staging", "Show/Season 01/Extras/Staging"]
            .map(|dir| library.0.join(dir).canonicalize().unwrap());
        let scan = walk(&library.0, &dirs).unwrap();
        assert_eq!(scan.items.len(), 1);
        assert_eq!(scan.items[0].media.len(), 2);
        assert!(scan.items[0].media.iter().any(|m| m.path.ends_with("Regular.mkv")));
        assert!(scan.skipped.is_empty());
    }

    #[test]
    fn season_extras_do_not_collide_with_episodes() {
        let library = Library::new(&[
            "Show/Season 01/Show S01E01.mkv",
            "Show/Season 01/extra/Show S01E01 Director's cut.mkv",
            "Show/Season 01/extras/OP.mp4",
            "Show/Season 01/extras/credits/ED.mkv",
            "Show/Season 01/extras/.hidden.mkv",
            "Show/Season 01/extras/sample.mkv",
            "Show/Season 01/extras/OP.ass",
            "Show/Season 02/Show S02E01.mkv",
        ]);

        let scan = library.scan();
        assert_eq!(scan.items.len(), 1);
        let media = &scan.items[0].media;
        assert_eq!(media.len(), 5);
        assert_eq!(media.iter().filter(|m| m.ep.is_some()).count(), 2);
        assert_eq!(media.iter().filter(|m| m.ep.is_none() && m.season == Some(1)).count(), 3);
        assert_eq!(scan.skipped.len(), 1);
        let again = library.scan();

        assert_eq!(
            media.iter().map(|m| &m.path).collect::<Vec<_>>(),
            again.items[0].media.iter().map(|m| &m.path).collect::<Vec<_>>()
        );
    }

    #[test]
    fn movie_special_features_do_not_replace_the_main_film() {
        let library = Library::new(&["Movie/Movie (2025).mp4", "Movie/Special Features/Trailer.mp4"]);
        let scan = library.scan();
        let [movie] = scan.items.as_slice() else { panic!("expected one movie") };
        assert_eq!(movie.kind, Kind::Movie);
        let [main] = movie.media.as_slice() else { panic!("expected only the main film") };
        assert!(main.path.ends_with("Movie (2025).mp4"));
        assert_eq!(main.season, None);
    }

    #[test]
    fn episode_title_can_contain_sample() {
        let library = Library::new(&[
            "Life/Season 01/Life S01E01.mkv",
            "Life/Season 01/Life S01E02 - The Sample.mkv",
            "Life/Season 01/Life S01E03 [Sample].mkv",
            "Life/Season 01/Life.S01E04-sample.mkv",
            "Life/Season 01/Life.S01E05.Sample.1080p.mkv",
            "Life/Season 01/The Sample S01E06.mkv",
            "Life/Season 01/Sample.mkv",
        ]);
        let scan = library.scan();
        let [show] = scan.items.as_slice() else { panic!("expected one show") };
        let episodes: Vec<_> = show.media.iter().map(|m| m.ep.unwrap().episode).collect();
        assert_eq!(episodes, [1, 2, 6]);
        assert_eq!(scan.skipped.len(), 4);
        assert!(scan.skipped.iter().all(|(_, reason)| reason == "sample file"));
    }

    #[test]
    fn underscore_delimited_season_folder_is_scanned() {
        let library =
            Library::new(&["Story/Story_S01_1080p/Story_S01E01.mp4", "Story/Story_S01_1080p/Story_S01E02.mp4"]);
        let scan = library.scan();
        let [show] = scan.items.as_slice() else { panic!("expected one show") };
        assert_eq!(show.kind, Kind::Show);
        let episodes: Vec<_> = show.media.iter().map(|m| (m.season, m.ep.unwrap().episode)).collect();
        assert_eq!(episodes, [(Some(1), 1), (Some(1), 2)]);
        assert!(scan.skipped.is_empty());
    }

    #[tokio::test]
    async fn same_size_rewrite_within_one_second_invalidates_duration() {
        let library = Library::new(&["Movie/Movie.mp4"]);
        let path = library.0.join("Movie/Movie.mp4");
        let second = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        std::fs::File::open(&path).unwrap().set_modified(second + Duration::from_millis(100)).unwrap();

        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let events = crate::events::Events::new();
        apply_scan(&db, &events, "Movies", &library.scan(), std::time::Instant::now()).await.unwrap();
        let (id,): (i64,) = sqlx::query_as("SELECT id FROM media").fetch_one(&db).await.unwrap();
        sqlx::query("UPDATE media SET duration = 42").execute(&db).await.unwrap();

        apply_scan(&db, &events, "Movies", &library.scan(), std::time::Instant::now()).await.unwrap();
        assert_eq!(
            sqlx::query_as::<_, (i64, Option<f64>)>("SELECT id, duration FROM media").fetch_one(&db).await.unwrap(),
            (id, Some(42.0))
        );

        std::fs::write(&path, b"other").unwrap();
        std::fs::File::open(&path).unwrap().set_modified(second + Duration::from_millis(900)).unwrap();
        apply_scan(&db, &events, "Movies", &library.scan(), std::time::Instant::now()).await.unwrap();
        assert_eq!(
            sqlx::query_as::<_, (i64, Option<f64>)>("SELECT id, duration FROM media").fetch_one(&db).await.unwrap(),
            (id, None)
        );
    }

    #[tokio::test]
    async fn first_scan_refreshes_duration_with_legacy_mtime() {
        let library = Library::new(&["Movie/Movie.mp4"]);
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let events = crate::events::Events::new();
        let scan = library.scan();
        apply_scan(&db, &events, "Movies", &scan, std::time::Instant::now()).await.unwrap();
        let id: i64 = sqlx::query_scalar("SELECT id FROM media").fetch_one(&db).await.unwrap();
        sqlx::query("UPDATE media SET mtime_nanos = NULL, duration = 42").execute(&db).await.unwrap();

        apply_scan(&db, &events, "Movies", &scan, std::time::Instant::now()).await.unwrap();
        let row: (i64, Option<i64>, Option<f64>) =
            sqlx::query_as("SELECT id, mtime_nanos, duration FROM media").fetch_one(&db).await.unwrap();
        assert_eq!(row, (id, scan.items[0].media[0].revision.mtime_nanos, None));
    }

    #[tokio::test]
    async fn replacing_video_at_the_same_path_notifies_once() {
        let library = Library::new(&["Movie/Movie.mp4"]);
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let events = crate::events::Events::new();
        apply_scan(&db, &events, "Movies", &library.scan(), std::time::Instant::now()).await.unwrap();
        let id: i64 = sqlx::query_scalar("SELECT id FROM media").fetch_one(&db).await.unwrap();
        let mut rx = events.subscribe();

        std::fs::write(library.0.join("Movie/Movie.mp4"), b"replacement").unwrap();
        for changed in [true, false] {
            apply_scan(&db, &events, "Movies", &library.scan(), std::time::Instant::now()).await.unwrap();
            assert!(matches!(rx.try_recv(), Ok(Event::ScanFinished { items: 1, media: 1, .. })));
            if changed {
                assert!(matches!(rx.try_recv(), Ok(Event::LibraryChanged { library }) if library == "Movies"));
            }
            assert!(rx.try_recv().is_err());
            assert_eq!(
                sqlx::query_as::<_, (i64, i64)>("SELECT id, size FROM media").fetch_one(&db).await.unwrap(),
                (id, 11)
            );
        }
    }

    async fn overlapping_duration_probes(stale_first: bool, replacement_duration: Option<f64>) {
        let library = Library::new(&["Movie/Movie.mp4"]);
        let path = library.0.join("Movie/Movie.mp4");
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let events = crate::events::Events::new();
        apply_scan(&db, &events, "Movies", &library.scan(), std::time::Instant::now()).await.unwrap();
        let id: i64 = sqlx::query_scalar("SELECT id FROM media").fetch_one(&db).await.unwrap();

        let (started, mut probing) = mpsc::unbounded_channel();
        let (release, blocked) = std::sync::mpsc::channel();
        let blocked = Arc::new(std::sync::Mutex::new(blocked));
        let stale = tokio::spawn({
            let db = db.clone();
            async move {
                crate::media::probe::fill_durations(&db, "Movies", move |_, _| {
                    started.send(()).unwrap();
                    blocked.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap();
                    Ok(Some(90.0))
                })
                .await;
            }
        });

        tokio::time::timeout(Duration::from_secs(5), probing.recv()).await.unwrap().unwrap();
        std::fs::write(path, b"replacement").unwrap();
        apply_scan(&db, &events, "Movies", &library.scan(), std::time::Instant::now()).await.unwrap();

        let measure = move |_: &Path, _: VideoRevision| Ok(replacement_duration);
        if !stale_first {
            crate::media::probe::fill_durations(&db, "Movies", measure).await;
        }
        release.send(()).unwrap();
        stale.await.unwrap();
        if stale_first {
            let duration: Option<f64> = sqlx::query_scalar("SELECT duration FROM media").fetch_one(&db).await.unwrap();
            assert_eq!(duration, None);
            crate::media::probe::fill_durations(&db, "Movies", measure).await;
        }
        let current: (i64, Option<f64>) =
            sqlx::query_as("SELECT id, duration FROM media").fetch_one(&db).await.unwrap();
        assert_eq!(current, (id, replacement_duration));
    }

    #[tokio::test]
    async fn delayed_probe_cannot_overwrite_replacement_duration() {
        overlapping_duration_probes(false, Some(180.0)).await;
    }

    #[tokio::test]
    async fn stale_probe_finishing_first_leaves_replacement_available_to_probe() {
        overlapping_duration_probes(true, Some(180.0)).await;
    }

    #[tokio::test]
    async fn stale_probe_preserves_unknown_duration_on_replacement() {
        overlapping_duration_probes(false, None).await;
    }

    #[tokio::test]
    async fn duration_write_requires_the_current_unmeasured_revision() {
        use crate::media::probe::store_duration;

        let library = Library::new(&["Movie/Movie.mp4"]);
        let path = library.0.join("Movie/Movie.mp4");
        let second = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        std::fs::File::open(&path).unwrap().set_modified(second + Duration::from_millis(100)).unwrap();
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let events = crate::events::Events::new();
        let scan = library.scan();
        let revision = scan.items[0].media[0].revision;
        apply_scan(&db, &events, "Movies", &scan, std::time::Instant::now()).await.unwrap();
        let id: i64 = sqlx::query_scalar("SELECT id FROM media").fetch_one(&db).await.unwrap();
        let stored_path = path.to_str().unwrap();

        store_duration(&db, id, stored_path, revision, 42.0).await.unwrap();
        store_duration(&db, id, stored_path, revision, 90.0).await.unwrap();
        let duration: Option<f64> = sqlx::query_scalar("SELECT duration FROM media").fetch_one(&db).await.unwrap();
        assert_eq!(duration, Some(42.0));

        std::fs::write(&path, b"other").unwrap();
        std::fs::File::open(&path).unwrap().set_modified(second + Duration::from_millis(900)).unwrap();
        apply_scan(&db, &events, "Movies", &library.scan(), std::time::Instant::now()).await.unwrap();
        store_duration(&db, id, stored_path, revision, 90.0).await.unwrap();
        let row: (i64, Option<f64>) = sqlx::query_as("SELECT id, duration FROM media").fetch_one(&db).await.unwrap();
        assert_eq!(row, (id, None));
    }

    #[test]
    fn numbered_and_unnumbered_specials() {
        for folder in ["S00", "Season 00", "Special", "Specials"] {
            let library = Library::new(&[&format!("Show/{folder}/Show S00E01.mkv"), &format!("Show/{folder}/OVA.mkv")]);
            let scan = library.scan();
            let media = &scan.items[0].media;
            assert_eq!(media.len(), 2);
            assert!(media.iter().all(|m| m.season == Some(0)));
            assert_eq!(media.iter().filter(|m| m.ep.is_none()).count(), 1);
        }
    }

    #[test]
    fn ordinary_unnumbered_videos_are_still_skipped() {
        let library = Library::new(&["Show/S01/Show S01E01.mkv", "Show/S01/Unknown.mkv", "Movie (2024)/Movie.mkv"]);
        let scan = library.scan();
        assert_eq!(scan.items.len(), 2);
        let show = scan.items.iter().find(|i| i.kind == Kind::Show).unwrap();
        assert_eq!(show.media.len(), 1);
        let movie = scan.items.iter().find(|i| i.kind == Kind::Movie).unwrap();
        assert!(movie.media[0].season.is_none());
        assert_eq!(scan.skipped.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn extras_do_not_follow_directory_symlink_cycles() {
        let library = Library::new(&["Show/S01/extras/OP.mkv"]);
        let extras = library.0.join("Show/S01/extras");
        std::os::unix::fs::symlink(&extras, extras.join("loop")).unwrap();
        assert_eq!(library.scan().items[0].media.len(), 1);
    }

    #[tokio::test]
    #[ignore]
    async fn bench_video_scan() {
        let shows = 300usize;
        let eps = 12usize;
        let root = std::env::temp_dir().join(format!("cobia-bench-scan-{}", uuid::Uuid::new_v4()));
        let lib_dir = root.join("Anime");
        std::fs::create_dir_all(&lib_dir).unwrap();

        for s in 0..shows {
            let sdir = lib_dir.join(format!("Show {s:04} (2024)")).join("Season 01");
            std::fs::create_dir_all(&sdir).unwrap();
            for e in 1..=eps {
                std::fs::write(sdir.join(format!("Show {s:04} - S01E{e:02}.mkv")), b"").unwrap();
            }
        }

        let db_path = root.join("cobia.db");
        let db = crate::db::open(&db_path).await.unwrap();
        let events = crate::events::Events::new();

        // 1. Walk benchmark (filesystem traversal)
        let t0 = std::time::Instant::now();
        let w1 = walk(&lib_dir, &[]).unwrap();
        let d_walk = t0.elapsed();
        assert_eq!(w1.items.len(), shows);

        // 2. Initial apply_scan (insert 300 shows, 3,600 episodes)
        let t0 = std::time::Instant::now();
        apply_scan(&db, &events, "Anime", &w1, t0).await.unwrap();
        let d_initial = t0.elapsed();

        // 3. No-op rescan (0 files changed)
        let t0 = std::time::Instant::now();
        let w2 = walk(&lib_dir, &[]).unwrap();
        apply_scan(&db, &events, "Anime", &w2, t0).await.unwrap();
        let d_noop = t0.elapsed();

        // 4. Incremental rescan (1 new episode added)
        std::fs::write(lib_dir.join("Show 0000 (2024)/Season 01/Show 0000 - S01E13.mkv"), b"").unwrap();
        let t0 = std::time::Instant::now();
        let w3 = walk(&lib_dir, &[]).unwrap();
        apply_scan(&db, &events, "Anime", &w3, t0).await.unwrap();
        let d_inc = t0.elapsed();

        println!("\n=== Video Library Scan Benchmarks ({shows} shows, {} episodes) ===", shows * eps);
        println!("1. walk() filesystem traversal:    {:.2}ms", d_walk.as_secs_f64() * 1000.0);
        println!("2. initial apply_scan (3,600 eps): {:.2}ms", d_initial.as_secs_f64() * 1000.0);
        println!("3. no-op full rescan (0 changed):  {:.2}ms", d_noop.as_secs_f64() * 1000.0);
        println!("4. incremental rescan (+1 ep):     {:.2}ms", d_inc.as_secs_f64() * 1000.0);

        db.close().await;
        let _ = std::fs::remove_dir_all(&root);
    }
}
