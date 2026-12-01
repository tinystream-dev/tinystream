// SPDX-License-Identifier: AGPL-3.0-or-later

//! Extensions: WebAssembly components the server runs, which plug into registries and call the
//! host API. Their data lives in the database whether or not this build can run them.

#![cfg_attr(not(feature = "extensions"), allow(dead_code, unused_variables))]

#[cfg(feature = "extensions")]
mod backend;
pub mod channels;
pub mod data;
pub mod forms;
pub mod hooks;
pub mod keys;
pub mod links;
pub mod logs;
pub mod manifest;
pub mod queue;
#[cfg(feature = "extensions")]
mod runtime;
pub mod settings;
pub mod signing;
pub mod store;
pub mod ui;

use std::sync::Arc;

use serde_json::{Map, Value};

use self::forms::Field;
use self::manifest::{Capabilities, Manifest};
use self::signing::Signers;
use self::ui::{Node, Reply};
use crate::state::AppState;

#[cfg(not(feature = "extensions"))]
const OFF: &str = "this tinystream was built without extensions";

/// What an extension can plug into, besides what every extension does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registry {
    EventHook,
    Notifier,
    Settings,
    UserSettings,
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

/// What installing a `.wasm` would do, for the admin to approve.
#[derive(Debug, Clone)]
pub struct Inspection {
    pub manifest: Manifest,
    /// The keys of its signatures.
    pub keys: Vec<String>,
    pub signers: Signers,
    /// The author key its updates have to be signed with, from an earlier install.
    pub pinned: Option<String>,
    /// The version installed now, when it's an update.
    pub installed: Option<String>,
    /// What installing it approves: everything it asks for, or for an update, only what's new.
    pub asks: Capabilities,
}

impl Inspection {
    /// Whether it isn't signed by the key it's pinned to, so installing it trusts another.
    pub fn key_changed(&self) -> bool {
        self.pinned.as_ref().is_some_and(|pinned| !self.signers.authors.contains(pinned))
    }

    /// The author key installing it pins.
    pub fn author(&self) -> Option<&str> {
        self.signers.author(self.pinned.as_deref())
    }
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
            return runtime.status(id).await == Some(Status::Running);
        }

        let _ = id;
        false
    }

    /// `id`'s settings form, with nothing in it when it has no settings. Errors are meant for
    /// whoever asked.
    pub async fn settings_form(&self, id: &str) -> Result<Vec<Field>, String> {
        #[cfg(feature = "extensions")]
        return self.runtime()?.settings_form(id).await;

        #[cfg(not(feature = "extensions"))]
        return Err(OFF.into());
    }

    /// Checks `values` against `id`'s settings form, saves them, and starts it again with them.
    /// Settings left out stay as they are; `null` removes one.
    pub async fn save_settings(&self, id: &str, values: &Map<String, Value>) -> Result<(), SaveError> {
        #[cfg(feature = "extensions")]
        return self.runtime().map_err(SaveError::Refused)?.save_settings(id, values).await;

        #[cfg(not(feature = "extensions"))]
        return Err(SaveError::Refused(OFF.into()));
    }

    /// `user`'s view of `id`'s section in their settings.
    pub async fn user_view(&self, id: &str, user: i64) -> Result<Vec<Node>, String> {
        #[cfg(feature = "extensions")]
        return self.runtime()?.user_view(id, user).await;

        #[cfg(not(feature = "extensions"))]
        return Err(OFF.into());
    }

    /// Hands `id` the action of a button `user` pressed in its section, with the values in its
    /// inputs, and returns what happens next.
    pub async fn act(&self, id: &str, user: i64, action: &str, values: &Map<String, Value>) -> Result<Reply, String> {
        #[cfg(feature = "extensions")]
        return self.runtime()?.act(id, user, action, values).await;

        #[cfg(not(feature = "extensions"))]
        return Err(OFF.into());
    }

    /// What people fill in to get notifications through `id`.
    pub async fn recipient_form(&self, id: &str) -> Result<Vec<Field>, String> {
        #[cfg(feature = "extensions")]
        return self.runtime()?.recipient_form(id).await;

        #[cfg(not(feature = "extensions"))]
        return Err(OFF.into());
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
        #[cfg(feature = "extensions")]
        return self.runtime().map_err(SaveError::Refused)?.save_channel(id, user, recipient, kinds).await;

        #[cfg(not(feature = "extensions"))]
        return Err(SaveError::Refused(OFF.into()));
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
                maintainers: signing::maintainers(),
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
