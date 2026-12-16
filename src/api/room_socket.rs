// SPDX-License-Identifier: AGPL-3.0-or-later

use std::future::Future;
use std::time::Duration;

use axum::extract::ws::{Message, Utf8Bytes, WebSocket};
use futures::{SinkExt, StreamExt};
use serde_json::json;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;

use crate::auth::User;
use crate::error::ApiResult;
use crate::events::{Event, Events};
use crate::together::{RoomUpdate, now_ms};

pub(super) async fn run<A, H>(
    socket: WebSocket,
    events: &Events,
    mut updates: Receiver<RoomUpdate>,
    me: u64,
    authorize: impl Fn() -> A,
    handle: impl Fn(Option<User>, Utf8Bytes) -> H,
    current: impl Fn() -> RoomUpdate,
    access_revision: impl Fn() -> u64,
) where
    A: Future<Output = ApiResult<(Option<User>, u64)>> + Send,
    H: Future<Output = Option<String>> + Send,
{
    let mut access_changes = events.subscribe();
    let mut recheck =
        tokio::time::interval_at(tokio::time::Instant::now() + Duration::from_secs(30), Duration::from_secs(30));
    recheck.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let (mut out, mut incoming) = socket.split();
    let welcome = json!({ "type": "welcome", "you": me, "serverTime": now_ms() }).to_string();
    let Ok((_, mut authorized_revision)) = authorize().await else { return };
    if out.send(Message::Text(welcome.into())).await.is_err() {
        return;
    }

    if let RoomUpdate::State { body, access_revision: revision } = current()
        && revision == authorized_revision
        && out.send(Message::Text(body.to_string().into())).await.is_err()
    {
        return;
    }

    loop {
        tokio::select! {
            msg = incoming.next() => match msg {
                Some(Ok(Message::Text(text))) => {
                    let Ok((user, revision)) = authorize().await else { break };
                    if revision != access_revision() {
                        continue;
                    }
                    authorized_revision = revision;
                    if let Some(reply) = handle(user, text).await
                        && out.send(Message::Text(reply.into())).await.is_err()
                    {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            update = updates.recv() => {
                let update = match update {
                    Ok(update) => update,
                    Err(RecvError::Lagged(_)) => current(),
                    Err(RecvError::Closed) => break,
                };
                let RoomUpdate::State { body, access_revision: revision } = update else {
                    let _ = out.send(Message::Text(r#"{"type":"ended"}"#.into())).await;
                    break;
                };
                if revision != access_revision() {
                    continue;
                }
                if revision != authorized_revision {
                    let Ok((_, checked_revision)) = authorize().await else { break };
                    authorized_revision = checked_revision;
                    if revision != checked_revision || revision != access_revision() {
                        continue;
                    }
                }
                if out.send(Message::Text(body.to_string().into())).await.is_err() {
                    break;
                }
            },
            event = access_changes.recv() => match event {
                Ok(Event::UsersChanged | Event::ConfigChanged) | Err(RecvError::Lagged(_)) => {
                    let Ok((_, revision)) = authorize().await else { break };
                    authorized_revision = revision;
                }
                Err(RecvError::Closed) => break,
                Ok(_) => {}
            },
            _ = recheck.tick() => {
                let Ok((_, revision)) = authorize().await else { break };
                authorized_revision = revision;
            },
        }
    }

    let _ = out.send(Message::Close(None)).await;
}

#[cfg(all(test, feature = "extensions"))]
mod together_tests {
    use super::*;

    #[tokio::test]
    async fn a_room_socket_closes_when_a_guest_no_longer_has_access() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU64, Ordering};

        use axum::Router;
        use axum::extract::ws::WebSocketUpgrade;
        use axum::routing::get;
        use tokio::net::TcpListener;
        use tokio::sync::broadcast;

        use crate::error::ApiError;

        let revision = Arc::new(AtomicU64::new(0));
        let (updates, _) = broadcast::channel(8);
        let app = Router::new().route(
            "/room",
            get({
                let revision = revision.clone();
                let updates = updates.clone();
                move |ws: WebSocketUpgrade| async move {
                    ws.on_upgrade(move |socket| async move {
                        let events = Events::new();
                        let current_revision = || revision.load(Ordering::SeqCst);
                        run(
                            socket,
                            &events,
                            updates.subscribe(),
                            1,
                            || async {
                                let revision = current_revision();
                                if revision == 0 { Ok((None, revision)) } else { Err(ApiError::forbidden()) }
                            },
                            |_, _| async { None },
                            || RoomUpdate::State { body: "public state".into(), access_revision: current_revision() },
                            current_revision,
                        )
                        .await;
                    })
                }
            }),
        );

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        tokio::time::timeout(Duration::from_secs(5), async {
            let (mut client, _) = tokio_tungstenite::connect_async(format!("ws://{address}/room")).await.unwrap();
            let welcome = client.next().await.unwrap().unwrap().into_text().unwrap();
            assert_eq!(serde_json::from_str::<serde_json::Value>(&welcome).unwrap()["type"], "welcome");
            assert_eq!(client.next().await.unwrap().unwrap().into_text().unwrap(), "public state");

            revision.store(1, Ordering::SeqCst);
            updates.send(RoomUpdate::State { body: "private state".into(), access_revision: 1 }).unwrap();
            assert!(client.next().await.unwrap().unwrap().is_close());
        })
        .await
        .unwrap();
        server.abort();
    }
}
