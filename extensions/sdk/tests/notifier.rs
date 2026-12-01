// SPDX-License-Identifier: MPL-2.0

use tinystream::testing::TestHost;
use tinystream::{Extension, Notification, Notifier, Result, Secret, Settings, Url, export, http};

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
        req.send().await?.error_for_status()?;
        Ok(())
    }
}

#[tinystream::test]
async fn sends_notifications() -> Result<()> {
    let host = TestHost::<Ntfy>::new();
    host.on("POST", "https://ntfy.example/*");
    host.start(Config { server: "https://ntfy.example".parse()?, token: Some(Secret::new("tk".into())) }).await?;
    let ada = host.add_user("ada", false);

    let notification = Notification { body: Some("Episode 12 is out".into()), ..Notification::new(ada, "Frieren") };
    host.notify(Topic { name: "ada".into() }, notification).await?;

    let sent = &host.requests()[0];
    assert_eq!(sent.url, "https://ntfy.example/ada");
    assert_eq!((sent.header("title"), sent.header("authorization")), (Some("Frieren"), Some("Bearer tk")));
    assert_eq!(sent.text(), "Episode 12 is out");
    Ok(())
}

#[tinystream::test]
async fn fails_when_the_server_does() -> Result<()> {
    let host = TestHost::<Ntfy>::new();
    host.on("POST", "https://ntfy.example/ada").status(403).body("no");
    host.start_with(serde_json::json!({"server": "https://ntfy.example"})).await?;

    let error = host.notify(Topic { name: "ada".into() }, Notification::new(host.add_user("ada", false), "Hi")).await;
    assert_eq!(error.unwrap_err().to_string(), "the server answered 403: no");
    assert_eq!(host.recipient_form().await[0].help.as_deref(), Some("Your topic on the server."));
    Ok(())
}
