// SPDX-License-Identifier: AGPL-3.0-or-later

#[cfg(feature = "torrent")]
mod add_media;
mod appearance;
mod auth;
#[cfg(feature = "torrent")]
pub(crate) mod automation;
mod books;
mod clips;
mod discovery;
mod email;
mod events;
mod extension_admin;
mod extension_ui;
mod extensions;
pub(crate) mod image_cache;
pub(crate) mod images;
mod invites;
mod library;
mod listen;
mod media;
mod music;
mod notifications;
mod room_socket;
pub(crate) mod schema;
mod settings;
mod subsonic;
mod subtitles;
mod together;
mod upload;
mod users;

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use async_graphql::Data;
use async_graphql::http::{ALL_WEBSOCKET_PROTOCOLS, GraphiQLSource};
use async_graphql_axum::{GraphQLProtocol, GraphQLResponse, GraphQLWebSocket};
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::{Extensions, HeaderMap, HeaderValue, Method, StatusCode, Uri, Version, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use schema::{AppSchema, Session};
use serde_json::json;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{Predicate, SizeAbove};

use crate::auth::{is_https, passkeys, throttle, token_from, user_from_token};
use crate::state::AppState;

#[derive(Clone)]
struct Api {
    state: Arc<AppState>,
    schema: AppSchema,
}

fn health(db: sqlx::SqlitePool, path: std::path::PathBuf) -> Router {
    Router::new().route("/healthz", get(|| async { StatusCode::NO_CONTENT })).route(
        "/readyz",
        get(move || async move {
            let check = async {
                let file = tokio::fs::metadata(path).await?;
                anyhow::ensure!(file.is_file() && !file.permissions().readonly());
                sqlx::query("SELECT id FROM users LIMIT 1").fetch_optional(&db).await?;
                Ok::<_, anyhow::Error>(())
            };
            match tokio::time::timeout(std::time::Duration::from_secs(2), check).await {
                Ok(Ok(())) => StatusCode::NO_CONTENT,
                _ => StatusCode::SERVICE_UNAVAILABLE,
            }
        }),
    )
}

pub fn router(state: Arc<AppState>) -> Router {
    let api = Api { state: state.clone(), schema: schema::build(state.clone()) };
    let graphql = Router::new().route("/graphql", get(graphql_get).post(graphql_post)).with_state(api);

    let files = Router::new()
        .route("/users/{id}/avatar", get(users::avatar))
        .route("/sign-in/{key}/avatar", get(auth::profile_avatar))
        .route("/media/{id}/stream", get(media::stream))
        .route("/media/{id}/file", get(media::file))
        .route("/titles/{id}/theme", get(media::theme))
        .route("/media/{id}/subtitles/{track}", get(media::subtitles))
        .route("/media/{id}/subtitles/{track}/{picture}", get(media::subtitle_picture))
        .route("/media/{id}/fonts/{index}", get(media::font))
        .route("/media/{id}/preview/{at}", get(media::preview))
        .route("/images/item/{id}/{kind}", get(images::item))
        .route("/images/season/{id}/{number}", get(images::season))
        .route("/images/media/{id}", get(images::still))
        .route("/together/{code}/ws", get(together::socket))
        .route("/together/{code}/media/{id}/stream", get(together::stream))
        .route("/together/{code}/media/{id}/file", get(together::file))
        .route("/together/{code}/media/{id}/subtitles/{track}", get(together::subtitles))
        .route("/together/{code}/media/{id}/subtitles/{track}/{picture}", get(together::subtitle_picture))
        .route("/together/{code}/media/{id}/fonts/{index}", get(together::font))
        .route("/together/{code}/media/{id}/preview/{at}", get(together::preview))
        .route("/together/{code}/stills/{id}", get(together::still))
        .route("/together/{code}/art/{kind}", get(together::art))
        .route("/together/{code}/avatars/{user}", get(together::avatar))
        .route("/music/tracks/{id}/file", get(music::file))
        .route("/music/tracks/{id}/flac", get(music::flac))
        .route("/music/tracks/{id}/stream", get(music::stream))
        .route("/music/tracks/{id}/cover", get(music::track_cover))
        .route("/music/albums/{id}/cover", get(music::album_cover))
        .route("/music/artists/{id}/cover", get(music::artist_cover))
        .route("/listen/{code}/ws", get(listen::socket))
        .route("/listen/{code}/tracks/{id}/file", get(listen::file))
        .route("/listen/{code}/tracks/{id}/flac", get(listen::flac))
        .route("/listen/{code}/tracks/{id}/stream", get(listen::stream))
        .route("/listen/{code}/tracks/{id}/cover", get(listen::cover))
        .route("/listen/{code}/avatars/{user}", get(listen::avatar))
        .route("/books/{id}/content", get(books::content))
        .route("/books/{id}/files/{*name}", get(books::resource))
        .route("/books/{id}/cover", get(books::cover))
        .route("/books/{id}/file", get(books::file))
        .route("/clips/still/{media}", get(clips::still))
        .route("/clips/{id}/video", get(clips::file))
        .route("/clips/{id}/image", get(clips::file))
        .route("/clips/{id}/poster", get(clips::poster))
        .with_state(state.clone());

    let api = graphql.merge(files).fallback(|| async {
        (StatusCode::NOT_FOUND, Json(json!({ "error": "no such endpoint; the API is at /api/graphql" })))
    });

    let public = Router::new()
        .route("/c/{code}", get(clips::page))
        .route("/c/{code}/video.mp4", get(clips::public_file))
        .route("/c/{code}/image.png", get(clips::public_file))
        .route("/c/{code}/poster.jpg", get(clips::public_poster))
        .layer(middleware::from_fn_with_state(state.clone(), clips::rate_limit))
        .with_state(state.clone());

    let app = health(state.db.clone(), state.paths.database().to_path_buf())
        .nest("/api", api)
        .merge(public)
        .merge(subsonic::router(state.clone()));

    #[cfg(feature = "web-ui")]
    let app = app.merge(crate::web::router());

    #[cfg(not(feature = "web-ui"))]
    let app = app.route(
        "/",
        get(|| async { "Cobia is running. This build has no web UI (built without the `web-ui` feature)." }),
    );

    let compression = CompressionLayer::new().compress_when(SizeAbove::new(256).and(compressible));

    app.layer(compression).layer(middleware::from_fn_with_state(state, cors)).layer(middleware::from_fn(isolation))
}

pub(crate) fn etag_matches(headers: &HeaderMap, etag: &str) -> bool {
    let Some(raw) = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) else {
        return false;
    };

    if raw.trim() == "*" {
        return true;
    }

    // Entity-tags may hold commas, so tags are read quote to quote; a `W/` before one is skipped
    // over.
    let mut rest = raw;

    while let Some(open) = rest.find('"') {
        let Some(len) = rest[open + 1..].find('"') else { return false };
        let end = open + len + 2;

        if &rest[open..end] == etag {
            return true;
        }

        rest = &rest[end..];
    }

    false
}

pub(crate) fn file_etag(meta: &std::fs::Metadata) -> String {
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    format!("\"{mtime:x}-{:x}\"", meta.len())
}

fn compressible(status: StatusCode, _: Version, headers: &HeaderMap, _: &Extensions) -> bool {
    if !status.is_success() || status == StatusCode::NO_CONTENT || status == StatusCode::PARTIAL_CONTENT {
        return false;
    }

    if headers.contains_key(header::CONTENT_ENCODING) {
        return false;
    }

    let Some(ct) = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) else {
        return false;
    };

    let mime = ct.split(';').next().unwrap_or("").trim();

    (mime.starts_with("text/") && mime != "text/event-stream")
        || mime.ends_with("+json")
        || mime.ends_with("+xml")
        || matches!(
            mime,
            "application/json"
                | "application/javascript"
                | "application/wasm"
                | "application/xml"
                | "font/ttf"
                | "font/otf"
        )
}

async fn session(state: &AppState, headers: HeaderMap, uri: &Uri, ip: Option<IpAddr>, peer: Option<IpAddr>) -> Session {
    let token = token_from(&headers);

    let user = match &token {
        Some(t) => user_from_token(state, t).await.ok().flatten(),
        None => None,
    };

    let config = state.config.current();
    let public_url = state.public_url();
    let secure = is_https(&headers, peer, &config.network, public_url.as_deref());
    let trusted_proxy = peer.is_some_and(|ip| config.network.trusts_proxy(ip));
    let passkey_origin = passkeys::verified_origin(&headers, uri, trusted_proxy, public_url.as_deref());

    Session { user, token, headers, ip, secure, passkey_origin }
}

async fn graphql_post(State(api): State<Api>, headers: HeaderMap, req: Request) -> Response {
    let peer = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    let ip = throttle::client(&req, &api.state.config.current().network);

    let session = session(&api.state, headers, req.uri(), ip, peer).await;

    let req = match upload::graphql_request(req, session.user.as_ref()).await {
        Ok(r) => r,
        Err(e) => return e,
    };

    GraphQLResponse::from(api.schema.execute(req.data(session)).await).into_response()
}

async fn graphql_get(State(api): State<Api>, req: Request) -> Response {
    let peer = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    let ip = throttle::client(&req, &api.state.config.current().network);
    let (mut parts, _) = req.into_parts();
    let protocol = GraphQLProtocol::from_request_parts(&mut parts, &()).await;
    let upgrade = WebSocketUpgrade::from_request_parts(&mut parts, &()).await;

    let (Ok(protocol), Ok(upgrade)) = (protocol, upgrade) else {
        return Html(GraphiQLSource::build().endpoint("/api/graphql").subscription_endpoint("/api/graphql").finish())
            .into_response();
    };

    let headers = parts.headers;
    let session = session(&api.state, headers, &parts.uri, ip, peer).await;
    let state = api.state.clone();

    upgrade
        .protocols(ALL_WEBSOCKET_PROTOCOLS)
        .on_upgrade(move |socket| async move {
            GraphQLWebSocket::new(socket, api.schema, protocol)
                .on_connection_init(move |payload| async move {
                    let mut session = session;

                    if session.user.is_none()
                        && let Some(token) = payload.get("token").and_then(|t| t.as_str())
                    {
                        session.user = user_from_token(&state, token).await.ok().flatten();
                        session.token = Some(token.to_string());
                    }

                    let mut data = Data::default();
                    data.insert(session);
                    Ok(data)
                })
                .serve()
                .await
        })
        .into_response()
}

/// For files that came out of a book or a video: opened on their own, nothing in them runs.
const SANDBOX: &str = "sandbox; default-src 'none'; img-src data:; style-src 'unsafe-inline'";

async fn isolation(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert("cross-origin-opener-policy", HeaderValue::from_static("same-origin"));
    h.insert("cross-origin-embedder-policy", HeaderValue::from_static("credentialless"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    res
}

async fn cors(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let origin = req.headers().get(header::ORIGIN).cloned();

    let allowed = origin.as_ref().and_then(|o| {
        let config = state.config.current();
        let list = &config.network.cors;

        if list.iter().any(|c| c == "*") {
            Some(HeaderValue::from_static("*"))
        } else {
            let o_str = o.to_str().ok()?;
            list.iter().any(|c| c.trim_end_matches('/') == o_str).then(|| o.clone())
        }
    });

    let Some(allow) = allowed else {
        return next.run(req).await;
    };

    let preflight =
        req.method() == Method::OPTIONS && req.headers().contains_key(header::ACCESS_CONTROL_REQUEST_METHOD);

    let mut res = if preflight { StatusCode::NO_CONTENT.into_response() } else { next.run(req).await };
    let h = res.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, allow);
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE"));
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("authorization, content-type"));
    h.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("3600"));
    h.append(header::VARY, HeaderValue::from_static("origin"));
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn health_checks_are_empty_and_readiness_requires_storage() {
        use tower::ServiceExt;

        let path = std::env::temp_dir().join(format!("health-{}.db", uuid::Uuid::new_v4()));
        let db = crate::db::open(&path).await.unwrap();
        let app = health(db.clone(), path.clone());
        let probe = async |app: Router, uri: &'static str, expected: StatusCode| {
            let req = Request::builder().uri(uri).body(axum::body::Body::empty()).unwrap();
            let response = app.oneshot(req).await.unwrap();
            assert_eq!(response.status(), expected);
            assert!(axum::body::to_bytes(response.into_body(), 1).await.unwrap().is_empty());
        };
        probe(app.clone(), "/readyz", StatusCode::NO_CONTENT).await;
        probe(health(db.clone(), path.with_extension("missing")), "/readyz", StatusCode::SERVICE_UNAVAILABLE).await;
        db.close().await;
        probe(app.clone(), "/readyz", StatusCode::SERVICE_UNAVAILABLE).await;
        probe(app, "/healthz", StatusCode::NO_CONTENT).await;
        std::fs::remove_file(path).unwrap();
    }

    fn ok_with(ct: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::CONTENT_TYPE, HeaderValue::from_str(ct).unwrap());
        h
    }

    #[test]
    fn compresses_text_api_and_web_assets_but_not_media() {
        let ext = Extensions::new();

        for ct in [
            "application/json",
            "application/json; charset=utf-8",
            "application/graphql-response+json",
            "text/html; charset=utf-8",
            "text/css",
            "text/x-ssa; charset=utf-8",
            "text/xml; charset=utf-8",
            "application/javascript",
            "application/wasm",
            "image/svg+xml",
            "font/ttf",
            "font/otf",
        ] {
            assert!(compressible(StatusCode::OK, Version::HTTP_11, &ok_with(ct), &ext), "{ct}");
        }

        for ct in [
            "video/mp4",
            "audio/flac",
            "audio/mpeg",
            "image/jpeg",
            "image/png",
            "image/webp",
            "font/woff2",
            "text/event-stream",
            "application/octet-stream",
        ] {
            assert!(!compressible(StatusCode::OK, Version::HTTP_11, &ok_with(ct), &ext), "{ct}");
        }

        assert!(!compressible(StatusCode::PARTIAL_CONTENT, Version::HTTP_11, &ok_with("application/json"), &ext));
        assert!(!compressible(StatusCode::NOT_MODIFIED, Version::HTTP_11, &ok_with("text/html"), &ext));
        assert!(!compressible(StatusCode::SWITCHING_PROTOCOLS, Version::HTTP_11, &ok_with("text/plain"), &ext));
    }

    #[test]
    fn etag_matching_handles_strong_weak_lists_and_wildcard() {
        let mut h = HeaderMap::new();
        h.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"abc\""));
        assert!(etag_matches(&h, "\"abc\""));
        assert!(!etag_matches(&h, "\"def\""));

        h.insert(header::IF_NONE_MATCH, HeaderValue::from_static("W/\"abc\", \"xyz\""));
        assert!(etag_matches(&h, "\"abc\""));
        assert!(etag_matches(&h, "\"xyz\""));

        h.insert(header::IF_NONE_MATCH, HeaderValue::from_static("*"));
        assert!(etag_matches(&h, "\"anything\""));

        h.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"old,*,tag\""));
        assert!(!etag_matches(&h, "\"abc\""));
        assert!(etag_matches(&h, "\"old,*,tag\""));
    }
}
