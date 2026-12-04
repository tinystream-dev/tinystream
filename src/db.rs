// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

pub async fn open(path: &Path) -> anyhow::Result<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(10));

    let pool = SqlitePoolOptions::new().max_connections(8).connect_with(options).await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// An empty in-memory database for a test to make the tables it needs in.
#[cfg(test)]
pub async fn memory() -> SqlitePool {
    SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap()
}

/// Reads a column holding a JSON array of strings, which reads as empty when it's missing or
/// broken.
pub fn list(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Writes a value to a JSON column.
pub fn json(v: &impl Serialize) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn any_directory_name_works() {
        let dir = std::env::temp_dir().join(format!("tinystream-db-{}-media?test#1%20", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tinystream.db");
        open(&file).await.unwrap().close().await;
        assert!(file.is_file());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
