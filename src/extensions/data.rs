// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions keep on the server, which outlives them until an admin removes it.

use sqlx::SqlitePool;

/// The tables that hold what extensions keep, beyond their logs and queues.
const KEPT: [&str; 5] =
    ["extension_settings", "extension_store", "extension_links", "extension_channels", "extension_keys"];

/// Every table that holds something of an extension's.
const ALL: [&str; 8] = [
    "extension_settings",
    "extension_store",
    "extension_links",
    "extension_link_codes",
    "extension_channels",
    "extension_keys",
    "extension_logs",
    "extension_queue",
];

/// Extensions that aren't installed but kept settings, a store, linked accounts, people's channels
/// or a pinned key, by ID.
pub async fn kept(db: &SqlitePool) -> sqlx::Result<Vec<String>> {
    let tables: Vec<String> = KEPT.iter().map(|t| format!("SELECT extension_id FROM {t}")).collect();
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT extension_id FROM ({}) WHERE extension_id NOT IN (SELECT id FROM extensions) ORDER BY extension_id",
        tables.join(" UNION ")
    )))
    .fetch_all(db)
    .await
}

/// Deletes everything `extension` kept, unless it's installed. Returns whether it did.
pub async fn remove(db: &SqlitePool, extension: &str) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;

    let installed: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM extensions WHERE id = ?)")
        .bind(extension)
        .fetch_one(&mut *tx)
        .await?;
    if installed {
        return Ok(false);
    }

    for table in ALL {
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table} WHERE extension_id = ?")))
            .bind(extension)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(true)
}
