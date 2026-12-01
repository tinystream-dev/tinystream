// SPDX-License-Identifier: AGPL-3.0-or-later

//! The extension notifiers people turned on as channels for their notifications.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::SqlitePool;

use crate::notifications::Notification;

#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    pub extension: String,
    /// What they filled in the notifier's recipient form.
    pub recipient: Map<String, Value>,
    /// The kinds of notifications it gets, like `aired`; every kind when None.
    pub kinds: Option<Vec<String>>,
}

/// The kinds of notifications tinystream sends.
pub const KINDS: [&str; 8] =
    ["aired", "ready", "invite", "request", "requestApproved", "requestDeclined", "clip", "clipReady"];

/// A notification as it waits in a notifier's queue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Queued {
    pub user: i64,
    pub kind: String,
    pub title: String,
    pub body: Option<String>,
    pub image: Option<String>,
    pub link: Option<String>,
    pub priority: bool,
    pub created_at: i64,
}

impl Queued {
    pub fn new(user: i64, n: &Notification) -> Self {
        Self {
            user,
            kind: n.kind.clone(),
            title: n.title.clone(),
            body: n.body.clone(),
            image: n.image.clone(),
            link: n.link.clone(),
            priority: n.priority,
            created_at: n.created_at,
        }
    }
}

type Row = (String, String, Option<String>);

fn channel((extension, recipient, kinds): Row) -> Channel {
    Channel {
        extension,
        recipient: serde_json::from_str(&recipient).unwrap_or_default(),
        kinds: kinds.and_then(|k| serde_json::from_str(&k).ok()),
    }
}

/// Turns the channel on for `user`, or changes it.
pub async fn save(
    db: &SqlitePool,
    extension: &str,
    user: i64,
    recipient: &Map<String, Value>,
    kinds: Option<&[String]>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO extension_channels (extension_id, user_id, recipient, kinds) VALUES (?, ?, ?, ?)
         ON CONFLICT (extension_id, user_id) DO UPDATE SET recipient = excluded.recipient, kinds = excluded.kinds",
    )
    .bind(extension)
    .bind(user)
    .bind(Value::Object(recipient.clone()).to_string())
    .bind(kinds.map(|k| serde_json::json!(k).to_string()))
    .execute(db)
    .await?;
    Ok(())
}

#[cfg_attr(not(test), expect(dead_code, reason = "notification settings come with #162"))]
pub async fn remove(db: &SqlitePool, extension: &str, user: i64) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM extension_channels WHERE extension_id = ? AND user_id = ?")
        .bind(extension)
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn get(db: &SqlitePool, extension: &str, user: i64) -> sqlx::Result<Option<Channel>> {
    let row: Option<Row> = sqlx::query_as(
        "SELECT extension_id, recipient, kinds FROM extension_channels WHERE extension_id = ? AND user_id = ?",
    )
    .bind(extension)
    .bind(user)
    .fetch_optional(db)
    .await?;
    Ok(row.map(channel))
}

/// `user`'s channels, whether or not their extensions are installed.
#[cfg_attr(not(test), expect(dead_code, reason = "notification settings come with #162"))]
pub async fn of(db: &SqlitePool, user: i64) -> sqlx::Result<Vec<Channel>> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT extension_id, recipient, kinds FROM extension_channels WHERE user_id = ? ORDER BY extension_id",
    )
    .bind(user)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(channel).collect())
}

/// The enabled extensions whose channels take `user`'s notifications of `kind`.
pub async fn taking(db: &SqlitePool, user: i64, kind: &str) -> sqlx::Result<Vec<String>> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.extension_id, c.recipient, c.kinds FROM extension_channels c
         JOIN extensions e ON e.id = c.extension_id AND e.enabled
         WHERE c.user_id = ? ORDER BY c.extension_id",
    )
    .bind(user)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(channel)
        .filter(|c| c.kinds.as_ref().is_none_or(|kinds| kinds.iter().any(|k| k == kind)))
        .map(|c| c.extension)
        .collect())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::secrets::tests::setup;

    async fn user(db: &SqlitePool, name: &str) -> i64 {
        sqlx::query_scalar(
            "INSERT INTO users (handle, username, password_hash, created_at) VALUES (?, ?, '', 0) RETURNING id",
        )
        .bind(name)
        .bind(name)
        .fetch_one(db)
        .await
        .unwrap()
    }

    async fn install(db: &SqlitePool, id: &str, enabled: bool) {
        sqlx::query(
            "INSERT INTO extensions (id, manifest, approved, hash, enabled, installed_at, updated_at)
             VALUES (?, '{}', '{}', '', ?, 0, 0)",
        )
        .bind(id)
        .bind(enabled)
        .execute(db)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn routes_kinds_to_the_channels_that_take_them() {
        let (db, _) = setup().await;
        let (alice, bob) = (user(&db, "alice").await, user(&db, "bob").await);
        install(&db, "dev.ntfy", true).await;
        install(&db, "dev.bot", true).await;
        install(&db, "dev.off", false).await;

        let topic = json!({"topic": "alice"}).as_object().unwrap().clone();
        save(&db, "dev.ntfy", alice, &topic, None).await.unwrap();
        save(&db, "dev.bot", alice, &Map::new(), Some(&["request".into()])).await.unwrap();
        save(&db, "dev.off", alice, &Map::new(), None).await.unwrap();
        save(&db, "dev.gone", alice, &Map::new(), None).await.unwrap();

        assert_eq!(taking(&db, alice, "request").await.unwrap(), ["dev.bot", "dev.ntfy"]);
        assert_eq!(taking(&db, alice, "aired").await.unwrap(), ["dev.ntfy"]);
        assert!(taking(&db, bob, "aired").await.unwrap().is_empty());

        assert_eq!(get(&db, "dev.ntfy", alice).await.unwrap().unwrap().recipient, topic);
        assert_eq!(of(&db, alice).await.unwrap().len(), 4);
        remove(&db, "dev.ntfy", alice).await.unwrap();
        assert_eq!(taking(&db, alice, "aired").await.unwrap(), Vec::<String>::new());
    }
}
