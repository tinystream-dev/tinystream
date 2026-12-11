// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pictures from the server: kept in memory for the session and on disk between runs. One on
//! disk is shown at once and fetched again behind it, so a changed picture still turns up; one
//! that hasn't changed is left alone.

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::time::Instant;

use iced_widget::image::Handle;
use reqwest::StatusCode;
use reqwest::header::{ETAG, IF_NONE_MATCH};

use crate::api::Api;

/// The largest picture fetched, so a broken server can't fill memory.
const LIMIT: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum Picture {
    Loading,
    /// When it arrived from the network, for developing it in; `None` if it came from disk.
    Ready(Handle, Option<Instant>),
    Missing,
}

#[derive(Default)]
pub struct Images {
    pictures: HashMap<String, Picture>,
    touched: HashMap<String, Instant>,
}

impl Images {
    pub fn get(&self, path: &str) -> Option<&Handle> {
        match self.pictures.get(path) {
            Some(Picture::Ready(handle, _)) => Some(handle),
            _ => None,
        }
    }

    pub fn picture(&self, path: &str) -> Option<&Picture> {
        self.pictures.get(path)
    }

    /// Whether `path` still has to be asked for; marks it as on its way.
    pub fn want(&mut self, path: &str) -> bool {
        self.touched.insert(path.to_owned(), Instant::now());
        if self.pictures.contains_key(path) {
            return false;
        }
        self.pictures.insert(path.to_owned(), Picture::Loading);
        true
    }

    pub fn arrived(&mut self, path: String, handle: Option<Handle>, fresh: bool) {
        self.touched.entry(path.clone()).or_insert_with(Instant::now);
        if !fresh && matches!(self.pictures.get(&path), Some(Picture::Ready(_, Some(_)))) {
            return;
        }
        let picture = match handle {
            Some(handle) => Picture::Ready(handle, fresh.then(Instant::now)),
            None if matches!(self.pictures.get(&path), Some(Picture::Ready(..))) => return,
            None => Picture::Missing,
        };
        self.pictures.insert(path, picture);
    }

    /// Bounds decoded artwork while retaining queued requests and cheap missing-image entries.
    pub fn limit_ready(&mut self, limit: usize) {
        let mut ready = self
            .pictures
            .iter()
            .filter(|(_, p)| matches!(p, Picture::Ready(..)))
            .map(|(path, _)| (path.clone(), self.touched.get(path).copied()))
            .collect::<Vec<_>>();
        let remove = ready.len().saturating_sub(limit);
        ready.sort_by_key(|(_, at)| *at);
        for (path, _) in ready.into_iter().take(remove) {
            self.pictures.remove(&path);
            self.touched.remove(&path);
        }
    }

    /// Forgets everything, for another server or when pictures may have changed.
    pub fn clear(&mut self) {
        self.pictures.clear();
        self.touched.clear();
    }
}

/// Where a picture from `api`'s server is kept on disk.
fn file(api: &Api, path: &str) -> Option<PathBuf> {
    let mut hasher = DefaultHasher::new();
    (api.origin.as_str(), path).hash(&mut hasher);
    Some(crate::paths::cache_dir()?.join("images").join(format!("{:016x}", hasher.finish())))
}

/// Where the system's media controls can show `path` from without the session's token: the copy
/// on disk once there is one, or the address itself when it isn't on this server.
pub fn shared_url(api: &Api, path: &str) -> String {
    let kept = crate::offline::local(api, path)
        .filter(|kept| kept.exists())
        .or_else(|| file(api, path).filter(|cached| cached.exists()));
    if let Some(url) = kept.and_then(|kept| url::Url::from_file_path(kept).ok()) {
        return url.to_string();
    }
    api.origin
        .join(path)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.origin() != api.origin.origin())
        .map_or(String::new(), |url| url.to_string())
}

/// What's on disk for `path`, if anything: kept with a download, or from last time.
pub async fn cached(api: &Api, path: &str) -> Option<Vec<u8>> {
    if let Some(kept) = crate::offline::local(api, path)
        && let Ok(bytes) = tokio::fs::read(kept).await
    {
        return Some(bytes);
    }
    tokio::fs::read(file(api, path)?).await.ok()
}

/// Where a picture's ETag is kept on disk, next to the cached bytes.
fn etag_file(api: &Api, path: &str) -> Option<PathBuf> {
    Some(file(api, path)?.with_extension("etag"))
}

/// Ask the server for a display-sized copy of its own artwork when no `size` was requested yet.
fn sized_path(path: &str) -> Cow<'_, str> {
    if !path.starts_with("/api/") || path.contains("size=") {
        return Cow::Borrowed(path);
    }
    let size = if path.starts_with("/api/images/item/") && path.contains("/backdrop") {
        1280
    } else if path.starts_with("/api/images/")
        || path.starts_with("/api/music/") && path.contains("/cover")
        || path.starts_with("/api/books/") && path.contains("/cover")
    {
        480
    } else {
        return Cow::Borrowed(path);
    };
    let sep = if path.contains('?') { '&' } else { '?' };
    Cow::Owned(format!("{path}{sep}size={size}"))
}

/// A picture's bytes, unless there are more than a picture should have.
pub async fn body(mut response: reqwest::Response) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > LIMIT {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

/// `path` from the server, saved to disk for next time.
pub async fn fetch(api: &Api, path: &str) -> Option<Vec<u8>> {
    fetch_conditional(api, path, None).await
}

async fn fetch_conditional(api: &Api, path: &str, if_none_match: Option<&str>) -> Option<Vec<u8>> {
    let target = sized_path(path);
    let mut req = api.image(&target).ok()?;
    if let Some(etag) = if_none_match {
        req = req.header(IF_NONE_MATCH, etag);
    }
    let mut response = req.send().await.ok()?;
    if response.status() == StatusCode::NOT_MODIFIED {
        return None;
    }
    response = response.error_for_status().ok()?;
    let etag = response.headers().get(ETAG).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let bytes = body(response).await?;
    if let Some(file) = file(api, path) {
        if let Some(dir) = file.parent() {
            let _ = tokio::fs::create_dir_all(dir).await;
        }
        let sidecar = file.with_extension("etag");
        let _ = tokio::fs::remove_file(&sidecar).await;
        // Written beside it and moved into place, so the media controls never read half a picture.
        let part = file.with_extension("part");
        if tokio::fs::write(&part, &bytes).await.is_ok()
            && tokio::fs::rename(&part, &file).await.is_ok()
            && let Some(etag) = etag
        {
            let _ = tokio::fs::write(&sidecar, etag).await;
        }
    }
    Some(bytes)
}

/// `path` from the server, unless it's what's on disk already: the picture shown stays as it is.
/// An offline copy can be older than the ETag kept beside the ordinary cache, so it's compared
/// whole.
pub async fn changed(api: &Api, path: &str) -> Option<Vec<u8>> {
    let kept = match crate::offline::local(api, path) {
        Some(kept) => tokio::fs::read(kept).await.ok(),
        None => None,
    };
    let offline = kept.is_some();
    let shown = match kept {
        Some(bytes) => Some(bytes),
        None => cached(api, path).await,
    };
    let etag = match etag_file(api, path) {
        Some(f) if shown.is_some() && !offline => tokio::fs::read_to_string(f).await.ok(),
        _ => None,
    };
    fetch_conditional(api, path, etag.as_deref()).await.filter(|bytes| shown.as_ref() != Some(bytes))
}

/// How tall a poster or cover is kept: several times what the biggest one is shown at.
const TALL: u32 = 1024;

/// Decode away from the event loop, with a bound on decompressed memory as well as download size.
pub async fn decode(bytes: Vec<u8>) -> Option<Handle> {
    read(bytes, false).await
}

/// [`decode`] for artwork that's browsed: posters and covers (no wider than tall) are shrunk to
/// [`TALL`], since a big one takes long enough to reach the GPU to drop frames. Backdrops, shown
/// across the window, stay as they are.
pub async fn artwork(bytes: Vec<u8>) -> Option<Handle> {
    read(bytes, true).await
}

async fn read(bytes: Vec<u8>, shrink: bool) -> Option<Handle> {
    tokio::task::spawn_blocking(move || {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let mut rgba = reader.decode().ok()?.into_rgba8();
        if shrink && rgba.height() > TALL && rgba.width() <= rgba.height() {
            let width = (rgba.width() as u64 * TALL as u64 / rgba.height() as u64).max(1) as u32;
            rgba = image::imageops::thumbnail(&rgba, width, TALL);
        }
        Some(Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw()))
    })
    .await
    .ok()
    .flatten()
}

/// Four pictures in a square, two by two, each `cell` pixels wide: a playlist's mosaic as one
/// picture, so its corners round like any other.
pub async fn mosaic(pictures: [Handle; 4], cell: u32) -> Option<Handle> {
    tokio::task::spawn_blocking(move || {
        let mut square = image::RgbaImage::new(cell * 2, cell * 2);
        for (i, picture) in pictures.iter().enumerate() {
            let Handle::Rgba { width, height, pixels, .. } = picture else { return None };
            let source = image::RgbaImage::from_raw(*width, *height, pixels.to_vec())?;
            // Cropped to a square from the middle, like `object-cover`.
            let (width, height) = (*width, *height);
            let side = width.min(height);
            let cropped = image::imageops::crop_imm(&source, (width - side) / 2, (height - side) / 2, side, side);
            let scaled = image::imageops::resize(&*cropped, cell, cell, image::imageops::FilterType::Triangle);
            image::imageops::replace(&mut square, &scaled, (i as u32 % 2 * cell).into(), (i as u32 / 2 * cell).into());
        }
        Some(Handle::from_rgba(cell * 2, cell * 2, square.into_raw()))
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoded_image_limit_keeps_recently_requested_images_and_inflight_entries() {
        let mut images = Images::default();
        let handle = Handle::from_rgba(1, 1, vec![0, 0, 0, 255]);
        for path in ["old", "current", "new"] {
            images.want(path);
            images.arrived(path.into(), Some(handle.clone()), false);
        }
        images.want("current");
        images.want("loading");
        images.limit_ready(1);
        assert!(images.get("current").is_some());
        assert!(images.get("old").is_none());
        assert!(!images.want("loading"));
    }

    #[test]
    fn media_controls_never_get_an_address_that_needs_the_token() {
        let api = Api::new("http://localhost:9871/".parse().unwrap(), None).unwrap();
        assert_eq!(shared_url(&api, "/api/music/tracks/1/cover?never-cached"), "");
        assert_eq!(shared_url(&api, "https://image.tmdb.org/t/p/w500/a.jpg"), "https://image.tmdb.org/t/p/w500/a.jpg");
        assert_eq!(shared_url(&api, "file:///etc/passwd"), "");
    }

    #[test]
    fn disk_results_cannot_replace_a_fresher_picture() {
        let mut images = Images::default();
        let fresh = Handle::from_rgba(1, 1, vec![255, 0, 0, 255]);
        let old = Handle::from_rgba(1, 1, vec![0, 0, 255, 255]);
        images.arrived("avatar".into(), Some(fresh.clone()), true);
        images.arrived("avatar".into(), Some(old), false);
        images.arrived("avatar".into(), None, true);
        assert_eq!(images.get("avatar").unwrap().id(), fresh.id());
        images.clear();
        assert!(images.want("avatar"));
        assert!(!images.want("avatar"));
    }

    #[test]
    fn artwork_shrinks_tall_pictures_only() {
        let encode = |width, height| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::RgbaImage::new(width, height).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
            bytes.into_inner()
        };
        let size = |handle: Option<Handle>| match handle {
            Some(Handle::Rgba { width, height, .. }) => (width, height),
            _ => panic!("not decoded"),
        };
        assert_eq!(size(crate::test_support::run(artwork(encode(1400, 2000)))), (716, 1024));
        assert_eq!(size(crate::test_support::run(artwork(encode(2000, 1125)))), (2000, 1125));
        assert_eq!(size(crate::test_support::run(decode(encode(1400, 2000)))), (1400, 2000));
    }

    #[test]
    fn invalid_images_are_missing() {
        assert!(crate::test_support::run(decode(b"not an image".to_vec())).is_none());
    }

    #[test]
    fn server_artwork_requests_display_sizes() {
        assert_eq!(sized_path("/api/images/item/1/poster?v=1"), "/api/images/item/1/poster?v=1&size=480");
        assert_eq!(sized_path("/api/images/item/1/backdrop?v=1"), "/api/images/item/1/backdrop?v=1&size=1280");
        assert_eq!(sized_path("/api/music/albums/2/cover"), "/api/music/albums/2/cover?size=480");
        assert_eq!(sized_path("/api/music/albums/2/cover?size=200"), "/api/music/albums/2/cover?size=200");
        assert_eq!(sized_path("https://image.tmdb.org/t/p/w500/x.jpg"), "https://image.tmdb.org/t/p/w500/x.jpg");
    }
}
