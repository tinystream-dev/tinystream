// SPDX-License-Identifier: AGPL-3.0-or-later

use serde::Serialize;
use sqlx::SqlitePool;

use crate::auth::permissions::{self, Overrides, Permissions};
use crate::db::now;
use crate::events::Event;
use crate::state::AppState;

const KEEP: i64 = 200;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: i64,
    pub kind: String,
    pub priority: bool,
    pub title: String,
    pub body: Option<String>,
    pub image: Option<String>,
    pub link: Option<String>,
    pub actor: Option<Actor>,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub read_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Actor {
    pub id: i64,
    pub username: String,
    pub avatar: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct New {
    pub kind: &'static str,
    pub priority: bool,
    pub title: String,
    pub body: Option<String>,
    pub image: Option<String>,
    pub link: Option<String>,
    pub actor_id: Option<i64>,
    pub expires_at: Option<i64>,
    pub replace: bool,
}

type Row = (
    i64,
    String,
    bool,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<i64>,
    i64,
    Option<i64>,
    Option<i64>,
);

const SELECT: &str =
    "SELECT n.id, n.kind, n.priority, n.title, n.body, n.image, n.link, n.actor_id, u.username, a.updated_at,
        n.created_at, n.expires_at, n.read_at
    FROM notifications n LEFT JOIN users u ON u.id = n.actor_id LEFT JOIN avatars a ON a.user_id = n.actor_id";

fn from_row(
    (
        id,
        kind,
        priority,
        title,
        body,
        image,
        link,
        actor_id,
        actor_name,
        actor_avatar,
        created_at,
        expires_at,
        read_at,
    ): Row,
) -> Notification {
    let actor = actor_id.zip(actor_name).map(|(id, username)| Actor { id, username, avatar: actor_avatar });
    Notification { id, kind, priority, title, body, image, link, actor, created_at, expires_at, read_at }
}

pub async fn list(db: &SqlitePool, user_id: i64, limit: i64) -> sqlx::Result<(Vec<Notification>, i64)> {
    let mut tx = db.begin().await?;
    let rows: Vec<Row> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} WHERE n.user_id = ? ORDER BY n.id DESC LIMIT ?")))
            .bind(user_id)
            .bind(limit)
            .fetch_all(&mut *tx)
            .await?;

    let unread: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM (SELECT read_at FROM notifications WHERE user_id = ? ORDER BY id DESC LIMIT ?)
         WHERE read_at IS NULL",
    )
    .bind(user_id)
    .bind(KEEP)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((rows.into_iter().map(from_row).collect(), unread))
}

pub async fn send(state: &AppState, users: &[i64], n: New) {
    for &user_id in users {
        if let Err(e) = send_one(state, user_id, &n).await {
            tracing::warn!("can't save a notification: {e}");
        }
    }
}

async fn send_one(state: &AppState, user_id: i64, n: &New) -> sqlx::Result<()> {
    let notification = save(&state.db, user_id, n).await?;
    state.events.send(Event::Notified { user_id, notification });
    Ok(())
}

async fn save(db: &sqlx::SqlitePool, user_id: i64, n: &New) -> sqlx::Result<Notification> {
    let mut tx = db.begin().await?;
    let t = now();

    if n.replace && n.link.is_some() {
        sqlx::query("DELETE FROM notifications WHERE user_id = ? AND kind = ? AND link = ? AND read_at IS NULL")
            .bind(user_id)
            .bind(n.kind)
            .bind(&n.link)
            .execute(&mut *tx)
            .await?;
    }

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO notifications (user_id, kind, priority, title, body, image, link, actor_id, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(user_id)
    .bind(n.kind)
    .bind(n.priority)
    .bind(&n.title)
    .bind(&n.body)
    .bind(&n.image)
    .bind(&n.link)
    .bind(n.actor_id)
    .bind(t)
    .bind(n.expires_at)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM notifications WHERE user_id = ? AND id NOT IN (SELECT id FROM notifications WHERE user_id = ? ORDER BY id DESC LIMIT ?)")
        .bind(user_id)
        .bind(user_id)
        .bind(KEEP)
        .execute(&mut *tx)
        .await?;

    let row: Row =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} WHERE n.id = ?"))).bind(id).fetch_one(&mut *tx).await?;

    tx.commit().await?;
    Ok(from_row(row))
}

pub async fn withdraw(state: &AppState, link: &str) {
    let users: Vec<i64> =
        sqlx::query_scalar("DELETE FROM notifications WHERE link = ? AND read_at IS NULL RETURNING user_id")
            .bind(link)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();

    let mut users = users;
    users.dedup();

    for user_id in users {
        state.events.send(Event::NotificationsChanged { user_id });
    }
}

#[cfg_attr(not(feature = "torrent"), allow(dead_code))]
pub async fn everyone_who(state: &AppState, keep: impl Fn(&Permissions) -> bool) -> Vec<i64> {
    let Ok(defaults) = permissions::defaults(state).await else {
        return Vec::new();
    };

    let rows: Vec<(i64, bool, String)> =
        sqlx::query_as("SELECT id, is_admin, permissions FROM users").fetch_all(&state.db).await.unwrap_or_default();

    rows.into_iter()
        .filter(|(_, admin, overrides)| keep(&permissions::effective(*admin, &Overrides::parse(overrides), &defaults)))
        .map(|(id, ..)| id)
        .collect()
}

#[cfg_attr(not(feature = "torrent"), allow(dead_code))]
pub async fn who_can_see(state: &AppState, library: &str) -> Vec<i64> {
    everyone_who(state, |p| p.can_see(library)).await
}

#[cfg_attr(not(feature = "torrent"), allow(dead_code))]
pub fn episodes_label(episodes: &[(u32, u32)]) -> String {
    let mut eps = episodes.to_vec();
    eps.sort();
    eps.dedup();

    match eps.as_slice() {
        [] => String::new(),
        [(s, e)] => format!("S{s:02}E{e:02}"),
        [(s, first), .., (s2, last)] if s == s2 && (last - first) as usize == eps.len() - 1 => {
            format!("S{s:02}E{first:02}–E{last:02}")
        },
        _ => format!("{} episodes", eps.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn concurrent_invites_replace_only_unread_matches_and_roll_back_on_failure() {
        let path = std::env::temp_dir().join(format!("invites-{}.db", uuid::Uuid::new_v4()));
        let db = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new().filename(&path).create_if_missing(true),
        )
        .await
        .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, handle, username, password_hash, created_at) VALUES (1, 'a', 'a', '', 0);
                       INSERT INTO notifications (user_id, kind, title, link, created_at, read_at) VALUES
                       (1, 'invite', 'read', '/room', 0, 1), (1, 'invite', 'other', '/other', 0, NULL);",
        )
        .execute(&db)
        .await
        .unwrap();
        let invite = New {
            kind: "invite",
            link: Some("/room".into()),
            replace: true,
            title: "first".into(),
            ..Default::default()
        };
        let other = New { title: "second".into(), ..invite.clone() };
        let (a, b) = tokio::join!(save(&db, 1, &invite), save(&db, 1, &other));
        a.unwrap();
        b.unwrap();
        let rows =
            || sqlx::query_as::<_, (i64, String)>("SELECT id,title FROM notifications ORDER BY id").fetch_all(&db);
        let before = rows().await.unwrap();
        assert_eq!(before.len(), 3);
        assert_eq!(before[0].1, "read");
        assert_eq!(before[1].1, "other");
        assert!(save(&db, 1, &New { actor_id: Some(999), ..invite }).await.is_err());
        assert_eq!(rows().await.unwrap(), before);
        db.close().await;
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn labels_episodes() {
        assert_eq!(episodes_label(&[(1, 3)]), "S01E03");
        assert_eq!(episodes_label(&[(1, 4), (1, 3), (1, 5)]), "S01E03–E05");
        assert_eq!(episodes_label(&[(1, 3), (1, 7)]), "2 episodes");
        assert_eq!(episodes_label(&[(1, 12), (2, 1)]), "2 episodes");
    }

    #[tokio::test]
    async fn unread_count_matches_retention_during_an_arrival() {
        use sqlx::sqlite::SqlitePoolOptions;

        use super::{KEEP, list};

        let db = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, handle, username, password_hash, created_at) VALUES (1, 'user', 'User', '', 0)",
        )
        .execute(&db)
        .await
        .unwrap();

        for oldest_read_at in [Some(1), None] {
            sqlx::query("DELETE FROM notifications").execute(&db).await.unwrap();
            sqlx::query(
                "WITH RECURSIVE seq(id) AS (SELECT 1 UNION ALL SELECT id + 1 FROM seq WHERE id < ?)
                 INSERT INTO notifications (id, user_id, kind, title, created_at, read_at)
                 SELECT id, 1, 'ready', 'Old', 1, CASE WHEN id = 1 THEN ? ELSE 1 END FROM seq",
            )
            .bind(KEEP)
            .bind(oldest_read_at)
            .execute(&db)
            .await
            .unwrap();

            let arrival: i64 = sqlx::query_scalar(
                "INSERT INTO notifications (user_id, kind, title, created_at) VALUES (1, 'ready', 'New', 1)
                 RETURNING id",
            )
            .fetch_one(&db)
            .await
            .unwrap();
            let (items, unread_before_prune) = list(&db, 1, KEEP).await.unwrap();

            sqlx::query("DELETE FROM notifications WHERE id = 1").execute(&db).await.unwrap();
            let (_, unread_after_prune) = list(&db, 1, KEEP).await.unwrap();

            assert_eq!(items.len() as i64, KEEP);
            assert_eq!(items.first().unwrap().id, arrival);
            assert_eq!(items.last().unwrap().id, 2);
            assert_eq!(unread_after_prune, 1);
            assert_eq!(unread_before_prune, unread_after_prune);
        }
    }
}
