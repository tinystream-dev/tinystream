// SPDX-License-Identifier: MPL-2.0

//! An extension built with the SDK, which plugs into every registry, for the server's tests to
//! check that what the SDK builds works in tinystream. It writes what happened to its log.
//!
//! The tests run `../sdk.wasm`. After changing this or the SDK, rebuild it in `extensions/` with
//! `cargo build --release --target wasm32-wasip2 -p sdk-probe` and copy
//! `target/wasm32-wasip2/release/sdk_probe.wasm` over it.

use std::time::Duration;

use tinystream::prelude::*;
use tinystream::websocket::{Message, Socket};

#[derive(Settings)]
struct Config {
    /// Where its HTTP requests and WebSocket connections go.
    server: Url,
    token: Option<Secret<String>>,
    #[setting(options = modes)]
    mode: Option<String>,
}

async fn modes() -> Vec<(&'static str, &'static str)> {
    vec![("quiet", "Quiet"), ("loud", "Loud")]
}

#[derive(Settings)]
struct Topic {
    name: String,
}

#[derive(Action)]
enum Act {
    Greet(String),
    Count,
}

struct Probe {
    server: Url,
}

#[export]
impl Extension for Probe {
    type Settings = Config;

    async fn start(config: Config) -> Result<Self> {
        let starts = store::get::<u32>("starts").await?.unwrap_or(0) + 1;
        store::set("starts", &starts).await?;
        info!("started {starts} with a token: {}, mode {:?}", config.token.is_some(), config.mode);

        let mut socket = config.server.clone();
        socket.set_scheme("ws").map_err(|_| anyhow!("the server isn't http"))?;
        websocket::connect(socket.join("ws")?).await?.send("hello").await?;
        timers::after("tick", Duration::from_millis(20));
        Ok(Self { server: config.server })
    }
}

#[export]
impl Timers for Probe {
    async fn fired(&self, name: &str) -> Result<()> {
        info!("fired {name}");
        Ok(())
    }
}

#[export]
impl Sockets for Probe {
    async fn received(&self, _: Socket, message: Message) -> Result<()> {
        info!("got {}", message.as_text().unwrap_or("bytes"));
        Ok(())
    }

    async fn closed(&self, _: Socket, code: u16, reason: &str) -> Result<()> {
        info!("closed {code} {reason}");
        Ok(())
    }
}

#[export]
impl Events for Probe {
    #[batch(by = item, quiet = "200ms", at_most = "2s")]
    async fn imported(&self, imports: Vec<Imported>) -> Result<()> {
        let episodes: Vec<String> = imports.iter().flat_map(|i| &i.episodes).map(|e| e.number.to_string()).collect();
        info!("imported {} {}", imports[0].show, episodes.join(","));
        Ok(())
    }

    async fn request_created(&self, request: Request) -> Result<()> {
        info!("{} asked for {}", request.user.id(), request.name);
        Ok(())
    }
}

#[export]
impl Notifier for Probe {
    type Recipient = Topic;

    async fn send(&self, to: Topic, n: Notification) -> Result<()> {
        let body = http::get(self.server.join(&to.name)?).send().await?.error_for_status()?.text()?;
        info!("sent {:?} {} to {} for {}: {body}", n.kind, n.title, to.name, n.user.id());
        Ok(())
    }
}

#[export]
impl UserSettings for Probe {
    type Action = Act;

    async fn view(&self, user: User) -> Result<View<Act>> {
        Ok(view::section("Probe")
            .child(
                view::row("User").detail(user.id().to_string()).child(view::button("Greet", Act::Greet("ada".into()))),
            )
            .child(view::input(Field::toggle("loud", "Loud")).value(true))
            .child(view::button("Count", Act::Count).primary())
            .into())
    }

    async fn act(&self, user: User, action: Act, values: Values) -> Result<Reply<Act>> {
        match action {
            Act::Greet(name) => Ok(Reply::toast(format!("hi {name} from {}", user.id()))),
            Act::Count => {
                view::changed(user);
                Ok(Reply::toast(format!("loud: {}", values.get::<bool>("loud")?)))
            },
        }
    }
}
