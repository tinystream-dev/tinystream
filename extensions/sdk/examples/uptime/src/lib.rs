// SPDX-License-Identifier: MPL-2.0

//! A settings page and timers: checks that a site is up every few minutes, and says when it goes
//! down or comes back, in the log and to a chat webhook.

use std::time::Duration;

use tinystream::prelude::*;

#[derive(Settings)]
struct Config {
    /// The address to check.
    url: Url,
    /// How often to check it, in minutes.
    #[setting(default = 5, min = 1, max = 1440)]
    every: u32,
    /// Where to say it went down or came back, as JSON with a `text` field. Without one, it's
    /// only written to the log.
    alert: Option<Url>,
}

struct Uptime {
    config: Config,
}

impl Uptime {
    async fn check(&self) -> Result<()> {
        let up = match http::get(self.config.url.clone()).send().await {
            Ok(response) => response.is_success(),
            Err(e) => {
                debug!("{} didn't answer: {e:#}", self.config.url);
                false
            },
        };
        let was_up = store::get::<bool>("up").await?.unwrap_or(true);
        if up == was_up {
            return Ok(());
        }
        store::set("up", &up).await?;

        let text = if up { format!("{} is back up", self.config.url) } else { format!("{} is down", self.config.url) };
        if up {
            info!("{text}")
        } else {
            warn!("{text}")
        }
        if let Some(alert) = &self.config.alert {
            http::post(alert.clone()).json(&json!({ "text": text })).send().await?.error_for_status()?;
        }
        Ok(())
    }
}

#[export]
impl Extension for Uptime {
    type Settings = Config;

    async fn start(config: Config) -> Result<Self> {
        timers::every("check", Duration::from_secs(u64::from(config.every) * 60));
        Ok(Self { config })
    }
}

#[export]
impl Timers for Uptime {
    async fn fired(&self, _: &str) -> Result<()> {
        self.check().await
    }
}

#[cfg(test)]
mod tests {
    use tinystream::testing::TestHost;

    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    async fn started() -> TestHost<Uptime> {
        let host = TestHost::new();
        host.on("GET", "https://media.example/");
        host.on("POST", "https://chat.example/hook");
        host.start_with(json!({"url": "https://media.example", "alert": "https://chat.example/hook"})).await.unwrap();
        host
    }

    fn alerts(host: &TestHost<Uptime>) -> Vec<String> {
        let posts = host.requests().into_iter().filter(|r| r.method == "POST");
        posts.map(|r| r.json::<tinystream::Value>().unwrap()["text"].as_str().unwrap().into()).collect()
    }

    #[tinystream::test]
    async fn says_when_the_site_goes_down_and_comes_back() -> Result<()> {
        let host = started().await;
        host.advance(5 * MINUTE).await;
        assert!(alerts(&host).is_empty());

        host.on("GET", "https://media.example/").status(502);
        host.advance(10 * MINUTE).await;
        assert_eq!(alerts(&host), ["https://media.example/ is down"]);
        assert!(host.logged("is down"));

        host.on("GET", "https://media.example/").fail("connection refused");
        host.advance(5 * MINUTE).await;
        host.on("GET", "https://media.example/");
        host.advance(5 * MINUTE).await;
        assert_eq!(alerts(&host), ["https://media.example/ is down", "https://media.example/ is back up"]);
        Ok(())
    }

    #[tinystream::test]
    async fn checks_as_often_as_its_told() -> Result<()> {
        let host = started().await;
        assert_eq!(host.timers(), [("check".to_string(), 5 * MINUTE)]);
        assert_eq!(host.settings_form().await[1].label, "Every");
        Ok(())
    }
}
