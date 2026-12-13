// SPDX-License-Identifier: AGPL-3.0-or-later

//! Between the server's types and the ones in the WIT package.

use super::bindings::exports::tinystream::ext::{event_hook, notifier};
use super::bindings::tinystream::ext::{forms as wit, ui};
use crate::extensions::channels::Queued;
use crate::extensions::forms::{Choice, Field, Kind, PerLibrary, Range};
use crate::extensions::hooks::{self, Hooked};
use crate::extensions::ui::{ButtonStyle, Component, Node, NoticeLevel, Reply, validate_navigate_target};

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
            Some(json) => {
                Some(serde_json::from_str(&json).map_err(|_| format!("its form's default for {} isn't JSON", f.name))?)
            },
            None => None,
        };

        Ok(Self { name: f.name, label: f.label, help: f.help, kind: f.kind.into(), default, required: f.required })
    }
}

impl TryFrom<ui::Component> for Component {
    type Error = String;

    fn try_from(c: ui::Component) -> Result<Self, String> {
        Ok(match c {
            ui::Component::Section(s) => Component::Section { title: s.title, description: s.description },
            ui::Component::List => Component::List,
            ui::Component::Row(r) => Component::Row { label: r.label, detail: r.detail },
            ui::Component::Text(text) => Component::Text(text),
            ui::Component::Notice(n) => Component::Notice {
                level: match n.level {
                    ui::NoticeLevel::Info => NoticeLevel::Info,
                    ui::NoticeLevel::Success => NoticeLevel::Success,
                    ui::NoticeLevel::Warning => NoticeLevel::Warning,
                    ui::NoticeLevel::Error => NoticeLevel::Error,
                },
                text: n.text,
            },
            ui::Component::Button(b) => Component::Button {
                label: b.label,
                action: b.action,
                style: match b.style {
                    ui::ButtonStyle::Normal => ButtonStyle::Normal,
                    ui::ButtonStyle::Primary => ButtonStyle::Primary,
                    ui::ButtonStyle::Danger => ButtonStyle::Danger,
                },
            },
            ui::Component::Input(input) => {
                let field = Field::try_from(input.field)?;
                let value = match input.value {
                    Some(json) => Some(
                        serde_json::from_str(&json)
                            .map_err(|_| format!("its view's input {} has a value that isn't JSON", field.name))?,
                    ),
                    None => None,
                };
                Component::Input { field, value }
            },
        })
    }
}

pub fn view(nodes: ui::View) -> Result<Vec<Node>, String> {
    nodes.into_iter().map(|n| Ok(Node { parent: n.parent, component: n.component.try_into()? })).collect()
}

impl TryFrom<ui::Reply> for Reply {
    type Error = String;

    fn try_from(reply: ui::Reply) -> Result<Self, String> {
        Ok(match reply {
            ui::Reply::Refresh => Reply::Refresh,
            ui::Reply::Replace(nodes) => Reply::Replace(view(nodes)?),
            ui::Reply::Navigate(to) => {
                validate_navigate_target(&to)?;
                Reply::Navigate(to)
            },
            ui::Reply::Toast(text) => Reply::Toast(text),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigate_reply_validates_target() {
        assert_eq!(Reply::try_from(ui::Reply::Navigate("/requests".into())), Ok(Reply::Navigate("/requests".into())));
        assert_eq!(
            Reply::try_from(ui::Reply::Navigate("https://example.com/auth".into())),
            Ok(Reply::Navigate("https://example.com/auth".into())),
        );
        assert!(Reply::try_from(ui::Reply::Navigate("javascript:alert(1)".into())).is_err());
        assert!(Reply::try_from(ui::Reply::Navigate("data:text/html,hi".into())).is_err());
        assert!(Reply::try_from(ui::Reply::Navigate("//evil.example".into())).is_err());
        assert!(Reply::try_from(ui::Reply::Navigate("/\\evil.example".into())).is_err());
    }
}
