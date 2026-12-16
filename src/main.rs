// SPDX-License-Identifier: AGPL-3.0-or-later

//! # Cobia
//!
//! <img src="https://raw.githubusercontent.com/getcobia/cobia/main/assets/logos/cobia-compact-white.svg" alt="Cobia" width="320">
//!
//! A small self-hosted media server for your shows, movies and music.
//!
//! [![CI](https://github.com/getcobia/cobia/actions/workflows/ci.yml/badge.svg)](https://github.com/getcobia/cobia/actions/workflows/ci.yml)
//! [![Release](https://github.com/getcobia/cobia/actions/workflows/release.yml/badge.svg)](https://github.com/getcobia/cobia/actions/workflows/release.yml)
//! [![Latest release](https://img.shields.io/github/v/release/getcobia/cobia?sort=semver)](https://github.com/getcobia/cobia/releases/latest)
//! [![License: AGPL v3](https://img.shields.io/badge/license-AGPL--3.0--or--later-blue.svg)](https://github.com/getcobia/cobia/blob/main/LICENSE)
//! [![Rust 1.94+](https://img.shields.io/badge/rust-1.94%2B-orange.svg)](https://www.rust-lang.org)
//!
//! ## License
//!
//! Released under the [AGPL-3.0-or-later](https://github.com/getcobia/cobia/blob/main/LICENSE) open-source license.

#![cfg_attr(not(feature = "torrent"), allow(dead_code, unused_imports))]
#![recursion_limit = "256"]

mod api;
mod auth;
#[cfg(feature = "torrent")]
mod automation;
#[cfg(test)]
mod bench;
mod books;
mod cli;
mod clips;
mod config;
mod db;
mod error;
mod events;
mod extensions;
mod library;
mod logging;
mod mail;
mod media;
mod metadata;
mod music;
mod notifications;
mod paths;
mod secrets;
mod state;
mod subtitles;
mod tailscale;
mod tint;
mod together;
#[cfg(feature = "web-ui")]
mod web;

use std::sync::Arc;

use anyhow::Context;
use axum::serve::ListenerExt;
use clap::Parser;
use cobia_theme as theme;
use tokio::net::TcpListener;

use crate::cli::{Cli, Command};
use crate::config::{Config, ConfigStore};
use crate::events::Events;
use crate::paths::Paths;
use crate::state::AppState;

fn main() -> std::process::ExitCode {
    #[cfg(feature = "torrent")]
    automation::init_local_offset();

    let cli = Cli::parse();

    let paths = match Paths::resolve(&cli) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {e:#}");
            return std::process::ExitCode::FAILURE;
        },
    };

    for other in &paths.other_databases {
        eprintln!("Using database {}; also found {}.", paths.database().display(), other.display());
    }

    match cli.command.unwrap_or(Command::Serve) {
        Command::Paths => {
            print_paths(&paths);
            std::process::ExitCode::SUCCESS
        },
        Command::Check => check(&paths),
        Command::ResetPassword { username, password } => run_async(reset_password(paths, username, password)),
        Command::RotateSecretKey => run_async(rotate_secret_key(paths)),
        Command::Serve => run_async(serve(paths)),
    }
}

fn run_async(f: impl Future<Output = anyhow::Result<()>>) -> std::process::ExitCode {
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");

    match rt.block_on(f) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e:#}");
            eprintln!("error: {e:#}");
            std::process::ExitCode::FAILURE
        },
    }
}

fn print_paths(paths: &Paths) {
    println!("config    {}  ({})", paths.config_file.display(), paths.config_source);
    println!("data      {}  ({})", paths.data_dir.display(), paths.data_source);
    println!("database  {}", paths.database().display());
    println!("logs      {}, {}", paths.current_log().display(), paths.previous_log().display());
    println!("key       {}", paths.secret_key.display());

    match paths::home() {
        Some(h) => println!("home      {}", h.display()),
        None => println!("home      (${} isn't set: `~` in config.toml won't work)", paths::HOME),
    }
}

fn check(paths: &Paths) -> std::process::ExitCode {
    let text = match std::fs::read_to_string(&paths.config_file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("can't read {}: {e}", paths.config_file.display());
            return std::process::ExitCode::FAILURE;
        },
    };

    match Config::parse(&text) {
        Ok(config) => {
            println!("{} is valid.", paths.config_file.display());
            let mut ok = true;

            for lib in &config.libraries {
                match lib.resolved_path(paths.config_dir()) {
                    Ok(p) if p.is_dir() => println!("  ✓ {} → {}", lib.name, p.display()),
                    Ok(p) => {
                        ok = false;
                        println!("  ✗ {} → {} (not a folder)", lib.name, p.display())
                    },
                    Err(e) => {
                        ok = false;
                        println!("  ✗ {}: {e:#}", lib.name)
                    },
                }
            }

            if ok { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
        },
        Err(e) => {
            eprintln!("{} is invalid:\n{e}", paths.config_file.display());
            std::process::ExitCode::FAILURE
        },
    }
}

async fn reset_password(paths: Paths, username: String, password: Option<String>) -> anyhow::Result<()> {
    let password = match password {
        Some(p) => p,
        None => {
            eprint!("New password for {username}: ");
            let mut line = String::new();
            std::io::stdin().read_line(&mut line)?;
            line.trim_end_matches(['\r', '\n']).to_string()
        },
    };

    auth::validate_credentials(&username, &password).map_err(|e| anyhow::anyhow!(e.message))?;
    let db = db::open(paths.database()).await?;
    let hash = auth::hash_password(password).await?;

    let updated = sqlx::query("UPDATE users SET password_hash = ? WHERE username = ?")
        .bind(hash)
        .bind(&username)
        .execute(&db)
        .await?
        .rows_affected();

    anyhow::ensure!(updated == 1, "there's no account called {username:?}");

    sqlx::query("DELETE FROM sessions WHERE user_id = (SELECT id FROM users WHERE username = ?)")
        .bind(&username)
        .execute(&db)
        .await?;

    println!("Password for {username} changed; they've been signed out everywhere.");
    Ok(())
}

async fn rotate_secret_key(paths: Paths) -> anyhow::Result<()> {
    let db = db::open(paths.database()).await?;
    let secrets = secrets::Secrets::open(&paths.secret_key, &db).await?;
    let count = secrets.rotate(&db).await?;

    println!(
        "{} has a new key; {count} secret {} sealed with it.",
        paths.secret_key.display(),
        if count == 1 { "setting is" } else { "settings are" }
    );
    Ok(())
}

async fn serve(paths: Paths) -> anyhow::Result<()> {
    let level = std::fs::read_to_string(&paths.config_file)
        .ok()
        .and_then(|t| Config::parse(&t).ok())
        .map(|c| c.log.level)
        .unwrap_or_else(|| "info".into());

    let log = logging::init(&paths, &level)?;
    tracing::info!("Cobia {}", env!("COBIA_VERSION"));
    tracing::info!("config: {} ({})", paths.config_file.display(), paths.config_source);
    tracing::info!("data:   {} ({})", paths.data_dir.display(), paths.data_source);
    tracing::info!("database: {}", paths.database().display());

    let events = Events::new();
    let config = ConfigStore::load(&paths.config_file, events.clone())?;
    config.watch().context("can't watch config.toml for changes")?;
    let db = db::open(paths.database()).await.context("can't open the database")?;
    let secrets = Arc::new(secrets::Secrets::open(&paths.secret_key, &db).await?);

    let http = reqwest::Client::builder()
        .user_agent(concat!("cobia/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(30))
        .build()?;

    let (scanner, scan_rx) = library::Scanner::new();
    let media = Arc::new(media::MediaService::new(paths.cache_dir()));
    media.hw.configure(&config.current().transcode);

    #[cfg(feature = "torrent")]
    let automation = Arc::new(automation::Automation::new(&config.current())?);

    let state = Arc::new(AppState {
        #[cfg(feature = "torrent")]
        automation,
        paths,
        config,
        db,
        events,
        extensions: Default::default(),
        log,
        scanner,
        metadata: metadata::MetadataService::new(http.clone()),
        subtitles: Default::default(),
        media,
        passkeys: Default::default(),
        throttle: Default::default(),
        http,
        secrets,
        together: Default::default(),
        clips: Default::default(),
        music: Default::default(),
        books: Default::default(),
        tints: Default::default(),
        tailscale: Default::default(),
        permission_defaults: Default::default(),
    });

    library::scanner::spawn_worker(state.clone(), scan_rx);
    library::scanner::spawn_triggers(state.clone());
    metadata::spawn_worker(state.clone());
    music::spawn(state.clone());
    books::spawn(state.clone());
    tailscale::spawn(state.clone());
    extensions::Extensions::spawn(&state);

    #[cfg(feature = "torrent")]
    automation::spawn(state.clone());

    spawn_config_followers(state.clone());
    state.together.clone().spawn(state.db.clone());
    state.clips.start(&state).await;

    let mut rx = state.config.subscribe();

    loop {
        let network = rx.borrow_and_update().network.clone();
        let listener = match TcpListener::bind((bind_host(&network.host), network.port)).await {
            Ok(l) => l,
            Err(e) => {
                let addr = format_host_port(&network.host, network.port);
                tracing::error!("can't listen on {addr}: {e}. Change [network] in config.toml; I'll pick it up");

                tokio::select! {
                    r = rx.changed() => { r?; continue }
                    _ = shutdown_signal() => {
                        state.tailscale.withdraw().await;
                        return Ok(());
                    }
                }
            },
        };

        tracing::info!("ready at {}", format_listen_url(&network.host, network.port));

        let app = api::router(state.clone());

        tokio::select! {
            r = axum::serve(
                listener.tap_io(|tcp| { let _ = tcp.set_nodelay(true); }),
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            ) => r?,
            _ = network_changed(&mut rx, &network) => {
                tracing::info!("[network] changed; moving to the new address");
            }
            _ = shutdown_signal() => {
                tracing::info!("shutting down");
                state.tailscale.withdraw().await;

                #[cfg(feature = "torrent")]
                automation::engine::flush(&state).await;

                return Ok(());
            }
        }
    }
}

async fn network_changed(rx: &mut tokio::sync::watch::Receiver<Arc<Config>>, current: &config::Network) {
    loop {
        if rx.changed().await.is_err() {
            return std::future::pending().await;
        }

        let n = &rx.borrow().network;

        if n.host != current.host || n.port != current.port {
            return;
        }
    }
}

fn spawn_config_followers(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut rx = state.config.subscribe();
        let mut previous = rx.borrow_and_update().clone();

        while rx.changed().await.is_ok() {
            let config = rx.borrow_and_update().clone();

            if config.log != previous.log {
                state.log.set_level(&config.log.level);
            }

            if config.transcode != previous.transcode {
                state.media.hw.configure(&config.transcode);
            }

            if config.clips != previous.clips {
                if config.clips.enabled {
                    state.clips.resume(&state).await;
                } else {
                    state.clips.pause_all();
                }
            }

            if config.metadata != previous.metadata {
                state.metadata.wake();
            }

            if config.music != previous.music {
                music::loudness::wake(&state);
            }

            previous = config;
        }
    });
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");

        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }

    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

fn bind_host(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .filter(|s| s.parse::<std::net::Ipv6Addr>().is_ok())
        .unwrap_or(host)
}

fn format_host_port(host: &str, port: u16) -> String {
    if host.contains(':') && !(host.starts_with('[') && host.ends_with(']')) {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn format_listen_url(host: &str, port: u16) -> String {
    let shown = if host == "0.0.0.0" || host == "::" { "localhost" } else { host };
    format!("http://{}", format_host_port(shown, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_host_port_with_ipv6_brackets() {
        assert_eq!(format_host_port("0.0.0.0", 3000), "0.0.0.0:3000");
        assert_eq!(format_host_port("::", 3000), "[::]:3000");
        assert_eq!(format_host_port("::1", 3000), "[::1]:3000");
        assert_eq!(format_host_port("127.0.0.1", 3000), "127.0.0.1:3000");
        assert_eq!(format_host_port("fe80::1", 3000), "[fe80::1]:3000");
        assert_eq!(format_host_port("example.com", 3000), "example.com:3000");
    }

    #[test]
    fn formats_listen_url_with_ipv6_brackets() {
        assert_eq!(format_listen_url("0.0.0.0", 3000), "http://localhost:3000");
        assert_eq!(format_listen_url("::", 3000), "http://localhost:3000");
        assert_eq!(format_listen_url("::1", 3000), "http://[::1]:3000");
        assert_eq!(format_listen_url("127.0.0.1", 3000), "http://127.0.0.1:3000");
        assert_eq!(format_listen_url("fe80::1", 3000), "http://[fe80::1]:3000");
        assert_eq!(format_listen_url("example.com", 3000), "http://example.com:3000");
    }

    #[tokio::test]
    async fn binds_ipv6_loopback_tuple() {
        assert_eq!(bind_host("[::1]"), "::1");
        assert_eq!(bind_host("::1"), "::1");
        assert_eq!(bind_host("example.com"), "example.com");
        match TcpListener::bind((bind_host("[::1]"), 0)).await {
            Ok(listener) => {
                let addr = listener.local_addr().unwrap();
                assert!(addr.is_ipv6());
                assert!(addr.ip().is_loopback());
            },
            Err(e) if e.kind() == std::io::ErrorKind::AddrNotAvailable => {},
            Err(e) => panic!("unexpected error binding ::1: {e}"),
        }
    }
}
