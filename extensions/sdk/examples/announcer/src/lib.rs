// SPDX-License-Identifier: MPL-2.0

//! Hears about events: posts what was added to the libraries, and what people asked for, to a chat
//! webhook. Episodes of a show added together are announced together.

use tinystream::prelude::*;

#[derive(Settings)]
struct Config {
    /// Where announcements are posted, as JSON with a `text` field, which Slack and Mattermost
    /// webhooks read.
    webhook: Url,
    /// Announce what people ask for too.
    #[setting(default = true)]
    requests: bool,
}

struct Announcer {
    config: Config,
}

impl Announcer {
    async fn post(&self, text: String) -> Result<()> {
        http::post(self.config.webhook.clone()).json(&json!({ "text": text })).send().await?.error_for_status()?;
        Ok(())
    }
}

#[export]
impl Extension for Announcer {
    type Settings = Config;

    async fn start(config: Config) -> Result<Self> {
        Ok(Self { config })
    }
}

#[export]
impl Events for Announcer {
    #[batch(by = show, quiet = "5m", at_most = "1h")]
    async fn imported(&self, imports: Vec<Imported>) -> Result<()> {
        let first = &imports[0];
        let mut episodes: Vec<Episode> = imports.iter().flat_map(|i| i.episodes.iter().copied()).collect();
        episodes.sort_by_key(|e| (e.season, e.number));
        episodes.dedup();

        let text = match episodes.as_slice() {
            [] => format!("New in {}: {}", first.library, first.show),
            [one] => format!("New in {}: {} S{:02}E{:02}", first.library, first.show, one.season, one.number),
            many => format!("New in {}: {}, {} episodes", first.library, first.show, many.len()),
        };
        self.post(text).await
    }

    async fn request_created(&self, request: Request) -> Result<()> {
        if !self.config.requests {
            return Ok(());
        }
        let year = request.year.map(|y| format!(" ({y})")).unwrap_or_default();
        self.post(format!("Someone asked for {}{year}", request.name)).await
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tinystream::testing::TestHost;

    use super::*;

    const HOOK: &str = "https://chat.example/hooks/abc";

    fn imported(show: &str, number: u32) -> Event {
        Event::Imported(Imported {
            library: Library::new("Anime"),
            show: show.into(),
            item: Some(1),
            episodes: vec![Episode { season: 1, number }],
        })
    }

    async fn started(requests: bool) -> TestHost<Announcer> {
        let host = TestHost::new();
        host.on("POST", HOOK);
        host.start(Config { webhook: HOOK.parse().unwrap(), requests }).await.unwrap();
        host
    }

    fn posted(host: &TestHost<Announcer>) -> Vec<String> {
        host.requests()
            .iter()
            .map(|r| r.json::<tinystream::Value>().unwrap()["text"].as_str().unwrap().into())
            .collect()
    }

    #[tinystream::test]
    async fn announces_episodes_added_together_once() -> Result<()> {
        let host = started(true).await;
        host.emit(imported("Frieren", 2)).await?;
        host.emit(imported("Frieren", 1)).await?;
        host.emit(imported("Dandadan", 7)).await?;
        assert!(posted(&host).is_empty());

        host.advance(Duration::from_secs(5 * 60)).await;
        assert_eq!(posted(&host), ["New in Anime: Frieren, 2 episodes", "New in Anime: Dandadan S01E07"]);
        Ok(())
    }

    #[tinystream::test]
    async fn announces_requests_unless_told_not_to() -> Result<()> {
        let request = Event::RequestCreated(Request {
            id: 1,
            user: User::from_id(1),
            library: None,
            title_id: "1".into(),
            name: "Perfect Blue".into(),
            year: Some(1997),
            poster: None,
            note: None,
        });

        let host = started(true).await;
        host.emit(request.clone()).await?;
        assert_eq!(posted(&host), ["Someone asked for Perfect Blue (1997)"]);

        let host = started(false).await;
        host.emit(request).await?;
        assert!(posted(&host).is_empty());
        Ok(())
    }

    #[tinystream::test]
    async fn tries_again_when_the_chat_is_down() -> Result<()> {
        let host = started(true).await;
        host.on("POST", HOOK).status(503);
        host.emit(imported("Frieren", 1)).await?;
        host.advance(Duration::from_secs(5 * 60)).await;
        assert_eq!(host.requests().len(), 1);

        host.on("POST", HOOK).json(&json!({"ok": true}));
        host.advance(Duration::from_secs(10)).await;
        assert_eq!(posted(&host), ["New in Anime: Frieren S01E01", "New in Anime: Frieren S01E01"]);
        Ok(())
    }
}
