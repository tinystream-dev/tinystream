// SPDX-License-Identifier: AGPL-3.0-or-later

//! The server events extensions can hook into.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::SqlitePool;
use tinystream_ext_protocol::manifest::{BatchBy, EventKind};

use crate::events::Event;

/// An event as it waits in an extension's queue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "kebab-case")]
pub enum Hooked {
    Imported { library: String, show: String, item: Option<i64>, episodes: Vec<(u32, u32)> },
    ScanStarted { library: String },
    ScanFinished { library: String, titles: u64, videos: u64, skipped: u64 },
    RequestCreated(Request),
    RequestApproved(Request),
    RequestDeclined(Request),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Request {
    pub id: i64,
    pub user: i64,
    pub library: Option<String>,
    pub title_id: String,
    pub name: String,
    pub year: Option<i32>,
    pub poster: Option<String>,
    pub note: Option<String>,
}

impl Hooked {
    /// What extensions hook into for `event`, if they can.
    pub async fn of(db: &SqlitePool, event: &Event) -> sqlx::Result<Option<Self>> {
        Ok(match event {
            Event::Imported { library, show, item_id, episodes } => Some(Hooked::Imported {
                library: library.clone(),
                show: show.clone(),
                item: *item_id,
                episodes: episodes.clone(),
            }),
            Event::ScanStarted { library } => Some(Hooked::ScanStarted { library: library.clone() }),
            Event::ScanFinished { library, items, media, skipped } => Some(Hooked::ScanFinished {
                library: library.clone(),
                titles: *items as u64,
                videos: *media as u64,
                skipped: *skipped as u64,
            }),
            Event::Requested { request_id } => request(db, *request_id).await?.map(Hooked::RequestCreated),
            Event::RequestDecided { request_id, approved: true } => {
                request(db, *request_id).await?.map(Hooked::RequestApproved)
            },
            Event::RequestDecided { request_id, approved: false } => {
                request(db, *request_id).await?.map(Hooked::RequestDeclined)
            },
            _ => None,
        })
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Hooked::Imported { .. } => EventKind::Imported,
            Hooked::ScanStarted { .. } => EventKind::ScanStarted,
            Hooked::ScanFinished { .. } => EventKind::ScanFinished,
            Hooked::RequestCreated(_) => EventKind::RequestCreated,
            Hooked::RequestApproved(_) => EventKind::RequestApproved,
            Hooked::RequestDeclined(_) => EventKind::RequestDeclined,
        }
        .as_str()
    }

    /// The batch `self` joins when its kind is batched by `field`.
    pub fn batch(&self, by: BatchBy) -> String {
        let field = by.as_str();
        let value = serde_json::to_value(self).ok().and_then(|v| v.get(field).cloned()).unwrap_or(Value::Null);
        format!("{}:{field}={value}", self.kind())
    }
}

async fn request(db: &SqlitePool, id: i64) -> sqlx::Result<Option<Request>> {
    type Row = (i64, Option<String>, String, String, Option<i64>, Option<String>, Option<String>);

    let row: Option<Row> =
        sqlx::query_as("SELECT user_id, library, provider_id, title, year, poster, note FROM requests WHERE id = ?")
            .bind(id)
            .fetch_optional(db)
            .await?;

    Ok(row.map(|(user, library, title_id, name, year, poster, note)| Request {
        id,
        user,
        library,
        title_id,
        name,
        year: year.and_then(|y| i32::try_from(y).ok()),
        poster,
        note,
    }))
}

/// Whether extensions hear about `event`: the ones they can hook into, and notifications for their
/// channels.
pub fn heard(event: &Event) -> bool {
    matches!(
        event,
        Event::Imported { .. }
            | Event::ScanStarted { .. }
            | Event::ScanFinished { .. }
            | Event::Requested { .. }
            | Event::RequestDecided { .. }
            | Event::Notified { .. }
    )
}
