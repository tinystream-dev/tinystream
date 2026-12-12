// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::{Path, PathBuf};

use sqlx::{SqliteConnection, SqlitePool};

use super::files::{self, Counts, Files, Found, Stored};
use crate::books::{Book, Format};
use crate::state::AppState;

fn json(v: &[String]) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

struct Books;

impl Files for Books {
    type Read = anyhow::Result<Book>;

    const DELETE: &'static str = "DELETE FROM books WHERE id IN (SELECT value FROM json_each(?))";
    const KNOWN: &'static str = "SELECT id, path, size, mtime FROM books WHERE library = ?";
    const ROWS: &'static str = "books";
    const UNSKIP: &'static str = "DELETE FROM skipped WHERE library = ? AND path NOT IN (SELECT path FROM books)";
    const WHAT: &'static str = "books";

    fn wanted(path: &Path) -> bool {
        Format::of(path).is_some()
    }

    fn read(path: &Path) -> Self::Read {
        Book::read(path)
    }

    async fn store(
        tx: &mut SqliteConnection,
        name: &str,
        f: &Found,
        book: &Self::Read,
        ts: i64,
    ) -> anyhow::Result<Stored> {
        let book = match book {
            Ok(b) if b.document.length > 0 => b,
            Ok(_) => return Ok(Stored::Skipped("there's no text in it".into())),
            Err(e) => return Ok(Stored::Skipped(format!("can't read it: {e:#}"))),
        };

        let m = &book.meta;
        let sort_title =
            m.sort_title.as_deref().map(str::to_lowercase).unwrap_or_else(|| super::parse::sort_title(&m.title));

        let inserted: bool = sqlx::query_scalar(
            "INSERT INTO books (library, path, size, mtime, format, title, sort_title, authors, series, series_index,
                description, publisher, published, language, isbn, genres, length, chapters, embedded_cover, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
             ON CONFLICT(path) DO UPDATE SET
                library = excluded.library, size = excluded.size, mtime = excluded.mtime, format = excluded.format,
                fetched_at = CASE WHEN books.title = excluded.title AND books.authors = excluded.authors
                    AND IFNULL(books.isbn, '') = IFNULL(excluded.isbn, '') THEN books.fetched_at ELSE NULL END,
                title = excluded.title, sort_title = excluded.sort_title, authors = excluded.authors,
                series = excluded.series, series_index = excluded.series_index, description = excluded.description,
                publisher = excluded.publisher, published = excluded.published, language = excluded.language,
                isbn = excluded.isbn, genres = excluded.genres, length = excluded.length, chapters = excluded.chapters,
                embedded_cover = excluded.embedded_cover
             RETURNING added_at = ?20",
        )
        .bind(name)
        .bind(f.path.to_string_lossy().to_string())
        .bind(f.size)
        .bind(f.mtime)
        .bind(book.format.as_str())
        .bind(m.title.trim())
        .bind(sort_title)
        .bind(json(&m.authors))
        .bind(&m.series)
        .bind(m.series_index)
        .bind(&m.description)
        .bind(&m.publisher)
        .bind(&m.published)
        .bind(&m.language)
        .bind(&m.isbn)
        .bind(json(&m.genres))
        .bind(book.document.length as i64)
        .bind(book.document.chapters.len() as i64)
        .bind(m.cover.is_some())
        .bind(ts)
        .fetch_one(&mut *tx)
        .await?;

        Ok(if inserted { Stored::New } else { Stored::Updated })
    }

    async fn count(db: &SqlitePool, library: &str) -> anyhow::Result<Counts> {
        let books: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM books WHERE library = ?").bind(library).fetch_one(db).await?;
        Ok(Counts { items: books as usize, media: books as usize, described: format!("{books} books") })
    }

    fn wake(state: &AppState) {
        crate::books::online::wake(state);
    }
}

pub async fn scan(state: &AppState, name: &str, root: &Path, download_dirs: Vec<PathBuf>) -> anyhow::Result<()> {
    files::scan::<Books>(state, name, root, download_dirs).await
}
