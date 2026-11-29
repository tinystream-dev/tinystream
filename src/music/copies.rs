// SPDX-License-Identifier: AGPL-3.0-or-later

//! Lossless copies of lossy tracks, kept in the cache for apps that only play lossless audio.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::state::AppState;

/// How much room the copies get before the ones played least lately go.
const ROOM: u64 = 4 << 30;

/// How long a copy stays after it was last played.
const KEEP_FOR: Duration = Duration::from_secs(30 * 86400);

pub fn dir(state: &AppState) -> PathBuf {
    state.paths.cache_dir().join("music")
}

/// Marks a copy as just played, so it's the last to go.
pub fn touch(file: &Path) {
    let _ = std::fs::File::options().write(true).open(file).and_then(|f| f.set_modified(SystemTime::now()));
}

/// Tidies up after copies that were left behind while the server was off.
pub fn spawn(state: Arc<AppState>) {
    tokio::spawn(async move { prune(&state).await });
}

pub async fn prune(state: &AppState) {
    let dir = dir(state);
    let _ = tokio::task::spawn_blocking(move || prune_dir(&dir, ROOM, KEEP_FOR)).await;
}

/// Removes copies that haven't been played in a while, then the ones played least lately until the
/// rest fit in `room`.
fn prune_dir(dir: &Path, room: u64, keep_for: Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let now = SystemTime::now();

    let mut copies: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path())).filter(|_| m.is_file())
        })
        .collect();

    copies.sort_by(|a, b| b.0.cmp(&a.0));
    let (mut used, mut removed) = (0, 0);

    for (at, len, path) in copies {
        let old = now.duration_since(at).unwrap_or_default() > keep_for;

        if path.extension().is_some_and(|e| e == "part") && !old {
            continue;
        }

        if old || used + len > room {
            removed += std::fs::remove_file(&path).is_ok() as usize;
        } else {
            used += len;
        }
    }

    if removed > 0 {
        tracing::debug!("removed {removed} lossless copies of tracks from the cache");
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn copy(dir: &Path, name: &str, len: usize, days_ago: u64) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, vec![0; len]).unwrap();
        let at = SystemTime::now() - Duration::from_secs(days_ago * 86400);
        fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
        path
    }

    #[test]
    fn old_copies_go_then_the_least_lately_played() {
        let dir = std::env::temp_dir().join(format!("tinystream-copies-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();

        let newest = copy(&dir, "a.flac", 40, 0);
        let played = copy(&dir, "b.flac", 40, 7);
        let least = copy(&dir, "c.flac", 40, 6);
        let stale = copy(&dir, "d.flac", 1, 60);
        let making = copy(&dir, "e.part", 500, 0);
        let crashed = copy(&dir, "f.part", 1, 60);
        touch(&played);

        prune_dir(&dir, 100, Duration::from_secs(30 * 86400));

        assert!(newest.exists() && played.exists() && making.exists());
        assert!(!least.exists() && !stale.exists() && !crashed.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
