// SPDX-License-Identifier: AGPL-3.0-or-later

//! What books don't say about themselves, looked up once each: Apple Books
//! first (blurbs and large covers, no key needed), then Open Library.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use sqlx::SqlitePool;
use tokio::sync::Notify;

use super::catalog::{self, BookRow};
use super::markup::plain;
use crate::db::now;
use crate::events::Event;
use crate::state::AppState;

#[derive(Default)]
pub struct Lookups {
    wake: Notify,
    cache: Mutex<HashMap<String, (Instant, Option<Found>)>>,
}

pub fn wake(state: &AppState) {
    state.books.online.wake.notify_one();
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Found {
    pub provider: &'static str,
    pub id: String,
    pub author: Option<String>,
    pub overview: Option<String>,
    pub subjects: Vec<String>,
    pub cover: Option<String>,
    pub date: Option<String>,
    pub rating: Option<f64>,
    pub pages: Option<i64>,
}

fn normalize(s: &str) -> String {
    let s = s.to_lowercase().replace(['’', '\''], "");
    let s: String = s.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.replace(" light novel", "").replace("light novel ", "")
}

fn numbers(s: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut n: Option<u32> = None;

    for c in s.chars() {
        match c.to_digit(10) {
            Some(d) => n = Some(n.unwrap_or(0).saturating_mul(10).saturating_add(d)),
            None => out.extend(n.take()),
        }
    }

    out.extend(n);
    out
}

/// How well a title found online matches the book's, if it does at all.
pub fn score(title: &str, authors: &[String], found_title: &str, found_authors: &[String]) -> Option<u32> {
    let (ours, theirs) = (normalize(title), normalize(found_title));

    if ours.is_empty() || numbers(&ours) != numbers(&theirs) {
        return None;
    }

    let title_score = if ours == theirs {
        3
    } else if theirs.starts_with(&format!("{ours} ")) || ours.starts_with(&format!("{theirs} ")) {
        2
    } else {
        return None;
    };

    if authors.is_empty() {
        return (title_score == 3).then_some(3);
    }

    let theirs: Vec<String> = found_authors.iter().map(|a| normalize(a)).collect();
    let by_them = authors.iter().any(|a| {
        let a = normalize(a);
        a.split(' ').filter(|w| w.chars().count() >= 2).any(|w| theirs.iter().any(|t| t.split(' ').any(|x| x == w)))
            || theirs.iter().any(|t| t == &a)
    });

    by_them.then_some(title_score + 2)
}

#[derive(Deserialize)]
struct AppleResults {
    results: Vec<AppleBook>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppleBook {
    track_id: i64,
    track_name: String,
    artist_name: Option<String>,
    description: Option<String>,
    #[serde(default)]
    genres: Vec<String>,
    release_date: Option<String>,
    artwork_url100: Option<String>,
    average_user_rating: Option<f64>,
    user_rating_count: Option<i64>,
}

impl AppleBook {
    fn found(self) -> Found {
        Found {
            provider: "apple-books",
            id: self.track_id.to_string(),
            author: self.artist_name.filter(|a| !a.trim().is_empty()),
            overview: self.description.map(|d| plain(&d)).filter(|d| !d.is_empty()),
            subjects: self.genres.into_iter().filter(|g| g != "Books").take(6).collect(),
            cover: self.artwork_url100.map(|u| u.replace("100x100bb", "1000x1500bb")),
            date: self.release_date.map(|d| d.chars().take(10).collect()),
            rating: self.average_user_rating.filter(|_| self.user_rating_count.unwrap_or(0) >= 3).map(|r| r * 2.0),
            pages: None,
        }
    }
}

#[derive(Deserialize)]
struct OpenLibraryResults {
    docs: Vec<OpenLibraryBook>,
}

#[derive(Deserialize)]
struct OpenLibraryBook {
    key: String,
    title: String,
    #[serde(default)]
    author_name: Vec<String>,
    first_publish_year: Option<i64>,
    cover_i: Option<i64>,
    #[serde(default)]
    subject: Vec<String>,
    number_of_pages_median: Option<i64>,
    ratings_average: Option<f64>,
    ratings_count: Option<i64>,
}

#[derive(Deserialize)]
struct OpenLibraryWork {
    description: Option<Description>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Description {
    Text(String),
    Typed { value: String },
}

fn country(state: &AppState) -> String {
    let language = state.config.current().metadata.language.clone();
    language.split(['-', '_']).nth(1).filter(|c| c.len() == 2).unwrap_or("us").to_lowercase()
}

async fn apple(state: &AppState, book: &BookRow) -> anyhow::Result<Option<Found>> {
    let authors = book.authors();
    let country = country(state);

    if let Some(isbn) = &book.isbn {
        let url = format!("https://itunes.apple.com/lookup?isbn={isbn}&country={country}");
        let r: AppleResults = state.http.get(url).send().await?.error_for_status()?.json().await?;

        if let Some(b) = r.results.into_iter().next() {
            return Ok(Some(b.found()));
        }
    }

    let term = [book.title.as_str(), authors.first().map(String::as_str).unwrap_or_default()].join(" ");
    let mut url = url::Url::parse("https://itunes.apple.com/search")?;
    url.query_pairs_mut()
        .append_pair("term", term.trim())
        .append_pair("media", "ebook")
        .append_pair("entity", "ebook")
        .append_pair("country", &country)
        .append_pair("limit", "15");

    let r: AppleResults = state.http.get(url).send().await?.error_for_status()?.json().await?;

    Ok(r.results
        .into_iter()
        .filter_map(|b| {
            let s = score(&book.title, &authors, &b.track_name, &b.artist_name.iter().cloned().collect::<Vec<_>>())?;
            Some((s, b))
        })
        .max_by_key(|(s, _)| *s)
        .map(|(_, b)| b.found()))
}

async fn open_library_search(http: &reqwest::Client, mut url: url::Url) -> anyhow::Result<Vec<OpenLibraryBook>> {
    url.query_pairs_mut().append_pair("limit", "10").append_pair(
        "fields",
        "key,title,author_name,first_publish_year,cover_i,subject,number_of_pages_median,ratings_average,ratings_count",
    );

    let r: OpenLibraryResults = http.get(url).send().await?.error_for_status()?.json().await?;
    Ok(r.docs)
}

async fn open_library_match(
    http: &reqwest::Client,
    mut url: url::Url,
    isbn: Option<&str>,
    title: &str,
    authors: &[String],
) -> anyhow::Result<Option<OpenLibraryBook>> {
    if let Some(isbn) = isbn {
        let mut isbn_url = url.clone();
        isbn_url.query_pairs_mut().append_pair("isbn", isbn);

        if let Some(d) = open_library_search(http, isbn_url).await?.into_iter().last() {
            return Ok(Some(d));
        }
    }

    url.query_pairs_mut().append_pair("title", title);
    if let Some(author) = authors.first() {
        url.query_pairs_mut().append_pair("author", author);
    }

    Ok(open_library_search(http, url)
        .await?
        .into_iter()
        .filter_map(|d| {
            let s = score(title, authors, &d.title, &d.author_name)?;
            Some((s, d))
        })
        .max_by_key(|(s, _)| *s)
        .map(|(_, d)| d))
}

async fn open_library(state: &AppState, book: &BookRow) -> anyhow::Result<Option<Found>> {
    let url = url::Url::parse("https://openlibrary.org/search.json")?;
    let best = open_library_match(&state.http, url, book.isbn.as_deref(), &book.title, &book.authors()).await?;

    let Some(d) = best else { return Ok(None) };

    let work: Option<OpenLibraryWork> =
        async { state.http.get(format!("https://openlibrary.org{}.json", d.key)).send().await.ok()?.json().await.ok() }
            .await;

    let overview = work.and_then(|w| w.description).map(|d| match d {
        Description::Text(t) | Description::Typed { value: t } => t,
    });

    Ok(Some(Found {
        provider: "open-library",
        id: d.key.trim_start_matches("/works/").to_string(),
        author: d.author_name.into_iter().next(),
        overview: overview.map(|o| strip_links(&o)).filter(|o| !o.is_empty()),
        subjects: super::genres(&d.subject),
        cover: d.cover_i.map(|c| format!("https://covers.openlibrary.org/b/id/{c}-L.jpg")),
        date: d.first_publish_year.map(|y| y.to_string()),
        rating: d.ratings_average.filter(|_| d.ratings_count.unwrap_or(0) >= 3).map(|r| r * 2.0),
        pages: d.number_of_pages_median,
    }))
}

/// Open Library's descriptions end in Markdown links to where they came from, and the like.
fn strip_links(s: &str) -> String {
    let s = s.split("\r\n----------").next().unwrap_or(s).split("\n----------").next().unwrap_or(s);
    let link = regex::Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap();
    link.replace_all(s, "$1").trim().to_string()
}

pub async fn lookup_query(state: &AppState, title: &str, author: Option<&str>) -> Option<Found> {
    let clean_title = title.trim();
    if clean_title.is_empty() {
        return None;
    }

    let key =
        format!("{}::{}", clean_title.to_ascii_lowercase(), author.unwrap_or_default().trim().to_ascii_lowercase());
    let ttl = Duration::from_secs(3600);
    if let Ok(cache) = state.books.online.cache.lock()
        && let Some((at, cached)) = cache.get(&key)
        && at.elapsed() < ttl
    {
        return cached.clone();
    }

    let authors: Vec<String> = author.map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).into_iter().collect();
    let country = country(state);

    let mut found = None;
    if let Ok(mut url) = url::Url::parse("https://itunes.apple.com/search") {
        let term = if let Some(a) = authors.first() { format!("{clean_title} {a}") } else { clean_title.to_string() };
        url.query_pairs_mut()
            .append_pair("term", term.trim())
            .append_pair("media", "ebook")
            .append_pair("entity", "ebook")
            .append_pair("country", &country)
            .append_pair("limit", "10");

        if let Ok(resp) = state.http.get(url).timeout(Duration::from_secs(6)).send().await
            && let Ok(ok) = resp.error_for_status()
            && let Ok(r) = ok.json::<AppleResults>().await
        {
            found = r
                .results
                .into_iter()
                .filter_map(|b| {
                    let s = score(
                        clean_title,
                        &authors,
                        &b.track_name,
                        &b.artist_name.iter().cloned().collect::<Vec<_>>(),
                    )?;
                    Some((s, b))
                })
                .max_by_key(|(s, _)| *s)
                .map(|(_, b)| b.found());
        }
    }

    if found.as_ref().is_none_or(|f| f.cover.is_none() || f.overview.is_none())
        && let Ok(mut url) = url::Url::parse("https://openlibrary.org/search.json")
    {
        url.query_pairs_mut().append_pair("title", clean_title);
        if let Some(a) = authors.first() {
            url.query_pairs_mut().append_pair("author", a);
        }
        url.query_pairs_mut()
            .append_pair("limit", "8")
            .append_pair("fields", "key,title,author_name,first_publish_year,cover_i,subject,number_of_pages_median,ratings_average,ratings_count");

        if let Ok(resp) = state.http.get(url).timeout(Duration::from_secs(6)).send().await
            && let Ok(ok) = resp.error_for_status()
            && let Ok(r) = ok.json::<OpenLibraryResults>().await
            && let Some(d) = r
                .docs
                .into_iter()
                .filter_map(|d| Some((score(clean_title, &authors, &d.title, &d.author_name)?, d)))
                .max_by_key(|(s, _)| *s)
                .map(|(_, d)| d)
        {
            let ol_cover = d.cover_i.map(|c| format!("https://covers.openlibrary.org/b/id/{c}-L.jpg"));
            let ol_author = d.author_name.into_iter().next();
            let ol_subjects = super::genres(&d.subject);
            let ol_date = d.first_publish_year.map(|y| y.to_string());
            let ol_rating = d.ratings_average.filter(|_| d.ratings_count.unwrap_or(0) >= 3).map(|r| r * 2.0);

            found = Some(match found {
                Some(mut apple) => {
                    apple.cover = apple.cover.or(ol_cover);
                    apple.author = apple.author.or(ol_author);
                    if apple.subjects.is_empty() {
                        apple.subjects = ol_subjects;
                    }
                    apple.date = apple.date.or(ol_date);
                    apple.rating = apple.rating.or(ol_rating);
                    apple.pages = apple.pages.or(d.number_of_pages_median);
                    apple
                },
                None => Found {
                    provider: "open-library",
                    id: d.key.trim_start_matches("/works/").to_string(),
                    author: ol_author,
                    overview: None,
                    subjects: ol_subjects,
                    cover: ol_cover,
                    date: ol_date,
                    rating: ol_rating,
                    pages: d.number_of_pages_median,
                },
            });
        }
    }

    if let Ok(mut cache) = state.books.online.cache.lock() {
        if cache.len() > 1000 {
            cache.retain(|_, (at, _)| at.elapsed() < ttl);
        }
        cache.insert(key, (Instant::now(), found.clone()));
    }

    found
}

pub async fn lookup(state: &AppState, book: &BookRow) -> anyhow::Result<Option<Found>> {
    let found = match apple(state, book).await {
        Ok(Some(f)) => Some(f),
        Ok(None) => None,
        Err(e) => {
            tracing::debug!("Apple Books on {:?}: {e:#}", book.title);
            None
        },
    };

    match found {
        Some(f) if f.overview.is_some() || book.description.is_some() => Ok(Some(f)),
        found => match open_library(state, book).await? {
            Some(mut ol) => {
                if let Some(apple) = found {
                    ol.cover = apple.cover.or(ol.cover);
                    ol.rating = apple.rating.or(ol.rating);
                }
                Ok(Some(ol))
            },
            None => Ok(found),
        },
    }
}

async fn save(db: &SqlitePool, book: &BookRow, found: Option<Found>) -> sqlx::Result<bool> {
    let f = found.unwrap_or_default();
    let provider = (!f.provider.is_empty()).then_some(f.provider);

    let updated = sqlx::query(
        "UPDATE books SET provider = ?, provider_id = ?, overview = ?, subjects = ?, online_cover = ?, online_date = ?,
            rating = ?, pages = ?, fetched_at = ?
         WHERE id = ? AND path = ? AND size = ? AND mtime = ? AND fetched_at IS NULL
            AND title = ? AND authors = ? AND isbn IS ?",
    )
    .bind(provider)
    .bind(provider.map(|_| f.id))
    .bind(f.overview)
    .bind(serde_json::to_string(&f.subjects).unwrap_or_else(|_| "[]".into()))
    .bind(f.cover)
    .bind(f.date)
    .bind(f.rating)
    .bind(f.pages)
    .bind(now())
    .bind(book.id)
    .bind(&book.path)
    .bind(book.size)
    .bind(book.mtime)
    .bind(&book.title)
    .bind(&book.authors)
    .bind(&book.isbn)
    .execute(db)
    .await?;

    Ok(updated.rows_affected() != 0)
}

pub fn spawn(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut changed: HashSet<String> = HashSet::new();
        let mut since = 0;

        loop {
            let next: Option<i64> =
                sqlx::query_scalar("SELECT id FROM books WHERE fetched_at IS NULL ORDER BY added_at DESC, id LIMIT 1")
                    .fetch_optional(&state.db)
                    .await
                    .unwrap_or(None);

            let book = match next {
                Some(id) => catalog::book(&state.db, id).await.ok().flatten(),
                None => None,
            };

            let Some(book) = book else {
                for library in changed.drain() {
                    state.events.send(Event::LibraryChanged { library });
                }

                tokio::select! {
                    _ = state.books.online.wake.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(3600)) => {}
                }

                continue;
            };

            match lookup(&state, &book).await {
                Ok(found) => {
                    match &found {
                        Some(f) => tracing::info!("found {:?} on {} ({})", book.title, f.provider, f.id),
                        None => tracing::info!("found nothing online about {:?}", book.title),
                    }

                    match save(&state.db, &book, found).await {
                        Ok(true) => {
                            changed.insert(book.library.clone());
                            since += 1;
                        },
                        Ok(false) => {},
                        Err(e) => tracing::warn!("saving what was found about {:?}: {e:#}", book.title),
                    }

                    // Every so often, so a big library shows what's been found as it goes.
                    if since >= 10 {
                        since = 0;

                        for library in changed.drain() {
                            state.events.send(Event::LibraryChanged { library });
                        }
                    }

                    // Apple's search takes about twenty a minute.
                    tokio::time::sleep(Duration::from_secs(3)).await;
                },
                Err(e) => {
                    tracing::warn!("looking up {:?} online: {e:#}; trying again later", book.title);

                    tokio::select! {
                        _ = state.books.online.wake.notified() => {}
                        _ = tokio::time::sleep(Duration::from_secs(900)) => {}
                    }
                },
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: &str, a: &[&str], ft: &str, fa: &[&str]) -> Option<u32> {
        let a: Vec<String> = a.iter().map(|x| x.to_string()).collect();
        let fa: Vec<String> = fa.iter().map(|x| x.to_string()).collect();
        score(t, &a, ft, &fa)
    }

    #[test]
    fn matches_titles_carefully() {
        assert_eq!(
            s("A Wizard of Earthsea", &["Ursula K. Le Guin"], "A Wizard of Earthsea", &["Ursula K. Le Guin"]),
            Some(5)
        );
        assert_eq!(s("Dune", &["Frank Herbert"], "Dune: Deluxe Edition", &["Frank Herbert"]), Some(4));
        assert_eq!(
            s("Bookworm: Part 1 Volume 2", &["Miya Kazuki"], "Bookworm: Part 1 Volume 3", &["Miya Kazuki"]),
            None
        );
        assert_eq!(s("Dune", &["Frank Herbert"], "Dune", &["Someone Else"]), None);
        assert_eq!(s("Dune", &[], "Dune Messiah", &["Frank Herbert"]), None);
        assert_eq!(s("It's Over", &["Kazuki Miya"], "Its Over", &["Miya Kazuki"]), Some(5));
    }

    #[tokio::test]
    async fn searches_by_title_and_author_only_after_an_isbn_miss() {
        use std::collections::HashMap;
        use std::sync::Mutex;

        use axum::extract::Query;
        use axum::routing::get;
        use axum::{Json, Router};
        use serde_json::json;

        let requests = Arc::new(Mutex::new(Vec::new()));
        let app = Router::new().route(
            "/search.json",
            get({
                let requests = Arc::clone(&requests);
                move |Query(q): Query<HashMap<String, String>>| async move {
                    requests.lock().unwrap().push(q.clone());

                    let docs = match q.get("isbn").map(String::as_str) {
                        Some("9780000000002") => json!([{ "key": "/works/isbn", "title": "Different edition" }]),
                        Some(_) => json!([]),
                        None => json!([{ "key": "/works/text", "title": "Dune", "author_name": ["Frank Herbert"] }]),
                    };
                    Json(json!({ "docs": docs }))
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = url::Url::parse(&format!("http://{}/search.json", listener.local_addr().unwrap())).unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let http = reqwest::Client::new();

        for (isbn, author, expected) in [
            ("9780000000002", "Frank Herbert", Some("/works/isbn")),
            ("9780000000019", "Frank Herbert", Some("/works/text")),
            ("9780000000026", "Jane Austen", None),
        ] {
            let found = open_library_match(&http, url.clone(), Some(isbn), "Dune", &[author.into()]).await.unwrap();
            assert_eq!(found.as_ref().map(|d| d.key.as_str()), expected);
        }

        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        for (index, isbn) in [(0, "9780000000002"), (1, "9780000000019"), (3, "9780000000026")] {
            assert_eq!(requests[index].get("isbn").map(String::as_str), Some(isbn));
            assert!(!requests[index].contains_key("title"));
        }
        for (index, author) in [(2, "Frank Herbert"), (4, "Jane Austen")] {
            assert!(!requests[index].contains_key("isbn"));
            assert_eq!(requests[index].get("title").map(String::as_str), Some("Dune"));
            assert_eq!(requests[index].get("author").map(String::as_str), Some(author));
        }
        server.abort();
    }

    #[test]
    fn strips_open_library_sources() {
        assert_eq!(strip_links("A [book](https://x) about it.\n----------\nAlso see"), "A book about it.");
    }

    #[tokio::test]
    async fn ignores_lookup_results_from_before_a_book_was_replaced() {
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(include_str!("../../migrations/0014_books.sql")).execute(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO books (id, library, path, size, mtime, format, title, sort_title, length, added_at)
             VALUES (1, 'books', 'book.epub', 100, 1, 'epub', 'First', 'first', 10, 1)",
        )
        .execute(&db)
        .await
        .unwrap();

        let original = catalog::book(&db, 1).await.unwrap().unwrap();
        sqlx::query("UPDATE books SET title = 'Second', mtime = 2, fetched_at = NULL WHERE id = 1")
            .execute(&db)
            .await
            .unwrap();

        let first = Found { provider: "open-library", id: "first".into(), ..Found::default() };
        assert!(!save(&db, &original, Some(first)).await.unwrap());
        assert!(!save(&db, &original, None).await.unwrap());

        let replacement = catalog::book(&db, 1).await.unwrap().unwrap();
        assert_eq!(replacement.title, "Second");
        assert!(replacement.provider_id.is_none());
        assert!(replacement.fetched_at.is_none());

        let second = Found { provider: "open-library", id: "second".into(), ..Found::default() };
        assert!(save(&db, &replacement, Some(second)).await.unwrap());
        let saved = catalog::book(&db, 1).await.unwrap().unwrap();
        assert_eq!(saved.provider_id.as_deref(), Some("second"));
        assert!(saved.fetched_at.is_some());
    }
}
