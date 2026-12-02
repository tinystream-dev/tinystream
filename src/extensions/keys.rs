// SPDX-License-Identifier: AGPL-3.0-or-later

//! The author key each extension is pinned to: updates signed by any other need the admin to
//! confirm them.

use sqlx::SqlitePool;

use crate::db::now;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    pub key: String,
    pub pinned_at: i64,
}

pub async fn pinned(db: &SqlitePool, extension: &str) -> sqlx::Result<Option<Pinned>> {
    let row: Option<(String, i64)> = sqlx::query_as("SELECT key, pinned_at FROM extension_keys WHERE extension_id = ?")
        .bind(extension)
        .fetch_optional(db)
        .await?;

    Ok(row.map(|(key, pinned_at)| Pinned { key, pinned_at }))
}

/// Pins `extension` to `key`, replacing the key it was pinned to.
pub async fn pin(db: &SqlitePool, extension: &str, key: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO extension_keys (extension_id, key, pinned_at) VALUES (?, ?, ?)
         ON CONFLICT (extension_id) DO UPDATE SET key = excluded.key, pinned_at = excluded.pinned_at
         WHERE key <> excluded.key",
    )
    .bind(extension)
    .bind(key)
    .bind(now())
    .execute(db)
    .await?;
    Ok(())
}

/// Whether it was pinned.
pub async fn unpin(db: &SqlitePool, extension: &str) -> sqlx::Result<bool> {
    let done = sqlx::query("DELETE FROM extension_keys WHERE extension_id = ?").bind(extension).execute(db).await?;
    Ok(done.rows_affected() > 0)
}
