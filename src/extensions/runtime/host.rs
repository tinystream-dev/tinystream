// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions can call. Every capability is checked against what the admin approved.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll};
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::{Map, Value};
use tokio::io::AsyncWrite;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use url::Url;
use wasmtime::component::{Accessor, HasData, ResourceTable};
use wasmtime::{StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::cli::{IsTerminal, StdoutStream};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use super::bindings::cobia::ext::library::{LibraryInfo, Title};
use super::bindings::cobia::ext::types::Error;
use super::bindings::cobia::ext::users::{Invite, NewInvite, NewRequest, Request};
use super::bindings::cobia::ext::{
    accounts, forms, http, library, log, server, store, timers, types, ui, users, views, websocket,
};
use super::{Call, Env, net};
use crate::extensions::links::{self, Identity};
use crate::extensions::logs::{Level, Logs};
use crate::extensions::manifest::{Capabilities, host_matches};
use crate::extensions::store as kv;

const MOST_TIMERS: usize = 256;
const SHORTEST_TIMER: u64 = 10;

/// What extensions reach in the rest of Cobia.
pub trait Backend: Send + Sync + 'static {
    fn public_url(&self) -> Option<String>;

    fn libraries(&self) -> Vec<LibraryInfo>;

    fn find_titles<'a>(&'a self, library: &'a str, query: &'a str) -> BoxFuture<'a, Result<Vec<Title>, Error>>;

    fn request(&self, user: i64, request: NewRequest) -> BoxFuture<'_, Result<Request, Error>>;

    fn invite(&self, user: i64, invite: NewInvite) -> BoxFuture<'_, Result<Invite, Error>>;

    fn get_request(&self, id: i64) -> BoxFuture<'_, Result<Option<Request>, Error>>;

    fn decide(&self, user: i64, id: i64, approve: bool) -> BoxFuture<'_, Result<Request, Error>>;

    /// Tells the clients showing `extension`'s section in `user`'s settings, or in everyone's, to
    /// ask for it again.
    fn view_changed(&self, extension: &str, user: Option<i64>);
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!("database error in an extension call: {e}");
        Error::Failed("database error, see the server log".into())
    }
}

impl From<crate::error::ApiError> for Error {
    fn from(e: crate::error::ApiError) -> Self {
        use axum::http::StatusCode;

        match e.status {
            StatusCode::NOT_FOUND => Error::NotFound(e.message),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Error::Denied(e.message),
            s if s.is_client_error() => Error::Refused(e.message),
            _ => Error::Failed(e.message),
        }
    }
}

/// One instance's view of the server, shared by its host calls.
pub struct Context {
    pub id: String,
    pub approved: Capabilities,
    pub env: Arc<Env>,
    pub logs: Logs,
    pub calls: mpsc::UnboundedSender<Call>,
    pub http: reqwest::Client,
    /// The approved hosts, with `setting:` ones replaced by what's in those settings.
    pub http_hosts: Arc<Vec<String>>,
    pub websocket_hosts: Vec<String>,
    pub sockets: Mutex<HashMap<u64, Option<net::Socket>>>,
    next_socket: AtomicU64,
}

impl Context {
    pub fn new(
        id: &str,
        approved: Capabilities,
        settings: &Map<String, Value>,
        env: Arc<Env>,
        logs: Logs,
        calls: mpsc::UnboundedSender<Call>,
    ) -> anyhow::Result<Self> {
        let http_hosts = Arc::new(resolve(&approved.http, settings));
        let websocket_hosts = resolve(&approved.websocket, settings);
        let http = net::client(http_hosts.clone())?;

        Ok(Self {
            id: id.to_string(),
            approved,
            env,
            logs,
            calls,
            http,
            http_hosts,
            websocket_hosts,
            sockets: Mutex::new(HashMap::new()),
            next_socket: AtomicU64::new(1),
        })
    }

    pub fn log(&self, level: Level, message: impl Into<String>) {
        self.logs.write(&self.id, level, message);
    }

    fn allow(&self, capability: &str) -> Result<(), Error> {
        if self.approved.has(capability) {
            Ok(())
        } else {
            Err(Error::Denied(format!("this extension wasn't allowed `{capability}`")))
        }
    }

    fn allow_user(&self, operation: &str) -> Result<(), Error> {
        if self.approved.users.iter().any(|o| o == operation) {
            Ok(())
        } else {
            Err(Error::Denied(format!("this extension wasn't allowed to {operation} as a user")))
        }
    }

    pub fn next_socket(&self) -> u64 {
        self.next_socket.fetch_add(1, Ordering::Relaxed)
    }

    fn shutdown(&self) {
        for (_, socket) in self.sockets.lock().unwrap_or_else(|e| e.into_inner()).drain() {
            if let Some(socket) = socket {
                socket.abort();
            }
        }
    }
}

/// `setting:<name>` becomes the host in that setting, which is either a URL or a bare host.
fn resolve(patterns: &[String], settings: &Map<String, Value>) -> Vec<String> {
    patterns
        .iter()
        .filter_map(|p| match p.strip_prefix("setting:") {
            Some(name) => {
                let value = settings.get(name)?.as_str()?.trim();
                let host = match Url::parse(value) {
                    Ok(url) => url.host_str()?.to_string(),
                    Err(_) => value.split(['/', ':']).next()?.to_string(),
                };
                (!host.is_empty()).then_some(host)
            },
            None => Some(p.clone()),
        })
        .collect()
}

pub fn allowed(hosts: &[String], url: &Url) -> bool {
    url.host_str().is_some_and(|host| hosts.iter().any(|p| host_matches(p, host.trim_matches(['[', ']']))))
}

/// The store's data: WASI's sandbox, the limits, and the host context.
pub struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    pub limits: StoreLimits,
    pub host: Arc<Context>,
    timers: HashMap<String, AbortHandle>,
}

impl State {
    pub fn new(host: Arc<Context>, memory: usize) -> Self {
        let wasi = WasiCtxBuilder::new()
            .stdout(Output { host: host.clone(), level: Level::Info })
            .stderr(Output { host: host.clone(), level: Level::Warn })
            .allow_tcp(false)
            .allow_udp(false)
            .allow_ip_name_lookup(false)
            .build();

        Self {
            wasi,
            table: ResourceTable::new(),
            limits: StoreLimitsBuilder::new().memory_size(memory).trap_on_grow_failure(true).build(),
            host,
            timers: HashMap::new(),
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        for (_, timer) in self.timers.drain() {
            timer.abort();
        }
        self.host.shutdown();
    }
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView { ctx: &mut self.wasi, table: &mut self.table }
    }
}

/// Puts what the extension prints into its log, a line at a time.
struct Output {
    host: Arc<Context>,
    level: Level,
}

impl IsTerminal for Output {
    fn is_terminal(&self) -> bool {
        false
    }
}

impl StdoutStream for Output {
    fn async_stream(&self) -> Box<dyn AsyncWrite + Send + Sync> {
        Box::new(Lines { host: self.host.clone(), level: self.level, buffer: Vec::new() })
    }
}

struct Lines {
    host: Arc<Context>,
    level: Level,
    buffer: Vec<u8>,
}

impl Lines {
    fn flush_lines(&mut self, all: bool) {
        while let Some(end) = self.buffer.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            self.host.log(self.level, String::from_utf8_lossy(&line).trim_end());
        }

        if all && !self.buffer.is_empty() || self.buffer.len() > 4096 {
            let rest = std::mem::take(&mut self.buffer);
            self.host.log(self.level, String::from_utf8_lossy(&rest).trim_end());
        }
    }
}

impl AsyncWrite for Lines {
    fn poll_write(mut self: Pin<&mut Self>, _: &mut TaskContext<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        self.buffer.extend_from_slice(buf);
        self.flush_lines(false);
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut TaskContext<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, _: &mut TaskContext<'_>) -> Poll<std::io::Result<()>> {
        self.flush_lines(true);
        Poll::Ready(Ok(()))
    }
}

impl Drop for Lines {
    fn drop(&mut self) {
        self.flush_lines(true);
    }
}

/// Marks the host functions that need the store, which are given an `Accessor`.
pub struct Ext;

impl HasData for Ext {
    type Data<'a> = &'a mut State;
}

fn context(accessor: &Accessor<State, Ext>) -> Arc<Context> {
    accessor.with(|mut access| access.get().host.clone())
}

impl types::Host for State {}

impl forms::Host for State {}

impl ui::Host for State {}

impl log::Host for State {
    fn write(&mut self, level: log::Level, message: String) {
        let level = match level {
            log::Level::Debug => Level::Debug,
            log::Level::Info => Level::Info,
            log::Level::Warn => Level::Warn,
            log::Level::Error => Level::Error,
        };
        self.host.log(level, message);
    }
}

impl server::Host for State {
    fn public_url(&mut self) -> Option<String> {
        self.host.env.backend.public_url()
    }

    fn version(&mut self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }
}

impl views::Host for State {
    fn changed(&mut self, user: Option<i64>) {
        self.host.env.backend.view_changed(&self.host.id, user);
    }
}

impl timers::Host for State {
    fn set(&mut self, name: String, delay_ms: u64, every_ms: Option<u64>) {
        self.timers.retain(|_, timer| !timer.is_finished());

        if let Some(old) = self.timers.remove(&name) {
            old.abort();
        }

        if self.timers.len() >= MOST_TIMERS {
            self.host.log(Level::Warn, format!("can't set timer {name:?}: an extension has at most {MOST_TIMERS}"));
            return;
        }

        let calls = self.host.calls.clone();
        let fired = name.clone();
        let delay = Duration::from_millis(delay_ms);
        let every = every_ms.map(|ms| Duration::from_millis(ms.max(SHORTEST_TIMER)));

        let task = tokio::spawn(async move {
            tokio::time::sleep(delay).await;

            loop {
                if calls.send(Call::Fired(fired.clone())).is_err() {
                    return;
                }
                match every {
                    Some(every) => tokio::time::sleep(every).await,
                    None => return,
                }
            }
        });

        self.timers.insert(name, task.abort_handle());
    }

    fn cancel(&mut self, name: String) {
        if let Some(timer) = self.timers.remove(&name) {
            timer.abort();
        }
    }
}

impl timers::HostWithStore<State> for Ext {
    async fn sleep(_: &Accessor<State, Self>, ms: u64) {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
}

impl http::Host for State {}

impl http::HostWithStore<State> for Ext {
    async fn send(accessor: &Accessor<State, Self>, request: http::Request) -> Result<http::Response, Error> {
        let host = context(accessor);
        host.allow("http")?;
        net::send(&host, request).await
    }
}

impl websocket::Host for State {}

impl websocket::HostWithStore<State> for Ext {
    async fn connect(
        accessor: &Accessor<State, Self>,
        url: String,
        headers: Vec<(String, String)>,
    ) -> Result<websocket::Socket, Error> {
        let host = context(accessor);
        host.allow("websocket")?;
        net::connect(&host, &url, headers).await
    }

    async fn send(
        accessor: &Accessor<State, Self>,
        socket: websocket::Socket,
        message: websocket::Message,
    ) -> Result<(), Error> {
        net::send_message(&context(accessor), socket, net::Outgoing::Message(message)).await
    }

    async fn close(
        accessor: &Accessor<State, Self>,
        socket: websocket::Socket,
        code: u16,
        reason: String,
    ) -> Result<(), Error> {
        net::send_message(&context(accessor), socket, net::Outgoing::Close(code, reason)).await
    }
}

impl store::Host for State {}

impl store::HostWithStore<State> for Ext {
    async fn get(accessor: &Accessor<State, Self>, key: String) -> Result<Option<Vec<u8>>, Error> {
        let host = context(accessor);
        host.allow("store")?;
        Ok(kv::get(&host.env.db, &host.id, &key).await?)
    }

    async fn set(accessor: &Accessor<State, Self>, key: String, value: Vec<u8>) -> Result<(), Error> {
        let host = context(accessor);
        host.allow("store")?;
        kv::set(&host.env.db, &host.id, &key, &value).await.map_err(|e| match e {
            kv::Error::Refused(m) => Error::Refused(m),
            kv::Error::Database(e) => e.into(),
        })
    }

    async fn delete(accessor: &Accessor<State, Self>, key: String) -> Result<(), Error> {
        let host = context(accessor);
        host.allow("store")?;
        Ok(kv::delete(&host.env.db, &host.id, &key).await?)
    }

    async fn keys(accessor: &Accessor<State, Self>, prefix: String) -> Result<Vec<String>, Error> {
        let host = context(accessor);
        host.allow("store")?;
        Ok(kv::keys(&host.env.db, &host.id, &prefix).await?)
    }
}

impl library::Host for State {}

type ItemRow =
    (i64, String, String, String, Option<i64>, Option<String>, Option<String>, Option<String>, Option<String>);

macro_rules! items {
    ($rest:literal) => {
        concat!("SELECT id, library, kind, title, year, overview, poster, provider, provider_id FROM items ", $rest)
    };
}

fn provider(name: &str) -> Option<library::Provider> {
    match name {
        "anilist" => Some(library::Provider::Anilist),
        "tmdb" => Some(library::Provider::Tmdb),
        _ => None,
    }
}

fn item((id, library, kind, title, year, overview, poster, provider_name, provider_id): ItemRow) -> library::Item {
    library::Item {
        id,
        library,
        kind: if kind == "movie" { library::ItemKind::Movie } else { library::ItemKind::Show },
        title,
        year: year.and_then(|y| i32::try_from(y).ok()),
        overview,
        poster: poster.filter(|p| p.starts_with("http")),
        provider: provider_name.as_deref().and_then(provider),
        provider_id,
    }
}

impl library::HostWithStore<State> for Ext {
    async fn libraries(accessor: &Accessor<State, Self>) -> Result<Vec<LibraryInfo>, Error> {
        let host = context(accessor);
        host.allow("library")?;
        Ok(host.env.backend.libraries())
    }

    async fn get_item(accessor: &Accessor<State, Self>, id: i64) -> Result<Option<library::Item>, Error> {
        let host = context(accessor);
        host.allow("library")?;
        let row: Option<ItemRow> = sqlx::query_as(items!("WHERE id = ?")).bind(id).fetch_optional(&host.env.db).await?;
        Ok(row.map(item))
    }

    async fn search(
        accessor: &Accessor<State, Self>,
        query: String,
        library: Option<String>,
    ) -> Result<Vec<library::Item>, Error> {
        let host = context(accessor);
        host.allow("library")?;
        let pattern = format!("%{}%", query.trim().replace(['%', '_'], ""));
        let rows: Vec<ItemRow> = sqlx::query_as(items!(
            "WHERE title LIKE ?1 AND (?2 IS NULL OR library = ?2) ORDER BY title LIKE ?3 DESC, length(title), sort_title
             LIMIT 25"
        ))
        .bind(&pattern)
        .bind(library)
        .bind(format!("{}%", query.trim()))
        .fetch_all(&host.env.db)
        .await?;
        Ok(rows.into_iter().map(item).collect())
    }

    async fn find_titles(
        accessor: &Accessor<State, Self>,
        library: String,
        query: String,
    ) -> Result<Vec<Title>, Error> {
        let host = context(accessor);
        host.allow("library")?;
        host.env.backend.find_titles(&library, &query).await
    }
}

impl users::Host for State {}

impl users::HostWithStore<State> for Ext {
    async fn get(accessor: &Accessor<State, Self>, user: i64) -> Result<Option<users::User>, Error> {
        let host = context(accessor);
        if !host.approved.has("users") && !host.approved.accounts {
            return Err(Error::Denied("this extension wasn't allowed `users` or `accounts`".into()));
        }
        let row: Option<(i64, String, bool)> = sqlx::query_as("SELECT id, username, is_admin FROM users WHERE id = ?")
            .bind(user)
            .fetch_optional(&host.env.db)
            .await?;
        Ok(row.map(|(id, username, admin)| users::User { id, username, admin }))
    }

    async fn request_title(accessor: &Accessor<State, Self>, user: i64, request: NewRequest) -> Result<Request, Error> {
        let host = context(accessor);
        host.allow_user("request")?;
        host.env.backend.request(user, request).await
    }

    async fn create_invite(accessor: &Accessor<State, Self>, user: i64, invite: NewInvite) -> Result<Invite, Error> {
        let host = context(accessor);
        host.allow_user("invite")?;
        host.env.backend.invite(user, invite).await
    }

    async fn get_request(accessor: &Accessor<State, Self>, id: i64) -> Result<Option<Request>, Error> {
        let host = context(accessor);
        if host.allow_user("request").is_err() {
            host.allow_user("decide")?;
        }
        host.env.backend.get_request(id).await
    }

    async fn decide_request(
        accessor: &Accessor<State, Self>,
        user: i64,
        id: i64,
        approve: bool,
    ) -> Result<Request, Error> {
        let host = context(accessor);
        host.allow_user("decide")?;
        host.env.backend.decide(user, id, approve).await
    }
}

impl accounts::Host for State {}

impl accounts::HostWithStore<State> for Ext {
    async fn link_url(accessor: &Accessor<State, Self>, identity: accounts::Identity) -> Result<String, Error> {
        let host = context(accessor);
        host.allow("accounts")?;

        if identity.id.is_empty()
            || identity.id.len() > 256
            || identity.name.trim().is_empty()
            || identity.name.len() > 256
        {
            return Err(Error::Refused("identities need an ID and a name, each up to 256 bytes".into()));
        }

        let base = host.env.backend.public_url().ok_or_else(|| {
            Error::Refused("Cobia doesn't know the address people open it at; set it in Settings → Network".into())
        })?;
        let code =
            links::code(&host.env.db, &host.id, &Identity { id: identity.id, name: identity.name.trim().into() })
                .await?;
        Ok(format!("{}/link#{code}", base.trim_end_matches('/')))
    }

    async fn user_of(accessor: &Accessor<State, Self>, identity: String) -> Result<Option<i64>, Error> {
        let host = context(accessor);
        host.allow("accounts")?;
        Ok(links::user_of(&host.env.db, &host.id, &identity).await?)
    }

    async fn identity_of(accessor: &Accessor<State, Self>, user: i64) -> Result<Option<accounts::Identity>, Error> {
        let host = context(accessor);
        host.allow("accounts")?;
        let identity = links::identity_of(&host.env.db, &host.id, user).await?;
        Ok(identity.map(|i| accounts::Identity { id: i.id, name: i.name }))
    }

    async fn unlink(accessor: &Accessor<State, Self>, user: i64) -> Result<(), Error> {
        let host = context(accessor);
        host.allow("accounts")?;
        links::unlink(&host.env.db, &host.id, user).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::Secrets;

    struct DummyBackend;

    impl Backend for DummyBackend {
        fn public_url(&self) -> Option<String> {
            None
        }

        fn libraries(&self) -> Vec<LibraryInfo> {
            Vec::new()
        }

        fn find_titles<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<Vec<Title>, Error>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn request(&self, _: i64, _: NewRequest) -> BoxFuture<'_, Result<Request, Error>> {
            Box::pin(async { Err(Error::Refused("no".into())) })
        }

        fn invite(&self, _: i64, _: NewInvite) -> BoxFuture<'_, Result<Invite, Error>> {
            Box::pin(async { Err(Error::Refused("no".into())) })
        }

        fn get_request(&self, _: i64) -> BoxFuture<'_, Result<Option<Request>, Error>> {
            Box::pin(async { Ok(None) })
        }

        fn decide(&self, _: i64, _: i64, _: bool) -> BoxFuture<'_, Result<Request, Error>> {
            Box::pin(async { Err(Error::Refused("no".into())) })
        }

        fn view_changed(&self, _: &str, _: Option<i64>) {}
    }

    async fn test_state() -> (State, mpsc::UnboundedReceiver<Call>) {
        let (db, key) = crate::secrets::tests::setup().await;
        let secrets = Arc::new(Secrets::open(&key, &db).await.unwrap());
        let dir = key.parent().unwrap().join("extensions");
        let logs = Logs::new(db.clone());
        let env = Arc::new(Env { db, secrets, backend: Arc::new(DummyBackend), dir, maintainers: Vec::new() });
        let (tx, rx) = mpsc::unbounded_channel();
        let ctx = Arc::new(Context::new("test.ext", Capabilities::default(), &Map::new(), env, logs, tx).unwrap());
        (State::new(ctx, 1 << 20), rx)
    }

    #[tokio::test]
    async fn finished_one_shot_timers_are_pruned_before_limit_check() {
        let (mut state, mut rx) = test_state().await;

        for i in 0..MOST_TIMERS {
            timers::Host::set(&mut state, format!("t-{i}"), 0, None);
        }

        for _ in 0..MOST_TIMERS {
            let call = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await.unwrap().unwrap();
            assert!(matches!(call, Call::Fired(_)));
        }

        tokio::time::timeout(Duration::from_secs(2), async {
            while !state.timers.values().all(AbortHandle::is_finished) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();

        timers::Host::set(&mut state, "after".into(), 0, None);
        assert_eq!(state.timers.len(), 1);
        assert!(state.timers.contains_key("after"));

        let call = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await.unwrap().unwrap();
        assert!(matches!(call, Call::Fired(name) if name == "after"));
    }

    #[tokio::test]
    async fn replacing_existing_timer_at_limit_succeeds() {
        let (mut state, mut rx) = test_state().await;

        for i in 0..MOST_TIMERS {
            timers::Host::set(&mut state, format!("t-{i}"), 60_000, None);
        }
        assert_eq!(state.timers.len(), MOST_TIMERS);

        timers::Host::set(&mut state, "overflow".into(), 60_000, None);
        assert!(!state.timers.contains_key("overflow"));
        assert_eq!(state.timers.len(), MOST_TIMERS);

        timers::Host::set(&mut state, "t-0".into(), 0, None);
        assert_eq!(state.timers.len(), MOST_TIMERS);

        let call = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await.unwrap().unwrap();
        assert!(matches!(call, Call::Fired(name) if name == "t-0"));
    }
}
