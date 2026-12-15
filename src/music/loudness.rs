// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{Notify, OnceCell};

use crate::state::AppState;

/// Measures tracks whose tags carry no ReplayGain: in the background while
/// nothing else is going on, or straight away for whatever's about to play.
#[derive(Default)]
pub struct Analyzer {
    wake: Notify,
    running: Mutex<HashMap<i64, Job>>,
}

#[derive(Clone, Default)]
struct Job {
    done: Arc<OnceCell<bool>>,

    /// Someone's waiting to play it, so it no longer waits for anything else.
    urgent: Arc<AtomicBool>,
}

pub fn wake(state: &AppState) {
    state.music.loudness.wake.notify_one();
}

/// Measures a track now, unless it's been measured or doesn't need it.
/// Returns whether there's anything new to read.
pub async fn ensure(state: &Arc<AppState>, track_id: i64) -> bool {
    analyze(state, track_id, true).await
}

async fn analyze(state: &Arc<AppState>, track_id: i64, urgent: bool) -> bool {
    let job = state.music.loudness.running.lock().unwrap().entry(track_id).or_default().clone();

    if urgent {
        job.urgent.store(true, Ordering::Relaxed);
    }

    let done = job
        .done
        .get_or_init(|| async {
            match measure(state, track_id, job.urgent.clone()).await {
                Ok(changed) => changed,
                Err(e) => {
                    tracing::warn!("can't measure the loudness of track {track_id}: {e:#}");
                    false
                },
            }
        })
        .await;

    state.music.loudness.running.lock().unwrap().remove(&track_id);
    *done
}

async fn measure(state: &Arc<AppState>, track_id: i64, urgent: Arc<AtomicBool>) -> anyhow::Result<bool> {
    let row: Option<(String, i64, i64)> =
        sqlx::query_as("SELECT path, size, mtime FROM tracks WHERE id = ? AND analyzed = 0 AND rg_track_gain IS NULL")
            .bind(track_id)
            .fetch_optional(&state.db)
            .await?;
    let Some((path, size, mtime)) = row else { return Ok(false) };

    let started = std::time::Instant::now();
    let busy = state.media.busy.clone();
    let p = PathBuf::from(&path);

    let result = tokio::task::spawn_blocking(move || {
        let wait = || {
            while !urgent.load(Ordering::Relaxed) && busy.is_busy() {
                std::thread::sleep(Duration::from_millis(250));
            }
        };

        crate::media::audio::measure(&p, &wait)
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|result| result);
    let (loudness, peak, analyzed) = match &result {
        Ok((loudness, peak)) => (*loudness, Some(*peak), 1),
        Err(_) => (None, None, -1),
    };

    let mut tx = state.db.begin().await?;
    let album: Option<Option<i64>> = sqlx::query_scalar(
        "UPDATE tracks SET loudness = ?, peak = ?, analyzed = ?
         WHERE id = ? AND path = ? AND size = ? AND mtime = ? AND analyzed = 0 AND rg_track_gain IS NULL
         RETURNING album_id",
    )
    .bind(loudness)
    .bind(peak)
    .bind(analyzed)
    .bind(track_id)
    .bind(&path)
    .bind(size)
    .bind(mtime)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(Some(album_id)) = album {
        refresh_album(&mut tx, album_id).await?;
    }
    tx.commit().await?;

    if album.is_none() {
        return Ok(false);
    }
    result?;

    tracing::debug!(
        "measured {} in {:.1?}: {}",
        path,
        started.elapsed(),
        loudness.map(|l| format!("{l:.1} LUFS")).unwrap_or_else(|| "silent".into())
    );

    Ok(true)
}

/// Computes album loudness from the current track measurements, weighted by duration.
/// While an untagged track still needs measuring, any previous album value is cleared.
pub(crate) async fn refresh_album(tx: &mut sqlx::SqliteConnection, album_id: i64) -> sqlx::Result<()> {
    let rows: Vec<(Option<f64>, f64, i64, Option<f64>)> =
        sqlx::query_as("SELECT loudness, duration, analyzed, rg_track_gain FROM tracks WHERE album_id = ?")
            .bind(album_id)
            .fetch_all(&mut *tx)
            .await?;

    let loudness = if rows.iter().any(|(_, _, analyzed, tagged)| *analyzed == 0 && tagged.is_none()) {
        None
    } else {
        let (energy, time) = rows
            .iter()
            .filter_map(|(l, d, ..)| Some((10f64.powf(l.as_ref()? / 10.0) * d, *d)))
            .fold((0.0, 0.0), |(e, t), (de, dt)| (e + de, t + dt));
        (time > 0.0).then(|| 10.0 * (energy / time).log10())
    };

    sqlx::query("UPDATE albums SET loudness = ? WHERE id = ?").bind(loudness).bind(album_id).execute(tx).await?;
    Ok(())
}

pub fn spawn(state: Arc<AppState>) {
    tokio::spawn(async move {
        loop {
            let enabled = state.config.current().music.analyze_loudness;

            let next: Option<i64> = if enabled {
                sqlx::query_scalar(
                    "SELECT id FROM tracks WHERE analyzed = 0 AND rg_track_gain IS NULL ORDER BY added_at DESC, id LIMIT 1",
                )
                .fetch_optional(&state.db)
                .await
                .unwrap_or(None)
            } else {
                None
            };

            let Some(id) = next else {
                tokio::select! {
                    _ = state.music.loudness.wake.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(600)) => {}
                }

                continue;
            };

            state.media.busy.until_idle().await;
            analyze(&state, id, false).await;
        }
    });
}
