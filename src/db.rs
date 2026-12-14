// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

pub async fn open(path: &Path) -> anyhow::Result<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .collation("genre_nocase", |left, right| focaccia::CaseFold::Full.casecmp(left, right))
        .busy_timeout(std::time::Duration::from_secs(10))
        .pragma("cache_size", "-32000")
        .pragma("mmap_size", "268435456")
        .pragma("temp_store", "MEMORY");

    let pool = SqlitePoolOptions::new().max_connections(16).connect_with(options).await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn any_directory_name_works() {
        // Windows doesn't allow `?` in file names.
        let name = if cfg!(windows) { "media#1%20" } else { "media?test#1%20" };
        let dir = std::env::temp_dir().join(format!("cobia-db-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("cobia.db");
        open(&file).await.unwrap().close().await;
        assert!(file.is_file());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
