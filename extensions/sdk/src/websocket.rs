// SPDX-License-Identifier: MPL-2.0

//! Outgoing WebSocket connections, to the hosts the extension lists under `websocket` in its
//! `Cargo.toml`.
//!
//! tinystream owns each connection: what arrives on it goes to [`Sockets::received`], one message
//! at a time and in order, and [`Sockets::closed`] comes once at the end.

use crate::http::IntoUrl;
use crate::{Extension, Result};

/// Hears what happens on the connections the extension opened. Mark the impl with
/// [`#[export]`](crate::export).
///
/// Errors are written to the extension's log.
#[allow(async_fn_in_trait)]
pub trait Sockets: Extension + crate::__private::ExportedSockets {
    async fn received(&self, socket: Socket, message: Message) -> Result<()>;

    /// `socket` closed, and won't be heard from again.
    async fn closed(&self, socket: Socket, code: u16, reason: &str) -> Result<()> {
        let _ = (socket, code, reason);
        Ok(())
    }
}

/// An open connection, until [`Sockets::closed`] comes for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Socket(pub(crate) u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Text(String),
    Binary(Vec<u8>),
}

impl Message {
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Message::Text(text) => Some(text),
            Message::Binary(_) => None,
        }
    }
}

impl From<String> for Message {
    fn from(text: String) -> Self {
        Message::Text(text)
    }
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        Message::Text(text.into())
    }
}

impl From<Vec<u8>> for Message {
    fn from(bytes: Vec<u8>) -> Self {
        Message::Binary(bytes)
    }
}

/// Opens a connection to `url`, a `wss://` or `ws://` one.
pub async fn connect(url: impl IntoUrl) -> Result<Socket> {
    request(url).connect().await
}

/// A connection with headers, like `Authorization`. Open it with [`connect`](Connect::connect).
pub fn request(url: impl IntoUrl) -> Connect {
    Connect { url: url.into_url(), headers: Vec::new() }
}

#[must_use = "nothing connects until `connect` is called"]
pub struct Connect {
    url: std::result::Result<url::Url, url::ParseError>,
    headers: Vec<(String, String)>,
}

impl Connect {
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub async fn connect(self) -> Result<Socket> {
        let url = self.url?;
        Ok(Socket(crate::sys::ws_connect(url.as_str(), self.headers).await?))
    }
}

impl Socket {
    /// A number for the connection, which no other connection of the extension's has.
    pub fn id(self) -> u64 {
        self.0
    }

    pub async fn send(self, message: impl Into<Message>) -> Result<()> {
        Ok(crate::sys::ws_send(self.0, message.into()).await?)
    }

    /// Starts closing the connection. [`Sockets::closed`] still comes once it's closed.
    pub async fn close(self, code: u16, reason: &str) -> Result<()> {
        Ok(crate::sys::ws_close(self.0, code, reason).await?)
    }
}
