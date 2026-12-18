// SPDX-License-Identifier: AGPL-3.0-or-later

use async_graphql::{Context, Enum, Object, SimpleObject};
use sqlx::SqlitePool;

use super::schema::Ctx;
use crate::auth::{self, User};
use crate::db::now;
use crate::error::{ApiError, ApiResult};
use crate::events::Event;
use crate::notifications::{self, Notification};

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    Aired,

    Ready,

    Invite,

    Request,
    RequestApproved,
    RequestDeclined,

    Clip,

    ClipReady,
    Other,
}

impl NotificationKind {
    pub(super) fn parse(s: &str) -> Self {
        match s {
            "aired" => Self::Aired,
            "ready" => Self::Ready,
            "invite" => Self::Invite,
            "request" => Self::Request,
            "requestApproved" => Self::RequestApproved,
            "requestDeclined" => Self::RequestDeclined,
            "clip" => Self::Clip,
            "clipReady" => Self::ClipReady,
            _ => Self::Other,
        }
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Aired => "aired",
            Self::Ready => "ready",
            Self::Invite => "invite",
            Self::Request => "request",
            Self::RequestApproved => "requestApproved",
            Self::RequestDeclined => "requestDeclined",
            Self::Clip => "clip",
            Self::ClipReady => "clipReady",
            Self::Other => "other",
        }
    }
}

#[Object]
impl Notification {
    async fn id(&self) -> i64 {
        self.id
    }

    async fn kind(&self) -> NotificationKind {
        NotificationKind::parse(&self.kind)
    }

    async fn priority(&self) -> bool {
        self.priority
    }

    async fn title(&self) -> &str {
        &self.title
    }

    async fn body(&self) -> Option<&str> {
        self.body.as_deref()
    }

    async fn image(&self) -> Option<&str> {
        self.image.as_deref()
    }

    async fn link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    async fn actor(&self, ctx: &Context<'_>) -> ApiResult<Option<User>> {
        match &self.actor {
            Some(a) => auth::load_user(ctx.state(), a.id).await,
            None => Ok(None),
        }
    }

    async fn created_at(&self) -> i64 {
        self.created_at
    }

    async fn expires_at(&self) -> Option<i64> {
        self.expires_at
    }

    async fn read_at(&self) -> Option<i64> {
        self.read_at
    }
}

#[derive(SimpleObject)]
pub struct Inbox {
    items: Vec<Notification>,
    unread: i64,
}

async fn inbox(ctx: &Context<'_>, limit: i64) -> ApiResult<Inbox> {
    let (items, unread) = notifications::list(ctx.state(), ctx.user()?.id, limit).await?;
    Ok(Inbox { items, unread })
}

#[derive(Default)]
pub struct NotificationQuery;

#[Object]
impl NotificationQuery {
    async fn notifications(&self, ctx: &Context<'_>, #[graphql(default = 60)] limit: i64) -> ApiResult<Inbox> {
        inbox(ctx, limit.clamp(1, 200)).await
    }
}

#[derive(Default)]
pub struct NotificationMutation;

#[Object]
impl NotificationMutation {
    async fn mark_notifications_read(&self, ctx: &Context<'_>, ids: Option<Vec<i64>>) -> ApiResult<Inbox> {
        let (state, user) = (ctx.state(), ctx.user()?);

        match ids {
            Some(ids) => {
                for id in ids {
                    sqlx::query(
                        "UPDATE notifications SET read_at = ? WHERE id = ? AND user_id = ? AND read_at IS NULL",
                    )
                    .bind(now())
                    .bind(id)
                    .bind(user.id)
                    .execute(&state.db)
                    .await?;
                }
            },
            None => {
                sqlx::query("UPDATE notifications SET read_at = ? WHERE user_id = ? AND read_at IS NULL")
                    .bind(now())
                    .bind(user.id)
                    .execute(&state.db)
                    .await?;
            },
        }

        state.events.send(Event::NotificationsChanged { user_id: user.id });
        inbox(ctx, 60).await
    }

    async fn delete_notifications(
        &self,
        ctx: &Context<'_>,
        id: Option<i64>,
        through_id: Option<i64>,
    ) -> ApiResult<Inbox> {
        let (state, user) = (ctx.state(), ctx.user()?);
        delete(&state.db, user.id, id, through_id).await?;
        state.events.send(Event::NotificationsChanged { user_id: user.id });
        inbox(ctx, 60).await
    }
}

async fn delete(db: &SqlitePool, user_id: i64, id: Option<i64>, through_id: Option<i64>) -> ApiResult<()> {
    match (id, through_id) {
        (Some(id), None) => {
            sqlx::query("DELETE FROM notifications WHERE id = ? AND user_id = ?")
                .bind(id)
                .bind(user_id)
                .execute(db)
                .await?;
        },
        (None, Some(through_id)) => {
            sqlx::query("DELETE FROM notifications WHERE user_id = ? AND id <= ?")
                .bind(user_id)
                .bind(through_id)
                .execute(db)
                .await?;
        },
        (None, None) => {
            sqlx::query("DELETE FROM notifications WHERE user_id = ?").bind(user_id).execute(db).await?;
        },
        (Some(_), Some(_)) => return Err(ApiError::bad_request("Specify either id or throughId")),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqlitePoolOptions;

    use super::*;

    #[tokio::test]
    async fn clear_through_keeps_notifications_delivered_after_the_cutoff() {
        let db = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, handle, username, password_hash, created_at)
                 VALUES (1, 'user', 'User', '', 0), (2, 'other', 'Other', '', 0);
             INSERT INTO notifications (id, user_id, kind, title, created_at, read_at)
                 VALUES (1, 1, 'ready', 'Old', 1, 1), (2, 2, 'ready', 'Other', 1, NULL), (3, 1, 'ready', 'Oldest visible', 1, 1);",
        )
        .execute(&db)
        .await
        .unwrap();

        let cutoff: i64 =
            sqlx::query_scalar("SELECT MAX(id) FROM notifications WHERE user_id = 1").fetch_one(&db).await.unwrap();
        sqlx::query("INSERT INTO notifications (user_id, kind, title, created_at) VALUES (1, 'ready', 'New', 1)")
            .execute(&db)
            .await
            .unwrap();

        delete(&db, 1, None, Some(cutoff)).await.unwrap();
        delete(&db, 1, None, Some(cutoff)).await.unwrap();

        let remaining: Vec<(i64, i64, Option<i64>)> =
            sqlx::query_as("SELECT id, user_id, read_at FROM notifications ORDER BY id").fetch_all(&db).await.unwrap();
        assert_eq!(remaining, [(2, 2, None), (cutoff + 1, 1, None)]);
    }
}
