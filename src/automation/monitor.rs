// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{Grab, ShowSearch, choose, series, show_search};
use crate::config::{RetryStep, Span};
use crate::db::now;
use crate::events::Event;
use crate::notifications;
use crate::state::AppState;

pub fn next_search(air_at: Option<i64>, wanted_at: i64, now: i64, steps: &[RetryStep]) -> Option<i64> {
    let window = steps.iter().map(|s| s.until.as_secs() as i64).max().unwrap_or(0);
    let fresh = air_at.is_some_and(|a| wanted_at - a < window);
    let backfill = [RetryStep { every: Span(Duration::from_secs(86400)), until: Span(Duration::from_secs(7 * 86400)) }];
    let (base, steps) = if fresh { (air_at.unwrap(), steps) } else { (wanted_at, &backfill[..]) };
    let elapsed = now - base;
    steps.iter().find(|s| elapsed < s.until.as_secs() as i64).map(|s| now + s.every.as_secs() as i64)
}

const IMPORT_GRACE: i64 = 10 * 60;

async fn sync_states(db: &sqlx::SqlitePool, t: i64) -> anyhow::Result<()> {
    let have = "EXISTS (SELECT 1 FROM media m JOIN items i ON i.id = m.item_id JOIN series s ON s.path = i.path
                 WHERE s.id = episodes.series_id AND m.season = episodes.season
                   AND episodes.episode BETWEEN m.episode AND COALESCE(m.episode_end, m.episode))";

    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE episodes SET state = 'done', next_search = NULL WHERE state != 'done' AND {have}"
    )))
    .execute(db)
    .await?;

    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE episodes SET state = 'idle'
         WHERE state = 'done' AND NOT {have}
           AND NOT EXISTS (SELECT 1 FROM downloads d WHERE d.id = episodes.download_id AND d.imported_at IS NOT NULL AND d.imported_at > ?)"
    )))
    .bind(t - IMPORT_GRACE)
    .execute(db)
    .await?;

    sqlx::query(
        "UPDATE episodes SET state = 'wanted', download_id = NULL, next_search = ?
         WHERE state = 'grabbed' AND (download_id IS NULL OR download_id IN (SELECT id FROM downloads WHERE state IN ('failed', 'removed')))",
    )
    .bind(t)
    .execute(db)
    .await?;

    sqlx::query(
        "UPDATE episodes SET state = 'wanted', wanted_at = ?1, attempts = 0,
            next_search = CASE WHEN air_at > ?1 THEN air_at WHEN aired = 1 OR air_at IS NOT NULL THEN ?1 ELSE NULL END
         WHERE state = 'idle' AND season > 0 AND series_id IN (
            SELECT id FROM series s WHERE s.monitor = 'missing'
               OR (s.monitor = 'future' AND (episodes.air_at >= s.monitored_at - 3600 OR (episodes.air_at IS NULL AND episodes.aired = 0))))",
    )
    .bind(t)
    .execute(db)
    .await?;

    sqlx::query(
        "UPDATE episodes SET next_search = CASE WHEN air_at > ?1 THEN air_at ELSE ?1 END
         WHERE state = 'wanted' AND next_search IS NULL AND (aired = 1 OR air_at IS NOT NULL)",
    )
    .bind(t)
    .execute(db)
    .await?;

    Ok(())
}

const ANNOUNCE_WITHIN: i64 = 6 * 3600;

async fn announce_aired(state: &AppState) -> anyhow::Result<()> {
    let t = now();

    let fresh: Vec<(i64, i64, i64, Option<String>)> = sqlx::query_as(
        "SELECT e.series_id, e.season, e.episode, e.title FROM episodes e JOIN series s ON s.id = e.series_id
         WHERE e.announced_at IS NULL AND e.season > 0 AND s.monitor != 'none' AND e.air_at BETWEEN ?1 - ?2 AND ?1
         ORDER BY e.series_id, e.season, e.episode",
    )
    .bind(t)
    .bind(ANNOUNCE_WITHIN)
    .fetch_all(&state.db)
    .await?;

    sqlx::query("UPDATE episodes SET announced_at = ?1 WHERE announced_at IS NULL AND (aired = 1 OR air_at <= ?1)")
        .bind(t)
        .execute(&state.db)
        .await?;

    let mut shows: Vec<(i64, Vec<(u32, u32)>, Option<String>)> = Vec::new();

    for (series_id, season, episode, title) in fresh {
        match shows.last_mut() {
            Some((id, eps, _)) if *id == series_id => eps.push((season as u32, episode as u32)),
            _ => shows.push((series_id, vec![(season as u32, episode as u32)], title)),
        }
    }

    for (series_id, episodes, title) in shows {
        let show = series::get(state, series_id).await?;
        let item_id = series::item_id(state, &show.path).await?;
        let label = notifications::episodes_label(&episodes);
        let one = episodes.len() == 1;

        let image = match item_id {
            Some(id) => series::art(state, id, "poster").await?.or(show.poster),
            None => show.poster,
        };

        let body = match (one, title) {
            (true, Some(t)) => format!("{label} · {t}"),
            _ => label,
        };

        let users = notifications::who_can_see(state, &show.library).await;

        notifications::send(
            state,
            &users,
            notifications::New {
                kind: "aired",
                priority: true,
                title: format!("New {} of {} aired", if one { "episode" } else { "episodes" }, show.title),
                body: Some(body),
                image,
                link: Some(item_id.map(|id| format!("/title/{id}")).unwrap_or_else(|| "/calendar".into())),
                ..Default::default()
            },
        )
        .await;
    }

    Ok(())
}

const SCHEDULE_RETRY: i64 = 3600;

async fn due_schedules(db: &sqlx::SqlitePool, t: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM series WHERE provider_id IS NOT NULL
           AND (schedule_failed_at IS NULL OR schedule_failed_at <= ?1 - ?2)
           AND (schedule_at IS NULL OR (monitor != 'none'
            AND ((COALESCE(status, 'airing') IN ('airing', 'upcoming', 'hiatus') AND schedule_at < ?1 - 12 * 3600)
                OR schedule_at < ?1 - 7 * 86400)))
         ORDER BY COALESCE(schedule_failed_at, schedule_at), id LIMIT 3",
    )
    .bind(t)
    .bind(SCHEDULE_RETRY)
    .fetch_all(db)
    .await
}

async fn refresh_schedules(state: &Arc<AppState>) -> anyhow::Result<()> {
    for id in due_schedules(&state.db, now()).await? {
        if let Err(e) = series::refresh_schedule(state, id).await {
            tracing::warn!("refreshing the schedule of show {id}: {e:#}");
        }
    }

    Ok(())
}

#[derive(sqlx::FromRow)]
struct Due {
    series_id: i64,
    season: i64,
    episode: i64,
    air_at: Option<i64>,
    wanted_at: Option<i64>,
}

async fn grab_picks(
    state: &Arc<AppState>,
    series_id: i64,
    picks: Vec<(super::Candidate, Vec<(u32, u32)>)>,
) -> HashSet<(u32, u32)> {
    let mut got = HashSet::new();

    for (candidate, episodes) in picks {
        let title = candidate.release.title.clone();

        if got.iter().any(|e| episodes.contains(e)) {
            continue;
        }

        match super::grab(
            state,
            Grab {
                release: candidate.release,
                series_id: Some(series_id),
                movie_id: None,
                episodes: episodes.clone(),
                requested_by: None,
                target_library: None,
                media_kind: None,
                media_title: None,
                media_poster: None,
            },
        )
        .await
        {
            Ok(_) => got.extend(episodes),
            Err(e) => tracing::warn!("couldn't download {title}: {e:#}"),
        }
    }

    got
}

async fn due_episodes(db: &sqlx::SqlitePool, t: i64) -> sqlx::Result<Vec<Due>> {
    sqlx::query_as(
        "SELECT e.series_id, e.season, e.episode, e.air_at, e.wanted_at FROM episodes e JOIN series s ON s.id = e.series_id
         WHERE e.state = 'wanted' AND e.next_search <= ?1 AND s.monitor != 'none'
           AND (e.aired = 1 OR (e.air_at IS NOT NULL AND e.air_at <= ?1))
         ORDER BY e.next_search LIMIT 60",
    )
    .bind(t)
    .fetch_all(db)
    .await
}

async fn run_searches(state: &Arc<AppState>) -> anyhow::Result<()> {
    let t = now();

    let due = due_episodes(&state.db, t).await?;

    if due.is_empty() {
        return Ok(());
    }

    let config = state.config.current();
    let mut groups: HashMap<(i64, i64), Vec<Due>> = HashMap::new();

    for d in due {
        groups.entry((d.series_id, d.season)).or_default().push(d);
    }

    for ((series_id, season), eps) in groups {
        let numbers: Vec<u32> = eps.iter().map(|e| e.episode as u32).collect();
        let wanted: HashSet<(u32, u32)> = numbers.iter().map(|e| (season as u32, *e)).collect();

        let got =
            match super::search(state, series_id, season as u32, if numbers.len() == 1 { &numbers } else { &[] }, None)
                .await
            {
                Ok(candidates) => Some(grab_picks(state, series_id, choose(&candidates, &wanted)).await),
                Err(e) => {
                    tracing::warn!("searching for show {series_id} season {season}: {e:#}");
                    None
                },
            };

        record_search_result(&state.db, &eps, got.as_ref(), now(), &config.automation.retry).await?;

        state.events.send(Event::SeriesChanged { series_id });
    }

    Ok(())
}

const SEARCH_FAILURE_RETRY: i64 = 300;

async fn record_search_result(
    db: &sqlx::SqlitePool,
    episodes: &[Due],
    got: Option<&HashSet<(u32, u32)>>,
    t: i64,
    steps: &[RetryStep],
) -> sqlx::Result<()> {
    for e in episodes {
        if got.is_some_and(|got| got.contains(&(e.season as u32, e.episode as u32))) {
            continue;
        }

        let searched_at = got.map(|_| t);
        let next = match searched_at {
            Some(t) => next_search(e.air_at, e.wanted_at.unwrap_or(t), t, steps),
            None => Some(t + SEARCH_FAILURE_RETRY),
        };

        sqlx::query(
            "UPDATE episodes SET attempts = attempts + (?1 IS NOT NULL),
                searched_at = COALESCE(?1, searched_at), next_search = ?2,
                state = CASE WHEN ?2 IS NULL THEN 'missing' ELSE state END
             WHERE series_id = ?3 AND season = ?4 AND episode = ?5 AND state = 'wanted'
               AND air_at IS ?6 AND next_search <= ?7",
        )
        .bind(searched_at)
        .bind(next)
        .bind(e.series_id)
        .bind(e.season)
        .bind(e.episode)
        .bind(e.air_at)
        .bind(t)
        .execute(db)
        .await?;
    }

    Ok(())
}

async fn rss_sync(state: &Arc<AppState>) -> anyhow::Result<()> {
    let config = state.config.current();

    let waiting: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT e.series_id, e.season, e.episode FROM episodes e JOIN series s ON s.id = e.series_id
         WHERE e.state IN ('wanted', 'missing') AND s.monitor != 'none'
           AND (e.aired = 1 OR (e.air_at IS NOT NULL AND e.air_at <= ?))",
    )
    .bind(now() + 3600)
    .fetch_all(&state.db)
    .await?;

    if waiting.is_empty() {
        return Ok(());
    }

    let mut wanted: HashMap<i64, HashSet<(u32, u32)>> = HashMap::new();

    for (s, season, e) in waiting {
        wanted.entry(s).or_default().insert((season as u32, e as u32));
    }

    let mut shows: Vec<(i64, ShowSearch)> = Vec::new();

    for &id in wanted.keys() {
        match show_search(state, id).await {
            Ok(s) => shows.push((id, s)),
            Err(e) => tracing::debug!("show {id}: {e:#}"),
        }
    }

    let feeds = futures::future::join_all(
        config
            .sources
            .iter()
            .filter(|s| s.enabled)
            .map(|s| async move { (s.name.clone(), state.automation.sources.feed(s).await) }),
    )
    .await;

    let mut found: HashMap<i64, Vec<super::Candidate>> = HashMap::new();

    for (name, result) in feeds {
        let releases = match result {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("reading {name}'s feed: {e:#}");
                continue;
            },
        };

        for release in releases {
            for (id, show) in &shows {
                if !show.sources.iter().any(|s| s.name == name) {
                    continue;
                }

                let c = show.judge(release.clone());

                if c.episodes.iter().any(|e| wanted[id].contains(e)) {
                    found.entry(*id).or_default().push(c);
                }
            }
        }
    }

    for (id, mut candidates) in found {
        super::sort(&mut candidates);
        let got = grab_picks(state, id, choose(&candidates, &wanted[&id])).await;

        if !got.is_empty() {
            tracing::info!("found {} episode(s) of show {id} in feeds", got.len());
        }
    }

    Ok(())
}

pub fn spawn(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut last_rss: Option<Instant> = None;

        loop {
            let config = state.config.current();

            if let Err(e) = refresh_schedules(&state).await {
                tracing::warn!("schedules: {e:#}");
            }

            if let Err(e) = sync_states(&state.db, now()).await {
                tracing::error!("episode states: {e:#}");
            }

            if let Err(e) = announce_aired(&state).await {
                tracing::warn!("announcing new episodes: {e:#}");
            }

            let (shows, movies) = tokio::join!(run_searches(&state), super::movies::search_due(&state));
            if let Err(e) = shows {
                tracing::error!("searches: {e:#}");
            }

            if let Err(e) = movies {
                tracing::error!("movie searches: {e:#}");
            }

            if !config.sources.is_empty() && last_rss.is_none_or(|t| t.elapsed() >= *config.automation.rss_interval) {
                last_rss = Some(Instant::now());

                if let Err(e) = rss_sync(&state).await {
                    tracing::error!("feeds: {e:#}");
                }
            }

            let next: Option<i64> = sqlx::query_scalar("SELECT MIN(next_search) FROM episodes WHERE state = 'wanted'")
                .fetch_one(&state.db)
                .await
                .ok()
                .flatten();

            let wait = next.map(|n| (n - now()).clamp(1, 30) as u64).unwrap_or(30);

            tokio::select! {
                _ = state.automation.wake.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Automation;
    use crate::metadata::ScheduledEpisode;

    #[tokio::test]
    async fn search_failure_at_the_retry_cutoff_keeps_the_episode_wanted() {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let air = 1_000_000;
        let t = air + 8 * 86400;

        sqlx::query(
            "INSERT INTO series (id, library, path, title, monitor, added_at) VALUES (1, 'tv', 'show', 'Show', 'missing', 1)",
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO episodes (series_id, season, episode, air_at, aired, state, wanted_at, attempts, searched_at, next_search)
             VALUES (1, 1, 1, ?1, 1, 'wanted', ?1, 3, ?2 - 60, ?2)",
        )
        .bind(air)
        .bind(t)
        .execute(&db)
        .await
        .unwrap();

        let due = || vec![Due { series_id: 1, season: 1, episode: 1, air_at: Some(air), wanted_at: Some(air) }];
        let read = || {
            sqlx::query_as::<_, (String, i64, Option<i64>, Option<i64>)>(
                "SELECT state, attempts, searched_at, next_search FROM episodes",
            )
            .fetch_one(&db)
        };
        let steps = Automation::default().retry;
        let retry = t + SEARCH_FAILURE_RETRY;

        record_search_result(&db, &due(), None, t, &steps).await.unwrap();
        assert_eq!(read().await.unwrap(), ("wanted".into(), 3, Some(t - 60), Some(retry)));

        let empty = HashSet::new();
        record_search_result(&db, &due(), Some(&empty), retry - 1, &steps).await.unwrap();
        assert_eq!(read().await.unwrap(), ("wanted".into(), 3, Some(t - 60), Some(retry)));

        record_search_result(&db, &due(), Some(&empty), retry, &steps).await.unwrap();
        assert_eq!(read().await.unwrap(), ("missing".into(), 4, Some(retry), None));
    }

    #[test]
    fn retries_follow_the_schedule() {
        let steps = Automation::default().retry;
        let air = 1_000_000;

        assert_eq!(next_search(Some(air), air, air + 60, &steps), Some(air + 60 + 120));

        assert_eq!(next_search(Some(air), air, air + 3600, &steps), Some(air + 3600 + 300));

        assert_eq!(next_search(Some(air), air, air + 8 * 86400, &steps), None);

        let wanted = air + 30 * 86400;
        assert_eq!(next_search(Some(air), wanted, wanted + 10, &steps), Some(wanted + 10 + 86400));
    }

    #[tokio::test]
    async fn sync_states_keeps_recently_imported_episodes_done() {
        let dir = std::env::temp_dir().join(format!("ts-monitor-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::db::open(&dir.join("test.db")).await.unwrap();
        let t = now();

        let monitored: i64 = sqlx::query_scalar(
            "INSERT INTO series (library, path, title, monitor, added_at) VALUES ('tv', '/tv/show-a', 'Show A', 'missing', ?) RETURNING id",
        )
        .bind(t)
        .fetch_one(&db)
        .await
        .unwrap();

        let unmonitored: i64 = sqlx::query_scalar(
            "INSERT INTO series (library, path, title, monitor, added_at) VALUES ('tv', '/tv/show-b', 'Show B', 'none', ?) RETURNING id",
        )
        .bind(t)
        .fetch_one(&db)
        .await
        .unwrap();

        let recent_dl: i64 = sqlx::query_scalar(
            "INSERT INTO downloads (name, series_id, link, save_path, state, import_state, added_at, imported_at)
             VALUES ('recent', ?, 'magnet:?xt=urn:btih:1', '/dl', 'done', 'done', ?, ?) RETURNING id",
        )
        .bind(monitored)
        .bind(t - 60)
        .bind(t - 30)
        .fetch_one(&db)
        .await
        .unwrap();

        let old_dl: i64 = sqlx::query_scalar(
            "INSERT INTO downloads (name, series_id, link, save_path, state, import_state, added_at, imported_at)
             VALUES ('old', ?, 'magnet:?xt=urn:btih:2', '/dl', 'done', 'done', ?, ?) RETURNING id",
        )
        .bind(monitored)
        .bind(t - IMPORT_GRACE - 120)
        .bind(t - IMPORT_GRACE - 60)
        .fetch_one(&db)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO episodes (series_id, season, episode, aired, state, download_id) VALUES
             (?1, 1, 1, 1, 'done', ?3),
             (?1, 1, 2, 1, 'done', ?4),
             (?2, 1, 1, 1, 'done', ?4),
             (?2, 1, 2, 1, 'done', NULL)",
        )
        .bind(monitored)
        .bind(unmonitored)
        .bind(recent_dl)
        .bind(old_dl)
        .execute(&db)
        .await
        .unwrap();

        sync_states(&db, t).await.unwrap();

        let state_of = |series_id: i64, ep: i64| {
            let db = db.clone();
            async move {
                sqlx::query_scalar::<_, String>(
                    "SELECT state FROM episodes WHERE series_id = ? AND season = 1 AND episode = ?",
                )
                .bind(series_id)
                .bind(ep)
                .fetch_one(&db)
                .await
                .unwrap()
            }
        };

        assert_eq!(state_of(monitored, 1).await, "done");
        assert_eq!(state_of(monitored, 2).await, "wanted");
        assert_eq!(state_of(unmonitored, 1).await, "idle");
        assert_eq!(state_of(unmonitored, 2).await, "idle");

        db.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn rescheduling_premiere_updates_initial_search_without_clobbering_backoff() {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();

        sqlx::query(
            "INSERT INTO series (id, library, path, title, monitor, monitored_at, added_at) VALUES (1, 'tv', 'show', 'Show', 'missing', 100, 100)",
        )
        .execute(&db)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO episodes (series_id, season, episode, air_at, aired, state, wanted_at, next_search, attempts, searched_at) VALUES
                (1, 1, 1, 5000, 0, 'wanted', 100, 5000, 0, NULL),
                (1, 1, 2, 5000, 0, 'wanted', 100, 5000, 0, NULL),
                (1, 1, 3, 2000, 0, 'wanted', 100, 2000, 0, NULL),
                (1, 1, 4, 900, 1, 'wanted', 100, 1500, 1, 950),
                (1, 1, 5, 2000, 0, 'wanted', 100, 2000, 0, NULL)",
        )
        .execute(&db)
        .await
        .unwrap();

        let mut conn = db.acquire().await.unwrap();
        for (number, air_at, aired) in [
            (1, Some(900), true),
            (2, Some(2000), false),
            (3, Some(5000), false),
            (4, Some(850), true),
            (5, None, false),
        ] {
            let episode = ScheduledEpisode { number, air_at, aired, ..Default::default() };
            series::upsert_episode(&mut conn, 1, 1, Some(number), &episode).await.unwrap();
        }
        drop(conn);

        sync_states(&db, 1000).await.unwrap();

        let rows: Vec<(i64, Option<i64>, Option<i64>)> =
            sqlx::query_as("SELECT episode, air_at, next_search FROM episodes WHERE series_id = 1 ORDER BY episode")
                .fetch_all(&db)
                .await
                .unwrap();
        assert_eq!(
            rows,
            vec![
                (1, Some(900), Some(1000)),
                (2, Some(2000), Some(2000)),
                (3, Some(5000), Some(5000)),
                (4, Some(850), Some(1500)),
                (5, None, None)
            ]
        );

        let due_at_1000: Vec<i64> = due_episodes(&db, 1000).await.unwrap().into_iter().map(|d| d.episode).collect();
        assert_eq!(due_at_1000, vec![1]);

        let due_at_2000: Vec<i64> = due_episodes(&db, 2000).await.unwrap().into_iter().map(|d| d.episode).collect();
        assert_eq!(due_at_2000, vec![1, 4, 2]);
    }
    #[tokio::test]
    async fn upgrade_repairs_an_initial_search_with_an_already_stale_date() {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let t = now();
        sqlx::query("INSERT INTO series (id, library, path, title, monitor, added_at) VALUES (1, 'tv', 'show', 'Show', 'missing', ?)")
            .bind(t)
            .execute(&db)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO episodes (series_id, season, episode, air_at, aired, state, wanted_at, attempts, searched_at, next_search)
             VALUES (1, 1, 1, ?1 - 100, 1, 'wanted', ?1 - 200, 0, NULL, ?1 + 100),
                    (1, 1, 2, ?1 - 100, 1, 'wanted', ?1 - 200, 1, ?1 - 50, ?1 + 100)",
        )
        .bind(t)
        .execute(&db)
        .await
        .unwrap();

        sqlx::raw_sql(include_str!("../../migrations/0026_reschedule_first_episode_search.sql"))
            .execute(&db)
            .await
            .unwrap();

        let due: Vec<i64> = due_episodes(&db, now()).await.unwrap().into_iter().map(|d| d.episode).collect();
        assert_eq!(due, vec![1]);
    }
}

#[cfg(test)]
mod schedule_tests {
    use super::*;

    #[tokio::test]
    async fn failed_initial_schedule_is_retried_even_with_monitoring_off() {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        let migrations = sqlx::migrate!("./migrations");
        let before_fix = sqlx::migrate::Migrator {
            migrations: migrations.iter().filter(|m| m.version < 24).cloned().collect::<Vec<_>>().into(),
            ..sqlx::migrate::Migrator::DEFAULT
        };
        before_fix.run(&db).await.unwrap();
        let t = 50_000;

        sqlx::query(
            "INSERT INTO series (id, library, path, title, provider, provider_id, added_at)
             VALUES (1, 'tv', 'show', 'Show', 'anilist', '1', 1),
                    (2, 'tv', 'old', 'Old', 'anilist', '2', 1),
                    (3, 'tv', 'complete', 'Complete', 'anilist', '3', 1)",
        )
        .execute(&db)
        .await
        .unwrap();

        sqlx::query("UPDATE series SET schedule_at = 100 WHERE id IN (2, 3)").execute(&db).await.unwrap();
        sqlx::query("UPDATE series SET status = 'finished' WHERE id = 3").execute(&db).await.unwrap();
        migrations.run(&db).await.unwrap();

        assert_eq!(due_schedules(&db, t).await.unwrap(), vec![1, 2]);
        series::record_schedule_failure(&db, 1, t, t).await.unwrap();
        assert_eq!(due_schedules(&db, t + SCHEDULE_RETRY - 1).await.unwrap(), vec![2]);
        assert_eq!(due_schedules(&db, t + SCHEDULE_RETRY).await.unwrap(), vec![2, 1]);

        let row: series::Row = sqlx::query_as("SELECT * FROM series WHERE id = 1").fetch_one(&db).await.unwrap();
        assert!(row.should_refresh_on_enable(crate::config::Monitor::Missing));
    }
}
