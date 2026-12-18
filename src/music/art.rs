// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, Weak};

use sha2::{Digest, Sha256};
use tokio::sync::Mutex as AsyncMutex;

use super::catalog::Album;
use crate::library::music::{COVER_NAMES, embedded_cover};
use crate::library::{local_art, local_version};
use crate::state::AppState;

static SCALING: LazyLock<Mutex<HashMap<PathBuf, Weak<AsyncMutex<()>>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn scale_lock(file: &Path) -> Arc<AsyncMutex<()>> {
    let mut locks = SCALING.lock().unwrap_or_else(|e| e.into_inner());
    locks.retain(|_, lock| lock.strong_count() > 0);

    if let Some(lock) = locks.get(file).and_then(Weak::upgrade) {
        return lock;
    }

    let lock = Arc::new(AsyncMutex::new(()));
    locks.insert(file.to_path_buf(), Arc::downgrade(&lock));
    lock
}

fn key(path: &Path) -> String {
    hex::encode(&Sha256::digest(format!("{}\0{}", path.display(), local_version(Some(path))))[..12])
}

/// The picture inside a track, written out once so it can be served and scaled like any other.
async fn embedded(state: &AppState, track: &Path) -> Option<PathBuf> {
    let dir = state.paths.cache_dir().join("covers");
    let k = key(track);

    for ext in ["jpg", "png", "webp"] {
        let f = dir.join(format!("{k}.{ext}"));

        if f.exists() {
            return Some(f);
        }
    }

    let p = track.to_path_buf();
    let (data, mime) = tokio::task::spawn_blocking(move || embedded_cover(&p)).await.ok()??;

    let ext = match mime.as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    };

    let file = dir.join(format!("{k}.{ext}"));
    tokio::fs::create_dir_all(&dir).await.ok()?;
    let tmp = file.with_extension(format!("{}.part", uuid::Uuid::new_v4()));

    if tokio::fs::write(&tmp, data).await.is_err() || tokio::fs::rename(&tmp, &file).await.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
        return None;
    }

    Some(file)
}

/// The album's cover: a picture in its folder, or the one inside its tracks.
pub async fn album_cover(state: &AppState, album: &Album) -> Option<PathBuf> {
    if let Some(local) = local_art(Path::new(&album.dir), COVER_NAMES) {
        return Some(local);
    }

    let track: String = sqlx::query_scalar("SELECT path FROM tracks WHERE id = ?")
        .bind(album.cover_track?)
        .fetch_optional(&state.db)
        .await
        .ok()??;

    embedded(state, Path::new(&track)).await
}

pub async fn track_cover(state: &AppState, path: &Path, embedded_art: bool, album: Option<&Album>) -> Option<PathBuf> {
    if embedded_art && let Some(f) = embedded(state, path).await {
        return Some(f);
    }
    album_cover(state, album?).await
}

/// `original` made `size` pixels wide, unless it's that small already or an animated GIF.
pub async fn scaled(cache_dir: &Path, original: PathBuf, size: Option<u32>) -> PathBuf {
    let Some(size) = size.filter(|&s| (16..=2048).contains(&s)) else { return original };

    if original.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gif")) {
        return original;
    }

    let size = size.next_multiple_of(8);
    let file = cache_dir.join("scaled").join(format!("{}-{size}.jpg", key(&original)));
    // Marks an original that scaling wouldn't make any smaller, so it isn't decoded again.
    let keep = file.with_extension("orig");

    if file.exists() {
        return file;
    }

    if keep.exists() {
        return original;
    }

    let lock = scale_lock(&file);
    let _guard = lock.lock().await;

    if file.exists() {
        return file;
    }

    if keep.exists() {
        return original;
    }

    let orig_len = tokio::fs::metadata(&original).await.map(|m| m.len()).unwrap_or(u64::MAX);
    let o = original.clone();
    let jpeg = tokio::task::spawn_blocking(move || crate::media::thumb::picture(&o, size as i32)).await;

    match jpeg {
        Ok(Ok(Some(bytes))) if (bytes.len() as u64) < orig_len => {
            let tmp = file.with_extension("part");
            let _ = tokio::fs::create_dir_all(file.parent().unwrap_or(&file)).await;

            if tokio::fs::write(&tmp, bytes).await.is_ok() && tokio::fs::rename(&tmp, &file).await.is_ok() {
                return file;
            }

            original
        },
        Ok(Ok(_)) => {
            let _ = tokio::fs::create_dir_all(file.parent().unwrap_or(&file)).await;
            let _ = tokio::fs::write(&keep, []).await;
            original
        },
        Ok(Err(e)) => {
            tracing::debug!("scaling {}: {e:#}", original.display());
            original
        },
        Err(_) => original,
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::time::{Duration, UNIX_EPOCH};

    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::{ExtendedColorType, ImageEncoder};

    use super::*;

    fn write_picture(path: &Path, width: u32, color: [u8; 3], millis: u64) {
        let file = File::create(path).unwrap();
        let pixels = color.repeat((width * width) as usize);
        PngEncoder::new_with_quality(&file, CompressionType::Uncompressed, FilterType::NoFilter)
            .write_image(&pixels, width, width, ExtendedColorType::Rgb8)
            .unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000) + Duration::from_millis(millis)).unwrap();
    }

    #[tokio::test]
    async fn resized_artwork_refreshes_jpegs_and_original_markers() {
        let dir = std::env::temp_dir().join(format!("cobia-scaled-art-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let poster = dir.join("poster.png");
        write_picture(&poster, 64, [255, 0, 0], 100);
        let old_version = local_version(Some(&poster));
        let old_len = fs::metadata(&poster).unwrap().len();
        let old_jpeg = scaled(&dir, poster.clone(), Some(32)).await;
        assert_ne!(old_jpeg, poster);
        let old_bytes = fs::read(&old_jpeg).unwrap();

        write_picture(&poster, 64, [0, 0, 255], 900);
        assert_eq!(fs::metadata(&poster).unwrap().len(), old_len);
        let timed_version = local_version(Some(&poster));
        assert_ne!(timed_version, old_version);
        let timed_jpeg = scaled(&dir, poster.clone(), Some(32)).await;
        assert_ne!(timed_jpeg, old_jpeg);
        assert_ne!(fs::read(&timed_jpeg).unwrap(), old_bytes);
        assert_eq!(scaled(&dir, poster.clone(), Some(64)).await, poster);
        let old_marker = dir.join("scaled").join(format!("{}-64.orig", key(&poster)));
        assert!(old_marker.is_file());

        write_picture(&poster, 128, [0, 255, 0], 900);
        assert_ne!(local_version(Some(&poster)), timed_version);
        let new_jpeg = scaled(&dir, poster.clone(), Some(32)).await;
        assert_ne!(new_jpeg, timed_jpeg);
        let wider_jpeg = scaled(&dir, poster.clone(), Some(64)).await;
        assert_ne!(wider_jpeg, poster);
        assert_ne!(wider_jpeg.with_extension("orig"), old_marker);

        let cached_at = UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        File::options().write(true).open(&new_jpeg).unwrap().set_modified(cached_at).unwrap();
        assert_eq!(scaled(&dir, poster, Some(32)).await, new_jpeg);
        assert_eq!(fs::metadata(&new_jpeg).unwrap().modified().unwrap(), cached_at);
        fs::remove_dir_all(dir).unwrap();
    }
}
