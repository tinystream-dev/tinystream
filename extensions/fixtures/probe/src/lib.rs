// SPDX-License-Identifier: MPL-2.0

//! An extension for the server's tests. Its settings name a command to run when it starts, and
//! timers named after commands run them when they fire. It writes what happened to its log.
//!
//! The tests run `../probe.wasm`. After changing this, rebuild it in `extensions/` with
//! `cargo build --release --target wasm32-wasip2 -p probe` and copy
//! `target/wasm32-wasip2/release/probe.wasm` over it.

wit_bindgen::generate!({
    path: "../../wit",
    inline: "
        package test:probe;

        world probe {
            include tinystream:ext/extension@0.1.0;
            export tinystream:ext/timer-handler@0.1.0;
            export tinystream:ext/websocket-handler@0.1.0;
        }
    ",
    world: "test:probe/probe",
    generate_all,
});

use exports::tinystream::ext::{lifecycle, timer_handler, websocket_handler};
use tinystream::ext::types::Error;
use tinystream::ext::{accounts, http, log, store, timers, websocket};

struct Probe;

fn say(message: impl Into<String>) {
    log::write(log::Level::Info, &message.into());
}

fn field<'a>(settings: &'a str, name: &str) -> Option<&'a str> {
    let start = settings.find(&format!("\"{name}\":\""))? + name.len() + 4;
    let end = start + settings[start..].find('"')?;
    Some(&settings[start..end])
}

fn shown(e: Error) -> String {
    match e {
        Error::Denied(m) => format!("denied: {m}"),
        Error::NotFound(m) => format!("not found: {m}"),
        Error::Refused(m) => format!("refused: {m}"),
        Error::Failed(m) => format!("failed: {m}"),
    }
}

async fn run(command: &str, settings: &str) -> Result<(), String> {
    match command {
        "nothing" => {},
        "settings" => say(settings),
        "http" => {
            let url = field(settings, "url").unwrap_or_default().to_string();
            let request = http::Request { method: "GET".into(), url, headers: vec![], body: vec![] };
            let response = http::send(request).await.map_err(shown)?;
            say(format!("status {} {}", response.status, String::from_utf8_lossy(&response.body)));
        },
        "store" => {
            let value = field(settings, "value").unwrap_or_default();
            store::set("probe/value".into(), value.into()).await.map_err(shown)?;
            store::set("other".into(), b"x".into()).await.map_err(shown)?;
            let keys = store::keys("probe/".into()).await.map_err(shown)?;
            say(format!("keys {}", keys.join(",")));
        },
        "read" => {
            let value = store::get("probe/value".into()).await.map_err(shown)?;
            say(format!("value {}", value.map(|v| String::from_utf8_lossy(&v).into_owned()).unwrap_or("none".into())));
        },
        "count" => {
            let count = store::get("starts".into()).await.map_err(shown)?.map(|v| v[0]).unwrap_or(0) + 1;
            store::set("starts".into(), vec![count]).await.map_err(shown)?;
            say(format!("started {count}"));
            if let Some(then) = field(settings, "then").filter(|_| count == 1) {
                timers::set(then, 10, None);
            }
        },
        "tick" => timers::set("ticked", 10, Some(10)),
        "ticked" => say("tick"),
        "sleep" => {
            timers::sleep(20).await;
            say("slept");
        },
        "socket" => {
            let url = field(settings, "url").unwrap_or_default();
            let socket = websocket::connect(url.into(), vec![]).await.map_err(shown)?;
            websocket::send(socket, websocket::Message::Text("hello".into())).await.map_err(shown)?;
        },
        "link" => {
            let identity = accounts::Identity { id: "42".into(), name: "probe#0042".into() };
            say(accounts::link_url(identity).await.map_err(shown)?);
        },
        "linked" => {
            let user = accounts::user_of("42".into()).await.map_err(shown)?;
            say(format!("linked {user:?}"));
        },
        "loop" =>
        {
            #[allow(clippy::empty_loop)]
            loop {}
        },
        "trap" => panic!("asked to"),
        "grow" => {
            let mut hoard = Vec::new();
            loop {
                hoard.push(vec![1u8; 1 << 20]);
                say(format!("holding {} MiB", hoard.len()));
            }
        },
        "fail" => return Err("asked to".into()),
        other => return Err(format!("no command called {other}")),
    }

    Ok(())
}

impl lifecycle::Guest for Probe {
    async fn start(settings: String) -> Result<(), String> {
        run(field(&settings, "run").unwrap_or("nothing"), &settings).await
    }
}

impl timer_handler::Guest for Probe {
    async fn fired(name: String) -> Result<(), String> {
        run(&name, "").await
    }
}

impl websocket_handler::Guest for Probe {
    async fn received(_: websocket::Socket, message: websocket::Message) -> Result<(), String> {
        match message {
            websocket::Message::Text(text) => say(format!("got {text}")),
            websocket::Message::Binary(bytes) => say(format!("got {} bytes", bytes.len())),
        }
        Ok(())
    }

    async fn closed(_: websocket::Socket, code: u16, _: String) -> Result<(), String> {
        say(format!("closed {code}"));
        Ok(())
    }
}

export!(Probe);
