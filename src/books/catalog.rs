// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::{HashMap, HashSet};

use sqlx::SqlitePool;

pub const COLUMNS: &str = "id, library, path, size, mtime, format, title, sort_title, authors, series, series_index, \
    description, publisher, published, language, isbn, genres, length, chapters, embedded_cover, provider, \
    provider_id, overview, subjects, online_cover, online_date, rating, pages, fetched_at, added_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct BookRow {
    pub id: i64,
    pub library: String,
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    pub format: String,
    pub title: String,
    pub sort_title: String,
    pub authors: String,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub language: Option<String>,
    pub isbn: Option<String>,
    pub genres: String,
    pub length: i64,
    pub chapters: i64,
    pub embedded_cover: bool,
    pub provider: Option<String>,
    pub provider_id: Option<String>,
    pub overview: Option<String>,
    pub subjects: String,
    pub online_cover: Option<String>,
    pub online_date: Option<String>,
    pub rating: Option<f64>,
    pub pages: Option<i64>,
    pub fetched_at: Option<i64>,
    pub added_at: i64,
}

pub fn list(s: &str) -> Vec<String> {
    serde_json::from_str(s).unwrap_or_default()
}

impl BookRow {
    pub fn authors(&self) -> Vec<String> {
        list(&self.authors)
    }

    /// Its genres: the file's, or else what was found online.
    pub fn genres(&self) -> Vec<String> {
        let own = list(&self.genres);
        if own.is_empty() { list(&self.subjects) } else { own }
    }

    pub fn has_cover(&self) -> bool {
        self.embedded_cover || self.online_cover.is_some()
    }

    /// Its series and which book in it: what the file says, or else what its title or name does.
    pub fn series(&self) -> (Option<String>, Option<f64>) {
        let guess = || super::series::guess(&self.title, &self.path);

        match &self.series {
            Some(s) => (Some(s.clone()), self.series_index.or_else(|| guess().map(|(_, n)| n))),
            None => guess().map_or((None, None), |(s, n)| (Some(s), Some(n))),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, sqlx::FromRow)]
pub struct Reading {
    pub position: i64,
    pub length: i64,
    pub finished: bool,
    pub updated_at: i64,
}

impl Reading {
    /// How far into the book this is, from 0 to 1.
    pub fn progress(&self) -> f64 {
        if self.finished {
            return 1.0;
        }

        if self.length <= 0 {
            return 0.0;
        }

        (self.position as f64 / self.length as f64).clamp(0.0, 1.0)
    }

    /// The position, in the book as it is now (which may have been changed since).
    pub fn position_in(&self, length: i64) -> i64 {
        if self.length == length || self.length <= 0 {
            return self.position.min(length);
        }

        ((self.position as f64 / self.length as f64) * length as f64).round() as i64
    }
}

pub async fn book(db: &SqlitePool, id: i64) -> sqlx::Result<Option<BookRow>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM books WHERE id = ?")))
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn by_path(db: &SqlitePool, path: &str) -> sqlx::Result<Option<BookRow>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM books WHERE path = ?")))
        .bind(path)
        .fetch_optional(db)
        .await
}

/// A library's books by title, a series' books together in order.
pub async fn books(db: &SqlitePool, library: &str) -> sqlx::Result<Vec<BookRow>> {
    let rows: Vec<BookRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM books WHERE library = ?")))
            .bind(library)
            .fetch_all(db)
            .await?;

    let mut keyed: Vec<_> = rows
        .into_iter()
        .map(|b| {
            let (series, index) = b.series();
            let key = series.map_or_else(|| b.sort_title.clone(), |s| crate::library::parse::sort_title(&s));
            (key, index, b)
        })
        .collect();

    keyed.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.unwrap_or(f64::MAX).total_cmp(&b.1.unwrap_or(f64::MAX)))
            .then_with(|| a.2.sort_title.cmp(&b.2.sort_title))
    });

    Ok(keyed.into_iter().map(|(.., b)| b).collect())
}

/// How many books a library has, a series counting as one.
pub async fn count(db: &SqlitePool, library: &str) -> sqlx::Result<usize> {
    let rows: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT title, path, series FROM books WHERE library = ?").bind(library).fetch_all(db).await?;
    let mut series = HashSet::new();
    let mut alone = 0;

    for (title, path, s) in rows {
        match s.or_else(|| super::series::guess(&title, &path).map(|(s, _)| s)) {
            Some(s) => _ = series.insert(s.to_lowercase()),
            None => alone += 1,
        }
    }

    Ok(series.len() + alone)
}

pub async fn recently_added(db: &SqlitePool, library: &str, limit: i64) -> sqlx::Result<Vec<BookRow>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM books WHERE library = ? ORDER BY added_at DESC, id DESC LIMIT ?"
    )))
    .bind(library)
    .bind(limit)
    .fetch_all(db)
    .await
}

/// Books someone is part of the way through, the latest first.
pub async fn reading_now(
    db: &SqlitePool,
    user_id: i64,
    libraries: &[String],
    limit: i64,
) -> sqlx::Result<Vec<BookRow>> {
    if libraries.is_empty() {
        return Ok(Vec::new());
    }
    let columns = COLUMNS.split(", ").map(|c| format!("b.{}", c.trim())).collect::<Vec<_>>().join(", ");
    let mut query = sqlx::QueryBuilder::new(format!(
        "SELECT {columns} FROM reading r JOIN books b ON b.path = r.book_path
         WHERE r.finished = 0 AND r.position > 0 AND r.user_id = "
    ));
    query.push_bind(user_id).push(" AND b.library IN (");
    let mut names = query.separated(", ");
    for library in libraries {
        names.push_bind(library);
    }
    query.push(") ORDER BY r.updated_at DESC, b.id DESC LIMIT ").push_bind(limit);
    query.build_query_as().fetch_all(db).await
}

pub async fn reading(db: &SqlitePool, user_id: i64, paths: &[&str]) -> sqlx::Result<HashMap<String, Reading>> {
    let mut out = HashMap::new();

    for chunk in paths.chunks(500) {
        let marks = vec!["?"; chunk.len()].join(", ");
        let sql = format!(
            "SELECT book_path, position, length, finished, updated_at FROM reading WHERE user_id = ? AND cleared = 0 AND book_path IN ({marks})"
        );
        let mut q = sqlx::query_as::<_, (String, i64, i64, bool, i64)>(sqlx::AssertSqlSafe(sql)).bind(user_id);

        for p in chunk {
            q = q.bind(*p);
        }

        for (path, position, length, finished, updated_at) in q.fetch_all(db).await? {
            out.insert(path, Reading { position, length, finished, updated_at });
        }
    }

    Ok(out)
}

pub async fn save_reading(
    db: &SqlitePool,
    user_id: i64,
    book: &BookRow,
    position: i64,
    finished: Option<bool>,
    at: Option<i64>,
) -> sqlx::Result<()> {
    let position = position.clamp(0, book.length);
    let cleared = finished == Some(false);
    let finished = finished.unwrap_or(book.length > 0 && position >= book.length);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
    let observed = at.unwrap_or(now).clamp(0, now);

    sqlx::query(
        "INSERT INTO reading (user_id, book_path, position, length, finished, updated_at, observed_ms, cleared)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(user_id, book_path) DO UPDATE SET
            position = excluded.position, length = excluded.length, finished = excluded.finished,
            updated_at = excluded.updated_at, observed_ms = excluded.observed_ms, cleared = excluded.cleared
         WHERE excluded.observed_ms >= reading.observed_ms",
    )
    .bind(user_id)
    .bind(&book.path)
    .bind(position)
    .bind(book.length)
    .bind(finished)
    .bind(observed / 1000)
    .bind(observed)
    .bind(cleared)
    .execute(db)
    .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Reading;

    #[tokio::test]
    async fn reading_follows_observation_time_even_when_moving_backwards() {
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, handle, username, password_hash, created_at) VALUES (1, 'reader', 'Reader', '', 0)",
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO books (id, library, path, size, mtime, format, title, sort_title, length, added_at)
                     VALUES (1, 'Books', 'a', 0, 0, 'epub', 'A', 'A', 100, 0)",
        )
        .execute(&db)
        .await
        .unwrap();
        let book = super::book(&db, 1).await.unwrap().unwrap();

        super::save_reading(&db, 1, &book, 100, None, Some(1234)).await.unwrap();
        super::save_reading(&db, 1, &book, 10, None, Some(1233)).await.unwrap();
        let saved = super::reading(&db, 1, &["a"]).await.unwrap();
        assert!(saved["a"].finished);
        assert_eq!(saved["a"].position, 100);
        assert_eq!(saved["a"].updated_at, 1);

        super::save_reading(&db, 1, &book, 5, None, Some(1235)).await.unwrap();
        let saved = super::reading(&db, 1, &["a"]).await.unwrap();
        assert!(!saved["a"].finished);
        assert_eq!(saved["a"].position, 5);

        super::save_reading(&db, 1, &book, 0, Some(false), None).await.unwrap();
        super::save_reading(&db, 1, &book, 25, None, Some(1236)).await.unwrap();
        assert!(super::reading(&db, 1, &["a"]).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn filters_hidden_books_before_limiting() {
        let (db, _) = crate::secrets::tests::setup().await;
        sqlx::query(
            "INSERT INTO users (id, handle, username, password_hash, created_at) VALUES (1, 'reader', 'reader', '', 0)",
        )
        .execute(&db)
        .await
        .unwrap();
        for (at, library) in [(1, "visible"), (2, "hidden"), (3, "hidden")] {
            let path = format!("{at}.epub");
            sqlx::query(
                "INSERT INTO books (library, path, size, mtime, format, title, sort_title, length, added_at)
                VALUES (?, ?, 1, 1, 'epub', 'Book', 'book', 10, 0)",
            )
            .bind(library)
            .bind(&path)
            .execute(&db)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO reading (user_id, book_path, position, length, updated_at) VALUES (1, ?, 1, 10, ?)",
            )
            .bind(path)
            .bind(at)
            .execute(&db)
            .await
            .unwrap();
        }
        let books = super::reading_now(&db, 1, &["visible".into()], 1).await.unwrap();
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].path, "1.epub");
        assert!(super::reading_now(&db, 1, &[], 1).await.unwrap().is_empty());
    }
}
