// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::json;

use super::test_support::{Fixture, user};

#[tokio::test]
async fn older_pending_request_stays_visible_behind_300_newer_approvals() {
    let fixture = Fixture::new("", reqwest::Client::new()).await;
    let pending_id: i64 = sqlx::query_scalar(
        "INSERT INTO requests (user_id, provider, provider_id, title, kind, state, created_at)
         VALUES (2, 'tmdb', 'old-pending', 'Old Pending Show', 'show', 'pending', 1) RETURNING id",
    )
    .fetch_one(&fixture.state.db)
    .await
    .unwrap();

    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 2 UNION ALL SELECT i + 1 FROM n WHERE i < 302)
         INSERT INTO requests (user_id, provider, provider_id, title, kind, state, created_at, decided_at)
         SELECT 2, 'tmdb', 'approved-' || i, 'Approved Show', 'show', 'approved', i, i FROM n",
    )
    .execute(&fixture.state.db)
    .await
    .unwrap();

    for manager in [true, false] {
        let user = user(manager);
        let name = user.username.clone();
        let res = fixture.execute(user, "{ requests { id state name } }").await;
        assert!(res.errors.is_empty(), "errors for {name}: {:?}", res.errors);
        let data = res.data.into_json().unwrap();
        let rows = data["requests"].as_array().unwrap();
        assert_eq!(
            rows.last(),
            Some(&json!({"id": pending_id, "state": "PENDING", "name": "Old Pending Show"})),
            "pending request missing from {name} view",
        );
        assert_eq!(rows.len(), 301, "expected 300 decisions and 1 pending request for {name}");
    }

    fixture.close().await;
}
