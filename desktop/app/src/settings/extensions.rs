// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions add to settings, drawn with the app's own controls from the views and forms
//! the server sends: sections in people's account, settings pages for admins, and channels for
//! people's notifications.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use iced_core::{Alignment, Length};
use iced_widget::{Column, Element, Row, Space, Widget as _, column, container, row};
use serde_json::{Map, Value, json};

use super::{Action, Message as SettingsMessage, requests};
use crate::api::{self, Api};
use crate::app::{Effect, Message as AppMessage};
use crate::ui::Look;
use crate::ui::controls::{banner, button, owned_input, toggle};
use crate::ui::icon::Icon;
use crate::ui::text::{self as type_, SEMIBOLD, text};

/// A form's drafts, numbers as typed, and saved values.
type Form<'a> = (&'a mut Map<String, Value>, &'a mut Typed, &'a Value);
type Typed = BTreeMap<Field, String>;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Field {
    name: String,
    library: Option<String>,
}

impl Field {
    fn named(name: impl Into<String>) -> Self {
        Self { name: name.into(), library: None }
    }
}

#[derive(Clone)]
pub enum Edit {
    Set(Value),
    /// A number as it's typed, kept so `2.` stays while it's written.
    Number(String),
}

/// Where a form's values are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// An extension's section in your settings.
    Section(String),
    /// The settings page open.
    Page,
    /// The secrets typed on the settings page; `null` clears one.
    Secrets,
    /// A notification channel's recipient form.
    Channel(String),
}

impl Target {
    fn id(&self) -> String {
        match self {
            Self::Section(extension) => format!("section:{extension}"),
            Self::Page | Self::Secrets => "page".into(),
            Self::Channel(extension) => format!("channel:{extension}"),
        }
    }
}

#[derive(Clone)]
pub enum Message {
    Loaded(u64, String, u64, Result<Arc<Value>, api::Error>),
    Edit(Target, Field, Edit),
    Press {
        extension: String,
        action: String,
        label: String,
        danger: bool,
    },
    PageLoaded(u64, String, u64, Result<Arc<Value>, api::Error>),
    Discard,
    Save,
    /// Turns a notification channel on or off.
    Channel(String, bool),
    /// Picks or leaves out a kind of notification for a channel.
    Kind(String, &'static str),
    SaveChannel(String),
}

/// The kinds of notifications a channel can get, and what to call them.
const KINDS: [(&str, &str); 8] = [
    ("AIRED", "New episodes"),
    ("READY", "Ready to watch"),
    ("REQUEST", "Requests"),
    ("REQUEST_APPROVED", "Approved requests"),
    ("REQUEST_DECLINED", "Declined requests"),
    ("INVITE", "Invites"),
    ("CLIP", "Shared clips"),
    ("CLIP_READY", "Finished clips"),
];

/// A notification channel as it's being changed.
#[derive(Default)]
struct Channel {
    open: bool,
    recipient: Map<String, Value>,
    /// Every kind when None.
    kinds: Option<Vec<String>>,
    typed: Typed,
}

impl Channel {
    fn picked(&self, kind: &str) -> bool {
        self.kinds.as_ref().is_none_or(|k| k.iter().any(|x| x == kind))
    }
}

#[derive(Default)]
struct Section {
    /// The view, with its nodes.
    view: Option<Value>,
    values: Map<String, Value>,
    typed: Typed,
    error: Option<String>,
    pending: bool,
    stale: bool,
    serial: u64,
}

/// An extension's settings page, with what's been changed on it.
#[derive(Default)]
struct Page {
    extension: String,
    data: Option<Value>,
    draft: Map<String, Value>,
    secrets: Map<String, Value>,
    typed: Typed,
    error: Option<String>,
    pending: bool,
    serial: u64,
}

impl Page {
    /// What to save: settings that differ from what's saved, emptied ones as `null`, and the
    /// secrets typed or cleared.
    fn patch(&self) -> Map<String, Value> {
        let blank = |v: Option<&Value>| match v {
            None | Some(Value::Null) => Value::Null,
            Some(Value::String(s)) if s.is_empty() => Value::Null,
            Some(v) => v.clone(),
        };
        let saved = self.data.as_ref().map(|d| &d["values"]);
        let mut patch = Map::new();
        for (name, value) in &self.draft {
            let value = blank(Some(value));
            if value != blank(saved.and_then(|s| s.get(name))) {
                patch.insert(name.clone(), value);
            }
        }
        for (name, value) in &self.secrets {
            if value != "" {
                patch.insert(name.clone(), value.clone());
            }
        }
        patch
    }
}

#[derive(Default)]
pub struct Extensions {
    sections: BTreeMap<String, Section>,
    page: Option<Page>,
    channels: BTreeMap<String, Channel>,
    /// The channels the server has on.
    saved_on: Vec<String>,
    /// The extension whose button was pressed last.
    acting: Option<String>,
    serial: u64,
    /// A passing notice for the app to show.
    pub toast: Option<String>,
    /// A path or address for the app to open.
    pub navigate: Option<String>,
}

/// What each input of a view shows to start with, by name: its value, or its field's default.
fn input_values(view: &Value) -> Map<String, Value> {
    let mut values = Map::new();
    for node in nodes(view) {
        let c = &node["component"];
        if c["__typename"] == "ViewInput" {
            let value = if c["value"].is_null() { c["field"]["default"].clone() } else { c["value"].clone() };
            values.insert(scalar(&c["field"]["name"]), value);
        }
    }
    values
}

fn nodes(view: &Value) -> &[Value] {
    view["nodes"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn scalar(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// A number as typed: empty is none, and anything that isn't a number stays as typed for the
/// server to refuse.
fn typed_number(s: &str) -> Value {
    match s.trim() {
        "" => Value::Null,
        t => t.parse::<f64>().ok().filter(|n| n.is_finite()).map_or_else(|| json!(s), |n| json!(n)),
    }
}

/// Whether the answer to something sent to the server came from an extension.
pub fn theirs(value: &Value) -> bool {
    ["extensionAction", "saveExtensionSettings", "saveNotificationChannel", "removeNotificationChannel"]
        .iter()
        .any(|key| value.get(key).is_some())
}

/// Whether the answer changed people's notification channels, which are asked for again.
pub fn channels_changed(value: &Value) -> bool {
    value.get("saveNotificationChannel").is_some() || value.get("removeNotificationChannel").is_some()
}

impl Extensions {
    /// Asks for the views of `sections` that aren't here yet or went stale.
    pub fn follow(&mut self, generation: u64, sections: &[String], api: &Api, effects: &mut Vec<Effect>) {
        self.sections.retain(|id, _| sections.contains(id));
        for id in sections {
            let section = self.sections.entry(id.clone()).or_default();
            if section.pending || (!section.stale && (section.view.is_some() || section.error.is_some())) {
                continue;
            }
            self.serial += 1;
            section.serial = self.serial;
            section.pending = true;
            section.stale = false;
            let (api, id, serial) = (api.clone(), id.clone(), self.serial);
            effects.push(Effect::Request(Box::pin(async move {
                let view = requests::request(&api, "ExtensionView", json!({"extension": id})).await;
                AppMessage::Settings(SettingsMessage::Extension(Message::Loaded(
                    generation,
                    id,
                    serial,
                    view.map(Arc::new),
                )))
            })));
        }
    }

    /// Opens `extension`'s settings page, afresh.
    pub fn open(&mut self, extension: String) {
        if self.page.as_ref().is_none_or(|p| p.extension != extension) {
            self.page = Some(Page { extension, ..Page::default() });
        }
    }

    /// The extension whose settings page is open.
    pub fn open_page(&self) -> Option<&str> {
        self.page.as_ref().map(|p| p.extension.as_str())
    }

    /// Asks for the settings page open, if it isn't here yet.
    pub fn follow_page(&mut self, generation: u64, api: &Api, effects: &mut Vec<Effect>) {
        let Some(page) = &mut self.page else { return };
        if page.pending || page.data.is_some() || page.error.is_some() {
            return;
        }
        self.serial += 1;
        page.serial = self.serial;
        page.pending = true;
        let (api, id, serial) = (api.clone(), page.extension.clone(), self.serial);
        effects.push(Effect::Request(Box::pin(async move {
            let page = requests::request(&api, "ExtensionSettings", json!({"extension": id})).await;
            AppMessage::Settings(SettingsMessage::Extension(Message::PageLoaded(
                generation,
                id,
                serial,
                page.map(Arc::new),
            )))
        })));
    }

    /// The server says `extension`'s view changed.
    pub fn stale(&mut self, extension: &str) {
        if let Some(section) = self.sections.get_mut(extension) {
            section.stale = true;
        }
    }

    /// Handles `message`, and returns what to send to the server, if anything.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        match message {
            Message::Loaded(_, id, serial, result) => {
                let section = self.sections.get_mut(&id).filter(|s| s.serial == serial)?;
                section.pending = false;
                match result {
                    Ok(data) => {
                        let view = data["extensionView"].clone();
                        section.values = input_values(&view);
                        section.typed.clear();
                        section.view = Some(view);
                        section.error = None;
                    },
                    Err(e) => section.error = Some(e.message),
                }
                None
            },
            Message::Edit(target, field, edit) => {
                let (values, typed, saved) = self.form(&target)?;
                let value = match edit {
                    Edit::Set(value) => {
                        typed.remove(&field);
                        value
                    },
                    Edit::Number(text) => {
                        let value = typed_number(&text);
                        typed.insert(field.clone(), text);
                        value
                    },
                };
                if let Some(library) = &field.library {
                    let fallback = &saved[&field.name];
                    let map = values.entry(field.name).or_insert_with(|| fallback.clone());
                    *map = with_library(map, library, value);
                } else {
                    values.insert(field.name, value);
                }
                None
            },
            Message::PageLoaded(_, id, serial, result) => {
                let page = self.page.as_mut().filter(|p| p.extension == id && p.serial == serial)?;
                page.pending = false;
                match result {
                    Ok(data) => {
                        page.data = Some(data["extensionSettings"].clone());
                        page.error = None;
                    },
                    Err(e) => page.error = Some(e.message),
                }
                None
            },
            Message::Discard => {
                let page = self.page.as_mut()?;
                page.draft.clear();
                page.secrets.clear();
                page.typed.clear();
                None
            },
            Message::Save => {
                let page = self.page.as_ref()?;
                let patch = page.patch();
                (!patch.is_empty()).then(|| {
                    Action::new("SaveExtensionSettings", json!({"extension": page.extension, "values": patch}))
                })
            },
            Message::Channel(id, on) => {
                let channel = self.channels.get_mut(&id)?;
                if !on && channel.open && self.saved_on.contains(&id) {
                    return Some(
                        Action::new("RemoveNotificationChannel", json!({"extension": id}))
                            .confirm("Stop getting notifications this way?"),
                    );
                }
                channel.open = on;
                None
            },
            Message::Kind(id, kind) => {
                let channel = self.channels.get_mut(&id)?;
                let mut picked: Vec<String> = KINDS
                    .iter()
                    .map(|(k, _)| *k)
                    .filter(|k| (*k == kind) != channel.picked(k))
                    .map(str::to_owned)
                    .collect();
                picked.sort_by_key(|k| KINDS.iter().position(|(x, _)| x == k));
                channel.kinds = (picked.len() != KINDS.len()).then_some(picked);
                None
            },
            Message::SaveChannel(id) => {
                let channel = self.channels.get(&id)?;
                let recipient: Map<String, Value> = channel
                    .recipient
                    .iter()
                    .filter(|(_, v)| !v.is_null() && **v != "")
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                Some(Action::new(
                    "SaveNotificationChannel",
                    json!({"extension": id, "recipient": recipient, "kinds": channel.kinds}),
                ))
            },
            Message::Press { extension, action, label, danger } => {
                let values = Value::Object(self.sections.get(&extension)?.values.clone());
                self.acting = Some(extension.clone());
                let pressed =
                    Action::new("ExtensionAction", json!({"extension": extension, "action": action, "values": values}));
                Some(if danger { pressed.confirm(format!("{label}?")) } else { pressed })
            },
        }
    }

    fn form(&mut self, target: &Target) -> Option<Form<'_>> {
        match target {
            Target::Section(id) => self.sections.get_mut(id).map(|s| (&mut s.values, &mut s.typed, &Value::Null)),
            Target::Page => self.page.as_mut().map(|p| {
                let saved = p.data.as_ref().map_or(&Value::Null, |data| &data["values"]);
                (&mut p.draft, &mut p.typed, saved)
            }),
            Target::Secrets => self.page.as_mut().map(|p| (&mut p.secrets, &mut p.typed, &Value::Null)),
            Target::Channel(id) => self.channels.get_mut(id).map(|c| (&mut c.recipient, &mut c.typed, &Value::Null)),
        }
    }

    /// Starts each channel's drafts over from what the server says.
    pub fn channels_loaded(&mut self, data: &Value) {
        let list = data["notificationChannels"].as_array().map(Vec::as_slice).unwrap_or_default();
        self.saved_on = list.iter().filter(|c| c["on"] == true).map(|c| scalar(&c["extension"])).collect();
        self.channels = list
            .iter()
            .map(|c| {
                let channel = Channel {
                    open: c["on"] == true,
                    recipient: c["recipient"].as_object().cloned().unwrap_or_default(),
                    kinds: c["kinds"]
                        .as_array()
                        .map(|k| k.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
                    typed: BTreeMap::new(),
                };
                (scalar(&c["extension"]), channel)
            })
            .collect();
    }

    /// Takes the answer to something extensions sent, and says whether it was theirs.
    pub fn done(&mut self, value: &Value) -> bool {
        if !theirs(value) {
            return false;
        }
        if value.get("saveNotificationChannel").is_some() {
            self.toast = Some("Saved".into());
            return true;
        }
        if value.get("removeNotificationChannel").is_some() {
            return true;
        }
        if let Some(saved) = value.get("saveExtensionSettings") {
            if let Some(page) = self.page.as_mut().filter(|p| saved["extension"] == p.extension.as_str()) {
                page.data = Some(saved.clone());
                page.draft.clear();
                page.secrets.clear();
                page.typed.clear();
            }
            self.toast = Some(format!("Saved. {} starts again with these settings.", scalar(&saved["extensionName"])));
            return true;
        }
        let reply = &value["extensionAction"];
        let acting = self.acting.take();
        match reply["kind"].as_str() {
            Some("REFRESH") => {
                if let Some(id) = acting {
                    self.stale(&id);
                }
            },
            Some("REPLACE") => {
                let view = &reply["view"];
                if let Some(section) = view["extension"].as_str().and_then(|id| self.sections.get_mut(id)) {
                    section.values = input_values(view);
                    section.typed.clear();
                    section.view = Some(view.clone());
                }
            },
            Some("NAVIGATE") => self.navigate = reply["to"].as_str().map(str::to_owned),
            Some("TOAST") => self.toast = reply["message"].as_str().map(str::to_owned),
            _ => {},
        }
        true
    }

    /// Every extension's section in your settings, in cards: one per top-level section.
    pub fn sections<'a>(
        &'a self,
        contributions: &'a [Value],
        busy: bool,
        card: impl Fn(String, Element<'a, AppMessage>) -> Element<'a, AppMessage>,
        look: &Look,
    ) -> Vec<Element<'a, AppMessage>> {
        let mut cards = Vec::new();
        for contribution in contributions {
            let id = contribution["extension"].as_str().unwrap_or_default();
            let name = scalar(&contribution["extensionName"]);
            let Some(section) = self.sections.get(id) else { continue };
            if let Some(error) = &section.error {
                cards.push(card(name, text(error.clone(), type_::SM, look.danger).boxed()));
                continue;
            }
            let Some(view) = &section.view else { continue };
            let draw = Draw { extension: id, section, busy, look: *look };
            let top: Vec<&Value> = nodes(view).iter().filter(|n| n["parent"].is_null()).collect();

            // Each top-level section gets a card of its own; other nodes next to each other share
            // one.
            let mut run = Vec::new();
            for node in top {
                if node["component"]["__typename"] == "ViewSection" {
                    if !run.is_empty() {
                        cards.push(card(name.clone(), draw.parts(view, std::mem::take(&mut run))));
                    }
                    let c = &node["component"];
                    let title = c["title"].as_str().map_or_else(|| name.clone(), str::to_owned);
                    let mut body = Column::new().spacing(12);
                    if let Some(description) = c["description"].as_str() {
                        body = body.push(text(description.to_owned(), type_::SM, look.ink_3).boxed());
                    }
                    body = body.push(draw.parts(view, children(view, node)));
                    cards.push(card(title, body.boxed()));
                } else {
                    run.push(node);
                }
            }
            if !run.is_empty() {
                cards.push(card(name.clone(), draw.parts(view, run)));
            }
        }
        cards
    }
}

impl Extensions {
    /// The settings page open, for people who manage extensions: its form, and Save.
    pub fn page<'a>(
        &'a self,
        busy: bool,
        card: impl Fn(String, Element<'a, AppMessage>) -> Element<'a, AppMessage>,
        look: &Look,
    ) -> Element<'a, AppMessage> {
        let Some(page) = &self.page else { return Space::new().boxed() };
        if let Some(error) = &page.error {
            return card("Settings".into(), text(error.clone(), type_::SM, look.danger).boxed());
        }
        let Some(data) = &page.data else { return text("Loading…", type_::SM, look.ink_3).boxed() };

        let mut body = Column::new()
            .spacing(16)
            .push(text("Saving starts it again with these settings.", type_::SM, look.ink_3).boxed());
        let fields = data["fields"].as_array().map(Vec::as_slice).unwrap_or_default();
        if fields.is_empty() {
            body = body.push(text("It has no settings.", type_::SM, look.ink_3).boxed());
        }
        for field in fields {
            let name = scalar(&field["name"]);
            if field["kind"] != "SECRET" {
                let value = page.draft.get(&name).or_else(|| data["values"].get(&name)).unwrap_or(&Value::Null);
                body = body.push(input(field, value, &page.typed, Target::Page, None, look));
                continue;
            }
            let cleared = page.secrets.get(&name).is_some_and(Value::is_null);
            let state = data["secrets"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|s| s["name"] == name.as_str())
                .and_then(|s| s["state"].as_str())
                .filter(|_| !cleared)
                .unwrap_or("NOT_SET");
            let typed = page.secrets.get(&name).filter(|v| !v.is_null()).unwrap_or(&Value::Null);
            body = body.push(input(field, typed, &page.typed, Target::Secrets, Some(state), look));
            if state != "NOT_SET" {
                let clear = send(Message::Edit(Target::Secrets, Field::named(name), Edit::Set(Value::Null)));
                let label = format!("Clear {}", scalar(&field["label"]));
                body = body.push(
                    row![
                        Space::new().width(Length::Fill).boxed(),
                        button(label, look).small().plain().on_press(clear).boxed()
                    ]
                    .boxed(),
                );
            }
        }

        let ready = !busy && !page.patch().is_empty();
        body = body.push(
            row![
                Space::new().width(Length::Fill).boxed(),
                button("Discard", look).on_press_maybe(ready.then(|| send(Message::Discard))).boxed(),
                button("Save", look).primary().on_press_maybe(ready.then(|| send(Message::Save))).boxed()
            ]
            .spacing(8)
            .boxed(),
        );
        card("Settings".into(), body.boxed())
    }
}

impl Extensions {
    /// The extensions that can deliver your notifications too, each turned on or off.
    pub fn channels<'a>(
        &'a self,
        data: &'a Value,
        busy: bool,
        card: impl Fn(String, Element<'a, AppMessage>) -> Element<'a, AppMessage>,
        look: &Look,
    ) -> Option<Element<'a, AppMessage>> {
        let list = data["notificationChannels"].as_array().filter(|l| !l.is_empty())?;
        let mut body = Column::new()
            .spacing(16)
            .push(text("Get your notifications somewhere else too, besides cobia.", type_::SM, look.ink_3).boxed());
        for c in list {
            let id = scalar(&c["extension"]);
            let Some(channel) = self.channels.get(&id) else { continue };
            let name = scalar(&c["extensionName"]);
            let on = c["on"] == true;
            let mut words = column![text(name, type_::SM, look.ink).boxed()].spacing(2).width(Length::Fill);
            if on {
                words = words.push(text("On", type_::XS, look.ink_3).boxed());
            }
            let toggled = id.clone();
            body = body.push(
                row![words.boxed(), toggle(channel.open, move |v| send(Message::Channel(toggled.clone(), v)), look)]
                    .spacing(16)
                    .align_y(Alignment::Center)
                    .boxed(),
            );
            if !channel.open {
                continue;
            }
            let mut form = Column::new().spacing(16);
            for field in c["form"].as_array().into_iter().flatten() {
                let name = scalar(&field["name"]);
                let value = channel.recipient.get(&name).unwrap_or(&Value::Null);
                form = form.push(input(field, value, &channel.typed, Target::Channel(id.clone()), None, look));
            }
            let mut kinds = Row::new().spacing(6);
            for (kind, label) in KINDS {
                kinds = kinds.push(crate::ui::controls::toggle_chip(
                    label,
                    channel.picked(kind),
                    send(Message::Kind(id.clone(), kind)),
                    look,
                ));
            }
            let ready = !busy && channel.kinds.as_ref().is_none_or(|k| !k.is_empty());
            let save = button(if on { "Save" } else { "Turn on" }, look)
                .primary()
                .on_press_maybe(ready.then(|| send(Message::SaveChannel(id.clone()))));
            form = form
                .push(
                    column![text("What it gets", type_::SM, look.ink).boxed(), kinds.wrap().boxed()].spacing(6).boxed(),
                )
                .push(row![Space::new().width(Length::Fill).boxed(), save.boxed()].boxed());
            body = body.push(container(form).padding(iced_core::Padding { left: 16.0, ..Default::default() }).boxed());
        }
        Some(card("Notification channels".into(), body.boxed()))
    }
}

/// The nodes `node` holds, in order.
fn children<'a>(view: &'a Value, node: &Value) -> Vec<&'a Value> {
    nodes(view).iter().filter(|n| n["parent"] == node["id"]).collect()
}

struct Draw<'a> {
    extension: &'a str,
    section: &'a Section,
    busy: bool,
    look: Look,
}

impl<'a> Draw<'a> {
    /// Nodes one under another, with buttons next to each other gathered in a row at the end.
    fn parts(&self, view: &'a Value, nodes: Vec<&'a Value>) -> Element<'a, AppMessage> {
        let mut out = Column::new().spacing(16);
        let mut buttons: Vec<Element<'a, AppMessage>> = Vec::new();
        for node in nodes {
            if node["component"]["__typename"] == "ViewButton" {
                buttons.push(self.node(view, node));
                continue;
            }
            if !buttons.is_empty() {
                out = out.push(self.buttons(std::mem::take(&mut buttons)));
            }
            out = out.push(self.node(view, node));
        }
        if !buttons.is_empty() {
            out = out.push(self.buttons(buttons));
        }
        out.boxed()
    }

    fn buttons(&self, buttons: Vec<Element<'a, AppMessage>>) -> Element<'a, AppMessage> {
        let mut line = Row::new().spacing(8).push(Space::new().width(Length::Fill).boxed());
        for b in buttons {
            line = line.push(b);
        }
        line.boxed()
    }

    fn node(&self, view: &'a Value, node: &'a Value) -> Element<'a, AppMessage> {
        let look = &self.look;
        let c = &node["component"];
        match c["__typename"].as_str().unwrap_or_default() {
            "ViewSection" => {
                let mut body = Column::new().spacing(6);
                if let Some(title) = c["title"].as_str() {
                    body = body.push(text(title.to_owned(), type_::SM, look.ink).font(SEMIBOLD).boxed());
                }
                if let Some(description) = c["description"].as_str() {
                    body = body.push(text(description.to_owned(), type_::SM, look.ink_3).boxed());
                }
                body.push(self.parts(view, children(view, node))).boxed()
            },
            "ViewList" => {
                let mut list = Column::new().spacing(12);
                for row in children(view, node) {
                    list = list.push(self.node(view, row));
                }
                list.boxed()
            },
            "ViewRow" => {
                let mut label = column![text(scalar(&c["label"]), type_::SM, look.ink)].spacing(2).width(Length::Fill);
                if let Some(detail) = c["detail"].as_str() {
                    label = label.push(text(detail.to_owned(), type_::XS, look.ink_3).boxed());
                }
                let mut line = row![label].spacing(8).align_y(Alignment::Center);
                for held in children(view, node) {
                    line = line.push(self.node(view, held));
                }
                line.boxed()
            },
            "ViewText" => text(scalar(&c["text"]), type_::SM, look.ink_2).boxed(),
            "ViewNotice" => {
                let (glyph, tone) = match c["level"].as_str() {
                    Some("SUCCESS") => (Icon::CircleCheck, look.ok),
                    Some("WARNING") => (Icon::TriangleAlert, look.warn),
                    Some("ERROR") => (Icon::CircleAlert, look.danger),
                    _ => (Icon::Info, look.info),
                };
                banner(glyph, tone, text(scalar(&c["text"]), type_::SM, look.ink), None, look)
            },
            "ViewButton" => {
                let label = scalar(&c["label"]);
                let mut b = button(label.clone(), look).small();
                match c["style"].as_str() {
                    Some("PRIMARY") => b = b.primary(),
                    Some("DANGER") => b = b.danger(),
                    _ => {},
                }
                let press = Message::Press {
                    extension: self.extension.to_owned(),
                    action: scalar(&c["action"]),
                    label,
                    danger: c["style"] == "DANGER",
                };
                b.on_press_maybe((!self.busy).then(|| AppMessage::Settings(SettingsMessage::Extension(press)))).boxed()
            },
            "ViewInput" => {
                let name = scalar(&c["field"]["name"]);
                let value = self.section.values.get(&name).unwrap_or(&Value::Null);
                let target = Target::Section(self.extension.to_owned());
                input(&c["field"], value, &self.section.typed, target, None, look)
            },
            _ => Space::new().boxed(),
        }
    }
}

fn send(message: Message) -> AppMessage {
    AppMessage::Settings(SettingsMessage::Extension(message))
}

/// A form field an extension describes, with the control its kind needs. `secret` is whether a
/// secret field is set, as the server says it.
fn input<'a>(
    field: &'a Value,
    value: &'a Value,
    typed: &Typed,
    target: Target,
    secret: Option<&str>,
    look: &Look,
) -> Element<'a, AppMessage> {
    let name = scalar(&field["name"]);
    let label = scalar(&field["label"]);
    let help = field["help"].as_str();
    let kind = field["kind"].as_str().unwrap_or_default();

    if kind == "TOGGLE" {
        let mut words = column![text(label, type_::SM, look.ink)].spacing(2).width(Length::Fill);
        if let Some(help) = help {
            words = words.push(text(help.to_owned(), type_::XS, look.ink_3).boxed());
        }
        let key = Field::named(name);
        return row![
            words,
            toggle(
                value.as_bool().unwrap_or(false),
                move |on| send(Message::Edit(target.clone(), key.clone(), Edit::Set(json!(on)))),
                look
            )
        ]
        .spacing(16)
        .align_y(Alignment::Center)
        .boxed();
    }

    let control: Element<'a, AppMessage> = if kind == "LIBRARY_MAP" {
        library_map(field, value, typed, target, &name, look)
    } else {
        let id = format!("ext:{}:{name}", target.id());
        let placeholder = match kind {
            "SECRET" => match secret {
                Some("SET") => "Set; type to replace it".to_owned(),
                Some("NEEDS_ENTERING") => "Needs entering again".to_owned(),
                _ => "Not set".to_owned(),
            },
            "URL" if field["default"].is_null() => "https://".to_owned(),
            _ => scalar(&field["default"]),
        };
        control(field, field["required"] == true, value, typed, id, placeholder, target, Field::named(name), look)
    };

    let mut line = column![text(label, type_::SM, look.ink), control].spacing(6);
    if let Some(help) = help {
        line = line.push(text(help.to_owned(), type_::XS, look.ink_3).boxed());
    }
    line.boxed()
}

#[allow(clippy::too_many_arguments)]
fn control<'a>(
    field: &'a Value,
    required: bool,
    value: &'a Value,
    typed: &Typed,
    id: String,
    placeholder: String,
    target: Target,
    key: Field,
    look: &Look,
) -> Element<'a, AppMessage> {
    let kind = field["kind"].as_str().unwrap_or_default();
    let raw = typed.get(&key);
    let edit = move |edit| send(Message::Edit(target.clone(), key.clone(), edit));
    match kind {
        "TOGGLE" => toggle(value.as_bool().unwrap_or(false), move |on| edit(Edit::Set(json!(on))), look),
        "SELECT" => {
            let options = select_options(&field["choices"], required);
            let chosen = options.iter().find(|c| c["value"] == *value).cloned();
            crate::ui::select::select(
                chosen,
                options,
                |c| scalar(&c["label"]),
                move |c| edit(Edit::Set(c["value"].clone())),
                look,
            )
        },
        "NUMBER" => {
            let shown = raw.cloned().unwrap_or_else(|| scalar(value));
            owned_input(id, shown, move |s| edit(Edit::Number(s)), look).placeholder(placeholder).boxed()
        },
        _ => {
            let entered =
                owned_input(id, scalar(value), move |s| edit(Edit::Set(json!(s))), look).placeholder(placeholder);
            if kind == "SECRET" { entered.secure().boxed() } else { entered.boxed() }
        },
    }
}

fn select_options(choices: &Value, required: bool) -> Cow<'_, [Value]> {
    let choices = choices.as_array().map(Vec::as_slice).unwrap_or_default();
    if required {
        Cow::Borrowed(choices)
    } else {
        Cow::Owned(std::iter::once(json!({"label": "None", "value": null})).chain(choices.iter().cloned()).collect())
    }
}

/// A row per library, each with the control a library's value needs.
fn library_map<'a>(
    field: &'a Value,
    value: &'a Value,
    typed: &Typed,
    target: Target,
    name: &str,
    look: &Look,
) -> Element<'a, AppMessage> {
    let libraries = field["libraries"].as_array().map(Vec::as_slice).unwrap_or_default();
    if libraries.is_empty() {
        return text("No libraries yet.", type_::SM, look.ink_3).boxed();
    }
    let each = &field["each"];
    let mut rows = Column::new().spacing(8);
    for library in libraries {
        let library = scalar(library);
        let current = value.get(&library).unwrap_or(&Value::Null);
        let kind = each["kind"].as_str().unwrap_or_default();
        let id = format!("ext:{}:{name}:{library}", target.id());
        let key = Field { name: name.to_owned(), library: Some(library.clone()) };
        let control = control(each, false, current, typed, id, String::new(), target.clone(), key, look);
        rows = rows.push(
            row![
                text(library, type_::SM, look.ink_2).width(Length::Fill),
                container(control).width(if kind == "TOGGLE" { Length::Shrink } else { Length::Fixed(280.0) })
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }
    rows.boxed()
}

/// `map` with `library`'s value set to `value`, or left out when it's empty.
fn with_library(map: &Value, library: &str, value: Value) -> Value {
    let mut map = map.as_object().cloned().unwrap_or_default();
    if value.is_null() || value == "" {
        map.remove(library);
    } else {
        map.insert(library.to_owned(), value);
    }
    if map.is_empty() { Value::Null } else { Value::Object(map) }
}

#[cfg(test)]
mod tests_support {
    use super::*;

    pub fn field(name: &str, kind: &str, default: Value) -> Value {
        let choices = if kind == "SELECT" {
            json!([{"value": "a", "label": "A"}, {"value": "b", "label": "B"}])
        } else {
            json!([])
        };
        let each =
            if kind == "LIBRARY_MAP" { json!({"kind": "TOGGLE", "range": null, "choices": []}) } else { Value::Null };
        json!({"name": name, "label": name, "help": null, "kind": kind, "range": null, "choices": choices, "each": each,
            "libraries": ["Shows", "Movies"], "default": default, "required": false})
    }

    pub fn view(extension: &str, user: i64) -> Value {
        json!({"extension": extension, "extensionName": "Probe", "nodes": [
            {"id": 0, "parent": null, "component": {"__typename": "ViewSection", "title": "Probe", "description": null}},
            {"id": 1, "parent": 0, "component": {"__typename": "ViewRow", "label": "user", "detail": user.to_string()}},
            {"id": 2, "parent": 0, "component": {"__typename": "ViewButton", "label": "Unlink", "action": "unlink", "style": "DANGER"}},
            {"id": 3, "parent": 0, "component": {"__typename": "ViewInput", "value": null, "field": {
                "name": "dms", "label": "DMs", "help": null, "kind": "TOGGLE", "range": null, "choices": [],
                "each": null, "libraries": [], "default": true, "required": false}}},
        ]})
    }

    pub fn loaded(extensions: &mut Extensions, id: &str, data: Value) {
        extensions.sections.entry(id.into()).or_default().serial = 7;
        extensions.update(Message::Loaded(0, id.into(), 7, Ok(Arc::new(json!({"extensionView": data})))));
    }
}

#[cfg(test)]
mod tests {
    use super::tests_support::*;
    use super::*;

    #[test]
    fn buttons_send_the_inputs_and_dangerous_ones_ask_first() {
        let mut e = Extensions::default();
        loaded(&mut e, "dev.example.probe", view("dev.example.probe", 1));
        assert_eq!(e.sections["dev.example.probe"].values["dms"], true);

        e.update(Message::Edit(
            Target::Section("dev.example.probe".into()),
            Field::named("dms"),
            Edit::Set(json!(false)),
        ));
        let press = Message::Press {
            extension: "dev.example.probe".into(),
            action: "unlink".into(),
            label: "Unlink".into(),
            danger: true,
        };
        let action = e.update(press).unwrap();
        assert_eq!(action.operation, "ExtensionAction");
        assert_eq!(
            action.variables,
            json!({"extension": "dev.example.probe", "action": "unlink", "values": {"dms": false}})
        );
        assert_eq!(action.confirm.as_deref(), Some("Unlink?"));
    }

    #[test]
    fn replies_change_the_view_or_go_to_the_app() {
        let mut e = Extensions::default();
        loaded(&mut e, "dev.example.probe", view("dev.example.probe", 1));

        e.acting = Some("dev.example.probe".into());
        assert!(e.done(&json!({"extensionAction": {"kind": "REFRESH", "view": null, "to": null, "message": null}})));
        assert!(e.sections["dev.example.probe"].stale);

        let replaced = json!({"extensionAction": {"kind": "REPLACE", "view": view("dev.example.probe", 2)}});
        assert!(e.done(&replaced));
        let shown = e.sections["dev.example.probe"].view.as_ref().unwrap();
        assert_eq!(shown["nodes"][1]["component"]["detail"], "2");

        e.done(&json!({"extensionAction": {"kind": "TOAST", "message": "hi 1"}}));
        assert_eq!(e.toast.take().as_deref(), Some("hi 1"));
        e.done(&json!({"extensionAction": {"kind": "NAVIGATE", "to": "/requests"}}));
        assert_eq!(e.navigate.take().as_deref(), Some("/requests"));

        assert!(!e.done(&json!({"updateSettings": {"raw": ""}})));
    }

    #[test]
    fn settings_pages_save_only_what_changed_and_secrets_typed() {
        let mut e = Extensions::default();
        e.open("dev.example.probe".into());
        let page = e.page.as_mut().unwrap();
        page.data = Some(json!({"extension": "dev.example.probe", "values": {"run": "nothing", "count": 3}}));

        e.update(Message::Edit(Target::Page, Field::named("run"), Edit::Set(json!("nothing"))));
        e.update(Message::Edit(Target::Page, Field::named("count"), Edit::Number("".into())));
        e.update(Message::Edit(Target::Secrets, Field::named("token"), Edit::Set(json!("hunter2"))));
        e.update(Message::Edit(Target::Secrets, Field::named("other"), Edit::Set(json!(""))));
        e.update(Message::Edit(Target::Secrets, Field::named("old"), Edit::Set(Value::Null)));

        let action = e.update(Message::Save).unwrap();
        assert_eq!(
            action.variables,
            json!({"extension": "dev.example.probe", "values": {"count": null, "token": "hunter2", "old": null}})
        );

        e.update(Message::Discard);
        assert!(e.update(Message::Save).is_none());
    }

    #[test]
    fn library_numbers_keep_the_text_for_each_row() {
        let mut e = Extensions::default();
        e.open("dev.example.probe".into());
        e.page.as_mut().unwrap().data = Some(json!({"values": {"limits": {"Shows": 1, "Movies": 3}}}));
        let shows = Field { name: "limits".into(), library: Some("Shows".into()) };
        let movies = Field { name: "limits".into(), library: Some("Movies".into()) };

        e.update(Message::Edit(Target::Page, shows.clone(), Edit::Number("2.".into())));
        e.update(Message::Edit(Target::Page, movies.clone(), Edit::Number("4.0".into())));
        let page = e.page.as_ref().unwrap();
        assert_eq!(page.typed[&shows], "2.");
        assert_eq!(page.typed[&movies], "4.0");

        e.update(Message::Edit(Target::Page, shows, Edit::Number("2.5".into())));
        let action = e.update(Message::Save).unwrap();
        assert_eq!(action.variables["values"], json!({"limits": {"Shows": 2.5, "Movies": 4.0}}));

        e.update(Message::Discard);
        assert!(e.page.as_ref().unwrap().typed.is_empty());
    }

    #[test]
    fn optional_selects_can_be_cleared() {
        let mut e = Extensions::default();
        e.open("dev.example.probe".into());
        e.page.as_mut().unwrap().data = Some(json!({"values": {"mode": "a", "modes": {"Shows": "a", "Movies": "b"}}}));
        let field = field("mode", "SELECT", Value::Null);
        let options = select_options(&field["choices"], false);
        assert_eq!(options[0], json!({"label": "None", "value": null}));
        assert_eq!(&options[1..], select_options(&field["choices"], true).as_ref());

        let clear = Edit::Set(options[0]["value"].clone());
        e.update(Message::Edit(Target::Page, Field::named("mode"), clear.clone()));
        let shows = Field { name: "modes".into(), library: Some("Shows".into()) };
        e.update(Message::Edit(Target::Page, shows, clear.clone()));
        let action = e.update(Message::Save).unwrap();
        assert_eq!(action.variables["values"], json!({"mode": null, "modes": {"Movies": "b"}}));

        let movies = Field { name: "modes".into(), library: Some("Movies".into()) };
        e.update(Message::Edit(Target::Page, movies, clear));
        let action = e.update(Message::Save).unwrap();
        assert_eq!(action.variables["values"], json!({"mode": null, "modes": null}));
    }

    #[test]
    fn channels_get_every_kind_until_some_are_left_out() {
        let mut e = Extensions::default();
        e.channels_loaded(&json!({"notificationChannels": [
            {"extension": "dev.example.ntfy", "on": false, "recipient": {}, "kinds": null, "form": []},
        ]}));
        let id = || "dev.example.ntfy".to_string();

        e.update(Message::Kind(id(), "CLIP"));
        assert_eq!(e.channels[&id()].kinds.as_ref().unwrap().len(), KINDS.len() - 1);
        e.update(Message::Kind(id(), "CLIP"));
        assert!(e.channels[&id()].kinds.is_none());

        e.update(Message::Edit(Target::Channel(id()), Field::named("topic"), Edit::Set(json!("news"))));
        let action = e.update(Message::SaveChannel(id())).unwrap();
        assert_eq!(
            action.variables,
            json!({"extension": "dev.example.ntfy", "recipient": {"topic": "news"}, "kinds": null})
        );
    }
}

#[cfg(all(test, debug_assertions))]
mod render_tests {
    use iced_core::Size;

    use super::tests_support::*;
    use super::*;
    use crate::settings::{Entry, Tab};

    #[test]
    #[ignore = "requires Vulkan; renders extensions' sections, channels and a settings page"]
    fn extensions_render() {
        let output = std::env::var_os("COBIA_TEST_ARTIFACT_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("cobia-settings-qa"));
        std::fs::create_dir_all(&output).unwrap();
        let mut app = crate::app::App::new(crate::route::Route::Settings, crate::window_state::WindowState::default());
        crate::browsing::preview::prepare(&mut app, "home", crate::ui::Style::Layered, false, Some(true));
        app.history = crate::route::History::new(crate::route::Route::Settings);
        app.session.online = true;

        let contributions = json!({"extensionContributions": {
            "settingsPages": [{"extension": "dev.example.probe", "extensionName": "Probe"}],
            "userSections": [{"extension": "dev.example.probe", "extensionName": "Probe"}],
        }});
        let channels = json!({"notificationChannels": [{"extension": "dev.example.probe", "extensionName": "Probe",
            "on": true, "recipient": {"topic": "news"}, "kinds": ["AIRED", "CLIP"], "form": [field("topic", "TEXT", json!(null))]}]});
        let s = &mut app.settings;
        s.cache.insert("ExtensionContributions", Entry { value: Some(Arc::new(contributions)), ..Entry::default() });
        s.cache.insert("NotificationChannels", Entry { value: Some(Arc::new(channels.clone())), ..Entry::default() });
        s.extensions.channels_loaded(&channels);
        loaded(&mut s.extensions, "dev.example.probe", view("dev.example.probe", 1));

        let size = Size::new(1360, 1700);
        crate::snapshot::snapshot(&mut app, size, 1.0, None, &output.join("extensions-account.png"), &[]).unwrap();

        app.settings.tab = Tab::Extension;
        app.settings.manage.show(json!({"id": "dev.example.probe", "name": "Probe", "version": "1.0.0", "authors": [],
            "status": "RUNNING", "enabled": true, "signing": {"author": null, "maintainers": []}, "capabilities": [],
            "hasSettings": true, "logs": [], "failedCalls": []}));
        app.settings.extensions.open("dev.example.probe".into());
        app.settings.extensions.page.as_mut().unwrap().data = Some(json!({
            "extension": "dev.example.probe", "extensionName": "Probe",
            "fields": [field("run", "TEXT", json!(null)), field("token", "SECRET", json!(null)), field("count", "NUMBER", json!(1)),
                field("mode", "SELECT", json!(null)), field("per-library", "LIBRARY_MAP", json!(null))],
            "values": {"count": 3, "per-library": {"Shows": true}},
            "secrets": [{"name": "token", "state": "SET"}],
        }));
        crate::snapshot::snapshot(&mut app, Size::new(1360, 1000), 1.0, None, &output.join("extensions-page.png"), &[])
            .unwrap();
    }
}
