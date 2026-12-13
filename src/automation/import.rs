// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail};

use super::fsops::{Batch, Transfer};
use super::matching::Matcher;
use super::naming::{self, Values};
use super::{movies, release, series};
use crate::config::{ImportMode, Seeding};
use crate::db::now;
use crate::events::Event;
use crate::library::parse::{self, FileKind};
use crate::notifications;
use crate::state::AppState;

#[derive(Debug)]
struct Planned {
    from: PathBuf,
    to: PathBuf,
    episodes: Vec<(u32, u32)>,

    extras: Vec<(PathBuf, PathBuf)>,
}

async fn fail(state: &AppState, id: i64, why: &str) -> anyhow::Result<()> {
    tracing::warn!("download {id} wasn't imported: {why}");

    sqlx::query("UPDATE downloads SET import_state = 'failed', import_error = ? WHERE id = ?")
        .bind(why)
        .bind(id)
        .execute(&state.db)
        .await?;

    state.events.send(Event::DownloadsChanged);
    Ok(())
}

pub async fn run(state: &Arc<AppState>, id: i64) -> anyhow::Result<()> {
    let (hash, name, series_id, movie_id, episodes, save_path, seeding): (
        String,
        String,
        Option<i64>,
        Option<i64>,
        String,
        String,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT hash, name, series_id, movie_id, episodes, save_path, seeding FROM downloads WHERE id = ?",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;

    if series_id.is_none() && movie_id.is_none() {
        sqlx::query(
            "UPDATE downloads SET import_state = 'skipped', import_error = 'not for a show in a library' WHERE id = ?",
        )
        .bind(id)
        .execute(&state.db)
        .await?;

        return Ok(());
    }

    let config = state.config.current();
    let show = match series_id {
        Some(series_id) => Some(series::get(state, series_id).await?),
        None => None,
    };
    let movie = match movie_id {
        Some(movie_id) => Some(movies::get(state, movie_id).await?),
        None => None,
    };
    let library_name = show.as_ref().map(|s| s.library.as_str()).or_else(|| movie.as_ref().map(|m| m.library.as_str()));
    let library_name = library_name.context("download has no library")?;

    let Some(library) = config.library(library_name) else {
        return fail(state, id, &format!("the library {library_name:?} doesn't exist anymore")).await;
    };

    if !library.managed {
        return fail(state, id, &format!("{} isn't a managed library, so Cobia won't write to it; turn on “Managed” in its settings, then import again", library.name)).await;
    }

    let files = state.automation.engine.files(&hash);

    if files.is_empty() {
        return fail(state, id, "the torrent engine doesn't know this download's files").await;
    }

    let save_path = Path::new(&save_path);
    let planned = if let Some(movie) = &movie {
        library
            .resolved_path(state.config.config_dir())
            .and_then(|root| movie_plan(Path::new(&movie.path), &root, save_path, &files))
            .map(|p| vec![p])
    } else {
        let show = show.as_ref().context("missing show for download")?;
        let grabbed_for = serde_json::from_str::<Vec<(u32, u32)>>(&episodes).unwrap_or_default();
        plan(state, id, show, &name, save_path, &files, &grabbed_for).await
    };
    let plan = match planned {
        Ok(p) => p,
        Err(e) => return fail(state, id, &format!("{e:#}")).await,
    };

    if plan.is_empty() {
        return fail(state, id, "none of its files could be matched to an episode the library is missing").await;
    }

    let rules: Seeding = seeding
        .as_deref()
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or_else(|| config.downloads.seeding.clone());

    let will_seed = rules.ratio != Some(0.0) && rules.time.is_none_or(|t| !t.is_zero());

    let how: Vec<Transfer> = match config.downloads.import {
        ImportMode::Auto if will_seed => vec![Transfer::Hardlink, Transfer::Copy],
        ImportMode::Auto => vec![Transfer::Hardlink, Transfer::Move],
        ImportMode::Hardlink => vec![Transfer::Hardlink],
        ImportMode::Copy => vec![Transfer::Copy],
        ImportMode::Move => vec![Transfer::Move],
    };

    let batch = Batch::new(&state.db, format!("import-{id}"), format!("Imported {name}"));
    let placed = place_files(&state.db, &batch, &plan, &how).await?;
    let imported = placed.completed;
    let problems = placed.problems;
    let used = placed.used;
    if let Some(series_id) = series_id {
        for &(season, episode) in &placed.episodes {
            sqlx::query(
                "UPDATE episodes SET state = 'done', next_search = NULL WHERE series_id = ? AND season = ? AND episode = ?",
            )
            .bind(series_id)
            .bind(season)
            .bind(episode)
            .execute(&state.db)
            .await?;
        }
    }

    if imported == 0 {
        return fail(state, id, &problems.join("; ")).await;
    }

    let used = used.unwrap();

    sqlx::query(
        "UPDATE downloads SET import_state = ?, import_mode = ?, imported_at = ?, import_error = ? WHERE id = ?",
    )
    .bind(if problems.is_empty() { "done" } else { "partial" })
    .bind(used.as_str())
    .bind(now())
    .bind((!problems.is_empty()).then(|| problems.join("; ")))
    .bind(id)
    .execute(&state.db)
    .await?;

    if used == Transfer::Move && problems.is_empty() {
        state.automation.engine.remove(&hash, false);

        sqlx::query("UPDATE downloads SET state = 'done', removed_at = ? WHERE id = ?")
            .bind(now())
            .bind(id)
            .execute(&state.db)
            .await?;
    }

    state.scanner.request(library_name);
    state.events.send(Event::DownloadsChanged);
    if let Some(movie) = &movie {
        state.events.send(Event::RequestsChanged);
        if placed.new_video {
            let users = notifications::who_can_see(state, library_name).await;
            notifications::send(
                state,
                &users,
                notifications::New {
                    kind: "ready",
                    priority: true,
                    title: format!("{} is ready", movie.title),
                    body: Some("In your library now.".into()),
                    image: movie.poster.clone(),
                    ..Default::default()
                },
            )
            .await;
        }
        return Ok(());
    }
    let show = show.as_ref().context("missing show for download")?;
    let series_id = show.id;
    state.events.send(Event::SeriesChanged { series_id });
    let item_id = series::item_id(state, &show.path).await.ok().flatten();
    let episodes = placed.episodes;

    if episodes.is_empty() {
        return Ok(());
    }
    state.events.send(Event::Imported {
        library: show.library.clone(),
        show: show.title.clone(),
        item_id,
        episodes: episodes.clone(),
    });

    announce_ready(state, show, series_id, item_id, &episodes).await;
    Ok(())
}

#[derive(Default)]
struct Placed {
    completed: usize,
    used: Option<Transfer>,
    episodes: Vec<(u32, u32)>,
    new_video: bool,
    problems: Vec<String>,
}

async fn recorded(
    db: &sqlx::SqlitePool,
    batch: &Batch<'_>,
    from: &Path,
    to: &Path,
) -> anyhow::Result<Option<Transfer>> {
    if !to.is_file() {
        return Ok(None);
    }
    let kind: Option<String> = sqlx::query_scalar("SELECT kind FROM file_ops WHERE batch = ? AND src = ? AND dst = ? AND undone_at IS NULL ORDER BY id DESC LIMIT 1")
        .bind(&batch.id).bind(from.to_string_lossy().as_ref()).bind(to.to_string_lossy().as_ref()).fetch_optional(db).await?;
    Ok(match kind.as_deref() {
        Some("hardlink") => Some(Transfer::Hardlink),
        Some("copy") => Some(Transfer::Copy),
        Some("move") => Some(Transfer::Move),
        _ => None,
    })
}

async fn place_files(
    db: &sqlx::SqlitePool,
    batch: &Batch<'_>,
    plan: &[Planned],
    how: &[Transfer],
) -> anyhow::Result<Placed> {
    let mut out = Placed::default();
    for p in plan {
        let previous = recorded(db, batch, &p.from, &p.to).await?;
        let transfer = match previous {
            Some(mode) => Ok(mode),
            None => batch.transfer(&p.from, &p.to, how).await,
        };
        match transfer {
            Ok(mode) => {
                out.completed += 1;
                out.used = Some(mode);
                if previous.is_none() {
                    out.new_video = true;
                    out.episodes.extend_from_slice(&p.episodes);
                }
                for (from, to) in &p.extras {
                    if recorded(db, batch, from, to).await?.is_none() {
                        if let Err(error) = batch.transfer(from, to, how).await {
                            out.problems.push(format!("{}: {error:#}", from.display()));
                        }
                    }
                }
            },
            Err(error) => out.problems.push(format!("{}: {error:#}", p.from.display())),
        }
    }
    out.episodes.sort_unstable();
    out.episodes.dedup();
    Ok(out)
}

async fn announce_ready(
    state: &AppState,
    show: &series::Row,
    series_id: i64,
    item_id: Option<i64>,
    episodes: &[(u32, u32)],
) {
    let one = episodes.len() == 1;

    let name: Option<String> = match episodes {
        [(s, e)] => sqlx::query_scalar("SELECT title FROM episodes WHERE series_id = ? AND season = ? AND episode = ?")
            .bind(series_id)
            .bind(s)
            .bind(e)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten()
            .flatten(),
        _ => None,
    };

    let image = match item_id {
        Some(id) => series::art(state, id, "poster").await.ok().flatten(),
        None => None,
    };

    let users = notifications::who_can_see(state, &show.library).await;

    notifications::send(
        state,
        &users,
        notifications::New {
            kind: "ready",
            priority: true,
            title: format!(
                "{} {} {} ready",
                show.title,
                notifications::episodes_label(episodes),
                if one { "is" } else { "are" }
            ),
            body: Some(name.unwrap_or_else(|| "In your library now.".into())),
            image: image.or_else(|| show.poster.clone()),
            link: item_id.map(|id| format!("/title/{id}")),
            ..Default::default()
        },
    )
    .await;
}

async fn plan(
    state: &AppState,
    download: i64,
    show: &series::Row,
    release_name: &str,
    save_path: &Path,
    files: &[libtorrent_sys::FileEntry],
    grabbed_for: &[(u32, u32)],
) -> anyhow::Result<Vec<Planned>> {
    let matcher = Matcher::load(&state.db, show.id).await?;
    let style = series::style(state, show).await?;

    let videos: Vec<&libtorrent_sys::FileEntry> = files
        .iter()
        .filter(|f| matches!(parse::file_kind(Path::new(&f.path)), FileKind::Video))
        .filter(|f| !parse::is_sample(&file_stem(&f.path)))
        .collect();

    if videos.is_empty() {
        bail!("it has no video files");
    }

    let folder = Path::new(&show.path);
    let folder_name = folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let (show_title, folder_year) = parse::title_and_year(&folder_name);
    let release_attrs = release::attributes(release_name);

    let mut plan = Vec::new();

    for f in &videos {
        let file_name = Path::new(&f.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let Some(mut episodes) = file_episodes(&matcher, &file_name, videos.len(), grabbed_for) else {
            tracing::info!("{file_name}: can't tell which episode this is; leaving it in the download folder");
            continue;
        };
        let (season, episode) = episodes[0];
        let end = episodes.last().map(|&(_, e)| e).filter(|&e| e > episode);

        let previously_placed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM file_ops WHERE batch = ? AND src = ? AND kind IN ('hardlink', 'copy', 'move') AND undone_at IS NULL)")
            .bind(format!("import-{download}"))
            .bind(save_path.join(&f.path).to_string_lossy().as_ref()).fetch_one(&state.db).await?;
        if !previously_placed {
            retain_missing(&state.db, &show.path, &mut episodes).await?;
            if episodes.is_empty() {
                tracing::info!("{file_name}: the library already has these episodes; skipping");
                continue;
            }
        }

        let title: Option<String> =
            sqlx::query_scalar("SELECT title FROM episodes WHERE series_id = ? AND season = ? AND episode = ?")
                .bind(show.id)
                .bind(season)
                .bind(episode)
                .fetch_optional(&state.db)
                .await?
                .flatten();

        let attrs = release::attributes(&file_name);
        let stem = file_stem(&f.path);

        let values = Values {
            show: if show_title.is_empty() { show.title.clone() } else { show_title.clone() },
            year: folder_year.or(show.year),
            season,
            episode,
            title,
            group: attrs.group.or(release_attrs.group.clone()),
            quality: attrs.resolution.or(release_attrs.resolution).map(|r| format!("{r}p")),
            codec: naming::CODEC
                .find(&file_name)
                .or_else(|| naming::CODEC.find(release_name))
                .map(|m| m.as_str().to_string()),
            original: stem.clone(),
        };

        let season_dir = if season == 0 { "Specials".to_string() } else { naming::render(&style.folder, &values) };

        let ext =
            Path::new(&f.path).extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "mkv".into());

        let new_stem = naming::render_range(&style.file, &values, end);
        let to = folder.join(&season_dir).join(format!("{new_stem}.{ext}"));
        let from = save_path.join(&f.path);

        let extras = sidecars(&f.path, files, save_path, &folder.join(&season_dir), &new_stem);
        plan.push(Planned { from, to, episodes, extras });
    }

    Ok(plan)
}

fn movie_plan(
    folder: &Path,
    library_root: &Path,
    save_path: &Path,
    files: &[libtorrent_sys::FileEntry],
) -> anyhow::Result<Planned> {
    if folder.parent() != Some(library_root) {
        bail!("the movie's destination is outside its current library");
    }
    if folder.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
        bail!("the movie's destination is not a regular folder");
    }
    let stem = folder.file_name().and_then(|s| s.to_str()).context("movie destination has no name")?;
    let mut videos = files.iter().filter(|f| {
        let path = Path::new(&f.path);
        matches!(parse::file_kind(path), FileKind::Video)
            && path.components().all(|c| matches!(c, Component::Normal(_)))
            && !path.components().any(|c| parse::is_sample(&c.as_os_str().to_string_lossy()))
    });
    let file = videos.next().context("the movie download has no main video")?;
    if videos.next().is_some() {
        bail!("the movie download contains more than one main video");
    }
    let video = Path::new(&file.path);
    let ext = video.extension().and_then(|s| s.to_str()).context("movie video has no extension")?;
    let to = folder.join(format!("{stem}.{ext}"));
    if folder.is_dir() {
        for entry in folder.read_dir()? {
            let entry = entry?;
            if entry.path() != to
                && (matches!(parse::file_kind(&entry.path()), FileKind::Video)
                    || (entry.file_type()?.is_dir()
                        && parse::season_number(&entry.file_name().to_string_lossy()).is_some()))
            {
                bail!("the movie's destination already holds a video or season folder");
            }
        }
    }

    Ok(Planned {
        from: save_path.join(video),
        to,
        episodes: vec![],
        extras: sidecars(&file.path, files, save_path, folder, stem),
    })
}

fn sidecars(
    video: &str,
    files: &[libtorrent_sys::FileEntry],
    save_path: &Path,
    destination: &Path,
    dest_stem: &str,
) -> Vec<(PathBuf, PathBuf)> {
    let stem = file_stem(video);
    let mut extras = Vec::new();
    for other in files.iter().filter(|o| o.path != video) {
        let path = Path::new(&other.path);
        if path.parent() == Path::new(video).parent()
            && let Some(name) = path.file_name().and_then(|name| name.to_str())
            && let Some(suffix) = name.strip_prefix(&stem)
            && suffix.starts_with('.')
            && matches!(parse::file_kind(path), FileKind::Quiet)
        {
            extras.push((save_path.join(path), destination.join(format!("{dest_stem}{suffix}"))));
        }
    }
    extras
}

async fn retain_missing(db: &sqlx::SqlitePool, show_path: &str, episodes: &mut Vec<(u32, u32)>) -> anyhow::Result<()> {
    let Some(&(season, episode)) = episodes.first() else { return Ok(()) };
    let last = episodes.last().unwrap().1;
    let existing: Vec<(u32, u32)> = sqlx::query_as(
        "SELECT m.episode, COALESCE(m.episode_end, m.episode) FROM media m JOIN items i ON i.id = m.item_id
         WHERE i.path = ? AND m.season = ? AND m.episode <= ? AND COALESCE(m.episode_end, m.episode) >= ?",
    )
    .bind(show_path)
    .bind(season)
    .bind(last)
    .bind(episode)
    .fetch_all(db)
    .await?;
    episodes.retain(|&(_, e)| !existing.iter().any(|&(first, last)| (first..=last).contains(&e)));
    Ok(())
}

fn file_episodes(matcher: &Matcher, name: &str, videos: usize, grabbed_for: &[(u32, u32)]) -> Option<Vec<(u32, u32)>> {
    let matched = matcher.matches_file(name).map(|m| m.episodes).unwrap_or_default();
    if videos == 1 && grabbed_for.len() == 1 && !matched.contains(&grabbed_for[0]) {
        return Some(grabbed_for.to_vec());
    }
    let &(season, first) = matched.first()?;
    matched.iter().enumerate().all(|(i, &ep)| ep == (season, first + i as u32)).then_some(matched)
}

fn file_stem(path: &str) -> String {
    Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::matching::Numbering;
    use super::*;

    #[test]
    fn movie_import_uses_a_flat_folder_and_keeps_sidecars_with_the_video() {
        let root = Path::new("/test/films");
        let folder = root.join("Quiet Forest (2024)");
        let download = Path::new("/test/downloads");
        let file = |path: &str| libtorrent_sys::FileEntry { path: path.into(), size: 12, done: 12 };
        let mut files = vec![
            file("Release/Quiet.Forest.mkv"),
            file("Release/Quiet.Forest.en.srt"),
            file("Release/Sample/Quiet.Forest.mkv"),
        ];
        let plan = movie_plan(&folder, root, download, &files).unwrap();
        assert_eq!(plan.from, download.join("Release/Quiet.Forest.mkv"));
        assert_eq!(plan.to, folder.join("Quiet Forest (2024).mkv"));
        assert!(plan.episodes.is_empty());
        assert_eq!(
            plan.extras,
            vec![(download.join("Release/Quiet.Forest.en.srt"), folder.join("Quiet Forest (2024).en.srt"))]
        );
        files.push(file("Release/Other Film.mkv"));
        assert!(movie_plan(&folder, root, download, &files).is_err());
        assert!(movie_plan(&folder, Path::new("/test/other"), download, &files).is_err());
    }

    #[tokio::test]
    async fn partial_imports_keep_failures_retryable_and_only_announce_new_successes() {
        let dir = std::env::temp_dir().join(format!("ts-import-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::db::open(&dir.join("test.db")).await.unwrap();
        let mut plan = Vec::new();
        for episode in [1, 2] {
            let from = dir.join(format!("source-{episode}"));
            std::fs::write(&from, "video").unwrap();
            plan.push(Planned {
                from,
                to: dir.join(format!("dest-{episode}")),
                episodes: vec![(1, episode)],
                extras: vec![],
            });
        }
        std::fs::write(&plan[1].to, "occupied").unwrap();
        let batch = Batch::new(&db, "partial", "test");
        let first = place_files(&db, &batch, &plan, &[Transfer::Move]).await.unwrap();
        assert_eq!(first.completed, 1);
        assert_eq!(first.episodes, [(1, 1)]);
        assert_eq!(first.problems.len(), 1);
        assert!(plan[1].from.exists());
        std::fs::remove_file(&plan[1].to).unwrap();
        let retry = place_files(&db, &batch, &plan, &[Transfer::Move]).await.unwrap();
        assert_eq!(retry.completed, 2);
        assert_eq!(retry.episodes, [(1, 2)]);
        assert!(retry.problems.is_empty());
        db.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn combined_video_keeps_its_range_when_only_the_last_episode_is_missing() {
        let dir = std::env::temp_dir().join(format!("ts-combined-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::db::open(&dir.join("test.db")).await.unwrap();
        sqlx::query("INSERT INTO items (id, library, kind, path, folder_title, title, sort_title, added_at, updated_at) VALUES (1, 'test', 'show', 'Show', 'Show', 'Show', 'Show', 0, 0)")
            .execute(&db).await.unwrap();
        sqlx::query("INSERT INTO media (item_id, path, season, episode, size, mtime, added_at) VALUES (1, 'Show S01E01.mkv', 1, 1, 1, 0, 0)")
            .execute(&db).await.unwrap();

        let matcher = Matcher::new(&["Show".into()], &[], [(1, Some(12))].into(), Numbering::Auto);
        let mut episodes = file_episodes(&matcher, "Show S01E01-E02.mkv", 1, &[(1, 2)]).unwrap();
        assert_eq!(episodes, [(1, 1), (1, 2)]);
        assert_eq!(file_episodes(&matcher, "S01E01E02.mkv", 2, &[]).unwrap(), episodes);
        assert!(file_episodes(&matcher, "Show S01.mkv", 1, &[]).is_none());
        let values = Values { show: "Show".into(), season: 1, episode: 1, ..Values::default() };
        let stem = naming::render_range(naming::DEFAULT_FILE, &values, Some(episodes.last().unwrap().1));
        assert_eq!(stem, "Show - S01E01-E02");
        let scanned = parse::episode_number(&stem).unwrap();
        assert_eq!((scanned.season, scanned.episode, scanned.episode_end), (1, 1, Some(2)));

        retain_missing(&db, "Show", &mut episodes).await.unwrap();
        assert_eq!(episodes, [(1, 2)]);
        sqlx::query("INSERT INTO media (item_id, path, season, episode, episode_end, size, mtime, added_at) VALUES (1, ?, ?, ?, ?, 1, 0, 0)")
            .bind(stem).bind(scanned.season).bind(scanned.episode).bind(scanned.episode_end).execute(&db).await.unwrap();
        let mut both = vec![(1, 1), (1, 2)];
        retain_missing(&db, "Show", &mut both).await.unwrap();
        assert!(both.is_empty());
        db.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn selected_episode_takes_precedence_for_a_single_video() {
        let matcher = Matcher::new(&[], &[], Default::default(), Numbering::Auto);
        assert_eq!(file_episodes(&matcher, "S01E18.mkv", 1, &[(4, 18)]), Some(vec![(4, 18)]));
        assert_eq!(file_episodes(&matcher, "unknown.mkv", 1, &[(4, 18)]), Some(vec![(4, 18)]));
        assert_eq!(file_episodes(&matcher, "S01E18.mkv", 2, &[(4, 18)]), Some(vec![(1, 18)]));
        assert_eq!(file_episodes(&matcher, "S01E18.mkv", 1, &[]), Some(vec![(1, 18)]));
        assert_eq!(file_episodes(&matcher, "unknown.mkv", 2, &[(4, 18)]), None);
    }
}
