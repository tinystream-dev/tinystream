// SPDX-License-Identifier: MPL-2.0

use serde_json::json;
use tinystream::testing::TestHost;
use tinystream::{Extension, HostError, Result, Settings, Url, export, http};

#[derive(Settings)]
struct Config {
    server: Url,
}

struct Client {
    server: Url,
}

#[export]
impl Extension for Client {
    type Settings = Config;

    async fn start(config: Config) -> Result<Self> {
        Ok(Self { server: config.server })
    }
}

fn host() -> TestHost<Client> {
    TestHost::new()
}

async fn started(server: &str) -> TestHost<Client> {
    let host = host();
    host.start(Config { server: server.parse().unwrap() }).await.unwrap();
    host
}

#[tinystream::test]
async fn sends_requests_and_reads_responses() -> Result<()> {
    let host = started("https://ntfy.example").await;
    host.on("POST", "https://ntfy.example/mine").status(201).json(&json!({"id": "abc"}));

    let client = host.extension();
    let response = http::post(client.server.join("mine")?)
        .header("Title", "Hello")
        .bearer("hunter2")
        .query(&[("loud", "yes")])
        .body(Some("There's news"))
        .send()
        .await;
    // The query makes it another URL.
    assert!(response.unwrap_err().to_string().contains("no response for POST https://ntfy.example/mine?loud=yes"));

    let response =
        http::post(client.server.join("mine")?).header("Title", "Hello").json(&json!({"a": 1})).send().await?;
    assert_eq!(response.status, 201);
    assert_eq!(response.json::<serde_json::Value>()?["id"], "abc");
    assert_eq!(response.header("content-type"), Some("application/json"));

    let sent = host.requests();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].header("authorization"), Some("Bearer hunter2"));
    assert_eq!(sent[0].text(), "There's news");
    assert_eq!(sent[1].json::<serde_json::Value>()?, json!({"a": 1}));
    Ok(())
}

#[tinystream::test]
async fn answers_with_the_newest_matching_mock() -> Result<()> {
    let host = started("https://api.example").await;
    host.on("*", "https://api.example/*").body("any");
    host.on("GET", "https://api.example/one").status(404).body("gone");

    assert_eq!(http::get("https://api.example/two").send().await?.text()?, "any");
    let error = http::get("https://api.example/one").send().await?.error_for_status().unwrap_err();
    assert_eq!(error.to_string(), "the server answered 404: gone");

    host.on("GET", "https://api.example/one").fail("connection reset");
    let error = http::get("https://api.example/one").send().await.unwrap_err();
    assert_eq!(error.downcast_ref::<HostError>(), Some(&HostError::Failed("connection reset".into())));
    Ok(())
}

#[tinystream::test]
async fn only_reaches_hosts_it_asked_for() {
    // The SDK's Cargo.toml lets its tests reach the host in the `server` setting, and example.com.
    let host = started("https://ntfy.example/").await;
    host.on("*", "*");

    assert!(http::get("https://ntfy.example/x").send().await.is_ok());
    assert!(http::get("https://example.com").send().await.is_ok());
    let error = http::get("https://elsewhere.example").send().await.unwrap_err();
    assert!(error.to_string().contains("wasn't allowed to reach elsewhere.example"), "{error}");
    let error = http::get("ftp://example.com").send().await.unwrap_err();
    assert!(error.to_string().contains("only https and http"), "{error}");
    assert_eq!(host.requests().len(), 2);
}
