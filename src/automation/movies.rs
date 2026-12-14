// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use anyhow::{Context, bail};
use regex::Regex;
use sqlx::{SqliteConnection, SqlitePool};

use super::profile::Rules;
use super::sources::{Release, Sources};
use super::{Grab, grab, naming, release, series};
use crate::config::Provider;
use crate::db::now;
use crate::metadata::{Details, ItemKind};
use crate::state::AppState;

#[derive(sqlx::FromRow)]
pub struct Movie {
    pub id: i64,
    pub library: String,
    pub path: String,
    pub title: String,
    pub poster: Option<String>,
    pub provider: String,
    pub provider_id: String,
    pub year: Option<i64>,
    aliases: String,
}

pub async fn get(state: &AppState, id: i64) -> anyhow::Result<Movie> {
    Ok(sqlx::query_as(
        "SELECT id, library, path, title, poster, provider, provider_id, year, aliases FROM movies WHERE id = ?",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?)
}

pub struct NewMovie {
    library: String,
    path: String,
    provider: Provider,
    provider_id: String,
    details: Details,
}

impl NewMovie {
    pub async fn prepare(state: &AppState, library: &str, provider: Provider, id: &str) -> anyhow::Result<Self> {
        let config = state.config.current();
        let target = config.library(library).context("no such library")?;
        if target.metadata_provider != Some(provider) {
            bail!("{library} doesn't use the movie's metadata provider");
        }
        let provider_id: i64 = id.parse().context("movie provider IDs are positive integers")?;
        if provider_id <= 0 || provider_id.to_string() != id {
            bail!("invalid movie provider ID");
        }

        let details = state.metadata.details(state, provider, ItemKind::Movie, id, &Default::default()).await?;
        let folder = naming::sanitize(&details.title);
        let folder = folder.trim_start_matches(|c: char| c == '.' || c.is_whitespace()).trim_end();
        if folder.is_empty() {
            bail!("the movie has no usable title");
        }
        let folder = match details.year {
            Some(year) => format!("{folder} ({year})"),
            None => folder.to_string(),
        };
        let path = target.resolved_path(state.config.config_dir())?.join(folder).to_string_lossy().into_owned();
        Ok(Self { library: library.into(), path, provider, provider_id: id.into(), details })
    }

    pub async fn enqueue(&self, db: &mut SqliteConnection) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO movies (library, path, provider, provider_id, title, year, poster, aliases, next_search)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(library, provider, provider_id) DO NOTHING",
        )
        .bind(&self.library)
        .bind(&self.path)
        .bind(self.provider.as_str())
        .bind(&self.provider_id)
        .bind(&self.details.title)
        .bind(self.details.year)
        .bind(&self.details.poster)
        .bind(serde_json::to_string(&self.details.aliases)?)
        .bind(now())
        .execute(db)
        .await?;
        Ok(())
    }
}

pub async fn item_id(db: &SqlitePool, library: &str, provider: &str, provider_id: &str) -> anyhow::Result<Option<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT i.id FROM items i WHERE i.kind = 'movie' AND i.library = ?1
           AND ((i.provider = ?2 AND i.provider_id = ?3) OR EXISTS (
               SELECT 1 FROM movies m JOIN downloads d ON d.movie_id = m.id
               WHERE m.library = ?1 AND m.provider = ?2 AND m.provider_id = ?3 AND m.path = i.path
                 AND d.import_state IN ('done', 'partial')))
         LIMIT 1",
    )
    .bind(library)
    .bind(provider)
    .bind(provider_id)
    .fetch_optional(db)
    .await?)
}

static EXTRA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:s\d{1,3}(?:e\d{1,4})?|e\d{1,4}|ep\d{1,4}|\d{1,3}x\d{1,4}|season|episodes?|specials?|ova|batch|complete|collection|trailer|teaser|sample)\b").unwrap()
});

static TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:480|576|720|1080|1440|2160)[pi]|4k|uhd|web|webdl|webrip|blu ray|bluray|bd|bdrip|bdremux|dvd|dvdrip|remux|x26[45]|h26[45]|hevc|av1|proper|repack)\b").unwrap()
});

fn matches(title: &str, year: Option<i64>, require_year: bool, candidate: &str) -> bool {
    let Some(rest) = release::after_title(candidate, title) else { return false };
    let (first, tail) = rest.split_once(' ').unwrap_or((rest, ""));
    let release_year = first.parse::<i64>().ok().filter(|y| (1888..=2200).contains(y));
    if let Some(year) = year {
        match release_year {
            Some(actual) if actual != year => return false,
            None if require_year => return false,
            _ => {},
        }
    }

    let rest = if release_year.is_some() { tail } else { rest };
    (rest.is_empty() || TAG.is_match(rest)) && !EXTRA.is_match(rest)
}

async fn find_release(state: &Arc<AppState>, movie: &Movie) -> anyhow::Result<()> {
    let config = state.config.current();
    let Some(library) = config.library(&movie.library).filter(|l| l.managed) else { return Ok(()) };
    let profile = library
        .profile
        .as_deref()
        .and_then(|name| config.profile(name))
        .or(config.profiles.first())
        .cloned()
        .unwrap_or_default();
    let rules = Rules::new(&profile, &[]);
    let mut titles = vec![movie.title.clone()];
    for alias in series::list(&movie.aliases) {
        if !titles.iter().any(|t| t.eq_ignore_ascii_case(&alias)) && !alias.trim().is_empty() {
            titles.push(alias);
        }
    }
    let names: Vec<_> = titles.iter().map(|t| release::normalize(t)).collect();
    let sources = &state.automation.sources;
    let mut tasks = Vec::new();
    for source in config.sources.iter().filter(|s| s.enabled) {
        let queries: Vec<_> =
            if Sources::can_search(source) { titles.iter().take(2).map(Some).collect() } else { vec![None] };
        for query in queries {
            tasks.push(async move {
                match query {
                    Some(query) => sources.search(source, query).await,
                    None => sources.feed(source).await,
                }
            });
        }
    }

    let mut candidates: Vec<(i64, Release)> = Vec::new();
    for result in futures::future::join_all(tasks).await {
        let releases = match result {
            Ok(releases) => releases,
            Err(error) => {
                tracing::warn!("searching for movie {}: {error:#}", movie.id);
                continue;
            },
        };
        for r in releases {
            let candidate = release::normalized_name(&r.title);
            if names.iter().any(|t| matches(t, movie.year, movie.provider == "tmdb", &candidate)) {
                let verdict = rules.judge_movie(&r, &release::attributes(&r.title));
                if verdict.accepted && verdict.warnings.is_empty() {
                    candidates.push((verdict.score, r));
                }
            }
        }
    }
    candidates.sort_by(|(a, r), (b, s)| b.cmp(a).then(s.seeders.cmp(&r.seeders)));
    let mut tried = HashSet::new();
    for (_, release) in candidates {
        if !tried.insert(release.info_hash.clone().unwrap_or_else(|| release.link.clone())) {
            continue;
        }
        match grab(
            state,
            Grab {
                release,
                movie_id: Some(movie.id),
                series_id: None,
                episodes: Vec::new(),
                requested_by: None,
                target_library: None,
                media_kind: None,
                media_title: None,
                media_poster: None,
            },
        )
        .await
        {
            Ok(_) => break,
            Err(error) => tracing::debug!("grabbing movie {}: {error:#}", movie.id),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_releases_match_the_title_and_year_without_grabbing_episodes_or_sequels() {
        let hit = |name| matches("quiet forest", Some(2024), true, &release::normalized_name(name));
        assert!(hit("Quiet.Forest.2024.1080p.WEB-DL"));
        assert!(hit("[Group] Quiet Forest (2024) Blu-ray"));
        assert!(!hit("Quiet Forest 2014 1080p"));
        assert!(!hit("Quiet Forest 1080p"));
        assert!(!hit("Quiet Forest 2024 S01E01 1080p"));
        assert!(!hit("Quiet Forest 2024 1080p Season 1"));
        assert!(!hit("Quiet Forest 2024 1080p Trailer"));
        assert!(!hit("Quiet Forest II 2024 1080p"));
        assert!(matches("quiet forest", Some(2024), false, "quiet forest 1080p"));
        assert!(!matches("quiet forest", Some(2024), false, "quiet forest 01 1080p"));
    }

    #[tokio::test]
    async fn a_movie_uses_the_imported_path_when_provider_metadata_is_still_pending() {
        let dir = std::env::temp_dir().join(format!("ts-movie-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::db::open(&dir.join("test.db")).await.unwrap();

        let movie = NewMovie {
            library: "Films".into(),
            path: "/films/Quiet Forest (2024)".into(),
            provider: Provider::Tmdb,
            provider_id: "123".into(),
            details: Details { title: "Quiet Forest".into(), year: Some(2024), ..Default::default() },
        };
        let mut conn = db.acquire().await.unwrap();
        movie.enqueue(&mut conn).await.unwrap();
        movie.enqueue(&mut conn).await.unwrap();
        drop(conn);
        let movie_id: i64 = sqlx::query_scalar("SELECT id FROM movies").fetch_one(&db).await.unwrap();
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM movies").fetch_one(&db).await.unwrap(), 1);
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO items (library, kind, path, folder_title, title, sort_title, added_at, updated_at)
             VALUES ('Films', 'movie', ?, 'Quiet Forest', 'Quiet Forest', 'quiet forest', 1, 1) RETURNING id",
        )
        .bind(&movie.path)
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(item_id(&db, "Films", "tmdb", "123").await.unwrap(), None);
        sqlx::query(
            "INSERT INTO downloads (name, movie_id, link, save_path, added_at, import_state)
             VALUES ('Quiet Forest', ?, 'local test', '/downloads', 1, 'done')",
        )
        .bind(movie_id)
        .execute(&db)
        .await
        .unwrap();
        assert_eq!(item_id(&db, "Films", "tmdb", "123").await.unwrap(), Some(id));
        assert_eq!(item_id(&db, "TV", "tmdb", "123").await.unwrap(), None);
        db.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }
}

pub async fn search_due(state: &Arc<AppState>) -> anyhow::Result<()> {
    let config = state.config.current();
    if !config.sources.iter().any(|s| s.enabled) {
        return Ok(());
    }
    let libraries: Vec<_> = config.libraries.iter().filter(|l| l.managed).map(|l| &l.name).collect();
    let due: Vec<Movie> = sqlx::query_as(
        "SELECT m.id, m.library, m.path, m.title, m.poster, m.provider, m.provider_id, m.year, m.aliases FROM movies m
         WHERE m.next_search <= ?1 AND m.library IN (SELECT value FROM json_each(?2))
           AND NOT EXISTS (SELECT 1 FROM downloads d WHERE d.movie_id = m.id AND d.state NOT IN ('failed', 'removed'))
           AND NOT EXISTS (
               SELECT 1 FROM items i WHERE i.kind = 'movie' AND i.library = m.library
                 AND ((i.provider = m.provider AND i.provider_id = m.provider_id) OR
                     (i.path = m.path AND EXISTS (SELECT 1 FROM downloads d WHERE d.movie_id = m.id
                                                  AND d.import_state IN ('done', 'partial'))))
           )
         ORDER BY m.next_search LIMIT 5",
    )
    .bind(now())
    .bind(serde_json::to_string(&libraries)?)
    .fetch_all(&state.db)
    .await?;

    for movie in due {
        if let Err(error) = find_release(state, &movie).await {
            tracing::warn!("searching for movie {}: {error:#}", movie.id);
        }
        let wait = config.automation.rss_interval.as_secs().max(300) as i64;
        sqlx::query("UPDATE movies SET next_search = ? WHERE id = ?")
            .bind(now() + wait)
            .bind(movie.id)
            .execute(&state.db)
            .await?;
    }
    Ok(())
}
