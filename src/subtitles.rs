// SPDX-License-Identifier: AGPL-3.0-or-later

//! OpenSubtitles REST API v1 search and sidecar subtitle downloads (#78).

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use reqwest::{StatusCode, header};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::config::Subtitles;
use crate::media::probe::SubtitleTrack;
use crate::media::subs;
use crate::state::AppState;

const DEFAULT_API: &str = "https://api.opensubtitles.com/api/v1";
const HASH_CHUNK_BYTES: usize = 65_536;
const MIN_HASH_FILE_BYTES: u64 = (HASH_CHUNK_BYTES as u64) * 2;
const MAX_SUBTITLE_BYTES: usize = 10 * 1024 * 1024;
const SESSION_TTL: Duration = Duration::from_secs(12 * 3600);
const MAX_RATE_LIMIT_RETRIES: u32 = 3;
const RATE_LIMIT_BASE_DELAY: Duration = Duration::from_secs(1);
const MAX_RATE_LIMIT_DELAY: Duration = Duration::from_secs(30);
#[cfg_attr(not(feature = "torrent"), allow(dead_code))]
const AUTO_DOWNLOAD_PACE: Duration = Duration::from_millis(300);

#[derive(Debug)]
struct QuotaReached(String);

impl std::fmt::Display for QuotaReached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for QuotaReached {}

#[derive(Debug)]
struct RateLimited {
    message: String,
    retry_after: Option<Duration>,
}

impl std::fmt::Display for RateLimited {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RateLimited {}

#[derive(Debug, Clone, async_graphql::SimpleObject)]
pub struct SubtitleCandidate {
    pub file_id: i64,
    pub file_name: String,
    pub language: String,
    pub release: Option<String>,
    pub fps: Option<f64>,
    pub download_count: i64,
    pub hearing_impaired: bool,
    pub foreign_parts_only: bool,
    pub ai_translated: bool,
    pub machine_translated: bool,
    pub from_trusted: bool,
    pub moviehash_match: bool,
    pub uploader: Option<String>,
}

#[derive(Debug, Clone, async_graphql::SimpleObject)]
pub struct DownloadedSubtitle {
    pub track: SubtitleTrack,
    pub filename: String,
    pub remaining: Option<i64>,
    pub reset_time: Option<String>,
}

pub struct SearchTarget {
    pub path: PathBuf,
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    pub provider: Option<String>,
    pub provider_id: Option<String>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
}

pub struct DownloadRequest {
    pub video_path: PathBuf,
    pub file_id: i64,
    pub language: String,
    pub hearing_impaired: bool,
    pub foreign_parts_only: bool,
}

#[derive(Clone)]
struct Session {
    fingerprint: [u8; 32],
    token: String,
    base_url: String,
    obtained: Instant,
}

#[derive(Default)]
pub struct SubtitlesService {
    base_override: Option<String>,
    retry_base_override: Option<Duration>,
    session: tokio::sync::Mutex<Option<Session>>,
}

impl SubtitlesService {
    fn default_base(&self) -> &str {
        self.base_override.as_deref().unwrap_or(DEFAULT_API)
    }

    fn rate_limit_backoff(&self, err: &anyhow::Error, attempt: u32) -> Option<Duration> {
        let rl = err.downcast_ref::<RateLimited>()?;
        if attempt >= MAX_RATE_LIMIT_RETRIES {
            return None;
        }
        let base = self.retry_base_override.unwrap_or(RATE_LIMIT_BASE_DELAY);
        let delay = rl.retry_after.unwrap_or_else(|| base.saturating_mul(1u32 << attempt));
        Some(delay.min(MAX_RATE_LIMIT_DELAY))
    }

    async fn clear_session(&self) {
        *self.session.lock().await = None;
    }

    async fn ensure_session(
        &self,
        http: &reqwest::Client,
        cfg: &Subtitles,
    ) -> anyhow::Result<(String, Option<String>, bool)> {
        let Some(api_key) = cfg.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()) else {
            bail!("OpenSubtitles needs an API key: set `api-key` under [subtitles] in config.toml (or in Settings)");
        };

        let Some((username, password)) = cfg.credentials() else {
            return Ok((self.default_base().to_string(), None, false));
        };

        let fingerprint = credentials_fingerprint(self.default_base(), api_key, username, password);
        {
            let guard = self.session.lock().await;
            if let Some(session) = guard.as_ref()
                && session.fingerprint == fingerprint
                && session.obtained.elapsed() < SESSION_TTL
            {
                return Ok((session.base_url.clone(), Some(session.token.clone()), false));
            }
        }

        let login_url = format!("{}/login", self.default_base().trim_end_matches('/'));
        let mut rate_limit_retries = 0u32;
        let response = loop {
            let response = http
                .post(&login_url)
                .header("Api-Key", api_key)
                .header(header::USER_AGENT, user_agent())
                .header(header::ACCEPT, "application/json")
                .json(&serde_json::json!({ "username": username, "password": password }))
                .send()
                .await
                .context("couldn't reach OpenSubtitles to sign in")?;

            if response.status() == StatusCode::UNAUTHORIZED {
                bail!("OpenSubtitles rejected the username or password in [subtitles]");
            }

            match check_error_response(response, "OpenSubtitles sign-in failed").await {
                Ok(r) => break r,
                Err(e) => {
                    if let Some(wait) = self.rate_limit_backoff(&e, rate_limit_retries) {
                        rate_limit_retries += 1;
                        tokio::time::sleep(wait).await;
                        continue;
                    }
                    return Err(e);
                },
            }
        };
        let parsed: LoginResponse = response.json().await.context("unexpected OpenSubtitles login response")?;
        let base_url =
            normalize_base_url(self.default_base(), parsed.base_url.as_deref(), self.base_override.is_none());

        let mut guard = self.session.lock().await;
        *guard = Some(Session {
            fingerprint,
            token: parsed.token.clone(),
            base_url: base_url.clone(),
            obtained: Instant::now(),
        });

        Ok((base_url, Some(parsed.token), true))
    }

    pub async fn search(
        &self,
        http: &reqwest::Client,
        cfg: &Subtitles,
        target: &SearchTarget,
        languages: Option<&[String]>,
        query: Option<&str>,
    ) -> anyhow::Result<Vec<SubtitleCandidate>> {
        let Some(api_key) = cfg.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()) else {
            bail!("OpenSubtitles needs an API key: set `api-key` under [subtitles] in config.toml (or in Settings)");
        };
        let api_key = api_key.to_string();

        let params = build_search_params(cfg, target, languages, query).await;

        let mut retried = false;
        let mut rate_limit_retries = 0u32;
        loop {
            let (base, token, fresh_login) = self.ensure_session(http, cfg).await?;
            let url = format!("{}/subtitles", base.trim_end_matches('/'));
            let mut req = http
                .get(&url)
                .query(&params)
                .header("Api-Key", &api_key)
                .header(header::USER_AGENT, user_agent())
                .header(header::ACCEPT, "application/json");
            if let Some(ref jwt) = token {
                req = req.bearer_auth(jwt);
            }

            let response = req.send().await.context("couldn't reach OpenSubtitles")?;
            if response.status() == StatusCode::UNAUTHORIZED && token.is_some() && !fresh_login && !retried {
                retried = true;
                self.clear_session().await;
                continue;
            }
            if response.status() == StatusCode::UNAUTHORIZED {
                bail!("OpenSubtitles rejected the API key or credentials");
            }

            let response = match check_error_response(response, "OpenSubtitles search failed").await {
                Ok(r) => r,
                Err(e) => {
                    if let Some(wait) = self.rate_limit_backoff(&e, rate_limit_retries) {
                        rate_limit_retries += 1;
                        tokio::time::sleep(wait).await;
                        continue;
                    }
                    return Err(e);
                },
            };
            let body: SearchResponse = response.json().await.context("unexpected OpenSubtitles search response")?;
            let mut candidates: Vec<SubtitleCandidate> = body
                .data
                .into_iter()
                .flat_map(|item| {
                    let attr = item.attributes;
                    let lang = attr.language.unwrap_or_else(|| "und".into());
                    let release = attr.release.filter(|s| !s.trim().is_empty());
                    let uploader = attr.uploader.and_then(|u| u.name).filter(|s| !s.trim().is_empty());
                    let from_trusted = attr.from_trusted.unwrap_or(false);
                    let moviehash_match = attr.moviehash_match.unwrap_or(false);

                    attr.files.into_iter().map(move |file| SubtitleCandidate {
                        file_id: file.file_id,
                        file_name: file
                            .file_name
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| "subtitle.srt".into()),
                        language: lang.clone(),
                        release: release.clone(),
                        fps: attr.fps.filter(|&f| f > 0.0),
                        download_count: attr.download_count,
                        hearing_impaired: attr.hearing_impaired,
                        foreign_parts_only: attr.foreign_parts_only,
                        ai_translated: attr.ai_translated,
                        machine_translated: attr.machine_translated,
                        from_trusted,
                        moviehash_match,
                        uploader: uploader.clone(),
                    })
                })
                .collect();

            sort_candidates(&mut candidates);
            return Ok(candidates);
        }
    }

    pub async fn download(
        &self,
        http: &reqwest::Client,
        cfg: &Subtitles,
        req: &DownloadRequest,
    ) -> anyhow::Result<DownloadedSubtitle> {
        let Some(api_key) = cfg.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()) else {
            bail!("OpenSubtitles needs an API key: set `api-key` under [subtitles] in config.toml (or in Settings)");
        };
        let api_key = api_key.to_string();

        let mut retried = false;
        let mut rate_limit_retries = 0u32;
        let dl: DownloadResponse = loop {
            let (base, token, fresh_login) = self.ensure_session(http, cfg).await?;
            let url = format!("{}/download", base.trim_end_matches('/'));
            let mut http_req = http
                .post(&url)
                .header("Api-Key", &api_key)
                .header(header::USER_AGENT, user_agent())
                .header(header::ACCEPT, "application/json")
                .json(&serde_json::json!({ "file_id": req.file_id }));
            if let Some(ref jwt) = token {
                http_req = http_req.bearer_auth(jwt);
            }

            let response = http_req.send().await.context("couldn't reach OpenSubtitles")?;
            if response.status() == StatusCode::UNAUTHORIZED && token.is_some() && !fresh_login && !retried {
                retried = true;
                self.clear_session().await;
                continue;
            }
            if response.status() == StatusCode::UNAUTHORIZED {
                bail!("OpenSubtitles rejected the API key or credentials");
            }

            let response = match check_error_response(response, "OpenSubtitles download failed").await {
                Ok(r) => r,
                Err(e) => {
                    if let Some(wait) = self.rate_limit_backoff(&e, rate_limit_retries) {
                        rate_limit_retries += 1;
                        tokio::time::sleep(wait).await;
                        continue;
                    }
                    return Err(e);
                },
            };
            break response.json().await.context("unexpected OpenSubtitles download response")?;
        };

        let link = url::Url::parse(dl.link.trim()).context("OpenSubtitles returned an invalid download URL")?;
        if !matches!(link.scheme(), "http" | "https") || !link.has_host() {
            bail!("OpenSubtitles returned an unsupported download URL scheme");
        }

        let mut file_res = http
            .get(link)
            .header(header::USER_AGENT, user_agent())
            .send()
            .await
            .context("couldn't download subtitle file from OpenSubtitles")?;

        if !file_res.status().is_success() {
            bail!("subtitle file host returned HTTP {}", file_res.status().as_u16());
        }

        if file_res.content_length().is_some_and(|n| n > MAX_SUBTITLE_BYTES as u64) {
            bail!("subtitle file exceeds the 10 MiB size limit");
        }

        let mut bytes = Vec::new();
        while let Some(chunk) = file_res.chunk().await.context("couldn't read subtitle file")? {
            if bytes.len() + chunk.len() > MAX_SUBTITLE_BYTES {
                bail!("subtitle file exceeds the 10 MiB size limit");
            }
            bytes.extend_from_slice(&chunk);
        }

        let text = crate::books::txt::decode(&bytes);
        if text.trim().is_empty() {
            bail!("downloaded subtitle file was empty");
        }

        let file_name_hint = dl.file_name.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("subtitle.srt");
        let ext = Path::new(file_name_hint).extension().and_then(|e| e.to_str()).unwrap_or("srt").to_string();

        let video_path = req.video_path.clone();
        let language = req.language.clone();
        let hearing_impaired = req.hearing_impaired;
        let foreign_parts_only = req.foreign_parts_only;

        let (saved_path, track) = tokio::task::spawn_blocking(move || {
            subs::write_sidecar(&video_path, &language, hearing_impaired, foreign_parts_only, &ext, &text)
        })
        .await
        .context("failed to write subtitle file")?
        .context("couldn't save sidecar subtitle file")?;

        let filename = saved_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| file_name_hint.to_string());

        Ok(DownloadedSubtitle { track, filename, remaining: dl.remaining, reset_time: dl.reset_time })
    }

    #[cfg_attr(not(feature = "torrent"), allow(dead_code))]
    pub fn auto_download_imported(self: &Arc<Self>, state: Arc<AppState>, targets: Vec<SearchTarget>) {
        if targets.is_empty() {
            return;
        }
        let cfg = state.config.current().subtitles.clone();
        if !cfg.auto_download || !cfg.configured() {
            return;
        }
        let langs = cfg.normalized_languages();
        if langs.is_empty() {
            return;
        }

        let this = self.clone();
        tokio::spawn(async move {
            let mut made_request = false;
            'outer: for target in targets {
                let info = match state.media.probe(&target.path).await {
                    Ok(info) => info,
                    Err(e) => {
                        tracing::debug!("skipping subtitle auto-download for {}: {e:#}", target.path.display());
                        continue;
                    },
                };

                let mut existing_langs: Vec<String> = info
                    .subtitles
                    .iter()
                    .filter(|t| !t.forced && t.supported)
                    .filter_map(|t| t.language.clone())
                    .collect();

                let mut saved_any = false;
                for lang in &langs {
                    if existing_langs.iter().any(|have| same_language(lang, have)) {
                        continue;
                    }

                    if made_request {
                        tokio::time::sleep(AUTO_DOWNLOAD_PACE).await;
                    }
                    made_request = true;

                    let one_lang = std::slice::from_ref(lang);
                    let candidates = match this.search(&state.http, &cfg, &target, Some(one_lang), None).await {
                        Ok(c) => c,
                        Err(e) if is_quota_error(&e) => {
                            tracing::warn!("stopping auto-download of subtitles: {e:#}");
                            break 'outer;
                        },
                        Err(e) => {
                            tracing::warn!("subtitle search failed for {} ({lang}): {e:#}", target.path.display());
                            continue;
                        },
                    };

                    let Some(pick) = pick_auto_download_candidate(&candidates) else {
                        continue;
                    };

                    let req = DownloadRequest {
                        video_path: target.path.clone(),
                        file_id: pick.file_id,
                        language: pick.language.clone(),
                        hearing_impaired: pick.hearing_impaired,
                        foreign_parts_only: pick.foreign_parts_only,
                    };

                    tokio::time::sleep(AUTO_DOWNLOAD_PACE).await;
                    match this.download(&state.http, &cfg, &req).await {
                        Ok(done) => {
                            tracing::info!("downloaded subtitle {} for {}", done.filename, target.path.display());
                            existing_langs.push(pick.language.clone());
                            saved_any = true;
                        },
                        Err(e) if is_quota_error(&e) => {
                            tracing::warn!("stopping auto-download of subtitles: {e:#}");
                            break 'outer;
                        },
                        Err(e) => {
                            tracing::warn!("subtitle download failed for {} ({lang}): {e:#}", target.path.display());
                        },
                    }
                }

                if saved_any {
                    let path_str = target.path.to_string_lossy().to_string();
                    if let Ok(Some(item_id)) = sqlx::query_scalar::<_, i64>("SELECT item_id FROM media WHERE path = ?")
                        .bind(&path_str)
                        .fetch_optional(&state.db)
                        .await
                    {
                        state.events.send(crate::events::Event::MetadataUpdated { item_id });
                    }
                }
            }
        });
    }
}

pub fn user_agent() -> String {
    format!("cobia v{}", env!("CARGO_PKG_VERSION"))
}

fn credentials_fingerprint(base: &str, api_key: &str, username: &str, password: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(base.as_bytes());
    h.update([0]);
    h.update(api_key.as_bytes());
    h.update([0]);
    h.update(username.as_bytes());
    h.update([0]);
    h.update(password.as_bytes());
    h.finalize().into()
}

fn normalize_base_url(fallback: &str, returned: Option<&str>, allow_override: bool) -> String {
    if !allow_override {
        return fallback.to_string();
    }
    let Some(raw) = returned.map(str::trim).filter(|s| !s.is_empty()) else {
        return fallback.to_string();
    };
    let candidate = if raw.contains("://") { raw.to_string() } else { format!("https://{raw}/api/v1") };
    let Ok(parsed) = url::Url::parse(&candidate) else {
        return fallback.to_string();
    };
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return fallback.to_string();
    };
    if parsed.scheme() == "https" && (host == "opensubtitles.com" || host.ends_with(".opensubtitles.com")) {
        format!("https://{host}/api/v1")
    } else {
        fallback.to_string()
    }
}

#[cfg_attr(not(feature = "torrent"), allow(dead_code))]
fn is_quota_error(err: &anyhow::Error) -> bool {
    err.downcast_ref::<QuotaReached>().is_some()
}

fn parse_retry_after(headers: &header::HeaderMap) -> Option<Duration> {
    let raw = headers.get(header::RETRY_AFTER)?.to_str().ok()?.trim();
    raw.parse::<u64>().ok().map(Duration::from_secs)
}

async fn check_error_response(response: reqwest::Response, prefix: &str) -> anyhow::Result<reqwest::Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }

    let retry_after = parse_retry_after(response.headers());
    let text = response.text().await.unwrap_or_default();
    let parsed: Option<ErrorBody> = serde_json::from_str(&text).ok();
    let msg = parsed.as_ref().and_then(|e| e.message.as_deref()).map(str::trim).filter(|s| !s.is_empty());
    let reset = parsed
        .as_ref()
        .and_then(|e| e.reset_time.as_deref().or(e.reset_time_utc.as_deref()))
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if status == StatusCode::TOO_MANY_REQUESTS {
        let base = "OpenSubtitles rate limit reached";
        let message = match (msg, reset) {
            (Some(m), Some(r)) => format!("{base}: {m} (resets {r})"),
            (Some(m), None) => format!("{base}: {m}"),
            (None, Some(r)) => format!("{base} (resets {r})"),
            (None, None) => base.to_string(),
        };
        return Err(anyhow::Error::new(RateLimited { message, retry_after }));
    }

    if status == StatusCode::NOT_ACCEPTABLE {
        let base = "OpenSubtitles daily download limit reached";
        let detail = match (msg, reset) {
            (Some(m), Some(r)) => format!("{base}: {m} (resets {r})"),
            (Some(m), None) => format!("{base}: {m}"),
            (None, Some(r)) => format!("{base} (resets {r})"),
            (None, None) => base.to_string(),
        };
        return Err(anyhow::Error::new(QuotaReached(detail)));
    }

    match msg {
        Some(m) => bail!("{prefix} (HTTP {}): {m}", status.as_u16()),
        None => bail!("{prefix} (HTTP {})", status.as_u16()),
    }
}

async fn build_search_params(
    cfg: &Subtitles,
    target: &SearchTarget,
    languages: Option<&[String]>,
    query: Option<&str>,
) -> Vec<(&'static str, String)> {
    let mut map: BTreeMap<&'static str, String> = BTreeMap::new();

    let mut langs: Vec<String> = match languages {
        Some(explicit) if !explicit.is_empty() => {
            explicit.iter().map(|s| s.trim().to_ascii_lowercase().replace('_', "-")).filter(|s| !s.is_empty()).collect()
        },
        _ => cfg.normalized_languages(),
    };
    if langs.is_empty() {
        langs.push("en".into());
    }
    langs.sort();
    langs.dedup();
    map.insert("languages", langs.join(","));

    let is_show = target.kind == "show";
    map.insert("type", if is_show { "episode" } else { "movie" }.into());

    if is_show {
        if let Some(s) = target.season {
            map.insert("season_number", s.to_string());
        }
        if let Some(e) = target.episode {
            map.insert("episode_number", e.to_string());
        }
    }

    let custom_query = query.map(str::trim).filter(|s| !s.is_empty());
    if let Some(q) = custom_query {
        map.insert("query", q.to_string());
    } else {
        let hash_path = target.path.clone();
        if let Ok(Ok(Some(hash))) = tokio::task::spawn_blocking(move || movie_hash(&hash_path)).await {
            map.insert("moviehash", hash);
        }

        let tmdb_id = target
            .provider
            .as_deref()
            .filter(|p| *p == "tmdb")
            .and_then(|_| target.provider_id.as_deref())
            .and_then(|id| id.trim().parse::<i64>().ok())
            .filter(|&id| id > 0);

        if let Some(id) = tmdb_id {
            map.insert(if is_show { "parent_tmdb_id" } else { "tmdb_id" }, id.to_string());
        } else {
            map.insert("query", target.title.clone());
            if !is_show && let Some(year) = target.year {
                map.insert("year", year.to_string());
            }
        }
    }

    map.into_iter().collect()
}

#[cfg_attr(not(feature = "torrent"), allow(dead_code))]
fn pick_auto_download_candidate(candidates: &[SubtitleCandidate]) -> Option<&SubtitleCandidate> {
    candidates.iter().find(|c| !c.foreign_parts_only)
}

fn sort_candidates(candidates: &mut [SubtitleCandidate]) {
    candidates.sort_by_key(|c| {
        (
            !c.moviehash_match,
            c.foreign_parts_only,
            c.hearing_impaired,
            c.ai_translated || c.machine_translated,
            !c.from_trusted,
            std::cmp::Reverse(c.download_count),
        )
    });
}

/// Computes the 64-bit OpenSubtitles hash (OSHash) from the file length plus the first and last
/// 64 KiB of the file interpreted as little-endian `u64` words.
pub fn movie_hash(path: &Path) -> std::io::Result<Option<String>> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    if len < MIN_HASH_FILE_BYTES {
        return Ok(None);
    }

    let mut hash = len;
    let mut buf = [0u8; HASH_CHUNK_BYTES];

    file.read_exact(&mut buf)?;
    for chunk in buf.chunks_exact(8) {
        hash = hash.wrapping_add(u64::from_le_bytes(chunk.try_into().unwrap()));
    }

    file.seek(SeekFrom::Start(len - HASH_CHUNK_BYTES as u64))?;
    file.read_exact(&mut buf)?;
    for chunk in buf.chunks_exact(8) {
        hash = hash.wrapping_add(u64::from_le_bytes(chunk.try_into().unwrap()));
    }

    Ok(Some(format!("{hash:016x}")))
}

#[cfg_attr(not(feature = "torrent"), allow(dead_code))]
pub fn same_language(wanted: &str, track: &str) -> bool {
    let (w_primary, w_subtag) = normalize_language(wanted);
    let (t_primary, t_subtag) = normalize_language(track);
    if w_primary != t_primary {
        return false;
    }
    match (w_subtag, t_subtag) {
        (Some(w), Some(t)) => w == t,
        _ => true,
    }
}

#[cfg_attr(not(feature = "torrent"), allow(dead_code))]
fn normalize_language(raw: &str) -> (String, Option<String>) {
    let clean = raw.trim().to_ascii_lowercase().replace('_', "-");
    let mut parts = clean.splitn(2, '-');
    let primary = parts.next().unwrap_or("");
    let primary = iso639_2_to_1(primary).unwrap_or(primary).to_string();
    let subtag = parts.next().map(|s| s.trim_matches('-')).filter(|s| !s.is_empty()).map(str::to_string);
    (primary, subtag)
}

#[cfg_attr(not(feature = "torrent"), allow(dead_code))]
fn iso639_2_to_1(code: &str) -> Option<&'static str> {
    Some(match code {
        "aar" => "aa",
        "abk" => "ab",
        "ave" => "ae",
        "afr" => "af",
        "aka" => "ak",
        "amh" => "am",
        "arg" => "an",
        "ara" => "ar",
        "asm" => "as",
        "ava" => "av",
        "aym" => "ay",
        "aze" => "az",
        "bak" => "ba",
        "bel" => "be",
        "bul" => "bg",
        "bih" => "bh",
        "bis" => "bi",
        "bam" => "bm",
        "ben" => "bn",
        "bod" | "tib" => "bo",
        "bre" => "br",
        "bos" => "bs",
        "cat" => "ca",
        "che" => "ce",
        "cha" => "ch",
        "cos" => "co",
        "cre" => "cr",
        "ces" | "cze" => "cs",
        "chu" => "cu",
        "chv" => "cv",
        "cym" | "wel" => "cy",
        "dan" => "da",
        "deu" | "ger" => "de",
        "div" => "dv",
        "dzo" => "dz",
        "ewe" => "ee",
        "ell" | "gre" => "el",
        "eng" => "en",
        "epo" => "eo",
        "spa" => "es",
        "est" => "et",
        "eus" | "baq" => "eu",
        "fas" | "per" => "fa",
        "ful" => "ff",
        "fin" => "fi",
        "fij" => "fj",
        "fao" => "fo",
        "fra" | "fre" => "fr",
        "fry" => "fy",
        "gle" => "ga",
        "gla" => "gd",
        "glg" => "gl",
        "grn" => "gn",
        "guj" => "gu",
        "glv" => "gv",
        "hau" => "ha",
        "heb" => "he",
        "hin" => "hi",
        "hmo" => "ho",
        "hrv" | "scr" => "hr",
        "hat" => "ht",
        "hun" => "hu",
        "hye" | "arm" => "hy",
        "her" => "hz",
        "ina" => "ia",
        "ind" => "id",
        "ile" => "ie",
        "ibo" => "ig",
        "iii" => "ii",
        "ipk" => "ik",
        "ido" => "io",
        "isl" | "ice" => "is",
        "ita" => "it",
        "iku" => "iu",
        "jpn" => "ja",
        "jav" => "jv",
        "kat" | "geo" => "ka",
        "kon" => "kg",
        "kik" => "ki",
        "kua" => "kj",
        "kaz" => "kk",
        "kal" => "kl",
        "khm" => "km",
        "kan" => "kn",
        "kor" => "ko",
        "kau" => "kr",
        "kas" => "ks",
        "kur" => "ku",
        "kom" => "kv",
        "cor" => "kw",
        "kir" => "ky",
        "lat" => "la",
        "ltz" => "lb",
        "lug" => "lg",
        "lim" => "li",
        "lin" => "ln",
        "lao" => "lo",
        "lit" => "lt",
        "lub" => "lu",
        "lav" => "lv",
        "mlg" => "mg",
        "mah" => "mh",
        "mri" | "mao" => "mi",
        "mkd" | "mac" => "mk",
        "mal" => "ml",
        "mon" => "mn",
        "mar" => "mr",
        "msa" | "may" => "ms",
        "mlt" => "mt",
        "mya" | "bur" => "my",
        "nau" => "na",
        "nob" => "nb",
        "nde" => "nd",
        "nep" => "ne",
        "ndo" => "ng",
        "nld" | "dut" => "nl",
        "nno" => "nn",
        "nor" => "no",
        "nbl" => "nr",
        "nav" => "nv",
        "nya" => "ny",
        "oci" => "oc",
        "oji" => "oj",
        "orm" => "om",
        "ori" => "or",
        "oss" => "os",
        "pan" => "pa",
        "pli" => "pi",
        "pol" => "pl",
        "pus" => "ps",
        "por" => "pt",
        "que" => "qu",
        "roh" => "rm",
        "run" => "rn",
        "ron" | "rum" => "ro",
        "rus" => "ru",
        "kin" => "rw",
        "san" => "sa",
        "srd" => "sc",
        "snd" => "sd",
        "sme" => "se",
        "sag" => "sg",
        "sin" => "si",
        "slk" | "slo" => "sk",
        "slv" => "sl",
        "smo" => "sm",
        "sna" => "sn",
        "som" => "so",
        "sqi" | "alb" => "sq",
        "srp" | "scc" => "sr",
        "ssw" => "ss",
        "sot" => "st",
        "sun" => "su",
        "swe" => "sv",
        "swa" => "sw",
        "tam" => "ta",
        "tel" => "te",
        "tgk" => "tg",
        "tha" => "th",
        "tir" => "ti",
        "tuk" => "tk",
        "tgl" => "tl",
        "tsn" => "tn",
        "ton" => "to",
        "tur" => "tr",
        "tso" => "ts",
        "tat" => "tt",
        "twi" => "tw",
        "tah" => "ty",
        "uig" => "ug",
        "ukr" => "uk",
        "urd" => "ur",
        "uzb" => "uz",
        "ven" => "ve",
        "vie" => "vi",
        "vol" => "vo",
        "wln" => "wa",
        "wol" => "wo",
        "xho" => "xh",
        "yid" => "yi",
        "yor" => "yo",
        "zha" => "za",
        "zho" | "chi" => "zh",
        "zul" => "zu",
        _ => return None,
    })
}

#[derive(Deserialize)]
struct LoginResponse {
    token: String,
    base_url: Option<String>,
}

#[derive(Deserialize)]
struct SearchResponse {
    #[serde(default)]
    data: Vec<SubtitleItem>,
}

#[derive(Deserialize)]
struct SubtitleItem {
    #[serde(default)]
    attributes: SubtitleAttributes,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SubtitleAttributes {
    language: Option<String>,
    download_count: i64,
    hearing_impaired: bool,
    foreign_parts_only: bool,
    ai_translated: bool,
    machine_translated: bool,
    from_trusted: Option<bool>,
    fps: Option<f64>,
    release: Option<String>,
    uploader: Option<Uploader>,
    moviehash_match: Option<bool>,
    files: Vec<SubtitleFile>,
}

#[derive(Deserialize)]
struct Uploader {
    name: Option<String>,
}

#[derive(Deserialize)]
struct SubtitleFile {
    file_id: i64,
    file_name: Option<String>,
}

#[derive(Deserialize)]
struct DownloadResponse {
    link: String,
    file_name: Option<String>,
    remaining: Option<i64>,
    reset_time: Option<String>,
}

#[derive(Deserialize)]
struct ErrorBody {
    message: Option<String>,
    reset_time: Option<String>,
    reset_time_utc: Option<String>,
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::extract::{Query as HttpQuery, State};
    use axum::http::HeaderMap;
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use serde_json::{Value, json};
    use tokio::net::TcpListener;

    use super::*;

    #[test]
    fn movie_hash_matches_reference_and_skips_small_files() {
        let dir = std::env::temp_dir().join(format!("cobia-oshash-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let small = dir.join("small.mkv");
        std::fs::write(&small, vec![0xAA; MIN_HASH_FILE_BYTES as usize - 1]).unwrap();
        assert_eq!(movie_hash(&small).unwrap(), None);

        // 131,072 bytes: first 64 KiB filled with 1 (u64 LE = 1), last 64 KiB filled with 2 (u64 LE
        // = 2).
        let exact = dir.join("exact.mkv");
        let mut buf = Vec::with_capacity(MIN_HASH_FILE_BYTES as usize);
        for _ in 0..8192 {
            buf.extend_from_slice(&1u64.to_le_bytes());
        }
        for _ in 0..8192 {
            buf.extend_from_slice(&2u64.to_le_bytes());
        }
        std::fs::write(&exact, &buf).unwrap();

        let expected =
            (MIN_HASH_FILE_BYTES).wrapping_add(8192u64.wrapping_mul(1)).wrapping_add(8192u64.wrapping_mul(2));
        assert_eq!(movie_hash(&exact).unwrap(), Some(format!("{expected:016x}")));

        // Overlap case where file size is between 128 KiB and 256 KiB.
        let mid = dir.join("mid.mkv");
        let mut mid_buf = vec![0u8; MIN_HASH_FILE_BYTES as usize + 16];
        mid_buf[0..8].copy_from_slice(&5u64.to_le_bytes());
        let len = mid_buf.len();
        mid_buf[len - 8..].copy_from_slice(&7u64.to_le_bytes());
        std::fs::write(&mid, &mid_buf).unwrap();
        assert_eq!(movie_hash(&mid).unwrap(), Some(format!("{:016x}", (len as u64) + 5 + 7)));

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ranking_prefers_hash_match_full_non_hi_human_trusted_popular() {
        let base = |id: i64| SubtitleCandidate {
            file_id: id,
            file_name: format!("{id}.srt"),
            language: "en".into(),
            release: None,
            fps: None,
            download_count: 10,
            hearing_impaired: false,
            foreign_parts_only: false,
            ai_translated: false,
            machine_translated: false,
            from_trusted: false,
            moviehash_match: false,
            uploader: None,
        };

        let mut list = vec![
            SubtitleCandidate { foreign_parts_only: true, download_count: 9999, ..base(1) },
            SubtitleCandidate { ai_translated: true, ..base(2) },
            SubtitleCandidate { hearing_impaired: true, ..base(3) },
            SubtitleCandidate { from_trusted: true, download_count: 50, ..base(4) },
            SubtitleCandidate { from_trusted: true, download_count: 500, ..base(5) },
            SubtitleCandidate { moviehash_match: true, ..base(6) },
        ];
        sort_candidates(&mut list);
        let ids: Vec<_> = list.into_iter().map(|c| c.file_id).collect();
        assert_eq!(ids, vec![6, 5, 4, 2, 3, 1]);
    }

    #[test]
    fn auto_download_skips_forced_only_candidates() {
        let base = |id: i64, foreign_parts_only: bool| SubtitleCandidate {
            file_id: id,
            file_name: format!("{id}.srt"),
            language: "en".into(),
            release: None,
            fps: None,
            download_count: 10,
            hearing_impaired: false,
            foreign_parts_only,
            ai_translated: false,
            machine_translated: false,
            from_trusted: false,
            moviehash_match: false,
            uploader: None,
        };

        assert!(pick_auto_download_candidate(&[]).is_none());

        let forced_only = vec![SubtitleCandidate { moviehash_match: true, ..base(1, true) }, base(2, true)];
        assert!(pick_auto_download_candidate(&forced_only).is_none());

        let mixed = vec![SubtitleCandidate { moviehash_match: true, ..base(1, true) }, base(2, false), base(3, false)];
        assert_eq!(pick_auto_download_candidate(&mixed).map(|c| c.file_id), Some(2));
    }

    #[test]
    fn same_language_matches_iso_codes() {
        assert!(same_language("en", "eng"));
        assert!(same_language("pt-br", "por"));
        assert!(same_language("zh-cn", "zho"));
        assert!(same_language("de", "ger"));
        assert!(!same_language("en", "fr"));

        // Regional and script subtags are respected when both sides specify them.
        assert!(same_language("pt-br", "pt_BR"));
        assert!(same_language("pt-br", "por-br"));
        assert!(!same_language("pt-br", "pt-pt"));
        assert!(!same_language("zh-cn", "zh-tw"));
        assert!(!same_language("zh-hans", "zh-hant"));
        assert!(same_language("pt", "pt-br"));
        assert!(same_language("zh", "zh-tw"));

        // Expanded ISO 639-2/T and 639-2/B mappings.
        for (two, three) in [
            ("et", "est"),
            ("lv", "lav"),
            ("lt", "lit"),
            ("bs", "bos"),
            ("mk", "mkd"),
            ("mk", "mac"),
            ("sq", "sqi"),
            ("sq", "alb"),
            ("is", "isl"),
            ("is", "ice"),
            ("bn", "ben"),
            ("ta", "tam"),
            ("te", "tel"),
            ("ur", "urd"),
            ("tl", "tgl"),
            ("eu", "eus"),
            ("eu", "baq"),
            ("gl", "glg"),
            ("cy", "cym"),
            ("cy", "wel"),
            ("ka", "kat"),
            ("ka", "geo"),
            ("hy", "hye"),
            ("hy", "arm"),
        ] {
            assert!(same_language(two, three), "{two} should match {three}");
            assert!(same_language(three, two), "{three} should match {two}");
        }
    }

    struct MockState {
        base: String,
        login_calls: AtomicUsize,
        download_calls: AtomicUsize,
        subtitles_url: tokio::sync::Mutex<Option<String>>,
        cdnhost_auth_seen: tokio::sync::Mutex<Option<bool>>,
    }

    #[tokio::test]
    async fn opensubtitles_login_search_download_retry_and_quota() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}/api/v1");
        let mock = Arc::new(MockState {
            base: base.clone(),
            login_calls: AtomicUsize::new(0),
            download_calls: AtomicUsize::new(0),
            subtitles_url: tokio::sync::Mutex::new(None),
            cdnhost_auth_seen: tokio::sync::Mutex::new(None),
        });

        let app = Router::new()
            .route(
                "/api/v1/login",
                post(|State(m): State<Arc<MockState>>, headers: HeaderMap, Json(body): Json<Value>| async move {
                    assert_eq!(headers.get("Api-Key").unwrap(), "test-key");
                    assert!(headers.get(header::USER_AGENT).unwrap().to_str().unwrap().starts_with("cobia v"));
                    assert_eq!(body["username"], "alice");
                    assert_eq!(body["password"], "secret");
                    let n = m.login_calls.fetch_add(1, Ordering::SeqCst) + 1;
                    Json(json!({ "token": format!("jwt-{n}"), "base_url": "api.opensubtitles.com" }))
                }),
            )
            .route(
                "/api/v1/subtitles",
                get(
                    |State(m): State<Arc<MockState>>,
                     headers: HeaderMap,
                     uri: axum::http::Uri,
                     HttpQuery(q): HttpQuery<HashMap<String, String>>| async move {
                        assert_eq!(headers.get("Api-Key").unwrap(), "test-key");
                        assert_eq!(headers.get(header::AUTHORIZATION).unwrap(), "Bearer jwt-1");
                        *m.subtitles_url.lock().await = Some(uri.query().unwrap_or("").to_string());
                        assert_eq!(q.get("tmdb_id").map(String::as_str), Some("603"));
                        assert_eq!(q.get("type").map(String::as_str), Some("movie"));
                        assert_eq!(q.get("languages").map(String::as_str), Some("en,es"));
                        assert!(q.contains_key("moviehash"));

                        Json(json!({
                            "data": [
                                {
                                    "attributes": {
                                        "language": "en",
                                        "download_count": 20,
                                        "hearing_impaired": true,
                                        "moviehash_match": false,
                                        "files": [{ "file_id": 100, "file_name": "Matrix.HI.srt" }]
                                    }
                                },
                                {
                                    "attributes": {
                                        "language": "en",
                                        "download_count": 5,
                                        "hearing_impaired": false,
                                        "moviehash_match": true,
                                        "from_trusted": true,
                                        "release": "The.Matrix.1999.1080p",
                                        "fps": 23.976,
                                        "uploader": { "name": "trusted_user" },
                                        "files": [{ "file_id": 200, "file_name": "Matrix.Sync.srt" }]
                                    }
                                }
                            ]
                        }))
                    },
                ),
            )
            .route(
                "/api/v1/download",
                post(|State(m): State<Arc<MockState>>, headers: HeaderMap, Json(body): Json<Value>| async move {
                    let n = m.download_calls.fetch_add(1, Ordering::SeqCst) + 1;
                    let file_id = body["file_id"].as_i64().unwrap();
                    if file_id == 999 {
                        return (
                            StatusCode::NOT_ACCEPTABLE,
                            Json(json!({ "message": "0 remaining", "reset_time": "2026-12-13T00:00:00Z" })),
                        );
                    }
                    // First attempt gets 401 so client re-authenticates and retries with jwt-2.
                    if n == 1 {
                        assert_eq!(headers.get(header::AUTHORIZATION).unwrap(), "Bearer jwt-1");
                        return (StatusCode::UNAUTHORIZED, Json(json!({ "message": "expired" })));
                    }
                    assert_eq!(headers.get(header::AUTHORIZATION).unwrap(), "Bearer jwt-2");
                    (
                        StatusCode::OK,
                        Json(json!({
                            "link": format!("{}/cdn/sub.srt", m.base),
                            "file_name": "Matrix.Sync.srt",
                            "remaining": 19,
                            "reset_time": "10 hours"
                        })),
                    )
                }),
            )
            .route(
                "/api/v1/cdn/sub.srt",
                get(|State(m): State<Arc<MockState>>, headers: HeaderMap| async move {
                    // Must NOT leak OpenSubtitles API key or JWT to the CDN URL.
                    let leaked = headers.contains_key("Api-Key") || headers.contains_key(header::AUTHORIZATION);
                    *m.cdnhost_auth_seen.lock().await = Some(leaked);
                    b"1\n00:00:01,000 --> 00:00:02,000\nCaf\xe9\n".to_vec()
                }),
            )
            .with_state(mock.clone());

        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let dir = std::env::temp_dir().join(format!("cobia-os-client-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("The Matrix (1999).mkv");
        std::fs::write(&video, vec![0x11; MIN_HASH_FILE_BYTES as usize]).unwrap();

        let service = SubtitlesService { base_override: Some(base), ..Default::default() };
        let http = reqwest::Client::new();
        let cfg = Subtitles {
            api_key: Some("test-key".into()),
            username: Some("alice".into()),
            password: Some("secret".into()),
            languages: vec!["es".into(), "en".into()],
            auto_download: false,
        };
        let target = SearchTarget {
            path: video.clone(),
            kind: "movie".into(),
            title: "The Matrix".into(),
            year: Some(1999),
            provider: Some("tmdb".into()),
            provider_id: Some("603".into()),
            season: None,
            episode: None,
        };

        let results = service.search(&http, &cfg, &target, None, None).await.unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].file_id, 200);
        assert!(results[0].moviehash_match);

        let query_str = mock.subtitles_url.lock().await.clone().unwrap();
        assert_eq!(
            query_str,
            format!("languages=en%2Ces&moviehash={}&tmdb_id=603&type=movie", movie_hash(&video).unwrap().unwrap())
        );

        let done = service
            .download(
                &http,
                &cfg,
                &DownloadRequest {
                    video_path: video.clone(),
                    file_id: 200,
                    language: "en".into(),
                    hearing_impaired: false,
                    foreign_parts_only: false,
                },
            )
            .await
            .unwrap();
        assert_eq!(done.filename, "The Matrix (1999).en.srt");
        assert_eq!(done.remaining, Some(19));
        assert_eq!(mock.login_calls.load(Ordering::SeqCst), 2);
        assert_eq!(*mock.cdnhost_auth_seen.lock().await, Some(false));
        let saved_text = std::fs::read_to_string(dir.join("The Matrix (1999).en.srt")).unwrap();
        assert!(saved_text.contains("Café"));

        let quota_err = service
            .download(
                &http,
                &cfg,
                &DownloadRequest {
                    video_path: video,
                    file_id: 999,
                    language: "en".into(),
                    hearing_impaired: false,
                    foreign_parts_only: false,
                },
            )
            .await
            .unwrap_err();
        assert!(is_quota_error(&quota_err));
        assert!(quota_err.to_string().contains("2026-12-13T00:00:00Z"));

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn parse_retry_after_handles_seconds_and_ignores_invalid() {
        let mut headers = header::HeaderMap::new();
        assert_eq!(parse_retry_after(&headers), None);

        headers.insert(header::RETRY_AFTER, "0".parse().unwrap());
        assert_eq!(parse_retry_after(&headers), Some(Duration::ZERO));

        headers.insert(header::RETRY_AFTER, " 5 ".parse().unwrap());
        assert_eq!(parse_retry_after(&headers), Some(Duration::from_secs(5)));

        headers.insert(header::RETRY_AFTER, "not-a-number".parse().unwrap());
        assert_eq!(parse_retry_after(&headers), None);
    }

    struct RateLimitMock {
        base: String,
        search_calls: AtomicUsize,
        transient_download_calls: AtomicUsize,
        persistent_429_calls: AtomicUsize,
        quota_406_calls: AtomicUsize,
    }

    #[tokio::test]
    async fn rate_limit_retries_transient_429_and_separates_from_quota() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}/api/v1");
        let mock = Arc::new(RateLimitMock {
            base: base.clone(),
            search_calls: AtomicUsize::new(0),
            transient_download_calls: AtomicUsize::new(0),
            persistent_429_calls: AtomicUsize::new(0),
            quota_406_calls: AtomicUsize::new(0),
        });

        let app = Router::new()
            .route(
                "/api/v1/subtitles",
                get(|State(m): State<Arc<RateLimitMock>>| async move {
                    let n = m.search_calls.fetch_add(1, Ordering::SeqCst) + 1;
                    if n == 1 {
                        return (
                            StatusCode::TOO_MANY_REQUESTS,
                            [(header::RETRY_AFTER, "0")],
                            Json(json!({ "message": "slow down" })),
                        );
                    }
                    if n == 2 {
                        return (
                            StatusCode::TOO_MANY_REQUESTS,
                            [(header::RETRY_AFTER, "invalid")],
                            Json(json!({ "message": "still busy" })),
                        );
                    }
                    (
                        StatusCode::OK,
                        [(header::RETRY_AFTER, "")],
                        Json(json!({
                            "data": [{
                                "attributes": {
                                    "language": "en",
                                    "download_count": 10,
                                    "files": [{ "file_id": 100, "file_name": "Ep1.srt" }]
                                }
                            }]
                        })),
                    )
                }),
            )
            .route(
                "/api/v1/download",
                post(|State(m): State<Arc<RateLimitMock>>, Json(body): Json<Value>| async move {
                    let file_id = body["file_id"].as_i64().unwrap();
                    match file_id {
                        100 => {
                            let n = m.transient_download_calls.fetch_add(1, Ordering::SeqCst) + 1;
                            if n == 1 {
                                return (
                                    StatusCode::TOO_MANY_REQUESTS,
                                    [(header::RETRY_AFTER, "0")],
                                    Json(json!({ "message": "burst limit" })),
                                );
                            }
                            (
                                StatusCode::OK,
                                [(header::RETRY_AFTER, "")],
                                Json(json!({
                                    "link": format!("{}/cdn/ep1.srt", m.base),
                                    "file_name": "Ep1.srt",
                                    "remaining": 18
                                })),
                            )
                        },
                        429 => {
                            m.persistent_429_calls.fetch_add(1, Ordering::SeqCst);
                            (
                                StatusCode::TOO_MANY_REQUESTS,
                                [(header::RETRY_AFTER, "0")],
                                Json(json!({ "message": "rate limited" })),
                            )
                        },
                        406 => {
                            m.quota_406_calls.fetch_add(1, Ordering::SeqCst);
                            (
                                StatusCode::NOT_ACCEPTABLE,
                                [(header::RETRY_AFTER, "")],
                                Json(json!({ "message": "0 remaining" })),
                            )
                        },
                        _ => unreachable!(),
                    }
                }),
            )
            .route("/api/v1/cdn/ep1.srt", get(|| async { "1\n00:00:01,000 --> 00:00:02,000\nHi\n" }))
            .with_state(mock.clone());

        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let dir = std::env::temp_dir().join(format!("cobia-os-429-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("Show S01E01.mkv");
        std::fs::write(&video, b"short").unwrap();

        let service = SubtitlesService {
            base_override: Some(base),
            retry_base_override: Some(Duration::from_millis(1)),
            ..Default::default()
        };
        let http = reqwest::Client::new();
        let cfg = Subtitles {
            api_key: Some("test-key".into()),
            username: None,
            password: None,
            languages: vec!["en".into()],
            auto_download: true,
        };
        let target = SearchTarget {
            path: video.clone(),
            kind: "show".into(),
            title: "Show".into(),
            year: None,
            provider: None,
            provider_id: None,
            season: Some(1),
            episode: Some(1),
        };

        let results = service.search(&http, &cfg, &target, None, None).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(mock.search_calls.load(Ordering::SeqCst), 3);

        let done = service
            .download(
                &http,
                &cfg,
                &DownloadRequest {
                    video_path: video.clone(),
                    file_id: 100,
                    language: "en".into(),
                    hearing_impaired: false,
                    foreign_parts_only: false,
                },
            )
            .await
            .unwrap();
        assert_eq!(done.filename, "Show S01E01.en.srt");
        assert_eq!(mock.transient_download_calls.load(Ordering::SeqCst), 2);

        let rl_err = service
            .download(
                &http,
                &cfg,
                &DownloadRequest {
                    video_path: video.clone(),
                    file_id: 429,
                    language: "en".into(),
                    hearing_impaired: false,
                    foreign_parts_only: false,
                },
            )
            .await
            .unwrap_err();
        assert!(!is_quota_error(&rl_err));
        assert!(rl_err.downcast_ref::<RateLimited>().is_some());
        assert_eq!(mock.persistent_429_calls.load(Ordering::SeqCst), (MAX_RATE_LIMIT_RETRIES + 1) as usize);

        let quota_err = service
            .download(
                &http,
                &cfg,
                &DownloadRequest {
                    video_path: video,
                    file_id: 406,
                    language: "en".into(),
                    hearing_impaired: false,
                    foreign_parts_only: false,
                },
            )
            .await
            .unwrap_err();
        assert!(is_quota_error(&quota_err));
        assert_eq!(mock.quota_406_calls.load(Ordering::SeqCst), 1);

        std::fs::remove_dir_all(dir).unwrap();
    }
}
