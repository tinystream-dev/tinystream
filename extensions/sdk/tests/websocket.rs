// SPDX-License-Identifier: MPL-2.0

use std::cell::RefCell;
use std::time::Duration;

use tinystream::testing::TestHost;
use tinystream::websocket::{self, Message, Socket};
use tinystream::{Extension, Result, Sockets, export};

struct Echo {
    socket: Socket,
    heard: RefCell<Vec<String>>,
}

#[export]
impl Extension for Echo {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        let socket = websocket::request("wss://gateway.example/ws").header("Authorization", "Bot x").connect().await?;
        socket.send("hello").await?;
        Ok(Self { socket, heard: RefCell::default() })
    }
}

#[export]
impl Sockets for Echo {
    async fn received(&self, socket: Socket, message: Message) -> Result<()> {
        let text = message.as_text().unwrap_or("bytes").to_string();
        if text == "bye" {
            socket.close(1000, "asked to").await?;
        } else {
            socket.send(format!("echo {text}")).await?;
        }
        self.heard.borrow_mut().push(text);
        Ok(())
    }

    async fn closed(&self, _: Socket, code: u16, reason: &str) -> Result<()> {
        self.heard.borrow_mut().push(format!("closed {code} {reason}"));
        Ok(())
    }
}

#[tinystream::test]
async fn talks_over_a_connection() -> Result<()> {
    let host = TestHost::<Echo>::new();
    host.start(()).await?;
    let socket = host.extension().socket;

    host.receive(socket, "hi").await?;
    host.receive(socket, vec![1, 2]).await?;
    let connection = &host.connections()[0];
    assert_eq!(connection.url, "wss://gateway.example/ws");
    assert_eq!(connection.headers, [("Authorization".to_string(), "Bot x".to_string())]);
    assert_eq!(connection.sent, ["hello".into(), "echo hi".into(), "echo bytes".into()]);

    host.receive(socket, "bye").await?;
    assert!(!host.connections()[0].open);
    assert!(host.receive(socket, "late").await.is_err());
    host.advance(Duration::ZERO).await;
    assert_eq!(*host.extension().heard.borrow(), ["hi", "bytes", "bye", "closed 1000 asked to"]);
    Ok(())
}

#[tinystream::test]
async fn hears_the_other_end_hang_up() -> Result<()> {
    let host = TestHost::<Echo>::new();
    host.start(()).await?;
    let socket = host.extension().socket;

    host.hang_up(socket, 4000, "gone").await?;
    assert_eq!(*host.extension().heard.borrow(), ["closed 4000 gone"]);
    assert!(socket.send("anyone?").await.is_err());
    assert!(websocket::connect("wss://elsewhere.test").await.is_err());
    Ok(())
}
