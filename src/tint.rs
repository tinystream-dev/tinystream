// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::library::local_version;
use crate::media::thumb;
use crate::state::AppState;

const SIZE: i32 = 24;
const MAX_CONCURRENT_TINTS: usize = 4;
const MEMORY_CACHE_MAX: usize = 16_384;

/// Where a picture comes from, which says how to tell when it has changed.
pub enum Source {
    File(PathBuf),
    Remote(String),
    Upload { id: i64, kind: &'static str, version: i64 },
}

impl Source {
    fn key(&self) -> String {
        match self {
            Source::File(path) => {
                let id = format!("{}\0{}", path.display(), local_version(Some(path)));
                format!("file:{}", hex::encode(&Sha256::digest(id)[..16]))
            },
            Source::Remote(url) => hex::encode(&Sha256::digest(url.as_bytes())[..16]),
            Source::Upload { id, kind, version } => format!("upload:{id}:{kind}:{version}"),
        }
    }

    async fn file(&self, state: &AppState) -> anyhow::Result<(PathBuf, bool)> {
        match self {
            Source::File(path) => Ok((path.clone(), false)),
            Source::Remote(url) => {
                let dir = state.paths.cache_dir().join("images");
                Ok((crate::api::image_cache::remote(&state.http, &dir, url).await?, false))
            },
            Source::Upload { id, kind, .. } => {
                let sql = match *kind {
                    "poster" => "SELECT poster_override FROM items WHERE id = ?",
                    _ => "SELECT backdrop_override FROM items WHERE id = ?",
                };

                let data: Option<Vec<u8>> = sqlx::query_scalar(sql).bind(id).fetch_optional(&state.db).await?.flatten();
                let data = data.ok_or_else(|| anyhow::anyhow!("the picture is gone"))?;
                let dir = state.paths.cache_dir().join("tints");
                tokio::fs::create_dir_all(&dir).await?;
                let file = dir.join(format!("{}.img", hex::encode(&Sha256::digest(self.key())[..8])));
                tokio::fs::write(&file, data).await?;
                Ok((file, true))
            },
        }
    }
}

/// The most vivid colour of each picture, worked out in the background the first time it's asked
/// for.
pub struct Tints {
    cache: RwLock<HashMap<String, String>>,
    pending: Mutex<HashSet<String>>,
    limit: Arc<Semaphore>,
}

impl Default for Tints {
    fn default() -> Self {
        Self {
            cache: RwLock::new(HashMap::new()),
            pending: Mutex::new(HashSet::new()),
            limit: Arc::new(Semaphore::new(MAX_CONCURRENT_TINTS)),
        }
    }
}

impl Tints {
    fn remember(&self, key: String, tint: String) {
        if let Ok(mut guard) = self.cache.write() {
            if guard.len() >= MEMORY_CACHE_MAX {
                guard.clear();
            }
            guard.insert(key, tint);
        }
    }

    /// `"r g b"`, or nothing while it's being worked out.
    pub async fn get(&self, state: &Arc<AppState>, source: Source) -> Option<String> {
        let key = source.key();

        if let Ok(guard) = self.cache.read()
            && let Some(tint) = guard.get(&key)
        {
            return Some(tint.clone());
        }

        match sqlx::query_scalar::<_, String>("SELECT tint FROM image_tints WHERE key = ?")
            .bind(&key)
            .fetch_optional(&state.db)
            .await
        {
            Ok(Some(tint)) => {
                self.remember(key, tint.clone());
                return Some(tint);
            },
            Ok(None) => {},
            Err(e) => {
                tracing::debug!("tint {key}: {e:#}");
                return None;
            },
        }

        if !self.pending.lock().unwrap_or_else(|e| e.into_inner()).insert(key.clone()) {
            return None;
        }

        let state = state.clone();
        let limit = self.limit.clone();

        tokio::spawn(async move {
            let _permit = limit.acquire_owned().await;
            let tint = work(&state, &source, &key).await;
            state.tints.pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
            match tint {
                Ok(t) => state.tints.remember(key, t),
                Err(e) => tracing::debug!("tint {key}: {e:#}"),
            }
        });

        None
    }

    /// Uploads of the item are about to change, so what was worked out for its old ones is of no
    /// use.
    pub async fn forget_uploads(&self, state: &AppState, id: i64) -> sqlx::Result<()> {
        let prefix = format!("upload:{id}:");
        if let Ok(mut guard) = self.cache.write() {
            guard.retain(|k, _| !k.starts_with(&prefix));
        }

        sqlx::query("DELETE FROM image_tints WHERE key LIKE ?")
            .bind(format!("{prefix}%"))
            .execute(&state.db)
            .await?;

        Ok(())
    }
}

async fn work(state: &AppState, source: &Source, key: &str) -> anyhow::Result<String> {
    let (file, temporary) = source.file(state).await?;

    let tint = tokio::task::spawn_blocking({
        let file = file.clone();
        move || compute(&file)
    })
    .await?;

    if temporary {
        let _ = tokio::fs::remove_file(&file).await;
    }

    let tint = tint?;

    sqlx::query("INSERT OR REPLACE INTO image_tints (key, tint) VALUES (?, ?)")
        .bind(key)
        .bind(&tint)
        .execute(&state.db)
        .await?;

    Ok(tint)
}

fn compute(file: &Path) -> anyhow::Result<String> {
    Ok(average(&thumb::pixels(file, SIZE)?))
}

/// The weighted mean of the pixels, favouring saturated, mid-bright ones over greys, blacks and
/// whites.
fn average(rgb: &[u8]) -> String {
    let (mut r, mut g, mut b, mut total) = (0.0, 0.0, 0.0, 0.0);

    for px in rgb.chunks_exact(3) {
        let (pr, pg, pb) = (px[0] as f64, px[1] as f64, px[2] as f64);
        let max = pr.max(pg).max(pb);
        let min = pr.min(pg).min(pb);
        let sat = if max == 0.0 { 0.0 } else { (max - min) / max };
        let light = max / 255.0;
        let w = sat * sat * if light > 0.15 && light < 0.95 { 1.0 } else { 0.1 } + 0.002;
        r += pr * w;
        g += pg * w;
        b += pb * w;
        total += w;
    }

    format!("{} {} {}", (r / total).round(), (g / total).round(), (b / total).round())
}

#[cfg(test)]
mod tests {
    use super::{average, compute};

    #[test]
    fn saturated_pixels_win_over_greys() {
        let mut px = vec![128; 3 * 100];
        px.extend([200, 40, 40].repeat(10));
        let tint = average(&px);
        let c: Vec<u32> = tint.split(' ').map(|n| n.parse().unwrap()).collect();
        assert!(c[0] > 190 && c[1] < 60 && c[2] < 60, "{tint}");
    }

    #[test]
    fn a_plain_grey_stays_grey() {
        assert_eq!(average(&[90; 3 * 576]), "90 90 90");
    }

    #[test]
    fn black_is_not_a_division_by_zero() {
        assert_eq!(average(&[0; 3 * 576]), "0 0 0");
    }

    #[test]
    fn reads_a_picture_from_disk() {
        let file = std::env::temp_dir().join(format!("cobia-tint-{}.png", std::process::id()));
        image::RgbImage::from_pixel(64, 96, image::Rgb([30, 120, 200])).save(&file).unwrap();
        let tint = compute(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!(tint, "30 120 200");
    }
}
