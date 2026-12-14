// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::json;

use super::test_support::{Fixture, user};

#[tokio::test]
async fn approving_a_show_records_the_destination_library() {
    let fixture = Fixture::new(
        "[[library]]\nname = 'Original'\npath = 'original'\n[[library]]\nname = 'Destination'\npath = 'destination'",
        reqwest::Client::new(),
    )
    .await;
    let db = &fixture.state.db;
    let request_id: i64 = sqlx::query_scalar(
        "INSERT INTO requests (user_id, provider, provider_id, title, library, created_at)
         VALUES (2, 'tmdb', '42', 'Show', 'Original', 1) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    let series_id: i64 = sqlx::query_scalar(
        "INSERT INTO series (library, path, title, provider, provider_id, added_at, schedule_at)
         VALUES ('Destination', 'destination/Show', 'Show', 'tmdb', '42', 1, 1) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();

    let res = fixture
        .execute(
            user(true),
            format!(
                "mutation {{ approveRequest(id: {request_id}, library: \"Destination\") {{ library state seriesId }} }}"
            ),
        )
        .await;
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    assert_eq!(
        res.data.into_json().unwrap()["approveRequest"],
        json!({"library": "Destination", "state": "APPROVED", "seriesId": series_id}),
    );
    let managed: (String, String) =
        sqlx::query_as("SELECT library, monitor FROM series WHERE id = ?").bind(series_id).fetch_one(db).await.unwrap();
    assert_eq!(managed, ("Destination".into(), "missing".into()));

    fixture.close().await;
}
