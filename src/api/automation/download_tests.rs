// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::{Value, json};

use super::test_support::{Fixture, user};
use super::{DownloadState, torrent_error};
use crate::db::now;

async fn query(fixture: &Fixture, query: &str) -> Value {
    let mut admin = user(true);
    admin.permissions.downloads = true;
    let response = fixture.execute(admin, query).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    response.data.into_json().unwrap()
}

#[tokio::test]
async fn full_history_keeps_every_live_download_in_the_list() {
    let fixture = Fixture::new("", reqwest::Client::new()).await;
    sqlx::query(
        "WITH RECURSIVE ids(id) AS (SELECT 1 UNION ALL SELECT id + 1 FROM ids WHERE id < 304)
         INSERT INTO downloads (id, name, link, save_path, state, added_at)
         SELECT id, 'Release', 'magnet:', '.', CASE id
             WHEN 1 THEN 'downloading' WHEN 2 THEN 'paused' WHEN 3 THEN 'seeding' ELSE 'done' END,
             CASE WHEN id <= 3 THEN 1 ELSE ? + id END
         FROM ids",
    )
    .bind(now() - 3_600)
    .execute(&fixture.state.db)
    .await
    .unwrap();

    let data = query(&fixture, "{ downloads { id state } download(id: 4) { id } }").await;
    fixture.close().await;
    let rows = data["downloads"].as_array().unwrap();
    assert_eq!(rows.len(), 303);
    assert_eq!(rows.iter().filter(|row| row["state"] == "DONE").count(), 300);
    for (id, state) in [(1, "DOWNLOADING"), (2, "PAUSED"), (3, "SEEDING")] {
        assert!(rows.contains(&json!({ "id": id, "state": state })));
    }
    assert!(!rows.iter().any(|row| row["id"] == 4));
    assert_eq!(data["download"], json!({ "id": 4 }));
}

#[tokio::test]
async fn history_uses_removal_and_completion_times_with_legacy_fallback() {
    let fixture = Fixture::new("", reqwest::Client::new()).await;
    sqlx::query(
        "INSERT INTO downloads (id, name, link, save_path, state, added_at, finished_at, removed_at)
         VALUES (1, 'Long seed', 'magnet:', '.', 'done', 1, 2, ?1 - 10),
                (2, 'Finished', 'magnet:', '.', 'done', 1, ?1 - 20, NULL),
                (3, 'Legacy recent', 'magnet:', '.', 'done', ?1 - 30, NULL, NULL),
                (4, 'Expired', 'magnet:', '.', 'done', 1, 2, 3),
                (5, 'Legacy expired', 'magnet:', '.', 'done', 1, NULL, NULL),
                (6, 'Removed', 'magnet:', '.', 'removed', 1, NULL, ?1 - 40)",
    )
    .bind(now())
    .execute(&fixture.state.db)
    .await
    .unwrap();

    let data = query(&fixture, "{ downloads { id } download(id: 4) { id } }").await;
    fixture.close().await;
    assert_eq!(data["downloads"], json!([{ "id": 1 }, { "id": 2 }, { "id": 3 }, { "id": 6 }]));
    assert_eq!(data["download"], json!({ "id": 4 }));
}

#[test]
fn current_torrent_status_takes_precedence_over_a_stored_error() {
    let mut status = libtorrent_sys::Status::default();
    assert_eq!(torrent_error(DownloadState::Seeding, Some("old error".into()), Some(&status)), None);
    status.error = "current error".into();
    assert_eq!(
        torrent_error(DownloadState::Seeding, Some("old error".into()), Some(&status)).as_deref(),
        Some("current error")
    );
    assert_eq!(
        torrent_error(DownloadState::Failed, Some("could not restore".into()), None).as_deref(),
        Some("could not restore")
    );
}

#[tokio::test]
async fn finished_history_shows_the_import_failure_after_a_torrent_recovers() {
    let fixture = Fixture::new("", reqwest::Client::new()).await;
    sqlx::query(
        "INSERT INTO downloads (id, name, link, save_path, state, added_at, error, import_state, import_error)
         VALUES (1, 'Release', 'magnet:', '.', 'done', 1, 'old error', 'failed', 'library unavailable')",
    )
    .execute(&fixture.state.db)
    .await
    .unwrap();

    let data = query(&fixture, "{ download(id: 1) { error importState importError } }").await;
    fixture.close().await;
    assert_eq!(
        data["download"],
        json!({ "error": null, "importState": "FAILED", "importError": "library unavailable" })
    );
}
