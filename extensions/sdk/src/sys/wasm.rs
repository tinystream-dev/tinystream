// SPDX-License-Identifier: MPL-2.0

use super::bindings::tinystream::ext as wit;
use crate::HostError;
use crate::accounts::Identity;
use crate::http::{Request, Response};
use crate::library::{Item, LibraryInfo};
use crate::log::Level;
use crate::metadata::Title;
use crate::users::{Account, Invite, NewInvite, NewRequest, Requested, User};
use crate::websocket::Message;

pub fn log(level: Level, message: &str) {
    wit::log::write(level.into(), message);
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
    Ok(wit::http::send(request.into()).await?.into())
}

pub async fn store_get(key: &str) -> Result<Option<Vec<u8>>, HostError> {
    wit::store::get(key.into()).await.map_err(Into::into)
}

pub async fn store_set(key: &str, value: Vec<u8>) -> Result<(), HostError> {
    wit::store::set(key.into(), value).await.map_err(Into::into)
}

pub async fn store_delete(key: &str) -> Result<(), HostError> {
    wit::store::delete(key.into()).await.map_err(Into::into)
}

pub async fn store_keys(prefix: &str) -> Result<Vec<String>, HostError> {
    wit::store::keys(prefix.into()).await.map_err(Into::into)
}

pub async fn ws_connect(url: &str, headers: Vec<(String, String)>) -> Result<u64, HostError> {
    wit::websocket::connect(url.into(), headers).await.map_err(Into::into)
}

pub async fn ws_send(socket: u64, m: Message) -> Result<(), HostError> {
    wit::websocket::send(socket, m.into()).await.map_err(Into::into)
}

pub async fn ws_close(socket: u64, code: u16, reason: &str) -> Result<(), HostError> {
    wit::websocket::close(socket, code, reason.into()).await.map_err(Into::into)
}

pub async fn libraries() -> Result<Vec<LibraryInfo>, HostError> {
    Ok(wit::library::libraries().await?.into_iter().map(Into::into).collect())
}

pub async fn item(id: i64) -> Result<Option<Item>, HostError> {
    Ok(wit::library::get_item(id).await?.map(Into::into))
}

pub async fn search(query: &str, library: Option<&str>) -> Result<Vec<Item>, HostError> {
    let items = wit::library::search(query.into(), library.map(String::from)).await?;
    Ok(items.into_iter().map(Into::into).collect())
}

pub async fn find_titles(library: &str, query: &str) -> Result<Vec<Title>, HostError> {
    let titles = wit::library::find_titles(library.into(), query.into()).await?;
    Ok(titles.into_iter().map(Into::into).collect())
}

pub async fn user(id: i64) -> Result<Option<Account>, HostError> {
    let user = wit::users::get(id).await?;
    Ok(user.map(|u| Account { user: User::from_id(u.id), username: u.username, admin: u.admin }))
}

pub async fn request_title(user: i64, r: NewRequest) -> Result<Requested, HostError> {
    Ok(wit::users::request_title(user, r.into()).await?.into())
}

pub async fn get_request(id: i64) -> Result<Option<Requested>, HostError> {
    Ok(wit::users::get_request(id).await?.map(Into::into))
}

pub async fn decide_request(user: i64, id: i64, approve: bool) -> Result<Requested, HostError> {
    Ok(wit::users::decide_request(user, id, approve).await?.into())
}

pub async fn create_invite(user: i64, i: NewInvite) -> Result<Invite, HostError> {
    let invite = wit::users::NewInvite {
        label: i.label,
        max_uses: i.max_uses,
        hours: i.hours,
        scope: i.scope.map(|s| s.to_string()),
    };
    let made = wit::users::create_invite(user, invite).await?;
    Ok(made.into())
}

pub async fn link_url(identity: Identity) -> Result<String, HostError> {
    wit::accounts::link_url(identity.into()).await.map_err(Into::into)
}

pub async fn user_of(identity: &str) -> Result<Option<User>, HostError> {
    Ok(wit::accounts::user_of(identity.into()).await?.map(User::from_id))
}

pub async fn identity_of(user: User) -> Result<Option<Identity>, HostError> {
    let identity = wit::accounts::identity_of(user.id()).await?;
    Ok(identity.map(Into::into))
}

pub async fn unlink(user: User) -> Result<(), HostError> {
    wit::accounts::unlink(user.id()).await.map_err(Into::into)
}
