// SPDX-License-Identifier: MPL-2.0

//! Testing extensions natively, with `cargo test`, against a fake tinystream with virtual time.
//!
//! ```ignore
//! use tinystream::testing::TestHost;
//!
//! #[tinystream::test]
//! async fn starts() -> tinystream::Result<()> {
//!     let host = TestHost::<Ntfy>::new();
//!     host.start(Config { server: "https://ntfy.sh".parse()?, token: None }).await?;
//!     assert!(host.logged("ready"));
//!     Ok(())
//! }
//! ```

mod executor;
pub(crate) mod host;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use serde_json::Value;

pub use self::executor::run;
use self::host::State;
use crate::form::Field;
use crate::log::Level;
use crate::{Extension, Result, Settings};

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
        let state = Rc::new(RefCell::new(State::new()));
        host::install(state.clone());
        Self { state, extension: RefCell::new(None) }
    }

    pub(crate) fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.borrow_mut())
    }

    /// Starts the extension with `settings`, as tinystream does when it's installed and whenever
    /// its settings change. What it set up when it last started, like its timers, goes away.
    pub async fn start(&self, settings: T::Settings) -> Result<()> {
        self.with(|s| s.settings = settings.to_values());
        self.extension.replace(None);
        let extension = T::start(settings).await?;
        self.extension.replace(Some(Rc::new(extension)));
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

    /// Moves the virtual clock on by `by`.
    pub async fn advance(&self, by: Duration) {
        let target = self.with(|s| s.now + by);
        self.with(|s| s.set_now(target));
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
