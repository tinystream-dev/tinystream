// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions show in tinystream's clients, as GraphQL types each client draws with its own
//! components.

use async_graphql::{Enum, Json, SimpleObject};
use serde_json::{Map, Value};

use crate::error::ApiError;
use crate::extensions::forms::{self, Kind, PerLibrary};
use crate::extensions::settings::{Secret, Shown};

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
