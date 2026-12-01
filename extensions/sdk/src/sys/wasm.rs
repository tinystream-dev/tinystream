// SPDX-License-Identifier: MPL-2.0

use super::bindings::tinystream::ext as wit;
use crate::form::{Choice, Each, Field, Kind, Range};
use crate::log::Level;

pub fn log(level: Level, message: &str) {
    let level = match level {
        Level::Debug => wit::log::Level::Debug,
        Level::Info => wit::log::Level::Info,
        Level::Warn => wit::log::Level::Warn,
        Level::Error => wit::log::Level::Error,
    };
    wit::log::write(level, message);
}

pub fn now() -> std::time::SystemTime {
    std::time::SystemTime::now()
}

pub fn public_url() -> Option<String> {
    wit::server::public_url()
}

pub fn version() -> String {
    wit::server::version()
}

fn range(range: Range) -> wit::forms::NumberRange {
    wit::forms::NumberRange { min: range.min, max: range.max, integer: range.integer }
}

fn choices(choices: Vec<Choice>) -> Vec<wit::forms::Choice> {
    choices.into_iter().map(|c| wit::forms::Choice { value: c.value, label: c.label }).collect()
}

pub fn field(field: Field) -> wit::forms::Field {
    use wit::forms::{FieldKind, LibraryValue};

    let kind = match field.kind {
        Kind::Text => FieldKind::Text,
        Kind::Number(r) => FieldKind::Number(range(r)),
        Kind::Toggle => FieldKind::Toggle,
        Kind::Url => FieldKind::Url,
        Kind::Select(c) => FieldKind::Select(choices(c)),
        Kind::Secret => FieldKind::Secret,
        Kind::LibraryMap(each) => FieldKind::LibraryMap(match each {
            Each::Text => LibraryValue::Text,
            Each::Number(r) => LibraryValue::Number(range(r)),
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
