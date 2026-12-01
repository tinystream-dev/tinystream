// SPDX-License-Identifier: MPL-2.0

use std::pin::pin;
use std::task::{Context, Poll, Waker};

use serde_json::{Map, Value, json};
use tinystream::form::{Choice, Each, Kind, Range};
use tinystream::{Choices, Library, Secret, Settings, Url};

/// Polls a future that doesn't wait on anything.
fn ready<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("it waited"),
    }
}

fn values(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[derive(Debug, Clone, Copy, PartialEq, Choices)]
enum Mode {
    Quiet,
    #[choice(label = "Very loud")]
    VeryLoud,
}

#[derive(Debug, Settings)]
struct Config {
    /// The server notifications go to.
    ///
    /// It has to be reachable from tinystream.
    #[setting(default = "https://ntfy.sh")]
    server: Url,
    /// Only needed for a protected server.
    api_token: Option<Secret<String>>,
    #[setting(min = 1, max = 10, default = 3)]
    retries: u8,
    loud: bool,
    mode: Mode,
    per_library: tinystream::Map<Library, bool>,
    #[setting(options = voices, label = "Speaker")]
    voice: Option<String>,
}

async fn voices() -> tinystream::Result<Vec<(&'static str, &'static str)>> {
    Ok(vec![("a", "Alice"), ("b", "Bob")])
}

#[test]
fn describes_each_field() {
    let fields = ready(Config::fields());
    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["server", "api_token", "retries", "loud", "mode", "per_library", "voice"]);

    let server = &fields[0];
    assert_eq!(server.label, "Server");
    assert_eq!(
        server.help.as_deref(),
        Some("The server notifications go to.\nIt has to be reachable from tinystream.")
    );
    assert_eq!((&server.kind, &server.default, server.required), (&Kind::Url, &Some(json!("https://ntfy.sh")), false));

    assert_eq!((fields[1].label.as_str(), &fields[1].kind, fields[1].required), ("API token", &Kind::Secret, false));
    assert_eq!(fields[2].kind, Kind::Number(Range { min: Some(1.0), max: Some(10.0), integer: true }));
    assert_eq!((&fields[3].kind, fields[3].required), (&Kind::Toggle, false));
    assert_eq!(
        fields[4].kind,
        Kind::Select(vec![Choice::new("quiet", "Quiet"), Choice::new("very-loud", "Very loud")])
    );
    assert!(fields[4].required);
    assert_eq!(fields[5].kind, Kind::LibraryMap(Each::Toggle));
    assert_eq!(fields[6].label, "Speaker");
    assert_eq!(fields[6].kind, Kind::Select(vec![Choice::new("a", "Alice"), Choice::new("b", "Bob")]));
}

#[test]
fn reads_values_with_defaults() {
    let config = Config::from_values(&values(json!({
        "api_token": "hunter2",
        "mode": "very-loud",
        "per_library": {"Anime": true, "Films": null},
    })))
    .unwrap();

    assert_eq!(config.server.as_str(), "https://ntfy.sh/");
    assert_eq!(config.api_token.as_ref().map(Secret::reveal).map(String::as_str), Some("hunter2"));
    assert_eq!((config.retries, config.loud, config.mode), (3, false, Mode::VeryLoud));
    assert_eq!(config.per_library.get("Anime"), Some(&true));
    assert_eq!(config.per_library.len(), 1);
    assert_eq!(config.voice, None);
    assert_eq!(format!("{:?}", config.api_token), "Some(Secret(..))");

    let again = Config::from_values(&config.to_values()).unwrap();
    assert_eq!(again.to_values(), config.to_values());
}

#[test]
fn says_what_is_wrong_with_values() {
    let error = |value: Value| Config::from_values(&values(value)).unwrap_err();

    assert_eq!(error(json!({})), "Mode is needed");
    assert_eq!(error(json!({"mode": "loud"})), "Mode should be one of its choices");
    assert_eq!(
        error(json!({"mode": "quiet", "server": "nope"})),
        "Server should be a web address, like https://example.com"
    );
    assert_eq!(error(json!({"mode": "quiet", "retries": 300})), "Retries is out of range");
    assert_eq!(error(json!({"mode": "quiet", "retries": 1.5})), "Retries should be a whole number");
    assert_eq!(
        error(json!({"mode": "quiet", "per_library": {"Anime": "yes"}})),
        "Per library for Anime should be on or off"
    );
}
