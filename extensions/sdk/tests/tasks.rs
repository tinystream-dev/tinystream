// SPDX-License-Identifier: MPL-2.0

use std::cell::RefCell;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use cobia_sdk::testing::TestHost;
use cobia_sdk::websocket::{self, Message, Socket};
use cobia_sdk::{Extension, Result, Sockets, export};

/// Opens once `go` arrives.
#[derive(Default)]
struct Gate {
    open: bool,
    waiting: Option<Waker>,
}

struct Opened(Rc<RefCell<Gate>>);

impl Future for Opened {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut gate = self.0.borrow_mut();
        if gate.open {
            Poll::Ready(())
        } else {
            gate.waiting = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

struct Waiter {
    socket: Socket,
    gate: Rc<RefCell<Gate>>,
}

#[export]
impl Extension for Waiter {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        let socket = websocket::connect("wss://gateway.example/ws").await?;
        Ok(Self { socket, gate: Rc::default() })
    }
}

#[export]
impl Sockets for Waiter {
    async fn received(&self, socket: Socket, message: Message) -> Result<()> {
        match message.as_text() {
            Some("wait") => {
                let gate = self.gate.clone();
                cobia_sdk::spawn(async move {
                    Opened(gate).await;
                    socket.send("opened").await.unwrap();
                });
            },
            Some("go") => {
                let mut gate = self.gate.borrow_mut();
                gate.open = true;
                if let Some(waker) = gate.waiting.take() {
                    waker.wake();
                }
            },
            Some("later") => cobia_sdk::spawn(async move {
                cobia_sdk::timers::sleep(Duration::from_secs(60)).await;
                socket.send("a minute later").await.unwrap();
            }),
            _ => {},
        }
        Ok(())
    }
}

#[cobia_sdk::test]
async fn tasks_outlive_the_call_that_spawned_them() -> Result<()> {
    let host = TestHost::<Waiter>::new();
    host.start(()).await?;
    let socket = host.extension().socket;

    host.receive(socket, "wait").await?;
    assert!(host.connections()[0].sent.is_empty());

    host.receive(socket, "go").await?;
    assert_eq!(host.connections()[0].sent, ["opened".into()]);
    Ok(())
}

#[cobia_sdk::test]
async fn tasks_sleep_on_the_virtual_clock() -> Result<()> {
    let host = TestHost::<Waiter>::new();
    host.start(()).await?;
    let socket = host.extension().socket;

    host.receive(socket, "later").await?;
    host.advance(Duration::from_secs(59)).await;
    assert!(host.connections()[0].sent.is_empty());

    host.advance(Duration::from_secs(1)).await;
    assert_eq!(host.connections()[0].sent, ["a minute later".into()]);
    Ok(())
}
