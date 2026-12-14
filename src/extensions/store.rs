// SPDX-License-Identifier: AGPL-3.0-or-later

//! Each extension's own key-value store.

use sqlx::SqlitePool;

pub const MAX_KEY: usize = 512;
pub const MAX_VALUE: usize = 1 << 20;
pub const MAX_TOTAL: i64 = 64 << 20;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Refused(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

pub async fn get(db: &SqlitePool, extension: &str, key: &str) -> sqlx::Result<Option<Vec<u8>>> {
    sqlx::query_scalar("SELECT value FROM extension_store WHERE extension_id = ? AND key = ?")
        .bind(extension)
        .bind(key)
        .fetch_optional(db)
        .await
}

pub async fn set(db: &SqlitePool, extension: &str, key: &str, value: &[u8]) -> Result<(), Error> {
    if key.is_empty() || key.len() > MAX_KEY {
        return Err(Error::Refused(format!("keys are 1 to {MAX_KEY} bytes long")));
    }

    if value.len() > MAX_VALUE {
        return Err(Error::Refused("values are at most 1 MiB".into()));
    }

    // Writing from the start, so another write between the read and the write can't fail it.
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let others: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(length(CAST(key AS BLOB)) + length(value)), 0) FROM extension_store WHERE extension_id = ? AND key <> ?",
    )
    .bind(extension)
    .bind(key)
    .fetch_one(&mut *tx)
    .await?;

    if others + key.len() as i64 + value.len() as i64 > MAX_TOTAL {
        return Err(Error::Refused("the store is full: it holds at most 64 MiB".into()));
    }

    sqlx::query(
        "INSERT INTO extension_store (extension_id, key, value) VALUES (?, ?, ?)
         ON CONFLICT (extension_id, key) DO UPDATE SET value = excluded.value",
    )
    .bind(extension)
    .bind(key)
    .bind(value)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn delete(db: &SqlitePool, extension: &str, key: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM extension_store WHERE extension_id = ? AND key = ?")
        .bind(extension)
        .bind(key)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn keys(db: &SqlitePool, extension: &str, prefix: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT key FROM extension_store WHERE extension_id = ?1 AND substr(key, 1, length(?2)) = ?2 ORDER BY key",
    )
    .bind(extension)
    .bind(prefix)
    .fetch_all(db)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::tests::setup;

    #[tokio::test]
    async fn extensions_only_see_their_own() {
        let (db, _) = setup().await;
        set(&db, "a", "token", b"mine").await.unwrap();
        set(&db, "b", "token", b"theirs").await.unwrap();
        set(&db, "a", "seen/1", b"").await.unwrap();

        assert_eq!(get(&db, "a", "token").await.unwrap().as_deref(), Some(&b"mine"[..]));
        assert_eq!(keys(&db, "b", "").await.unwrap(), ["token"]);
        assert_eq!(keys(&db, "a", "seen/").await.unwrap(), ["seen/1"]);

        delete(&db, "b", "token").await.unwrap();
        assert_eq!(get(&db, "a", "token").await.unwrap().as_deref(), Some(&b"mine"[..]));
    }

    #[tokio::test]
    async fn has_limits() {
        let (db, _) = setup().await;
        assert!(matches!(set(&db, "a", "", b"x").await, Err(Error::Refused(_))));
        assert!(matches!(set(&db, "a", "big", &vec![0; MAX_VALUE + 1]).await, Err(Error::Refused(_))));

        for i in 0..64 {
            let key = format!("{i}");
            set(&db, "a", &key, &vec![0; MAX_VALUE - key.len()]).await.unwrap();
        }
        assert!(matches!(set(&db, "a", "one more", b"x").await, Err(Error::Refused(_))));
        set(&db, "a", "0", b"smaller").await.unwrap();
    }

    #[tokio::test]
    async fn keys_count_toward_quota() {
        let (db, _) = setup().await;
        for i in 0..63 {
            let key = format!("{i}");
            set(&db, "a", &key, &vec![0; MAX_VALUE - key.len()]).await.unwrap();
        }
        set(&db, "a", "last", &vec![0; MAX_VALUE - "last".len() - 12]).await.unwrap();

        set(&db, "a", "🦀🦀", b"").await.unwrap();
        assert!(matches!(set(&db, "a", "🦀a", b"").await, Err(Error::Refused(_))));
        set(&db, "a", "🦀", b"").await.unwrap();
        assert!(matches!(set(&db, "a", "x", b"").await, Err(Error::Refused(_))));
    }
}
