// SPDX-License-Identifier: MPL-2.0

//! Work that goes on after the call that started it returns.

/// Runs `future` alongside the extension's other calls, until it's done.
///
/// A call into the extension, like a message on a WebSocket, has a time limit, and the next
/// message on the same connection waits for it. Work that waits on something slower, like a
/// person, goes in a task instead, so the call can return. Tasks stop when the extension stops.
pub fn spawn(future: impl Future<Output = ()> + 'static) {
    crate::sys::spawn(Box::pin(future));
}
