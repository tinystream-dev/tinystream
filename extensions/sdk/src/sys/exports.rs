// SPDX-License-Identifier: MPL-2.0

//! The exports of each registry, implemented for an extension's type. `#[export]` hands them to
//! the registry's export macro.

use std::any::Any;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use serde_json::Value;

use super::bindings::tinystream::ext::ui;
use super::bindings::{event_hook, lifecycle, notifier, settings, timer_handler, user_settings, websocket_handler};
use crate::events::Events;
use crate::notifier::{Notification, Notifier};
use crate::timers::Timers;
use crate::user_settings::{Action, UserSettings, Values};
use crate::view::{Reply, View};
use crate::websocket::{Socket, Sockets};
use crate::{Extension, Settings, User};

thread_local! {
    /// The running extension, once `start` gave it.
    static RUNNING: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// The running extension, if it's a `T`.
pub fn current<T: 'static>() -> Option<Rc<T>> {
    RUNNING.with(|r| r.borrow().clone())?.downcast().ok()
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
        T::Settings::fields().await.into_iter().map(Into::into).collect()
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
        running::<T>()?.received(Socket(socket), message.into()).await.map_err(|e| crate::error::shown(&e))
    }

    async fn closed(socket: u64, code: u16, reason: String) -> Result<(), String> {
        running::<T>()?.closed(Socket(socket), code, &reason).await.map_err(|e| crate::error::shown(&e))
    }
}

pub struct NotifierExport<T>(PhantomData<T>);

impl<T: Notifier> notifier::exports::tinystream::ext::notifier::Guest for NotifierExport<T> {
    async fn recipient() -> Vec<notifier::exports::tinystream::ext::notifier::Field> {
        T::Recipient::fields().await.into_iter().map(Into::into).collect()
    }

    async fn send(
        user: i64,
        recipient: String,
        n: notifier::exports::tinystream::ext::notifier::Notification,
    ) -> Result<(), String> {
        let to = values::<T::Recipient>(&recipient)?;
        let notification = Notification {
            user: User::from_id(user),
            kind: n.kind.into(),
            title: n.title,
            body: n.body,
            image: n.image,
            link: n.link,
            priority: n.priority,
            created_at: n.created_at,
        };
        running::<T>()?.send(to, notification).await.map_err(|e| crate::error::shown(&e))
    }
}

pub struct EventHook<T>(PhantomData<T>);

impl<T: Events> event_hook::exports::tinystream::ext::event_hook::Guest for EventHook<T> {
    async fn handle(events: Vec<event_hook::exports::tinystream::ext::event_hook::Event>) -> Result<(), String> {
        let events = events.into_iter().map(Into::into).collect();
        running::<T>()?.handle(events).await.map_err(|e| crate::error::shown(&e))
    }
}

fn view<A: Action>(view: &View<A>) -> Vec<ui::Node> {
    view.flatten().into_iter().map(|(parent, node)| ui::Node { parent, component: node.into() }).collect()
}

pub struct UserSettingsExport<T>(PhantomData<T>);

impl<T: UserSettings> user_settings::exports::tinystream::ext::user_settings::Guest for UserSettingsExport<T> {
    async fn get_view(user: i64) -> Result<Vec<ui::Node>, String> {
        let shown = running::<T>()?.view(User::from_id(user)).await.map_err(|e| crate::error::shown(&e))?;
        Ok(view(&shown))
    }

    async fn act(user: i64, action: String, values: String) -> Result<ui::Reply, String> {
        let pressed = T::Action::decode(&action).ok_or_else(|| format!("there's no action called {action}"))?;
        let values: Value = serde_json::from_str(&values).map_err(|e| format!("the values aren't JSON: {e}"))?;
        let Value::Object(values) = values else { return Err("the values aren't a JSON object".into()) };
        let reply = running::<T>()?
            .act(User::from_id(user), pressed, Values::from(values))
            .await
            .map_err(|e| crate::error::shown(&e))?;
        Ok(match reply {
            Reply::Refresh => ui::Reply::Refresh,
            Reply::Replace(v) => ui::Reply::Replace(view(&v)),
            Reply::Navigate(to) => ui::Reply::Navigate(to),
            Reply::Toast(message) => ui::Reply::Toast(message),
        })
    }
}
