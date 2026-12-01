// SPDX-License-Identifier: MPL-2.0

//! A notifier: each person gives their ntfy topic, and gets their notifications there.

use tinystream::prelude::*;

#[derive(Settings)]
struct Config {
    /// The ntfy server notifications are sent to.
    #[setting(default = "https://ntfy.sh")]
    server: Url,
    /// Only needed for a protected server.
    token: Option<Secret<String>>,
}

#[derive(Settings)]
struct Topic {
    /// Your topic on the server.
    name: String,
}

struct Ntfy {
    config: Config,
}

#[export]
impl Extension for Ntfy {
    type Settings = Config;

    async fn start(config: Config) -> Result<Self> {
        Ok(Self { config })
    }
}

#[export]
impl Notifier for Ntfy {
    type Recipient = Topic;

    async fn send(&self, to: Topic, n: Notification) -> Result<()> {
        let mut req = http::post(self.config.server.join(&to.name)?).header("Title", &n.title).body(n.body);
        if let Some(token) = &self.config.token {
            req = req.bearer(token.reveal());
        }
        if let Some(link) = &n.link {
            req = req.header("Click", link);
        }
        if n.priority {
            req = req.header("Priority", "high");
        }
        req.send().await?.error_for_status()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use tinystream::testing::TestHost;

    use super::*;

    #[tinystream::test]
    async fn sends_to_the_topic() -> Result<()> {
        let host = TestHost::<Ntfy>::new();
        host.on("POST", "https://ntfy.sh/ada");
        host.start_with(json!({})).await?;
        let ada = host.add_user("ada", false);

        let n = Notification { body: Some("Episode 12".into()), priority: true, ..Notification::new(ada, "Frieren") };
        host.notify(Topic { name: "ada".into() }, n).await?;

        let sent = &host.requests()[0];
        assert_eq!((sent.header("title"), sent.header("priority")), (Some("Frieren"), Some("high")));
        assert_eq!((sent.header("authorization"), sent.text().as_str()), (None, "Episode 12"));
        Ok(())
    }

    #[tinystream::test]
    async fn signs_in_to_protected_servers() -> Result<()> {
        let host = TestHost::<Ntfy>::new();
        host.on("POST", "https://ntfy.example/*").status(401);
        host.start(Config { server: "https://ntfy.example".parse()?, token: Some(Secret::new("tk".into())) }).await?;

        let error =
            host.notify(Topic { name: "ada".into() }, Notification::new(host.add_user("ada", false), "Hi")).await;
        assert_eq!(error.unwrap_err().to_string(), "the server answered 401");
        assert_eq!(host.requests()[0].header("authorization"), Some("Bearer tk"));
        Ok(())
    }
}
