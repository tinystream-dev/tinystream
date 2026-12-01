// SPDX-License-Identifier: AGPL-3.0-or-later

//! Runs extensions: one wasmtime engine for the server, and a task per extension that owns its
//! instance and hands it calls.

pub(super) mod bindings;
mod host;
mod net;

use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use futures::StreamExt;
use futures::stream::FuturesUnordered;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tokio::sync::{mpsc, oneshot};
use wasmtime::component::{Accessor, Component, InstancePre, Linker};
use wasmtime::{Config, Engine, Store, UpdateDeadline};

use self::bindings::exports::tinystream::ext::{lifecycle, timer_handler, websocket_handler};
use self::bindings::tinystream::ext::websocket::Message;
pub use self::host::Backend;
use self::host::{Context, Ext, State};
use super::logs::{Level, Logs};
use super::manifest::{self, Capabilities, Manifest};
use super::settings;
use crate::db::now;
use crate::secrets::Secrets;

const TICK: Duration = Duration::from_millis(10);

pub struct Env {
    pub db: SqlitePool,
    pub secrets: Arc<Secrets>,
    pub backend: Arc<dyn Backend>,
    /// Where installed `.wasm` files and their compiled code are kept.
    pub dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct Limits {
    /// Memory each instance may use.
    pub memory: usize,
    /// How long one call may take before the instance is replaced.
    pub call: Duration,
    /// How long it may run without pausing before it's interrupted.
    pub busy: Duration,
    /// How long to wait before starting an extension that keeps crashing; it doubles each time.
    pub backoff: Duration,
    pub longest_backoff: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory: 128 << 20,
            call: Duration::from_secs(30),
            busy: Duration::from_secs(5),
            backoff: Duration::from_secs(1),
            longest_backoff: Duration::from_secs(300),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Starting,
    Running,
    /// `start` returned an error; it stays stopped until its settings change.
    Failed(String),
    /// It crashed, and starts again shortly.
    Crashed(String),
    /// Its manifest asks for more than the admin approved.
    NeedsApproval(Vec<String>),
    /// It can't be loaded.
    Broken(String),
    Disabled,
}

pub enum Call {
    Fired(String),
    Received {
        socket: u64,
        message: Message,
        done: oneshot::Sender<()>,
    },
    Closed {
        socket: u64,
        code: u16,
        reason: String,
    },
    /// Start again with a fresh instance, after the settings changed.
    Restart,
    Stop,
}

struct Running {
    calls: mpsc::UnboundedSender<Call>,
    status: Arc<Mutex<Status>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

pub struct Runtime {
    engine: Engine,
    linker: Linker<State>,
    env: Arc<Env>,
    limits: Limits,
    logs: Logs,
    running: tokio::sync::Mutex<HashMap<String, Running>>,
}

impl Runtime {
    pub fn new(env: Env, limits: Limits) -> anyhow::Result<Self> {
        let mut config = Config::new();
        config.wasm_component_model(true).wasm_component_model_async(true).epoch_interruption(true);
        let engine = Engine::new(&config)?;

        let weak = engine.weak();
        std::thread::Builder::new().name("extension epochs".into()).spawn(move || {
            while let Some(engine) = weak.upgrade() {
                engine.increment_epoch();
                drop(engine);
                std::thread::sleep(TICK);
            }
        })?;

        let mut linker = Linker::new(&engine);
        wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
        wasmtime_wasi::p3::add_to_linker(&mut linker)?;
        bindings::Server::add_to_linker::<State, Ext>(&mut linker, |state| state)?;

        let logs = Logs::new(env.db.clone());
        Ok(Self { engine, linker, env: Arc::new(env), limits, logs, running: Default::default() })
    }

    /// Starts every enabled extension.
    pub async fn start_all(&self) {
        let ids: Vec<String> =
            match sqlx::query_scalar("SELECT id FROM extensions ORDER BY id").fetch_all(&self.env.db).await {
                Ok(ids) => ids,
                Err(e) => return tracing::error!("can't list extensions: {e}"),
            };

        for id in ids {
            self.start(&id).await;
        }
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "the admin pages come with #163"))]
    pub async fn status(&self, id: &str) -> Option<Status> {
        let running = self.running.lock().await;
        running.get(id).map(|r| r.status.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    /// Checks `wasm`, keeps it, and starts it with what `approved` allows. Replaces an installed
    /// extension with the same ID. Errors are meant for the admin.
    #[cfg_attr(not(test), expect(dead_code, reason = "installing comes with #163"))]
    pub async fn install(&self, wasm: Vec<u8>, approved: &Capabilities) -> anyhow::Result<Manifest> {
        let manifest = read_manifest(&wasm).map_err(anyhow::Error::msg)?;
        let component = self.compile(&manifest.id, &wasm).await?;
        check(&self.engine, &component, &manifest).map_err(anyhow::Error::msg)?;

        std::fs::create_dir_all(&self.env.dir)?;
        let file = self.env.dir.join(format!("{}.wasm", manifest.id));
        write_atomically(&file, &wasm)?;

        let t = now();
        sqlx::query(
            "INSERT INTO extensions (id, manifest, approved, hash, installed_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET manifest = excluded.manifest, approved = excluded.approved,
             hash = excluded.hash, updated_at = excluded.updated_at",
        )
        .bind(&manifest.id)
        .bind(serde_json::to_string(&manifest)?)
        .bind(serde_json::to_string(approved)?)
        .bind(hex::encode(Sha256::digest(&wasm)))
        .bind(t)
        .bind(t)
        .execute(&self.env.db)
        .await?;

        self.start(&manifest.id).await;
        Ok(manifest)
    }

    /// Starts `id` again from its file, or stops it if it's gone or disabled.
    pub async fn start(&self, id: &str) {
        let mut running = self.running.lock().await;

        if let Some(old) = running.remove(id) {
            stop(old).await;
        }

        let (tx, rx) = mpsc::unbounded_channel();
        let status = Arc::new(Mutex::new(Status::Starting));

        let task = match self.load(id).await {
            Ok(Loaded::Ready(actor)) => {
                let actor = Actor { calls: tx.clone(), status: status.clone(), ..*actor };
                Some(tokio::spawn(actor.run(rx)))
            },
            Ok(Loaded::Disabled) => {
                *status.lock().unwrap_or_else(|e| e.into_inner()) = Status::Disabled;
                None
            },
            Ok(Loaded::NeedsApproval(missing)) => {
                self.logs.write(id, Level::Warn, format!("waiting for approval of: {}", missing.join(", ")));
                *status.lock().unwrap_or_else(|e| e.into_inner()) = Status::NeedsApproval(missing);
                None
            },
            Ok(Loaded::Gone) => return,
            Err(e) => {
                let message = format!("{e:#}");
                self.logs.write(id, Level::Error, format!("can't load: {message}"));
                *status.lock().unwrap_or_else(|e| e.into_inner()) = Status::Broken(message);
                None
            },
        };

        running.insert(id.to_string(), Running { calls: tx, status, task });
    }

    /// Starts `id` again with fresh settings, without loading it again.
    #[cfg_attr(not(test), expect(dead_code, reason = "settings pages come with #161"))]
    pub async fn restart(&self, id: &str) {
        let running = self.running.lock().await;
        if let Some(r) = running.get(id) {
            let _ = r.calls.send(Call::Restart);
        }
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "removing comes with #163"))]
    pub async fn stop(&self, id: &str) {
        if let Some(old) = self.running.lock().await.remove(id) {
            stop(old).await;
        }
    }

    async fn load(&self, id: &str) -> anyhow::Result<Loaded> {
        let row: Option<(String, String, String, bool)> =
            sqlx::query_as("SELECT manifest, approved, hash, enabled FROM extensions WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.env.db)
                .await?;

        let Some((manifest, approved, hash, enabled)) = row else {
            return Ok(Loaded::Gone);
        };

        if !enabled {
            return Ok(Loaded::Disabled);
        }

        let file = self.env.dir.join(format!("{id}.wasm"));
        let wasm = std::fs::read(&file).with_context(|| format!("can't read {}", file.display()))?;
        anyhow::ensure!(
            hex::encode(Sha256::digest(&wasm)) == hash,
            "{} changed since it was installed; install it again",
            file.display()
        );

        let manifest: Manifest = serde_json::from_str(&manifest)?;
        let approved: Capabilities = serde_json::from_str(&approved)?;
        let missing = manifest.capabilities.beyond(&approved);
        if !missing.is_empty() {
            return Ok(Loaded::NeedsApproval(missing));
        }

        let component = self.compile(id, &wasm).await?;
        check(&self.engine, &component, &manifest).map_err(anyhow::Error::msg)?;

        let pre = self.linker.instantiate_pre(&component)?;
        let exports = Exports {
            lifecycle: lifecycle::GuestIndices::new(&pre)?,
            timers: timer_handler::GuestIndices::new(&pre).ok(),
            websockets: websocket_handler::GuestIndices::new(&pre).ok(),
        };

        let (calls, _) = mpsc::unbounded_channel();
        Ok(Loaded::Ready(Box::new(Actor {
            id: id.to_string(),
            pre,
            exports,
            engine: self.engine.clone(),
            env: self.env.clone(),
            limits: self.limits.clone(),
            logs: self.logs.clone(),
            approved,
            calls,
            status: Arc::new(Mutex::new(Status::Starting)),
        })))
    }

    /// Compiles `wasm`, or reads the code compiled for it last time.
    async fn compile(&self, id: &str, wasm: &[u8]) -> anyhow::Result<Component> {
        let hash = hex::encode(Sha256::digest(wasm));
        let mut hasher = DefaultHasher::new();
        self.engine.precompile_compatibility_hash().hash(&mut hasher);
        let cached = self.env.dir.join(format!("{id}@{}@{:016x}.cwasm", &hash[..16], hasher.finish()));

        if cached.is_file() {
            // SAFETY: tinystream wrote this file with this engine's settings, which the name says.
            match unsafe { Component::deserialize_file(&self.engine, &cached) } {
                Ok(component) => return Ok(component),
                Err(e) => tracing::warn!("can't use {}, so compiling {id} again: {e:#}", cached.display()),
            }
        }

        let engine = self.engine.clone();
        let wasm = wasm.to_vec();
        let component = tokio::task::spawn_blocking(move || Component::new(&engine, &wasm))
            .await?
            .map_err(|e| anyhow::anyhow!("it isn't a WebAssembly component tinystream can run: {e:#}"))?;

        std::fs::create_dir_all(&self.env.dir)?;
        forget_compiled(&self.env.dir, id);
        if let Err(e) =
            component.serialize().map_err(anyhow::Error::from).and_then(|code| write_atomically(&cached, &code))
        {
            tracing::warn!("can't keep {id}'s compiled code: {e:#}");
        }

        Ok(component)
    }
}

async fn stop(running: Running) {
    let _ = running.calls.send(Call::Stop);

    if let Some(mut task) = running.task
        && tokio::time::timeout(Duration::from_secs(5), &mut task).await.is_err()
    {
        task.abort();
    }
}

fn forget_compiled(dir: &Path, id: &str) {
    let prefix = format!("{id}@");
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn write_atomically(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let partial = path.with_extension("partial");
    std::fs::write(&partial, bytes).with_context(|| format!("can't write {}", partial.display()))?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

/// Reads the manifest from the `.wasm`'s custom section, wherever it is in the component.
pub fn read_manifest(wasm: &[u8]) -> Result<Manifest, String> {
    use wasmparser::{Encoding, Parser, Payload};

    let mut manifests = Vec::new();

    for (i, payload) in Parser::new(0).parse_all(wasm).enumerate() {
        match payload.map_err(|e| format!("it isn't a WebAssembly file: {e}"))? {
            Payload::Version { encoding: Encoding::Module, .. } if i == 0 => {
                return Err("it's a WebAssembly module, not a component; build it for wasm32-wasip2".into());
            },
            Payload::CustomSection(section) if section.name() == manifest::SECTION => manifests.push(section.data()),
            _ => {},
        }
    }

    match manifests.as_slice() {
        [] => Err(format!("it has no manifest (a `{}` custom section)", manifest::SECTION)),
        [one] => Manifest::parse(one),
        _ => Err("it has more than one manifest".into()),
    }
}

/// Checks that the component speaks this server's interfaces, exports what every extension does,
/// and only imports what its manifest asks for.
fn check(engine: &Engine, component: &Component, manifest: &Manifest) -> Result<(), String> {
    fn ours(name: &str) -> Option<(&str, &str)> {
        name.strip_prefix("tinystream:ext/")?.split_once('@')
    }

    let ty = component.component_type();
    let mut missing = BTreeSet::new();

    for (name, _) in ty.imports(engine) {
        let Some((interface, version)) = ours(name) else { continue };
        if version != manifest::INTERFACES {
            return Err(format!(
                "it was built for tinystream:ext {version}, but this tinystream speaks {}",
                manifest::INTERFACES
            ));
        }
        if let Some(capability) = Capabilities::needed_for(interface)
            && !manifest.capabilities.has(capability)
        {
            missing.insert(capability);
        }
    }

    let mut lifecycle = false;
    for (name, _) in ty.exports(engine) {
        let Some((interface, version)) = ours(name) else { continue };
        if version != manifest::INTERFACES {
            return Err(format!(
                "it was built for tinystream:ext {version}, but this tinystream speaks {}",
                manifest::INTERFACES
            ));
        }
        lifecycle |= interface == "lifecycle";
    }

    if !missing.is_empty() {
        let missing: Vec<&str> = missing.into_iter().collect();
        return Err(format!("it uses capabilities its manifest doesn't ask for: {}", missing.join(", ")));
    }

    if !lifecycle {
        return Err("it doesn't export tinystream:ext/lifecycle, which every extension does".into());
    }

    Ok(())
}

enum Loaded {
    Ready(Box<Actor>),
    NeedsApproval(Vec<String>),
    Disabled,
    Gone,
}

struct Exports {
    lifecycle: lifecycle::GuestIndices,
    timers: Option<timer_handler::GuestIndices>,
    websockets: Option<websocket_handler::GuestIndices>,
}

struct Guest {
    lifecycle: lifecycle::Guest,
    timers: Option<timer_handler::Guest>,
    websockets: Option<websocket_handler::Guest>,
}

enum Outcome {
    Stop,
    Restart,
    Failed(String),
    Crashed(String),
}

/// One extension's task. Each pass of its loop is one instance.
struct Actor {
    id: String,
    pre: InstancePre<State>,
    exports: Exports,
    engine: Engine,
    env: Arc<Env>,
    limits: Limits,
    logs: Logs,
    approved: Capabilities,
    calls: mpsc::UnboundedSender<Call>,
    status: Arc<Mutex<Status>>,
}

impl Actor {
    fn set_status(&self, status: Status) {
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = status;
    }

    fn log(&self, level: Level, message: impl Into<String>) {
        self.logs.write(&self.id, level, message);
    }

    async fn run(self, mut calls: mpsc::UnboundedReceiver<Call>) {
        let mut crashes = 0u32;

        loop {
            let started = Instant::now();
            let outcome = match settings::open(&self.env.db, &self.env.secrets, &self.id).await {
                Ok(settings) => {
                    if !settings.stale.is_empty() {
                        self.log(
                            Level::Warn,
                            format!("these secret settings need entering again: {}", settings.stale.join(", ")),
                        );
                    }
                    self.instance(settings.values, &mut calls).await
                },
                Err(e) => Outcome::Failed(format!("can't read its settings: {e:#}")),
            };

            match outcome {
                Outcome::Stop => return,
                Outcome::Restart => crashes = 0,
                Outcome::Failed(message) => {
                    self.log(Level::Error, format!("couldn't start: {message}"));
                    self.set_status(Status::Failed(message));

                    // Wait for new settings.
                    loop {
                        match calls.recv().await {
                            None | Some(Call::Stop) => return,
                            Some(Call::Restart) => break,
                            Some(_) => {},
                        }
                    }
                    crashes = 0;
                },
                Outcome::Crashed(error) => {
                    self.log(Level::Error, format!("crashed: {error}"));
                    self.set_status(Status::Crashed(error));

                    if started.elapsed() > Duration::from_secs(300) {
                        crashes = 0;
                    }
                    let delay = match crashes {
                        0 => Duration::ZERO,
                        n => self.limits.backoff.saturating_mul(1 << (n - 1).min(16)).min(self.limits.longest_backoff),
                    };
                    crashes += 1;

                    let sleep = tokio::time::sleep(delay);
                    tokio::pin!(sleep);
                    loop {
                        tokio::select! {
                            _ = &mut sleep => break,
                            call = calls.recv() => match call {
                                None | Some(Call::Stop) => return,
                                Some(Call::Restart) => { crashes = 0; break },
                                Some(_) => {},
                            },
                        }
                    }
                },
            }
        }
    }

    async fn instance(&self, settings: Map<String, Value>, calls: &mut mpsc::UnboundedReceiver<Call>) -> Outcome {
        let host = match Context::new(
            &self.id,
            self.approved.clone(),
            &settings,
            self.env.clone(),
            self.logs.clone(),
            self.calls.clone(),
        ) {
            Ok(host) => Arc::new(host),
            Err(e) => return Outcome::Failed(format!("{e:#}")),
        };

        let mut store = Store::new(&self.engine, State::new(host.clone(), self.limits.memory));
        store.limiter(|state| &mut state.limits);
        store.epoch_deadline_callback(busy(self.limits.busy));
        store.set_epoch_deadline(1);

        self.set_status(Status::Starting);
        let guest = match self.instantiate(&mut store).await {
            Ok(guest) => guest,
            Err(e) => return Outcome::Crashed(trap(&e)),
        };

        let settings = Value::Object(settings).to_string();
        let limit = self.limits.call;

        let outcome = store
            .run_concurrent(async |accessor| {
                match tokio::time::timeout(limit, guest.lifecycle.call_start(accessor, settings)).await {
                    Err(_) => return Outcome::Crashed(format!("starting took longer than {}s", limit.as_secs())),
                    Ok(Err(e)) => return Outcome::Crashed(trap(&e)),
                    Ok(Ok(Err(message))) => return Outcome::Failed(message),
                    Ok(Ok(Ok(()))) => {},
                }

                self.set_status(Status::Running);
                self.log(Level::Info, "started");

                let mut running = FuturesUnordered::new();
                loop {
                    tokio::select! {
                        call = calls.recv() => match call {
                            None | Some(Call::Stop) => return Outcome::Stop,
                            Some(Call::Restart) => return Outcome::Restart,
                            Some(call) => running.push(self.deliver(accessor, &guest, &host, call)),
                        },
                        Some(Err(crash)) = running.next(), if !running.is_empty() => return Outcome::Crashed(crash),
                    }
                }
            })
            .await;

        outcome.unwrap_or_else(|e| Outcome::Crashed(trap(&e)))
    }

    async fn instantiate(&self, store: &mut Store<State>) -> wasmtime::Result<Guest> {
        let instance = self.pre.instantiate_async(&mut *store).await?;
        Ok(Guest {
            lifecycle: self.exports.lifecycle.load(&mut *store, &instance)?,
            timers: self.exports.timers.as_ref().map(|t| t.load(&mut *store, &instance)).transpose()?,
            websockets: self.exports.websockets.as_ref().map(|w| w.load(&mut *store, &instance)).transpose()?,
        })
    }

    /// Hands one call to the guest. An `Err` is a crash; the guest's own errors are only logged.
    async fn deliver(
        &self,
        accessor: &Accessor<State>,
        guest: &Guest,
        host: &Context,
        call: Call,
    ) -> Result<(), String> {
        let limit = self.limits.call;
        let timed = |what: &'static str| move |_| format!("{what} took longer than {}s", limit.as_secs());

        let (what, result) = match call {
            Call::Fired(name) => {
                let Some(timers) = &guest.timers else { return Ok(()) };
                let what = "a timer";
                (what, tokio::time::timeout(limit, timers.call_fired(accessor, name)).await.map_err(timed(what))?)
            },
            Call::Received { socket, message, done } => {
                let Some(websockets) = &guest.websockets else { return Ok(()) };
                let what = "a WebSocket message";
                let result = tokio::time::timeout(limit, websockets.call_received(accessor, socket, message)).await;
                let _ = done.send(());
                (what, result.map_err(timed(what))?)
            },
            Call::Closed { socket, code, reason } => {
                net::forget(host, socket);
                let Some(websockets) = &guest.websockets else { return Ok(()) };
                let what = "a closed WebSocket";
                let result = tokio::time::timeout(limit, websockets.call_closed(accessor, socket, code, reason)).await;
                (what, result.map_err(timed(what))?)
            },
            Call::Restart | Call::Stop => return Ok(()),
        };

        match result {
            Err(e) => Err(trap(&e)),
            Ok(Err(message)) => {
                self.log(Level::Warn, format!("{what} failed: {message}"));
                Ok(())
            },
            Ok(Ok(())) => Ok(()),
        }
    }
}

/// Interrupts the guest once it has run for `limit` without pausing. The callback comes once a
/// tick while wasm runs, so a gap between calls means it paused in between.
fn busy(limit: Duration) -> impl FnMut(wasmtime::StoreHookState<State>) -> wasmtime::Result<UpdateDeadline> {
    let mut last = Instant::now();
    let mut since = last;

    move |_| {
        let now = Instant::now();
        if now - last > TICK * 5 {
            since = now;
        }
        last = now;

        Ok(if now - since > limit { UpdateDeadline::Interrupt } else { UpdateDeadline::Yield(1) })
    }
}

/// What a trap says, without the backtrace's noise.
fn trap(e: &wasmtime::Error) -> String {
    if let Some(trap) = e.downcast_ref::<wasmtime::Trap>() {
        return match trap {
            wasmtime::Trap::UnreachableCodeReached => "it panicked (see the lines above)".into(),
            wasmtime::Trap::Interrupt => "it ran too long without pausing".into(),
            other => other.to_string(),
        };
    }
    let cause = e.root_cause().to_string();
    if cause.contains("growing memory") {
        return "it used more memory than it may".into();
    }
    cause.lines().next().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests;
