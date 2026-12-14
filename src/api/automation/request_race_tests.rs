// SPDX-License-Identifier: AGPL-3.0-or-later

use std::time::Duration;

use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::time::timeout;

use super::test_support::{Fixture, user};

#[tokio::test]
async fn deciding_a_request_during_show_preparation_leaves_series_untouched() {
    for (manager, decision, resubmit) in [
        (false, "deleteRequest(id: 1)", false),
        (true, "declineRequest(id: 1) { state }", false),
        (false, "deleteRequest(id: 1)", true),
    ] {
        let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", proxy.local_addr().unwrap());
        let http = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all(address).unwrap())
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap();
        let fixture =
            Fixture::new("[[library]]\nname = 'Shows'\npath = 'shows'\nmetadata-provider = 'anilist'", http).await;
        let db = &fixture.state.db;
        sqlx::query(
            "INSERT INTO requests (id, user_id, provider, provider_id, title, library, created_at)
             VALUES (1, 2, 'anilist', '42', 'Show', 'Shows', 1)",
        )
        .execute(db)
        .await
        .unwrap();
        sqlx::query(
            "CREATE TRIGGER cached_schedule AFTER INSERT ON series
             BEGIN UPDATE series SET schedule_at = 1 WHERE id = NEW.id; END",
        )
        .execute(db)
        .await
        .unwrap();

        let mut events = fixture.state.events.subscribe();
        let approval = fixture.execute(user(true), "mutation { approveRequest(id: 1) { state } }");
        let decide = async {
            let (stream, _) = timeout(Duration::from_secs(5), proxy.accept()).await.unwrap().unwrap();
            let mut stream = BufReader::new(stream);
            let mut header = String::new();
            loop {
                let size = stream.read_line(&mut header).await.unwrap();
                assert_ne!(size, 0, "metadata proxy received an incomplete request");
                if header.ends_with("\r\n\r\n") {
                    break;
                }
            }
            assert!(header.starts_with("CONNECT "), "expected a metadata request");
            let response = fixture.execute(user(manager), format!("mutation {{ {decision} }}")).await;
            assert!(response.errors.is_empty(), "{:?}", response.errors);
            if resubmit {
                let response = fixture.execute(user(false),
                    r#"mutation { createRequest(input: {library: "Shows", providerId: "42", name: "Show"}) { id state } }"#,
                ).await;
                assert!(response.errors.is_empty(), "{:?}", response.errors);
                assert_eq!(response.data.into_json().unwrap()["createRequest"], json!({"id": 1, "state": "PENDING"}));
            }
            stream
                .get_mut()
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
        };
        let (response, ()) = tokio::join!(approval, decide);
        assert_eq!(response.errors.len(), 1);
        assert_eq!(response.errors[0].message, "this request is no longer pending");
        let status: Option<String> =
            sqlx::query_scalar("SELECT state FROM requests WHERE id = 1").fetch_optional(db).await.unwrap();
        let expected = if resubmit { Some("pending") } else { manager.then_some("declined") };
        assert_eq!(status.as_deref(), expected);
        let series: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM series").fetch_one(db).await.unwrap();
        assert_eq!(series, 0, "approval created a show after {decision}");
        while let Ok(event) = events.try_recv() {
            assert!(!matches!(event, crate::events::Event::SeriesChanged { .. }));
        }
        fixture.close().await;
    }
}

#[tokio::test]
async fn approval_commits_monitoring_before_the_first_schedule_refresh() {
    let fixture = Fixture::new("[[library]]\nname = 'Shows'\npath = 'shows'", reqwest::Client::new()).await;
    let db = &fixture.state.db;
    sqlx::query(
        "INSERT INTO requests (id, user_id, provider, provider_id, title, library, created_at)
         VALUES (1, 2, 'tmdb', '42', 'Show', 'Shows', 1)",
    )
    .execute(db)
    .await
    .unwrap();

    let mut events = fixture.state.events.subscribe();
    let response = fixture.execute(user(true), "mutation { approveRequest(id: 1) { state seriesId } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let (id, monitor, schedule_at): (i64, String, Option<i64>) =
        sqlx::query_as("SELECT id, monitor, schedule_at FROM series").fetch_one(db).await.unwrap();
    assert_eq!((monitor.as_str(), schedule_at), ("missing", None));
    assert_eq!(response.data.into_json().unwrap()["approveRequest"], json!({"state": "APPROVED", "seriesId": id}));
    assert!(matches!(events.try_recv().unwrap(), crate::events::Event::SeriesChanged { series_id } if series_id == id));
    assert!(matches!(
        events.try_recv().unwrap(),
        crate::events::Event::RequestDecided { request_id: 1, approved: true }
    ));
    fixture.close().await;
}
