// SPDX-License-Identifier: MPL-2.0

#![doc = include_str!("../README.md")]

extern crate self as cobia_sdk;

#[doc(hidden)]
#[path = "private.rs"]
pub mod __private;
pub mod accounts;
mod error;
pub mod events;
mod extension;
pub mod form;
pub mod http;
pub mod library;
pub mod log;
pub mod metadata;
mod notifier;
pub mod server;
mod settings;
pub mod store;
#[doc(hidden)]
pub mod sys;
mod task;
#[cfg(not(target_arch = "wasm32"))]
pub mod testing;
pub mod timers;
mod user_settings;
pub mod users;
pub mod view;
pub mod websocket;

pub use anyhow::{Context, Error, Result, anyhow, bail, ensure};
pub use cobia_sdk_macros::{Action, Choices, Settings, export, test};
pub use serde_json::{Value, json};
pub use url::Url;

pub use crate::error::HostError;
pub use crate::events::Events;
pub use crate::extension::Extension;
pub use crate::notifier::{Notification, NotificationKind, Notifier};
pub use crate::settings::{Choices, Library, Map, PerLibrary, Secret, Setting, Settings};
pub use crate::task::spawn;
pub use crate::timers::Timers;
pub use crate::user_settings::{Action, UserSettings, Values};
pub use crate::users::User;
pub use crate::websocket::Sockets;

/// Everything most extensions use, in one import.
pub mod prelude {
    pub use crate::events::{Episode, Event, Imported, Request, ScanFinished, ScanStarted};
    pub use crate::form::Field;
    pub use crate::view::{self, Reply, View};
    pub use crate::{
        Action, Choices, Context, Events, Extension, Library, Map, Notification, NotificationKind, Notifier, Result,
        Secret, Settings, Sockets, Timers, Url, User, UserSettings, Values, accounts, anyhow, bail, debug, ensure,
        error, export, http, info, json, library, metadata, spawn, store, timers, warn, websocket,
    };
}
