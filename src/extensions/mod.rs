// SPDX-License-Identifier: AGPL-3.0-or-later

//! Extensions: WebAssembly components the server runs, which plug into registries and call the
//! host API. Their data lives in the database whether or not this build can run them.

#![cfg_attr(not(feature = "extensions"), allow(dead_code))]

#[cfg(feature = "extensions")]
mod backend;
pub mod channels;
pub mod forms;
pub mod hooks;
pub mod links;
pub mod logs;
pub mod manifest;
pub mod queue;
#[cfg(feature = "extensions")]
mod runtime;
pub mod settings;
pub mod store;
pub mod ui;

use std::sync::Arc;

use crate::state::AppState;

/// What an extension can plug into, besides what every extension does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registry {
    EventHook,
    Notifier,
    Settings,
    UserSettings,
}

/// Why settings weren't saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// Meant for whoever filled the form in.
    #[error("{0}")]
    Refused(String),
    #[error(transparent)]
    Failed(#[from] anyhow::Error),
}

impl From<sqlx::Error> for SaveError {
    fn from(e: sqlx::Error) -> Self {
        Self::Failed(e.into())
    }
}

/// The extension runtime, once the server has started it.
#[derive(Default)]
pub struct Extensions {
    #[cfg(feature = "extensions")]
    runtime: std::sync::OnceLock<Arc<runtime::Runtime>>,
}

impl Extensions {
    #[cfg(feature = "extensions")]
    fn runtime(&self) -> Result<&runtime::Runtime, String> {
        self.runtime.get().map(|r| &**r).ok_or_else(|| "extensions haven't started yet".into())
    }

    /// The extensions that plug into `registry`, running or not, by ID.
    pub async fn registered(&self, registry: Registry) -> Vec<String> {
        #[cfg(feature = "extensions")]
        if let Ok(runtime) = self.runtime() {
            return runtime.registered(registry).await;
        }

        let _ = registry;
        Vec::new()
    }

    pub async fn running(&self, id: &str) -> bool {
        #[cfg(feature = "extensions")]
        if let Ok(runtime) = self.runtime() {
            return runtime.status(id).await == Some(runtime::Status::Running);
        }

        let _ = id;
        false
    }

    /// Starts the runtime and every enabled extension.
    pub fn spawn(state: &Arc<AppState>) {
        #[cfg(feature = "extensions")]
        {
            let env = runtime::Env {
                db: state.db.clone(),
                secrets: state.secrets.clone(),
                backend: Arc::new(backend::Server(Arc::downgrade(state))),
                dir: state.paths.extensions_dir(),
            };

            let events = state.events.forward();

            match runtime::Runtime::new(env, Default::default()) {
                Ok(runtime) => {
                    let runtime = Arc::new(runtime);
                    let _ = state.extensions.runtime.set(runtime.clone());
                    if let Some(events) = events {
                        let runtime = runtime.clone();
                        tokio::spawn(async move { runtime.listen(events).await });
                    }
                    tokio::spawn(async move { runtime.start_all().await });
                },
                Err(e) => tracing::error!("can't start the extension runtime: {e:#}"),
            }
        }

        #[cfg(not(feature = "extensions"))]
        let _ = state;
    }
}
