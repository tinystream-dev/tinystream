// SPDX-License-Identifier: AGPL-3.0-or-later

pub mod audio;
pub mod bitmaps;
pub mod burn;
pub mod clip;
pub mod codecs;
pub mod ff;
pub mod hw;
pub mod probe;
pub mod screenshot;
pub mod stream;
pub mod subs;
pub mod thumb;

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub use probe::MediaInfo;
use tokio::sync::OnceCell;

/// Work someone's waiting on right now, like a transcode or a clip being
/// rendered. Background jobs hold off while there's any.
#[derive(Default)]
pub struct Busy {
    count: AtomicUsize,
    idle: tokio::sync::Notify,
}

pub struct Hold(Arc<Busy>);

impl Busy {
    pub fn hold(self: &Arc<Self>) -> Hold {
        self.count.fetch_add(1, Ordering::SeqCst);
        Hold(self.clone())
    }

    pub fn is_busy(&self) -> bool {
        self.count.load(Ordering::SeqCst) > 0
    }

    pub async fn until_idle(&self) {
        loop {
            let idle = self.idle.notified();

            if !self.is_busy() {
                return;
            }

            idle.await;
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if self.0.count.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.0.idle.notify_waiters();
        }
    }
}

pub struct MediaService {
    pub hw: hw::Hw,
    pub busy: Arc<Busy>,
    cache_dir: PathBuf,
    probes: Mutex<HashMap<(PathBuf, i64), Arc<MediaInfo>>>,

    extractions: Mutex<HashMap<PathBuf, Arc<OnceCell<Result<(), String>>>>>,

    thumbs: tokio::sync::Semaphore,
    previews: tokio::sync::Semaphore,
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) fn temp_part(file: &Path) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    file.with_extension(format!("{}.{seq}.part", std::process::id()))
}

pub(crate) fn write_atomic(file: &Path, data: impl AsRef<[u8]>) -> std::io::Result<()> {
    let tmp = temp_part(file);
    let res = std::fs::write(&tmp, data).and_then(|()| std::fs::rename(&tmp, file));

    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }

    res
}

pub(crate) fn remove_if_same<K, Q, V>(map: &Mutex<HashMap<K, Arc<V>>>, key: &Q, cell: &Arc<V>)
where
    K: Borrow<Q> + Eq + Hash,
    Q: ?Sized + Eq + Hash,
{
    let mut guard = map.lock().unwrap();

    if guard.get(key).is_some_and(|current| Arc::ptr_eq(current, cell)) {
        guard.remove(key);
    }
}

fn mtime(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn with_sidecars(info: &MediaInfo, path: &Path) -> Arc<MediaInfo> {
    let mut info = info.clone();
    info.subtitles.extend(subs::sidecars(path));
    Arc::new(info)
}

impl MediaService {
    pub fn new(cache_dir: PathBuf) -> Self {
        unsafe { ff::ffi::av_log_set_level(ff::ffi::AV_LOG_ERROR as i32) };

        Self {
            hw: hw::Hw::new(),
            busy: Default::default(),
            cache_dir,
            probes: Mutex::new(HashMap::new()),
            extractions: Mutex::new(HashMap::new()),
            thumbs: tokio::sync::Semaphore::new(3),
            previews: tokio::sync::Semaphore::new(4),
        }
    }

    pub async fn probe(&self, path: &Path) -> anyhow::Result<Arc<MediaInfo>> {
        let key = (path.to_path_buf(), mtime(path));

        let cached = self.probes.lock().unwrap().get(&key).cloned();
        if let Some(info) = cached {
            return Ok(with_sidecars(&info, path));
        }

        let p = path.to_path_buf();
        let info = Arc::new(tokio::task::spawn_blocking(move || probe::embedded(&p)).await??);
        let mut probes = self.probes.lock().unwrap();

        if probes.len() > 512 {
            probes.clear();
        }

        probes.insert(key, info.clone());
        Ok(with_sidecars(&info, path))
    }

    pub async fn thumbnail(&self, path: &Path) -> anyhow::Result<PathBuf> {
        use sha2::{Digest, Sha256};
        let key = hex::encode(&Sha256::digest(format!("{}\0{}", path.display(), mtime(path)))[..12]);
        let file = self.cache_dir.join("thumbnails").join(format!("{key}.jpg"));

        if file.exists() {
            return Ok(file);
        }

        let _permit = self.thumbs.acquire().await?;

        if file.exists() {
            return Ok(file);
        }

        let p = path.to_path_buf();
        let jpeg = tokio::task::spawn_blocking(move || thumb::capture(&p, 640)).await??;
        std::fs::create_dir_all(file.parent().unwrap())?;
        write_atomic(&file, jpeg)?;
        Ok(file)
    }

    pub async fn preview(&self, path: &Path, at: u32) -> anyhow::Result<PathBuf> {
        use sha2::{Digest, Sha256};
        let key = hex::encode(&Sha256::digest(format!("{}\0{}", path.display(), mtime(path)))[..12]);
        let file = self.cache_dir.join("previews").join(&key).join(format!("{at}.jpg"));

        if file.exists() {
            return Ok(file);
        }

        let _permit = self.previews.acquire().await?;

        if file.exists() {
            return Ok(file);
        }

        let p = path.to_path_buf();
        let jpeg = tokio::task::spawn_blocking(move || thumb::preview(&p, at as f64, 256)).await??;
        std::fs::create_dir_all(file.parent().unwrap())?;
        write_atomic(&file, jpeg)?;
        Ok(file)
    }

    pub async fn subtitles(&self, path: &Path, track: &str) -> anyhow::Result<subs::Subtitles> {
        if track.starts_with('s') {
            self.ensure_extracted(path).await?;
        }

        let (p, t, cache) = (path.to_path_buf(), track.to_string(), self.cache_dir.clone());
        tokio::task::spawn_blocking(move || subs::load(&p, &t, &cache)).await?
    }

    /// Picture `id` of a track of [`subs::Subtitles::Pictures`].
    pub async fn subtitle_picture(&self, path: &Path, track: &str, id: usize) -> anyhow::Result<Vec<u8>> {
        self.ensure_extracted(path).await?;
        let (p, t, cache) = (path.to_path_buf(), track.to_string(), self.cache_dir.clone());
        tokio::task::spawn_blocking(move || subs::picture(&p, &t, id, &cache)).await?
    }

    pub fn prefetch_subtitles(self: &Arc<Self>, path: PathBuf) {
        let this = self.clone();

        tokio::spawn(async move {
            if let Err(e) = this.ensure_extracted(&path).await {
                tracing::debug!("prefetching subtitles of {}: {e:#}", path.display());
            }
        });
    }

    async fn ensure_extracted(&self, path: &Path) -> anyhow::Result<()> {
        let info = self.probe(path).await?;

        let embedded: Vec<usize> = info
            .subtitles
            .iter()
            .filter(|s| s.supported || s.image)
            .filter_map(|s| s.id.strip_prefix('s')?.parse().ok())
            .collect();

        if embedded.iter().all(|&i| subs::is_cached(path, i, &self.cache_dir)) {
            return Ok(());
        }

        let cell = self.extractions.lock().unwrap().entry(path.to_path_buf()).or_default().clone();

        let result = cell
            .get_or_init(|| {
                let (p, cache) = (path.to_path_buf(), self.cache_dir.clone());

                async move {
                    let first = embedded.first().copied().unwrap_or(0);

                    tokio::task::spawn_blocking(move || subs::load(&p, &format!("s{first}"), &cache).map(|_| ()))
                        .await
                        .map_err(|e| e.to_string())?
                        .map_err(|e| format!("{e:#}"))
                }
            })
            .await
            .clone();

        remove_if_same(&self.extractions, path, &cell);
        result.map_err(anyhow::Error::msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cached_probes_refresh_external_subtitles() {
        let dir = std::env::temp_dir().join(format!("tinystream-probe-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("Movie.mkv");
        let service = MediaService::new(dir.clone());
        service.probes.lock().unwrap().insert(
            (video.clone(), mtime(&video)),
            Arc::new(MediaInfo {
                duration: None,
                video: None,
                audio: vec![],
                subtitles: vec![],
                fonts: vec![],
                chapters: vec![],
            }),
        );
        assert!(service.probe(&video).await.unwrap().subtitles.is_empty());
        let sub = dir.join("Movie.en.srt");
        std::fs::write(&sub, "English").unwrap();
        assert_eq!(service.probe(&video).await.unwrap().subtitles.len(), 1);
        std::fs::rename(&sub, dir.join("Movie.de.srt")).unwrap();
        assert_eq!(service.probe(&video).await.unwrap().subtitles[0].language.as_deref(), Some("de"));
        std::fs::remove_file(dir.join("Movie.de.srt")).unwrap();
        assert!(service.probe(&video).await.unwrap().subtitles.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn remove_if_same_preserves_newer_cell() {
        let map: Mutex<HashMap<PathBuf, Arc<OnceCell<()>>>> = Mutex::new(HashMap::new());
        let key = PathBuf::from("video.mkv");
        let old = Arc::new(OnceCell::new());
        let newer = Arc::new(OnceCell::new());

        map.lock().unwrap().insert(key.clone(), old.clone());
        remove_if_same(&map, key.as_path(), &old);
        assert!(map.lock().unwrap().is_empty());

        map.lock().unwrap().insert(key.clone(), newer.clone());
        remove_if_same(&map, key.as_path(), &old);
        assert!(map.lock().unwrap().get(&key).is_some_and(|c| Arc::ptr_eq(c, &newer)));

        remove_if_same(&map, key.as_path(), &newer);
        assert!(map.lock().unwrap().is_empty());
    }

    #[test]
    fn temp_part_paths_are_unique_in_same_dir() {
        let target = PathBuf::from("/tmp/cache/thumb.jpg");
        let a = temp_part(&target);
        let b = temp_part(&target);

        assert_ne!(a, b);
        assert_eq!(a.parent(), target.parent());
        assert_eq!(b.parent(), target.parent());
        assert_eq!(a.extension().and_then(|e| e.to_str()), Some("part"));
        assert_eq!(b.extension().and_then(|e| e.to_str()), Some("part"));
    }

    #[test]
    fn write_atomic_replaces_file_and_cleans_up_on_failure() {
        let dir = std::env::temp_dir().join(format!("tinystream-atomic-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let file = dir.join("thumb.jpg");
        write_atomic(&file, b"first").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"first");

        write_atomic(&file, b"second").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"second");

        let as_dir = dir.join("existing-dir");
        std::fs::create_dir(&as_dir).unwrap();
        assert!(write_atomic(&as_dir, b"fail").is_err());

        let leftover_parts: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "part"))
            .collect();
        assert!(leftover_parts.is_empty());

        std::fs::remove_dir_all(dir).unwrap();
    }
}
