// SPDX-License-Identifier: MPL-2.0

use std::time::{Duration, UNIX_EPOCH};

use tinystream::log::Level;
use tinystream::testing::TestHost;
use tinystream::{Extension, Result, Settings, export};

#[derive(Settings)]
struct Config {
    greeting: String,
}

struct Greeter {
    greeting: String,
}

#[export]
impl Extension for Greeter {
    type Settings = Config;

    async fn start(config: Config) -> Result<Self> {
        tinystream::ensure!(!config.greeting.is_empty(), "say something");
        tinystream::info!("{} from {}", config.greeting, tinystream::server::version());
        Ok(Self { greeting: config.greeting })
    }
}

#[tinystream::test]
async fn starts_with_settings() -> Result<()> {
    let host = TestHost::<Greeter>::new();
    host.set_version("1.2.3");
    host.start(Config { greeting: "hi".into() }).await?;

    assert_eq!(host.extension().greeting, "hi");
    assert_eq!(host.logs(), [(Level::Info, "hi from 1.2.3".to_string())]);
    assert!(host.logged("hi from") && !host.logged("bye"));
    assert_eq!(tinystream::server::public_url().unwrap().as_str(), "https://tinystream.test/");

    host.start_with(serde_json::json!({"greeting": "hello"})).await?;
    assert_eq!(host.extension().greeting, "hello");
    Ok(())
}

#[tinystream::test]
async fn says_why_it_did_not_start() {
    let host = TestHost::<Greeter>::new();
    let error = host.start(Config { greeting: String::new() }).await.unwrap_err();
    assert_eq!(error.to_string(), "say something");

    let error = host.start_with(serde_json::json!({})).await.unwrap_err();
    assert_eq!(error.to_string(), "Greeting is needed");
}

#[tinystream::test]
async fn describes_its_settings() {
    let host = TestHost::<Greeter>::new();
    let form = host.settings_form().await;
    assert_eq!((form[0].name.as_str(), form[0].required), ("greeting", true));
}

#[tinystream::test]
async fn keeps_virtual_time() {
    let host = TestHost::<Greeter>::new();
    let start = host.now();
    assert_eq!(start.duration_since(UNIX_EPOCH).unwrap().as_secs(), 1_767_225_600);

    host.advance(Duration::from_secs(90)).await;
    assert_eq!(host.now().duration_since(start).unwrap(), Duration::from_secs(90));
}
