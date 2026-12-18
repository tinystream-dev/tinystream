// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::PathBuf;

use async_graphql::{Context, InputObject, Object};

use super::schema::{Access, Ctx};
use crate::config::valid_language_code;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::subtitles::{DownloadRequest, DownloadedSubtitle, SearchTarget, SubtitleCandidate};

#[derive(InputObject)]
pub struct DownloadSubtitleInput {
    pub video_id: i64,
    pub file_id: i64,
    pub language: String,
    #[graphql(default)]
    pub hearing_impaired: bool,
    #[graphql(default)]
    pub foreign_parts_only: bool,
}

#[derive(sqlx::FromRow)]
struct VideoRow {
    item_id: i64,
    library: String,
    kind: String,
    title: String,
    year: Option<i64>,
    provider: Option<String>,
    provider_id: Option<String>,
    path: String,
    season: Option<i64>,
    episode: Option<i64>,
}

async fn load_target(state: &AppState, access: &Access, video_id: i64) -> ApiResult<(i64, SearchTarget)> {
    let row: Option<VideoRow> = sqlx::query_as(
        "SELECT i.id AS item_id, i.library, i.kind, i.title, i.year, i.provider, i.provider_id,
                m.path, m.season, m.episode
         FROM media m
         JOIN items i ON i.id = m.item_id
         WHERE m.id = ?",
    )
    .bind(video_id)
    .fetch_optional(&state.db)
    .await?;

    let row = row.filter(|r| access.sees(r.item_id, &r.library)).ok_or_else(|| ApiError::not_found("video"))?;

    Ok((
        row.item_id,
        SearchTarget {
            path: PathBuf::from(row.path),
            kind: row.kind,
            title: row.title,
            year: row.year,
            provider: row.provider,
            provider_id: row.provider_id,
            season: row.season,
            episode: row.episode,
        },
    ))
}

#[derive(Default)]
pub struct SubtitleQuery;

#[Object]
impl SubtitleQuery {
    #[graphql(complexity = "crate::api::schema::SLOW")]
    async fn search_subtitles(
        &self,
        ctx: &Context<'_>,
        video_id: i64,
        languages: Option<Vec<String>>,
        query: Option<String>,
    ) -> ApiResult<Vec<SubtitleCandidate>> {
        ctx.allowed(|p| p.edit_metadata)?;
        let (state, access) = (ctx.state(), ctx.access()?);
        let (_, target) = load_target(state, &access, video_id).await?;

        let languages = if let Some(list) = languages {
            let mut out = Vec::new();
            for raw in list {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if !valid_language_code(trimmed) {
                    return Err(ApiError::bad_request(format!(
                        "{trimmed:?} isn't a language code like \"en\" or \"pt-br\""
                    )));
                }
                out.push(trimmed.to_ascii_lowercase().replace('_', "-"));
            }
            Some(out)
        } else {
            None
        };

        let cfg = state.config.current();
        state
            .subtitles
            .search(&state.http, &cfg.subtitles, &target, languages.as_deref(), query.as_deref())
            .await
            .map_err(|e| ApiError::bad_request(format!("{e:#}")))
    }
}

#[derive(Default)]
pub struct SubtitleMutation;

#[Object]
impl SubtitleMutation {
    async fn download_subtitle(
        &self,
        ctx: &Context<'_>,
        input: DownloadSubtitleInput,
    ) -> ApiResult<DownloadedSubtitle> {
        ctx.allowed(|p| p.edit_metadata)?;
        let (state, access) = (ctx.state(), ctx.access()?);
        let (item_id, target) = load_target(state, &access, input.video_id).await?;

        if input.file_id <= 0 {
            return Err(ApiError::bad_request("invalid subtitle file id"));
        }

        let cfg = state.config.current();
        let req = DownloadRequest {
            video_path: target.path,
            file_id: input.file_id,
            language: input.language,
            hearing_impaired: input.hearing_impaired,
            foreign_parts_only: input.foreign_parts_only,
        };

        let done = state
            .subtitles
            .download(&state.http, &cfg.subtitles, &req)
            .await
            .map_err(|e| ApiError::bad_request(format!("{e:#}")))?;

        state.events.send(crate::events::Event::MetadataUpdated { item_id });
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use async_graphql::{Request, Schema};
    use axum::http::HeaderMap;

    use super::super::schema::{Mutation, Query, Session, Subscription};
    use super::*;
    use crate::auth::User;
    use crate::auth::permissions::Permissions;

    #[tokio::test]
    async fn only_metadata_editors_can_search_or_download_subtitles() {
        let schema = Schema::build(Query::default(), Mutation::default(), Subscription::default()).finish();
        let bob = User {
            id: 2,
            handle: "bob".into(),
            username: "bob".into(),
            is_admin: false,
            avatar: None,
            permissions: Permissions { edit_metadata: false, ..Permissions::everything() },
        };

        for query in [
            r#"{ searchSubtitles(videoId: 1) { fileId } }"#,
            r#"mutation { downloadSubtitle(input: { videoId: 1, fileId: 2, language: "en" }) { filename } }"#,
        ] {
            let session = Session {
                user: Some(bob.clone()),
                token: None,
                headers: HeaderMap::new(),
                ip: None,
                secure: false,
                passkey_origin: None,
            };
            let response = schema.execute(Request::new(query).data(session)).await;
            assert_eq!(response.errors.len(), 1, "{query}");
            assert_eq!(response.errors[0].message, ApiError::forbidden().message, "{query}");
        }
    }
}
