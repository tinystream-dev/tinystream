// SPDX-License-Identifier: AGPL-3.0-or-later

//! Linking tinystream accounts to identities somewhere else, like Discord users. An extension asks
//! for a code; whoever opens its link while signed in confirms it.

use rand::RngCore;
use sqlx::SqlitePool;

use crate::auth::token_hash;
use crate::db::now;

pub const LIFETIME: i64 = 600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub id: String,
    pub name: String,
}

/// A new one-time code that links `identity`. Older codes for the same identity stop working.
pub async fn code(db: &SqlitePool, extension: &str, identity: &Identity) -> sqlx::Result<String> {
    let t = now();
    sqlx::query("DELETE FROM extension_link_codes WHERE expires_at <= ? OR (extension_id = ? AND identity = ?)")
        .bind(t)
        .bind(extension)
        .bind(&identity.id)
        .execute(db)
        .await?;

    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    let code = hex::encode(bytes);

    sqlx::query(
        "INSERT INTO extension_link_codes (code_hash, extension_id, identity, name, expires_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(token_hash(&code))
    .bind(extension)
    .bind(&identity.id)
    .bind(&identity.name)
    .bind(t + LIFETIME)
    .execute(db)
    .await?;

    Ok(code)
}

pub struct Pending {
    pub extension: String,
    pub identity: Identity,
    pub expires_at: i64,
}

/// What a working code would link.
pub async fn pending(db: &SqlitePool, code: &str) -> sqlx::Result<Option<Pending>> {
    let row: Option<(String, String, String, i64)> = sqlx::query_as(
        "SELECT extension_id, identity, name, expires_at FROM extension_link_codes WHERE code_hash = ? AND expires_at > ?",
    )
    .bind(token_hash(code))
    .bind(now())
    .fetch_optional(db)
    .await?;

    Ok(row.map(|(extension, id, name, expires_at)| Pending { extension, identity: Identity { id, name }, expires_at }))
}

/// Links what `code` names to `user_id`, replacing whatever either side was linked to before.
/// Returns the extension, or `None` if the code doesn't work.
pub async fn confirm(db: &SqlitePool, code: &str, user_id: i64) -> sqlx::Result<Option<String>> {
    let mut tx = db.begin().await?;
    let row: Option<(String, String, String)> = sqlx::query_as(
        "DELETE FROM extension_link_codes WHERE code_hash = ? AND expires_at > ? RETURNING extension_id, identity, name",
    )
    .bind(token_hash(code))
    .bind(now())
    .fetch_optional(&mut *tx)
    .await?;

    let Some((extension, identity, name)) = row else {
        return Ok(None);
    };

    sqlx::query("DELETE FROM extension_links WHERE extension_id = ? AND (user_id = ? OR identity = ?)")
        .bind(&extension)
        .bind(user_id)
        .bind(&identity)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO extension_links (extension_id, user_id, identity, name, linked_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&extension)
    .bind(user_id)
    .bind(&identity)
    .bind(&name)
    .bind(now())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(extension))
}

pub async fn user_of(db: &SqlitePool, extension: &str, identity: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT user_id FROM extension_links WHERE extension_id = ? AND identity = ?")
        .bind(extension)
        .bind(identity)
        .fetch_optional(db)
        .await
}

pub async fn identity_of(db: &SqlitePool, extension: &str, user_id: i64) -> sqlx::Result<Option<Identity>> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT identity, name FROM extension_links WHERE extension_id = ? AND user_id = ?")
            .bind(extension)
            .bind(user_id)
            .fetch_optional(db)
            .await?;

    Ok(row.map(|(id, name)| Identity { id, name }))
}

/// Whether there was a link to remove.
pub async fn unlink(db: &SqlitePool, extension: &str, user_id: i64) -> sqlx::Result<bool> {
    let done = sqlx::query("DELETE FROM extension_links WHERE extension_id = ? AND user_id = ?")
        .bind(extension)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(done.rows_affected() > 0)
}

pub struct Linked {
    pub extension: String,
    pub identity: Identity,
    pub linked_at: i64,
}

/// Every identity linked to `user_id`.
pub async fn linked(db: &SqlitePool, user_id: i64) -> sqlx::Result<Vec<Linked>> {
    let rows: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT extension_id, identity, name, linked_at FROM extension_links WHERE user_id = ? ORDER BY linked_at",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(extension, id, name, linked_at)| Linked { extension, identity: Identity { id, name }, linked_at })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::tests::setup;

    fn discord(id: &str) -> Identity {
        Identity { id: id.into(), name: format!("user{id}") }
    }

    async fn user(db: &SqlitePool, name: &str) -> i64 {
        sqlx::query_scalar(
            "INSERT INTO users (username, handle, password_hash, created_at) VALUES (?, ?, '', 0) RETURNING id",
        )
        .bind(name)
        .bind(name)
        .fetch_one(db)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn links_once() {
        let (db, _) = setup().await;
        let alice = user(&db, "alice").await;
        let code = code(&db, "bot", &discord("1")).await.unwrap();

        assert_eq!(pending(&db, &code).await.unwrap().unwrap().identity, discord("1"));
        assert_eq!(confirm(&db, &code, alice).await.unwrap().as_deref(), Some("bot"));
        assert_eq!(confirm(&db, &code, alice).await.unwrap(), None);
        assert_eq!(user_of(&db, "bot", "1").await.unwrap(), Some(alice));
        assert_eq!(user_of(&db, "other", "1").await.unwrap(), None);
    }

    #[tokio::test]
    async fn codes_expire() {
        let (db, _) = setup().await;
        let alice = user(&db, "alice").await;
        let code = code(&db, "bot", &discord("1")).await.unwrap();
        sqlx::query("UPDATE extension_link_codes SET expires_at = ?").bind(now()).execute(&db).await.unwrap();

        assert!(pending(&db, &code).await.unwrap().is_none());
        assert_eq!(confirm(&db, &code, alice).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_new_code_replaces_the_old_one() {
        let (db, _) = setup().await;
        let old = code(&db, "bot", &discord("1")).await.unwrap();
        let new = code(&db, "bot", &discord("1")).await.unwrap();

        assert!(pending(&db, &old).await.unwrap().is_none());
        assert!(pending(&db, &new).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn linking_again_replaces_both_sides() {
        let (db, _) = setup().await;
        let (alice, bob) = (user(&db, "alice").await, user(&db, "bob").await);

        let c = code(&db, "bot", &discord("1")).await.unwrap();
        confirm(&db, &c, alice).await.unwrap();

        // Alice links another identity: the first one is let go.
        let c = code(&db, "bot", &discord("2")).await.unwrap();
        confirm(&db, &c, alice).await.unwrap();
        assert_eq!(user_of(&db, "bot", "1").await.unwrap(), None);
        assert_eq!(identity_of(&db, "bot", alice).await.unwrap(), Some(discord("2")));

        // Bob links the identity Alice has: it moves to him.
        let c = code(&db, "bot", &discord("2")).await.unwrap();
        confirm(&db, &c, bob).await.unwrap();
        assert_eq!(identity_of(&db, "bot", alice).await.unwrap(), None);
        assert_eq!(user_of(&db, "bot", "2").await.unwrap(), Some(bob));
    }

    #[tokio::test]
    async fn unlinks() {
        let (db, _) = setup().await;
        let alice = user(&db, "alice").await;
        let c = code(&db, "bot", &discord("1")).await.unwrap();
        confirm(&db, &c, alice).await.unwrap();
        assert_eq!(linked(&db, alice).await.unwrap().len(), 1);

        assert!(unlink(&db, "bot", alice).await.unwrap());
        assert!(!unlink(&db, "bot", alice).await.unwrap());
        assert_eq!(user_of(&db, "bot", "1").await.unwrap(), None);
        assert!(linked(&db, alice).await.unwrap().is_empty());
    }
}
