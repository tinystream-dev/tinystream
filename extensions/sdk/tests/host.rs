// SPDX-License-Identifier: MPL-2.0

use std::time::{Duration, UNIX_EPOCH};

use cobia_sdk::log::Level;
use cobia_sdk::testing::TestHost;
use cobia_sdk::{Extension, Result, Settings, export};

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
        cobia_sdk::ensure!(!config.greeting.is_empty(), "say something");
        cobia_sdk::info!("{} from {}", config.greeting, cobia_sdk::server::version());
        Ok(Self { greeting: config.greeting })
    }
}

#[cobia_sdk::test]
async fn starts_with_settings() -> Result<()> {
    let host = TestHost::<Greeter>::new();
    host.set_version("1.2.3");
    host.start(Config { greeting: "hi".into() }).await?;

    assert_eq!(host.extension().greeting, "hi");
    assert_eq!(host.logs(), [(Level::Info, "hi from 1.2.3".to_string())]);
    assert!(host.logged("hi from") && !host.logged("bye"));
    assert_eq!(cobia_sdk::server::public_url().unwrap().as_str(), "https://cobia.test/");

    host.start_with(serde_json::json!({"greeting": "hello"})).await?;
    assert_eq!(host.extension().greeting, "hello");
    Ok(())
}

#[cobia_sdk::test]
async fn says_why_it_did_not_start() {
    let host = TestHost::<Greeter>::new();
    let error = host.start(Config { greeting: String::new() }).await.unwrap_err();
    assert_eq!(error.to_string(), "say something");

    let error = host.start_with(serde_json::json!({})).await.unwrap_err();
    assert_eq!(error.to_string(), "Greeting is needed");
}

#[cobia_sdk::test]
async fn describes_its_settings() {
    let host = TestHost::<Greeter>::new();
    let form = host.settings_form().await;
    assert_eq!((form[0].name.as_str(), form[0].required), ("greeting", true));
}

#[cobia_sdk::test]
async fn keeps_virtual_time() {
    let host = TestHost::<Greeter>::new();
    let start = host.now();
    assert_eq!(start.duration_since(UNIX_EPOCH).unwrap().as_secs(), 1_767_225_600);

    host.advance(Duration::from_secs(90)).await;
    assert_eq!(host.now().duration_since(start).unwrap(), Duration::from_secs(90));
}

#[derive(Settings)]
struct Pick {
    #[setting(options = greetings)]
    greeting: String,
}

/// What the running extension says, once it runs.
async fn greetings() -> Vec<(String, String)> {
    let said = Picker::running().map(|p| p.greeting.clone());
    said.into_iter().map(|g| (g.clone(), g)).collect()
}

struct Picker {
    greeting: String,
}

#[export]
impl Extension for Picker {
    type Settings = Pick;

    async fn start(pick: Pick) -> Result<Self> {
        Ok(Self { greeting: pick.greeting })
    }
}

#[cobia_sdk::test]
async fn options_see_the_running_extension() -> Result<()> {
    use cobia_sdk::form::{Choice, Kind};

    let host = TestHost::<Picker>::new();
    assert!(Picker::running().is_none());
    assert_eq!(host.settings_form().await[0].kind, Kind::Text);

    host.start(Pick { greeting: "hi".into() }).await?;
    assert_eq!(Picker::running().unwrap().greeting, "hi");
    assert_eq!(host.settings_form().await[0].kind, Kind::Select(vec![Choice::new("hi", "hi")]));
    Ok(())
}
