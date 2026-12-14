// SPDX-License-Identifier: AGPL-3.0-or-later

//! Each extension's queue of calls: events and notifications. They wait in the database until the
//! extension handles them, so restarts lose nothing, and come back later when it fails.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use sqlx::SqlitePool;

/// How many calls wait for an extension at most; the oldest go past it.
const MOST_WAITING: i64 = 10_000;
const MAX_BATCH_ITEMS: i64 = 500;
/// How many failed calls are kept for each extension.
const MOST_FAILED: i64 = 1000;
const LONGEST_ERROR: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Event,
    Notification,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Event => "event",
            Kind::Notification => "notification",
        }
    }

    fn parse(s: &str) -> Self {
        if s == "notification" { Kind::Notification } else { Kind::Event }
    }
}

/// How long a batch waits: until nothing joined it for `quiet`, or its first item has waited
/// `at_most`.
#[derive(Debug, Clone, Copy)]
pub struct Window {
    pub quiet: Duration,
    pub at_most: Duration,
}

/// How a failed call is tried again: after `first`, then twice as long each time up to `longest`.
/// Once it has failed for `until`, it goes on the failed list.
#[derive(Debug, Clone)]
pub struct Retry {
    pub first: Duration,
    pub longest: Duration,
    pub until: Duration,
}

impl Default for Retry {
    fn default() -> Self {
        Self {
            first: Duration::from_secs(10),
            longest: Duration::from_secs(3600),
            until: Duration::from_secs(24 * 3600),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Due {
    pub id: i64,
    pub kind: Kind,
    pub items: Vec<Value>,
}

#[derive(Debug, Clone)]
pub struct Failed {
    pub id: i64,
    pub kind: Kind,
    pub items: Vec<Value>,
    pub attempts: i64,
    pub error: Option<String>,
    pub created_at: i64,
    pub failed_at: i64,
}

/// Milliseconds since the Unix epoch, which every time in the queue is in.
pub fn millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(ms).unwrap_or(0)
}

fn ms(d: Duration) -> i64 {
    i64::try_from(d.as_millis()).unwrap_or(i64::MAX)
}

fn items(json: &str) -> Vec<Value> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Queues `item`. With a batch, it joins the one waiting under that key, or starts it. Returns how
/// many old calls went to make room.
pub async fn push(
    db: &SqlitePool,
    extension: &str,
    kind: Kind,
    item: &Value,
    batch: Option<(&str, Window)>,
    now: i64,
) -> sqlx::Result<u64> {
    let item = item.to_string();
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;

    let mut open: Option<(i64, i64, i64, i64)> = match batch {
        Some((key, _)) => {
            sqlx::query_as(
                "SELECT id, created_at, due_at, json_array_length(items)
                 FROM extension_queue WHERE extension_id = ? AND batch = ?",
            )
            .bind(extension)
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?
        },
        None => None,
    };

    if let Some((id, _, due_at, count)) = open
        && (due_at <= now || count >= MAX_BATCH_ITEMS)
    {
        sqlx::query("UPDATE extension_queue SET batch = NULL WHERE id = ?").bind(id).execute(&mut *tx).await?;
        open = None;
    }

    match (open, batch) {
        (Some((id, created_at, _, _)), Some((_, window))) => {
            let due = (created_at + ms(window.at_most)).min(now + ms(window.quiet));
            sqlx::query(
                "UPDATE extension_queue SET items = json_insert(items, '$[#]', json(?)), due_at = ? WHERE id = ?",
            )
            .bind(&item)
            .bind(due)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        },
        _ => {
            let due = batch.map_or(now, |(_, w)| now + ms(w.quiet.min(w.at_most)));
            sqlx::query(
                "INSERT INTO extension_queue (extension_id, kind, batch, items, created_at, due_at)
                 VALUES (?, ?, ?, json_array(json(?)), ?, ?)",
            )
            .bind(extension)
            .bind(kind.as_str())
            .bind(batch.map(|(key, _)| key))
            .bind(&item)
            .bind(now)
            .bind(due)
            .execute(&mut *tx)
            .await?;
        },
    }

    let dropped = sqlx::query(
        "DELETE FROM extension_queue WHERE extension_id = ?1 AND failed_at IS NULL AND id <= (
            SELECT id FROM extension_queue WHERE extension_id = ?1 AND failed_at IS NULL
            ORDER BY id DESC LIMIT 1 OFFSET ?2
         )",
    )
    .bind(extension)
    .bind(MOST_WAITING)
    .execute(&mut *tx)
    .await?
    .rows_affected();

    tx.commit().await?;
    Ok(dropped)
}

/// Takes the call that's due first, closing its batch so nothing joins it while it's handled.
pub async fn next(db: &SqlitePool, extension: &str, now: i64) -> sqlx::Result<Option<Due>> {
    let row: Option<(i64, String, String)> = sqlx::query_as(
        "UPDATE extension_queue SET batch = NULL WHERE id = (
            SELECT id FROM extension_queue WHERE extension_id = ? AND failed_at IS NULL AND due_at <= ?
            ORDER BY due_at, id LIMIT 1
         ) RETURNING id, kind, items",
    )
    .bind(extension)
    .bind(now)
    .fetch_optional(db)
    .await?;

    Ok(row.map(|(id, kind, json)| Due { id, kind: Kind::parse(&kind), items: items(&json) }))
}

/// When the next call is due.
pub async fn next_due(db: &SqlitePool, extension: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT MIN(due_at) FROM extension_queue WHERE extension_id = ? AND failed_at IS NULL")
        .bind(extension)
        .fetch_one(db)
        .await
}

pub async fn done(db: &SqlitePool, id: i64) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM extension_queue WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}

/// Notes that a call failed. It's due again after a while, or goes on the failed list once it has
/// failed for `retry.until`, which this returns.
pub async fn failed(db: &SqlitePool, id: i64, error: &str, retry: &Retry, now: i64) -> sqlx::Result<bool> {
    let mut error = error.to_string();
    if error.len() > LONGEST_ERROR {
        let mut end = LONGEST_ERROR;
        while !error.is_char_boundary(end) {
            end -= 1;
        }
        error.truncate(end);
    }

    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let row: Option<(String, i64, Option<i64>)> =
        sqlx::query_as("SELECT extension_id, attempts, failing_since FROM extension_queue WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;

    let Some((extension, attempts, since)) = row else { return Ok(false) };
    let attempts = attempts + 1;
    let since = since.unwrap_or(now);
    let gave_up = now - since >= ms(retry.until);

    if gave_up {
        sqlx::query(
            "UPDATE extension_queue SET attempts = ?, failing_since = ?, error = ?, failed_at = ? WHERE id = ?",
        )
        .bind(attempts)
        .bind(since)
        .bind(&error)
        .bind(now)
        .bind(id)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "DELETE FROM extension_queue WHERE extension_id = ?1 AND failed_at IS NOT NULL AND id IN (
                SELECT id FROM extension_queue WHERE extension_id = ?1 AND failed_at IS NOT NULL
                ORDER BY failed_at DESC, id DESC LIMIT -1 OFFSET ?2
             )",
        )
        .bind(&extension)
        .bind(MOST_FAILED)
        .execute(&mut *tx)
        .await?;
    } else {
        let wait = retry.first.saturating_mul(1 << (attempts - 1).min(20)).min(retry.longest);
        sqlx::query("UPDATE extension_queue SET attempts = ?, failing_since = ?, error = ?, due_at = ? WHERE id = ?")
            .bind(attempts)
            .bind(since)
            .bind(&error)
            .bind(now + ms(wait))
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(gave_up)
}

type FailedRow = (i64, String, String, i64, Option<String>, i64, i64);

/// The failed list, newest first.
pub async fn failures(db: &SqlitePool, extension: &str) -> sqlx::Result<Vec<Failed>> {
    let rows: Vec<FailedRow> = sqlx::query_as(
        "SELECT id, kind, items, attempts, error, created_at, failed_at FROM extension_queue
         WHERE extension_id = ? AND failed_at IS NOT NULL ORDER BY failed_at DESC, id DESC",
    )
    .bind(extension)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(id, kind, json, attempts, error, created_at, failed_at)| Failed {
            id,
            kind: Kind::parse(&kind),
            items: items(&json),
            attempts,
            error,
            created_at,
            failed_at,
        })
        .collect())
}

/// Takes a call off the failed list and queues it again, due now. Returns whether there was one.
pub async fn retry(db: &SqlitePool, extension: &str, id: i64, now: i64) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE extension_queue SET failed_at = NULL, failing_since = NULL, attempts = 0, error = NULL, due_at = ?
         WHERE id = ? AND extension_id = ? AND failed_at IS NOT NULL",
    )
    .bind(now)
    .bind(id)
    .bind(extension)
    .execute(db)
    .await?
    .rows_affected();

    Ok(changed > 0)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::secrets::tests::setup;

    const WINDOW: Window = Window { quiet: Duration::from_millis(1000), at_most: Duration::from_millis(1500) };

    async fn event(db: &SqlitePool, n: i64, key: Option<&str>, now: i64) {
        push(db, "a", Kind::Event, &json!(n), key.map(|k| (k, WINDOW)), now).await.unwrap();
    }

    #[tokio::test]
    async fn batches_wait_for_quiet() {
        let (db, _) = setup().await;
        event(&db, 1, Some("item:1"), 0).await;
        event(&db, 2, Some("item:1"), 100).await;
        event(&db, 3, Some("item:2"), 150).await;
        event(&db, 4, Some("item:1"), 200).await;

        assert!(next(&db, "a", 1149).await.unwrap().is_none());
        assert_eq!(next_due(&db, "a").await.unwrap(), Some(1150));

        let other = next(&db, "a", 1200).await.unwrap().unwrap();
        assert_eq!(other.items, [json!(3)]);
        done(&db, other.id).await.unwrap();
        let due = next(&db, "a", 1200).await.unwrap().unwrap();
        assert_eq!(due.items, [json!(1), json!(2), json!(4)]);
        assert_eq!(due.kind, Kind::Event);

        // Taken batches are closed, so a new one starts.
        event(&db, 5, Some("item:1"), 1300).await;
        done(&db, due.id).await.unwrap();
        assert!(next(&db, "a", 1300).await.unwrap().is_none());
        assert_eq!(next(&db, "a", 2300).await.unwrap().unwrap().items, [json!(5)]);
    }

    #[tokio::test]
    async fn full_batches_roll_over_without_extending_their_deadline() {
        let (db, _) = setup().await;
        for n in 0..MAX_BATCH_ITEMS {
            event(&db, n, Some("item:1"), 0).await;
        }
        event(&db, MAX_BATCH_ITEMS, Some("item:1"), 100).await;

        let first = next(&db, "a", 1000).await.unwrap().unwrap();
        assert_eq!(first.items, (0..MAX_BATCH_ITEMS).map(Value::from).collect::<Vec<_>>());
        done(&db, first.id).await.unwrap();
        assert_eq!(next_due(&db, "a").await.unwrap(), Some(1100));
        assert_eq!(next(&db, "a", 1100).await.unwrap().unwrap().items, [json!(MAX_BATCH_ITEMS)]);
    }

    #[tokio::test]
    async fn batches_wait_at_most_so_long() {
        let (db, _) = setup().await;
        for t in (0..1500).step_by(500) {
            event(&db, t, Some("item:1"), t).await;
        }

        assert!(next(&db, "a", 1499).await.unwrap().is_none());
        assert_eq!(next(&db, "a", 1500).await.unwrap().unwrap().items.len(), 3);
    }

    #[tokio::test]
    async fn closed_batches_take_nothing_more() {
        let (db, _) = setup().await;
        event(&db, 1, Some("item:1"), 0).await;
        // Nothing took it when its window closed, as when the extension isn't running.
        event(&db, 2, Some("item:1"), 5000).await;

        assert_eq!(next(&db, "a", 5000).await.unwrap().unwrap().items, [json!(1)]);
    }

    #[tokio::test]
    async fn others_come_in_order() {
        let (db, _) = setup().await;
        event(&db, 1, None, 10).await;
        push(&db, "b", Kind::Notification, &json!(2), None, 5).await.unwrap();
        event(&db, 3, None, 10).await;

        let first = next(&db, "a", 10).await.unwrap().unwrap();
        assert_eq!(first.items, [json!(1)]);
        // It stays until it's done, so a call that was cut short comes again.
        assert_eq!(next(&db, "a", 10).await.unwrap().unwrap().id, first.id);
        done(&db, first.id).await.unwrap();
        assert_eq!(next(&db, "a", 10).await.unwrap().unwrap().items, [json!(3)]);
        assert_eq!(next(&db, "b", 10).await.unwrap().unwrap().kind, Kind::Notification);
    }

    #[tokio::test]
    async fn failures_back_off_then_wait_on_the_failed_list() {
        let (db, _) = setup().await;
        let retry = Retry {
            first: Duration::from_millis(100),
            longest: Duration::from_millis(300),
            until: Duration::from_millis(900),
        };
        event(&db, 1, None, 0).await;
        let id = next(&db, "a", 0).await.unwrap().unwrap().id;

        let mut now = 0;
        for wait in [100, 200, 300, 300] {
            assert!(!failed(&db, id, "nope", &retry, now).await.unwrap());
            assert_eq!(next_due(&db, "a").await.unwrap(), Some(now + wait));
            now += wait;
        }

        assert!(failed(&db, id, "still nope", &retry, now).await.unwrap());
        assert!(next_due(&db, "a").await.unwrap().is_none());
        let failed = failures(&db, "a").await.unwrap();
        assert_eq!((failed[0].attempts, failed[0].error.as_deref()), (5, Some("still nope")));

        assert!(!super::retry(&db, "b", id, now).await.unwrap());
        assert!(super::retry(&db, "a", id, now).await.unwrap());
        assert!(failures(&db, "a").await.unwrap().is_empty());
        assert_eq!(next(&db, "a", now).await.unwrap().unwrap().items, [json!(1)]);
    }
}
