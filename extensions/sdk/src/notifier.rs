// SPDX-License-Identifier: MPL-2.0

use crate::{Extension, Result, Settings, User};

/// A channel for people's notifications, next to tinystream's own inbox. Each person turns it on
/// in their notification settings, fills in its [`Recipient`](Notifier::Recipient) form, and picks
/// what it gets. Mark the impl with [`#[export]`](crate::export).
///
/// An error sends the notification again later, waiting longer each time. Once it's failed for 24
/// hours, it goes on the failed list on the extension's admin page.
#[allow(async_fn_in_trait)]
pub trait Notifier: Extension + crate::__private::ExportedNotifier {
    /// What each person fills in to get notifications this way, like an ntfy topic, from
    /// [`#[derive(Settings)]`](derive@crate::Settings). It can't have secret fields.
    type Recipient: Settings;

    async fn send(&self, to: Self::Recipient, notification: Notification) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Who it's for.
    pub user: User,
    pub kind: NotificationKind,
    pub title: String,
    pub body: Option<String>,
    /// A picture's URL.
    pub image: Option<String>,
    /// Where it leads: an absolute URL when tinystream knows its address, a path otherwise.
    pub link: Option<String>,
    pub priority: bool,
    /// Unix seconds.
    pub created_at: i64,
}

impl Notification {
    /// A notification for `user` with only a title, as tests send.
    pub fn new(user: User, title: impl Into<String>) -> Self {
        let now = crate::timers::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Self {
            user,
            kind: NotificationKind::Other,
            title: title.into(),
            body: None,
            image: None,
            link: None,
            priority: false,
            created_at: now.as_secs() as i64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    /// A new episode aired.
    Aired,
    /// Something is ready to watch.
    Ready,
    Invite,
    /// Someone asked for a show or movie.
    Request,
    RequestApproved,
    RequestDeclined,
    /// Someone shared a clip.
    Clip,
    ClipReady,
    Other,
}
