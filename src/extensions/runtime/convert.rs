// SPDX-License-Identifier: AGPL-3.0-or-later

//! Between the server's types and the ones in the WIT package.

use super::bindings::exports::tinystream::ext::{event_hook, notifier};
use super::bindings::tinystream::ext::forms as wit;
use crate::extensions::channels::Queued;
use crate::extensions::forms::{Choice, Field, Kind, PerLibrary, Range};
use crate::extensions::hooks::{self, Hooked};

impl From<hooks::Request> for event_hook::Request {
    fn from(r: hooks::Request) -> Self {
        Self {
            id: r.id,
            user: r.user,
            library: r.library,
            title_id: r.title_id,
            name: r.name,
            year: r.year,
            poster: r.poster,
            note: r.note,
        }
    }
}

impl From<Hooked> for event_hook::Event {
    fn from(hooked: Hooked) -> Self {
        match hooked {
            Hooked::Imported { library, show, item, episodes } => Self::Imported(event_hook::Imported {
                library,
                show,
                item,
                episodes: episodes.into_iter().map(|(season, number)| event_hook::Episode { season, number }).collect(),
            }),
            Hooked::ScanStarted { library } => Self::ScanStarted(event_hook::ScanStarted { library }),
            Hooked::ScanFinished { library, titles, videos, skipped } => {
                Self::ScanFinished(event_hook::ScanFinished { library, titles, videos, skipped })
            },
            Hooked::RequestCreated(r) => Self::RequestCreated(r.into()),
            Hooked::RequestApproved(r) => Self::RequestApproved(r.into()),
            Hooked::RequestDeclined(r) => Self::RequestDeclined(r.into()),
        }
    }
}

impl From<Queued> for notifier::Notification {
    fn from(n: Queued) -> Self {
        use notifier::NotificationKind as Kind;

        Self {
            kind: match n.kind.as_str() {
                "aired" => Kind::Aired,
                "ready" => Kind::Ready,
                "invite" => Kind::Invite,
                "request" => Kind::Request,
                "requestApproved" => Kind::RequestApproved,
                "requestDeclined" => Kind::RequestDeclined,
                "clip" => Kind::Clip,
                "clipReady" => Kind::ClipReady,
                _ => Kind::Other,
            },
            title: n.title,
            body: n.body,
            image: n.image,
            link: n.link,
            priority: n.priority,
            created_at: n.created_at,
        }
    }
}

fn choices(choices: Vec<wit::Choice>) -> Vec<Choice> {
    choices.into_iter().map(|c| Choice { value: c.value, label: c.label }).collect()
}

impl From<wit::NumberRange> for Range {
    fn from(r: wit::NumberRange) -> Self {
        Self { min: r.min, max: r.max, integer: r.integer }
    }
}

impl From<wit::FieldKind> for Kind {
    fn from(kind: wit::FieldKind) -> Self {
        match kind {
            wit::FieldKind::Text => Kind::Text,
            wit::FieldKind::Number(range) => Kind::Number(range.into()),
            wit::FieldKind::Toggle => Kind::Toggle,
            wit::FieldKind::Url => Kind::Url,
            wit::FieldKind::Select(c) => Kind::Select(choices(c)),
            wit::FieldKind::Secret => Kind::Secret,
            wit::FieldKind::LibraryMap(each) => Kind::LibraryMap(match each {
                wit::LibraryValue::Text => PerLibrary::Text,
                wit::LibraryValue::Number(range) => PerLibrary::Number(range.into()),
                wit::LibraryValue::Toggle => PerLibrary::Toggle,
                wit::LibraryValue::Select(c) => PerLibrary::Select(choices(c)),
            }),
        }
    }
}

impl TryFrom<wit::Field> for Field {
    type Error = String;

    fn try_from(f: wit::Field) -> Result<Self, String> {
        let default = match f.default {
            Some(json) => Some(
                serde_json::from_str(&json).map_err(|_| format!("its form's default for {} isn't JSON", f.name))?,
            ),
            None => None,
        };

        Ok(Self { name: f.name, label: f.label, help: f.help, kind: f.kind.into(), default, required: f.required })
    }
}
