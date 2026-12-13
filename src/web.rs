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
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderValue, Method, Request};
    use tower::ServiceExt;

    use super::*;

    #[tokio::test]
    async fn dotted_routes_serve_the_spa() {
        let app = router::<()>();
        let get =
            app.clone().oneshot(Request::builder().uri("/users/j.doe").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(get.status(), StatusCode::OK);
        assert_eq!(get.headers()[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert!(!to_bytes(get.into_body(), usize::MAX).await.unwrap().is_empty());

        let head = app
            .oneshot(Request::builder().method(Method::HEAD).uri("/users/j.doe").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(head.status(), StatusCode::OK);
        assert_eq!(head.headers()[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert!(to_bytes(head.into_body(), usize::MAX).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn fallback_rejects_other_methods() {
        let app = router::<()>();
        for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            for path in ["/users/jane", "/favicon.svg"] {
                let request = Request::builder().method(method.clone()).uri(path).body(Body::empty()).unwrap();
                let response = app.clone().oneshot(request).await.unwrap();
                assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED, "{method} {path}");
                assert!(to_bytes(response.into_body(), usize::MAX).await.unwrap().is_empty());
            }
        }
    }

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

        for path in ["/assets", "/assets/does-not-exist.js", "/assets/does-not-exist"] {
            let missing = serve(&Uri::from_static(path), &HeaderMap::new());
            assert_eq!(missing.status(), StatusCode::NOT_FOUND, "{path}");
        }
    }
}
