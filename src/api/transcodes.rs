// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::Arc;

use async_graphql::{Context, Enum, Object, SimpleObject};
use axum::extract::{Path, Query, Request, State};
use axum::response::Response;

use super::media::{self, FileQuery};
use super::schema::Ctx;
use crate::auth::User;
use crate::error::{ApiError, ApiResult};
use crate::media::clip::HEIGHTS;
use crate::state::AppState;
use crate::transcodes::{self, Snapshot, State as JobState};

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranscodeState {
    Queued,
    Transcoding,
    Ready,
    Failed,
}

impl TranscodeState {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "queued" => Some(Self::Queued),
            "transcoding" => Some(Self::Transcoding),
            "ready" => Some(Self::Ready),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

impl From<JobState> for TranscodeState {
    fn from(state: JobState) -> Self {
        match state {
            JobState::Queued => Self::Queued,
            JobState::Transcoding => Self::Transcoding,
            JobState::Ready => Self::Ready,
            JobState::Failed => Self::Failed,
        }
    }
}

#[derive(SimpleObject)]
pub struct DownloadTranscode {
    pub id: String,
    pub video_id: i64,
    pub height: i32,
    pub audio: Option<i64>,
    pub state: TranscodeState,
    pub progress: f32,
    pub error: Option<String>,
    pub bytes: Option<i64>,
    pub width: Option<i32>,
    pub height_px: Option<i32>,
    pub file: Option<String>,
}

impl From<Snapshot> for DownloadTranscode {
    fn from(s: Snapshot) -> Self {
        Self {
            id: s.id,
            video_id: s.video_id,
            height: s.height,
            audio: s.audio.map(|i| i as i64),
            state: s.state.into(),
            progress: s.progress,
            error: s.error,
            bytes: s.bytes.and_then(|b| i64::try_from(b).ok()),
            width: s.width,
            height_px: s.height_px,
            file: s.file,
        }
    }
}

#[derive(Default)]
pub struct TranscodeQuery;

#[Object]
impl TranscodeQuery {
    async fn download_transcode(&self, ctx: &Context<'_>, id: String) -> ApiResult<Option<DownloadTranscode>> {
        let user = ctx.allowed(|p| p.offline_downloads)?;
        let state = ctx.state();

        let Some((video_id, _, _)) = transcodes::parse_key(&id) else {
            return Ok(None);
        };

        if media::media_path(state, user, video_id).await.is_err() {
            return Ok(None);
        }

        Ok(state.transcodes.get(state, &id).map(Into::into))
    }
}

#[derive(Default)]
pub struct TranscodeMutation;

#[Object]
impl TranscodeMutation {
    async fn prepare_download(
        &self,
        ctx: &Context<'_>,
        video_id: i64,
        height: i32,
        audio: Option<i64>,
    ) -> ApiResult<DownloadTranscode> {
        let user = ctx.allowed(|p| p.offline_downloads)?;
        let state = ctx.state();

        if !HEIGHTS.contains(&height) {
            return Err(ApiError::bad_request("height has to be 480, 720 or 1080"));
        }

        let (path, _, _) = media::media_path(state, user, video_id).await?;
        let meta = tokio::fs::metadata(&path).await.map_err(|_| ApiError::not_found("file"))?;
        let source_size = meta.len() as i64;
        let source_mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let info = state.media.probe(&path).await?;
        let audio = match audio {
            Some(i) => {
                let idx =
                    usize::try_from(i).map_err(|_| ApiError::bad_request("that audio track isn't in this video"))?;
                if !info.audio.iter().any(|t| t.index == idx) {
                    return Err(ApiError::bad_request("that audio track isn't in this video"));
                }
                Some(idx)
            },
            None => info.audio.iter().find(|t| t.default).or_else(|| info.audio.first()).map(|t| t.index),
        };

        let snapshot = state.transcodes.clone().prepare(
            state,
            transcodes::Request { video_id, source: path, source_size, source_mtime, height, audio, user_id: user.id },
        );

        Ok(snapshot.into())
    }

    async fn cancel_download(&self, ctx: &Context<'_>, id: String) -> ApiResult<bool> {
        let user = ctx.allowed(|p| p.offline_downloads)?;
        Ok(ctx.state().transcodes.cancel(&id, user.id))
    }
}

pub async fn file(
    State(state): State<Arc<AppState>>,
    user: User,
    Path((id, key)): Path<(i64, String)>,
    Query(q): Query<FileQuery>,
    req: Request,
) -> ApiResult<Response> {
    q.allowed(Some(&user))?;
    let (source_path, _, _) = media::media_path(&state, &user, id).await?;
    let (cache_path, height) = transcodes::file_path(&state, id, &key).ok_or_else(|| ApiError::not_found("file"))?;

    if !cache_path.is_file() {
        return Err(ApiError::not_found("file"));
    }

    transcodes::touch(&cache_path);
    let stem = source_path.file_stem().unwrap_or_default().to_string_lossy();
    let name = format!("{stem} ({height}p).mp4");
    media::serve_file(&user.username, &cache_path, &name, "video/mp4", q, req).await
}

#[cfg(test)]
mod tests {
    use async_graphql::{Request, Schema};
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderMap, Method, Request as HttpRequest, StatusCode, header};

    use super::super::schema::{Mutation, Query, Session, Subscription};
    use super::*;
    use crate::auth::User;
    use crate::auth::permissions::Permissions;

    #[tokio::test]
    async fn only_people_with_offline_downloads_can_prepare_or_query_transcodes() {
        let schema = Schema::build(Query::default(), Mutation::default(), Subscription::default()).finish();
        let bob = User {
            id: 2,
            handle: "bob".into(),
            username: "bob".into(),
            is_admin: false,
            avatar: None,
            permissions: Permissions { offline_downloads: false, ..Permissions::everything() },
        };

        for query in [
            r#"{ downloadTranscode(id: "1-720p-none-0123456789abcdef") { id } }"#,
            r#"mutation { prepareDownload(videoId: 1, height: 720) { id } }"#,
            r#"mutation { cancelDownload(id: "1-720p-none-0123456789abcdef") }"#,
        ] {
            let session = Session { user: Some(bob.clone()), token: None, headers: HeaderMap::new(), ip: None };
            let response = schema.execute(Request::new(query).data(session)).await;
            assert_eq!(response.errors.len(), 1, "{query}");
            assert_eq!(response.errors[0].message, ApiError::forbidden().message, "{query}");
        }
    }

    #[tokio::test]
    async fn serves_transcode_with_range_head_and_download_filename() {
        let dir = std::env::temp_dir().join(format!("tinystream-transcode-http-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("1-720p-a1-0123456789abcdef.mp4");
        let data: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &data).unwrap();

        let fetch = |method: Method, range: Option<&str>, download: bool| {
            let path = path.clone();
            let range = range.map(str::to_string);
            async move {
                let mut req = HttpRequest::builder().method(method);
                if let Some(r) = range {
                    req = req.header(header::RANGE, r);
                }
                let q = FileQuery { download: download.then(|| "1".into()) };
                let res = media::serve_file(
                    "alice",
                    &path,
                    "Movie (720p).mp4",
                    "video/mp4",
                    q,
                    req.body(Body::empty()).unwrap(),
                )
                .await
                .unwrap();
                let (parts, body) = res.into_parts();
                let bytes = to_bytes(body, usize::MAX).await.unwrap().to_vec();
                (Response::from_parts(parts, Body::empty()), bytes)
            }
        };

        let (res, body) = fetch(Method::GET, Some("bytes=100-199"), true).await;
        assert_eq!(res.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(res.headers().get(header::CONTENT_TYPE).unwrap(), "video/mp4");
        assert_eq!(res.headers().get(header::CONTENT_RANGE).unwrap(), "bytes 100-199/1000");
        assert_eq!(res.headers().get(header::ACCEPT_RANGES).unwrap(), "bytes");
        assert_eq!(
            res.headers().get(header::CONTENT_DISPOSITION).unwrap(),
            "attachment; filename=\"Movie (720p).mp4\"; filename*=UTF-8''Movie%20%28720p%29.mp4"
        );
        assert_eq!(body, data[100..200]);

        let (res, body) = fetch(Method::HEAD, None, false).await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers().get(header::CONTENT_LENGTH).unwrap(), "1000");
        assert!(res.headers().get(header::CONTENT_DISPOSITION).is_none());
        assert!(body.is_empty());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
