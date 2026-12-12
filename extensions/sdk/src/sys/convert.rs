// SPDX-License-Identifier: MPL-2.0

use tinystream_ext_protocol::{mirror_enum, mirror_record};

use super::bindings::event_hook::exports::tinystream::ext::event_hook as hook;
use super::bindings::notifier::exports::tinystream::ext::notifier;
use super::bindings::tinystream::ext::{self as wit, ui};
use crate::accounts::Identity;
use crate::events::{Episode, Event, Imported, Request, ScanFinished, ScanStarted};
use crate::form::{Choice, Each, Field, Kind, Range};
use crate::library::{Item, ItemKind, LibraryInfo, LibraryKind, Provider};
use crate::metadata::Title;
use crate::notifier::NotificationKind;
use crate::user_settings::Action;
use crate::users::{Invite, NewRequest, RequestState, Requested, User};
use crate::view::{Level, Node, Style};
use crate::websocket::Message;
use crate::{HostError, Library, http, log};

mirror_enum!(wit::types::Error => HostError { Denied(m), NotFound(m), Refused(m), Failed(m) });
mirror_enum!(log::Level => wit::log::Level { Debug, Info, Warn, Error });
mirror_enum!(wit::library::Provider => Provider { Anilist, Tmdb });
mirror_enum!(wit::library::ItemKind => ItemKind { Show, Movie });
mirror_enum!(wit::library::LibraryKind => LibraryKind { Video, Music, Books });
mirror_enum!(wit::users::RequestState => RequestState { Pending, Approved, Declined });
mirror_enum!(notifier::NotificationKind => NotificationKind {
    Aired, Ready, Invite, Request, RequestApproved, RequestDeclined, Clip, ClipReady, Other,
});
mirror_enum!(Level => ui::NoticeLevel { Info, Success, Warning, Error });
mirror_enum!(Style => ui::ButtonStyle { Normal, Primary, Danger });
mirror_enum!(Message => wit::websocket::Message { Text(text), Binary(bytes) });
mirror_enum!(wit::websocket::Message => Message { Text(text), Binary(bytes) });
mirror_enum!(hook::Event => Event {
    Imported(i), ScanStarted(s), ScanFinished(s), RequestCreated(r), RequestApproved(r), RequestDeclined(r),
});

mirror_record!(http::Request => wit::http::Request { method, url, headers, body });
mirror_record!(wit::http::Response => http::Response { status, headers, body });
mirror_record!(NewRequest => wit::users::NewRequest { library, title_id, name, year, poster, overview, note });
mirror_record!(wit::users::Request => Requested { id, state });
mirror_record!(wit::users::Invite => Invite { id, url, expires_at });
mirror_record!(Identity => wit::accounts::Identity { id, name });
mirror_record!(wit::accounts::Identity => Identity { id, name });
mirror_record!(wit::library::Title => Title { provider, id, name, year, overview, poster });
mirror_record!(Range => wit::forms::NumberRange { min, max, integer });
mirror_record!(Choice => wit::forms::Choice { value, label });
mirror_record!(hook::Episode => Episode { season, number });
mirror_record!(hook::ScanStarted => ScanStarted { library });
mirror_record!(hook::ScanFinished => ScanFinished { library, titles, videos, skipped });

impl From<hook::Imported> for Imported {
    fn from(i: hook::Imported) -> Self {
        Self {
            library: i.library.into(),
            show: i.show,
            item: i.item,
            episodes: i.episodes.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<hook::Request> for Request {
    fn from(r: hook::Request) -> Self {
        Self {
            id: r.id,
            user: User::from_id(r.user),
            library: r.library.map(Library::new),
            title_id: r.title_id,
            name: r.name,
            year: r.year,
            poster: r.poster,
            note: r.note,
        }
    }
}

impl From<wit::library::LibraryInfo> for LibraryInfo {
    fn from(l: wit::library::LibraryInfo) -> Self {
        Self { name: l.name.into(), kind: l.kind.into(), provider: l.provider.map(Into::into) }
    }
}

impl From<wit::library::Item> for Item {
    fn from(item: wit::library::Item) -> Self {
        Self {
            id: item.id,
            library: item.library.into(),
            kind: item.kind.into(),
            title: item.title,
            year: item.year,
            overview: item.overview,
            poster: item.poster,
            provider: item.provider.map(Into::into),
            provider_id: item.provider_id,
        }
    }
}

fn choices(choices: Vec<Choice>) -> Vec<wit::forms::Choice> {
    choices.into_iter().map(Into::into).collect()
}

impl From<Field> for wit::forms::Field {
    fn from(field: Field) -> Self {
        use wit::forms::{FieldKind, LibraryValue};

        let kind = match field.kind {
            Kind::Text => FieldKind::Text,
            Kind::Number(r) => FieldKind::Number(r.into()),
            Kind::Toggle => FieldKind::Toggle,
            Kind::Url => FieldKind::Url,
            Kind::Select(c) => FieldKind::Select(choices(c)),
            Kind::Secret => FieldKind::Secret,
            Kind::LibraryMap(each) => FieldKind::LibraryMap(match each {
                Each::Text => LibraryValue::Text,
                Each::Number(r) => LibraryValue::Number(r.into()),
                Each::Toggle => LibraryValue::Toggle,
                Each::Select(c) => LibraryValue::Select(choices(c)),
            }),
        };

        wit::forms::Field {
            name: field.name,
            label: field.label,
            help: field.help,
            kind,
            default: field.default.map(|v| v.to_string()),
            required: field.required,
        }
    }
}

impl<A: Action> From<&Node<A>> for ui::Component {
    fn from(node: &Node<A>) -> Self {
        match node {
            Node::Section(s) => {
                ui::Component::Section(ui::Section { title: s.title.clone(), description: s.description.clone() })
            },
            Node::List(_) => ui::Component::List,
            Node::Row(r) => ui::Component::Row(ui::Row { label: r.label.clone(), detail: r.detail.clone() }),
            Node::Text(t) => ui::Component::Text(t.clone()),
            Node::Notice(n) => ui::Component::Notice(ui::Notice { level: n.level.into(), text: n.text.clone() }),
            Node::Button(b) => ui::Component::Button(ui::Button {
                label: b.label.clone(),
                action: b.action.encode(),
                style: b.style.into(),
            }),
            Node::Input(i) => ui::Component::Input(ui::Input {
                field: i.field.clone().into(),
                value: i.value.as_ref().map(|v| v.to_string()),
            }),
        }
    }
}
