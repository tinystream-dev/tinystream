// SPDX-License-Identifier: MPL-2.0

use super::bindings::tinystream::ext as wit;
use crate::HostError;
use crate::form::{Choice, Each, Field, Kind, Range};
use crate::http::{Request, Response};
use crate::log::Level;
use crate::websocket::Message;

fn error(e: wit::types::Error) -> HostError {
    use wit::types::Error;

    match e {
        Error::Denied(m) => HostError::Denied(m),
        Error::NotFound(m) => HostError::NotFound(m),
        Error::Refused(m) => HostError::Refused(m),
        Error::Failed(m) => HostError::Failed(m),
    }
}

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

pub async fn sleep(duration: std::time::Duration) {
    wit::timers::sleep(millis(duration)).await
}

fn millis(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub fn timer_set(name: &str, delay: std::time::Duration, every: Option<std::time::Duration>) {
    wit::timers::set(name, millis(delay), every.map(millis));
}

pub fn timer_cancel(name: &str) {
    wit::timers::cancel(name);
}

pub async fn http_send(request: Request) -> Result<Response, HostError> {
    let request =
        wit::http::Request { method: request.method, url: request.url, headers: request.headers, body: request.body };
    let response = wit::http::send(request).await.map_err(error)?;
    Ok(Response { status: response.status, headers: response.headers, body: response.body })
}

pub async fn store_get(key: &str) -> Result<Option<Vec<u8>>, HostError> {
    wit::store::get(key.into()).await.map_err(error)
}

pub async fn store_set(key: &str, value: Vec<u8>) -> Result<(), HostError> {
    wit::store::set(key.into(), value).await.map_err(error)
}

pub async fn store_delete(key: &str) -> Result<(), HostError> {
    wit::store::delete(key.into()).await.map_err(error)
}

pub async fn store_keys(prefix: &str) -> Result<Vec<String>, HostError> {
    wit::store::keys(prefix.into()).await.map_err(error)
}

fn message(message: Message) -> wit::websocket::Message {
    match message {
        Message::Text(text) => wit::websocket::Message::Text(text),
        Message::Binary(bytes) => wit::websocket::Message::Binary(bytes),
    }
}

pub fn from_message(message: wit::websocket::Message) -> Message {
    match message {
        wit::websocket::Message::Text(text) => Message::Text(text),
        wit::websocket::Message::Binary(bytes) => Message::Binary(bytes),
    }
}

pub async fn ws_connect(url: &str, headers: Vec<(String, String)>) -> Result<u64, HostError> {
    wit::websocket::connect(url.into(), headers).await.map_err(error)
}

pub async fn ws_send(socket: u64, m: Message) -> Result<(), HostError> {
    wit::websocket::send(socket, message(m)).await.map_err(error)
}

pub async fn ws_close(socket: u64, code: u16, reason: &str) -> Result<(), HostError> {
    wit::websocket::close(socket, code, reason.into()).await.map_err(error)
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
