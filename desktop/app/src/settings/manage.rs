// SPDX-License-Identifier: AGPL-3.0-or-later

//! Installing, updating and removing extensions, for people who manage them: the installed
//! list, the install and update flow, and each extension's own card, failed calls and log.

use std::sync::Arc;

use iced_core::{Alignment, Length};
use iced_widget::{Column, Element, Row, Space, Widget as _, column, row};
use serde_json::{Value, json};

use super::{Action, Message as SettingsMessage, Operation, requests};
use crate::api::{self, Api};
use crate::app::{Effect, Message as AppMessage};
use crate::ui::Look;
use crate::ui::controls::{Tone, badge, banner, button, checkbox, or, owned_input, toggle};
use crate::ui::icon::{Icon, icon};
use crate::ui::squircle::squircle;
use crate::ui::text::{self as type_, SEMIBOLD, text};

#[derive(Clone)]
pub enum Message {
    Loaded(u64, String, u64, Result<Arc<Value>, api::Error>),
    /// Opens the install flow, to update the extension named when there's one.
    StartInstall(Option<String>),
    CancelInstall,
    Url(String),
    /// Downloads the link typed and shows who signed it and what it asks for.
    Check,
    /// Picks a `.wasm` and does the same.
    Choose,
    Trust(bool),
    Install,
    /// Back from what installing would do to choosing what to install.
    Back,
    Enable(bool),
    Retry(i64),
    Unpin,
    /// The key typed to pin, or `None` to stop pinning one.
    Key(Option<String>),
    Pin,
    Uninstall {
        remove_data: bool,
    },
    RemoveData(String),
}

/// Where to go after something was done.
pub enum Go {
    List,
    Page(String),
}

#[derive(Default)]
struct Install {
    /// The extension it updates, if it's an update.
    updating: Option<String>,
    url: String,
    /// What installing would do, once the server looked at it.
    package: Option<Value>,
    trust: bool,
}

/// The installed extension open: its details, failed calls and log.
#[derive(Default)]
struct Info {
    extension: String,
    data: Option<Value>,
    error: Option<String>,
    pending: bool,
    stale: bool,
    serial: u64,
}

#[derive(Default)]
pub struct Manage {
    info: Option<Info>,
    install: Option<Install>,
    /// The author key being typed to pin.
    key: Option<String>,
    serial: u64,
    /// A passing notice for the app to show.
    pub toast: Option<String>,
    /// Whether the installed extensions changed, so they're asked for again.
    pub changed: bool,
    pub go: Option<Go>,
}

/// Whether the answer to something sent to the server came from managing extensions.
pub fn ours(value: &Value) -> bool {
    [
        "inspectExtension",
        "installExtension",
        "uninstallExtension",
        "removeExtensionData",
        "setExtensionEnabled",
        "retryExtensionCall",
        "pinExtensionKey",
        "unpinExtensionKey",
    ]
    .iter()
    .any(|key| value.get(key).is_some())
}

fn scalar(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().map(scalar).collect()
}

/// What an extension is doing, in a word or two, and whether that's a problem.
fn status(status: &str) -> (&'static str, Tone) {
    match status {
        "STARTING" => ("Starting", Tone::Quiet),
        "RUNNING" => ("Running", Tone::Ok),
        "FAILED" => ("Couldn’t start", Tone::Danger),
        "CRASHED" => ("Crashed", Tone::Danger),
        "NEEDS_APPROVAL" => ("Waiting for approval", Tone::Danger),
        "BROKEN" => ("Can’t be loaded", Tone::Danger),
        "DISABLED" => ("Off", Tone::Quiet),
        _ => ("Not running", Tone::Quiet),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Trust {
    Reviewed,
    Author,
    None,
}

/// "A", "A and B", "A, B and C".
fn names(list: &[String]) -> String {
    match list {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Who vouches for an extension: maintainers who reviewed it, its author, or nobody.
fn signed_by(signing: &Value) -> (String, Trust) {
    let maintainers = strings(&signing["maintainers"]);
    if !maintainers.is_empty() {
        (format!("Reviewed by {}", names(&maintainers)), Trust::Reviewed)
    } else if signing["author"].is_string() {
        ("Signed by its author".into(), Trust::Author)
    } else {
        ("Unsigned".into(), Trust::None)
    }
}

/// A key short enough to compare by eye.
fn short_key(key: &str) -> String {
    let k = key.trim_end_matches('=');
    let chars: Vec<char> = k.chars().collect();
    if chars.len() > 16 {
        format!("{}…{}", chars[..8].iter().collect::<String>(), chars[chars.len() - 6..].iter().collect::<String>())
    } else {
        k.into()
    }
}

fn trust_icon<'a>(trust: Trust, size: f32, look: &Look) -> Element<'a, AppMessage> {
    match trust {
        Trust::Reviewed => icon(Icon::ShieldCheck, size).color(look.ok).boxed(),
        Trust::Author => icon(Icon::KeyRound, size).color(look.ink_3).boxed(),
        Trust::None => icon(Icon::ShieldAlert, size).color(look.warn).boxed(),
    }
}

fn send(message: Message) -> AppMessage {
    AppMessage::Settings(SettingsMessage::Manage(message))
}

impl Manage {
    /// Opens `extension`'s card, afresh.
    pub fn open(&mut self, extension: &str) {
        if self.info.as_ref().is_none_or(|i| i.extension != extension) {
            self.info = Some(Info { extension: extension.into(), ..Info::default() });
            self.install = None;
            self.key = None;
        }
    }

    /// Asks for the details of the extension open, if they aren't here yet or went stale.
    pub fn follow(&mut self, generation: u64, api: &Api, effects: &mut Vec<Effect>) {
        let Some(info) = &mut self.info else { return };
        if info.pending || (!info.stale && (info.data.is_some() || info.error.is_some())) {
            return;
        }
        self.serial += 1;
        info.serial = self.serial;
        info.pending = true;
        info.stale = false;
        let (api, id, serial) = (api.clone(), info.extension.clone(), self.serial);
        effects.push(Effect::Request(Box::pin(async move {
            let data = requests::request(&api, Operation::InstalledExtension, json!({"extension": id})).await;
            AppMessage::Settings(SettingsMessage::Manage(Message::Loaded(generation, id, serial, data.map(Arc::new))))
        })));
    }

    fn refresh(&mut self) {
        if let Some(info) = &mut self.info {
            info.stale = true;
        }
    }

    /// Handles `message`, and returns what to send to the server, if anything.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        let open = || self.info.as_ref().map(|i| i.extension.clone());
        match message {
            Message::Loaded(_, id, serial, result) => {
                let info = self.info.as_mut().filter(|i| i.extension == id && i.serial == serial)?;
                info.pending = false;
                match result {
                    Ok(data) => {
                        info.data = Some(data["installedExtension"].clone());
                        info.error = None;
                    },
                    Err(e) => info.error = Some(e.message),
                }
                None
            },
            Message::StartInstall(updating) => {
                self.install = Some(Install { updating, ..Install::default() });
                None
            },
            Message::CancelInstall => {
                self.install = None;
                None
            },
            Message::Url(url) => {
                self.install.as_mut()?.url = url;
                None
            },
            Message::Check => {
                let url = self.install.as_ref()?.url.trim().to_owned();
                (!url.is_empty()).then(|| Action::new(Operation::InspectExtension, json!({"url": url, "file": null})))
            },
            Message::Choose => Some(Action::new(Operation::InspectExtensionFile, json!({}))),
            Message::Trust(trust) => {
                self.install.as_mut()?.trust = trust;
                None
            },
            Message::Install => {
                let install = self.install.as_ref()?;
                let package = install.package.as_ref()?;
                if package["keyChanged"] == true && !install.trust {
                    return None;
                }
                Some(Action::new(
                    Operation::InstallExtension,
                    json!({"token": package["token"], "trustNewKey": install.trust}),
                ))
            },
            Message::Back => {
                self.install.as_mut()?.package = None;
                None
            },
            Message::Enable(enabled) => {
                Some(Action::new(Operation::SetExtensionEnabled, json!({"extension": open()?, "enabled": enabled})))
            },
            Message::Retry(call) => {
                Some(Action::new(Operation::RetryExtensionCall, json!({"extension": open()?, "call": call})))
            },
            Message::Unpin => Some(
                Action::new(Operation::UnpinExtensionKey, json!({"extension": open()?}))
                    .confirm("Unpin its key? The next update is installed whoever signed it, and pins its own key."),
            ),
            Message::Key(key) => {
                self.key = key;
                None
            },
            Message::Pin => {
                let key = self.key.as_ref()?.trim().to_owned();
                (!key.is_empty())
                    .then(|| Action::new(Operation::PinExtensionKey, json!({"extension": open(), "key": key})))
            },
            Message::Uninstall { remove_data } => {
                let info = self.info.as_ref()?;
                let name = info.data.as_ref().map_or_else(|| info.extension.clone(), |d| scalar(&d["name"]));
                let confirm = if remove_data {
                    format!(
                        "Uninstall {name} and remove its data? Its settings, secrets, store, linked accounts and \
                         people’s notification channels are deleted. This can’t be undone."
                    )
                } else {
                    format!(
                        "Uninstall {name}? Its settings, store and linked accounts stay, so installing it again brings \
                         them back."
                    )
                };
                Some(
                    Action::new(
                        Operation::UninstallExtension,
                        json!({"extension": info.extension, "removeData": remove_data}),
                    )
                    .confirm(confirm),
                )
            },
            Message::RemoveData(id) => {
                Some(Action::new(Operation::RemoveExtensionData, json!({"extension": id})).confirm(format!(
                    "Remove {id}’s data? Its settings, secrets, store, linked accounts and people’s notification \
                     channels are deleted. This can’t be undone."
                )))
            },
        }
    }

    /// Takes the answer to something sent to the server, and says whether it was ours.
    pub fn done(&mut self, value: &Value) -> bool {
        if !ours(value) {
            return false;
        }
        if let Some(package) = value.get("inspectExtension") {
            // Null when nothing was chosen.
            if let Some(install) = self.install.as_mut().filter(|_| !package.is_null()) {
                install.package = Some(package.clone());
                install.trust = false;
            }
        } else if let Some(installed) = value.get("installExtension") {
            self.toast = Some(format!("{} {} is installed", scalar(&installed["name"]), scalar(&installed["version"])));
            self.install = None;
            self.refresh();
            self.changed = true;
            self.go = Some(Go::Page(scalar(&installed["id"])));
        } else if value.get("uninstallExtension").is_some() {
            self.toast = Some("Uninstalled".into());
            self.info = None;
            self.changed = true;
            self.go = Some(Go::List);
        } else if value.get("removeExtensionData").is_some() {
            self.changed = true;
        } else if value.get("retryExtensionCall").is_some() {
            self.toast = Some("Trying it again".into());
            self.refresh();
        } else {
            self.key = None;
            self.refresh();
            self.changed = true;
        }
        true
    }

    /// The details of the extension open, if they're here.
    fn data(&self) -> Option<&Value> {
        self.info.as_ref()?.data.as_ref()
    }

    /// Whether the extension open has a settings page.
    pub fn has_settings(&self) -> bool {
        self.data().is_some_and(|d| d["hasSettings"] == true)
    }
}

impl Manage {
    /// The installed extensions and the data uninstalled ones kept, or the install flow.
    pub fn list<'a>(
        &'a self,
        data: Option<&'a Value>,
        busy: bool,
        card: impl Fn(String, Element<'a, AppMessage>) -> Element<'a, AppMessage>,
        look: &Look,
    ) -> Element<'a, AppMessage> {
        let mut cards = Column::new().spacing(20);
        if let Some(install) = self.install.as_ref().filter(|i| i.updating.is_none()) {
            cards = cards.push(self.install_card(install, busy, &card, look));
        }
        let Some(data) = data else { return cards.push(text("Loading…", type_::SM, look.ink_3).boxed()).boxed() };

        let install = button("Install", look)
            .primary()
            .on_press_maybe((self.install.is_none() && !busy).then(|| send(Message::StartInstall(None))));
        let mut body = Column::new().spacing(12).push(
            row![
                text(
                    "Extensions add to tinystream, like a Discord bot or another place to get notifications. Each one \
                     only gets what you allow when you install it.",
                    type_::SM,
                    look.ink_3
                )
                .width(Length::Fill),
                install.boxed()
            ]
            .spacing(16)
            .align_y(Alignment::Center)
            .boxed(),
        );
        let installed = data["installedExtensions"].as_array().map(Vec::as_slice).unwrap_or_default();
        if installed.is_empty() {
            body = body.push(text("No extensions yet.", type_::SM, look.ink_3).boxed());
        }
        for e in installed {
            let (signer, trust) = signed_by(&e["signing"]);
            let (label, tone) = status(e["status"].as_str().unwrap_or_default());
            let line = row![
                trust_icon(trust, 18.0, look),
                column![
                    text(scalar(&e["name"]), type_::SM, look.ink).font(SEMIBOLD),
                    text(format!("{} · {signer}", scalar(&e["version"])), type_::XS, look.ink_3)
                ]
                .spacing(2)
                .width(Length::Fill),
                badge(label, tone, look),
                icon(Icon::ChevronRight, 16.0).color(look.ink_3)
            ]
            .spacing(12)
            .align_y(Alignment::Center);
            body = body.push(
                button("", look)
                    .plain()
                    .content(line)
                    .fill()
                    .on_press_maybe(
                        (!busy).then(|| AppMessage::Settings(SettingsMessage::OpenExtension(scalar(&e["id"])))),
                    )
                    .boxed(),
            );
        }
        cards = cards.push(card("Extensions".into(), body.boxed()));

        let kept = strings(&data["keptExtensionData"]);
        if !kept.is_empty() {
            let mut body = Column::new().spacing(12).push(text(
                "Uninstalled extensions keep their settings, store and linked accounts, so installing one again brings \
                 them back.",
                type_::SM,
                look.ink_3,
            ).boxed());
            for id in kept {
                let remove = button("Remove data", look)
                    .variant(crate::ui::controls::Variant::Danger)
                    .small()
                    .on_press_maybe((!busy).then(|| send(Message::RemoveData(id.clone()))));
                body = body.push(
                    row![text(id, type_::S13, look.ink).width(Length::Fill), remove.boxed()]
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .boxed(),
                );
            }
            cards = cards.push(card("Kept data".into(), body.boxed()));
        }
        cards.boxed()
    }

    fn install_card<'a>(
        &'a self,
        install: &'a Install,
        busy: bool,
        card: &impl Fn(String, Element<'a, AppMessage>) -> Element<'a, AppMessage>,
        look: &Look,
    ) -> Element<'a, AppMessage> {
        let updating = install.updating.as_ref().map(|id| {
            self.data().filter(|d| d["id"] == id.as_str()).map_or_else(|| id.clone(), |d| scalar(&d["name"]))
        });
        let Some(package) = &install.package else {
            let title =
                updating.as_ref().map_or_else(|| "Install an extension".into(), |name| format!("Update {name}"));
            let check = button("Check link", look)
                .primary()
                .on_press_maybe((!busy && !install.url.trim().is_empty()).then(|| send(Message::Check)));
            let body = column![
                text(
                    "Nothing is installed until you’ve seen who signed it and what it asks for.",
                    type_::SM,
                    look.ink_3
                ),
                row![
                    owned_input("extension-url", install.url.clone(), |url| send(Message::Url(url)), look)
                        .placeholder("https://example.com/extension.wasm")
                        .on_submit(send(Message::Check))
                        .boxed(),
                    check.boxed()
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                or(look),
                row![
                    button("Choose a .wasm file…", look).on_press_maybe((!busy).then(|| send(Message::Choose))).boxed(),
                    Space::new().width(Length::Fill).boxed(),
                    button("Cancel", look).plain().on_press(send(Message::CancelInstall)).boxed()
                ]
                .align_y(Alignment::Center)
            ]
            .spacing(16);
            return card(title, body.boxed());
        };

        let name = scalar(&package["name"]);
        let installed = package["installedVersion"].as_str();
        let title = match installed {
            Some(from) => format!("Update {name} {from} → {}", scalar(&package["version"])),
            None => format!("Install {name} {}", scalar(&package["version"])),
        };
        let mut body = Column::new().spacing(16);
        let mut about = Column::new().spacing(4);
        if let Some(description) = package["description"].as_str() {
            about = about.push(text(description.to_owned(), type_::SM, look.ink_2).boxed());
        }
        about = about.push(text(credits(package), type_::XS, look.ink_3).boxed());
        body = body.push(about.boxed());
        if let Some(id) = &install.updating
            && package["id"] != id.as_str()
        {
            body = body.push(banner(
                Icon::TriangleAlert,
                look.warn,
                text(
                    format!(
                        "This is {}, not {id}, so it’s installed next to it instead of updating it.",
                        scalar(&package["id"])
                    ),
                    type_::SM,
                    look.ink_2,
                ),
                None,
                look,
            ));
        }
        body = body.push(signer_box(&package["signing"], None, look));
        let changed = package["keyChanged"] == true;
        if changed {
            let signing = &package["signing"];
            let now = signing["author"].as_str().map_or_else(
                || "isn’t signed by its author at all".to_owned(),
                |author| format!("is signed with {} instead", short_key(author)),
            );
            let warning = format!(
                "{name} is pinned to the author key {}, but this one {now}. That’s expected when its author changes \
                 keys, but it could also be someone else’s build.",
                short_key(&scalar(&signing["pinned"]))
            );
            let trust_label = if signing["author"].is_string() { "Trust the new key" } else { "Install it anyway" };
            body = body.push(banner(
                Icon::TriangleAlert,
                look.danger,
                column![
                    text(warning, type_::SM, look.ink_2),
                    row![
                        checkbox(install.trust, Some(send(Message::Trust(!install.trust))), look),
                        text(trust_label, type_::SM, look.ink)
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                ]
                .spacing(10),
                None,
                look,
            ));
        }
        let (title_asks, none) = if installed.is_some() {
            ("This update also wants to", "Nothing it wasn’t allowed already.")
        } else {
            ("Installing it lets it", "Do nothing beyond keeping a log and timers.")
        };
        body = body.push(allowed(title_asks, strings(&package["asks"]), none, look));
        let ready = !busy && (!changed || install.trust);
        body = body.push(
            row![
                Space::new().width(Length::Fill).boxed(),
                button("Back", look).plain().on_press_maybe((!busy).then(|| send(Message::Back))).boxed(),
                button(if installed.is_some() { "Update" } else { "Install" }, look)
                    .primary()
                    .on_press_maybe(ready.then(|| send(Message::Install)))
                    .boxed()
            ]
            .spacing(8)
            .boxed(),
        );
        card(title, body.boxed())
    }

    /// The extension open: who signed it, what it may do, and what can be done with it; then
    /// `settings`, its failed calls and its log.
    pub fn page<'a>(
        &'a self,
        settings: Element<'a, AppMessage>,
        busy: bool,
        card: impl Fn(String, Element<'a, AppMessage>) -> Element<'a, AppMessage>,
        look: &Look,
    ) -> Element<'a, AppMessage> {
        let Some(info) = &self.info else { return Space::new().boxed() };
        if let Some(error) = &info.error {
            return card("Extension".into(), text(error.clone(), type_::SM, look.danger).boxed());
        }
        let Some(data) = &info.data else { return text("Loading…", type_::SM, look.ink_3).boxed() };

        let (label, tone) = status(data["status"].as_str().unwrap_or_default());
        let mut facts = Row::new().spacing(12).align_y(Alignment::Center).push(badge(label, tone, look));
        facts = facts.push(text(credits(data), type_::XS, look.ink_3).width(Length::Fill).boxed());
        facts = facts.push(text("On", type_::SM, look.ink_2).boxed());
        facts = facts.push(toggle(data["enabled"] == true, |on| send(Message::Enable(on)), look));
        let mut body = Column::new().spacing(16);
        if let Some(description) = data["description"].as_str() {
            body = body.push(text(description.to_owned(), type_::SM, look.ink_2).boxed());
        }
        body = body.push(facts.boxed());
        if let Some(problem) = data["problem"].as_str() {
            body = body.push(text(problem.to_owned(), type_::SM, look.danger).boxed());
        }

        let signing = &data["signing"];
        let pinned = signing["pinned"].as_str();
        let note = match (pinned, signing["author"].as_str()) {
            (Some(pinned), Some(author)) if author != pinned => format!(
                "Updates have to be signed with {}, though this version is signed with {}.",
                short_key(pinned),
                short_key(author)
            ),
            (Some(pinned), _) => format!("Updates have to be signed with {}.", short_key(pinned)),
            (None, Some(author)) => {
                format!("Signed with {}, which isn’t pinned, so the next update pins its own key.", short_key(author))
            },
            (None, None) => "No key is pinned, so the next signed update pins its key.".into(),
        };
        let mut actions = Row::new().spacing(4);
        actions = actions.push(
            button(if pinned.is_some() { "Replace key" } else { "Pin a key" }, look)
                .plain()
                .small()
                .on_press_maybe((!busy).then(|| send(Message::Key(Some(String::new())))))
                .boxed(),
        );
        if pinned.is_some() {
            actions = actions.push(
                button("Unpin", look).plain().small().on_press_maybe((!busy).then(|| send(Message::Unpin))).boxed(),
            );
        }
        body = body.push(signer_box(signing, Some((note, actions.boxed())), look));
        if let Some(key) = &self.key {
            body = body.push(
                column![
                    text(
                        "Its public key, in base64. Updates signed with any other need your confirmation.",
                        type_::XS,
                        look.ink_3
                    ),
                    row![
                        owned_input("extension-key", key.clone(), |k| send(Message::Key(Some(k))), look)
                            .placeholder("Author key")
                            .on_submit(send(Message::Pin))
                            .boxed(),
                        button("Cancel", look).plain().on_press(send(Message::Key(None))).boxed(),
                        button("Pin", look)
                            .primary()
                            .on_press_maybe((!busy && !key.trim().is_empty()).then(|| send(Message::Pin)))
                            .boxed()
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                ]
                .spacing(6)
                .boxed(),
            );
        }
        body = body.push(allowed(
            "It’s allowed to",
            strings(&data["capabilities"]),
            "Do nothing beyond keeping a log and timers.",
            look,
        ));
        body = body.push(
            row![
                Space::new().width(Length::Fill).boxed(),
                button("Uninstall and remove data", look)
                    .variant(crate::ui::controls::Variant::Danger)
                    .on_press_maybe((!busy).then(|| send(Message::Uninstall { remove_data: true })))
                    .boxed(),
                button("Uninstall", look)
                    .variant(crate::ui::controls::Variant::Danger)
                    .on_press_maybe((!busy).then(|| send(Message::Uninstall { remove_data: false })))
                    .boxed(),
                button("Update", look)
                    .on_press_maybe(
                        (!busy && self.install.is_none())
                            .then(|| send(Message::StartInstall(Some(info.extension.clone())))),
                    )
                    .boxed()
            ]
            .spacing(8)
            .boxed(),
        );

        let mut cards = Column::new().spacing(20).push(card(scalar(&data["name"]), body.boxed()));
        if let Some(install) = self.install.as_ref().filter(|i| i.updating.is_some()) {
            cards = cards.push(self.install_card(install, busy, &card, look));
        }
        if data["hasSettings"] == true {
            cards = cards.push(settings);
        }

        let failed = data["failedCalls"].as_array().map(Vec::as_slice).unwrap_or_default();
        if !failed.is_empty() {
            let mut body = Column::new().spacing(12).push(
                text(
                    "These kept failing for a day, so they wait here until you try them again.",
                    type_::SM,
                    look.ink_3,
                )
                .boxed(),
            );
            for call in failed {
                let kind = if call["kind"] == "EVENT" { "Event" } else { "Notification" };
                let mut detail = format!(
                    "{kind} · failed {} times, last on {}",
                    scalar(&call["attempts"]),
                    crate::browsing::medium_date(call["failedAt"].as_i64().unwrap_or_default())
                );
                if let Some(error) = call["error"].as_str() {
                    detail.push_str(&format!(" · {error}"));
                }
                let retry = button("Retry", look)
                    .small()
                    .on_press_maybe((!busy).then(|| send(Message::Retry(call["id"].as_i64().unwrap_or_default()))));
                body = body.push(
                    row![
                        column![
                            text(scalar(&call["summary"]), type_::SM, look.ink),
                            text(detail, type_::XS, look.ink_3)
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        retry.boxed()
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .boxed(),
                );
            }
            cards = cards.push(card("Failed calls".into(), body.boxed()));
        }

        let logs = data["logs"].as_array().map(Vec::as_slice).unwrap_or_default();
        let mut log = Column::new().spacing(4);
        if logs.is_empty() {
            log = log.push(text("Nothing logged yet.", type_::SM, look.ink_3).boxed());
        }
        for line in logs {
            let color = match line["level"].as_str() {
                Some("ERROR") => look.danger,
                Some("WARN") => look.warn,
                Some("DEBUG") => look.ink_3,
                _ => look.ink_2,
            };
            log = log.push(
                row![
                    text(when(line["at"].as_i64().unwrap_or_default()), type_::XS, look.ink_3),
                    text(scalar(&line["message"]), type_::XS, color).width(Length::Fill)
                ]
                .spacing(10)
                .boxed(),
            );
        }
        cards.push(card("Log".into(), log.boxed())).boxed()
    }
}

/// The day and time `at`, as log lines show it.
fn when(at: i64) -> String {
    use crate::browsing::{clock_time, medium_date};
    format!("{} {}", medium_date(at), clock_time(at))
}

/// An extension's version, authors, license and ID, on one line.
fn credits(value: &Value) -> String {
    let mut line = vec![scalar(&value["version"]).to_string()];
    let authors = strings(&value["authors"]);
    if !authors.is_empty() {
        line.push(format!("by {}", authors.join(", ")));
    }
    if let Some(license) = value["license"].as_str() {
        line.push(license.to_owned());
    }
    line.push(scalar(&value["id"]));
    line.join(" · ")
}

/// Who signed it, in a panel, with `note` and its buttons in place of the usual words.
fn signer_box<'a>(
    signing: &Value,
    note: Option<(String, Element<'a, AppMessage>)>,
    look: &Look,
) -> Element<'a, AppMessage> {
    let (label, trust) = signed_by(signing);
    let (detail, actions) = match note {
        Some((note, actions)) => (note, Some(actions)),
        None => (
            match (trust, signing["author"].as_str()) {
                (Trust::None, _) => {
                    "Nobody vouches for what’s in it, so only install it if you trust where it came from.".into()
                },
                (_, Some(author)) if signing["pinned"].is_null() => format!(
                    "Author key {}. Updates signed with another key will need your confirmation.",
                    short_key(author)
                ),
                (_, Some(author)) => format!("Author key {}", short_key(author)),
                (_, None) => "Not signed by its author.".into(),
            },
            None,
        ),
    };
    let mut line = row![
        trust_icon(trust, 16.0, look),
        column![text(label, type_::SM, look.ink).font(SEMIBOLD), text(detail, type_::SM, look.ink_3)]
            .spacing(2)
            .width(Length::Fill)
    ]
    .spacing(12);
    if let Some(actions) = actions {
        line = line.push(actions);
    }
    squircle(line, 12.0, look).fill(look.panel).edge().padding(14).width(Length::Fill).boxed()
}

/// What an extension may do, as a list under `title`, or `none` when there's nothing.
fn allowed<'a>(title: &'a str, items: Vec<String>, none: &'a str, look: &Look) -> Element<'a, AppMessage> {
    let mut list = Column::new().spacing(6).push(text(title, type_::S13, look.ink_2).font(SEMIBOLD).boxed());
    if items.is_empty() {
        list = list.push(text(none, type_::SM, look.ink_3).boxed());
    }
    for item in items {
        list = list.push(text(format!("•  {item}"), type_::SM, look.ink).boxed());
    }
    list.boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_who_vouches() {
        let signing = |author: Value, maintainers: Value| json!({"author": author, "maintainers": maintainers});
        assert_eq!(signed_by(&signing(json!("k"), json!(["Ana", "Bo", "Cy"]))).0, "Reviewed by Ana, Bo and Cy");
        assert!(signed_by(&signing(json!("k"), json!([]))).1 == Trust::Author);
        assert!(signed_by(&signing(Value::Null, json!([]))).1 == Trust::None);
        assert_eq!(short_key("iojj3XQJ8ZX9UtstPLpdcspnCb8dlBIb83SIAbQPb1w="), "iojj3XQJ…bQPb1w");
    }

    #[test]
    fn installs_only_once_a_changed_key_is_trusted() {
        let mut manage = Manage::default();
        manage.update(Message::StartInstall(None));
        assert!(manage.update(Message::Check).is_none(), "nothing typed");
        manage.update(Message::Url("https://example.com/bot.wasm".into()));
        assert_eq!(manage.update(Message::Check).unwrap().operation, Operation::InspectExtension);

        assert!(manage.done(&json!({"inspectExtension": {"token": "t", "keyChanged": true}})));
        assert!(manage.update(Message::Install).is_none());
        manage.update(Message::Trust(true));
        let install = manage.update(Message::Install).unwrap();
        assert_eq!(install.variables, json!({"token": "t", "trustNewKey": true}));

        assert!(manage.done(&json!({"installExtension": {"id": "dev.example.bot", "name": "Bot", "version": "1"}})));
        assert!(manage.install.is_none() && manage.changed);
        assert!(matches!(manage.go.take(), Some(Go::Page(id)) if id == "dev.example.bot"));
        assert!(!manage.done(&json!({"saveExtensionSettings": {}})));
    }

    #[test]
    fn uninstalling_asks_first_and_goes_back_to_the_list() {
        let mut manage = Manage::default();
        manage.open("dev.example.bot");
        let action = manage.update(Message::Uninstall { remove_data: true }).unwrap();
        assert_eq!(action.variables, json!({"extension": "dev.example.bot", "removeData": true}));
        assert!(action.confirm.unwrap().contains("can’t be undone"));

        manage.done(&json!({"uninstallExtension": true}));
        assert!(matches!(manage.go, Some(Go::List)) && manage.info.is_none());
    }
}

#[cfg(test)]
impl Manage {
    /// Opens `data`'s extension as if the server had just sent its details.
    pub fn show(&mut self, data: Value) {
        self.open(&scalar(&data["id"]));
        if let Some(info) = &mut self.info {
            info.data = Some(data);
        }
    }
}

#[cfg(test)]
mod render_tests {
    use iced_core::Size;

    use super::*;
    use crate::settings::{Entry, Tab};

    fn installed(id: &str, name: &str, status: &str, signing: Value) -> Value {
        json!({"id": id, "name": name, "version": "1.2.0", "description": "Pokes at everything the host offers.",
            "authors": ["Example"], "license": "MPL-2.0", "status": status, "problem": null, "enabled": true,
            "signing": signing, "capabilities": ["connect to discord.com", "connect to the host you enter in Server",
            "keep data of its own on this server"], "hasSettings": false, "installedAt": 1764633600, "updatedAt": 1764633600})
    }

    #[test]
    #[ignore = "requires Vulkan; renders the installed extensions, the install flow and an extension's page"]
    fn managing_extensions_renders() {
        let output = std::env::var_os("TINYSTREAM_TEST_ARTIFACT_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("tinystream-settings-qa"));
        std::fs::create_dir_all(&output).unwrap();
        let mut app = crate::app::App::new(crate::route::Route::Settings, crate::window_state::WindowState::default());
        crate::browsing::preview::prepare(&mut app, "home", crate::ui::Style::Layered, false, Some(true));
        app.history = crate::route::History::new(crate::route::Route::Settings);
        app.session.online = true;

        let author = "iojj3XQJ8ZX9UtstPLpdcspnCb8dlBIb83SIAbQPb1w=";
        let list = json!({
            "installedExtensions": [
                installed("dev.tinystream.discord", "Discord", "RUNNING",
                    json!({"author": author, "maintainers": ["Phrolova"], "pinned": author, "pinnedAt": 1})),
                installed("dev.example.probe", "Probe", "CRASHED", json!({"author": null, "maintainers": [], "pinned": null})),
            ],
            "keptExtensionData": ["dev.example.ntfy"],
        });
        let s = &mut app.settings;
        s.cache.insert(Operation::InstalledExtensions, Entry { value: Some(Arc::new(list)), ..Entry::default() });
        s.tab = Tab::Extensions;
        crate::snapshot::snapshot(
            &mut app,
            Size::new(1360, 900),
            1.0,
            None,
            &output.join("extensions-installed.png"),
            &[],
        )
        .unwrap();

        let s = &mut app.settings;
        s.manage.update(Message::StartInstall(None));
        s.manage.done(&json!({"inspectExtension": {"token": "t", "id": "dev.example.probe", "name": "Probe",
            "version": "1.3.0", "description": "Pokes at everything the host offers.", "authors": ["Example"],
            "license": "MPL-2.0", "signing": {"author": "gTl3Dqh9F19Wo1Rmw0x+zMuNipG07jeiXfYPW4/Js5Q=", "maintainers": [],
            "pinned": author, "pinnedAt": 1}, "installedVersion": "1.2.0",
            "asks": ["look through your libraries", "request titles as the people who link their accounts"],
            "keyChanged": true}}));
        crate::snapshot::snapshot(
            &mut app,
            Size::new(1360, 1000),
            1.0,
            None,
            &output.join("extensions-install.png"),
            &[],
        )
        .unwrap();

        let s = &mut app.settings;
        s.manage.update(Message::CancelInstall);
        s.tab = Tab::Extension;
        let mut page = installed(
            "dev.example.probe",
            "Probe",
            "CRASHED",
            json!({"author": author, "maintainers": [],
            "pinned": "gTl3Dqh9F19Wo1Rmw0x+zMuNipG07jeiXfYPW4/Js5Q=", "pinnedAt": 1}),
        );
        page["problem"] = json!("it ran out of memory");
        page["logs"] = json!([
            {"id": 2, "at": 1764633700, "level": "ERROR", "message": "crashed: it ran out of memory"},
            {"id": 1, "at": 1764633600, "level": "INFO", "message": "started"},
        ]);
        page["failedCalls"] = json!([{"id": 7, "kind": "EVENT", "summary": "Frieren imported, and 2 more", "attempts": 41,
            "error": "the bot isn't in that server", "failedAt": 1764633600}]);
        s.manage.show(page);
        s.extensions.open("dev.example.probe".into());
        crate::snapshot::snapshot(
            &mut app,
            Size::new(1360, 1100),
            1.0,
            None,
            &output.join("extensions-manage-page.png"),
            &[],
        )
        .unwrap();
    }
}
