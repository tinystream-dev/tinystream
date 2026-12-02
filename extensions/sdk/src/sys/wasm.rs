// SPDX-License-Identifier: MPL-2.0

use super::bindings::tinystream::ext as wit;
use crate::accounts::Identity;
use crate::form::{Choice, Each, Field, Kind, Range};
use crate::http::{Request, Response};
use crate::library::{Item, ItemKind, LibraryInfo, LibraryKind, Provider};
use crate::log::Level;
use crate::metadata::Title;
use crate::users::{Account, Invite, NewInvite, NewRequest, RequestState, Requested, User};
use crate::websocket::Message;
use crate::{HostError, Library};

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

pub fn spawn(task: std::pin::Pin<Box<dyn Future<Output = ()>>>) {
    // Dropping the handle leaves the task running.
    drop(wit_bindgen::spawn_local(task));
}

pub fn now() -> std::time::SystemTime {
    std::time::SystemTime::now()
}

pub fn view_changed(user: Option<i64>) {
    wit::views::changed(user);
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

fn provider(provider: wit::library::Provider) -> Provider {
    match provider {
        wit::library::Provider::Anilist => Provider::Anilist,
        wit::library::Provider::Tmdb => Provider::Tmdb,
    }
}

fn from_item(item: wit::library::Item) -> Item {
    Item {
        id: item.id,
        library: Library::new(item.library),
        kind: match item.kind {
            wit::library::ItemKind::Show => ItemKind::Show,
            wit::library::ItemKind::Movie => ItemKind::Movie,
        },
        title: item.title,
        year: item.year,
        overview: item.overview,
        poster: item.poster,
        provider: item.provider.map(provider),
        provider_id: item.provider_id,
    }
}

pub async fn libraries() -> Result<Vec<LibraryInfo>, HostError> {
    let libraries = wit::library::libraries().await.map_err(error)?;
    Ok(libraries
        .into_iter()
        .map(|l| LibraryInfo {
            name: Library::new(l.name),
            kind: match l.kind {
                wit::library::LibraryKind::Video => LibraryKind::Video,
                wit::library::LibraryKind::Music => LibraryKind::Music,
                wit::library::LibraryKind::Books => LibraryKind::Books,
            },
            provider: l.provider.map(provider),
        })
        .collect())
}

pub async fn item(id: i64) -> Result<Option<Item>, HostError> {
    Ok(wit::library::get_item(id).await.map_err(error)?.map(from_item))
}

pub async fn search(query: &str, library: Option<&str>) -> Result<Vec<Item>, HostError> {
    let items = wit::library::search(query.into(), library.map(String::from)).await.map_err(error)?;
    Ok(items.into_iter().map(from_item).collect())
}

pub async fn find_titles(library: &str, query: &str) -> Result<Vec<Title>, HostError> {
    let titles = wit::library::find_titles(library.into(), query.into()).await.map_err(error)?;
    Ok(titles
        .into_iter()
        .map(|t| Title {
            provider: provider(t.provider),
            id: t.id,
            name: t.name,
            year: t.year,
            overview: t.overview,
            poster: t.poster,
        })
        .collect())
}

pub async fn user(id: i64) -> Result<Option<Account>, HostError> {
    let user = wit::users::get(id).await.map_err(error)?;
    Ok(user.map(|u| Account { user: User::from_id(u.id), username: u.username, admin: u.admin }))
}

pub async fn request_title(user: i64, r: NewRequest) -> Result<Requested, HostError> {
    let request = wit::users::NewRequest {
        library: r.library,
        title_id: r.title_id,
        name: r.name,
        year: r.year,
        poster: r.poster,
        overview: r.overview,
        note: r.note,
    };
    let made = wit::users::request_title(user, request).await.map_err(error)?;
    let state = match made.state {
        wit::users::RequestState::Pending => RequestState::Pending,
        wit::users::RequestState::Approved => RequestState::Approved,
        wit::users::RequestState::Declined => RequestState::Declined,
    };
    Ok(Requested { id: made.id, state })
}

fn requested(r: wit::users::Request) -> Requested {
    let state = match r.state {
        wit::users::RequestState::Pending => RequestState::Pending,
        wit::users::RequestState::Approved => RequestState::Approved,
        wit::users::RequestState::Declined => RequestState::Declined,
    };
    Requested { id: r.id, state }
}

pub async fn get_request(id: i64) -> Result<Option<Requested>, HostError> {
    Ok(wit::users::get_request(id).await.map_err(error)?.map(requested))
}

pub async fn decide_request(user: i64, id: i64, approve: bool) -> Result<Requested, HostError> {
    Ok(requested(wit::users::decide_request(user, id, approve).await.map_err(error)?))
}

pub async fn create_invite(user: i64, i: NewInvite) -> Result<Invite, HostError> {
    let invite = wit::users::NewInvite {
        label: i.label,
        max_uses: i.max_uses,
        hours: i.hours,
        scope: i.scope.map(|s| s.to_string()),
    };
    let made = wit::users::create_invite(user, invite).await.map_err(error)?;
    Ok(Invite { id: made.id, url: made.url, expires_at: made.expires_at })
}

pub async fn link_url(identity: Identity) -> Result<String, HostError> {
    wit::accounts::link_url(wit::accounts::Identity { id: identity.id, name: identity.name }).await.map_err(error)
}

pub async fn user_of(identity: &str) -> Result<Option<User>, HostError> {
    Ok(wit::accounts::user_of(identity.into()).await.map_err(error)?.map(User::from_id))
}

pub async fn identity_of(user: User) -> Result<Option<Identity>, HostError> {
    let identity = wit::accounts::identity_of(user.id()).await.map_err(error)?;
    Ok(identity.map(|i| Identity { id: i.id, name: i.name }))
}

pub async fn unlink(user: User) -> Result<(), HostError> {
    wit::accounts::unlink(user.id()).await.map_err(error)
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
