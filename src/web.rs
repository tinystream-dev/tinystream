// SPDX-License-Identifier: AGPL-3.0-or-later

use axum::Router;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::{EmbeddedFile, RustEmbed};

use crate::api::etag_matches;

#[derive(RustEmbed)]
#[folder = "web/dist/client/"]
struct Assets;

const IMMUTABLE: &str = "public, max-age=31536000, immutable";
const REVALIDATE: &str = "no-cache";

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new().fallback_service(get(|uri: Uri, headers: HeaderMap| async move { serve(&uri, &headers) }))
}

fn serve(uri: &Uri, headers: &HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');

    if !path.is_empty() && path != "index.html" {
        if let Some(file) = Assets::get(path) {
            let cache = if path.starts_with("assets/") { IMMUTABLE } else { REVALIDATE };
            return entry(path, file, cache, headers);
        }

        if path == "assets" || path.starts_with("assets/") {
            return StatusCode::NOT_FOUND.into_response();
        }
    }

    let Some(index) = Assets::get("index.html") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    entry("index.html", index, REVALIDATE, headers)
}

fn entry(path: &str, file: EmbeddedFile, cache: &'static str, headers: &HeaderMap) -> Response {
    let hash = file.metadata.sha256_hash();
    let etag = format!("\"{}\"", hex::encode(&hash[..8]));

    if etag_matches(headers, &etag) {
        return (StatusCode::NOT_MODIFIED, [(header::ETAG, etag), (header::CACHE_CONTROL, cache.into())])
            .into_response();
    }

    let mime = if path == "index.html" {
        "text/html; charset=utf-8".to_string()
    } else {
        mime_guess::from_path(path).first_or_octet_stream().to_string()
    };

    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache.into()), (header::ETAG, etag)], file.data)
        .into_response()
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn hashed_assets_are_immutable_and_index_revalidates() {
        let res = serve(&Uri::from_static("/"), &HeaderMap::new());
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers().get(header::CACHE_CONTROL).unwrap(), REVALIDATE);
        let etag = res.headers().get(header::ETAG).unwrap().to_str().unwrap().to_string();

        let mut req = HeaderMap::new();
        req.insert(header::IF_NONE_MATCH, HeaderValue::from_str(&etag).unwrap());
        let cached = serve(&Uri::from_static("/"), &req);
        assert_eq!(cached.status(), StatusCode::NOT_MODIFIED);

        let asset = Assets::iter().find(|p| p.starts_with("assets/")).expect("at least one built asset");
        let uri: Uri = format!("/{asset}").parse().unwrap();
        let asset_res = serve(&uri, &HeaderMap::new());
        assert_eq!(asset_res.status(), StatusCode::OK);
        assert_eq!(asset_res.headers().get(header::CACHE_CONTROL).unwrap(), IMMUTABLE);
        assert!(asset_res.headers().contains_key(header::ETAG));

        let missing = serve(&Uri::from_static("/assets/does-not-exist.js"), &HeaderMap::new());
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    }
}
