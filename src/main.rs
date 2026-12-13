// SPDX-License-Identifier: AGPL-3.0-or-later

//! # tinystream
//!
//! <img src="https://raw.githubusercontent.com/tinystream-dev/tinystream/main/assets/logos/logo.svg" alt="tinystream logo" width="128">
//!
//! A small self-hosted media server for your shows, movies and music.
//!
//! [![CI](https://github.com/tinystream-dev/tinystream/actions/workflows/ci.yml/badge.svg)](https://github.com/tinystream-dev/tinystream/actions/workflows/ci.yml)
//! [![Release](https://github.com/tinystream-dev/tinystream/actions/workflows/release.yml/badge.svg)](https://github.com/tinystream-dev/tinystream/actions/workflows/release.yml)
//! [![Latest release](https://img.shields.io/github/v/release/tinystream-dev/tinystream?sort=semver)](https://github.com/tinystream-dev/tinystream/releases/latest)
//! [![License: AGPL v3](https://img.shields.io/badge/license-AGPL--3.0--or--later-blue.svg)](https://github.com/tinystream-dev/tinystream/blob/main/LICENSE)
//! [![Rust 1.94+](https://img.shields.io/badge/rust-1.94%2B-orange.svg)](https://www.rust-lang.org)
//!
//! ## License
//!
//! Released under the [AGPL-3.0-or-later](https://github.com/tinystream-dev/tinystream/blob/main/LICENSE) open-source license.

#![cfg_attr(not(feature = "torrent"), allow(dead_code, unused_imports))]
#![recursion_limit = "256"]

mod api;
mod auth;
#[cfg(feature = "torrent")]
mod automation;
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
mod tailscale;
mod tint;
mod together;
#[cfg(feature = "web-ui")]
mod web;

use std::sync::Arc;

use anyhow::Context;
use axum::serve::ListenerExt;
use clap::Parser;
use tinystream_theme as theme;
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
    let username = username.trim();
    let db_path = paths.database();
    anyhow::ensure!(db_path.exists(), "database not found at {} (check --data-dir)", db_path.display());

    let password = match password {
        Some(p) => p,
        None => read_password(username)?,
    };

    auth::validate_credentials(username, &password).map_err(|e| anyhow::anyhow!(e.message))?;
    let db = db::open(&db_path).await?;
    let hash = auth::hash_password(password).await?;

    apply_password_reset(&db, username, &hash).await?;

    println!("Password for {username} changed; they've been signed out everywhere.");
    Ok(())
}

async fn apply_password_reset(db: &sqlx::SqlitePool, username: &str, hash: &str) -> anyhow::Result<()> {
    let username = username.trim();
    let mut tx = db.begin().await?;

    let user_id: Option<i64> = sqlx::query_scalar("UPDATE users SET password_hash = ? WHERE username = ? RETURNING id")
        .bind(hash)
        .bind(username)
        .fetch_optional(&mut *tx)
        .await?;

    let Some(user_id) = user_id else {
        anyhow::bail!("there's no account called {username:?}");
    };

    sqlx::query("DELETE FROM sessions WHERE user_id = ?").bind(user_id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM password_resets WHERE user_id = ?").bind(user_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

fn read_password(username: &str) -> std::io::Result<String> {
    use std::io::Write;

    eprint!("New password for {username}: ");
    std::io::stderr().flush()?;

    let stdin = std::io::stdin();

    #[cfg(unix)]
    let echo_guard = {
        use std::io::IsTerminal;
        if stdin.is_terminal() { disable_echo(&stdin)? } else { None }
    };

    let mut line = String::new();
    let read_result = stdin.read_line(&mut line);

    #[cfg(unix)]
    if let Some(guard) = echo_guard {
        drop(guard);
        eprintln!();
    }

    read_result?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

#[cfg(unix)]
struct EchoGuard {
    fd: libc::c_int,
    orig: libc::termios,
}

#[cfg(unix)]
impl Drop for EchoGuard {
    fn drop(&mut self) {
        unsafe {
            libc::tcsetattr(self.fd, libc::TCSANOW, &self.orig);
        }
    }
}

#[cfg(unix)]
fn disable_echo(stdin: &std::io::Stdin) -> std::io::Result<Option<EchoGuard>> {
    use std::os::fd::AsRawFd;

    let fd = stdin.as_raw_fd();
    let mut orig = std::mem::MaybeUninit::<libc::termios>::uninit();

    if unsafe { libc::tcgetattr(fd, orig.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }

    let orig = unsafe { orig.assume_init() };
    let mut no_echo = orig;
    no_echo.c_lflag &= !libc::ECHO;

    if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &no_echo) } != 0 {
        return Err(std::io::Error::last_os_error());
    }

    Ok(Some(EchoGuard { fd, orig }))
}

async fn rotate_secret_key(paths: Paths) -> anyhow::Result<()> {
    let db = db::open(&paths.database()).await?;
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
    tracing::info!("tinystream {}", env!("TINYSTREAM_VERSION"));
    tracing::info!("config: {} ({})", paths.config_file.display(), paths.config_source);
    tracing::info!("data:   {} ({})", paths.data_dir.display(), paths.data_source);

    let events = Events::new();
    let config = ConfigStore::load(&paths.config_file, events.clone())?;
    config.watch().context("can't watch config.toml for changes")?;
    let db = db::open(&paths.database()).await.context("can't open the database")?;
    let secrets = Arc::new(secrets::Secrets::open(&paths.secret_key, &db).await?);

    let http = reqwest::Client::builder()
        .user_agent(concat!("tinystream/", env!("CARGO_PKG_VERSION")))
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
        let addr = format!("{}:{}", network.host, network.port);

        let listener = match TcpListener::bind(&addr).await {
            Ok(l) => l,
            Err(e) => {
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

        let shown = if network.host == "0.0.0.0" || network.host == "::" { "localhost" } else { &network.host };
        tracing::info!("ready at http://{shown}:{}", network.port);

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

#[cfg(test)]
mod tests {
    use super::*;

    async fn test_db() -> sqlx::SqlitePool {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();

        sqlx::raw_sql(
            "CREATE TABLE users (id INTEGER PRIMARY KEY, username TEXT UNIQUE COLLATE NOCASE, password_hash TEXT);
             CREATE TABLE sessions (token_hash TEXT PRIMARY KEY, user_id INTEGER);
             CREATE TABLE password_resets (token_hash TEXT PRIMARY KEY, user_id INTEGER, created_at INTEGER, expires_at INTEGER);
             INSERT INTO users VALUES (1, 'Admin', 'old-admin'), (2, 'Guest', 'old-guest');
             INSERT INTO sessions VALUES ('s1', 1), ('s2', 1), ('s3', 2);
             INSERT INTO password_resets VALUES ('r1', 1, 100, 200), ('r2', 2, 100, 200);",
        )
        .execute(&db)
        .await
        .unwrap();

        db
    }

    #[tokio::test]
    async fn reset_password_trims_username_and_clears_sessions_and_resets() {
        let db = test_db().await;

        apply_password_reset(&db, "  admin \n", "new-hash").await.unwrap();

        let admin_hash: String =
            sqlx::query_scalar("SELECT password_hash FROM users WHERE id = 1").fetch_one(&db).await.unwrap();
        let guest_hash: String =
            sqlx::query_scalar("SELECT password_hash FROM users WHERE id = 2").fetch_one(&db).await.unwrap();
        assert_eq!(admin_hash, "new-hash");
        assert_eq!(guest_hash, "old-guest");

        let admin_sessions: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE user_id = 1").fetch_one(&db).await.unwrap();
        let guest_sessions: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE user_id = 2").fetch_one(&db).await.unwrap();
        assert_eq!(admin_sessions, 0);
        assert_eq!(guest_sessions, 1);

        let admin_resets: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM password_resets WHERE user_id = 1").fetch_one(&db).await.unwrap();
        let guest_resets: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM password_resets WHERE user_id = 2").fetch_one(&db).await.unwrap();
        assert_eq!(admin_resets, 0);
        assert_eq!(guest_resets, 1);
    }

    #[tokio::test]
    async fn reset_password_errors_on_missing_user() {
        let db = test_db().await;

        let err = apply_password_reset(&db, "  nobody  ", "new-hash").await.unwrap_err();
        assert!(err.to_string().contains("\"nobody\""), "unexpected error: {err}");

        let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions").fetch_one(&db).await.unwrap();
        let resets: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM password_resets").fetch_one(&db).await.unwrap();
        assert_eq!(sessions, 3);
        assert_eq!(resets, 2);
    }

    #[tokio::test]
    async fn reset_password_errors_when_database_missing() {
        let dir = std::env::temp_dir().join(format!("tinystream-reset-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let paths = Paths {
            config_file: dir.join("config.toml"),
            config_source: paths::Source::Flag,
            data_dir: dir.clone(),
            data_source: paths::Source::Flag,
            secret_key: dir.join("secret.key"),
        };

        let err = reset_password(paths.clone(), "admin".into(), Some("secret123".into())).await.unwrap_err();
        assert!(err.to_string().contains("database not found"), "unexpected error: {err}");
        assert!(!paths.database().exists());
    }
}
