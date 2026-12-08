// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::Path as FsPath;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::auth::User;
use crate::error::{ApiError, ApiResult};
use crate::library::{BACKDROP_NAMES, POSTER_NAMES, image_type, local_art, local_still, served_type};
use crate::state::AppState;
use crate::tint::Source;

const CACHE: &str = "private, max-age=604800, immutable";

#[derive(Deserialize, Default)]
pub(super) struct SizeQuery {
    pub size: Option<u32>,
}

async fn serve_file(state: &AppState, path: &FsPath, size: Option<u32>, headers: &HeaderMap) -> ApiResult<Response> {
    file_image(state, path, size, headers, CACHE, "image").await
}

/// A picture on disk, `size` pixels wide if asked, answering `If-None-Match` from the file it
/// serves.
pub(super) async fn file_image(
    state: &AppState,
    path: &FsPath,
    size: Option<u32>,
    headers: &HeaderMap,
    cache: &'static str,
    what: &'static str,
) -> ApiResult<Response> {
    let file = crate::music::art::scaled(state, path.to_path_buf(), size).await;
    let meta = tokio::fs::metadata(&file).await.map_err(|_| ApiError::not_found(what))?;
    let etag = super::file_etag(&meta);

    if super::etag_matches(headers, &etag) {
        return Ok(
            (StatusCode::NOT_MODIFIED, [(header::ETAG, etag), (header::CACHE_CONTROL, cache.into())]).into_response()
        );
    }

    let data = tokio::fs::read(&file).await.map_err(|_| ApiError::not_found(what))?;
    let mime = served_type(&file, &data);

    Ok(([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache.into()), (header::ETAG, etag)], data)
        .into_response())
}

async fn serve_upload(state: &AppState, data: Vec<u8>, size: Option<u32>, headers: &HeaderMap) -> ApiResult<Response> {
    let mime = image_type(&data).map_err(ApiError::bad_request)?;
    let hash = hex::encode(&Sha256::digest(&data)[..12]);

    if size.is_some() && mime != "image/gif" {
        let ext = match mime {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        let dir = state.paths.cache_dir().join("uploads");
        let cached = dir.join(format!("{hash}.{ext}"));

        if !cached.exists() {
            let _ = tokio::fs::create_dir_all(&dir).await;
            let tmp = cached.with_extension(format!("{}.part", uuid::Uuid::new_v4()));

            if tokio::fs::write(&tmp, &data).await.is_err() || tokio::fs::rename(&tmp, &cached).await.is_err() {
                let _ = tokio::fs::remove_file(&tmp).await;
            }
        }

        if cached.exists() {
            return serve_file(state, &cached, size, headers).await;
        }
    }

    let etag = format!("\"{}\"", &hash[..16]);

    if super::etag_matches(headers, &etag) {
        return Ok(
            (StatusCode::NOT_MODIFIED, [(header::ETAG, etag), (header::CACHE_CONTROL, CACHE.into())]).into_response()
        );
    }

    Ok(([(header::CONTENT_TYPE, mime.into()), (header::CACHE_CONTROL, CACHE.into()), (header::ETAG, etag)], data)
        .into_response())
}

async fn serve_remote(state: &AppState, url: &str, size: Option<u32>, headers: &HeaderMap) -> ApiResult<Response> {
    let dir = state.paths.cache_dir().join("images");

    let file = super::image_cache::remote(&state.http, &dir, url).await.map_err(|e| {
        tracing::debug!("image {url}: {e:#}");
        if e.is::<reqwest::Error>() { ApiError::not_found("image") } else { ApiError::from(e) }
    })?;

    serve_file(state, &file, size, headers).await
}

/// Where `item_art` gets the picture from, without fetching it.
pub(super) fn item_source(
    id: i64,
    path: &str,
    kind: &'static str,
    remote: Option<&str>,
    custom: bool,
    version: i64,
) -> Option<Source> {
    let names = if kind == "poster" { POSTER_NAMES } else { BACKDROP_NAMES };

    if custom {
        return Some(Source::Upload { id, kind, version });
    }

    if let Some(local) = local_art(FsPath::new(path), names) {
        return Some(Source::File(local));
    }

    remote.map(|url| Source::Remote(url.into()))
}

pub async fn item(
    State(state): State<Arc<AppState>>,
    user: User,
    Path((id, kind)): Path<(i64, String)>,
    Query(q): Query<SizeQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let library: String = sqlx::query_scalar("SELECT library FROM items WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("image"))?;

    user.can_access(&state, &library).await?;
    item_art(&state, id, &kind, q.size, &headers).await
}

pub(super) async fn item_art(
    state: &AppState,
    id: i64,
    kind: &str,
    size: Option<u32>,
    headers: &HeaderMap,
) -> ApiResult<Response> {
    let (path, poster, backdrop, custom_poster, custom_backdrop): (
        String,
        Option<String>,
        Option<String>,
        Option<Vec<u8>>,
        Option<Vec<u8>>,
    ) = sqlx::query_as("SELECT path, poster, backdrop, poster_override, backdrop_override FROM items WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("image"))?;

    let (names, remote, custom) = match kind {
        "poster" => (POSTER_NAMES, poster, custom_poster),
        "backdrop" => (BACKDROP_NAMES, backdrop, custom_backdrop),
        _ => return Err(ApiError::not_found("image")),
    };

    if let Some(data) = custom {
        return serve_upload(state, data, size, headers).await;
    }

    if let Some(local) = local_art(FsPath::new(&path), names) {
        return serve_file(state, &local, size, headers).await;
    }

    serve_remote(state, &remote.ok_or_else(|| ApiError::not_found("image"))?, size, headers).await
}

pub async fn season(
    State(state): State<Arc<AppState>>,
    user: User,
    Path((id, number)): Path<(i64, i64)>,
    Query(q): Query<SizeQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let (library, poster): (String, Option<String>) = sqlx::query_as(
        "SELECT i.library, s.poster FROM seasons s JOIN items i ON i.id = s.item_id WHERE s.item_id = ? AND s.number = ?",
    )
    .bind(id)
    .bind(number)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::not_found("image"))?;

    user.can_access(&state, &library).await?;
    serve_remote(&state, &poster.ok_or_else(|| ApiError::not_found("image"))?, q.size, &headers).await
}

pub async fn still(
    State(state): State<Arc<AppState>>,
    user: User,
    Path(id): Path<i64>,
    Query(q): Query<SizeQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let library: String =
        sqlx::query_scalar("SELECT i.library FROM media m JOIN items i ON i.id = m.item_id WHERE m.id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| ApiError::not_found("image"))?;

    user.can_access(&state, &library).await?;
    episode_still(&state, id, q.size, &headers).await
}

pub(super) async fn episode_still(
    state: &AppState,
    id: i64,
    size: Option<u32>,
    headers: &HeaderMap,
) -> ApiResult<Response> {
    let (path, still, custom): (String, Option<String>, Option<Vec<u8>>) =
        sqlx::query_as("SELECT path, still, still_override FROM media WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| ApiError::not_found("image"))?;

    if let Some(data) = custom {
        return serve_upload(state, data, size, headers).await;
    }

    if let Some(local) = local_still(FsPath::new(&path)) {
        return serve_file(state, &local, size, headers).await;
    }

    if let Some(url) = still
        && let Ok(res) = serve_remote(state, &url, size, headers).await
    {
        return Ok(res);
    }

    let thumb = state.media.thumbnail(FsPath::new(&path)).await.map_err(|e| {
        tracing::debug!("thumbnail for {path}: {e:#}");
        ApiError::not_found("image")
    })?;

    serve_file(state, &thumb, size, headers).await
}
