// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;

use async_graphql::{Context, Enum, Object, SimpleObject};
use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use super::clips::Clip;
use super::music::CoverQuery;
use super::schema::Ctx;
use crate::auth::User;
use crate::books::catalog::{self, BookRow, Reading};
use crate::books::{self, online};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tint::Source;

#[derive(Enum, Clone, Copy, PartialEq, Eq)]
pub enum BookFormat {
    Epub,
    #[graphql(name = "FB2")]
    Fb2,
    Txt,
}

#[derive(SimpleObject)]
pub struct ReadingState {
    /// Characters in, of the book's `length`.
    position: i64,
    /// From 0 to 1.
    progress: f64,
    finished: bool,
    updated_at: i64,
}

impl ReadingState {
    fn of(r: Reading, length: i64) -> Self {
        Self { position: r.position_in(length), progress: r.progress(), finished: r.finished, updated_at: r.updated_at }
    }
}

pub struct BookView {
    b: BookRow,
    reading: Option<Reading>,
}

fn reader_revision(book: &BookRow) -> String {
    format!("{}-{}", book.mtime, book.size)
}

fn reader_files(book: &BookRow) -> String {
    format!("/api/books/{}/revisions/{}/files/", book.id, reader_revision(book))
}

#[Object(name = "Book")]
impl BookView {
    async fn id(&self) -> i64 {
        self.b.id
    }

    async fn library(&self) -> &str {
        &self.b.library
    }

    async fn title(&self) -> &str {
        &self.b.title
    }

    async fn sort_title(&self) -> &str {
        &self.b.sort_title
    }

    async fn authors(&self) -> Vec<String> {
        self.b.authors()
    }

    /// What the file says, or else what its title (or file name) does.
    async fn series(&self) -> Option<String> {
        self.b.series().0
    }

    async fn series_index(&self) -> Option<f64> {
        self.b.series().1
    }

    /// The book's own, or else what was found online.
    async fn description(&self) -> Option<&str> {
        self.b.description.as_deref().or(self.b.overview.as_deref())
    }

    async fn publisher(&self) -> Option<&str> {
        self.b.publisher.as_deref()
    }

    /// A date, or just a year.
    async fn published(&self) -> Option<&str> {
        self.b.published.as_deref().or(self.b.online_date.as_deref())
    }

    async fn year(&self) -> Option<i64> {
        let date = self.b.published.as_deref().or(self.b.online_date.as_deref())?;
        date.get(..4)?.parse().ok()
    }

    async fn language(&self) -> Option<&str> {
        self.b.language.as_deref()
    }

    async fn isbn(&self) -> Option<&str> {
        self.b.isbn.as_deref()
    }

    async fn genres(&self) -> Vec<String> {
        self.b.genres()
    }

    async fn format(&self) -> BookFormat {
        match self.b.format.as_str() {
            "fb2" => BookFormat::Fb2,
            "txt" => BookFormat::Txt,
            _ => BookFormat::Epub,
        }
    }

    /// Characters of text, which reading positions count in.
    async fn length(&self) -> i64 {
        self.b.length
    }

    async fn chapter_count(&self) -> i64 {
        self.b.chapters
    }

    /// Pages in print, when that was found online.
    async fn pages(&self) -> Option<i64> {
        self.b.pages
    }

    /// Out of 10.
    async fn rating(&self) -> Option<f64> {
        self.b.rating
    }

    async fn size(&self) -> i64 {
        self.b.size
    }

    async fn added_at(&self) -> i64 {
        self.b.added_at
    }

    /// Where what the book doesn't say came from: `apple-books` or `open-library`.
    async fn provider(&self) -> Option<&str> {
        self.b.provider.as_deref()
    }

    /// The page about it where its details came from.
    async fn provider_url(&self) -> Option<String> {
        let id = self.b.provider_id.as_deref()?;

        match self.b.provider.as_deref()? {
            "apple-books" => Some(format!("https://books.apple.com/book/id{id}")),
            "open-library" => Some(format!("https://openlibrary.org/works/{id}")),
            _ => None,
        }
    }

    /// Whether it's been looked up online yet.
    async fn fetched(&self) -> bool {
        self.b.fetched_at.is_some()
    }

    async fn cover(&self) -> Option<String> {
        self.b.has_cover().then(|| format!("/api/books/{}/cover?v={}", self.b.id, self.b.mtime))
    }

    /// The most vivid colour of the cover as "r g b", empty until it's been worked out.
    async fn cover_tint(&self, ctx: &Context<'_>) -> Option<String> {
        let state = ctx.state();
        let source = cover_source(state, &self.b).await?;
        state.tints.get(state, source).await
    }

    /// The text, as the readers show it: JSON, as `packages/shared/src/books.ts` describes it.
    async fn content(&self) -> String {
        format!("/api/books/{}/content?v={}", self.b.id, reader_revision(&self.b))
    }

    /// Where the pictures in `content` are, each at this followed by its `src`.
    async fn files(&self) -> String {
        reader_files(&self.b)
    }

    /// The file as it is.
    async fn file(&self) -> String {
        format!("/api/books/{}/file", self.b.id)
    }

    async fn reading(&self) -> Option<ReadingState> {
        self.reading.map(|r| ReadingState::of(r, self.b.length))
    }

    /// Your quotes from it and the ones sent to you, in the order they're in the book.
    async fn quotes(&self, ctx: &Context<'_>) -> ApiResult<Vec<Clip>> {
        super::clips::quotes_of(ctx.state(), ctx.user()?, &self.b).await
    }
}

async fn views(state: &AppState, user: &User, books: Vec<BookRow>) -> ApiResult<Vec<BookView>> {
    let paths: Vec<&str> = books.iter().map(|b| b.path.as_str()).collect();
    let mut reading = catalog::reading(&state.db, user.id, &paths).await?;

    Ok(books.into_iter().map(|b| BookView { reading: reading.remove(&b.path), b }).collect())
}

pub(super) fn sees(state: &AppState, user: &User, library: &str) -> bool {
    user.permissions.can_see(library) && state.config.current().library(library).is_some_and(|l| l.is_books())
}

async fn visible(state: &AppState, user: &User, id: i64) -> ApiResult<BookRow> {
    catalog::book(&state.db, id)
        .await?
        .filter(|b| sees(state, user, &b.library))
        .ok_or_else(|| ApiError::not_found("book"))
}

pub(super) async fn view(state: &AppState, user: &User, b: BookRow) -> ApiResult<BookView> {
    Ok(views(state, user, vec![b]).await?.pop().expect("one book in, one out"))
}

#[derive(Default)]
pub struct BookQuery;

#[Object]
impl BookQuery {
    /// A book library's books, a series' volumes together.
    async fn books(&self, ctx: &Context<'_>, library: String) -> ApiResult<Vec<BookView>> {
        let state = ctx.state();
        let user = ctx.user()?;

        if !sees(state, user, &library) {
            return Err(ApiError::not_found("library"));
        }

        views(state, user, catalog::books(&state.db, &library).await?).await
    }

    async fn book(&self, ctx: &Context<'_>, id: i64) -> ApiResult<Option<BookView>> {
        let state = ctx.state();
        let user = ctx.user()?;

        match catalog::book(&state.db, id).await?.filter(|b| sees(state, user, &b.library)) {
            Some(b) => Ok(Some(view(state, user, b).await?)),
            None => Ok(None),
        }
    }

    /// Books part read, the latest first.
    async fn reading_now(&self, ctx: &Context<'_>, #[graphql(default = 16)] limit: i64) -> ApiResult<Vec<BookView>> {
        let state = ctx.state();
        let user = ctx.user()?;
        let books = catalog::reading_now(&state.db, user.id, limit.clamp(1, 100) * 2).await?;
        let mut out = views(state, user, books.into_iter().filter(|b| sees(state, user, &b.library)).collect()).await?;
        out.truncate(limit.clamp(1, 100) as usize);
        Ok(out)
    }

    /// The books added last to each book library.
    async fn new_books(&self, ctx: &Context<'_>, #[graphql(default = 24)] limit: i64) -> ApiResult<Vec<BookShelf>> {
        let state = ctx.state();
        let user = ctx.user()?;
        let mut out = Vec::new();

        for library in books::libraries(state, user) {
            let rows = catalog::recently_added(&state.db, &library, limit.clamp(1, 100)).await?;

            if !rows.is_empty() {
                out.push(BookShelf { books: views(state, user, rows).await?, library });
            }
        }

        Ok(out)
    }
}

#[derive(SimpleObject)]
pub struct BookShelf {
    library: String,
    books: Vec<BookView>,
}

#[derive(Default)]
pub struct BookMutation;

#[Object]
impl BookMutation {
    /// Where someone is in a book, in characters of its `length`; reaching the end finishes it.
    async fn save_reading(&self, ctx: &Context<'_>, id: i64, position: i64) -> ApiResult<BookView> {
        let state = ctx.state();
        let user = ctx.user()?;
        let b = visible(state, user, id).await?;
        let r = catalog::save_reading(&state.db, user.id, &b, position, None).await?;
        Ok(BookView { b, reading: Some(r) })
    }

    /// Marks a book read, or not started (which forgets where it was left).
    async fn set_book_finished(&self, ctx: &Context<'_>, id: i64, finished: bool) -> ApiResult<BookView> {
        let state = ctx.state();
        let user = ctx.user()?;
        let b = visible(state, user, id).await?;

        if finished {
            let r = catalog::save_reading(&state.db, user.id, &b, b.length, Some(true)).await?;
            return Ok(BookView { b, reading: Some(r) });
        }

        catalog::forget_reading(&state.db, user.id, &b.path).await?;
        Ok(BookView { b, reading: None })
    }

    /// Looks the book up online again.
    async fn refresh_book(&self, ctx: &Context<'_>, id: i64) -> ApiResult<BookView> {
        let state = ctx.state();
        let user = ctx.allowed(|p| p.edit_metadata)?;
        let b = visible(state, user, id).await?;

        sqlx::query("UPDATE books SET fetched_at = NULL WHERE id = ?").bind(b.id).execute(&state.db).await?;
        online::wake(state);
        view(state, user, b).await
    }
}

/// Where a book's cover comes from: the picture in it, written out once, or the one found online.
async fn cover_source(state: &AppState, b: &BookRow) -> Option<Source> {
    if b.embedded_cover
        && let Some(file) = embedded_cover(state, b).await
    {
        return Some(Source::File(file));
    }

    b.online_cover.clone().map(Source::Remote)
}

async fn embedded_cover(state: &AppState, b: &BookRow) -> Option<PathBuf> {
    let dir = state.paths.cache_dir().join("covers");
    let key = hex::encode(&Sha256::digest(format!("book\0{}\0{}", b.path, b.mtime))[..12]);

    for ext in ["jpg", "png", "webp", "gif"] {
        let f = dir.join(format!("{key}.{ext}"));

        if f.exists() {
            return Some(f);
        }
    }

    let path = PathBuf::from(&b.path);
    let (mime, data) = tokio::task::spawn_blocking(move || books::cover(&path)).await.ok()??;

    let ext = match mime.as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "jpg",
    };

    let file = dir.join(format!("{key}.{ext}"));
    tokio::fs::create_dir_all(&dir).await.ok()?;
    let tmp = file.with_extension("part");
    tokio::fs::write(&tmp, data).await.ok()?;
    tokio::fs::rename(&tmp, &file).await.ok()?;
    Some(file)
}

/// The cover as a file here, fetching the one found online if it hasn't been yet.
pub(super) async fn cover_file(state: &AppState, b: &BookRow) -> Option<PathBuf> {
    match cover_source(state, b).await? {
        Source::File(f) => Some(f),
        Source::Remote(url) => {
            let dir = state.paths.cache_dir().join("images");
            super::image_cache::remote(&state.http, &dir, &url).await.ok()
        },
        _ => None,
    }
}

pub async fn cover(
    State(state): State<Arc<AppState>>,
    user: User,
    Path(id): Path<i64>,
    Query(q): Query<CoverQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let b = visible(&state, &user, id).await?;
    let file = cover_file(&state, &b).await;
    super::music::image(&state, file, q.size, &headers).await
}

pub async fn content(
    State(state): State<Arc<AppState>>,
    user: User,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let b = visible(&state, &user, id).await?;
    let etag = format!("\"{}-{}\"", b.id, reader_revision(&b));

    if super::etag_matches(&headers, &etag) {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }

    let book = state.books.get(FsPath::new(&b.path), (b.mtime, b.size)).await.map_err(|e| {
        tracing::warn!("reading {}: {e:#}", b.path);
        ApiError::not_found("book")
    })?;

    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("application/json")),
            (header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache")),
            (header::ETAG, HeaderValue::from_str(&etag).map_err(|e| anyhow::anyhow!("{e}"))?),
        ],
        book.json(),
    )
        .into_response())
}

pub async fn resource(
    State(state): State<Arc<AppState>>,
    user: User,
    Path((id, name)): Path<(i64, String)>,
) -> ApiResult<Response> {
    let b = visible(&state, &user, id).await?;
    resource_response(&state.books, &b, None, name).await
}

pub async fn versioned_resource(
    State(state): State<Arc<AppState>>,
    user: User,
    Path((id, revision, name)): Path<(i64, String, String)>,
) -> ApiResult<Response> {
    let b = visible(&state, &user, id).await?;
    resource_response(&state.books, &b, Some(&revision), name).await
}

async fn resource_response(
    books: &books::Books,
    b: &BookRow,
    revision: Option<&str>,
    name: String,
) -> ApiResult<Response> {
    let cache = match revision {
        Some(revision) if revision == reader_revision(b) => "private, max-age=86400",
        Some(_) => return Err(ApiError::not_found("file")),
        None => "private, no-cache",
    };

    let book = books.get(FsPath::new(&b.path), (b.mtime, b.size)).await.map_err(|_| ApiError::not_found("book"))?;
    let path = PathBuf::from(&b.path);
    let found =
        tokio::task::spawn_blocking(move || book.resource(&path, &name)).await.map_err(|e| anyhow::anyhow!("{e}"))?;
    let (mime, data) = found.ok_or_else(|| ApiError::not_found("file"))?;

    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, cache.into()),
            (header::CONTENT_SECURITY_POLICY, super::SANDBOX.into()),
        ],
        data,
    )
        .into_response())
}

pub async fn file(
    State(state): State<Arc<AppState>>,
    user: User,
    Path(id): Path<i64>,
    req: Request,
) -> ApiResult<Response> {
    let b = visible(&state, &user, id).await?;
    let Ok(res) = ServeFile::new(&b.path).oneshot(req).await;

    if res.status() == StatusCode::NOT_FOUND {
        return Err(ApiError::not_found("file"));
    }

    let name = FsPath::new(&b.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut res = res.map(Body::new);
    let encoded: String = name
        .bytes()
        .map(|c| {
            if c.is_ascii_alphanumeric() || b"-._~".contains(&c) {
                (c as char).to_string()
            } else {
                format!("%{c:02X}")
            }
        })
        .collect();
    let disposition = format!("attachment; filename*=UTF-8''{encoded}");

    if let Ok(v) = HeaderValue::from_str(&disposition) {
        res.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }

    Ok(res)
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Write;

    use axum::body::to_bytes;
    use sqlx::SqlitePool;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn illustrated_epub(path: &FsPath, image: &[u8]) -> i64 {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        for (name, data) in [
            ("META-INF/container.xml", b"<container><rootfile full-path='book.opf'/></container>".as_slice()),
            ("book.opf", b"<package><manifest><item id='c' href='chapter.xhtml'/></manifest><spine><itemref idref='c'/></spine></package>"),
            ("chapter.xhtml", b"<html><body><p>Chapter</p><img src='art.svg'/></body></html>"),
            ("art.svg", image),
        ] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().metadata().unwrap().len() as i64
    }

    #[tokio::test]
    async fn uses_a_fresh_resource_url_when_an_epub_is_replaced() {
        let path = std::env::temp_dir().join(format!("cobia-illustrated-{}.epub", uuid::Uuid::new_v4()));
        let old_image = b"<svg><title>Old</title></svg>";
        let new_image = b"<svg><title>Replacement</title></svg>";
        let old_size = illustrated_epub(&path, old_image);
        let db = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(include_str!("../../migrations/0014_books.sql")).execute(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO books (id, library, path, size, mtime, format, title, sort_title, length, added_at)
             VALUES (1, 'books', ?, ?, 1, 'epub', 'Book', 'book', 10, 1)",
        )
        .bind(path.to_str().unwrap())
        .bind(old_size)
        .execute(&db)
        .await
        .unwrap();
        let books = books::Books::default();
        let before = catalog::book(&db, 1).await.unwrap().unwrap();
        let old_revision = reader_revision(&before);
        let old = resource_response(&books, &before, Some(&old_revision), "art.svg".into()).await.unwrap();
        assert_eq!(old.headers()[header::CACHE_CONTROL], "private, max-age=86400");
        assert_eq!(to_bytes(old.into_body(), 1024).await.unwrap().as_ref(), old_image);

        let new_size = illustrated_epub(&path, new_image);
        assert_ne!(old_size, new_size);
        sqlx::query("UPDATE books SET size = ? WHERE id = 1").bind(new_size).execute(&db).await.unwrap();
        let after = catalog::book(&db, 1).await.unwrap().unwrap();
        assert_ne!(reader_files(&before), reader_files(&after));
        assert!(resource_response(&books, &after, Some(&old_revision), "art.svg".into()).await.is_err());
        let new = resource_response(&books, &after, Some(&reader_revision(&after)), "art.svg".into()).await.unwrap();
        let legacy = resource_response(&books, &after, None, "art.svg".into()).await.unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(to_bytes(new.into_body(), 1024).await.unwrap().as_ref(), new_image);
        assert_eq!(legacy.headers()[header::CACHE_CONTROL], "private, no-cache");
    }
}
