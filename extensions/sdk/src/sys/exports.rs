// SPDX-License-Identifier: MPL-2.0

//! The exports of each registry, implemented for an extension's type. `#[export]` hands them to
//! the registry's export macro.

use std::any::Any;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use serde_json::Value;

use super::bindings::{event_hook, lifecycle, notifier, settings, timer_handler, websocket_handler};
use super::wasm::field;
use crate::events::{Episode, Event, Events, Imported, Request, ScanFinished, ScanStarted};
use crate::notifier::{Notification, NotificationKind, Notifier};
use crate::timers::Timers;
use crate::websocket::{Socket, Sockets};
use crate::{Extension, Library, Settings, User};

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

pub struct NotifierExport<T>(PhantomData<T>);

impl<T: Notifier> notifier::exports::tinystream::ext::notifier::Guest for NotifierExport<T> {
    async fn recipient() -> Vec<notifier::exports::tinystream::ext::notifier::Field> {
        T::Recipient::fields().await.into_iter().map(field).collect()
    }

    async fn send(
        user: i64,
        recipient: String,
        n: notifier::exports::tinystream::ext::notifier::Notification,
    ) -> Result<(), String> {
        use notifier::exports::tinystream::ext::notifier::NotificationKind as Kind;

        let to = values::<T::Recipient>(&recipient)?;
        let kind = match n.kind {
            Kind::Aired => NotificationKind::Aired,
            Kind::Ready => NotificationKind::Ready,
            Kind::Invite => NotificationKind::Invite,
            Kind::Request => NotificationKind::Request,
            Kind::RequestApproved => NotificationKind::RequestApproved,
            Kind::RequestDeclined => NotificationKind::RequestDeclined,
            Kind::Clip => NotificationKind::Clip,
            Kind::ClipReady => NotificationKind::ClipReady,
            Kind::Other => NotificationKind::Other,
        };
        let notification = Notification {
            user: User::from_id(user),
            kind,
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
        use event_hook::exports::tinystream::ext::event_hook as wit;

        let request = |r: wit::Request| Request {
            id: r.id,
            user: User::from_id(r.user),
            library: r.library.map(Library::new),
            title_id: r.title_id,
            name: r.name,
            year: r.year,
            poster: r.poster,
            note: r.note,
        };
        let events = events
            .into_iter()
            .map(|event| match event {
                wit::Event::Imported(i) => Event::Imported(Imported {
                    library: Library::new(i.library),
                    show: i.show,
                    item: i.item,
                    episodes: i.episodes.into_iter().map(|e| Episode { season: e.season, number: e.number }).collect(),
                }),
                wit::Event::ScanStarted(s) => Event::ScanStarted(ScanStarted { library: Library::new(s.library) }),
                wit::Event::ScanFinished(s) => Event::ScanFinished(ScanFinished {
                    library: Library::new(s.library),
                    titles: s.titles,
                    videos: s.videos,
                    skipped: s.skipped,
                }),
                wit::Event::RequestCreated(r) => Event::RequestCreated(request(r)),
                wit::Event::RequestApproved(r) => Event::RequestApproved(request(r)),
                wit::Event::RequestDeclined(r) => Event::RequestDeclined(request(r)),
            })
            .collect();
        running::<T>()?.handle(events).await.map_err(|e| crate::error::shown(&e))
    }
}
