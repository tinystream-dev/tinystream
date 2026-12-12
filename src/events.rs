// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::{Arc, OnceLock};

use serde::Serialize;
use tokio::sync::{broadcast, mpsc};

use crate::notifications::Notification;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Event {
    ConfigChanged,
    ConfigError {
        message: String,
    },
    ScanStarted {
        library: String,
    },
    ScanFinished {
        library: String,
        items: usize,
        media: usize,
        skipped: usize,
    },
    LibraryChanged {
        library: String,
    },
    MetadataFetching {
        item_id: i64,
    },
    MetadataUpdated {
        item_id: i64,
    },
    MetadataFailed {
        item_id: i64,
    },
    DownloadsChanged,
    SeriesChanged {
        series_id: i64,
    },
    Imported {
        library: String,
        show: String,
        item_id: Option<i64>,
        episodes: Vec<(u32, u32)>,
    },
    RenamesChanged,
    RequestsChanged,
    Requested {
        request_id: i64,
    },
    RequestDecided {
        request_id: i64,
        approved: bool,
    },
    UsersChanged,
    Notified {
        user_id: i64,
        notification: Notification,
    },
    NotificationsChanged {
        user_id: i64,
    },
    ClipChanged {
        clip_id: i64,
        users: Vec<i64>,
        state: String,
        progress: Option<f32>,
    },
    TranscodeChanged {
        id: String,
        video_id: i64,
        users: Vec<i64>,
        state: String,
        progress: f32,
        error: Option<String>,
        bytes: Option<i64>,
        file: Option<String>,
    },
    QueueChanged {
        user_id: i64,
        by: Option<String>,
    },
    /// Another app started, paused, moved or stopped playing; no track means it stopped.
    PlaybackChanged {
        user_id: i64,
        client: String,
        track_id: Option<i64>,
        position: f64,
        paused: bool,
    },
    PlaylistsChanged,
    /// Someone's own appearance, or everyone's when there's no `user_id`.
    AppearanceChanged {
        user_id: Option<i64>,
    },
    /// An extension's section in someone's settings, or in everyone's when there's no `user_id`.
    #[cfg_attr(not(feature = "extensions"), allow(dead_code))]
    ExtensionViewChanged {
        extension: String,
        user_id: Option<i64>,
    },
}

#[derive(Clone)]
pub struct Events {
    tx: broadcast::Sender<Event>,
    /// Extensions hear about some events too. They keep them until they're handled, so these go
    /// through a channel that never drops any when they fall behind.
    extensions: Arc<OnceLock<mpsc::UnboundedSender<Event>>>,
}

impl Events {
    pub fn new() -> Self {
        Self { tx: broadcast::channel(256).0, extensions: Default::default() }
    }

    pub fn send(&self, event: Event) {
        if let Some(extensions) = self.extensions.get()
            && crate::extensions::hooks::heard(&event)
        {
            let _ = extensions.send(event.clone());
        }
        let _ = self.tx.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.tx.subscribe()
    }

    /// The events extensions hear about, from now on. Only the first call gets them.
    #[cfg_attr(not(feature = "extensions"), allow(dead_code))]
    pub fn forward(&self) -> Option<mpsc::UnboundedReceiver<Event>> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.extensions.set(tx).ok().map(|_| rx)
    }
}
