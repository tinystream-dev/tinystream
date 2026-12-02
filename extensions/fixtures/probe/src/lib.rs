// SPDX-License-Identifier: MPL-2.0

//! An extension for the server's tests. Its settings name a command to run when it starts, and
//! timers named after commands run them when they fire. It writes what happened to its log, and
//! plugs into every registry: the settings `events` and `notify` make those fail (`fail`,
//! `fail-once`, `trap`), and `view` set to `broken` makes its view one tinystream refuses.
//!
//! The tests run `../probe.wasm`, which `../build.sh` builds. After changing this, run it again.

wit_bindgen::generate!({
    path: "../../wit",
    inline: "
        package test:probe;

        world probe {
            include tinystream:ext/extension@0.1.0;
            export tinystream:ext/timer-handler@0.1.0;
            export tinystream:ext/websocket-handler@0.1.0;
            export tinystream:ext/settings@0.1.0;
            export tinystream:ext/event-hook@0.1.0;
            export tinystream:ext/notifier@0.1.0;
            export tinystream:ext/user-settings@0.1.0;
        }
    ",
    world: "test:probe/probe",
    generate_all,
});

use std::cell::RefCell;

use exports::tinystream::ext::{
    event_hook, lifecycle, notifier, settings as settings_page, timer_handler, user_settings, websocket_handler,
};
use tinystream::ext::types::Error;
use tinystream::ext::{accounts, forms, http, log, store, timers, ui, views, websocket};

struct Probe;

thread_local! {
    static SETTINGS: RefCell<String> = const { RefCell::new(String::new()) };
}

fn setting(name: &str) -> Option<String> {
    SETTINGS.with(|s| field(&s.borrow(), name).map(String::from))
}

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

/// Fails as the setting `name` says.
async fn fail(name: &str) -> Result<(), String> {
    match setting(name).as_deref() {
        Some("fail") => Err("asked to".into()),
        Some("fail-once") => {
            let key = format!("failed/{name}");
            if store::get(key.clone()).await.map_err(shown)?.is_none() {
                store::set(key, vec![1]).await.map_err(shown)?;
                return Err("asked to, once".into());
            }
            Ok(())
        },
        Some("trap") => panic!("asked to"),
        _ => Ok(()),
    }
}

impl lifecycle::Guest for Probe {
    async fn start(settings: String) -> Result<(), String> {
        SETTINGS.with(|s| *s.borrow_mut() = settings.clone());
        run(field(&settings, "run").unwrap_or("nothing"), &settings).await
    }
}

fn input(name: &str, kind: forms::FieldKind) -> forms::Field {
    forms::Field { name: name.into(), label: name.into(), help: None, kind, default: None, required: false }
}

impl settings_page::Guest for Probe {
    async fn schema() -> Vec<forms::Field> {
        let choices = ["a", "b"].map(|c| forms::Choice { value: c.into(), label: c.to_uppercase() }).to_vec();
        let count = forms::NumberRange { min: Some(0.0), max: None, integer: true };
        let mut fields = vec![
            input("run", forms::FieldKind::Text),
            input("url", forms::FieldKind::Url),
            input("token", forms::FieldKind::Secret),
            forms::Field { default: Some("1".into()), ..input("count", forms::FieldKind::Number(count)) },
            input("mode", forms::FieldKind::Select(choices)),
            input("per-library", forms::FieldKind::LibraryMap(forms::LibraryValue::Toggle)),
        ];
        // Only a running instance knows its settings.
        if setting("run").is_some() {
            fields.push(input("started", forms::FieldKind::Toggle));
        }
        fields
    }
}

fn described(event: &event_hook::Event) -> String {
    use event_hook::Event::*;

    match event {
        Imported(i) => {
            let episodes: Vec<String> = i.episodes.iter().map(|e| format!("{}x{}", e.season, e.number)).collect();
            format!("imported {} {}", i.show, episodes.join(","))
        },
        ScanStarted(s) => format!("scan-started {}", s.library),
        ScanFinished(s) => format!("scan-finished {} {}", s.library, s.titles),
        RequestCreated(r) => format!("request-created {} by {}", r.name, r.user),
        RequestApproved(r) => format!("request-approved {}", r.name),
        RequestDeclined(r) => format!("request-declined {}", r.name),
    }
}

impl event_hook::Guest for Probe {
    async fn handle(events: Vec<event_hook::Event>) -> Result<(), String> {
        fail("events").await?;
        let described: Vec<String> = events.iter().map(described).collect();
        say(format!("handled {}: {}", events.len(), described.join("; ")));
        Ok(())
    }
}

impl notifier::Guest for Probe {
    async fn recipient() -> Vec<forms::Field> {
        vec![forms::Field { required: true, ..input("topic", forms::FieldKind::Text) }]
    }

    async fn send(user: i64, recipient: String, n: notifier::Notification) -> Result<(), String> {
        fail("notify").await?;
        let topic = field(&recipient, "topic").unwrap_or_default();
        say(format!("sent {:?} to {topic} for {user}: {} {}", n.kind, n.title, n.link.unwrap_or_default()));
        Ok(())
    }
}

fn view(user: i64) -> ui::View {
    let node = |parent: Option<u32>, component| ui::Node { parent, component };
    let button = |label: &str, action: &str| {
        ui::Component::Button(ui::Button { label: label.into(), action: action.into(), style: ui::ButtonStyle::Normal })
    };

    vec![
        node(None, ui::Component::Section(ui::Section { title: Some("Probe".into()), description: None })),
        node(Some(0), ui::Component::Row(ui::Row { label: "user".into(), detail: Some(user.to_string()) })),
        node(Some(0), button("Refresh", "refresh")),
        node(Some(0), button("Toast", "toast")),
        node(
            Some(0),
            ui::Component::Input(ui::Input {
                field: input("loud", forms::FieldKind::Toggle),
                value: Some("true".into()),
            }),
        ),
    ]
}

impl user_settings::Guest for Probe {
    async fn get_view(user: i64) -> Result<ui::View, String> {
        let mut view = view(user);
        if setting("view").as_deref() == Some("broken") {
            view[1].parent = Some(4);
        }
        Ok(view)
    }

    async fn act(user: i64, action: String, values: String) -> Result<ui::Reply, String> {
        say(format!("pressed {action} with {values}"));
        match action.as_str() {
            "refresh" => Ok(ui::Reply::Refresh),
            "toast" => Ok(ui::Reply::Toast(format!("hi {user}"))),
            "slow" => {
                timers::sleep(300).await;
                Ok(ui::Reply::Toast("slept".into()))
            },
            "replace" => Ok(ui::Reply::Replace(view(user + 1))),
            "stale" => {
                views::changed(Some(user));
                views::changed(None);
                Ok(ui::Reply::Refresh)
            },
            other => Err(format!("no action called {other}")),
        }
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
