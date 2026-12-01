// SPDX-License-Identifier: MPL-2.0

//! The exports of each registry, implemented for an extension's type. `#[export]` hands them to
//! the registry's export macro.

use std::any::Any;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use serde_json::Value;

use super::bindings::{lifecycle, settings, timer_handler, websocket_handler};
use super::wasm::field;
use crate::timers::Timers;
use crate::websocket::{Socket, Sockets};
use crate::{Extension, Settings};

thread_local! {
    /// The running extension, once `start` gave it.
    static RUNNING: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// The running extension.
fn running<T: 'static>() -> Result<Rc<T>, String> {
    let running = RUNNING.with(|r| r.borrow().clone()).ok_or("the extension hasn't started")?;
    running.downcast().map_err(|_| "the extension isn't the one that started".into())
}

/// Reads a form's values, sent as a JSON object.
pub(crate) fn values<S: Settings>(json: &str) -> Result<S, String> {
    let values: Value = serde_json::from_str(json).map_err(|e| format!("the values aren't JSON: {e}"))?;
    let Value::Object(values) = values else { return Err("the values aren't a JSON object".into()) };
    S::from_values(&values)
}

pub struct Lifecycle<T>(PhantomData<T>);

impl<T: Extension> lifecycle::exports::tinystream::ext::lifecycle::Guest for Lifecycle<T> {
    async fn start(settings: String) -> Result<(), String> {
        let settings = values::<T::Settings>(&settings)?;
        let extension = T::start(settings).await.map_err(|e| crate::error::shown(&e))?;
        RUNNING.with(|r| *r.borrow_mut() = Some(Rc::new(extension)));
        Ok(())
    }
}

pub struct SettingsPage<T>(PhantomData<T>);

impl<T: Extension> settings::exports::tinystream::ext::settings::Guest for SettingsPage<T> {
    async fn schema() -> Vec<settings::exports::tinystream::ext::settings::Field> {
        T::Settings::fields().await.into_iter().map(field).collect()
    }
}

pub struct TimerHandler<T>(PhantomData<T>);

impl<T: Timers> timer_handler::exports::tinystream::ext::timer_handler::Guest for TimerHandler<T> {
    async fn fired(name: String) -> Result<(), String> {
        running::<T>()?.fired(&name).await.map_err(|e| crate::error::shown(&e))
    }
}

pub struct WebsocketHandler<T>(PhantomData<T>);

impl<T: Sockets> websocket_handler::exports::tinystream::ext::websocket_handler::Guest for WebsocketHandler<T> {
    async fn received(
        socket: u64,
        message: super::bindings::tinystream::ext::websocket::Message,
    ) -> Result<(), String> {
        let message = super::wasm::from_message(message);
        running::<T>()?.received(Socket(socket), message).await.map_err(|e| crate::error::shown(&e))
    }

    async fn closed(socket: u64, code: u16, reason: String) -> Result<(), String> {
        running::<T>()?.closed(Socket(socket), code, &reason).await.map_err(|e| crate::error::shown(&e))
    }
}
