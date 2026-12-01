// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions can call. Every capability is checked against what the admin approved.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context as TaskContext, Poll};

use tokio::io::AsyncWrite;
use wasmtime::component::{HasData, ResourceTable};
use wasmtime::{StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::cli::{IsTerminal, StdoutStream};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use super::Env;
use super::bindings::tinystream::ext::{log, server};
use crate::extensions::logs::{Level, Logs};

/// What extensions reach in the rest of tinystream.
pub trait Backend: Send + Sync + 'static {
    fn public_url(&self) -> Option<String>;
}

/// One instance's view of the server, shared by its host calls.
pub struct Context {
    pub id: String,
    pub env: Arc<Env>,
    pub logs: Logs,
}

impl Context {
    pub fn new(id: &str, env: Arc<Env>, logs: Logs) -> Self {
        Self { id: id.to_string(), env, logs }
    }

    pub fn log(&self, level: Level, message: impl Into<String>) {
        self.logs.write(&self.id, level, message);
    }
}

/// The store's data: WASI's sandbox, the limits, and the host context.
pub struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    pub limits: StoreLimits,
    pub host: Arc<Context>,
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
