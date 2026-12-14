// SPDX-License-Identifier: AGPL-3.0-or-later

#![cfg(feature = "torrent")]

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

struct Fixture {
    dir: PathBuf,
    server: Option<Child>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(server) = self.server.as_mut() {
            let _ = server.kill();
            let _ = server.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[tokio::test]
async fn restart_recovers_pending_imports_after_verifying_files() -> anyhow::Result<()> {
    const CONTENTS: &[u8] = b"payload for restart recovery";
    const PIECE: &[u8] = b"\xd3\x4d\xda\x10\xa8\x46\x19\x00\xb8\x0a\x72\x91\xf2\x55\xa1\x61\x3b\x2f\xd2\x1c";
    let mut fixture = Fixture {
        dir: std::env::temp_dir().join(format!("cobia-download-recovery-{}", uuid::Uuid::new_v4())),
        server: None,
    };
    let library = fixture.dir.join("library");
    let downloads = fixture.dir.join("downloads");
    fs::create_dir_all(&library)?;
    fs::create_dir_all(&downloads)?;
    let config = fixture.dir.join("config.toml");
    fs::write(
        &config,
        r#"
[network]
host = "127.0.0.1"
port = 0

[downloads]
port = 0
dht = false
upnp = false
import = "copy"

[tailscale]
detect = false

[[library]]
name = "Movies"
path = "library"
managed = true
"#,
    )?;
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::new().filename(fixture.dir.join("cobia.db")).create_if_missing(true))
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;

    fs::write(downloads.join("Present.mkv"), CONTENTS)?;
    for (id, name) in [(1_i64, "Present"), (2, "Missing")] {
        let filename = format!("{name}.mkv");
        let torrent = format!(
            "d4:infod6:lengthi{}e4:name{}:{filename}12:piece lengthi16384e6:pieces20:",
            CONTENTS.len(),
            filename.len()
        )
        .into_bytes();
        let torrent = [torrent.as_slice(), PIECE, b"ee"].concat();
        sqlx::query(
            "INSERT INTO movies (id, library, path, provider, provider_id, title, next_search)
             VALUES (?, 'Movies', ?, 'tmdb', ?, ?, 253402300799)",
        )
        .bind(id)
        .bind(library.join(name).to_string_lossy().as_ref())
        .bind(id.to_string())
        .bind(name)
        .execute(&db)
        .await?;
        sqlx::query(
            "INSERT INTO downloads (id, name, movie_id, link, save_path, state, torrent, added_at, finished_at)
             VALUES (?, ?, ?, '', ?, 'seeding', ?, 1, 1)",
        )
        .bind(id)
        .bind(name)
        .bind(id)
        .bind(downloads.to_string_lossy().as_ref())
        .bind(torrent)
        .execute(&db)
        .await?;
    }

    fixture.server = Some(
        Command::new(env!("CARGO_BIN_EXE_cobia"))
            .arg("--config")
            .arg(config)
            .arg("--data-dir")
            .arg(&fixture.dir)
            .stderr(Stdio::from(fs::File::create(fixture.dir.join("startup.log"))?))
            .spawn()?,
    );

    let mut rows = Vec::new();
    for _ in 0..100 {
        rows = sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT import_state, import_error FROM downloads ORDER BY id",
        )
        .fetch_all(&db)
        .await?;
        if rows.iter().all(|(state, _)| state != "pending") {
            break;
        }
        if fixture.server.as_mut().unwrap().try_wait()?.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        rows.iter().map(|(state, _)| state.as_str()).collect::<Vec<_>>(),
        ["done", "failed"],
        "imports: {rows:?}\n{}",
        fs::read_to_string(fixture.dir.join("startup.log"))?
    );
    assert!(rows[1].1.as_deref().is_some_and(|error| error.contains("missing")));
    assert_eq!(fs::read(library.join("Present/Present.mkv"))?, CONTENTS);
    let transfers: Vec<(String, String)> =
        sqlx::query_as("SELECT batch, kind FROM file_ops WHERE kind <> 'mkdir'").fetch_all(&db).await?;
    assert_eq!(transfers, [("import-1".into(), "copy".into())]);
    db.close().await;
    Ok(())
}
