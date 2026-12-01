// SPDX-License-Identifier: AGPL-3.0-or-later

//! Extensions' settings. Secret ones are sealed with the key encryption key, can be written but
//! never read back through the API, and are only ever opened to hand them to the extension.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use sqlx::SqlitePool;

use crate::secrets::Secrets;

type Row = (String, Option<String>, Option<Vec<u8>>, Option<String>);

async fn rows(db: &SqlitePool, extension: &str) -> sqlx::Result<Vec<Row>> {
    sqlx::query_as("SELECT name, value, secret, key_id FROM extension_settings WHERE extension_id = ? ORDER BY name")
        .bind(extension)
        .fetch_all(db)
        .await
}

/// The settings to start the extension with, secrets opened.
pub struct Opened {
    pub values: Map<String, Value>,
    /// Secrets another key sealed, which need entering again.
    pub stale: Vec<String>,
}

pub async fn open(db: &SqlitePool, secrets: &Secrets, extension: &str) -> anyhow::Result<Opened> {
    let mut opened = Opened { values: Map::new(), stale: Vec::new() };

    for (name, value, secret, key_id) in rows(db, extension).await? {
        let value = match (value, secret, key_id) {
            (Some(json), _, _) => serde_json::from_str(&json)?,
            (None, Some(sealed), Some(key_id)) => match secrets.open_setting(extension, &name, &key_id, &sealed) {
                Some(plain) => serde_json::from_slice(&plain)?,
                None => {
                    opened.stale.push(name);
                    continue;
                },
            },
            _ => continue,
        };

        opened.values.insert(name, value);
    }

    Ok(opened)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    Set,
    /// Another key sealed it.
    NeedsEntering,
}

/// What clients may see: plain values, and only whether each secret is there.
pub struct Shown {
    pub values: Map<String, Value>,
    pub secrets: BTreeMap<String, Secret>,
}

#[cfg_attr(not(test), expect(dead_code, reason = "the settings pages come with #161"))]
pub async fn shown(db: &SqlitePool, secrets: &Secrets, extension: &str) -> anyhow::Result<Shown> {
    let mut shown = Shown { values: Map::new(), secrets: BTreeMap::new() };

    for (name, value, secret, key_id) in rows(db, extension).await? {
        match (value, secret, key_id) {
            (Some(json), _, _) => {
                shown.values.insert(name, serde_json::from_str(&json)?);
            },
            (None, Some(sealed), Some(key_id)) => {
                let state = match secrets.open_setting(extension, &name, &key_id, &sealed) {
                    Some(_) => Secret::Set,
                    None => Secret::NeedsEntering,
                };
                shown.secrets.insert(name, state);
            },
            _ => {},
        }
    }

    Ok(shown)
}

/// Writes the settings in `values`; `null` removes one. Settings that aren't in `values` stay as
/// they are, which is how a client leaves a secret it can't see alone. Names in `secret` are
/// sealed.
#[cfg_attr(not(test), expect(dead_code, reason = "the settings pages come with #161"))]
pub async fn save(
    db: &SqlitePool,
    secrets: &Secrets,
    extension: &str,
    values: &Map<String, Value>,
    secret: &[&str],
) -> anyhow::Result<()> {
    let mut tx = db.begin().await?;

    for (name, value) in values {
        if value.is_null() {
            sqlx::query("DELETE FROM extension_settings WHERE extension_id = ? AND name = ?")
                .bind(extension)
                .bind(name)
                .execute(&mut *tx)
                .await?;
            continue;
        }

        let (plain, sealed, key_id) = if secret.contains(&name.as_str()) {
            let sealed = secrets.seal_setting(extension, name, &serde_json::to_vec(value)?);
            (None, Some(sealed.bytes), Some(sealed.key_id))
        } else {
            (Some(value.to_string()), None, None)
        };

        sqlx::query(
            "INSERT INTO extension_settings (extension_id, name, value, secret, key_id) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (extension_id, name) DO UPDATE SET value = excluded.value, secret = excluded.secret,
             key_id = excluded.key_id",
        )
        .bind(extension)
        .bind(name)
        .bind(plain)
        .bind(sealed)
        .bind(key_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::secrets::tests::setup;

    fn map(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[tokio::test]
    async fn secrets_are_never_shown() {
        let (db, key) = setup().await;
        let secrets = Secrets::open(&key, &db).await.unwrap();
        save(&db, &secrets, "bot", &map(json!({"guild": 7, "token": "hunter2"})), &["token"]).await.unwrap();

        let shown = shown(&db, &secrets, "bot").await.unwrap();
        assert_eq!(Value::Object(shown.values), json!({"guild": 7}));
        assert_eq!(shown.secrets.get("token"), Some(&Secret::Set));

        let stored: Option<String> = sqlx::query_scalar("SELECT value FROM extension_settings WHERE name = 'token'")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(stored, None);

        let opened = open(&db, &secrets, "bot").await.unwrap();
        assert_eq!(Value::Object(opened.values), json!({"guild": 7, "token": "hunter2"}));
    }

    #[tokio::test]
    async fn saving_without_a_secret_keeps_it() {
        let (db, key) = setup().await;
        let secrets = Secrets::open(&key, &db).await.unwrap();
        save(&db, &secrets, "bot", &map(json!({"guild": 7, "token": "hunter2"})), &["token"]).await.unwrap();
        save(&db, &secrets, "bot", &map(json!({"guild": 8})), &["token"]).await.unwrap();

        let opened = open(&db, &secrets, "bot").await.unwrap();
        assert_eq!(Value::Object(opened.values), json!({"guild": 8, "token": "hunter2"}));

        save(&db, &secrets, "bot", &map(json!({"token": null})), &["token"]).await.unwrap();
        assert!(shown(&db, &secrets, "bot").await.unwrap().secrets.is_empty());
    }

    #[tokio::test]
    async fn secrets_from_a_lost_key_need_entering_again() {
        let (db, key) = setup().await;
        let secrets = Secrets::open(&key, &db).await.unwrap();
        save(&db, &secrets, "bot", &map(json!({"guild": 7, "token": "hunter2"})), &["token"]).await.unwrap();
        std::fs::remove_file(&key).unwrap();

        let secrets = Secrets::open(&key, &db).await.unwrap();
        let opened = open(&db, &secrets, "bot").await.unwrap();
        assert_eq!(Value::Object(opened.values), json!({"guild": 7}));
        assert_eq!(opened.stale, ["token"]);
        assert_eq!(shown(&db, &secrets, "bot").await.unwrap().secrets.get("token"), Some(&Secret::NeedsEntering));

        save(&db, &secrets, "bot", &map(json!({"token": "new"})), &["token"]).await.unwrap();
        assert!(open(&db, &secrets, "bot").await.unwrap().stale.is_empty());
    }
}
