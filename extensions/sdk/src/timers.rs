// SPDX-License-Identifier: MPL-2.0

//! Time. tinystream owns timers, so they keep going between calls; they stop when the extension
//! stops. Each one is called by name, and [`Timers::fired`] hears it go off.

use std::time::{Duration, SystemTime};

use crate::{Extension, Result};

/// Hears the timers set with [`after`] and [`every`] go off. Mark the impl with
/// [`#[export]`](crate::export).
///
/// An error is written to the extension's log.
#[allow(async_fn_in_trait)]
pub trait Timers: Extension + crate::__private::ExportedTimers {
    async fn fired(&self, name: &str) -> Result<()>;
}

/// Waits for `duration` without holding up other calls into the extension.
pub async fn sleep(duration: Duration) {
    crate::sys::sleep(duration).await
}

/// Sets the timer called `name` to go off once, after `delay`. Setting a timer that's already set
/// replaces it.
pub fn after(name: &str, delay: Duration) {
    crate::sys::timer_set(name, delay, None);
}

/// Sets the timer called `name` to go off every `period`, the first time after one. Setting a
/// timer that's already set replaces it.
pub fn every(name: &str, period: Duration) {
    crate::sys::timer_set(name, period, Some(period));
}

/// Sets the timer called `name` to go off after `delay`, then every `period`.
pub fn set(name: &str, delay: Duration, period: Option<Duration>) {
    crate::sys::timer_set(name, delay, period);
}

/// Stops the timer called `name`, if there is one.
pub fn cancel(name: &str) {
    crate::sys::timer_cancel(name);
}

/// The time now. In tests, it's the [`TestHost`](crate::testing::TestHost)'s virtual time.
pub fn now() -> SystemTime {
    crate::sys::now()
}
