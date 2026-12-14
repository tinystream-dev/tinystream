// SPDX-License-Identifier: AGPL-3.0-or-later

//! Scanning a library that's one row per file, like music's tracks and books: walking it,
//! reading only what changed since last time, dropping what's gone, and telling everyone.
//! Each kind says how to read and store a file through [`Files`]; the rest is here.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use sqlx::{SqliteConnection, SqlitePool};

use crate::db::now;
use crate::events::{Event, Events};
use crate::state::AppState;

pub(super) struct Found {
    pub path: PathBuf,
    pub size: i64,
    pub mtime: i64,
}

/// What became of a file that was read.
pub(super) enum Stored {
    New,
    Updated,
    Skipped(String),
}

/// What a scan counts in a library, for the log and [`Event::ScanFinished`].
pub(super) struct Counts {
    pub items: usize,
    pub media: usize,
    /// e.g. "12 albums, 140 tracks".
    pub described: String,
}

pub(super) trait Files {
    /// What reading one file gives.
    type Read: Send + 'static;

    /// What a library of these holds, for "… has no music".
    const WHAT: &'static str;
    /// What the rows are, for "… tracks already scanned".
    const ROWS: &'static str;
    /// The library's rows: `id, path, size, mtime` for library `?`.
    const KNOWN: &'static str;
    /// Deletes the rows whose ids are in the JSON array `?`.
    const DELETE: &'static str;
    /// Forgets skipped files in library `?` that are rows now.
    const UNSKIP: &'static str;

    fn wanted(path: &Path) -> bool;

    /// Runs on a blocking thread.
    fn read(path: &Path) -> Self::Read;

    async fn store(
        tx: &mut SqliteConnection,
        library: &str,
        file: &Found,
        read: &Self::Read,
        ts: i64,
    ) -> anyhow::Result<Stored>;

    /// Runs in the scan's transaction once files were added, changed or removed.
    async fn changed(_tx: &mut SqliteConnection, _library: &str, _ts: i64) -> anyhow::Result<()> {
        Ok(())
    }

    async fn count(db: &SqlitePool, library: &str) -> anyhow::Result<Counts>;

    /// Starts whatever works through new files in the background.
    fn wake(state: &AppState);
}

pub(super) async fn scan<F: Files>(
    state: &AppState,
    name: &str,
    root: &Path,
    download_dirs: Vec<PathBuf>,
) -> anyhow::Result<()> {
    if sync::<F>(&state.db, &state.events, name, root, download_dirs).await? {
        F::wake(state);
    }
    Ok(())
}

/// Brings the library's rows in line with its files. False when it kept them, because the
/// library's folder was empty.
async fn sync<F: Files>(
    db: &SqlitePool,
    events: &Events,
    name: &str,
    root: &Path,
    download_dirs: Vec<PathBuf>,
) -> anyhow::Result<bool> {
    let started = std::time::Instant::now();

    let found = {
        let root = root.to_path_buf();
        tokio::task::spawn_blocking(move || walk(&root, &download_dirs, F::wanted)).await??
    };

    let known: Vec<(i64, String, i64, i64)> = sqlx::query_as(F::KNOWN).bind(name).fetch_all(db).await?;

    if found.is_empty() && !known.is_empty() {
        tracing::warn!(
            "library {name:?}: {} has no {}; if it's a drive that isn't mounted, that's why. \
             Keeping the {} {} already scanned",
            root.display(),
            F::WHAT,
            known.len(),
            F::ROWS,
        );

        return Ok(false);
    }

    let unchanged: HashMap<&str, (i64, i64)> = known.iter().map(|(_, p, s, m)| (p.as_str(), (*s, *m))).collect();
    let present: HashSet<String> = found.iter().map(|f| f.path.to_string_lossy().to_string()).collect();

    let (same, changed): (Vec<Found>, Vec<Found>) =
        found.into_iter().partition(|f| unchanged.get(f.path.to_string_lossy().as_ref()) == Some(&(f.size, f.mtime)));

    let read = tokio::task::spawn_blocking(move || read_all(changed, F::read)).await?;
    let gone: Vec<i64> = known.iter().filter(|(_, p, ..)| !present.contains(p)).map(|(id, ..)| *id).collect();

    let ts = now();
    let mut tx = db.begin().await?;
    let mut skipped = Vec::new();
    let mut new = 0usize;

    for (file, contents) in &read {
        match F::store(&mut tx, name, file, contents, ts).await? {
            Stored::New => new += 1,
            Stored::Updated => {},
            Stored::Skipped(reason) => skipped.push((file.path.clone(), reason)),
        }
    }

    sqlx::query(F::DELETE).bind(serde_json::to_string(&gone)?).execute(&mut *tx).await?;

    let changed = !read.is_empty() || !gone.is_empty();

    if changed {
        F::changed(&mut tx, name, ts).await?;
    }

    sqlx::query(F::UNSKIP).bind(name).execute(&mut *tx).await?;

    for (path, reason) in &skipped {
        tracing::warn!("skipped {}: {reason}", path.display());
        skip(&mut tx, name, path, reason, ts).await?;
    }

    tx.commit().await?;

    let counts = F::count(db, name).await?;

    tracing::info!(
        "scanned {name:?} in {:.1?}: {} ({} read, {new} new, {} removed, {} unchanged), {} skipped",
        started.elapsed(),
        counts.described,
        read.len(),
        gone.len(),
        same.len(),
        skipped.len(),
    );

    finished(events, name, counts.items, counts.media, skipped.len(), changed);
    Ok(true)
}

/// Notes a file a scan left out, and why.
pub(super) async fn skip(
    db: &mut SqliteConnection,
    library: &str,
    path: &Path,
    reason: &str,
    ts: i64,
) -> sqlx::Result<()> {
    sqlx::query("INSERT OR REPLACE INTO skipped (path, library, reason, seen_at) VALUES (?, ?, ?, ?)")
        .bind(path.to_string_lossy().as_ref())
        .bind(library)
        .bind(reason)
        .bind(ts)
        .execute(db)
        .await?;
    Ok(())
}

/// Tells everyone a scan is done, and that the library changed if it did.
pub(super) fn finished(events: &Events, library: &str, items: usize, media: usize, skipped: usize, changed: bool) {
    events.send(Event::ScanFinished { library: library.to_string(), items, media, skipped });

    if changed {
        events.send(Event::LibraryChanged { library: library.to_string() });
    }
}

fn walk(root: &Path, download_dirs: &[PathBuf], wanted: fn(&Path) -> bool) -> std::io::Result<Vec<Found>> {
    fn visit(
        dir: &Path,
        download_dirs: &[PathBuf],
        wanted: fn(&Path) -> bool,
        out: &mut Vec<Found>,
    ) -> std::io::Result<()> {
        let mut entries = std::fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());

        for entry in entries {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }

            let path = entry.path();
            let ft = entry.file_type()?;
            if ft.is_symlink() {
                std::fs::metadata(&path)?;
            }

            if ft.is_dir() || (ft.is_symlink() && path.is_dir()) {
                let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());

                if !download_dirs.iter().any(|d| d == &canonical) {
                    visit(&path, download_dirs, wanted, out)?;
                }
            } else if wanted(&path) {
                let (size, mtime) = super::scanner::file_info(&path);
                out.push(Found { path, size, mtime });
            }
        }
        Ok(())
    }

    let mut out = Vec::new();
    visit(root, download_dirs, wanted, &mut out)?;
    Ok(out)
}

/// Reads `files` on a few threads at once.
fn read_all<T: Send>(files: Vec<Found>, read: fn(&Path) -> T) -> Vec<(Found, T)> {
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
            .map(|chunk| {
                s.spawn(move || {
                    chunk
                        .into_iter()
                        .map(|f| {
                            let contents = read(&f.path);
                            (f, contents)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();

        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::broadcast::error::TryRecvError;

    use super::*;

    static READS: AtomicUsize = AtomicUsize::new(0);

    /// Text files, one row each; a file saying "bad" is skipped.
    struct Notes;

    impl Files for Notes {
        type Read = std::io::Result<String>;

        const DELETE: &'static str = "DELETE FROM notes WHERE id IN (SELECT value FROM json_each(?))";
        const KNOWN: &'static str = "SELECT id, path, size, mtime FROM notes WHERE library = ?";
        const ROWS: &'static str = "notes";
        const UNSKIP: &'static str = "DELETE FROM skipped WHERE library = ? AND path NOT IN (SELECT path FROM notes)";
        const WHAT: &'static str = "notes";

        fn wanted(path: &Path) -> bool {
            path.extension().is_some_and(|e| e == "txt")
        }

        fn read(path: &Path) -> Self::Read {
            READS.fetch_add(1, Ordering::SeqCst);
            std::fs::read_to_string(path)
        }

        async fn store(
            tx: &mut SqliteConnection,
            library: &str,
            file: &Found,
            read: &Self::Read,
            ts: i64,
        ) -> anyhow::Result<Stored> {
            let body = read.as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
            if body.trim() == "bad" {
                return Ok(Stored::Skipped("it says bad".into()));
            }
            let new: bool = sqlx::query_scalar(
                "INSERT INTO notes (library, path, size, mtime, body, added_at) VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT(path) DO UPDATE SET size = excluded.size, mtime = excluded.mtime, body = excluded.body
                 RETURNING added_at = ?6",
            )
            .bind(library)
            .bind(file.path.to_string_lossy().as_ref())
            .bind(file.size)
            .bind(file.mtime)
            .bind(body)
            .bind(ts)
            .fetch_one(&mut *tx)
            .await?;
            Ok(if new { Stored::New } else { Stored::Updated })
        }

        async fn count(db: &SqlitePool, library: &str) -> anyhow::Result<Counts> {
            let n: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM notes WHERE library = ?").bind(library).fetch_one(db).await?;
            Ok(Counts { items: n as usize, media: n as usize, described: format!("{n} notes") })
        }

        fn wake(_: &AppState) {}
    }

    async fn bodies(db: &SqlitePool) -> Vec<String> {
        sqlx::query_scalar("SELECT body FROM notes ORDER BY path").fetch_all(db).await.unwrap()
    }

    #[tokio::test]
    async fn reads_what_changed_drops_what_went_and_keeps_an_empty_folders_rows() {
        let dir = std::env::temp_dir().join(format!("ts-files-{}", uuid::Uuid::new_v4()));
        let root = dir.join("notes");
        std::fs::create_dir_all(&root).unwrap();
        let db = crate::db::open(&dir.join("t.db")).await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE notes (id INTEGER PRIMARY KEY, library TEXT, path TEXT UNIQUE, size INTEGER, mtime INTEGER,
                body TEXT, added_at INTEGER)",
        )
        .execute(&db)
        .await
        .unwrap();
        let events = Events::new();
        let mut heard = events.subscribe();
        let sync = || sync::<Notes>(&db, &events, "Notes", &root, Vec::new());

        std::fs::write(root.join("a.txt"), "one").unwrap();
        std::fs::write(root.join("b.txt"), "bad").unwrap();
        std::fs::write(root.join(".c.txt"), "hidden").unwrap();
        std::fs::write(root.join("d.md"), "not a note").unwrap();
        assert!(sync().await.unwrap());
        assert_eq!(bodies(&db).await, ["one"]);
        let skipped: Vec<String> = sqlx::query_scalar("SELECT reason FROM skipped").fetch_all(&db).await.unwrap();
        assert_eq!(skipped, ["it says bad"]);
        assert!(matches!(heard.try_recv(), Ok(Event::ScanFinished { items: 1, skipped: 1, .. })));
        assert!(matches!(heard.try_recv(), Ok(Event::LibraryChanged { .. })));

        READS.store(0, Ordering::SeqCst);
        assert!(sync().await.unwrap());
        assert_eq!(READS.load(Ordering::SeqCst), 1, "only the skipped file is read again");
        assert!(matches!(heard.try_recv(), Ok(Event::ScanFinished { .. })));
        assert!(matches!(heard.try_recv(), Ok(Event::LibraryChanged { .. })), "reading a file counts as a change");

        std::fs::remove_file(root.join("a.txt")).unwrap();
        std::fs::remove_file(root.join("b.txt")).unwrap();
        std::fs::write(root.join("e.txt"), "two").unwrap();
        assert!(sync().await.unwrap());
        assert_eq!(bodies(&db).await, ["two"]);
        let skipped: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM skipped").fetch_one(&db).await.unwrap();
        assert_eq!(skipped, 0);

        std::fs::remove_file(root.join("e.txt")).unwrap();
        while heard.try_recv().is_ok() {}
        assert!(!sync().await.unwrap());
        assert_eq!(bodies(&db).await, ["two"]);
        assert!(matches!(heard.try_recv(), Err(TryRecvError::Empty)));

        std::fs::remove_dir_all(dir).unwrap();
    }
}
