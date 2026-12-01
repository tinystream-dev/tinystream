// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions can call. Every capability is checked against what the admin approved.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context as TaskContext, Poll};
use std::time::Duration;

use tokio::io::AsyncWrite;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use wasmtime::component::{Accessor, HasData, ResourceTable};
use wasmtime::{StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::cli::{IsTerminal, StdoutStream};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use super::bindings::tinystream::ext::types::Error;
use super::bindings::tinystream::ext::{log, server, store, timers, types};
use super::{Call, Env};
use crate::extensions::logs::{Level, Logs};
use crate::extensions::manifest::Capabilities;
use crate::extensions::store as kv;

const MOST_TIMERS: usize = 256;
const SHORTEST_TIMER: u64 = 10;

/// What extensions reach in the rest of tinystream.
pub trait Backend: Send + Sync + 'static {
    fn public_url(&self) -> Option<String>;
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!("database error in an extension call: {e}");
        Error::Failed("database error, see the server log".into())
    }
}

/// One instance's view of the server, shared by its host calls.
pub struct Context {
    pub id: String,
    pub approved: Capabilities,
    pub env: Arc<Env>,
    pub logs: Logs,
    pub calls: mpsc::UnboundedSender<Call>,
}

impl Context {
    pub fn new(
        id: &str,
        approved: Capabilities,
        env: Arc<Env>,
        logs: Logs,
        calls: mpsc::UnboundedSender<Call>,
    ) -> Self {
        Self { id: id.to_string(), approved, env, logs, calls }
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

impl timers::Host for State {
    fn set(&mut self, name: String, delay_ms: u64, every_ms: Option<u64>) {
        if !self.timers.contains_key(&name) && self.timers.len() >= MOST_TIMERS {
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

        if let Some(old) = self.timers.insert(name, task.abort_handle()) {
            old.abort();
        }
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
