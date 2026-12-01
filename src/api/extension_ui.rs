// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions show in tinystream's clients, as GraphQL types each client draws with its own
//! components.

use async_graphql::{Enum, Json, SimpleObject, Union};
use serde_json::{Map, Value};

use crate::error::ApiError;
use crate::extensions::forms::{self, Kind, PerLibrary};
use crate::extensions::settings::{Secret, Shown};
use crate::extensions::ui::{ButtonStyle, Component, Node, NoticeLevel, Reply};

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Number,
    Toggle,
    Url,
    Select,
    /// Written but never shown again.
    Secret,
    /// A value per library, drawn as a row per library.
    LibraryMap,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryValueKind {
    Text,
    Number,
    Toggle,
    Select,
}

#[derive(SimpleObject, Debug, Clone, PartialEq)]
#[graphql(name = "FieldChoice")]
pub struct Choice {
    value: String,
    label: String,
}

#[derive(SimpleObject, Debug, Clone, Copy, PartialEq)]
pub struct NumberRange {
    min: Option<f64>,
    max: Option<f64>,
    /// Only whole numbers.
    integer: bool,
}

/// What each library's value in a library map is.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct LibraryValue {
    kind: LibraryValueKind,
    range: Option<NumberRange>,
    choices: Vec<Choice>,
}

/// A field of a form an extension describes. Values are JSON: a string for text, URLs, selects
/// and secrets, a number, a boolean for toggles, and an object from library names to values for
/// library maps.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct FormField {
    /// The field's key in the values.
    name: String,
    label: String,
    /// Shown under the field.
    help: Option<String>,
    kind: FieldKind,
    /// For numbers.
    range: Option<NumberRange>,
    /// For selects.
    choices: Vec<Choice>,
    /// For library maps.
    each: Option<LibraryValue>,
    /// The libraries a library map has a row for: the ones you can see.
    libraries: Vec<String>,
    /// The value used while nothing is saved.
    default: Option<Json<Value>>,
    required: bool,
}

fn choices(choices: Vec<forms::Choice>) -> Vec<Choice> {
    choices.into_iter().map(|c| Choice { value: c.value, label: c.label }).collect()
}

fn range(r: forms::Range) -> NumberRange {
    NumberRange { min: r.min, max: r.max, integer: r.integer }
}

impl FormField {
    pub fn new(field: forms::Field, libraries: &[String]) -> Self {
        let (kind, number, select, each) = match field.kind {
            Kind::Text => (FieldKind::Text, None, Vec::new(), None),
            Kind::Number(r) => (FieldKind::Number, Some(range(r)), Vec::new(), None),
            Kind::Toggle => (FieldKind::Toggle, None, Vec::new(), None),
            Kind::Url => (FieldKind::Url, None, Vec::new(), None),
            Kind::Select(c) => (FieldKind::Select, None, choices(c), None),
            Kind::Secret => (FieldKind::Secret, None, Vec::new(), None),
            Kind::LibraryMap(each) => {
                let each = match each {
                    PerLibrary::Text => LibraryValue { kind: LibraryValueKind::Text, range: None, choices: Vec::new() },
                    PerLibrary::Number(r) => {
                        LibraryValue { kind: LibraryValueKind::Number, range: Some(range(r)), choices: Vec::new() }
                    },
                    PerLibrary::Toggle => {
                        LibraryValue { kind: LibraryValueKind::Toggle, range: None, choices: Vec::new() }
                    },
                    PerLibrary::Select(c) => {
                        LibraryValue { kind: LibraryValueKind::Select, range: None, choices: choices(c) }
                    },
                };
                (FieldKind::LibraryMap, None, Vec::new(), Some(each))
            },
        };

        Self {
            libraries: if kind == FieldKind::LibraryMap { libraries.to_vec() } else { Vec::new() },
            name: field.name,
            label: field.label,
            help: field.help,
            kind,
            range: number,
            choices: select,
            each,
            default: field.default.map(Json),
            required: field.required,
        }
    }
}

pub fn form(fields: Vec<forms::Field>, libraries: &[String]) -> Vec<FormField> {
    fields.into_iter().map(|f| FormField::new(f, libraries)).collect()
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretState {
    Set,
    NotSet,
    /// It was sealed with a key the server doesn't have any more.
    NeedsEntering,
}

#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct SecretSetting {
    name: String,
    state: SecretState,
}

/// An extension's settings page.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ExtensionSettings {
    extension: String,
    extension_name: String,
    fields: Vec<FormField>,
    /// What's saved, as a JSON object with a key per field. Secrets are never in it.
    values: Json<Map<String, Value>>,
    /// Whether each secret field is set.
    secrets: Vec<SecretSetting>,
}

impl ExtensionSettings {
    pub fn new(
        extension: String,
        extension_name: String,
        fields: Vec<forms::Field>,
        shown: Shown,
        libraries: &[String],
    ) -> Self {
        let mut values = Map::new();
        let mut secrets = Vec::new();

        for field in &fields {
            if field.kind == Kind::Secret {
                let state = match shown.secrets.get(&field.name) {
                    Some(Secret::Set) => SecretState::Set,
                    Some(Secret::NeedsEntering) => SecretState::NeedsEntering,
                    None => SecretState::NotSet,
                };
                secrets.push(SecretSetting { name: field.name.clone(), state });
            } else if let Some(value) = shown.values.get(&field.name) {
                values.insert(field.name.clone(), value.clone());
            }
        }

        Self { extension, extension_name, fields: form(fields, libraries), values: Json(values), secrets }
    }
}

/// An error an extension's call came back with, meant for whoever asked, said about it by name.
pub fn refused(name: &str, e: String) -> ApiError {
    let said = if let Some(rest) = e.strip_prefix("it ") {
        format!("{name} {rest}")
    } else if let Some(rest) = e.strip_prefix("its ") {
        format!("{name}'s {rest}")
    } else {
        e
    };
    ApiError::bad_request(said)
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewButtonStyle {
    Normal,
    Primary,
    /// For things that can't be undone, like unlinking an account.
    Danger,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewNoticeLevel {
    Info,
    Success,
    Warning,
    Error,
}

/// Holds the nodes after it whose parent it is.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ViewSection {
    title: Option<String>,
    description: Option<String>,
}

/// The rows in it are drawn as one list.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ViewList {
    /// How many nodes it holds.
    rows: i32,
}

/// A row of a list. Nodes in it, like a button, sit at its end.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ViewRow {
    label: String,
    detail: Option<String>,
}

#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ViewText {
    text: String,
}

#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ViewNotice {
    level: ViewNoticeLevel,
    text: String,
}

#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ViewButton {
    label: String,
    /// Sent back with `extensionAction` when it's pressed.
    action: String,
    style: ViewButtonStyle,
}

/// A form field. Every input's value goes back with the action of the button pressed.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ViewInput {
    field: FormField,
    /// The value it shows.
    value: Option<Json<Value>>,
}

/// tinystream's components extensions build their views from.
#[derive(Union, Debug, Clone, PartialEq)]
pub enum ViewComponent {
    Section(ViewSection),
    List(ViewList),
    Row(ViewRow),
    Text(ViewText),
    Notice(ViewNotice),
    Button(ViewButton),
    Input(Box<ViewInput>),
}

/// One node of a view, which is a flat list: GraphQL can't ask for a tree as deep as it goes.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ViewNode {
    id: i32,
    /// The node it sits in, which comes before it; none puts it at the top.
    parent: Option<i32>,
    component: ViewComponent,
}

/// What an extension shows, drawn in order.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ExtensionView {
    extension: String,
    extension_name: String,
    nodes: Vec<ViewNode>,
}

impl ExtensionView {
    pub fn new(extension: String, extension_name: String, view: Vec<Node>, libraries: &[String]) -> Self {
        let parents: Vec<Option<u32>> = view.iter().map(|n| n.parent).collect();
        let held = |i: usize| parents.iter().filter(|p| **p == Some(i as u32)).count() as i32;

        let nodes = view
            .into_iter()
            .enumerate()
            .map(|(i, node)| ViewNode {
                id: i as i32,
                parent: node.parent.map(|p| p as i32),
                component: match node.component {
                    Component::Section { title, description } => {
                        ViewComponent::Section(ViewSection { title, description })
                    },
                    Component::List => ViewComponent::List(ViewList { rows: held(i) }),
                    Component::Row { label, detail } => ViewComponent::Row(ViewRow { label, detail }),
                    Component::Text(text) => ViewComponent::Text(ViewText { text }),
                    Component::Notice { level, text } => {
                        let level = match level {
                            NoticeLevel::Info => ViewNoticeLevel::Info,
                            NoticeLevel::Success => ViewNoticeLevel::Success,
                            NoticeLevel::Warning => ViewNoticeLevel::Warning,
                            NoticeLevel::Error => ViewNoticeLevel::Error,
                        };
                        ViewComponent::Notice(ViewNotice { level, text })
                    },
                    Component::Button { label, action, style } => {
                        let style = match style {
                            ButtonStyle::Normal => ViewButtonStyle::Normal,
                            ButtonStyle::Primary => ViewButtonStyle::Primary,
                            ButtonStyle::Danger => ViewButtonStyle::Danger,
                        };
                        ViewComponent::Button(ViewButton { label, action, style })
                    },
                    Component::Input { field, value } => ViewComponent::Input(Box::new(ViewInput {
                        field: FormField::new(field, libraries),
                        value: value.map(Json),
                    })),
                },
            })
            .collect();

        Self { extension, extension_name, nodes }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionReplyKind {
    /// Ask for the view again.
    Refresh,
    /// Show `view` instead.
    Replace,
    /// Open `to`: a tinystream path like `/requests`, or an absolute URL.
    Navigate,
    /// Show `message` for a moment.
    Toast,
}

/// What happens after a button was pressed.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ExtensionReply {
    kind: ExtensionReplyKind,
    view: Option<ExtensionView>,
    to: Option<String>,
    message: Option<String>,
}

impl ExtensionReply {
    pub fn new(extension: String, extension_name: String, reply: Reply, libraries: &[String]) -> Self {
        let empty = |kind| Self { kind, view: None, to: None, message: None };

        match reply {
            Reply::Refresh => empty(ExtensionReplyKind::Refresh),
            Reply::Replace(view) => Self {
                view: Some(ExtensionView::new(extension, extension_name, view, libraries)),
                ..empty(ExtensionReplyKind::Replace)
            },
            Reply::Navigate(to) => Self { to: Some(to), ..empty(ExtensionReplyKind::Navigate) },
            Reply::Toast(message) => Self { message: Some(message), ..empty(ExtensionReplyKind::Toast) },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use async_graphql::{EmptyMutation, EmptySubscription, Object, Schema};
    use serde_json::json;

    use super::*;
    use crate::extensions::forms::Field;

    fn field(name: &str, kind: Kind) -> Field {
        Field { name: name.into(), label: name.into(), help: None, kind, default: None, required: false }
    }

    struct ViewQuery(ExtensionView);

    #[Object]
    impl ViewQuery {
        async fn view(&self) -> &ExtensionView {
            &self.0
        }
    }

    #[tokio::test]
    async fn views_go_through_graphql_whole() {
        let node = |parent, component| Node { parent, component };
        let view = vec![
            node(None, Component::Section { title: Some("Discord".into()), description: Some("Your bot".into()) }),
            node(Some(0), Component::List),
            node(Some(1), Component::Row { label: "Linked as".into(), detail: Some("alice".into()) }),
            node(
                Some(2),
                Component::Button { label: "Unlink".into(), action: "unlink".into(), style: ButtonStyle::Danger },
            ),
            node(Some(0), Component::Input { field: field("dms", Kind::Toggle), value: Some(json!(true)) }),
            node(None, Component::Notice { level: NoticeLevel::Warning, text: "Careful".into() }),
            node(None, Component::Text("Hi".into())),
            node(None, Component::Input { field: field("per", Kind::LibraryMap(PerLibrary::Toggle)), value: None }),
        ];
        let libraries = ["Anime".to_string()];
        let view = ExtensionView::new("dev.example.bot".into(), "Bot".into(), view, &libraries);

        let schema = Schema::new(ViewQuery(view), EmptyMutation, EmptySubscription);
        let query = r#"{
            view {
                extension
                nodes {
                    id
                    parent
                    component {
                        __typename
                        ... on ViewSection { title description }
                        ... on ViewList { rows }
                        ... on ViewRow { label detail }
                        ... on ViewText { text }
                        ... on ViewNotice { level text }
                        ... on ViewButton { label action style }
                        ... on ViewInput { value field { name kind libraries each { kind } } }
                    }
                }
            }
        }"#;
        let response = schema.execute(query).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);

        let toggle = json!({"name": "dms", "kind": "TOGGLE", "libraries": [], "each": null});
        let per = json!({"name": "per", "kind": "LIBRARY_MAP", "libraries": ["Anime"], "each": {"kind": "TOGGLE"}});
        assert_eq!(
            response.data.into_json().unwrap(),
            json!({"view": {"extension": "dev.example.bot", "nodes": [
                {"id": 0, "parent": null, "component": {"__typename": "ViewSection", "title": "Discord", "description": "Your bot"}},
                {"id": 1, "parent": 0, "component": {"__typename": "ViewList", "rows": 1}},
                {"id": 2, "parent": 1, "component": {"__typename": "ViewRow", "label": "Linked as", "detail": "alice"}},
                {"id": 3, "parent": 2, "component": {"__typename": "ViewButton", "label": "Unlink", "action": "unlink", "style": "DANGER"}},
                {"id": 4, "parent": 0, "component": {"__typename": "ViewInput", "value": true, "field": toggle}},
                {"id": 5, "parent": null, "component": {"__typename": "ViewNotice", "level": "WARNING", "text": "Careful"}},
                {"id": 6, "parent": null, "component": {"__typename": "ViewText", "text": "Hi"}},
                {"id": 7, "parent": null, "component": {"__typename": "ViewInput", "value": null, "field": per}},
            ]}})
        );
    }

    #[test]
    fn secrets_never_come_back() {
        let fields = vec![field("server", Kind::Url), field("token", Kind::Secret), field("old", Kind::Secret)];
        // A setting saved in plain before it became a secret stays hidden too.
        let shown = Shown {
            values: [("server", json!("https://a.example")), ("old", json!("hunter2"))]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            secrets: BTreeMap::from([("token".to_string(), Secret::Set)]),
        };

        let page = ExtensionSettings::new("bot".into(), "Bot".into(), fields, shown, &[]);
        assert_eq!(page.values.0, json!({"server": "https://a.example"}).as_object().unwrap().clone());
        assert_eq!(
            page.secrets,
            [
                SecretSetting { name: "token".into(), state: SecretState::Set },
                SecretSetting { name: "old".into(), state: SecretState::NotSet },
            ]
        );
    }

    #[test]
    fn errors_name_the_extension() {
        assert_eq!(refused("Bot", "it isn't running".into()).message, "Bot isn't running");
        assert_eq!(
            refused("Bot", "its view has two inputs called a".into()).message,
            "Bot's view has two inputs called a"
        );
        assert_eq!(refused("Bot", "Token should be text".into()).message, "Token should be text");
    }
}
