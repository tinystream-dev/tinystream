// SPDX-License-Identifier: AGPL-3.0-or-later

//! Full-file MP4 transcodes cached on disk for offline downloads (#149).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};

use crate::events::Event;
use crate::media::clip::{self, HEIGHTS};
use crate::state::AppState;

/// How much room downloadable transcodes get before the ones fetched least lately go.
const MAX_CACHE_BYTES: u64 = 16 << 30;

/// How long a cached transcode stays after it was last created or downloaded.
const KEEP_FOR: Duration = Duration::from_secs(7 * 86400);

/// Orphan `.part` files left by an interruption are removed after a day.
const PART_KEEP_FOR: Duration = Duration::from_secs(86400);

const CONCURRENCY: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Queued,
    Transcoding,
    Ready,
    Failed,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Transcoding => "transcoding",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub id: String,
    pub video_id: i64,
    pub height: i32,
    pub audio: Option<usize>,
    pub state: State,
    pub progress: f32,
    pub error: Option<String>,
    pub bytes: Option<u64>,
    pub width: Option<i32>,
    pub height_px: Option<i32>,
    pub file: Option<String>,
}

impl Snapshot {
    fn ready(id: String, video_id: i64, height: i32, audio: Option<usize>, bytes: u64) -> Self {
        Self {
            file: Some(file_url(video_id, &id)),
            id,
            video_id,
            height,
            audio,
            state: State::Ready,
            progress: 1.0,
            error: None,
            bytes: Some(bytes),
            width: None,
            height_px: None,
        }
    }

    fn event(&self, watchers: &HashSet<i64>) -> Event {
        Event::TranscodeChanged {
            id: self.id.clone(),
            video_id: self.video_id,
            users: watchers.iter().copied().collect(),
            state: self.state.as_str().into(),
            progress: self.progress,
            error: self.error.clone(),
            bytes: self.bytes.and_then(|b| i64::try_from(b).ok()),
            file: self.file.clone(),
        }
    }
}

pub struct Request {
    pub video_id: i64,
    pub source: PathBuf,
    pub source_size: i64,
    pub source_mtime: i64,
    pub height: i32,
    pub audio: Option<usize>,
    pub user_id: i64,
}

struct Job {
    id: String,
    video_id: i64,
    source: PathBuf,
    height: i32,
    audio: Option<usize>,
    state: State,
    progress: f32,
    error: Option<String>,
    bytes: Option<u64>,
    width: Option<i32>,
    height_px: Option<i32>,
    cancel: Arc<AtomicBool>,
    watchers: HashSet<i64>,
}

impl Job {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            id: self.id.clone(),
            video_id: self.video_id,
            height: self.height,
            audio: self.audio,
            state: self.state,
            progress: self.progress,
            error: self.error.clone(),
            bytes: self.bytes,
            width: self.width,
            height_px: self.height_px,
            file: (self.state == State::Ready).then(|| file_url(self.video_id, &self.id)),
        }
    }
}

#[derive(Default)]
struct Inner {
    jobs: HashMap<String, Job>,
    waiting: VecDeque<String>,
    running: HashSet<String>,
}

impl Inner {
    fn finish_cancelled(&mut self, id: &str, out: &Path) -> Option<Event> {
        let _ = std::fs::remove_file(out);
        let _ = std::fs::remove_file(out.with_extension("part"));

        let empty = self.jobs.get(id).is_none_or(|job| job.watchers.is_empty());
        if empty {
            self.jobs.remove(id);
            return None;
        }

        self.waiting.push_back(id.to_string());
        let job = self.jobs.get_mut(id)?;
        job.state = State::Queued;
        job.progress = 0.0;
        job.error = None;
        job.cancel = Arc::new(AtomicBool::new(false));
        Some(job.snapshot().event(&job.watchers))
    }
}

#[derive(Default)]
pub struct Transcodes {
    inner: Mutex<Inner>,
}

pub fn file_url(video_id: i64, key: &str) -> String {
    format!("/api/media/{video_id}/transcodes/{key}")
}

pub fn dir(state: &AppState) -> PathBuf {
    state.paths.cache_dir().join("transcodes")
}

pub fn build_key(video_id: i64, height: i32, audio: Option<usize>, source_size: i64, source_mtime: i64) -> String {
    let audio_tag = match audio {
        Some(i) => format!("a{i}"),
        None => "none".into(),
    };
    let mut hasher = Sha256::new();
    hasher.update(format!("{video_id}:{height}:{audio_tag}:{source_size}:{source_mtime}").as_bytes());
    let digest = hasher.finalize();
    let hash = hex::encode(&digest[..8]);
    format!("{video_id}-{height}p-{audio_tag}-{hash}")
}

pub fn parse_key(key: &str) -> Option<(i64, i32, Option<usize>)> {
    let mut parts = key.split('-');
    let vid_s = parts.next()?;
    let height_s = parts.next()?;
    let audio_s = parts.next()?;
    let hash_s = parts.next()?;
    if parts.next().is_some() {
        return None;
    }

    let video_id: i64 = vid_s.parse().ok().filter(|&v| v > 0)?;
    if video_id.to_string() != vid_s {
        return None;
    }

    let height_num = height_s.strip_suffix('p')?;
    let height: i32 = height_num.parse().ok()?;
    if height.to_string() != height_num || !HEIGHTS.contains(&height) {
        return None;
    }

    let audio = if audio_s == "none" {
        None
    } else {
        let num = audio_s.strip_prefix('a')?;
        let idx: usize = num.parse().ok()?;
        if idx.to_string() != num {
            return None;
        }
        Some(idx)
    };

    if hash_s.len() != 16 || !hash_s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }

    Some((video_id, height, audio))
}

pub fn file_path(state: &AppState, video_id: i64, key: &str) -> Option<(PathBuf, i32)> {
    let (parsed_video, height, _) = parse_key(key)?;
    (parsed_video == video_id).then(|| (dir(state).join(format!("{key}.mp4")), height))
}

/// Marks a cached transcode as just used, so it stays longer before LRU eviction.
pub fn touch(file: &Path) {
    let _ = std::fs::File::options().write(true).open(file).and_then(|f| f.set_modified(SystemTime::now()));
}

impl Transcodes {
    pub fn spawn(self: Arc<Self>, state: Arc<AppState>) {
        tokio::spawn(async move {
            self.prune(&state, HashSet::new(), true).await;

            let mut interval = tokio::time::interval(Duration::from_secs(3600));
            interval.tick().await;

            loop {
                interval.tick().await;
                let protect = self.protected_keys();
                self.prune(&state, protect, false).await;
            }
        });
    }

    fn protected_keys(&self) -> HashSet<String> {
        let inner = self.inner.lock().unwrap();
        inner.waiting.iter().chain(inner.running.iter()).cloned().collect()
    }

    async fn prune(&self, state: &AppState, protect: HashSet<String>, remove_all_parts: bool) {
        let dir = dir(state);
        let removed =
            tokio::task::spawn_blocking(move || prune_dir(&dir, MAX_CACHE_BYTES, KEEP_FOR, &protect, remove_all_parts))
                .await
                .unwrap_or_default();

        if !removed.is_empty() {
            let mut inner = self.inner.lock().unwrap();

            for key in removed {
                if inner.jobs.get(&key).is_some_and(|j| j.state == State::Ready) {
                    inner.jobs.remove(&key);
                }
            }
        }
    }

    pub fn prepare(self: &Arc<Self>, state: &Arc<AppState>, req: Request) -> Snapshot {
        let id = build_key(req.video_id, req.height, req.audio, req.source_size, req.source_mtime);
        let out = dir(state).join(format!("{id}.mp4"));
        let disk_bytes = std::fs::metadata(&out).ok().filter(|m| m.is_file() && m.len() > 0).map(|m| m.len());

        if let Some(bytes) = disk_bytes {
            touch(&out);
            let mut inner = self.inner.lock().unwrap();

            let snap = match inner.jobs.get_mut(&id) {
                Some(job) if job.state == State::Ready => {
                    job.watchers.insert(req.user_id);
                    job.bytes = Some(bytes);
                    job.snapshot()
                },
                _ => {
                    let mut watchers = HashSet::new();
                    watchers.insert(req.user_id);
                    let job = Job {
                        id: id.clone(),
                        video_id: req.video_id,
                        source: req.source,
                        height: req.height,
                        audio: req.audio,
                        state: State::Ready,
                        progress: 1.0,
                        error: None,
                        bytes: Some(bytes),
                        width: None,
                        height_px: None,
                        cancel: Arc::new(AtomicBool::new(false)),
                        watchers,
                    };
                    let snap = job.snapshot();
                    inner.jobs.insert(id, job);
                    snap
                },
            };

            return snap;
        }

        let (snap, event) = {
            let mut inner = self.inner.lock().unwrap();

            if let Some(job) = inner.jobs.get_mut(&id)
                && matches!(job.state, State::Queued | State::Transcoding)
            {
                job.watchers.insert(req.user_id);
                return job.snapshot();
            }

            let mut watchers = HashSet::new();
            watchers.insert(req.user_id);

            let job = Job {
                id: id.clone(),
                video_id: req.video_id,
                source: req.source,
                height: req.height,
                audio: req.audio,
                state: State::Queued,
                progress: 0.0,
                error: None,
                bytes: None,
                width: None,
                height_px: None,
                cancel: Arc::new(AtomicBool::new(false)),
                watchers,
            };

            let snap = job.snapshot();
            let event = snap.event(&job.watchers);
            inner.jobs.insert(id.clone(), job);
            inner.waiting.push_back(id);
            (snap, event)
        };

        state.events.send(event);
        self.kick(state);
        snap
    }

    pub fn get(&self, state: &AppState, key: &str) -> Option<Snapshot> {
        let (video_id, height, audio) = parse_key(key)?;
        let out = dir(state).join(format!("{key}.mp4"));
        let disk_bytes = std::fs::metadata(&out).ok().filter(|m| m.is_file() && m.len() > 0).map(|m| m.len());

        let mut inner = self.inner.lock().unwrap();

        if let Some(job) = inner.jobs.get(key) {
            if job.state != State::Ready {
                return Some(job.snapshot());
            }

            if let Some(bytes) = disk_bytes {
                let mut snap = job.snapshot();
                snap.bytes = Some(bytes);
                return Some(snap);
            }

            inner.jobs.remove(key);
            return None;
        }

        disk_bytes.map(|bytes| Snapshot::ready(key.to_string(), video_id, height, audio, bytes))
    }

    pub fn cancel(&self, key: &str, user_id: i64) -> bool {
        if parse_key(key).is_none() {
            return false;
        }

        let mut inner = self.inner.lock().unwrap();
        let Some(job) = inner.jobs.get_mut(key) else {
            return false;
        };

        if !matches!(job.state, State::Queued | State::Transcoding) || !job.watchers.remove(&user_id) {
            return false;
        }

        if !job.watchers.is_empty() {
            return true;
        }

        match job.state {
            State::Queued => {
                inner.waiting.retain(|k| k != key);
                inner.jobs.remove(key);
                true
            },
            State::Transcoding => {
                job.cancel.store(true, Ordering::Relaxed);
                true
            },
            State::Ready | State::Failed => false,
        }
    }

    fn kick(self: &Arc<Self>, state: &Arc<AppState>) {
        loop {
            let next = {
                let mut inner = self.inner.lock().unwrap();

                if inner.running.len() >= CONCURRENCY {
                    return;
                }

                let Some(id) = inner.waiting.pop_front() else {
                    return;
                };

                let Some(job) = inner.jobs.get_mut(&id) else {
                    continue;
                };

                job.state = State::Transcoding;
                job.progress = 0.0;
                job.error = None;
                let source = job.source.clone();
                let height = job.height;
                let audio = job.audio;
                let cancel = job.cancel.clone();
                let event = job.snapshot().event(&job.watchers);
                inner.running.insert(id.clone());
                (id, source, height, audio, cancel, event)
            };

            let (id, source, height, audio, cancel, event) = next;
            state.events.send(event);

            let (this, state) = (self.clone(), state.clone());

            tokio::spawn(async move {
                this.run_job(state, id, source, height, audio, cancel).await;
            });
        }
    }

    async fn run_job(
        self: &Arc<Self>,
        state: Arc<AppState>,
        id: String,
        source: PathBuf,
        height: i32,
        audio: Option<usize>,
        cancel: Arc<AtomicBool>,
    ) {
        let _busy = state.media.busy.hold();
        let cache_dir = dir(&state);
        let out = cache_dir.join(format!("{id}.mp4"));

        let result = if cancel.load(Ordering::Relaxed) {
            Err(anyhow::anyhow!("cancelled"))
        } else if let Err(e) = std::fs::create_dir_all(&cache_dir) {
            Err(e.into())
        } else {
            let hw = state.media.hw.device();
            let this_p = self.clone();
            let state_p = state.clone();
            let id_p = id.clone();
            let out_p = out.clone();
            let cancel_p = cancel.clone();

            match tokio::task::spawn_blocking(move || {
                let mut last_sent = -1.0f32;
                let mut last_at = Instant::now();

                clip::transcode(
                    &source,
                    height,
                    audio,
                    &out_p,
                    hw.as_ref(),
                    &mut |p| {
                        let now = Instant::now();
                        let should_send =
                            p - last_sent >= 0.02 || now.duration_since(last_at) >= Duration::from_millis(500);
                        let event = {
                            let mut inner = this_p.inner.lock().unwrap();
                            let Some(job) = inner.jobs.get_mut(&id_p) else {
                                return;
                            };
                            job.progress = p;
                            should_send.then(|| job.snapshot().event(&job.watchers))
                        };

                        if let Some(event) = event {
                            last_sent = p;
                            last_at = now;
                            state_p.events.send(event);
                        }
                    },
                    &cancel_p,
                )
            })
            .await
            {
                Ok(r) => r,
                Err(e) => Err(anyhow::anyhow!("transcoding failed: {e}")),
            }
        };

        let mut protect = None;
        let event = {
            let mut inner = self.inner.lock().unwrap();
            inner.running.remove(&id);

            match result {
                Ok(rendered) => {
                    let bytes = std::fs::metadata(&out).map(|m| m.len()).ok();
                    let mut p: HashSet<String> = inner.waiting.iter().chain(inner.running.iter()).cloned().collect();
                    p.insert(id.clone());
                    protect = Some(p);

                    inner.jobs.get_mut(&id).map(|job| {
                        job.state = State::Ready;
                        job.progress = 1.0;
                        job.error = None;
                        job.bytes = bytes;
                        job.width = Some(rendered.width);
                        job.height_px = Some(rendered.height);
                        job.snapshot().event(&job.watchers)
                    })
                },
                Err(e) => {
                    if cancel.load(Ordering::Relaxed) {
                        inner.finish_cancelled(&id, &out)
                    } else {
                        tracing::warn!("transcoding download {id} failed: {e:#}");
                        inner.jobs.get_mut(&id).map(|job| {
                            job.state = State::Failed;
                            job.error = Some(format!("{e:#}"));
                            job.snapshot().event(&job.watchers)
                        })
                    }
                },
            }
        };

        if let Some(event) = event {
            state.events.send(event);
        }

        if let Some(protect) = protect {
            let this = self.clone();
            let state = state.clone();
            tokio::spawn(async move {
                this.prune(&state, protect, false).await;
            });
        }

        self.kick(&state);
    }
}

fn prune_dir(
    dir: &Path,
    room: u64,
    keep_for: Duration,
    protect: &HashSet<String>,
    remove_all_parts: bool,
) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let now = SystemTime::now();
    let mut files: Vec<(SystemTime, u64, String, PathBuf)> = Vec::new();
    let mut removed = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let Ok(modified) = meta.modified() else { continue };
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();

        if path.extension().is_some_and(|e| e == "part") {
            let stale = now.duration_since(modified).unwrap_or_default() > PART_KEEP_FOR;
            if (remove_all_parts || stale) && !protect.contains(&stem) {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }

        files.push((modified, meta.len(), stem, path));
    }

    files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut used: u64 = files.iter().filter(|(_, _, stem, _)| protect.contains(stem)).map(|(_, len, _, _)| *len).sum();

    for (at, len, stem, path) in files {
        if protect.contains(&stem) {
            continue;
        }

        let old = now.duration_since(at).unwrap_or_default() > keep_for;

        if old || used + len > room {
            if std::fs::remove_file(&path).is_ok() {
                removed.push(stem);
            }
        } else {
            used += len;
        }
    }

    if !removed.is_empty() {
        tracing::debug!("removed {} cached downloadable transcodes", removed.len());
    }

    removed
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn key_roundtrip_and_rejects_traversal() {
        let k1 = build_key(42, 720, Some(2), 123_456, 99);
        assert_eq!(parse_key(&k1), Some((42, 720, Some(2))));

        let k2 = build_key(42, 1080, None, 123_456, 99);
        assert_eq!(parse_key(&k2), Some((42, 1080, None)));
        assert_ne!(k1, k2);
        assert_ne!(k1, build_key(42, 720, Some(2), 123_457, 99));

        for bad in [
            "",
            "../etc/passwd",
            "42-720p-a2-0123456789abcdef/../../x",
            "0-720p-none-0123456789abcdef",
            "42-360p-none-0123456789abcdef",
            "42-720p-x2-0123456789abcdef",
            "42-720p-a01-0123456789abcdef",
            "42-720p-none-0123456789ABCDEF",
            "42-720p-none-short",
        ] {
            assert_eq!(parse_key(bad), None, "{bad}");
        }
    }

    fn write_entry(dir: &Path, name: &str, len: usize, days_ago: u64) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, vec![0; len]).unwrap();
        let at = SystemTime::now() - Duration::from_secs(days_ago * 86400);
        fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
        path
    }

    #[test]
    fn prune_keeps_protected_and_evicts_expired_then_lru() {
        let dir = std::env::temp_dir().join(format!("tinystream-transcode-prune-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let newest = write_entry(&dir, "1-720p-none-0000000000000001.mp4", 40, 0);
        let touched = write_entry(&dir, "2-720p-none-0000000000000002.mp4", 40, 4);
        let least = write_entry(&dir, "3-720p-none-0000000000000003.mp4", 40, 3);
        let stale = write_entry(&dir, "4-720p-none-0000000000000004.mp4", 10, 10);
        let protected = write_entry(&dir, "5-720p-none-0000000000000005.mp4", 40, 10);
        let part_active = write_entry(&dir, "6-720p-none-0000000000000006.part", 200, 0);
        let part_old = write_entry(&dir, "7-720p-none-0000000000000007.part", 200, 2);

        touch(&touched);

        let protect = HashSet::from(["5-720p-none-0000000000000005".to_string()]);
        let removed = prune_dir(&dir, 120, Duration::from_secs(7 * 86400), &protect, false);

        assert!(newest.exists());
        assert!(touched.exists());
        assert!(protected.exists());
        assert!(part_active.exists());
        assert!(!least.exists());
        assert!(!stale.exists());
        assert!(!part_old.exists());
        assert_eq!(removed.len(), 2);

        fs::remove_dir_all(dir).unwrap();
    }

    fn make_job(id: &str, state: State, watchers: &[i64]) -> Job {
        Job {
            id: id.to_string(),
            video_id: 1,
            source: PathBuf::from("/tmp/video.mkv"),
            height: 720,
            audio: None,
            state,
            progress: 0.4,
            error: None,
            bytes: None,
            width: None,
            height_px: None,
            cancel: Arc::new(AtomicBool::new(false)),
            watchers: watchers.iter().copied().collect(),
        }
    }

    #[test]
    fn cancel_removes_queued_and_marks_running_only_when_last_watcher_leaves() {
        let transcodes = Transcodes::default();
        let queued = build_key(1, 720, None, 100, 1);
        let running = build_key(1, 480, None, 100, 1);

        {
            let mut inner = transcodes.inner.lock().unwrap();
            inner.jobs.insert(queued.clone(), make_job(&queued, State::Queued, &[10]));
            inner.waiting.push_back(queued.clone());
            inner.jobs.insert(running.clone(), make_job(&running, State::Transcoding, &[10, 20]));
            inner.running.insert(running.clone());
        }

        assert!(transcodes.cancel(&queued, 10));
        {
            let inner = transcodes.inner.lock().unwrap();
            assert!(!inner.jobs.contains_key(&queued));
            assert!(!inner.waiting.contains(&queued));
        }

        // First watcher leaving keeps the running job alive without setting cancel.
        assert!(transcodes.cancel(&running, 10));
        {
            let inner = transcodes.inner.lock().unwrap();
            let job = &inner.jobs[&running];
            assert!(!job.cancel.load(Ordering::Relaxed));
            assert_eq!(job.watchers, HashSet::from([20]));
        }

        // Last watcher leaving marks the running job for cancellation.
        assert!(transcodes.cancel(&running, 20));
        let cancel_flag = {
            let inner = transcodes.inner.lock().unwrap();
            let job = &inner.jobs[&running];
            assert!(job.watchers.is_empty());
            job.cancel.clone()
        };
        assert!(cancel_flag.load(Ordering::Relaxed));

        // If another user re-requests before the worker exits, finishing cleanup re-queues it.
        let dir = std::env::temp_dir().join(format!("tinystream-transcode-requeue-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let out = dir.join(format!("{running}.mp4"));
        let part = out.with_extension("part");
        fs::write(&out, b"stale").unwrap();
        fs::write(&part, b"part").unwrap();

        {
            let mut inner = transcodes.inner.lock().unwrap();
            inner.jobs.get_mut(&running).unwrap().watchers.insert(30);
            let event = inner.finish_cancelled(&running, &out).expect("re-queued event");
            assert!(matches!(event, Event::TranscodeChanged { ref state, .. } if state == "queued"));
            let job = &inner.jobs[&running];
            assert_eq!(job.state, State::Queued);
            assert_eq!(job.progress, 0.0);
            assert!(!job.cancel.load(Ordering::Relaxed));
            assert!(inner.waiting.contains(&running));
        }
        assert!(!out.exists());
        assert!(!part.exists());

        // When no watchers remain, cleanup removes the job entry cleanly.
        {
            let mut inner = transcodes.inner.lock().unwrap();
            inner.jobs.get_mut(&running).unwrap().watchers.clear();
            assert!(inner.finish_cancelled(&running, &out).is_none());
            assert!(!inner.jobs.contains_key(&running));
        }

        fs::remove_dir_all(dir).unwrap();
    }
}
