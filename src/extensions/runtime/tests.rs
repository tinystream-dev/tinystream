// SPDX-License-Identifier: AGPL-3.0-or-later

//! These run `extensions/fixtures/probe.wasm`, built from `extensions/fixtures/probe`, and skip
//! when it isn't built. Its settings name a command to run on start; it writes what happened to its
//! log.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::ws::{Message as WsMessage, WebSocketUpgrade};
use axum::response::{IntoResponse, Redirect};
use axum::routing::get;
use futures::future::BoxFuture;
use serde_json::{Value, json};
use sqlx::SqlitePool;

use super::bindings::cobia::ext::library::{LibraryInfo, Title};
use super::bindings::cobia::ext::types::Error;
use super::bindings::cobia::ext::users::{Invite, NewInvite, NewRequest, Request};
use super::*;
use crate::extensions::fixtures::fixture;
use crate::extensions::{data, links, logs, queue, settings, store};

/// The probe, which every `Test` has.
fn probe() -> &'static [u8] {
    fixture("probe").expect("tests run only with the probe built")
}

#[derive(Default)]
struct Fake {
    /// The views marked stale, by extension and user.
    changed: Mutex<Vec<(String, Option<i64>)>>,
}

impl Backend for Fake {
    fn public_url(&self) -> Option<String> {
        Some("https://cobia.example".into())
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

    fn view_changed(&self, extension: &str, user: Option<i64>) {
        self.changed.lock().unwrap().push((extension.to_string(), user));
    }
}

fn leb(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn with_custom_section(wasm: &[u8], name: &str, data: &[u8]) -> Vec<u8> {
    let mut section = Vec::new();
    leb(name.len(), &mut section);
    section.extend_from_slice(name.as_bytes());
    section.extend_from_slice(data);

    let mut out = wasm.to_vec();
    out.push(0);
    leb(section.len(), &mut out);
    out.extend_from_slice(&section);
    out
}

/// Adds a manifest to the end of a component, where a custom section can go.
fn with_manifest(wasm: &[u8], manifest: &Value) -> Vec<u8> {
    with_custom_section(wasm, manifest::SECTION, manifest.to_string().as_bytes())
}

fn component_section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    leb(payload.len(), out);
    out.extend_from_slice(payload);
}

fn component_exporting(name: &str) -> Vec<u8> {
    let mut out = b"\0asm\x0d\x00\x01\x00".to_vec();
    component_section(5, &[0x01, 0x01, 0x00], &mut out);

    let mut exports = vec![0x01, 0x00];
    leb(name.len(), &mut exports);
    exports.extend_from_slice(name.as_bytes());
    exports.extend_from_slice(&[0x05, 0x00, 0x00]);
    component_section(11, &exports, &mut out);
    out
}

fn component_importing(name: &str) -> Vec<u8> {
    let mut out = b"\0asm\x0d\x00\x01\x00".to_vec();
    component_section(7, &[0x01, 0x42, 0x00], &mut out);

    let mut imports = vec![0x01, 0x00];
    leb(name.len(), &mut imports);
    imports.extend_from_slice(name.as_bytes());
    imports.extend_from_slice(&[0x05, 0x00]);
    component_section(10, &imports, &mut out);
    out
}

fn manifest(id: &str, capabilities: Value) -> Value {
    json!({"id": id, "name": "Probe", "version": "1.0.0", "capabilities": capabilities})
}

fn everything() -> Value {
    json!({"http": ["127.0.0.1"], "websocket": ["127.0.0.1"], "store": true, "accounts": true})
}

/// An approval of the capabilities in `value`, without any events.
fn caps(value: &Value) -> Approval {
    Approval { capabilities: serde_json::from_value(value.clone()).unwrap(), events: Vec::new() }
}

/// An approval of everything `manifest` asks for.
fn approving(manifest: &Value) -> Approval {
    Manifest::parse(manifest.to_string().as_bytes()).unwrap().approval()
}

struct Test {
    runtime: Runtime,
    backend: Arc<Fake>,
    db: SqlitePool,
    secrets: Arc<Secrets>,
    port: u16,
}

impl Test {
    /// A test, or `None` when the probe isn't built.
    async fn new() -> Option<Self> {
        Self::reviewed_by(Vec::new()).await
    }

    /// A test whose server trusts `maintainers`' signatures.
    async fn reviewed_by(maintainers: Vec<Maintainer>) -> Option<Self> {
        fixture("probe")?;
        let limits = Limits {
            memory: 32 << 20,
            call: Duration::from_secs(2),
            busy: Duration::from_millis(500),
            backoff: Duration::from_millis(10),
            longest_backoff: Duration::from_millis(50),
            retry: Retry {
                first: Duration::from_millis(20),
                longest: Duration::from_millis(50),
                until: Duration::from_millis(300),
            },
        };
        Some(Self::with(limits, maintainers).await)
    }

    async fn with(limits: Limits, maintainers: Vec<Maintainer>) -> Self {
        let (db, key) = crate::secrets::tests::setup().await;
        let secrets = Arc::new(Secrets::open(&key, &db).await.unwrap());
        let dir = key.parent().unwrap().join("extensions");
        let backend = Arc::new(Fake::default());
        let env = Env { db: db.clone(), secrets: secrets.clone(), backend: backend.clone(), dir, maintainers };
        let runtime = Runtime::new(env, limits).unwrap();
        Self { runtime, backend, db, secrets, port: serve().await.port() }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    async fn settings(&self, id: &str, values: Value, secret: &[&str]) {
        settings::save(&self.db, &self.secrets, id, values.as_object().unwrap(), secret).await.unwrap();
    }

    /// Installs the probe as `id`, with every capability it uses approved, after saving `values`.
    async fn probe(&self, id: &str, values: Value) {
        self.settings(id, values, &[]).await;
        let capabilities = everything();
        self.runtime
            .install(with_manifest(probe(), &manifest(id, capabilities.clone())), &caps(&capabilities), false)
            .await
            .unwrap();
    }

    /// Installs the probe as `id` like `probe` does, hooked into `events`.
    async fn hooked(&self, id: &str, values: Value, events: Value) {
        self.settings(id, values, &[]).await;
        let mut manifest = manifest(id, everything());
        manifest["events"] = events;
        self.runtime.install(with_manifest(probe(), &manifest), &approving(&manifest), false).await.unwrap();
    }

    /// A runtime like a restarted server's, on the same database and files.
    fn again(&self) -> Runtime {
        let env = Env {
            db: self.db.clone(),
            secrets: self.secrets.clone(),
            backend: Arc::new(Fake::default()),
            dir: self.runtime.env.dir.clone(),
            maintainers: self.runtime.env.maintainers.clone(),
        };
        Runtime::new(env, self.runtime.limits.clone()).unwrap()
    }

    async fn hear(&self, event: Event) {
        self.runtime.hear(&event).await.unwrap();
    }

    async fn rerun(&self, id: &str, values: Value) {
        self.settings(id, values, &[]).await;
        self.runtime.restart(id).await;
    }

    /// Waits for a line in `id`'s log that contains `needle`, and returns it.
    async fn logged(&self, id: &str, needle: &str) -> String {
        for _ in 0..500 {
            let lines = logs::recent(&self.db, id, 1000).await.unwrap();
            if let Some(line) = lines.iter().rev().find(|l| l.message.contains(needle)) {
                return line.message.clone();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let lines = logs::recent(&self.db, id, 1000).await.unwrap();
        let shown: Vec<&str> = lines.iter().rev().map(|l| l.message.as_str()).collect();
        panic!("{id} never logged {needle:?}; it logged {shown:#?}");
    }

    async fn count(&self, id: &str, needle: &str) -> usize {
        self.lines(id, needle).await.len()
    }

    /// The lines in `id`'s log that contain `needle`, oldest first.
    async fn lines(&self, id: &str, needle: &str) -> Vec<String> {
        let lines = logs::recent(&self.db, id, 1000).await.unwrap();
        lines.into_iter().rev().map(|l| l.message).filter(|m| m.contains(needle)).collect()
    }

    async fn running(&self, id: &str) {
        while self.status(id).await != Status::Running {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn status(&self, id: &str) -> Status {
        self.runtime.status(id).await.unwrap()
    }
}

async fn serve() -> SocketAddr {
    async fn echo(ws: WebSocketUpgrade) -> impl IntoResponse {
        ws.on_upgrade(|mut socket| async move {
            if let Some(Ok(WsMessage::Text(text))) = socket.recv().await {
                let _ = socket.send(WsMessage::Text(text)).await;
            }
            let _ = socket
                .send(WsMessage::Close(Some(axum::extract::ws::CloseFrame { code: 1000, reason: "bye".into() })))
                .await;
        })
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/hello", get(|| async { "hi" }))
        .route(
            "/away",
            get(move || async move { Redirect::temporary(&format!("http://localhost:{}/hello", addr.port())) }),
        )
        .route("/ws", get(echo));

    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    addr
}

#[tokio::test]
async fn starts_an_installed_extension() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({})).await;

    t.logged("test.probe", "started").await;
    assert_eq!(t.status("test.probe").await, Status::Running);
}

#[tokio::test]
async fn refuses_what_it_cant_run() {
    let Some(t) = Test::new().await else { return };
    let approve = caps(&everything());

    let e = t.runtime.install(probe().to_vec(), &approve, false).await.unwrap_err();
    assert!(e.to_string().contains("no manifest"), "{e}");

    let module = b"\0asm\x01\0\0\0".to_vec();
    let e = t.runtime.install(module, &approve, false).await.unwrap_err();
    assert!(e.to_string().contains("not a component"), "{e}");

    let e = t
        .runtime
        .install(with_manifest(probe(), &manifest("test.probe", json!({"telepathy": true}))), &approve, false)
        .await;
    assert!(e.unwrap_err().to_string().contains("telepathy"));

    // The probe uses the store and account linking, so its manifest has to ask for them.
    let wanting = json!({"http": ["127.0.0.1"], "websocket": ["127.0.0.1"]});
    let e =
        t.runtime.install(with_manifest(probe(), &manifest("test.probe", wanting)), &approve, false).await.unwrap_err();
    assert!(e.to_string().contains("doesn't ask for: accounts, store"), "{e}");
}

#[tokio::test]
async fn waits_for_approval() {
    let Some(t) = Test::new().await else { return };
    let wanted = everything();
    let approved = Approval {
        capabilities: Capabilities { store: true, accounts: true, ..Default::default() },
        events: Vec::new(),
    };
    t.runtime.install(with_manifest(probe(), &manifest("test.probe", wanted)), &approved, false).await.unwrap();

    let Status::NeedsApproval(missing) = t.status("test.probe").await else { panic!() };
    assert_eq!(missing, ["connect to 127.0.0.1", "keep connections open to 127.0.0.1"]);
}

#[tokio::test]
async fn reaches_only_approved_hosts() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "http", "url": t.url("/hello")})).await;
    t.logged("test.probe", "status 200 hi").await;

    let elsewhere = t.url("/hello").replace("127.0.0.1", "localhost");
    t.rerun("test.probe", json!({"run": "http", "url": elsewhere})).await;
    let line = t.logged("test.probe", "couldn't start").await;
    assert!(line.contains("denied: this extension wasn't allowed to reach localhost"), "{line}");

    // A redirect to a host it can't reach comes back as it is.
    t.rerun("test.probe", json!({"run": "http", "url": t.url("/away")})).await;
    t.logged("test.probe", "status 307").await;
}

#[tokio::test]
async fn setting_hosts_follow_the_setting() {
    let Some(t) = Test::new().await else { return };
    let capabilities = json!({"http": ["setting:server"], "websocket": ["127.0.0.1"], "store": true, "accounts": true});
    t.settings(
        "test.probe",
        json!({"server": format!("http://127.0.0.1:{}", t.port), "run": "http", "url": t.url("/hello")}),
        &[],
    )
    .await;
    t.runtime
        .install(with_manifest(probe(), &manifest("test.probe", capabilities.clone())), &caps(&capabilities), false)
        .await
        .unwrap();
    t.logged("test.probe", "status 200 hi").await;

    t.rerun("test.probe", json!({"server": "https://ntfy.example"})).await;
    let line = t.logged("test.probe", "couldn't start").await;
    assert!(line.contains("wasn't allowed to reach 127.0.0.1"), "{line}");
}

#[tokio::test]
async fn stores_are_separate() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.one", json!({"run": "store", "value": "mine"})).await;
    t.logged("test.one", "keys probe/value").await;

    t.probe("test.two", json!({"run": "read"})).await;
    t.logged("test.two", "value none").await;

    t.rerun("test.one", json!({"run": "read"})).await;
    t.logged("test.one", "value mine").await;
}

#[tokio::test]
async fn a_loop_is_interrupted() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "count", "then": "loop"})).await;

    t.logged("test.probe", "crashed: it ran too long without pausing").await;
    t.logged("test.probe", "started 2").await;
}

#[tokio::test]
async fn a_trap_gets_a_fresh_instance() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "count", "then": "trap"})).await;

    t.logged("test.probe", "panicked at").await;
    t.logged("test.probe", "crashed: it panicked").await;
    t.logged("test.probe", "started 2").await;
    while t.status("test.probe").await != Status::Running {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn memory_is_capped() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "count", "then": "grow"})).await;

    t.logged("test.probe", "crashed: it used more memory than it may").await;
    t.logged("test.probe", "started 2").await;
    assert!(t.count("test.probe", "holding 40 MiB").await == 0);
}

#[tokio::test]
async fn a_failed_start_waits_for_new_settings() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "fail"})).await;

    t.logged("test.probe", "couldn't start: asked to").await;
    assert_eq!(t.status("test.probe").await, Status::Failed("asked to".into()));

    t.rerun("test.probe", json!({"run": "nothing"})).await;
    t.logged("test.probe", "started").await;
    assert_eq!(t.status("test.probe").await, Status::Running);
}

#[tokio::test]
async fn timers_fire() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "tick"})).await;

    t.logged("test.probe", "tick").await;
    while t.count("test.probe", "tick").await < 3 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn stopping_stops_its_timers() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "tick"})).await;
    t.logged("test.probe", "tick").await;

    t.runtime.stop("test.probe").await;
    assert!(t.runtime.status("test.probe").await.is_none());
    tokio::time::sleep(Duration::from_millis(100)).await;
    let ticks = t.count("test.probe", "tick").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(t.count("test.probe", "tick").await, ticks);
}

#[tokio::test]
async fn sleeps_without_blocking() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "sleep"})).await;
    t.logged("test.probe", "slept").await;
}

#[tokio::test]
async fn talks_over_websockets() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "socket", "url": t.url("/ws").replace("http", "ws")})).await;

    t.logged("test.probe", "got hello").await;
    t.logged("test.probe", "closed 1000").await;
}

#[tokio::test]
async fn links_accounts() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "link"})).await;

    let url = t.logged("test.probe", "https://cobia.example/link#").await;
    let code = url.rsplit('#').next().unwrap();
    let user: i64 = sqlx::query_scalar(
        "INSERT INTO users (handle, username, password_hash, created_at) VALUES ('h', 'alice', '', 0) RETURNING id",
    )
    .fetch_one(&t.db)
    .await
    .unwrap();
    assert_eq!(links::confirm(&t.db, code, user).await.unwrap().as_deref(), Some("test.probe"));

    t.rerun("test.probe", json!({"run": "linked"})).await;
    t.logged("test.probe", &format!("linked Some({user})")).await;
}

#[tokio::test]
async fn hands_secrets_to_the_extension_only() {
    let Some(t) = Test::new().await else { return };
    t.settings("test.probe", json!({"token": "hunter2"}), &["token"]).await;
    t.probe("test.probe", json!({"run": "settings"})).await;

    let line = t.logged("test.probe", "hunter2").await;
    assert!(line.contains(r#""run":"settings""#), "{line}");
    let shown = settings::shown(&t.db, &t.secrets, "test.probe").await.unwrap();
    assert!(!Value::Object(shown.values).to_string().contains("hunter2"));
}

#[tokio::test]
async fn compiles_once() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({})).await;
    t.logged("test.probe", "started").await;

    let compiled: Vec<_> = std::fs::read_dir(&t.runtime.env.dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "cwasm"))
        .collect();
    assert_eq!(compiled.len(), 1);

    t.runtime.start("test.probe").await;
    while t.count("test.probe", "started").await < 2 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(t.status("test.probe").await, Status::Running);
}

fn imported(item: i64, episode: u32) -> Event {
    Event::Imported {
        library: "Anime".into(),
        show: "Frieren".into(),
        item_id: Some(item),
        episodes: vec![(1, episode)],
    }
}

#[tokio::test]
async fn hands_events_to_the_extensions_that_hook_into_them() {
    let Some(t) = Test::new().await else { return };
    t.hooked("test.one", json!({}), json!([{"type": "imported"}])).await;
    t.hooked("test.two", json!({}), json!([{"type": "imported"}, {"type": "scan-started"}])).await;
    t.probe("test.none", json!({})).await;

    t.hear(imported(1, 1)).await;
    t.hear(Event::ScanStarted { library: "Anime".into() }).await;
    t.hear(Event::DownloadsChanged).await;

    t.logged("test.one", "handled 1: imported Frieren 1x1").await;
    t.logged("test.two", "handled 1: imported Frieren 1x1").await;
    t.logged("test.two", "handled 1: scan-started Anime").await;
    t.logged("test.none", "started").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(t.count("test.one", "scan-started").await, 0);
    assert_eq!(t.count("test.none", "handled").await, 0);
}

#[tokio::test]
async fn refuses_events_it_cant_handle() {
    let Some(t) = Test::new().await else { return };
    let mut wanting = manifest("test.probe", everything());
    wanting["events"] = json!([{"type": "imported", "batch": {"by": "item", "quiet": "1m", "at_most": "1m"}}]);
    t.runtime.install(with_manifest(probe(), &wanting), &approving(&wanting), false).await.unwrap();

    wanting["events"] = json!([{"type": "imported", "batch": {"by": "episodes", "quiet": "1m", "at_most": "1m"}}]);
    let e = t.runtime.install(with_manifest(probe(), &wanting), &caps(&everything()), false).await.unwrap_err();
    assert!(e.to_string().contains("can only be batched by"), "{e}");
}

#[tokio::test]
async fn events_wait_while_it_doesnt_run() {
    let Some(t) = Test::new().await else { return };
    t.hooked("test.probe", json!({}), json!([{"type": "imported"}])).await;
    t.logged("test.probe", "started").await;

    t.runtime.stop("test.probe").await;
    for episode in 1..=3 {
        t.hear(imported(1, episode)).await;
    }

    let again = t.again();
    again.start_all().await;
    t.logged("test.probe", "1x3").await;
    let handled = t.lines("test.probe", "handled").await;
    assert_eq!(handled.len(), 3);
    assert!(handled[0].ends_with("1x1") && handled[1].ends_with("1x2"), "{handled:?}");
}

#[tokio::test]
async fn failed_events_come_again() {
    let Some(t) = Test::new().await else { return };
    t.hooked("test.probe", json!({"events": "fail-once"}), json!([{"type": "imported"}])).await;
    t.hear(imported(1, 1)).await;

    t.logged("test.probe", "an event failed, and will be tried again: asked to, once").await;
    t.logged("test.probe", "handled 1: imported Frieren 1x1").await;
    assert!(queue::failures(&t.db, "test.probe").await.unwrap().is_empty());
}

#[tokio::test]
async fn events_that_keep_failing_wait_on_the_failed_list() {
    let Some(t) = Test::new().await else { return };
    t.hooked("test.probe", json!({"events": "fail"}), json!([{"type": "imported"}])).await;
    t.hear(imported(1, 1)).await;

    t.logged("test.probe", "kept failing, so it's on the failed list: asked to").await;
    let failed = queue::failures(&t.db, "test.probe").await.unwrap();
    assert_eq!(failed.len(), 1);
    assert!(failed[0].attempts > 2, "{failed:?}");
    assert!(failed[0].kind == queue::Kind::Event && failed[0].failed_at > failed[0].created_at);
    assert_eq!(failed[0].items[0]["show"], "Frieren");

    t.rerun("test.probe", json!({"events": null})).await;
    assert!(t.runtime.retry("test.probe", failed[0].id).await.unwrap());
    t.logged("test.probe", "handled 1: imported Frieren 1x1").await;
    assert!(!t.runtime.retry("test.probe", failed[0].id).await.unwrap());
}

#[tokio::test]
async fn a_crash_while_handling_is_a_failure() {
    let Some(t) = Test::new().await else { return };
    t.hooked("test.probe", json!({"events": "trap"}), json!([{"type": "imported"}])).await;
    t.hear(imported(1, 1)).await;

    t.logged("test.probe", "crashed: it panicked").await;
    t.logged("test.probe", "an event failed, and will be tried again: it crashed").await;
}

#[tokio::test]
async fn batches_a_season_into_one_call() {
    let Some(t) = Test::new().await else { return };
    let batch = json!({"by": "item", "quiet": "300ms", "at_most": "10s"});
    t.hooked("test.probe", json!({}), json!([{"type": "imported", "batch": batch}])).await;
    t.running("test.probe").await;

    for episode in 1..=12 {
        t.hear(imported(1, episode)).await;
    }
    t.hear(imported(2, 1)).await;

    let line = t.logged("test.probe", "handled 12").await;
    assert!(line.ends_with("1x11, 1x12".replace(", ", "; imported Frieren ").as_str()), "{line}");
    t.logged("test.probe", "handled 1").await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(t.count("test.probe", "handled").await, 2);
}

#[tokio::test]
async fn batches_wait_at_most_so_long() {
    let Some(t) = Test::new().await else { return };
    let batch = json!({"by": "show", "quiet": "300ms", "at_most": "500ms"});
    t.hooked("test.probe", json!({}), json!([{"type": "imported", "batch": batch}])).await;
    t.running("test.probe").await;

    for episode in 1..=15 {
        t.hear(imported(1, episode)).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    t.logged("test.probe", "1x15").await;
    let sizes: Vec<usize> = t
        .lines("test.probe", "handled")
        .await
        .iter()
        .map(|l| l["handled ".len()..l.find(':').unwrap()].parse().unwrap())
        .collect();
    assert!(sizes.len() >= 2 && sizes.iter().all(|&n| n < 15), "{sizes:?}");
    assert_eq!(sizes.iter().sum::<usize>(), 15);
}

async fn user(db: &SqlitePool, name: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO users (handle, username, password_hash, created_at) VALUES (?, ?, '', 0) RETURNING id",
    )
    .bind(name)
    .bind(name)
    .fetch_one(db)
    .await
    .unwrap()
}

fn notified(user_id: i64, kind: &str) -> Event {
    let notification = crate::notifications::Notification {
        id: 1,
        kind: kind.into(),
        priority: false,
        title: "Frieren aired".into(),
        body: None,
        image: None,
        link: Some("/watch/1".into()),
        actor: None,
        created_at: 0,
        expires_at: None,
        read_at: None,
    };
    Event::Notified { user_id, notification }
}

fn object(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[tokio::test]
async fn sends_notifications_through_the_channels_people_turned_on() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.ntfy", json!({"notify": "fail-once"})).await;
    t.probe("test.other", json!({})).await;
    let (alice, bob) = (user(&t.db, "alice").await, user(&t.db, "bob").await);

    let form = t.runtime.recipient_form("test.ntfy").await.unwrap();
    assert!(form.len() == 1 && form[0].name == "topic" && form[0].required);

    let refused = |r: Result<(), SaveError>| match r {
        Err(SaveError::Refused(message)) => message,
        other => panic!("{other:?}"),
    };
    let e = refused(t.runtime.save_channel("test.ntfy", alice, &Map::new(), None).await);
    assert!(e.contains("topic is needed"), "{e}");
    let e = refused(t.runtime.save_channel("test.ntfy", alice, &object(json!({"topic": 7})), None).await);
    assert!(e.contains("topic should be text"), "{e}");
    let wrong = ["sometimes".to_string()];
    let e = refused(t.runtime.save_channel("test.ntfy", alice, &object(json!({"topic": "a"})), Some(&wrong)).await);
    assert!(e.contains("sometimes"), "{e}");

    t.runtime.save_channel("test.ntfy", alice, &object(json!({"topic": "alice"})), None).await.unwrap();
    t.runtime.save_channel("test.other", alice, &object(json!({"topic": "elsewhere"})), None).await.unwrap();
    let requests = ["request".to_string()];
    t.runtime.save_channel("test.ntfy", bob, &object(json!({"topic": "bob"})), Some(&requests)).await.unwrap();

    t.hear(notified(alice, "aired")).await;
    t.hear(notified(bob, "aired")).await;

    t.logged("test.ntfy", "a notification failed, and will be tried again: asked to, once").await;
    let line = t.logged("test.ntfy", "sent NotificationKind::Aired to alice").await;
    assert!(line.ends_with(&format!("for {alice}: Frieren aired https://cobia.example/watch/1")), "{line}");
    t.logged("test.other", "to elsewhere").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(t.count("test.ntfy", "to bob").await, 0);
}

#[tokio::test]
async fn settings_follow_the_form() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"run": "fail"})).await;
    t.logged("test.probe", "couldn't start").await;

    // A fresh instance answers while it doesn't run.
    let form = t.runtime.settings_form("test.probe").await.unwrap();
    let names: Vec<&str> = form.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["run", "url", "token", "count", "mode", "per-library"]);
    assert_eq!(form[3].default, Some(json!(1)));

    let refused = |r: Result<(), SaveError>| match r {
        Err(SaveError::Refused(message)) => message,
        other => panic!("{other:?}"),
    };
    let e = refused(t.runtime.save_settings("test.probe", &object(json!({"count": -1}))).await);
    assert!(e.contains("count should be at least 0"), "{e}");
    let e = refused(t.runtime.save_settings("test.probe", &object(json!({"colour": "red"}))).await);
    assert!(e.contains("no setting called colour"), "{e}");

    let values = object(json!({"run": "nothing", "token": "hunter2", "mode": "b"}));
    t.runtime.save_settings("test.probe", &values).await.unwrap();
    t.running("test.probe").await;
    let form = t.runtime.settings_form("test.probe").await.unwrap();
    assert_eq!(form.last().unwrap().name, "started");

    let shown = settings::shown(&t.db, &t.secrets, "test.probe").await.unwrap();
    assert_eq!(shown.secrets.get("token"), Some(&Secret::Set));
    assert!(!Value::Object(shown.values).to_string().contains("hunter2"));

    // A disabled extension still describes its form.
    sqlx::query("UPDATE extensions SET enabled = 0").execute(&t.db).await.unwrap();
    t.runtime.start("test.probe").await;
    assert_eq!(t.status("test.probe").await, Status::Disabled);
    assert_eq!(t.runtime.settings_form("test.probe").await.unwrap().len(), 6);
}

#[tokio::test]
async fn shows_sections_in_peoples_settings() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.one", json!({})).await;
    t.probe("test.two", json!({"view": "broken"})).await;

    assert_eq!(t.runtime.registered(Registry::UserSettings).await, ["test.one", "test.two"]);
    assert_eq!(t.runtime.registered(Registry::Notifier).await, ["test.one", "test.two"]);

    let view = t.runtime.user_view("test.one", 7).await.unwrap();
    assert!(matches!(&view[1].component, ui::Component::Row { detail: Some(d), .. } if d == "7"), "{view:?}");
    let e = t.runtime.user_view("test.two", 7).await.unwrap_err();
    assert!(e.contains("doesn't come before it"), "{e}");

    let reply = t.runtime.act("test.one", 7, "toast", &object(json!({"loud": false}))).await.unwrap();
    assert_eq!(reply, Reply::Toast("hi 7".into()));
    t.logged("test.one", r#"pressed toast with {"loud":false}"#).await;

    let Reply::Replace(view) = t.runtime.act("test.one", 7, "replace", &Map::new()).await.unwrap() else { panic!() };
    assert!(matches!(&view[1].component, ui::Component::Row { detail: Some(d), .. } if d == "8"));
    let e = t.runtime.act("test.one", 7, "explode", &Map::new()).await.unwrap_err();
    assert!(e.contains("no action called explode"), "{e}");

    assert_eq!(t.count("test.two", "pressed").await, 0);

    t.runtime.stop("test.one").await;
    assert!(t.runtime.user_view("test.one", 7).await.unwrap_err().contains("isn't installed"));
}

#[tokio::test]
async fn extensions_mark_their_views_stale() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.one", json!({})).await;

    assert_eq!(t.runtime.act("test.one", 7, "stale", &Map::new()).await.unwrap(), Reply::Refresh);
    let changed = t.backend.changed.lock().unwrap().clone();
    assert_eq!(changed, [("test.one".to_string(), Some(7)), ("test.one".to_string(), None)]);
}

#[tokio::test]
async fn answers_calls_that_finish_after_others() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.one", json!({})).await;

    // A call finishing while another runs mustn't leave the other unheard until the next call.
    let none = Map::new();
    let both = async {
        tokio::join!(t.runtime.act("test.one", 7, "slow", &none), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            t.runtime.act("test.one", 7, "toast", &none).await
        })
    };
    let (slow, fast) = tokio::time::timeout(Duration::from_secs(5), both).await.expect("the slow call went unanswered");
    assert_eq!(fast.unwrap(), Reply::Toast("hi 7".into()));
    assert_eq!(slow.unwrap(), Reply::Toast("slept".into()));
}

/// The probe with `manifest`, signed with the keys made from `seeds`.
fn signed(manifest: &Value, seeds: &[u8]) -> Vec<u8> {
    let mut wasm = with_manifest(probe(), manifest);
    for seed in seeds {
        wasm = signing::sign(&wasm, &signing::key(*seed).0);
    }
    wasm
}

async fn installed_version(db: &SqlitePool, id: &str) -> String {
    let manifest: String =
        sqlx::query_scalar("SELECT manifest FROM extensions WHERE id = ?").bind(id).fetch_one(db).await.unwrap();
    serde_json::from_str::<Manifest>(&manifest).unwrap().version
}

#[tokio::test]
async fn pins_the_author_key_and_asks_before_trusting_another() {
    let Some(t) = Test::new().await else { return };
    let approve = caps(&everything());
    let first = manifest("test.probe", everything());
    let (_, author) = signing::key(1);

    let inspection = t.runtime.inspect(&signed(&first, &[1])).await.unwrap();
    assert_eq!(inspection.author(), Some(author.as_str()));
    assert!(inspection.pinned.is_none() && inspection.installed.is_none() && !inspection.key_changed());
    t.runtime.install(signed(&first, &[1]), &approve, false).await.unwrap();
    assert_eq!(keys::pinned(&t.db, "test.probe").await.unwrap().unwrap().key, author);

    let mut update = first.clone();
    update["version"] = json!("1.1.0");
    let same = t.runtime.inspect(&signed(&update, &[1])).await.unwrap();
    assert_eq!(same.installed.as_deref(), Some("1.0.0"));
    assert!(!same.key_changed());

    // Another key, or none, needs the admin to trust it.
    for other in [signed(&update, &[2]), signed(&update, &[])] {
        assert!(t.runtime.inspect(&other).await.unwrap().key_changed());
        let e = t.runtime.install(other, &approve, false).await.unwrap_err();
        assert!(e.to_string().contains("pinned"), "{e}");
    }
    assert_eq!(installed_version(&t.db, "test.probe").await, "1.0.0");

    t.runtime.install(signed(&update, &[2]), &approve, true).await.unwrap();
    assert_eq!(installed_version(&t.db, "test.probe").await, "1.1.0");
    assert_eq!(keys::pinned(&t.db, "test.probe").await.unwrap().unwrap().key, signing::key(2).1);
    t.running("test.probe").await;
}

#[tokio::test]
async fn pins_authors_not_maintainers() {
    let maintainers = vec![Maintainer { name: "Reviewer".into(), key: signing::key(9).1 }];
    let Some(t) = Test::reviewed_by(maintainers).await else { return };
    let approve = caps(&everything());
    let m = manifest("test.probe", everything());

    let reviewed = t.runtime.inspect(&signed(&m, &[9])).await.unwrap();
    assert_eq!(reviewed.signers.maintainers, ["Reviewer"]);
    assert!(reviewed.author().is_none());
    t.runtime.install(signed(&m, &[9]), &approve, false).await.unwrap();
    assert!(keys::pinned(&t.db, "test.probe").await.unwrap().is_none());

    t.runtime.install(signed(&m, &[1, 9]), &approve, false).await.unwrap();
    assert_eq!(keys::pinned(&t.db, "test.probe").await.unwrap().unwrap().key, signing::key(1).1);
    let signers: String =
        sqlx::query_scalar("SELECT signers FROM extensions WHERE id = 'test.probe'").fetch_one(&t.db).await.unwrap();
    assert_eq!(serde_json::from_str::<Vec<String>>(&signers).unwrap(), [signing::key(1).1, signing::key(9).1]);
}

#[tokio::test]
async fn refuses_extensions_changed_after_signing() {
    let Some(t) = Test::new().await else { return };
    let tampered = signing::custom_section(&signed(&manifest("test.probe", everything()), &[1]), "extra", b"!");

    let e = t.runtime.inspect(&tampered).await.unwrap_err();
    assert!(e.to_string().contains("changed after it was signed"), "{e}");
    assert!(t.runtime.install(tampered, &caps(&everything()), true).await.is_err());
}

#[tokio::test]
async fn updates_ask_only_for_whats_new() {
    let Some(t) = Test::new().await else { return };
    let first = everything();
    t.runtime
        .install(with_manifest(probe(), &manifest("test.probe", first.clone())), &caps(&first), false)
        .await
        .unwrap();

    let mut wider = everything();
    wider["http"] = json!(["127.0.0.1", "localhost"]);
    wider["library"] = json!(true);
    let update = with_manifest(probe(), &manifest("test.probe", wider.clone()));
    let inspection = t.runtime.inspect(&update).await.unwrap();
    assert_eq!(inspection.asks.describe(), ["connect to localhost", "look through your libraries"]);

    t.runtime.install(update, &caps(&wider), false).await.unwrap();
    t.running("test.probe").await;
}

#[tokio::test]
async fn uninstalling_keeps_data_until_its_removed() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({"greeting": "hi"})).await;
    t.running("test.probe").await;
    store::set(&t.db, "test.probe", "count", b"3").await.unwrap();
    let bob = user(&t.db, "bob").await;
    let identity = links::Identity { id: "1".into(), name: "bob#1".into() };
    let code = links::code(&t.db, "test.probe", &identity).await.unwrap();
    links::confirm(&t.db, &code, bob).await.unwrap();

    assert!(t.runtime.uninstall("test.probe").await.unwrap());
    assert!(t.runtime.status("test.probe").await.is_none());
    assert!(!t.runtime.env.dir.join("test.probe.wasm").exists());
    assert_eq!(data::kept(&t.db).await.unwrap(), ["test.probe"]);
    assert!(!t.runtime.uninstall("test.probe").await.unwrap());

    t.probe("test.probe", json!({})).await;
    t.running("test.probe").await;
    assert!(data::kept(&t.db).await.unwrap().is_empty());
    assert!(!data::remove(&t.db, "test.probe").await.unwrap(), "it's installed");
    let shown = settings::shown(&t.db, &t.secrets, "test.probe").await.unwrap();
    assert_eq!(shown.values["greeting"], "hi");
    assert_eq!(store::get(&t.db, "test.probe", "count").await.unwrap().as_deref(), Some(&b"3"[..]));
    assert_eq!(links::identity_of(&t.db, "test.probe", bob).await.unwrap().unwrap().name, "bob#1");

    t.runtime.uninstall("test.probe").await.unwrap();
    assert!(data::remove(&t.db, "test.probe").await.unwrap());
    assert!(data::kept(&t.db).await.unwrap().is_empty());
    assert!(settings::shown(&t.db, &t.secrets, "test.probe").await.unwrap().values.is_empty());
    assert!(store::get(&t.db, "test.probe", "count").await.unwrap().is_none());
    assert!(links::identity_of(&t.db, "test.probe", bob).await.unwrap().is_none());
}

#[tokio::test]
async fn turns_extensions_off_and_on() {
    let Some(t) = Test::new().await else { return };
    t.probe("test.probe", json!({})).await;
    t.running("test.probe").await;

    assert!(t.runtime.set_enabled("test.probe", false).await.unwrap());
    assert_eq!(t.status("test.probe").await, Status::Disabled);
    assert!(t.runtime.set_enabled("test.probe", true).await.unwrap());
    t.running("test.probe").await;
    assert!(!t.runtime.set_enabled("test.nothing", true).await.unwrap());
}

#[tokio::test]
async fn events_need_approval() {
    let Some(t) = Test::new().await else { return };
    let mut hooked = manifest("test.probe", everything());
    hooked["events"] = json!([{"type": "imported"}]);
    t.runtime.install(with_manifest(probe(), &hooked), &caps(&everything()), false).await.unwrap();

    let Status::NeedsApproval(missing) = t.status("test.probe").await else { panic!() };
    assert_eq!(missing, ["hear when something is added to a library"]);
    t.hear(imported(1, 1)).await;
    assert!(queue::next(&t.db, "test.probe", i64::MAX).await.unwrap().is_none(), "it wasn't allowed to hear it");

    t.runtime.install(with_manifest(probe(), &hooked), &approving(&hooked), false).await.unwrap();
    t.running("test.probe").await;
    t.hear(imported(1, 2)).await;
    t.logged("test.probe", "handled").await;
}

#[tokio::test]
async fn updates_ask_for_new_events() {
    let Some(t) = Test::new().await else { return };
    let mut first = manifest("test.probe", everything());
    first["events"] = json!([{"type": "imported"}]);
    t.runtime.install(with_manifest(probe(), &first), &approving(&first), false).await.unwrap();

    let mut update = first.clone();
    update["events"] = json!([{"type": "imported"}, {"type": "request-created"}]);
    let inspection = t.runtime.inspect(&with_manifest(probe(), &update)).await.unwrap();
    assert_eq!(inspection.asks.describe(), ["hear about people's requests, and who made them"]);
}

#[tokio::test]
async fn runs_an_extension_built_with_the_sdk() {
    use crate::extensions::forms::{Choice, Kind};
    use crate::extensions::ui::Component;

    // Built with the SDK from `extensions/fixtures/sdk`.
    let Some(sdk) = fixture("sdk") else { return };
    let Some(t) = Test::new().await else { return };
    let manifest = read_manifest(sdk).unwrap();
    assert_eq!((manifest.id.as_str(), manifest.name.as_str()), ("test.sdk", "SDK probe"));
    assert_eq!(manifest.capabilities.http, ["setting:server"]);
    let batch = manifest.subscription("imported").unwrap().batch.clone().unwrap();
    assert_eq!((batch.by.as_str(), batch.quiet.as_str(), batch.at_most.as_str()), ("item", "200ms", "2s"));
    assert!(manifest.subscription("request-created").unwrap().batch.is_none());

    t.settings("test.sdk", json!({"server": t.url("/")}), &[]).await;
    t.settings("test.sdk", json!({"token": "hunter2"}), &["token"]).await;
    t.runtime.install(sdk.to_vec(), &manifest.approval(), false).await.unwrap();

    t.logged("test.sdk", "started 1 with a token: true, mode None").await;
    t.logged("test.sdk", "got hello").await;
    t.logged("test.sdk", "closed 1000 bye").await;
    t.logged("test.sdk", "fired tick").await;
    // Tasks spawned in `start` and in a message's call keep going after the call returned, and
    // the timer's call wakes the one `start` spawned.
    t.logged("test.sdk", "the gate opened").await;
    t.logged("test.sdk", "slept after the message").await;
    for registry in [Registry::EventHook, Registry::Notifier, Registry::Settings, Registry::UserSettings] {
        assert_eq!(t.runtime.registered(registry).await, ["test.sdk"], "{registry:?}");
    }

    let form = t.runtime.settings_form("test.sdk").await.unwrap();
    assert_eq!((form[0].name.as_str(), form[0].kind.clone(), form[0].required), ("server", Kind::Url, true));
    assert_eq!(form[0].help.as_deref(), Some("Where its HTTP requests and WebSocket connections go."));
    assert_eq!(form[1].kind, Kind::Secret);
    let modes = vec![
        Choice { value: "quiet".into(), label: "Quiet".into() },
        Choice { value: "loud".into(), label: "Loud".into() },
    ];
    assert_eq!((form[2].kind.clone(), form[2].required), (Kind::Select(modes), false));

    for number in [1, 2] {
        t.hear(Event::Imported {
            library: "Anime".into(),
            show: "Frieren".into(),
            item_id: Some(1),
            episodes: vec![(1, number)],
        })
        .await;
    }
    t.logged("test.sdk", "imported Frieren 1,2").await;

    let alice = user(&t.db, "alice").await;
    assert_eq!(t.runtime.recipient_form("test.sdk").await.unwrap()[0].name, "name");
    t.runtime.save_channel("test.sdk", alice, &object(json!({"name": "hello"})), None).await.unwrap();
    t.hear(notified(alice, "aired")).await;
    t.logged("test.sdk", &format!("sent Aired Frieren aired to hello for {alice}: hi")).await;

    let view = t.runtime.user_view("test.sdk", alice).await.unwrap();
    let Component::Button { action, .. } = &view[2].component else { panic!("{view:?}") };
    assert_eq!((view[2].parent, action.as_str()), (Some(1), "greet:[\"ada\"]"));
    let reply = t.runtime.act("test.sdk", alice, action, &Map::new()).await.unwrap();
    assert_eq!(reply, Reply::Toast(format!("hi ada from {alice}")));
    let reply = t.runtime.act("test.sdk", alice, "count", &object(json!({"loud": true}))).await.unwrap();
    assert_eq!(reply, Reply::Toast("loud: true".into()));
    assert_eq!(*t.backend.changed.lock().unwrap(), [("test.sdk".to_string(), Some(alice))]);
    let e = t.runtime.act("test.sdk", alice, "explode", &Map::new()).await.unwrap_err();
    assert!(e.contains("no action called explode"), "{e}");

    t.rerun("test.sdk", json!({"mode": "loud"})).await;
    t.logged("test.sdk", "started 2 with a token: true, mode Some(\"loud\")").await;
}

#[test]
fn concurrent_write_atomically_leaves_no_partial_files() {
    use std::sync::Barrier;

    let dir = std::env::temp_dir().join(format!("tinystream-atomic-write-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("ext@0123456789abcdef@0123456789abcdef.cwasm");

    let threads = 8;
    let barrier = Arc::new(Barrier::new(threads));
    let payloads: Vec<Vec<u8>> = (0..threads).map(|i| vec![b'a' + (i as u8); 4096]).collect();

    std::thread::scope(|s| {
        for payload in &payloads {
            let barrier = Arc::clone(&barrier);
            let target = target.clone();
            s.spawn(move || {
                barrier.wait();
                for _ in 0..20 {
                    write_atomically(&target, payload).unwrap();
                }
            });
        }
    });

    let written = std::fs::read(&target).unwrap();
    assert!(payloads.contains(&written));

    let mut entries: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort();
    assert_eq!(entries, ["ext@0123456789abcdef@0123456789abcdef.cwasm"]);

    let blocker = dir.join("blocked");
    std::fs::create_dir(&blocker).unwrap();
    assert!(write_atomically(&blocker, b"data").is_err());

    let leftover_partials: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".partial"))
        .collect();
    assert!(leftover_partials.is_empty(), "leftover partial files: {leftover_partials:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn rejects_legacy_tinystream_extensions_on_inspect() {
    let t = Test::with(Limits::default(), Vec::new()).await;
    let m = manifest("test.legacy", json!({}));

    let legacy_manifest_wasm = with_custom_section(
        &component_exporting("tinystream:ext/lifecycle@0.1.0"),
        manifest::LEGACY_SECTION,
        m.to_string().as_bytes(),
    );
    let e = t.runtime.inspect(&legacy_manifest_wasm).await.unwrap_err().to_string();
    assert!(e.contains("legacy tinystream"), "{e}");
    assert!(e.contains(manifest::LEGACY_SECTION), "{e}");
    assert!(e.contains("Cobia SDK"), "{e}");

    let legacy_export_wasm = with_manifest(&component_exporting("tinystream:ext/lifecycle@0.1.0"), &m);
    let e = t.runtime.inspect(&legacy_export_wasm).await.unwrap_err().to_string();
    assert!(e.contains("legacy tinystream:ext 0.1.0"), "{e}");
    assert!(e.contains("cobia:ext 0.1.0"), "{e}");
    assert!(e.contains("Cobia SDK"), "{e}");

    let legacy_import_wasm = with_manifest(&component_importing("tinystream:ext/log@0.1.0"), &m);
    let e = t.runtime.inspect(&legacy_import_wasm).await.unwrap_err().to_string();
    assert!(e.contains("legacy tinystream:ext 0.1.0"), "{e}");
    assert!(e.contains("cobia:ext 0.1.0"), "{e}");
    assert!(e.contains("Cobia SDK"), "{e}");
}

#[tokio::test]
async fn rejects_legacy_tinystream_extensions_on_startup() {
    let t = Test::with(Limits::default(), Vec::new()).await;
    std::fs::create_dir_all(&t.runtime.env.dir).unwrap();

    let cases = [
        (
            "test.legacy-manifest",
            with_custom_section(
                &component_exporting("tinystream:ext/lifecycle@0.1.0"),
                manifest::LEGACY_SECTION,
                manifest("test.legacy-manifest", json!({})).to_string().as_bytes(),
            ),
            manifest::LEGACY_SECTION,
        ),
        (
            "test.legacy-wit",
            with_manifest(
                &component_exporting("tinystream:ext/lifecycle@0.1.0"),
                &manifest("test.legacy-wit", json!({})),
            ),
            "legacy tinystream:ext 0.1.0",
        ),
    ];

    for (id, wasm, expected) in &cases {
        let m = manifest(id, json!({}));
        let approved = approving(&m);
        let hash = hex::encode(Sha256::digest(wasm));
        std::fs::write(t.runtime.env.dir.join(format!("{id}.wasm")), wasm).unwrap();

        sqlx::query(
            "INSERT INTO extensions (id, manifest, approved, hash, signers, installed_at, updated_at)
             VALUES (?, ?, ?, ?, '[]', 0, 0)",
        )
        .bind(id)
        .bind(serde_json::to_string(&m).unwrap())
        .bind(serde_json::to_string(&approved).unwrap())
        .bind(&hash)
        .execute(&t.db)
        .await
        .unwrap();

        let _ = expected;
    }

    t.runtime.start_all().await;

    for (id, _, expected) in &cases {
        let Status::Broken(message) = t.status(id).await else {
            panic!("{id} should be broken, got {:?}", t.status(id).await);
        };
        assert!(message.contains(expected), "{id}: {message}");
        assert!(message.contains("Cobia SDK"), "{id}: {message}");

        let logged = t.logged(id, "can't load:").await;
        assert!(logged.contains(expected), "{id}: {logged}");
    }
}
