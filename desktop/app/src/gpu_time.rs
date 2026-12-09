// SPDX-License-Identifier: AGPL-3.0-or-later

//! How long the GPU spends on each frame and on the passes that ask to be timed, logged once a
//! second. Only in debug builds started with `TINYSTREAM_GPU_TIMES=1`: otherwise the device isn't
//! even asked for timestamps, and every call here does nothing.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use iced_wgpu::wgpu;

/// How many timestamps one frame can take: a frame's two, and two for each timed span.
const MOST: u32 = 64;

static TIMER: Mutex<Option<Timer>> = Mutex::new(None);

/// A frame's spans: a name and the timestamps it starts and ends at.
type Spans = Vec<(&'static str, u32, u32)>;

fn timer() -> MutexGuard<'static, Option<Timer>> {
    TIMER.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether timings were asked for.
pub fn requested() -> bool {
    cfg!(debug_assertions) && std::env::var_os("TINYSTREAM_GPU_TIMES").is_some_and(|value| value != "0")
}

/// What the device needs for timings, when they were asked for and the adapter has it.
pub fn features(adapter: &wgpu::Adapter) -> wgpu::Features {
    if requested() { adapter.features() & wgpu::Features::TIMESTAMP_QUERY } else { wgpu::Features::empty() }
}

/// Starts timing frames on `device`, if it was opened with [`features`].
pub fn start(device: &wgpu::Device, queue: &wgpu::Queue) {
    if !requested() {
        return;
    }
    if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
        tracing::warn!("GPU timings were asked for, but the GPU can't take timestamps");
        return;
    }
    let size = u64::from(MOST) * 8;
    *timer() = Some(Timer {
        set: device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("tinystream timings"),
            ty: wgpu::QueryType::Timestamp,
            count: MOST,
        }),
        resolve: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tinystream timings"),
            size,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        }),
        readback: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tinystream timings readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
        period: f64::from(queue.get_timestamp_period()),
        recording: false,
        spans: Vec::new(),
        reading: None,
        totals: BTreeMap::new(),
        since: Instant::now(),
    });
    tracing::info!("timing the GPU");
}

struct Timer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
    /// Nanoseconds per timestamp tick.
    period: f64,
    /// Whether this frame is being timed: not while the last timed one is still being read.
    recording: bool,
    spans: Spans,
    /// The spans of the frame being read back, and whether the readback has arrived.
    reading: Option<(Spans, Arc<AtomicBool>)>,
    /// Per name, the total milliseconds and how many spans, since the last log.
    totals: BTreeMap<&'static str, (f64, u32)>,
    since: Instant,
}

impl Timer {
    fn take(&mut self, name: &'static str) -> Option<(u32, u32)> {
        if !self.recording {
            return None;
        }
        let next = self.spans.last().map_or(0, |span| span.2 + 1);
        if next + 1 >= MOST {
            return None;
        }
        self.spans.push((name, next, next + 1));
        Some((next, next + 1))
    }

    /// Adds up the last timed frame if it's been read back, and logs once a second.
    fn collect(&mut self) {
        let Some((spans, ready)) = &self.reading else { return };
        if !ready.load(Ordering::Acquire) {
            return;
        }
        let read = if let Ok(view) = self.readback.slice(..).get_mapped_range() {
            let stamps: Vec<u64> = view.as_chunks::<8>().0.iter().map(|bytes| u64::from_ne_bytes(*bytes)).collect();
            for &(name, start, end) in spans {
                let ticks = stamps[end as usize].saturating_sub(stamps[start as usize]);
                let total = self.totals.entry(name).or_default();
                total.0 += ticks as f64 * self.period / 1e6;
                total.1 += 1;
            }
            true
        } else {
            false
        };
        if read {
            self.readback.unmap();
        }
        self.reading = None;

        if self.since.elapsed() >= Duration::from_secs(1) {
            let frames = self.totals.get("frame").map_or(1, |total| total.1.max(1));
            let line: Vec<String> = self
                .totals
                .iter()
                .map(|(name, (ms, count))| {
                    format!(
                        "{name} {:.3} ms ({count}, {:.3} ms a frame)",
                        ms / f64::from(*count),
                        ms / f64::from(frames)
                    )
                })
                .collect();
            tracing::info!("GPU: {}", line.join(", "));
            self.totals.clear();
            self.since = Instant::now();
        }
    }
}

/// Before a frame is drawn: starts timing it, if the last one has been read, with commands to
/// submit first.
pub fn begin(device: &wgpu::Device) -> Option<wgpu::CommandBuffer> {
    let mut timer = timer();
    let timer = timer.as_mut()?;
    let _ = device.poll(wgpu::PollType::Poll);
    timer.collect();
    timer.recording = timer.reading.is_none();
    timer.spans.clear();
    let (start, _) = timer.take("frame")?;
    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("tinystream timings") });
    drop(encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("tinystream frame start"),
        timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
            query_set: &timer.set,
            beginning_of_pass_write_index: Some(start),
            end_of_pass_write_index: None,
        }),
    }));
    Some(encoder.finish())
}

/// After a frame is drawn: commands that end its timing and read it back, to submit last, then
/// call [`submitted`].
pub fn end(device: &wgpu::Device) -> Option<wgpu::CommandBuffer> {
    let mut timer = timer();
    let timer = timer.as_mut()?;
    if !timer.recording {
        return None;
    }
    timer.recording = false;
    let &(_, _, end) = timer.spans.first()?;
    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("tinystream timings") });
    drop(encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("tinystream frame end"),
        timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
            query_set: &timer.set,
            beginning_of_pass_write_index: None,
            end_of_pass_write_index: Some(end),
        }),
    }));
    let used = timer.spans.last().map_or(0, |span| span.2 + 1);
    encoder.resolve_query_set(&timer.set, 0..used, &timer.resolve, 0);
    encoder.copy_buffer_to_buffer(&timer.resolve, 0, &timer.readback, 0, u64::from(used) * 8);
    timer.reading = Some((std::mem::take(&mut timer.spans), Arc::new(AtomicBool::new(false))));
    Some(encoder.finish())
}

/// Once the frame from [`end`] is submitted: asks for its timings back.
pub fn submitted() {
    let timer = timer();
    let Some((_, ready)) = timer.as_ref().and_then(|timer| timer.reading.as_ref()) else { return };
    let ready = ready.clone();
    timer.as_ref().expect("a timer").readback.slice(..).map_async(wgpu::MapMode::Read, move |result| {
        let _ = result;
        ready.store(true, Ordering::Release);
    });
}

/// Timestamps for a span of passes called `name`: the first pass writes the start, the last the
/// end. `None` when the frame isn't being timed.
pub fn span(name: &'static str) -> Option<Span> {
    let mut timer = timer();
    let timer = timer.as_mut()?;
    let (start, end) = timer.take(name)?;
    Some(Span { set: timer.set.clone(), start, end })
}

pub struct Span {
    set: wgpu::QuerySet,
    start: u32,
    end: u32,
}

impl Span {
    /// For a render pass that starts the span, ends it, or both.
    pub fn writes(&self, first: bool, last: bool) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        (first || last).then(|| wgpu::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: first.then_some(self.start),
            end_of_pass_write_index: last.then_some(self.end),
        })
    }
}
