// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::json;

use super::test_support::{Fixture, user};

#[tokio::test]
async fn failed_auto_approval_returns_a_pending_request_and_alerts_managers() {
    let fixture =
        Fixture::new("[[library]]\nname = 'Shows'\npath = 'shows'\nmetadata-provider = 'tmdb'", reqwest::Client::new())
            .await;
    let db = &fixture.state.db;
    sqlx::query(
        "CREATE TRIGGER reject_series BEFORE INSERT ON series
         BEGIN SELECT RAISE(ABORT, 'temporarily unable to add series'); END",
    )
    .execute(db)
    .await
    .unwrap();
    let mut owner = user(false);
    owner.permissions.auto_approve = true;
    let res = fixture
        .execute(
            owner.clone(),
            r#"mutation { createRequest(input: {library: "Shows", providerId: "42", name: "Show"}) { id state } }"#,
        )
        .await;
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    let data = res.data.into_json().unwrap();
    let request = &data["createRequest"];
    let id = request["id"].as_i64().unwrap();
    assert_eq!(request["state"], "PENDING");

    let res = fixture.execute(owner, "{ requests { id state } }").await;
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    assert_eq!(res.data.into_json().unwrap()["requests"], json!([{"id": id, "state": "PENDING"}]));
    let notices: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT user_id, kind, title FROM notifications").fetch_all(db).await.unwrap();
    assert_eq!(notices, vec![(1, "request".into(), "owner requested Show".into())]);

    sqlx::query("DROP TRIGGER reject_series").execute(db).await.unwrap();
    sqlx::query(
        "INSERT INTO series (library, path, title, provider, provider_id, added_at, schedule_at)
         VALUES ('Shows', 'shows/Show', 'Show', 'tmdb', '42', 1, 1)",
    )
    .execute(db)
    .await
    .unwrap();
    let res = fixture.execute(user(true), format!("mutation {{ approveRequest(id: {id}) {{ id state }} }}")).await;
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    assert_eq!(res.data.into_json().unwrap()["approveRequest"], json!({"id": id, "state": "APPROVED"}));
    fixture.close().await;
}
