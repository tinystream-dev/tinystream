// SPDX-License-Identifier: AGPL-3.0-or-later

//! Runs extensions: one wasmtime engine for the server, and a task per extension that owns its
//! instance and hands it calls.

pub(super) mod bindings;
mod convert;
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
use tokio::sync::{Notify, mpsc, oneshot, watch};
use wasmtime::component::{Accessor, Component, InstancePre, Linker};
use wasmtime::{Config, Engine, Store, UpdateDeadline};

use self::bindings::cobia::ext::websocket::Message;
use self::bindings::exports::cobia::ext::{
    event_hook, lifecycle, notifier, settings as settings_page, timer_handler, user_settings, websocket_handler,
};
pub use self::host::Backend;
use self::host::{Context, Ext, State};
use super::channels::{self, Queued};
use super::forms::{self, Field};
use super::hooks::Hooked;
use super::logs::{Level, Logs};
use super::manifest::{self, Approval, Capabilities, Manifest};
use super::queue::{self, Retry};
use super::settings::{self, Secret};
use super::signing::{self, Maintainer, Signers};
use super::ui::{self, Node, Reply};
use super::{Inspection, Registry, SaveError, Status, keys};
use crate::db::now;
use crate::events::Event;
use crate::secrets::Secrets;

const TICK: Duration = Duration::from_millis(10);

pub struct Env {
    pub db: SqlitePool,
    pub secrets: Arc<Secrets>,
    pub backend: Arc<dyn Backend>,
    /// Where installed `.wasm` files and their compiled code are kept.
    pub dir: PathBuf,
    /// The maintainers whose signatures say they reviewed an extension.
    pub maintainers: Vec<Maintainer>,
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
    /// How queued calls that failed are tried again.
    pub retry: Retry,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory: 128 << 20,
            call: Duration::from_secs(30),
            busy: Duration::from_secs(5),
            backoff: Duration::from_secs(1),
            longest_backoff: Duration::from_secs(300),
            retry: Retry::default(),
        }
    }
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
    /// Asks for one of its forms. When it isn't running, a fresh instance that isn't started is
    /// asked.
    Form {
        form: Form,
        done: oneshot::Sender<Result<Vec<Field>, String>>,
    },
    /// Asks for `user`'s view of its section in their settings.
    View {
        user: i64,
        done: oneshot::Sender<Result<Vec<Node>, String>>,
    },
    /// `user` pressed a button in its section, with `values` in its inputs, as JSON.
    Act {
        user: i64,
        action: String,
        values: String,
        done: oneshot::Sender<Result<Reply, String>>,
    },
    /// A call from the queue. The answer says whether it's done.
    Deliver {
        delivery: Delivery,
        done: Receipt,
    },
    /// Start again with a fresh instance, after the settings changed.
    Restart,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Settings,
    /// A notifier's, which each person fills in.
    Recipient,
}

/// Where the answer to a call from the queue goes. The instance holds on to it too, to answer when
/// it crashes: a trap ends every call in flight without an answer.
#[derive(Clone)]
pub struct Receipt(Arc<Mutex<Option<Answer>>>);

type Answer = oneshot::Sender<Result<(), String>>;

impl Receipt {
    fn new() -> (Self, oneshot::Receiver<Result<(), String>>) {
        let (tx, rx) = oneshot::channel();
        (Self(Arc::new(Mutex::new(Some(tx)))), rx)
    }

    fn send(&self, answer: Result<(), String>) {
        if let Some(tx) = self.0.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(answer);
        }
    }

    fn answered(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).is_none()
    }
}

pub enum Delivery {
    Events(Vec<Hooked>),
    Notification {
        user: i64,
        /// What they filled in the recipient form, as JSON.
        recipient: String,
        notification: Queued,
    },
}

struct Running {
    calls: mpsc::UnboundedSender<Call>,
    status: watch::Sender<Status>,
    task: Option<tokio::task::JoinHandle<()>>,
    /// Hands it what waits in its queue.
    worker: Option<tokio::task::JoinHandle<()>>,
    wake: Arc<Notify>,
    registries: Vec<Registry>,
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
        let installed: Vec<(String, String)> =
            match sqlx::query_as("SELECT id, hash FROM extensions ORDER BY id").fetch_all(&self.env.db).await {
                Ok(installed) => installed,
                Err(e) => return tracing::error!("can't list extensions: {e}"),
            };

        self.tidy(&installed);
        for (id, _) in installed {
            self.start(&id).await;
        }
    }

    /// Removes compiled code no installed `.wasm` needs, like what was compiled to inspect one that
    /// wasn't installed in the end.
    fn tidy(&self, installed: &[(String, String)]) {
        for entry in std::fs::read_dir(&self.env.dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(stem) = name.strip_suffix(".cwasm") else { continue };
            if !installed.iter().any(|(id, hash)| stem.starts_with(&format!("{id}@{}@", &hash[..16]))) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    pub async fn status(&self, id: &str) -> Option<Status> {
        let running = self.running.lock().await;
        running.get(id).map(|r| r.status.borrow().clone())
    }

    /// Checks `wasm` and says what installing it would do. Errors are meant for the admin.
    pub async fn inspect(&self, wasm: &[u8]) -> anyhow::Result<Inspection> {
        let manifest = read_manifest(wasm).map_err(anyhow::Error::msg)?;
        let keys = signing::verify(wasm).map_err(anyhow::Error::msg)?;
        let component = self.compile(&manifest.id, wasm).await?;
        check(&self.engine, &component, &manifest).map_err(anyhow::Error::msg)?;

        let pinned = keys::pinned(&self.env.db, &manifest.id).await?.map(|p| p.key);
        let installed: Option<(String, String)> =
            sqlx::query_as("SELECT manifest, approved FROM extensions WHERE id = ?")
                .bind(&manifest.id)
                .fetch_optional(&self.env.db)
                .await?;

        let (installed, asks) = match installed {
            Some((old, approved)) => {
                let old: Manifest = serde_json::from_str(&old)?;
                let approved: Approval = serde_json::from_str(&approved)?;
                (Some(old.version), manifest.approval().beyond(&approved))
            },
            None => (None, manifest.approval()),
        };

        Ok(Inspection { signers: Signers::of(&keys, &self.env.maintainers), keys, manifest, pinned, installed, asks })
    }

    /// Checks `wasm`, keeps it, and starts it with what `approved` allows. Replaces an installed
    /// extension with the same ID. When it isn't signed by the author key it's pinned to, it's only
    /// installed if `trust`, which pins its new key. Errors are meant for the admin.
    pub async fn install(&self, wasm: Vec<u8>, approved: &Approval, trust: bool) -> anyhow::Result<Manifest> {
        let inspection = self.inspect(&wasm).await?;
        anyhow::ensure!(
            trust || !inspection.key_changed(),
            "it isn't signed by the author key it's pinned to, so its new key has to be trusted"
        );

        let id = &inspection.manifest.id;
        std::fs::create_dir_all(&self.env.dir)?;
        let file = self.env.dir.join(format!("{id}.wasm"));
        write_atomically(&file, &wasm)?;

        let t = now();
        let hash = hex::encode(Sha256::digest(&wasm));
        sqlx::query(
            "INSERT INTO extensions (id, manifest, approved, hash, signers, installed_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET manifest = excluded.manifest, approved = excluded.approved,
             hash = excluded.hash, signers = excluded.signers, updated_at = excluded.updated_at",
        )
        .bind(id)
        .bind(serde_json::to_string(&inspection.manifest)?)
        .bind(serde_json::to_string(approved)?)
        .bind(&hash)
        .bind(serde_json::to_string(&inspection.keys)?)
        .bind(t)
        .bind(t)
        .execute(&self.env.db)
        .await?;

        if let Some(author) = inspection.author() {
            keys::pin(&self.env.db, id, author).await?;
        }

        forget_compiled(&self.env.dir, id, Some(&hash));
        self.start(id).await;
        Ok(inspection.manifest)
    }

    /// Stops `id` and forgets its file and queue, but keeps its data, so installing it again
    /// brings that back. Returns whether it was installed.
    pub async fn uninstall(&self, id: &str) -> anyhow::Result<bool> {
        self.stop(id).await;

        let mut tx = self.env.db.begin().await?;
        let removed = sqlx::query("DELETE FROM extensions WHERE id = ?").bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM extension_queue WHERE extension_id = ?").bind(id).execute(&mut *tx).await?;
        tx.commit().await?;

        let file = self.env.dir.join(format!("{id}.wasm"));
        if let Err(e) = std::fs::remove_file(&file)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("can't remove {}: {e}", file.display());
        }
        forget_compiled(&self.env.dir, id, None);

        Ok(removed.rows_affected() > 0)
    }

    /// Turns `id` on or off. Returns whether it's installed.
    pub async fn set_enabled(&self, id: &str, enabled: bool) -> sqlx::Result<bool> {
        let done = sqlx::query("UPDATE extensions SET enabled = ? WHERE id = ?")
            .bind(enabled)
            .bind(id)
            .execute(&self.env.db)
            .await?;

        if done.rows_affected() == 0 {
            return Ok(false);
        }
        self.start(id).await;
        Ok(true)
    }

    /// Starts `id` again from its file, or stops it if it's gone or disabled.
    pub async fn start(&self, id: &str) {
        let mut running = self.running.lock().await;

        if let Some(old) = running.remove(id) {
            stop(old).await;
        }

        let (tx, rx) = mpsc::unbounded_channel();
        let status = watch::Sender::new(Status::Starting);
        let wake = Arc::new(Notify::new());
        let mut worker = None;
        let mut registries = Vec::new();

        let task = match self.load(id).await {
            Ok(Loaded::Ready(actor)) => {
                registries = actor.exports.registries();
                let actor = Actor { calls: tx.clone(), status: status.clone(), ..*actor };
                let queue = Worker {
                    id: id.to_string(),
                    env: self.env.clone(),
                    retry: self.limits.retry.clone(),
                    logs: self.logs.clone(),
                    calls: tx.clone(),
                    status: status.subscribe(),
                    wake: wake.clone(),
                };
                worker = Some(tokio::spawn(queue.run()));
                Some(tokio::spawn(actor.run(rx)))
            },
            Ok(Loaded::Disabled(actor)) => {
                status.send_replace(Status::Disabled);
                actor.map(|actor| {
                    registries = actor.exports.registries();
                    let actor = Actor { calls: tx.clone(), status: status.clone(), ..*actor };
                    tokio::spawn(actor.park(rx))
                })
            },
            Ok(Loaded::NeedsApproval(missing)) => {
                self.logs.write(id, Level::Warn, format!("waiting for approval of: {}", missing.join(", ")));
                status.send_replace(Status::NeedsApproval(missing));
                None
            },
            Ok(Loaded::Gone) => return,
            Err(e) => {
                let message = format!("{e:#}");
                self.logs.write(id, Level::Error, format!("can't load: {message}"));
                status.send_replace(Status::Broken(message));
                None
            },
        };

        running.insert(id.to_string(), Running { calls: tx, status, task, worker, wake, registries });
    }

    /// The extensions that plug into `registry`, running or not, by ID.
    pub async fn registered(&self, registry: Registry) -> Vec<String> {
        let running = self.running.lock().await;
        let mut ids: Vec<String> =
            running.iter().filter(|(_, r)| r.registries.contains(&registry)).map(|(id, _)| id.clone()).collect();
        ids.sort();
        ids
    }

    /// Queues the server's events for the extensions that hook into them, in order.
    pub async fn listen(&self, mut events: mpsc::UnboundedReceiver<Event>) {
        while let Some(event) = events.recv().await {
            if let Err(e) = self.hear(&event).await {
                tracing::warn!("can't queue an event for extensions: {e}");
            }
        }
    }

    async fn hear(&self, event: &Event) -> sqlx::Result<()> {
        if let Event::Notified { user_id, notification } = event {
            let item = serde_json::to_value(Queued::new(*user_id, notification)).unwrap_or_default();
            for id in channels::taking(&self.env.db, *user_id, &notification.kind).await? {
                self.queue(&id, queue::Kind::Notification, &item, None, queue::millis()).await?;
            }
            return Ok(());
        }

        let Some(hooked) = Hooked::of(&self.env.db, event).await? else { return Ok(()) };
        let item = serde_json::to_value(&hooked).unwrap_or_default();
        let now = queue::millis();

        let installed: Vec<(String, String, String)> =
            sqlx::query_as("SELECT id, manifest, approved FROM extensions WHERE enabled ORDER BY id")
                .fetch_all(&self.env.db)
                .await?;

        for (id, manifest, approved) in installed {
            // Only the events the admin let it hear about.
            let approved = serde_json::from_str::<Approval>(&approved).unwrap_or_default();
            let Some(sub) = serde_json::from_str::<Manifest>(&manifest)
                .ok()
                .and_then(|m| m.subscription(hooked.kind()).cloned())
                .filter(|_| approved.hears(hooked.kind()))
            else {
                continue;
            };

            let batch =
                sub.batch.map(|b| (hooked.batch(&b.by), queue::Window { quiet: b.quiet(), at_most: b.at_most() }));
            let batch = batch.as_ref().map(|(key, window)| (key.as_str(), *window));
            self.queue(&id, queue::Kind::Event, &item, batch, now).await?;
        }

        Ok(())
    }

    async fn queue(
        &self,
        id: &str,
        kind: queue::Kind,
        item: &Value,
        batch: Option<(&str, queue::Window)>,
        now: i64,
    ) -> sqlx::Result<()> {
        let dropped = queue::push(&self.env.db, id, kind, item, batch, now).await?;
        if dropped > 0 {
            self.logs.write(
                id,
                Level::Warn,
                format!("its queue was full, so the {dropped} oldest calls in it were dropped"),
            );
        }
        self.wake(id).await;
        Ok(())
    }

    /// Tells `id` something new is in its queue.
    pub async fn wake(&self, id: &str) {
        if let Some(r) = self.running.lock().await.get(id) {
            r.wake.notify_one();
        }
    }

    /// Takes a call off `id`'s failed list and queues it again. Returns whether there was one.
    pub async fn retry(&self, id: &str, call: i64) -> sqlx::Result<bool> {
        let queued = queue::retry(&self.env.db, id, call, queue::millis()).await?;
        if queued {
            self.wake(id).await;
        }
        Ok(queued)
    }

    /// Starts `id` again with fresh settings, without loading it again.
    pub async fn restart(&self, id: &str) {
        let running = self.running.lock().await;
        if let Some(r) = running.get(id) {
            let _ = r.calls.send(Call::Restart);
        }
    }

    /// `id`'s settings form, with nothing in it when it has no settings.
    pub async fn settings_form(&self, id: &str) -> Result<Vec<Field>, String> {
        self.form(id, Form::Settings).await
    }

    async fn form(&self, id: &str, form: Form) -> Result<Vec<Field>, String> {
        self.ask(id, |done| Call::Form { form, done }).await
    }

    /// `user`'s view of `id`'s section in their settings.
    pub async fn user_view(&self, id: &str, user: i64) -> Result<Vec<Node>, String> {
        self.ask(id, |done| Call::View { user, done }).await
    }

    /// Hands `id` the action of a button `user` pressed in its section, with the values in its
    /// inputs, and returns what happens next.
    pub async fn act(&self, id: &str, user: i64, action: &str, values: &Map<String, Value>) -> Result<Reply, String> {
        let (action, values) = (action.to_string(), Value::Object(values.clone()).to_string());
        self.ask(id, |done| Call::Act { user, action, values, done }).await
    }

    /// Makes a call to `id` that wants an answer. Errors are meant for whoever made it.
    async fn ask<T>(
        &self,
        id: &str,
        call: impl FnOnce(oneshot::Sender<Result<T, String>>) -> Call,
    ) -> Result<T, String> {
        let (done, answer) = oneshot::channel();
        let sent = {
            let running = self.running.lock().await;
            let Some(r) = running.get(id) else { return Err("it isn't installed".into()) };
            match r.calls.send(call(done)) {
                Ok(()) => Ok(()),
                Err(_) => Err(r.status.borrow().clone()),
            }
        };

        match sent {
            Ok(()) => {},
            Err(Status::NeedsApproval(_)) => return Err("it's waiting for approval".into()),
            Err(Status::Broken(e)) => return Err(format!("it can't be loaded: {e}")),
            Err(_) => return Err("it can't be asked right now".into()),
        }

        match tokio::time::timeout(self.limits.call * 2, answer).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => Err("it isn't running".into()),
            Err(_) => Err("it didn't answer in time".into()),
        }
    }

    /// Checks `values` against `id`'s settings form, saves them, and starts it again with them.
    /// Settings left out stay as they are; `null` removes one.
    pub async fn save_settings(&self, id: &str, values: &Map<String, Value>) -> Result<(), SaveError> {
        let form = self.form(id, Form::Settings).await.map_err(SaveError::Refused)?;
        let shown = settings::shown(&self.env.db, &self.env.secrets, id).await?;
        let set = shown.secrets.iter().filter(|(_, s)| **s == Secret::Set).map(|(name, _)| name);
        let saved: Vec<&str> = shown.values.keys().chain(set).map(String::as_str).collect();

        forms::check(&form, values, &saved, &self.libraries()).map_err(SaveError::Refused)?;
        settings::save(&self.env.db, &self.env.secrets, id, values, &forms::secrets(&form)).await?;
        self.restart(id).await;
        Ok(())
    }

    /// What people fill in to get notifications through `id`.
    pub async fn recipient_form(&self, id: &str) -> Result<Vec<Field>, String> {
        self.form(id, Form::Recipient).await
    }

    /// Turns `id` on as a channel for `user`'s notifications of `kinds`, every kind when None,
    /// after checking `recipient` against its recipient form.
    pub async fn save_channel(
        &self,
        id: &str,
        user: i64,
        recipient: &Map<String, Value>,
        kinds: Option<&[String]>,
    ) -> Result<(), SaveError> {
        if let Some(kind) = kinds.into_iter().flatten().find(|k| !channels::KINDS.contains(&k.as_str())) {
            return Err(SaveError::Refused(format!("Cobia has no notifications of the kind {kind:?}")));
        }

        let form = self.form(id, Form::Recipient).await.map_err(SaveError::Refused)?;
        let recipient: Map<String, Value> =
            recipient.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect();
        forms::check(&form, &recipient, &[], &self.libraries()).map_err(SaveError::Refused)?;
        channels::save(&self.env.db, id, user, &recipient, kinds).await?;
        Ok(())
    }

    fn libraries(&self) -> Vec<String> {
        self.env.backend.libraries().into_iter().map(|l| l.name).collect()
    }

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
            // Kept ready to describe its forms, when it can be.
            let actor = self.prepare(id, &manifest, &approved, &hash).await.ok().and_then(Result::ok);
            return Ok(Loaded::Disabled(actor.map(Box::new)));
        }

        Ok(match self.prepare(id, &manifest, &approved, &hash).await? {
            Ok(actor) => Loaded::Ready(Box::new(actor)),
            Err(missing) => Loaded::NeedsApproval(missing),
        })
    }

    /// Readies `id` to run, or says what's missing from its approval.
    async fn prepare(
        &self,
        id: &str,
        manifest: &str,
        approved: &str,
        hash: &str,
    ) -> anyhow::Result<Result<Actor, Vec<String>>> {
        let file = self.env.dir.join(format!("{id}.wasm"));
        let wasm = std::fs::read(&file).with_context(|| format!("can't read {}", file.display()))?;
        anyhow::ensure!(
            hex::encode(Sha256::digest(&wasm)) == hash,
            "{} changed since it was installed; install it again",
            file.display()
        );

        let manifest: Manifest = serde_json::from_str(manifest)?;
        let approved: Approval = serde_json::from_str(approved)?;
        let missing = manifest.approval().beyond(&approved);
        if !missing.is_empty() {
            return Ok(Err(missing.describe()));
        }

        if has_legacy_manifest(&wasm) {
            anyhow::bail!("{}", legacy_manifest_error());
        }

        let component = self.compile(id, &wasm).await?;
        check(&self.engine, &component, &manifest).map_err(anyhow::Error::msg)?;

        let pre = self.linker.instantiate_pre(&component)?;
        let exports = Exports {
            lifecycle: lifecycle::GuestIndices::new(&pre)?,
            timers: timer_handler::GuestIndices::new(&pre).ok(),
            websockets: websocket_handler::GuestIndices::new(&pre).ok(),
            events: event_hook::GuestIndices::new(&pre).ok(),
            notifier: notifier::GuestIndices::new(&pre).ok(),
            settings: settings_page::GuestIndices::new(&pre).ok(),
            user_settings: user_settings::GuestIndices::new(&pre).ok(),
        };

        let (calls, _) = mpsc::unbounded_channel();
        Ok(Ok(Actor {
            id: id.to_string(),
            pre,
            exports,
            engine: self.engine.clone(),
            env: self.env.clone(),
            limits: self.limits.clone(),
            logs: self.logs.clone(),
            approved: approved.capabilities,
            calls,
            status: watch::Sender::new(Status::Starting),
        }))
    }

    /// Compiles `wasm`, or reads the code compiled for it last time.
    async fn compile(&self, id: &str, wasm: &[u8]) -> anyhow::Result<Component> {
        let hash = hex::encode(Sha256::digest(wasm));
        let mut hasher = DefaultHasher::new();
        self.engine.precompile_compatibility_hash().hash(&mut hasher);
        let cached = self.env.dir.join(format!("{id}@{}@{:016x}.cwasm", &hash[..16], hasher.finish()));

        if cached.is_file() {
            // SAFETY: Cobia wrote this file with this engine's settings, which the name says.
            match unsafe { Component::deserialize_file(&self.engine, &cached) } {
                Ok(component) => return Ok(component),
                Err(e) => tracing::warn!("can't use {}, so compiling {id} again: {e:#}", cached.display()),
            }
        }

        let engine = self.engine.clone();
        let wasm = wasm.to_vec();
        let component = tokio::task::spawn_blocking(move || Component::new(&engine, &wasm))
            .await?
            .map_err(|e| anyhow::anyhow!("it isn't a WebAssembly component Cobia can run: {e:#}"))?;

        std::fs::create_dir_all(&self.env.dir)?;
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
    if let Some(worker) = running.worker {
        worker.abort();
    }

    if let Some(mut task) = running.task
        && tokio::time::timeout(Duration::from_secs(5), &mut task).await.is_err()
    {
        task.abort();
    }
}

/// Removes the code compiled for `id`, except for the `.wasm` with the hash `keep`.
fn forget_compiled(dir: &Path, id: &str, keep: Option<&str>) {
    let prefix = format!("{id}@");
    let kept = keep.map(|hash| format!("{id}@{}@", &hash[..16]));
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && kept.as_ref().is_none_or(|kept| !name.starts_with(kept)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn write_atomically(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write as _;

    use rand::RngCore as _;

    let mut nonce = [0u8; 8];
    rand::rng().fill_bytes(&mut nonce);
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let partial_name = format!(".{name}.{}.partial", hex::encode(nonce));
    let partial = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(partial_name),
        _ => PathBuf::from(partial_name),
    };

    let mut file =
        std::fs::File::create_new(&partial).with_context(|| format!("can't create {}", partial.display()))?;
    let result = (|| -> anyhow::Result<()> {
        file.write_all(bytes).with_context(|| format!("can't write {}", partial.display()))?;
        file.sync_all().with_context(|| format!("can't sync {}", partial.display()))?;
        drop(file);
        replace(&partial, path).with_context(|| format!("can't rename {} to {}", partial.display(), path.display()))?;
        Ok(())
    })();

    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }

    result
}

/// Renames `from` over `to`, retrying while Windows denies it because another rename onto `to` is
/// underway.
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(tries));
            },
            result => return result,
        }
    }
}

/// Reads the manifest from the `.wasm`'s custom section, wherever it is in the component.
pub fn read_manifest(wasm: &[u8]) -> Result<Manifest, String> {
    use wasmparser::{Encoding, Parser, Payload};

    let mut manifests = Vec::new();
    let mut legacy = false;

    for (i, payload) in Parser::new(0).parse_all(wasm).enumerate() {
        match payload.map_err(|e| format!("it isn't a WebAssembly file: {e}"))? {
            Payload::Version { encoding: Encoding::Module, .. } if i == 0 => {
                return Err("it's a WebAssembly module, not a component; build it for wasm32-wasip2".into());
            },
            Payload::CustomSection(section) if section.name() == manifest::SECTION => manifests.push(section.data()),
            Payload::CustomSection(section) if section.name() == manifest::LEGACY_SECTION => legacy = true,
            _ => {},
        }
    }

    match manifests.as_slice() {
        [] if legacy => Err(legacy_manifest_error()),
        [] => Err(format!("it has no manifest (a `{}` custom section)", manifest::SECTION)),
        [one] => Manifest::parse(one),
        _ => Err("it has more than one manifest".into()),
    }
}

fn legacy_manifest_error() -> String {
    format!(
        "it was built for the legacy tinystream ABI (found a `{}` custom section), but this Cobia speaks cobia:ext {} (`{}`); rebuild it with the Cobia SDK and reinstall it",
        manifest::LEGACY_SECTION,
        manifest::INTERFACES,
        manifest::SECTION,
    )
}

fn has_legacy_manifest(wasm: &[u8]) -> bool {
    use wasmparser::{Parser, Payload};

    let mut has_current = false;
    let mut has_legacy = false;

    for payload in Parser::new(0).parse_all(wasm) {
        let Ok(Payload::CustomSection(section)) = payload else { continue };
        if section.name() == manifest::SECTION {
            has_current = true;
        } else if section.name() == manifest::LEGACY_SECTION {
            has_legacy = true;
        }
    }

    has_legacy && !has_current
}

/// Checks that the component speaks this server's interfaces, exports what every extension does,
/// and only imports what its manifest asks for.
fn check(engine: &Engine, component: &Component, manifest: &Manifest) -> Result<(), String> {
    fn ours(name: &str) -> Option<(&str, &str)> {
        name.strip_prefix("cobia:ext/")?.split_once('@')
    }

    fn legacy(name: &str) -> Option<Option<&str>> {
        let rest = name.strip_prefix("tinystream:ext/")?;
        Some(rest.split_once('@').map(|(_, version)| version))
    }

    fn legacy_error(version: Option<&str>) -> String {
        match version {
            Some(version) => format!(
                "it was built for the legacy tinystream:ext {version} ABI, but this Cobia speaks cobia:ext {}; rebuild it with the Cobia SDK and reinstall it",
                manifest::INTERFACES
            ),
            None => format!(
                "it was built for the legacy tinystream:ext ABI, but this Cobia speaks cobia:ext {}; rebuild it with the Cobia SDK and reinstall it",
                manifest::INTERFACES
            ),
        }
    }

    let ty = component.component_type();
    let mut missing = BTreeSet::new();

    for (name, _) in ty.imports(engine) {
        if let Some(version) = legacy(name) {
            return Err(legacy_error(version));
        }
        let Some((interface, version)) = ours(name) else { continue };
        if version != manifest::INTERFACES {
            return Err(format!(
                "it was built for cobia:ext {version}, but this Cobia speaks {}",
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
    let mut hooks = false;
    for (name, _) in ty.exports(engine) {
        if let Some(version) = legacy(name) {
            return Err(legacy_error(version));
        }
        let Some((interface, version)) = ours(name) else { continue };
        if version != manifest::INTERFACES {
            return Err(format!(
                "it was built for cobia:ext {version}, but this Cobia speaks {}",
                manifest::INTERFACES
            ));
        }
        lifecycle |= interface == "lifecycle";
        hooks |= interface == "event-hook";
    }

    if !missing.is_empty() {
        let missing: Vec<&str> = missing.into_iter().collect();
        return Err(format!("it uses capabilities its manifest doesn't ask for: {}", missing.join(", ")));
    }

    if !lifecycle {
        return Err("it doesn't export cobia:ext/lifecycle, which every extension does".into());
    }

    if !manifest.events.is_empty() && !hooks {
        return Err("its manifest subscribes to events, but it doesn't export cobia:ext/event-hook".into());
    }

    Ok(())
}

enum Loaded {
    Ready(Box<Actor>),
    NeedsApproval(Vec<String>),
    /// Ready to describe its forms, when it could be loaded.
    Disabled(Option<Box<Actor>>),
    Gone,
}

struct Exports {
    lifecycle: lifecycle::GuestIndices,
    timers: Option<timer_handler::GuestIndices>,
    websockets: Option<websocket_handler::GuestIndices>,
    events: Option<event_hook::GuestIndices>,
    notifier: Option<notifier::GuestIndices>,
    settings: Option<settings_page::GuestIndices>,
    user_settings: Option<user_settings::GuestIndices>,
}

impl Exports {
    fn registries(&self) -> Vec<Registry> {
        [
            (self.events.is_some(), Registry::EventHook),
            (self.notifier.is_some(), Registry::Notifier),
            (self.settings.is_some(), Registry::Settings),
            (self.user_settings.is_some(), Registry::UserSettings),
        ]
        .into_iter()
        .filter_map(|(exported, registry)| exported.then_some(registry))
        .collect()
    }
}

struct Guest {
    lifecycle: lifecycle::Guest,
    timers: Option<timer_handler::Guest>,
    websockets: Option<websocket_handler::Guest>,
    events: Option<event_hook::Guest>,
    notifier: Option<notifier::Guest>,
    settings: Option<settings_page::Guest>,
    user_settings: Option<user_settings::Guest>,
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
    status: watch::Sender<Status>,
}

impl Actor {
    fn set_status(&self, status: Status) {
        self.status.send_replace(status);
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
                            Some(call) => self.idle(call).await,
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
                                Some(call) => self.idle(call).await,
                            },
                        }
                    }
                },
            }
        }
    }

    /// While it's disabled: nothing runs, but its forms can still be asked for.
    async fn park(self, mut calls: mpsc::UnboundedReceiver<Call>) {
        while let Some(call) = calls.recv().await {
            match call {
                Call::Stop => return,
                call => self.idle(call).await,
            }
        }
    }

    /// Answers a call while no instance runs. Forms come from a fresh instance that isn't started;
    /// other calls are dropped.
    async fn idle(&self, call: Call) {
        let Call::Form { form, done } = call else { return };

        let settings = match settings::open(&self.env.db, &self.env.secrets, &self.id).await {
            Ok(settings) => settings.values,
            Err(e) => {
                let _ = done.send(Err(format!("can't read its settings: {e:#}")));
                return;
            },
        };

        let (mut store, _) = match self.store(&settings) {
            Ok(store) => store,
            Err(e) => {
                let _ = done.send(Err(e));
                return;
            },
        };

        let answer = match self.instantiate(&mut store).await {
            Ok(guest) => match store.run_concurrent(async |accessor| self.form(accessor, &guest, form).await).await {
                Ok(Ok(answer)) => answer,
                Ok(Err(crash)) => Err(format!("it crashed: {crash}")),
                Err(e) => Err(format!("it crashed: {}", trap(&e))),
            },
            Err(e) => Err(format!("it crashed: {}", trap(&e))),
        };
        let _ = done.send(answer);
    }

    fn store(&self, settings: &Map<String, Value>) -> Result<(Store<State>, Arc<Context>), String> {
        let host = Context::new(
            &self.id,
            self.approved.clone(),
            settings,
            self.env.clone(),
            self.logs.clone(),
            self.calls.clone(),
        )
        .map_err(|e| format!("{e:#}"))?;
        let host = Arc::new(host);

        let mut store = Store::new(&self.engine, State::new(host.clone(), self.limits.memory));
        store.limiter(|state| &mut state.limits);
        store.epoch_deadline_callback(busy(self.limits.busy));
        store.set_epoch_deadline(1);
        Ok((store, host))
    }

    async fn instance(&self, settings: Map<String, Value>, calls: &mut mpsc::UnboundedReceiver<Call>) -> Outcome {
        let (mut store, host) = match self.store(&settings) {
            Ok(store) => store,
            Err(e) => return Outcome::Failed(e),
        };

        self.set_status(Status::Starting);
        let guest = match self.instantiate(&mut store).await {
            Ok(guest) => guest,
            Err(e) => return Outcome::Crashed(trap(&e)),
        };

        let settings = Value::Object(settings).to_string();
        let limit = self.limits.call;
        let mut receipts: Vec<Receipt> = Vec::new();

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
                            Some(call) => {
                                if let Call::Deliver { done, .. } = &call {
                                    receipts.retain(|r| !r.answered());
                                    receipts.push(done.clone());
                                }
                                running.push(self.deliver(accessor, &guest, &host, call));
                            },
                        },
                        // A pattern that doesn't match would stop polling the calls still running until
                        // the next call came.
                        Some(done) = running.next(), if !running.is_empty() => {
                            if let Err(crash) = done {
                                return Outcome::Crashed(crash);
                            }
                        },
                    }
                }
            })
            .await;

        let outcome = outcome.unwrap_or_else(|e| Outcome::Crashed(trap(&e)));
        if let Outcome::Crashed(crash) = &outcome {
            for receipt in receipts {
                receipt.send(Err(format!("it crashed: {crash}")));
            }
        }
        outcome
    }

    async fn instantiate(&self, store: &mut Store<State>) -> wasmtime::Result<Guest> {
        let instance = self.pre.instantiate_async(&mut *store).await?;
        Ok(Guest {
            lifecycle: self.exports.lifecycle.load(&mut *store, &instance)?,
            timers: self.exports.timers.as_ref().map(|t| t.load(&mut *store, &instance)).transpose()?,
            websockets: self.exports.websockets.as_ref().map(|w| w.load(&mut *store, &instance)).transpose()?,
            events: self.exports.events.as_ref().map(|e| e.load(&mut *store, &instance)).transpose()?,
            notifier: self.exports.notifier.as_ref().map(|n| n.load(&mut *store, &instance)).transpose()?,
            settings: self.exports.settings.as_ref().map(|s| s.load(&mut *store, &instance)).transpose()?,
            user_settings: self.exports.user_settings.as_ref().map(|u| u.load(&mut *store, &instance)).transpose()?,
        })
    }

    /// Hands one call to the guest. An `Err` is a crash; the guest's own errors are logged, or
    /// answered when the call wants an answer.
    async fn deliver(
        &self,
        accessor: &Accessor<State>,
        guest: &Guest,
        host: &Context,
        call: Call,
    ) -> Result<(), String> {
        let limit = self.limits.call;

        match call {
            Call::Fired(name) => {
                let Some(timers) = &guest.timers else { return Ok(()) };
                let result = timed(limit, "a timer", timers.call_fired(accessor, name)).await?;
                self.handled("a timer", result);
            },
            Call::Received { socket, message, done } => {
                let Some(websockets) = &guest.websockets else { return Ok(()) };
                let what = "a WebSocket message";
                let result = timed(limit, what, websockets.call_received(accessor, socket, message)).await;
                let _ = done.send(());
                self.handled(what, result?);
            },
            Call::Closed { socket, code, reason } => {
                net::forget(host, socket);
                let Some(websockets) = &guest.websockets else { return Ok(()) };
                let what = "a closed WebSocket";
                let result = timed(limit, what, websockets.call_closed(accessor, socket, code, reason)).await?;
                self.handled(what, result);
            },
            Call::Form { form, done } => return answer(done, self.form(accessor, guest, form).await),
            Call::View { user, done } => {
                let Some(section) = &guest.user_settings else {
                    let _ = done.send(Err("it has no section in people's settings".into()));
                    return Ok(());
                };
                let result = timed(limit, "its view", section.call_get_view(accessor, user)).await;
                return answer(done, result.map(|view| view.and_then(|v| self.view(convert::view(v)?))));
            },
            Call::Act { user, action, values, done } => {
                let Some(section) = &guest.user_settings else {
                    let _ = done.send(Err("it has no section in people's settings".into()));
                    return Ok(());
                };
                let result = timed(limit, "pressing a button", section.call_act(accessor, user, action, values)).await;
                return answer(
                    done,
                    result.map(|reply| {
                        reply.and_then(|r| match Reply::try_from(r)? {
                            Reply::Replace(view) => Ok(Reply::Replace(self.view(view)?)),
                            other => Ok(other),
                        })
                    }),
                );
            },
            Call::Deliver { delivery, done } => {
                let result = match delivery {
                    Delivery::Events(events) => match &guest.events {
                        Some(hook) => {
                            let events = events.into_iter().map(Into::into).collect();
                            timed(limit, "handling events", hook.call_handle(accessor, events)).await
                        },
                        None => Ok(Err("it doesn't export cobia:ext/event-hook".into())),
                    },
                    Delivery::Notification { user, recipient, notification } => match &guest.notifier {
                        Some(notifier) => {
                            let call = notifier.call_send(accessor, user, recipient, notification.into());
                            timed(limit, "sending a notification", call).await
                        },
                        None => Ok(Err("it doesn't export cobia:ext/notifier".into())),
                    },
                };
                match result {
                    Ok(answer) => done.send(answer),
                    Err(crash) => {
                        done.send(Err(format!("it crashed: {crash}")));
                        return Err(crash);
                    },
                }
            },
            Call::Restart | Call::Stop => {},
        }

        Ok(())
    }

    /// Asks the guest for a form and checks it. An `Err` is a crash.
    async fn form(
        &self,
        accessor: &Accessor<State>,
        guest: &Guest,
        form: Form,
    ) -> Result<Result<Vec<Field>, String>, String> {
        let limit = self.limits.call;
        let fields = match form {
            Form::Settings => match &guest.settings {
                Some(page) => timed(limit, "its settings form", page.call_schema(accessor)).await?,
                None => return Ok(Ok(Vec::new())),
            },
            Form::Recipient => match &guest.notifier {
                Some(notifier) => timed(limit, "its recipient form", notifier.call_recipient(accessor)).await?,
                None => return Ok(Err("it doesn't send notifications".into())),
            },
        };

        let libraries: Vec<String> = self.env.backend.libraries().into_iter().map(|l| l.name).collect();
        Ok(fields
            .into_iter()
            .map(Field::try_from)
            .collect::<Result<Vec<_>, String>>()
            .and_then(|fields| forms::check_form(&fields, &libraries).map(|()| fields))
            .and_then(|fields| match form {
                Form::Recipient if !forms::secrets(&fields).is_empty() => {
                    Err("its recipient form has secret fields, which recipient forms can't have".into())
                },
                _ => Ok(fields),
            }))
    }

    /// Checks a view the guest made.
    fn view(&self, view: Vec<Node>) -> Result<Vec<Node>, String> {
        let libraries: Vec<String> = self.env.backend.libraries().into_iter().map(|l| l.name).collect();
        ui::check(&view, &libraries)?;
        Ok(view)
    }

    fn handled(&self, what: &str, result: Result<(), String>) {
        if let Err(message) = result {
            self.log(Level::Warn, format!("{what} failed: {message}"));
        }
    }
}

/// Waits for a call into the guest, for up to `limit`. An `Err` is a crash.
async fn timed<T>(limit: Duration, what: &str, call: impl Future<Output = wasmtime::Result<T>>) -> Result<T, String> {
    match tokio::time::timeout(limit, call).await {
        Err(_) => Err(format!("{what} took longer than {}s", limit.as_secs())),
        Ok(Err(e)) => Err(trap(&e)),
        Ok(Ok(value)) => Ok(value),
    }
}

/// Answers a call with what the guest said, or that it crashed, which is passed on.
fn answer<T>(
    done: oneshot::Sender<Result<T, String>>,
    result: Result<Result<T, String>, String>,
) -> Result<(), String> {
    match result {
        Ok(answer) => {
            let _ = done.send(answer);
            Ok(())
        },
        Err(crash) => {
            let _ = done.send(Err(format!("it crashed: {crash}")));
            Err(crash)
        },
    }
}

/// Hands an extension what waits in its queue while it runs, one call at a time.
struct Worker {
    id: String,
    env: Arc<Env>,
    retry: Retry,
    logs: Logs,
    calls: mpsc::UnboundedSender<Call>,
    status: watch::Receiver<Status>,
    wake: Arc<Notify>,
}

impl Worker {
    async fn run(mut self) {
        loop {
            if self.status.wait_for(|s| *s == Status::Running).await.is_err() {
                return;
            }

            let due = match queue::next(&self.env.db, &self.id, queue::millis()).await {
                Ok(due) => due,
                Err(e) => {
                    tracing::warn!("can't read {}'s queue: {e}", self.id);
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                },
            };

            let Some(due) = due else {
                let wait = match queue::next_due(&self.env.db, &self.id).await {
                    Ok(Some(at)) => Duration::from_millis((at - queue::millis()).max(0) as u64),
                    _ => Duration::from_secs(3600),
                };
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {},
                    _ = self.wake.notified() => {},
                    _ = self.status.changed() => {},
                }
                continue;
            };

            let (what, delivery) = match self.delivery(&due).await {
                Some(found) => found,
                None => {
                    self.finish(due.id).await;
                    continue;
                },
            };

            let (done, answer) = Receipt::new();
            if self.calls.send(Call::Deliver { delivery, done }).is_err() {
                return;
            }

            match answer.await {
                Ok(Ok(())) => self.finish(due.id).await,
                Ok(Err(error)) => match queue::failed(&self.env.db, due.id, &error, &self.retry, queue::millis()).await
                {
                    Ok(true) => {
                        self.log(Level::Error, format!("{what} kept failing, so it's on the failed list: {error}"))
                    },
                    Ok(false) => self.log(Level::Warn, format!("{what} failed, and will be tried again: {error}")),
                    Err(e) => tracing::warn!("can't note that {}'s call failed: {e}", self.id),
                },
                // The instance went away before it answered, for another reason. The call comes
                // again once the extension runs.
                Err(_) => {
                    let _ = self.status.changed().await;
                },
            }
        }
    }

    /// What to hand over for `due`, and what to call it in the log. None when there's nothing
    /// left to hand over.
    async fn delivery(&self, due: &queue::Due) -> Option<(&'static str, Delivery)> {
        match due.kind {
            queue::Kind::Event => {
                let events: Vec<Hooked> =
                    due.items.iter().filter_map(|item| serde_json::from_value(item.clone()).ok()).collect();
                let what = if events.len() == 1 { "an event" } else { "a batch of events" };
                (!events.is_empty()).then_some((what, Delivery::Events(events)))
            },
            queue::Kind::Notification => {
                let mut notification: Queued = serde_json::from_value(due.items.first()?.clone()).ok()?;
                let channel = match channels::get(&self.env.db, &self.id, notification.user).await {
                    Ok(channel) => channel?,
                    Err(e) => {
                        tracing::warn!("can't read a notification channel: {e}");
                        return None;
                    },
                };

                if let Some(link) = notification.link.take() {
                    notification.link = Some(match self.env.backend.public_url() {
                        Some(base) if link.starts_with('/') => format!("{}{link}", base.trim_end_matches('/')),
                        _ => link,
                    });
                }

                let recipient = Value::Object(channel.recipient).to_string();
                let delivery = Delivery::Notification { user: notification.user, recipient, notification };
                Some(("a notification", delivery))
            },
        }
    }

    async fn finish(&self, id: i64) {
        if let Err(e) = queue::done(&self.env.db, id).await {
            tracing::warn!("can't take a call off {}'s queue: {e}", self.id);
        }
    }

    fn log(&self, level: Level, message: String) {
        self.logs.write(&self.id, level, message);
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
