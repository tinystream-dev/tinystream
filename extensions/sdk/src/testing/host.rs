// SPDX-License-Identifier: MPL-2.0

//! The fake tinystream that [`TestHost`](super::TestHost) runs extensions against. The SDK calls
//! into it as it calls into tinystream in a component.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use super::capabilities;
use crate::HostError;
use crate::accounts::Identity;
use crate::events::Event;
use crate::http::{Request, Response};
use crate::library::{Item, LibraryInfo};
use crate::log::Level;
use crate::metadata::Title;
use crate::users::{Account, Invite, NewInvite, NewRequest, RequestState, Requested, User};
use crate::websocket::{Message, Socket};

/// When a test's clock starts: 2026-01-01, midnight UTC.
const START: Duration = Duration::from_secs(1_767_225_600);

/// What a test's tinystream holds.
pub(crate) struct State {
    /// The virtual time, since the Unix epoch.
    pub now: Duration,
    /// Futures waiting for the clock, and when they're done.
    pub sleepers: Vec<(Duration, Waker)>,
    /// The manifest of the extension under test.
    pub manifest: Value,
    /// The extension's settings, which `setting:` hosts are read from.
    pub settings: Map<String, Value>,
    pub public_url: Option<String>,
    pub version: String,
    pub logs: Vec<(Level, String)>,
    /// What HTTP requests get, newest first.
    pub mocks: Vec<Mock>,
    pub requests: Vec<Request>,
    pub store: BTreeMap<String, Vec<u8>>,
    /// The timers set, by name.
    pub timers: BTreeMap<String, Timer>,
    pub connections: BTreeMap<u64, Connection>,
    /// Connections the extension closed, which it hears about as time passes.
    pub closing: Vec<(Socket, u16, String)>,
    pub libraries: Vec<LibraryInfo>,
    pub items: Vec<Item>,
    /// What each library's provider knows, by library.
    pub titles: Vec<(String, Title)>,
    pub accounts: Vec<Account>,
    /// What the extension asked for on people's behalf.
    pub title_requests: Vec<(User, NewRequest)>,
    pub invites: Vec<(User, NewInvite)>,
    /// Link URLs handed out and not yet opened, with what they link and when they were handed out.
    pub link_urls: Vec<(String, Identity, Duration)>,
    /// How many link URLs were handed out.
    pub handed_out: usize,
    /// Each request's state, by ID.
    pub request_states: BTreeMap<i64, RequestState>,
    /// Permissions given or taken away, by user.
    pub permissions: Vec<(User, String, bool)>,
    pub links: Vec<(Identity, User)>,
    /// Batches of events waiting for their window to close.
    pub batches: Vec<Batch>,
    /// Events waiting to be handed over, again after failing.
    pub queue: Vec<Queued>,
    /// Events that kept failing for a day, with the last error.
    pub failed: Vec<(Vec<Event>, String)>,
    /// Whose views the extension said changed, with `None` for everyone's.
    pub views_changed: Vec<Option<User>>,
    /// The extension, once it started.
    pub running: Option<Rc<dyn Any>>,
}

pub(crate) struct Batch {
    pub key: String,
    pub created: Duration,
    pub events: Vec<Event>,
    pub due: Duration,
}

pub(crate) struct Queued {
    pub events: Vec<Event>,
    pub due: Duration,
    pub attempts: u32,
    pub failing_since: Duration,
}

/// A WebSocket connection the extension opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub socket: Socket,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// What the extension sent on it, oldest first.
    pub sent: Vec<Message>,
    pub open: bool,
}

pub(crate) struct Timer {
    pub due: Duration,
    pub every: Option<Duration>,
}

/// What requests with a method and URL get.
pub(crate) struct Mock {
    pub id: usize,
    pub method: String,
    /// A URL, or the start of one followed by `*`.
    pub url: String,
    pub reply: Result<Response, String>,
}

impl Mock {
    fn matches(&self, request: &Request) -> bool {
        let method = self.method == "*" || self.method.eq_ignore_ascii_case(&request.method);
        let url = match self.url.strip_suffix('*') {
            Some(start) => request.url.starts_with(start),
            None => self.url == request.url,
        };
        method && url
    }
}

impl State {
    pub fn new(manifest: &str) -> Self {
        Self {
            now: START,
            manifest: serde_json::from_str(manifest).unwrap_or_default(),
            sleepers: Vec::new(),
            settings: Map::new(),
            public_url: Some("https://tinystream.test".into()),
            version: "0.0.0".into(),
            logs: Vec::new(),
            mocks: Vec::new(),
            requests: Vec::new(),
            store: BTreeMap::new(),
            timers: BTreeMap::new(),
            connections: BTreeMap::new(),
            closing: Vec::new(),
            libraries: Vec::new(),
            items: Vec::new(),
            titles: Vec::new(),
            accounts: Vec::new(),
            title_requests: Vec::new(),
            invites: Vec::new(),
            link_urls: Vec::new(),
            handed_out: 0,
            request_states: BTreeMap::new(),
            permissions: Vec::new(),
            links: Vec::new(),
            batches: Vec::new(),
            queue: Vec::new(),
            failed: Vec::new(),
            views_changed: Vec::new(),
            running: None,
        }
    }

    /// Moves the clock to `to`, waking whatever waited for it.
    pub fn set_now(&mut self, to: Duration) {
        self.now = self.now.max(to);
        let now = self.now;
        for (_, waker) in self.sleepers.extract_if(.., |(until, _)| *until <= now) {
            waker.wake();
        }
    }

    pub fn next_sleeper(&self) -> Option<Duration> {
        self.sleepers.iter().map(|(until, _)| *until).min()
    }

    /// The timers due by now, which go off, in the order they're due. Those that repeat are set
    /// again; others are gone.
    pub fn due_timers(&mut self) -> Vec<String> {
        let now = self.now;
        let mut due: Vec<(Duration, String)> =
            self.timers.iter().filter(|(_, t)| t.due <= now).map(|(name, t)| (t.due, name.clone())).collect();
        due.sort();
        for (_, name) in &due {
            let timer = self.timers.get_mut(name).expect("due timers are set");
            match timer.every {
                Some(every) => timer.due = (timer.due + every).max(now + Duration::from_millis(1)),
                None => {
                    self.timers.remove(name);
                },
            }
        }
        due.into_iter().map(|(_, name)| name).collect()
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

pub(crate) fn install(state: Rc<RefCell<State>>) {
    CURRENT.with(|current| *current.borrow_mut() = Some(state));
}

/// Takes `state` out, unless another test host took its place.
pub(crate) fn uninstall(state: &Rc<RefCell<State>>) {
    CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        if current.as_ref().is_some_and(|c| Rc::ptr_eq(c, state)) {
            *current = None;
        }
    });
}

fn current() -> Option<Rc<RefCell<State>>> {
    CURRENT.with(|current| current.borrow().clone())
}

pub(crate) fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let state = current().expect("outside tinystream, extensions call into it only from a TestHost's test");
    f(&mut state.borrow_mut())
}

/// Moves the clock to the end of the first sleep, when something sleeps. The executor does it once
/// everything waits.
pub(crate) fn wake_next_sleeper() -> bool {
    let Some(state) = current() else { return false };
    let mut state = state.borrow_mut();
    match state.next_sleeper() {
        Some(until) => {
            state.set_now(until);
            true
        },
        None => false,
    }
}

/// Waits until the virtual clock reaches `until`.
struct Sleep {
    until: Duration,
}

impl Future for Sleep {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        with(|s| {
            if s.now >= self.until {
                Poll::Ready(())
            } else {
                s.sleepers.push((self.until, cx.waker().clone()));
                Poll::Pending
            }
        })
    }
}

pub async fn sleep(duration: Duration) {
    let until = with(|s| s.now + duration);
    Sleep { until }.await
}

pub fn timer_set(name: &str, delay: Duration, every: Option<Duration>) {
    with(|s| s.timers.insert(name.into(), Timer { due: s.now + delay, every: every.filter(|e| !e.is_zero()) }));
}

pub fn timer_cancel(name: &str) {
    with(|s| s.timers.remove(name));
}

pub fn spawn(task: Pin<Box<dyn Future<Output = ()>>>) {
    super::executor::spawn(task);
}

pub fn running<T: 'static>() -> Option<Rc<T>> {
    current()?.borrow().running.clone()?.downcast().ok()
}

pub fn now() -> SystemTime {
    UNIX_EPOCH + with(|s| s.now)
}

pub fn log(level: Level, message: &str) {
    with(|s| s.logs.push((level, message.to_string())));
}

pub fn view_changed(user: Option<i64>) {
    with(|s| s.views_changed.push(user.map(User::from_id)));
}

pub fn public_url() -> Option<String> {
    with(|s| s.public_url.clone())
}

pub fn version() -> String {
    with(|s| s.version.clone())
}

pub async fn http_send(request: Request) -> Result<Response, HostError> {
    with(|s| {
        capabilities::reach(&s.manifest, &s.settings, "http", ["https", "http"], &request.url)?;
        s.requests.push(request.clone());
        match s.mocks.iter().find(|m| m.matches(&request)) {
            Some(mock) => mock.reply.clone().map_err(HostError::Failed),
            None => Err(HostError::Failed(format!(
                "the TestHost has no response for {} {}: give it one with TestHost::on",
                request.method, request.url
            ))),
        }
    })
}

/// Runs `f` on the store, if the extension asked for it.
fn store<R>(f: impl FnOnce(&mut BTreeMap<String, Vec<u8>>) -> R) -> Result<R, HostError> {
    allowed("store", |s| f(&mut s.store))
}

pub async fn store_get(key: &str) -> Result<Option<Vec<u8>>, HostError> {
    store(|store| store.get(key).cloned())
}

pub async fn store_set(key: &str, value: Vec<u8>) -> Result<(), HostError> {
    store(|store| {
        store.insert(key.into(), value);
    })
}

pub async fn store_delete(key: &str) -> Result<(), HostError> {
    store(|store| {
        store.remove(key);
    })
}

pub async fn store_keys(prefix: &str) -> Result<Vec<String>, HostError> {
    store(|store| store.keys().filter(|k| k.starts_with(prefix)).cloned().collect())
}

pub async fn ws_connect(url: &str, headers: Vec<(String, String)>) -> Result<u64, HostError> {
    with(|s| {
        capabilities::reach(&s.manifest, &s.settings, "websocket", ["wss", "ws"], url)?;
        let id = s.connections.len() as u64 + 1;
        let connection = Connection { socket: Socket(id), url: url.into(), headers, sent: Vec::new(), open: true };
        s.connections.insert(id, connection);
        Ok(id)
    })
}

fn open(s: &mut State, socket: u64) -> Result<&mut Connection, HostError> {
    match s.connections.get_mut(&socket) {
        Some(c) if c.open => Ok(c),
        _ => Err(HostError::Refused("that connection is closed".into())),
    }
}

pub async fn ws_send(socket: u64, message: Message) -> Result<(), HostError> {
    with(|s| {
        open(s, socket)?.sent.push(message);
        Ok(())
    })
}

pub async fn ws_close(socket: u64, code: u16, reason: &str) -> Result<(), HostError> {
    with(|s| {
        open(s, socket)?.open = false;
        s.closing.push((Socket(socket), code, reason.into()));
        Ok(())
    })
}

/// Runs `f` on the state, if the extension asked for `capability`.
fn allowed<R>(capability: &str, f: impl FnOnce(&mut State) -> R) -> Result<R, HostError> {
    with(|s| {
        capabilities::require(&s.manifest, capability)?;
        Ok(f(s))
    })
}

fn matches(text: &str, query: &str) -> bool {
    text.to_lowercase().contains(query.trim().to_lowercase().as_str())
}

pub async fn libraries() -> Result<Vec<LibraryInfo>, HostError> {
    allowed("library", |s| s.libraries.clone())
}

pub async fn item(id: i64) -> Result<Option<Item>, HostError> {
    allowed("library", |s| s.items.iter().find(|i| i.id == id).cloned())
}

pub async fn search(query: &str, library: Option<&str>) -> Result<Vec<Item>, HostError> {
    allowed("library", |s| {
        let found = s.items.iter().filter(|i| matches(&i.title, query) && library.is_none_or(|l| *i.library == *l));
        found.cloned().collect()
    })
}

pub async fn find_titles(library: &str, query: &str) -> Result<Vec<Title>, HostError> {
    allowed("library", |s| {
        let found = s.titles.iter().filter(|(l, t)| l == library && matches(&t.name, query));
        found.map(|(_, t)| t.clone()).collect()
    })
}

fn account(s: &State, user: i64) -> Result<(), HostError> {
    if s.accounts.iter().any(|a| a.user.id() == user) {
        Ok(())
    } else {
        Err(HostError::NotFound(format!("there's no user {user}: add them with TestHost::add_user")))
    }
}

pub async fn user(id: i64) -> Result<Option<Account>, HostError> {
    with(|s| {
        if !capabilities::has(&s.manifest, "users") && !capabilities::has(&s.manifest, "accounts") {
            return Err(HostError::Denied("this extension wasn't allowed `users` or `accounts`".into()));
        }
        Ok(s.accounts.iter().find(|a| a.user.id() == id).cloned())
    })
}

pub async fn request_title(user: i64, request: NewRequest) -> Result<Requested, HostError> {
    with(|s| {
        capabilities::require_operation(&s.manifest, "request")?;
        account(s, user)?;
        s.allowed(user, "request")?;
        s.title_requests.push((User::from_id(user), request));
        Ok(Requested { id: s.add_request(), state: RequestState::Pending })
    })
}

pub async fn get_request(id: i64) -> Result<Option<Requested>, HostError> {
    with(|s| {
        if capabilities::require_operation(&s.manifest, "request").is_err() {
            capabilities::require_operation(&s.manifest, "decide")?;
        }
        Ok(s.request_states.get(&id).map(|&state| Requested { id, state }))
    })
}

pub async fn decide_request(user: i64, id: i64, approve: bool) -> Result<Requested, HostError> {
    with(|s| {
        capabilities::require_operation(&s.manifest, "decide")?;
        account(s, user)?;
        s.allowed(user, "manageRequests")?;
        let state = s.request_states.get_mut(&id).ok_or_else(|| HostError::NotFound("request not found".into()))?;
        if *state != RequestState::Pending {
            return Err(HostError::Refused("it was decided already".into()));
        }
        *state = if approve { RequestState::Approved } else { RequestState::Declined };
        Ok(Requested { id, state: *state })
    })
}

pub async fn create_invite(user: i64, invite: NewInvite) -> Result<Invite, HostError> {
    with(|s| {
        capabilities::require_operation(&s.manifest, "invite")?;
        account(s, user)?;
        s.allowed(user, "invite")?;
        if !(1..=1000).contains(&invite.max_uses) || !(1..=8760).contains(&invite.hours) {
            return Err(HostError::Refused("invites work for 1 to 1000 accounts, for 1 to 8760 hours".into()));
        }
        let expires_at = (s.now + Duration::from_secs(u64::from(invite.hours) * 3600)).as_secs() as i64;
        s.invites.push((User::from_id(user), invite));
        let id = s.invites.len() as i64;
        Ok(Invite { id, url: format!("https://tinystream.test/invite#test-{id}"), expires_at })
    })
}

pub async fn link_url(identity: Identity) -> Result<String, HostError> {
    with(|s| {
        capabilities::require(&s.manifest, "accounts")?;
        if identity.id.is_empty()
            || identity.id.len() > 256
            || identity.name.trim().is_empty()
            || identity.name.len() > 256
        {
            return Err(HostError::Refused("identities need an ID and a name, each up to 256 bytes".into()));
        }
        let Some(base) = &s.public_url else {
            return Err(HostError::Refused("tinystream doesn't know the address people open it at".into()));
        };
        s.handed_out += 1;
        let url = format!("{}/link#test-{}", base.trim_end_matches('/'), s.handed_out);
        s.link_urls.push((url.clone(), identity, s.now));
        Ok(url)
    })
}

impl State {
    /// Adds a pending request, and gives its ID.
    pub fn add_request(&mut self) -> i64 {
        let id = self.request_states.len() as i64 + 1;
        self.request_states.insert(id, RequestState::Pending);
        id
    }

    /// Whether `user` has `permission`: admins have every one, others all but `manageRequests`,
    /// until a test says otherwise.
    pub fn permitted(&self, user: i64, permission: &str) -> bool {
        let given = self.permissions.iter().rev().find(|(u, p, _)| u.id() == user && p == permission);
        match given {
            Some((_, _, allowed)) => *allowed,
            None => self.accounts.iter().any(|a| a.user.id() == user && a.admin) || permission != "manageRequests",
        }
    }

    fn allowed(&self, user: i64, permission: &str) -> Result<(), HostError> {
        if self.permitted(user, permission) {
            Ok(())
        } else {
            Err(HostError::Denied("you don't have access to this".into()))
        }
    }

    pub fn link(&mut self, identity: Identity, user: User) {
        self.links.retain(|(i, u)| i.id != identity.id && *u != user);
        self.links.push((identity, user));
    }
}

pub async fn user_of(identity: &str) -> Result<Option<User>, HostError> {
    allowed("accounts", |s| s.links.iter().find(|(i, _)| i.id == identity).map(|(_, u)| *u))
}

pub async fn identity_of(user: User) -> Result<Option<Identity>, HostError> {
    allowed("accounts", |s| s.links.iter().find(|(_, u)| *u == user).map(|(i, _)| i.clone()))
}

pub async fn unlink(user: User) -> Result<(), HostError> {
    allowed("accounts", |s| s.links.retain(|(_, u)| *u != user))
}
