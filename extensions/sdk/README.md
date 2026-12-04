# tinysdk

Write [tinystream](https://github.com/tinystream-dev/tinystream) extensions in Rust.

Extensions are WebAssembly components that tinystream loads. They plug into tinystream by
implementing traits: `Notifier` makes a channel for people's notifications, `Events` hears what
happens on the server, `UserSettings` adds a section to everyone's settings. Everything is
`async`, settings are a struct, and `?` works everywhere.

A whole [ntfy](https://ntfy.sh) notifier:

```rust,ignore
use tinysdk::prelude::*;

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
```

## `Cargo.toml` is the manifest

The extension's name, version, license, description and authors come from `[package]`. Its ID and
what it may use go in `[package.metadata.tinystream]`, and the admin approves them when they
install it:

```toml
[package]
name = "ntfy"
version = "0.1.0"
edition = "2024"
license = "MPL-2.0"
description = "Sends notifications to ntfy"

[lib]
crate-type = ["cdylib"]

[dependencies]
tinysdk = "0.1"

[package.metadata.tinystream]
id = "dev.example.ntfy"
# Hosts it may reach: `example.com`, `*.example.com` for any subdomain, or `setting:<name>` for
# the host the admin enters in a setting.
http = ["setting:server"]
```

The other capabilities are `websocket` (hosts, like `http`), `store = true` (a key-value store of
its own), `library = true` (reading the libraries), `users = ["request", "invite", "decide"]` (acting on
people's behalf) and `accounts = true` (linking people's accounts elsewhere). Logs, timers and
facts about the server need nothing. `name` can give a nicer name than the package's.

`#[export]` on `impl Extension` embeds the manifest in the `.wasm`. Build it with
`cargo tinystream build`, or `cargo build --release --target wasm32-wasip2`.

## Registries

Each registry is a trait, implemented for the extension's type and marked with `#[export]`:

| Trait | What it does |
|---|---|
| `Extension` | Every extension. `start` gets the settings, and is called again whenever they change. |
| `Notifier` | A channel for people's notifications, with a `Recipient` form each person fills in. |
| `Events` | Hears about imports, scans and requests. Only the methods written are subscribed to, and `#[batch(by = item, quiet = "5m", at_most = "30m")]` hands a method a `Vec` of them. |
| `UserSettings` | A section in each person's settings, built from `view`, with buttons for its `#[derive(Action)]` enum. |
| `Timers` | Hears timers set with `timers::after` and `timers::every` go off. |
| `Sockets` | Hears what arrives on connections opened with `websocket::connect`. |

Calls into tinystream live in modules: `http`, `websocket`, `store`, `timers`, `library`,
`metadata`, `accounts`, `users` (through `User`), `view::changed`, `server` and `log`.

## Testing

Tests run natively with `cargo test`, against a `TestHost`: a fake tinystream with virtual time
that answers HTTP requests with the responses a test gives.

```rust,ignore
use tinysdk::testing::TestHost;

#[tinysdk::test]
async fn sends_to_the_topic() -> Result<()> {
    let host = TestHost::<Ntfy>::new();
    host.on("POST", "https://ntfy.sh/ada");
    host.start(Config { server: "https://ntfy.sh".parse()?, token: None }).await?;

    let ada = host.add_user("ada", false);
    host.notify(Topic { name: "ada".into() }, Notification::new(ada, "Frieren")).await?;
    assert_eq!(host.requests()[0].header("title"), Some("Frieren"));
    Ok(())
}
```

`emit` hands over events, `advance` moves time on, firing timers and closing batches, and `view`
and `act` drive a section in someone's settings. There's an example extension for each registry
in [`examples/`](https://github.com/tinystream-dev/tinystream/tree/main/extensions/sdk/examples).

## License

MPL-2.0, so extensions can use any license.
