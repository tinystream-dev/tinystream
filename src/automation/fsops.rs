// SPDX-License-Identifier: AGPL-3.0-or-later

use std::io::ErrorKind;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use anyhow::{Context, bail};
use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::now;
use crate::library::parse;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Transfer {
    Hardlink,
    Copy,
    Move,
}

impl Transfer {
    pub fn as_str(self) -> &'static str {
        match self {
            Transfer::Hardlink => "hardlink",
            Transfer::Copy => "copy",
            Transfer::Move => "move",
        }
    }
}

pub struct Batch<'a> {
    db: &'a SqlitePool,
    pub id: String,
    label: String,
}

fn part_path(dst: &Path) -> PathBuf {
    let name = dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    dst.with_file_name(format!(".{name}.cobia-part"))
}

impl<'a> Batch<'a> {
    pub fn new(db: &'a SqlitePool, id: impl Into<String>, label: impl Into<String>) -> Self {
        Self { db, id: id.into(), label: label.into() }
    }

    async fn record(&self, kind: &str, src: Option<&Path>, dst: &Path) -> anyhow::Result<()> {
        sqlx::query("INSERT INTO file_ops (batch, label, kind, src, dst, at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(&self.id)
            .bind(&self.label)
            .bind(kind)
            .bind(src.map(|p| p.to_string_lossy().to_string()))
            .bind(dst.to_string_lossy().to_string())
            .bind(now())
            .execute(self.db)
            .await?;

        Ok(())
    }

    pub async fn mkdirs(&self, dir: &Path) -> anyhow::Result<()> {
        let mut missing = Vec::new();
        let mut at = Some(dir);

        while let Some(d) = at {
            if d.exists() {
                break;
            }

            missing.push(d.to_path_buf());
            at = d.parent();
        }

        for d in missing.into_iter().rev() {
            match std::fs::create_dir(&d) {
                Ok(()) => self.record("mkdir", None, &d).await?,
                Err(e) if e.kind() == ErrorKind::AlreadyExists && d.is_dir() => {},
                Err(e) => return Err(anyhow::Error::from(e).context(format!("can't create {}", d.display()))),
            }
        }

        Ok(())
    }

    pub async fn rename(&self, src: &Path, dst: &Path) -> anyhow::Result<()> {
        if src == dst {
            return Ok(());
        }

        check_rename_destination(src, dst)?;

        if let Some(parent) = dst.parent() {
            self.mkdirs(parent).await?;
        }

        move_with_progress(self.db, src, dst).await?;
        self.record("rename", Some(src), dst).await
    }

    pub async fn transfer(&self, src: &Path, dst: &Path, how: &[Transfer]) -> anyhow::Result<Transfer> {
        if dst.exists() {
            bail!("{} already exists; not overwriting it", dst.display());
        }

        if let Some(parent) = dst.parent() {
            self.mkdirs(parent).await?;
        }

        let mut last_error = None;

        for &t in how {
            let result = match t {
                Transfer::Hardlink => std::fs::hard_link(src, dst).map_err(anyhow::Error::from),
                Transfer::Copy => copy_into_place(src, dst).await,
                Transfer::Move => move_file(src, dst).await,
            };

            match result {
                Ok(()) => {
                    self.record(t.as_str(), Some(src), dst).await?;
                    return Ok(t);
                },
                Err(e) => {
                    tracing::debug!("{} {} → {} didn't work: {e:#}", t.as_str(), src.display(), dst.display());
                    last_error = Some(e);
                },
            }
        }

        Err(last_error.unwrap_or_else(|| anyhow::anyhow!("no way to import was allowed")))
            .with_context(|| format!("can't put {} into the library", src.display()))
    }
}

fn check_rename_destination(src: &Path, dst: &Path) -> anyhow::Result<()> {
    match std::fs::symlink_metadata(dst) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        result => result.with_context(|| format!("can't inspect {}", dst.display()))?,
    };

    let parent =
        |path: &Path| path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf();
    let (src_parent, dst_parent) = (parent(src), parent(dst));
    if same_file::is_same_file(src, dst).unwrap_or(false)
        && same_file::is_same_file(&src_parent, &dst_parent).unwrap_or(false)
    {
        let mut source_entry = false;
        for entry in std::fs::read_dir(dst_parent)? {
            let name = entry?.file_name();
            if Some(name.as_os_str()) == dst.file_name() {
                bail!("{} already exists; not overwriting it", dst.display());
            }
            source_entry |= Some(name.as_os_str()) == src.file_name();
        }

        if source_entry {
            return Ok(());
        }
    }

    bail!("{} already exists; not overwriting it", dst.display())
}

async fn copy_into_place(src: &Path, dst: &Path) -> anyhow::Result<()> {
    let part = part_path(dst);
    let (s, p) = (src.to_path_buf(), part.clone());

    let copied = tokio::task::spawn_blocking(move || std::fs::copy(&s, &p)).await?;

    if let Err(e) = copied {
        let _ = std::fs::remove_file(&part);
        return Err(e.into());
    }

    if dst.exists() {
        let _ = std::fs::remove_file(&part);
        bail!("{} appeared while copying; not overwriting it", dst.display());
    }

    std::fs::rename(&part, dst)?;
    Ok(())
}

async fn move_file(src: &Path, dst: &Path) -> anyhow::Result<()> {
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(()),

        Err(e) if e.kind() == ErrorKind::CrossesDevices => {
            copy_into_place(src, dst).await?;
            std::fs::remove_file(src)?;
            Ok(())
        },
        Err(e) => Err(anyhow::Error::from(e).context(format!("can't move {} to {}", src.display(), dst.display()))),
    }
}

async fn move_with_progress(db: &SqlitePool, src: &Path, dst: &Path) -> anyhow::Result<()> {
    let (old, new) = (src.to_string_lossy(), dst.to_string_lossy());
    let mut tx = db.begin().await?;
    sqlx::query(
        "INSERT INTO progress (user_id, media_path, position, duration, finished, updated_at)
         SELECT user_id, ?2 || substr(media_path, length(?1) + 1), position, duration, finished, updated_at
         FROM progress WHERE media_path = ?1 OR substr(media_path, 1, length(?1) + 1) = ?1 || ?3
         ON CONFLICT(user_id, media_path) DO UPDATE SET position = excluded.position, duration = excluded.duration,
             finished = excluded.finished, updated_at = excluded.updated_at
         WHERE excluded.updated_at > progress.updated_at",
    )
    .bind(old.as_ref())
    .bind(new.as_ref())
    .bind(MAIN_SEPARATOR_STR)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM progress WHERE media_path = ?1 OR substr(media_path, 1, length(?1) + 1) = ?1 || ?2")
        .bind(old.as_ref())
        .bind(MAIN_SEPARATOR_STR)
        .execute(&mut *tx)
        .await?;
    for query in [
        "UPDATE media SET path = ?2 || substr(path, length(?1) + 1) WHERE path = ?1 OR substr(path, 1, length(?1) + 1) = ?1 || ?3",
        "UPDATE items SET path = ?2 || substr(path, length(?1) + 1) WHERE path = ?1 OR substr(path, 1, length(?1) + 1) = ?1 || ?3",
        "UPDATE series SET path = ?2 || substr(path, length(?1) + 1) WHERE path = ?1 OR substr(path, 1, length(?1) + 1) = ?1 || ?3",
    ] {
        sqlx::query(query).bind(old.as_ref()).bind(new.as_ref()).bind(MAIN_SEPARATOR_STR).execute(&mut *tx).await?;
    }
    move_file(src, dst).await?;
    if let Err(error) = tx.commit().await {
        move_file(dst, src).await.context("could not restore the file after saving watch history failed")?;
        return Err(error.into());
    }
    Ok(())
}

#[derive(Debug, Default, Serialize, async_graphql::SimpleObject)]
#[serde(rename_all = "camelCase")]
pub struct UndoReport {
    pub undone: usize,
    pub problems: Vec<String>,
}

pub async fn undo(db: &SqlitePool, batch: &str) -> anyhow::Result<UndoReport> {
    let ops: Vec<(i64, String, Option<String>, String)> = sqlx::query_as(
        "SELECT id, kind, src, dst FROM file_ops WHERE batch = ? AND undone_at IS NULL ORDER BY id DESC",
    )
    .bind(batch)
    .fetch_all(db)
    .await?;

    let mut report = UndoReport::default();

    for (id, kind, src, dst) in ops {
        let dst = PathBuf::from(dst);

        let result: anyhow::Result<()> = async {
            match kind.as_str() {
                "rename" | "move" => {
                    let src = PathBuf::from(src.context("no source recorded")?);

                    check_rename_destination(&dst, &src)?;

                    if !dst.exists() {
                        bail!("{} is gone", dst.display());
                    }

                    if let Some(parent) = src.parent() {
                        std::fs::create_dir_all(parent)?;
                    }

                    move_with_progress(db, &dst, &src).await
                },
                "hardlink" | "copy" => {
                    if dst.exists() {
                        std::fs::remove_file(&dst)?;
                    }
                    Ok(())
                },
                "mkdir" => match std::fs::remove_dir(&dst) {
                    Ok(()) => Ok(()),
                    Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
                    Err(e) => Err(anyhow::Error::from(e).context(format!("can't remove directory {}", dst.display()))),
                },
                other => bail!("don't know how to undo {other:?}"),
            }
        }
        .await;

        match result {
            Ok(()) => {
                report.undone += 1;
                sqlx::query("UPDATE file_ops SET undone_at = ? WHERE id = ?").bind(now()).bind(id).execute(db).await?;
            },
            Err(e) => report.problems.push(format!("{e:#}")),
        }
    }

    Ok(report)
}

/// Where `path` is now, following any renames made after it was put there.
async fn current_path(db: &SqlitePool, path: String, mut after_id: i64) -> anyhow::Result<String> {
    let mut at = path;

    while let Some((id, dst)) = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, dst FROM file_ops
         WHERE kind = 'rename' AND src = ? AND undone_at IS NULL AND id > ?
         ORDER BY id LIMIT 1",
    )
    .bind(&at)
    .bind(after_id)
    .fetch_optional(db)
    .await?
    {
        after_id = id;
        at = dst;
    }

    Ok(at)
}

/// Which season a library file is, from the last scan or else its name.
async fn season_of(db: &SqlitePool, path: &Path) -> anyhow::Result<Option<u32>> {
    let scanned: Option<Option<i64>> = sqlx::query_scalar("SELECT season FROM media WHERE path = ?")
        .bind(path.to_string_lossy().to_string())
        .fetch_optional(db)
        .await?;

    if let Some(Some(season)) = scanned {
        return Ok(Some(season as u32));
    }

    let named = path.file_stem().and_then(|s| parse::episode_number(&s.to_string_lossy())).map(|n| n.season);

    Ok(named.or_else(|| {
        let folder = path.parent()?.file_name()?.to_string_lossy().to_string();
        parse::season_number(&folder)
    }))
}

/// Deletes the files a batch put into the library (only those of `season`,
/// when given), and the folders it made for them once they're empty. Unlike
/// [`undo`], moved files aren't put back.
pub async fn delete_placed(db: &SqlitePool, batch: &str, season: Option<u32>) -> anyhow::Result<UndoReport> {
    let ops: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT id, kind, dst FROM file_ops WHERE batch = ? AND undone_at IS NULL ORDER BY id DESC")
            .bind(batch)
            .fetch_all(db)
            .await?;

    let mut report = UndoReport::default();

    for (id, kind, dst) in ops {
        let result: anyhow::Result<()> = match kind.as_str() {
            "hardlink" | "copy" | "move" => {
                let at = PathBuf::from(current_path(db, dst, id).await?);

                if season.is_some() && season_of(db, &at).await? != season {
                    continue;
                }

                match std::fs::remove_file(&at) {
                    Err(e) if e.kind() != ErrorKind::NotFound => {
                        Err(anyhow::Error::from(e).context(format!("can't delete {}", at.display())))
                    },
                    _ => {
                        sqlx::query("DELETE FROM media WHERE path = ?")
                            .bind(at.to_string_lossy().to_string())
                            .execute(db)
                            .await?;

                        Ok(())
                    },
                }
            },
            "mkdir" => {
                let _ = std::fs::remove_dir(&dst);

                if Path::new(&dst).exists() {
                    continue;
                }

                Ok(())
            },
            _ => continue,
        };

        match result {
            Ok(()) => {
                report.undone += 1;
                sqlx::query("UPDATE file_ops SET undone_at = ? WHERE id = ?").bind(now()).bind(id).execute(db).await?;
            },
            Err(e) => report.problems.push(format!("{e:#}")),
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn db() -> SqlitePool {
        let dir = std::env::temp_dir().join(format!("ts-fsops-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::db::open(&dir.join("t.db")).await.unwrap()
    }

    #[tokio::test]
    async fn renames_and_undo_preserve_every_users_history() {
        let db = db().await;
        let dir = std::env::temp_dir().join(format!("ts-history-{}", uuid::Uuid::new_v4()));
        let old = dir.join("Show_100%");
        let new = dir.join("Renamed");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("ep.mkv"), b"video").unwrap();
        for id in [1, 2] {
            sqlx::query(
                "INSERT INTO users (id, handle, username, password_hash, created_at) VALUES (?1, ?1, ?1, '', 0)",
            )
            .bind(id)
            .execute(&db)
            .await
            .unwrap();
            for path in [old.join("ep.mkv"), dir.join("Show_100%Extra/ep.mkv")] {
                sqlx::query("INSERT INTO progress VALUES (?, ?, 42, 100, ?, 10)")
                    .bind(id)
                    .bind(path.to_string_lossy().as_ref())
                    .bind(id == 2)
                    .execute(&db)
                    .await
                    .unwrap();
            }
        }
        sqlx::query("INSERT INTO items (id, library, kind, path, folder_title, title, sort_title, added_at, updated_at) VALUES (1, 'test', 'show', ?, 'Show', 'Show', 'Show', 0, 0)")
            .bind(old.to_string_lossy().as_ref()).execute(&db).await.unwrap();
        sqlx::query("INSERT INTO media (id, item_id, path, size, mtime, added_at) VALUES (1, 1, ?, 1, 0, 0)")
            .bind(old.join("ep.mkv").to_string_lossy().as_ref())
            .execute(&db)
            .await
            .unwrap();
        let batch = Batch::new(&db, "history", "test");
        batch.rename(&old, &new).await.unwrap();
        for path in [new.join("ep.mkv"), dir.join("Show_100%Extra/ep.mkv")] {
            let rows: Vec<(i64, f64, bool)> = sqlx::query_as(
                "SELECT user_id, position, finished FROM progress WHERE media_path = ? ORDER BY user_id",
            )
            .bind(path.to_string_lossy().as_ref())
            .fetch_all(&db)
            .await
            .unwrap();
            assert_eq!(rows, vec![(1, 42.0, false), (2, 42.0, true)]);
        }
        let media: String = sqlx::query_scalar("SELECT path FROM media WHERE id = 1").fetch_one(&db).await.unwrap();
        assert_eq!(Path::new(&media), new.join("ep.mkv"));
        assert!(undo(&db, "history").await.unwrap().problems.is_empty());
        let item: String = sqlx::query_scalar("SELECT path FROM items WHERE id = 1").fetch_one(&db).await.unwrap();
        assert_eq!(Path::new(&item), old);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM progress WHERE media_path = ?")
            .bind(old.join("ep.mkv").to_string_lossy().as_ref())
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(count, 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn rename_and_undo() {
        let db = db().await;
        let dir = std::env::temp_dir().join(format!("ts-fsops-files-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.mkv");
        std::fs::write(&a, b"x").unwrap();
        let b = dir.join("Season 01/b.mkv");
        let batch = Batch::new(&db, "t1", "test");
        batch.rename(&a, &b).await.unwrap();
        assert!(b.exists() && !a.exists());

        std::fs::write(&a, b"y").unwrap();
        assert!(batch.rename(&a, &b).await.is_err());
        std::fs::remove_file(&a).unwrap();

        let report = undo(&db, "t1").await.unwrap();
        assert_eq!(report.undone, 2, "{:?}", report.problems);
        assert!(a.exists() && !dir.join("Season 01").exists());
    }

    #[tokio::test]
    async fn rename_rejects_an_existing_hard_link_to_the_source() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let dir = std::env::temp_dir().join(format!("ts-fsops-hardlinks-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let src = dir.join("video.mkv");
        let dst = dir.join("other.mkv");
        std::fs::write(&src, b"video").unwrap();
        std::fs::hard_link(&src, &dst).unwrap();
        sqlx::query("INSERT INTO items (id, library, kind, path, folder_title, title, sort_title, added_at, updated_at) VALUES (1, 'test', 'movie', ?, 'Video', 'Video', 'Video', 0, 0)")
            .bind(src.to_string_lossy().as_ref()).execute(&db).await.unwrap();

        let result = Batch::new(&db, "hardlinks", "test").rename(&src, &dst).await;
        assert!(src.exists() && dst.exists());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(result.unwrap_err().to_string().contains("already exists"));
        let path: String = sqlx::query_scalar("SELECT path FROM items WHERE id = 1").fetch_one(&db).await.unwrap();
        assert_eq!(Path::new(&path), src);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM file_ops").fetch_one(&db).await.unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn rename_and_undo_change_the_case_of_the_directory_entry() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let dir = std::env::temp_dir().join(format!("ts-fsops-case-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let src = dir.join("video.mkv");
        let dst = dir.join("VIDEO.mkv");
        std::fs::write(&src, b"video").unwrap();

        let name = || std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().file_name();
        Batch::new(&db, "case", "test").rename(&src, &dst).await.unwrap();
        assert_eq!(name(), dst.file_name().unwrap());
        let report = undo(&db, "case").await.unwrap();
        assert_eq!(report.undone, 1, "{:?}", report.problems);
        assert_eq!(name(), src.file_name().unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn transfer_falls_back() {
        let db = db().await;
        let dir = std::env::temp_dir().join(format!("ts-fsops-files-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("dl.mkv");
        std::fs::write(&src, b"data").unwrap();
        let batch = Batch::new(&db, "t2", "test");
        let how = batch.transfer(&src, &dir.join("lib/ep.mkv"), &[Transfer::Hardlink, Transfer::Copy]).await.unwrap();
        assert_eq!(how, Transfer::Hardlink);
        assert!(src.exists());
        assert!(batch.transfer(&src, &dir.join("lib/ep.mkv"), &[Transfer::Copy]).await.is_err());
    }

    #[tokio::test]
    async fn delete_placed_follows_renames() {
        let db = db().await;
        let dir = std::env::temp_dir().join(format!("ts-fsops-files-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("dl.mkv");
        std::fs::write(&src, b"data").unwrap();
        let placed = dir.join("lib/Season 01/ep.mkv");
        Batch::new(&db, "import-1", "test").transfer(&src, &placed, &[Transfer::Move]).await.unwrap();
        let renamed = dir.join("lib/Season 01/S01E01.mkv");
        Batch::new(&db, "rename-1", "test").rename(&placed, &renamed).await.unwrap();

        let report = delete_placed(&db, "import-1", None).await.unwrap();
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert!(!renamed.exists() && !src.exists());
        assert!(!dir.join("lib").exists());
    }

    #[tokio::test]
    async fn delete_placed_keeps_other_seasons() {
        let db = db().await;
        let dir = std::env::temp_dir().join(format!("ts-fsops-files-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let batch = Batch::new(&db, "import-2", "test");

        for (src, dst) in [("a.mkv", "lib/Season 01/Show S01E01.mkv"), ("b.mkv", "lib/Season 02/Show S02E01.mkv")] {
            std::fs::write(dir.join(src), b"x").unwrap();
            batch.transfer(&dir.join(src), &dir.join(dst), &[Transfer::Move]).await.unwrap();
        }

        let report = delete_placed(&db, "import-2", Some(2)).await.unwrap();
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert!(dir.join("lib/Season 01/Show S01E01.mkv").exists());
        assert!(!dir.join("lib/Season 02").exists());
    }

    #[tokio::test]
    async fn undo_leaves_nonempty_directories_eligible_for_retry() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let dir = std::env::temp_dir().join(format!("ts-fsops-undo-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let batch = Batch::new(&db, "dirs", "test");
        let nonempty = dir.join("nonempty");
        let absent = dir.join("absent");
        batch.mkdirs(&nonempty).await.unwrap();
        batch.mkdirs(&absent).await.unwrap();
        std::fs::remove_dir(&absent).unwrap();
        let untracked = nonempty.join("untracked.txt");
        std::fs::write(&untracked, b"keep me").unwrap();

        let report = undo(&db, "dirs").await.unwrap();
        assert_eq!(report.undone, 1);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(std::fs::read(&untracked).unwrap(), b"keep me");

        std::fs::remove_file(untracked).unwrap();
        let report = undo(&db, "dirs").await.unwrap();
        assert_eq!(report.undone, 1, "{:?}", report.problems);
        assert!(!nonempty.exists());
        std::fs::remove_dir(dir).unwrap();
    }

    #[tokio::test]
    async fn concurrent_mkdirs_succeeds_and_records_once() {
        let db = db().await;
        let dir = std::env::temp_dir().join(format!("ts-fsops-mkdirs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let show = dir.join("Show");
        let season = show.join("Season 01");
        let b1 = Batch::new(&db, "m1", "test");
        let b2 = Batch::new(&db, "m2", "test");

        let (r1, r2) = tokio::join!(b1.mkdirs(&season), b2.mkdirs(&season));
        r1.unwrap();
        r2.unwrap();
        assert!(season.is_dir());

        let recorded: Vec<String> = sqlx::query_scalar("SELECT dst FROM file_ops WHERE kind = 'mkdir' ORDER BY dst")
            .fetch_all(&db)
            .await
            .unwrap();
        assert_eq!(recorded, vec![show.to_string_lossy().into_owned(), season.to_string_lossy().into_owned()]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn delete_placed_follows_rename_cycle_once() {
        let db = db().await;
        let dir = std::env::temp_dir().join(format!("ts-fsops-files-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("download.mkv");
        std::fs::write(&src, b"episode").unwrap();
        let [a, b, c] = ["a.mkv", "b.mkv", "c.mkv"].map(|name| dir.join(name));
        Batch::new(&db, "import-cycle", "test").transfer(&src, &a, &[Transfer::Copy]).await.unwrap();

        for (batch, from, to) in [("rename-a", &a, &b), ("rename-b", &b, &c), ("rename-c", &c, &a)] {
            Batch::new(&db, batch, "test").rename(from, to).await.unwrap();
        }
        std::fs::write(&c, b"another episode").unwrap();

        let report = delete_placed(&db, "import-cycle", None).await.unwrap();
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert_eq!(report.undone, 1);
        assert!(!a.exists());
        assert_eq!(std::fs::read(&c).unwrap(), b"another episode");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn delete_placed_ignores_renames_before_the_import() {
        let db = db().await;
        let dir = std::env::temp_dir().join(format!("ts-fsops-files-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("download.mkv");
        let reused = dir.join("episode.mkv");
        let previous = dir.join("previous.mkv");
        std::fs::write(&reused, b"previous episode").unwrap();
        Batch::new(&db, "rename-old", "test").rename(&reused, &previous).await.unwrap();
        std::fs::write(&src, b"new episode").unwrap();
        Batch::new(&db, "import-new", "test").transfer(&src, &reused, &[Transfer::Copy]).await.unwrap();

        let report = delete_placed(&db, "import-new", None).await.unwrap();
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert_eq!(report.undone, 1);
        assert!(!reused.exists());
        assert_eq!(std::fs::read(&previous).unwrap(), b"previous episode");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
