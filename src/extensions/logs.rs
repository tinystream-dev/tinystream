// SPDX-License-Identifier: AGPL-3.0-or-later

//! Each extension's log: what it writes, and what happened to it. The newest lines are kept.

use sqlx::SqlitePool;
use tokio::sync::mpsc;

use crate::db::now;

const KEEP: i64 = 1000;
const LONGEST: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "debug" => Level::Debug,
            "warn" => Level::Warn,
            "error" => Level::Error,
            _ => Level::Info,
        }
    }
}

#[derive(Debug, Clone)]
#[cfg_attr(not(test), expect(dead_code, reason = "the admin pages come with #163"))]
pub struct Line {
    pub id: i64,
    pub at: i64,
    pub level: Level,
    pub message: String,
}

/// Writes lines in the background, so writing never waits for the database.
#[derive(Clone)]
pub struct Logs {
    tx: mpsc::UnboundedSender<(String, Level, String)>,
}

impl Logs {
    pub fn new(db: SqlitePool) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(write(db, rx));
        Self { tx }
    }

    pub fn write(&self, extension: &str, level: Level, message: impl Into<String>) {
        let mut message = message.into();

        if message.len() > LONGEST {
            let mut end = LONGEST;
            while !message.is_char_boundary(end) {
                end -= 1;
            }
            message.truncate(end);
            message.push('…');
        }

        tracing::debug!(target: "tinystream::extension", "{extension}: {message}");
        let _ = self.tx.send((extension.to_string(), level, message));
    }
}

async fn write(db: SqlitePool, mut rx: mpsc::UnboundedReceiver<(String, Level, String)>) {
    let mut lines = Vec::new();

    while rx.recv_many(&mut lines, 256).await > 0 {
        if let Err(e) = insert(&db, &lines).await {
            tracing::warn!("can't write extension logs: {e}");
        }
        lines.clear();
    }
}

async fn insert(db: &SqlitePool, lines: &[(String, Level, String)]) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    let at = now();

    for (extension, level, message) in lines {
        sqlx::query("INSERT INTO extension_logs (extension_id, at, level, message) VALUES (?, ?, ?, ?)")
            .bind(extension)
            .bind(at)
            .bind(level.as_str())
            .bind(message)
            .execute(&mut *tx)
            .await?;
    }

    let mut extensions: Vec<&str> = lines.iter().map(|(e, _, _)| e.as_str()).collect();
    extensions.sort_unstable();
    extensions.dedup();

    for extension in extensions {
        sqlx::query(
            "DELETE FROM extension_logs WHERE extension_id = ?1 AND id <= (
                SELECT id FROM extension_logs WHERE extension_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2
             )",
        )
        .bind(extension)
        .bind(KEEP)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await
}

/// The newest lines, newest first.
#[cfg_attr(not(test), expect(dead_code, reason = "the admin pages come with #163"))]
pub async fn recent(db: &SqlitePool, extension: &str, limit: i64) -> sqlx::Result<Vec<Line>> {
    let rows: Vec<(i64, i64, String, String)> = sqlx::query_as(
        "SELECT id, at, level, message FROM extension_logs WHERE extension_id = ? ORDER BY id DESC LIMIT ?",
    )
    .bind(extension)
    .bind(limit)
    .fetch_all(db)
    .await?;

    Ok(rows.into_iter().map(|(id, at, level, message)| Line { id, at, level: Level::parse(&level), message }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::tests::setup;

    #[tokio::test]
    async fn keeps_the_newest() {
        let (db, _) = setup().await;
        let lines: Vec<_> = (0..KEEP + 5).map(|i| ("a".to_string(), Level::Info, format!("line {i}"))).collect();
        insert(&db, &lines).await.unwrap();
        insert(&db, &[("b".into(), Level::Warn, "other".into())]).await.unwrap();

        let recent = recent(&db, "a", 2000).await.unwrap();
        assert_eq!(recent.len() as i64, KEEP);
        assert_eq!(recent[0].message, format!("line {}", KEEP + 4));
        assert!(recent[0].id > recent[1].id && recent[0].at > 0);
        assert_eq!(super::recent(&db, "b", 10).await.unwrap()[0].level, Level::Warn);
    }
}
