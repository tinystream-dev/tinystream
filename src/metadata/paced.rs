// SPDX-License-Identifier: AGPL-3.0-or-later

use std::time::{Duration, SystemTime};

use reqwest::header::RETRY_AFTER;
use reqwest::{RequestBuilder, Response, StatusCode};
use tokio::sync::{Mutex, Semaphore};
use tokio::time::{Instant, sleep_until};

pub(super) struct Pacer {
    spacing: Duration,
    next: Mutex<Instant>,
    slots: Semaphore,
}

impl Pacer {
    pub fn new(spacing: Duration) -> Self {
        Self { spacing, next: Mutex::new(Instant::now()), slots: Semaphore::new(4) }
    }

    async fn wait(&self) {
        loop {
            let mut next = self.next.lock().await;
            let now = Instant::now();
            if *next <= now {
                *next = now + self.spacing;
                return;
            }
            let until = *next;
            drop(next);
            sleep_until(until).await;
        }
    }

    pub async fn send(&self, request: impl Fn() -> RequestBuilder) -> reqwest::Result<Response> {
        let _slot = self.slots.acquire().await.expect("never closed");
        let mut retries = 0;
        loop {
            self.wait().await;
            let response = request().send().await?;
            if response.status() != StatusCode::TOO_MANY_REQUESTS {
                return Ok(response);
            }

            let delay = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| retry_after(v, SystemTime::now()))
                .unwrap_or(Duration::from_secs(5));
            let limit = Duration::from_secs(60);
            let mut next = self.next.lock().await;
            *next = (*next).max(Instant::now() + delay.min(limit));
            if retries == 2 || delay > limit {
                return Ok(response);
            }
            retries += 1;
        }
    }
}

fn retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    if let Ok(seconds) = value.parse() {
        return Some(Duration::from_secs(seconds));
    }
    Some(httpdate::parse_http_date(value).ok()?.duration_since(now).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::routing::get;

    use super::*;

    #[test]
    fn retry_after_accepts_seconds_and_http_dates() {
        let now = SystemTime::UNIX_EPOCH;
        let delay = Duration::from_secs(10);
        let date = httpdate::fmt_http_date(now + delay);
        assert_eq!(retry_after("10", now), Some(delay));
        assert_eq!(retry_after(&date, now), Some(delay));
        assert_eq!(retry_after(&date, now + delay * 2), Some(Duration::ZERO));
        assert_eq!(retry_after("invalid", now), None);
    }

    #[tokio::test]
    async fn concurrent_callers_share_the_same_spacing() {
        let spacing = Duration::from_millis(10);
        let pacer = Pacer::new(spacing);
        let start = Instant::now();
        tokio::join!(pacer.wait(), pacer.wait(), pacer.wait());
        assert!(start.elapsed() >= spacing * 2);
    }

    #[tokio::test]
    async fn retries_are_paced_and_bounded() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let app = Router::new().route(
            "/",
            get(move || {
                let n = count.fetch_add(1, Ordering::Relaxed);
                async move {
                    let status = if n == 1 { StatusCode::OK } else { StatusCode::TOO_MANY_REQUESTS };
                    (status, [(RETRY_AFTER, if n == 0 { "1" } else { "0" })])
                }
            }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let spacing = Duration::from_millis(10);
        let pacer = Pacer::new(spacing);
        let start = Instant::now();
        assert_eq!(pacer.send(|| http.get(&url)).await.unwrap().status(), StatusCode::OK);
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert!(start.elapsed() >= Duration::from_secs(1));
        let start = Instant::now();
        assert_eq!(pacer.send(|| http.get(&url)).await.unwrap().status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(calls.load(Ordering::Relaxed), 5);
        assert!(start.elapsed() >= spacing * 2);
    }
}
