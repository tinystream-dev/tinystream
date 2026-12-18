// SPDX-License-Identifier: AGPL-3.0-or-later

//! Outgoing HTTP and WebSocket connections, owned by Cobia and limited to approved hosts.

use std::sync::Arc;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::tungstenite::{self, Message as Frame};
use url::Url;

use super::Call;
use super::bindings::cobia::ext::http;
use super::bindings::cobia::ext::types::Error;
use super::bindings::cobia::ext::websocket::Message;
use super::host::{Context, allowed};

const LARGEST_RESPONSE: usize = 16 << 20;
const LARGEST_MESSAGE: usize = 16 << 20;
const MOST_SOCKETS: usize = 16;
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

pub fn client(hosts: Arc<Vec<String>>) -> anyhow::Result<reqwest::Client> {
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 || !allowed(&hosts, attempt.url()) {
            attempt.stop()
        } else {
            attempt.follow()
        }
    });

    Ok(reqwest::Client::builder()
        .user_agent(concat!("cobia/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .redirect(policy)
        .build()?)
}

fn target(url: &str, schemes: [&str; 2], hosts: &[String]) -> Result<Url, Error> {
    let url = Url::parse(url).map_err(|e| Error::Refused(format!("{url:?} isn't a URL: {e}")))?;

    if !schemes.contains(&url.scheme()) {
        return Err(Error::Refused(format!("only {} URLs work here", schemes.join(" and "))));
    }

    if !allowed(hosts, &url) {
        return Err(Error::Denied(format!(
            "this extension wasn't allowed to reach {}",
            url.host_str().unwrap_or_default()
        )));
    }

    Ok(url)
}

pub async fn send(host: &Context, request: http::Request) -> Result<http::Response, Error> {
    let url = target(&request.url, ["https", "http"], &host.http_hosts)?;
    let method = reqwest::Method::from_bytes(request.method.as_bytes())
        .map_err(|_| Error::Refused(format!("{:?} isn't an HTTP method", request.method)))?;

    let mut builder = host.http.request(method, url);
    for (name, value) in request.headers {
        builder = builder.header(name, value);
    }

    let mut response = builder.body(request.body).send().await.map_err(failed)?;
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| (name.to_string(), String::from_utf8_lossy(value.as_bytes()).into_owned()))
        .collect();

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        if body.len() + chunk.len() > LARGEST_RESPONSE {
            return Err(Error::Refused("the response is bigger than 16 MiB".into()));
        }
        body.extend_from_slice(&chunk);
    }

    Ok(http::Response { status, headers, body })
}

fn failed(e: reqwest::Error) -> Error {
    if e.is_builder() { Error::Refused(format!("{e}")) } else { Error::Failed(format!("{e}")) }
}

pub enum Outgoing {
    Message(Message),
    Close(u16, String),
}

/// An open connection: its outgoing messages and the task that drives it.
pub struct Socket {
    outgoing: mpsc::Sender<(Outgoing, oneshot::Sender<Result<(), String>>)>,
    task: tokio::task::AbortHandle,
}

impl Socket {
    pub fn abort(&self) {
        self.task.abort();
    }
}

fn tls() -> tokio_tungstenite::Connector {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("ring supports the default TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    tokio_tungstenite::Connector::Rustls(Arc::new(config))
}

struct SlotGuard<'a> {
    host: &'a Context,
    id: u64,
    committed: bool,
}

impl<'a> SlotGuard<'a> {
    fn reserve(host: &'a Context) -> Result<Self, Error> {
        let mut sockets = host.sockets.lock().unwrap_or_else(|e| e.into_inner());
        if sockets.len() >= MOST_SOCKETS {
            return Err(Error::Refused(format!("an extension can have at most {MOST_SOCKETS} connections open")));
        }
        let id = host.next_socket();
        sockets.insert(id, None);
        Ok(Self { host, id, committed: false })
    }

    fn commit(mut self, socket: Socket) -> Result<u64, Error> {
        self.committed = true;
        let mut sockets = self.host.sockets.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(slot) = sockets.get_mut(&self.id) {
            *slot = Some(socket);
            Ok(self.id)
        } else {
            socket.abort();
            Err(Error::Failed("extension stopped".into()))
        }
    }
}

impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.host.sockets.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.id);
        }
    }
}

pub async fn connect(host: &Arc<Context>, url: &str, headers: Vec<(String, String)>) -> Result<u64, Error> {
    let url = target(url, ["wss", "ws"], &host.websocket_hosts)?;
    let slot = SlotGuard::reserve(host)?;

    let mut request = url.as_str().into_client_request().map_err(|e| Error::Refused(e.to_string()))?;
    for (name, value) in headers {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|e| Error::Refused(e.to_string()))?;
        let value = HeaderValue::from_str(&value).map_err(|e| Error::Refused(e.to_string()))?;
        request.headers_mut().append(name, value);
    }

    let config =
        WebSocketConfig::default().max_message_size(Some(LARGEST_MESSAGE)).max_frame_size(Some(LARGEST_MESSAGE));
    let connecting = tokio_tungstenite::connect_async_tls_with_config(request, Some(config), false, Some(tls()));
    let (stream, _) = tokio::time::timeout(Duration::from_secs(30), connecting)
        .await
        .map_err(|_| Error::Failed(format!("{url} didn't answer in 30 seconds")))?
        .map_err(|e| Error::Failed(format!("can't connect to {url}: {e}")))?;

    let id = slot.id;
    let (mut sink, mut frames) = stream.split();
    let (outgoing, mut queued) = mpsc::channel::<(Outgoing, oneshot::Sender<Result<(), String>>)>(64);

    let calls = host.calls.clone();
    let task = tokio::spawn(async move {
        let write = async move {
            while let Some((message, done)) = queued.recv().await {
                let frame = match message {
                    Outgoing::Message(Message::Text(text)) => Frame::text(text),
                    Outgoing::Message(Message::Binary(bytes)) => Frame::binary(bytes),
                    Outgoing::Close(code, reason) => {
                        let frame =
                            Frame::Close(Some(CloseFrame { code: CloseCode::from(code), reason: reason.into() }));
                        let close = async {
                            let sent = sink.send(frame).await.map_err(|e| e.to_string());
                            let result = sent.clone();
                            let _ = done.send(sent);
                            result?;
                            // Keep the reader running until it sees the peer's reply.
                            std::future::pending::<Result<std::convert::Infallible, String>>().await
                        };
                        let reason = match tokio::time::timeout(CLOSE_TIMEOUT, close).await {
                            Ok(Err(reason)) => reason,
                            Ok(Ok(never)) => match never {},
                            Err(_) => "peer didn't answer the close frame".into(),
                        };
                        return (1006, reason);
                    },
                };
                let _ = done.send(sink.send(frame).await.map_err(|e| e.to_string()));
            }
            (1006, String::new())
        };

        let read = async {
            while let Some(frame) = frames.next().await {
                let message = match frame {
                    Ok(Frame::Text(text)) => Message::Text(text.to_string()),
                    Ok(Frame::Binary(bytes)) => Message::Binary(bytes.to_vec()),
                    Ok(Frame::Close(Some(frame))) => return (frame.code.into(), frame.reason.to_string()),
                    Ok(Frame::Close(None)) | Err(tungstenite::Error::ConnectionClosed) => break,
                    Ok(_) => continue,
                    Err(e) => return (1006, e.to_string()),
                };

                // One at a time, so the extension sees them in order.
                let (done, delivered) = oneshot::channel();
                if calls.send(Call::Received { socket: id, message, done }).is_err() {
                    break;
                }
                let _ = delivered.await;
            }
            (1006, String::new())
        };

        let (code, reason) = tokio::select! {
            closed = read => closed,
            closed = write => closed,
        };
        let _ = calls.send(Call::Closed { socket: id, code, reason });
    });

    let socket = Socket { outgoing, task: task.abort_handle() };
    slot.commit(socket)
}

pub async fn send_message(host: &Context, socket: u64, message: Outgoing) -> Result<(), Error> {
    let outgoing = host
        .sockets
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&socket)
        .and_then(|s| s.as_ref())
        .map(|s| s.outgoing.clone())
        .ok_or_else(|| Error::NotFound(format!("connection {socket} isn't open")))?;

    let (done, sent) = oneshot::channel();
    let closed = || Error::Failed(format!("connection {socket} is closed"));
    outgoing.send((message, done)).await.map_err(|_| closed())?;
    sent.await.map_err(|_| closed())?.map_err(Error::Failed)
}

/// Forgets a connection once the extension has heard it closed.
pub fn forget(host: &Context, socket: u64) {
    if let Some(Some(socket)) = host.sockets.lock().unwrap_or_else(|e| e.into_inner()).remove(&socket) {
        socket.abort();
    }
}
