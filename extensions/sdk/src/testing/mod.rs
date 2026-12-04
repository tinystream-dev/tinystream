// SPDX-License-Identifier: MPL-2.0

//! Testing extensions natively, with `cargo test`, against a fake tinystream with virtual time.
//!
//! ```ignore
//! use tinysdk::testing::TestHost;
//!
//! #[tinysdk::test]
//! async fn starts() -> tinysdk::Result<()> {
//!     let host = TestHost::<Ntfy>::new();
//!     host.start(Config { server: "https://ntfy.sh".parse()?, token: None }).await?;
//!     assert!(host.logged("ready"));
//!     Ok(())
//! }
//! ```

mod capabilities;
mod executor;
pub(crate) mod host;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::Value;

pub use self::executor::run;
pub use self::host::Connection;
use self::host::{Batch, Queued, State};
use crate::accounts::Identity;
use crate::events::{Event, Events};
use crate::form::Field;
use crate::http::{self, Body, Response};
use crate::library::{Item, ItemKind, LibraryInfo, LibraryKind, Provider};
use crate::log::Level;
use crate::metadata::Title;
use crate::notifier::{Notification, Notifier};
use crate::user_settings::{UserSettings, Values};
use crate::users::{Account, NewInvite, NewRequest, RequestState, User};
use crate::view::{Reply, View};
use crate::websocket::{Message, Socket, Sockets};
use crate::{Extension, Library, Result, Settings};

/// How long tinystream waits to hand failed events over again, doubling each time up to
/// [`LONGEST_RETRY`].
const FIRST_RETRY: Duration = Duration::from_secs(10);
const LONGEST_RETRY: Duration = Duration::from_secs(3600);
/// How long events can keep failing before they go on the failed list.
const GIVE_UP_AFTER: Duration = Duration::from_secs(24 * 3600);

/// A fake tinystream to run an extension against in tests: it holds the extension's settings,
/// store and timers, answers its HTTP requests with the responses a test gives, and keeps what it
/// did for the test to look at.
///
/// Its clock is virtual. Sleeps end as soon as everything waits on them, and
/// [`advance`](TestHost::advance) moves time on, firing timers and handing over batched events
/// on the way.
pub struct TestHost<T: Extension> {
    state: Rc<RefCell<State>>,
    extension: RefCell<Option<Rc<T>>>,
}

impl<T: Extension> Default for TestHost<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Extension> TestHost<T> {
    /// A tinystream for the test running on this thread. Tests make one before anything calls into
    /// tinystream.
    pub fn new() -> Self {
        let state = Rc::new(RefCell::new(State::new(T::MANIFEST)));
        host::install(state.clone());
        Self { state, extension: RefCell::new(None) }
    }

    pub(crate) fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.borrow_mut())
    }

    /// Starts the extension with `settings`, as tinystream does when it's installed and whenever
    /// its settings change. What it set up when it last started, like its timers, goes away.
    pub async fn start(&self, settings: T::Settings) -> Result<()> {
        self.with(|s| {
            s.settings = settings.to_values();
            s.timers.clear();
            s.closing.clear();
            for connection in s.connections.values_mut() {
                connection.open = false;
            }
        });
        self.extension.replace(None);
        self.with(|s| s.running = None);
        let extension = Rc::new(T::start(settings).await?);
        self.with(|s| s.running = Some(extension.clone()));
        self.extension.replace(Some(extension));
        self.settle().await;
        Ok(())
    }

    /// Starts the extension with settings as tinystream saves them, a JSON object, so reading them
    /// is tested too.
    pub async fn start_with(&self, values: Value) -> Result<()> {
        let Value::Object(values) = values else { anyhow::bail!("settings are a JSON object") };
        let settings = T::Settings::from_values(&values).map_err(anyhow::Error::msg)?;
        self.start(settings).await
    }

    /// The running extension.
    ///
    /// # Panics
    ///
    /// When it hasn't started.
    pub fn extension(&self) -> Rc<T> {
        self.extension.borrow().clone().expect("the extension hasn't started; call TestHost::start first")
    }

    /// The settings form, as every client draws it.
    pub async fn settings_form(&self) -> Vec<Field> {
        T::Settings::fields().await
    }

    /// Tells the extension `event` happened, if it hears about its kind. It's handed over now and
    /// its result given back, unless its kind is batched: then it waits for its batch, which
    /// [`advance`](TestHost::advance) hands over once its window closes.
    ///
    /// Events that fail are handed over again as time passes, as tinystream does, waiting 10s
    /// and then twice as long each time, up to an hour. Once they've failed for a day, they go on
    /// the [failed list](TestHost::failed_events).
    pub async fn emit(&self, event: Event) -> Result<()>
    where
        T: Events,
    {
        let Some(subscription) = T::EVENTS.iter().find(|s| s.kind == event.kind()) else { return Ok(()) };
        let Some(window) = subscription.batch else { return self.hand_over(vec![event], 0, None).await };

        self.with(|s| {
            let key = format!("{}:{}", event.kind(), event.field(window.by));
            let now = s.now;
            match s.batches.iter_mut().find(|b| b.key == key) {
                Some(batch) => {
                    batch.events.push(event);
                    batch.due = (now + window.quiet).min(batch.created + window.at_most);
                },
                None => s.batches.push(Batch { key, created: now, events: vec![event], due: now + window.quiet }),
            }
        });
        Ok(())
    }

    /// Hands `events` to the extension, and queues them to be handed over again if that fails.
    async fn hand_over(&self, events: Vec<Event>, attempts: u32, failing_since: Option<Duration>) -> Result<()> {
        let (Some(handle), Some(extension)) = (T::handlers().handle, self.extension.borrow().clone()) else {
            return Ok(());
        };
        let result = handle(&extension, events.clone()).await;
        self.settle().await;

        if let Err(e) = &result {
            self.with(|s| {
                let failing_since = failing_since.unwrap_or(s.now);
                if s.now.saturating_sub(failing_since) >= GIVE_UP_AFTER {
                    s.failed.push((events, format!("{e:#}")));
                } else {
                    let wait = FIRST_RETRY.saturating_mul(1 << attempts.min(16)).min(LONGEST_RETRY);
                    s.queue.push(Queued { events, due: s.now + wait, attempts: attempts + 1, failing_since });
                }
            });
        }
        result
    }

    /// Events that kept failing for a day, with the last error, oldest first.
    pub fn failed_events(&self) -> Vec<(Vec<Event>, String)> {
        self.with(|s| s.failed.clone())
    }

    /// The form each person fills in to get notifications from the extension.
    pub async fn recipient_form(&self) -> Vec<Field>
    where
        T: Notifier,
    {
        T::Recipient::fields().await
    }

    /// Hands the extension a notification to send `to` someone, as tinystream does for people who
    /// turned it on. The notification says who it's for.
    pub async fn notify(&self, to: T::Recipient, notification: Notification) -> Result<()>
    where
        T: Notifier,
    {
        let result = self.extension().send(to, notification).await;
        self.settle().await;
        result
    }

    /// The extension's section in `user`'s settings.
    pub async fn view(&self, user: User) -> Result<View<T::Action>>
    where
        T: UserSettings,
    {
        self.extension().view(user).await
    }

    /// Presses a button with `action` in `user`'s section, with its inputs' `values`.
    pub async fn act(&self, user: User, action: T::Action, values: Values) -> Result<Reply<T::Action>>
    where
        T: UserSettings,
    {
        let result = self.extension().act(user, action, values).await;
        self.settle().await;
        result
    }

    /// Whose sections the extension said changed, oldest first, with `None` for everyone's.
    pub fn views_changed(&self) -> Vec<Option<User>> {
        self.with(|s| s.views_changed.clone())
    }

    /// What the extension wrote to its log, oldest first.
    pub fn logs(&self) -> Vec<(Level, String)> {
        self.with(|s| s.logs.clone())
    }

    /// Whether the extension wrote a line containing `text` to its log.
    pub fn logged(&self, text: &str) -> bool {
        self.with(|s| s.logs.iter().any(|(_, line)| line.contains(text)))
    }

    /// The virtual time.
    pub fn now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + self.with(|s| s.now)
    }

    /// Moves the virtual clock on by `by`, firing the timers due on the way, handing over batches
    /// of events whose window closed, and events to try again, in order. Connections the
    /// extension closed are heard closing first.
    pub async fn advance(&self, by: Duration) {
        let target = self.with(|s| s.now + by);

        for (socket, code, reason) in self.with(|s| std::mem::take(&mut s.closing)) {
            let (Some(closed), Some(extension)) = (T::handlers().closed, self.extension.borrow().clone()) else {
                continue;
            };
            if let Err(e) = closed(&extension, socket, code, &reason).await {
                self.with(|s| s.logs.push((Level::Warn, format!("a closed WebSocket failed: {e:#}"))));
            }
        }
        self.settle().await;

        loop {
            let next = self.with(|s| {
                let timers = s.timers.values().map(|t| t.due);
                let batches = s.batches.iter().map(|b| b.due);
                let queue = s.queue.iter().map(|q| q.due);
                timers.chain(batches).chain(queue).chain(s.next_sleeper()).min().filter(|next| *next <= target)
            });
            let Some(next) = next else { break };

            let (timers, batches, queued) = self.with(|s| {
                s.set_now(next);
                let now = s.now;
                let batches: Vec<Batch> = s.batches.extract_if(.., |b| b.due <= now).collect();
                let queued: Vec<Queued> = s.queue.extract_if(.., |q| q.due <= now).collect();
                (s.due_timers(), batches, queued)
            });
            for name in timers {
                self.fire(&name).await;
            }
            for batch in batches {
                let _ = self.hand_over(batch.events, 0, None).await;
            }
            for queued in queued {
                let _ = self.hand_over(queued.events, queued.attempts, Some(queued.failing_since)).await;
            }
            self.settle().await;
        }

        self.with(|s| s.set_now(target));
        self.settle().await;
    }

    async fn fire(&self, name: &str) {
        let (Some(fired), Some(extension)) = (T::handlers().fired, self.extension.borrow().clone()) else { return };
        if let Err(e) = fired(&extension, name).await {
            self.with(|s| s.logs.push((Level::Warn, format!("a timer failed: {e:#}"))));
        }
        self.settle().await;
    }

    /// Waits until what the extension [spawned](crate::spawn) waits on something only the test or
    /// the clock can give, like a message on a connection. Calling into the extension does it
    /// too, so tests rarely need it.
    pub async fn settle(&self) {
        executor::settle().await
    }

    /// The timers set now, by name, with how long until each goes off.
    pub fn timers(&self) -> Vec<(String, Duration)> {
        self.with(|s| s.timers.iter().map(|(name, t)| (name.clone(), t.due.saturating_sub(s.now))).collect())
    }

    /// Adds a library, whose shows and movies get their metadata from `provider`.
    pub fn add_library(&self, name: &str, kind: LibraryKind, provider: Option<Provider>) {
        self.with(|s| s.libraries.push(LibraryInfo { name: Library::new(name), kind, provider }));
    }

    /// Adds a show or movie to `library`, and gives its ID.
    pub fn add_item(&self, library: &str, kind: ItemKind, title: &str) -> i64 {
        self.add(Item {
            id: 0,
            library: Library::new(library),
            kind,
            title: title.into(),
            year: None,
            overview: None,
            poster: None,
            provider: None,
            provider_id: None,
        })
    }

    /// Adds a show or movie described in full, with a new ID, and gives the ID.
    pub fn add(&self, item: Item) -> i64 {
        self.with(|s| {
            let id = s.items.len() as i64 + 1;
            s.items.push(Item { id, ..item });
            id
        })
    }

    /// Makes `title` one that `library`'s provider knows, found with
    /// [`metadata::find_titles`](crate::metadata::find_titles).
    pub fn add_title(&self, library: &str, title: Title) {
        self.with(|s| s.titles.push((library.into(), title)));
    }

    /// Adds a tinystream account, and gives it.
    pub fn add_user(&self, username: &str, admin: bool) -> User {
        self.with(|s| {
            let user = User::from_id(s.accounts.len() as i64 + 1);
            s.accounts.push(Account { user, username: username.into(), admin });
            user
        })
    }

    /// Opens a link from [`accounts::link_url`](crate::accounts::link_url) as `user`, which links
    /// its identity to them, and says whether it did: links work for 10 minutes.
    ///
    /// # Panics
    ///
    /// When the extension didn't hand out `url`, or it was opened already.
    pub fn open_link(&self, url: &str, user: User) -> bool {
        self.with(|s| {
            let at = s.link_urls.iter().position(|(u, ..)| u == url).expect("the extension handed out this link");
            let (_, identity, handed_out) = s.link_urls.remove(at);
            let fresh = s.now.saturating_sub(handed_out) < Duration::from_secs(10 * 60);
            if fresh {
                s.link(identity, user);
            }
            fresh
        })
    }

    /// Links `identity` to `user`, as if they'd opened a link for it.
    pub fn link(&self, identity: Identity, user: User) {
        self.with(|s| s.link(identity, user));
    }

    /// The linked identities, and who they're linked to.
    pub fn links(&self) -> Vec<(Identity, User)> {
        self.with(|s| s.links.clone())
    }

    /// The shows and movies the extension asked for on people's behalf, oldest first.
    pub fn title_requests(&self) -> Vec<(User, NewRequest)> {
        self.with(|s| s.title_requests.clone())
    }

    /// Adds a pending request, as if someone asked for a title in tinystream, and gives its ID.
    pub fn add_request(&self) -> i64 {
        self.with(|s| s.add_request())
    }

    /// The state a request is in now.
    pub fn request_state(&self, id: i64) -> Option<RequestState> {
        self.with(|s| s.request_states.get(&id).copied())
    }

    /// Gives `user` a permission, like `manageRequests`, `request` or `invite`, or takes it away.
    /// Admins have every permission, and others all but `manageRequests`, until then.
    pub fn set_permission(&self, user: User, permission: &str, allowed: bool) {
        self.with(|s| s.permissions.push((user, permission.into(), allowed)));
    }

    /// The invites the extension made on people's behalf, oldest first.
    pub fn invites(&self) -> Vec<(User, NewInvite)> {
        self.with(|s| s.invites.clone())
    }

    /// The WebSocket connections the extension opened, oldest first.
    pub fn connections(&self) -> Vec<Connection> {
        self.with(|s| s.connections.values().cloned().collect())
    }

    /// Hands `message` to the extension, as if it arrived on `socket`.
    pub async fn receive(&self, socket: Socket, message: impl Into<Message>) -> Result<()>
    where
        T: Sockets,
    {
        let open = self.with(|s| s.connections.get(&socket.0).is_some_and(|c| c.open));
        anyhow::ensure!(open, "the connection is closed");
        let result = self.extension().received(socket, message.into()).await;
        self.settle().await;
        result
    }

    /// Closes `socket` from the other end, and tells the extension.
    pub async fn hang_up(&self, socket: Socket, code: u16, reason: &str) -> Result<()>
    where
        T: Sockets,
    {
        let open = self.with(|s| s.connections.get_mut(&socket.0).map(|c| std::mem::replace(&mut c.open, false)));
        anyhow::ensure!(open == Some(true), "the connection is closed");
        let result = self.extension().closed(socket, code, reason).await;
        self.settle().await;
        result
    }

    /// Answers the extension's requests to `url` with `method`, or any method for `"*"`, from now
    /// on. A `url` ending in `*` covers every URL that starts with it, and later answers win over
    /// earlier ones. The answer is a `200` with an empty body until the [`Mock`] says otherwise.
    ///
    /// Requests nothing answers fail, as do requests to hosts the extension's `Cargo.toml`
    /// doesn't list.
    pub fn on(&self, method: &str, url: &str) -> Mock {
        let reply = Ok(Response { status: 200, headers: Vec::new(), body: Vec::new() });
        let id = self.with(|s| {
            let id = s.mocks.len();
            s.mocks.insert(0, host::Mock { id, method: method.into(), url: url.into(), reply });
            id
        });
        Mock { state: self.state.clone(), id }
    }

    /// The HTTP requests the extension sent, oldest first.
    pub fn requests(&self) -> Vec<http::Request> {
        self.with(|s| s.requests.clone())
    }

    /// The value at `key` in the extension's store, read as JSON.
    pub fn stored<V: serde::de::DeserializeOwned>(&self, key: &str) -> Option<V> {
        let bytes = self.with(|s| s.store.get(key).cloned())?;
        Some(serde_json::from_slice(&bytes).expect("the stored value reads as JSON"))
    }

    /// Puts `value` at `key` in the extension's store, as JSON, as if the extension had.
    pub fn store<V: Serialize + ?Sized>(&self, key: &str, value: &V) {
        let bytes = serde_json::to_vec(value).expect("stored values are JSON");
        self.with(|s| s.store.insert(key.into(), bytes));
    }

    /// Sets the address people open tinystream at, which is `https://tinystream.test` until then.
    pub fn set_public_url(&self, url: Option<&str>) {
        self.with(|s| s.public_url = url.map(String::from));
    }

    /// Sets tinystream's version, which is `0.0.0` until then.
    pub fn set_version(&self, version: &str) {
        self.with(|s| s.version = version.into());
    }
}

impl<T: Extension> Drop for TestHost<T> {
    fn drop(&mut self) {
        host::uninstall(&self.state);
    }
}

/// The answer to some HTTP requests, from [`TestHost::on`].
pub struct Mock {
    state: Rc<RefCell<State>>,
    id: usize,
}

impl Mock {
    fn reply<R>(&self, f: impl FnOnce(&mut Result<Response, String>) -> R) -> R {
        let mut state = self.state.borrow_mut();
        let mock = state.mocks.iter_mut().find(|m| m.id == self.id).expect("mocks stay");
        f(&mut mock.reply)
    }

    fn response(&self, f: impl FnOnce(&mut Response)) {
        self.reply(|reply| {
            if reply.is_err() {
                *reply = Ok(Response { status: 200, headers: Vec::new(), body: Vec::new() });
            }
            if let Ok(response) = reply {
                f(response);
            }
        });
    }

    pub fn status(self, status: u16) -> Self {
        self.response(|r| r.status = status);
        self
    }

    pub fn header(self, name: &str, value: &str) -> Self {
        self.response(|r| r.headers.push((name.into(), value.into())));
        self
    }

    pub fn body(self, body: impl Into<Body>) -> Self {
        self.response(|r| r.body = body.into().into_bytes());
        self
    }

    /// Answers with `value` as JSON.
    pub fn json<V: Serialize + ?Sized>(self, value: &V) -> Self {
        let body = serde_json::to_vec(value).expect("mocked responses are JSON");
        self.response(|r| r.body = body);
        self.header("Content-Type", "application/json")
    }

    /// Fails the requests instead, as when the network is down.
    pub fn fail(self, message: &str) -> Self {
        self.reply(|reply| *reply = Err(message.into()));
        self
    }
}
