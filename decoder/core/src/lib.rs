// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files to PCM for the music players: stereo float frames at the rate sound goes out at, read
//! through whatever the player reads files with (synchronous requests in a browser worker, OkHttp
//! on Android), and one track after the other without a gap (see [`sequence`]).

pub mod sequence;

use std::fmt;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, LazyLock};

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler};
use symphonia::core::audio::{ChannelLabel, Channels, Position};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as Symphonia;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;

/// Where a file's bytes come from.
pub trait RangeSource: Send + Sync {
    /// How long the file is, in bytes.
    fn len(&self) -> io::Result<u64>;

    /// Bytes `start..=end`.
    fn read_range(&self, start: u64, end: u64) -> io::Result<Vec<u8>>;
}

/// What went wrong, in words to show.
#[derive(Debug, Clone)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn error(what: &str, e: impl fmt::Display) -> Error {
    Error(format!("{what}: {e}"))
}

static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    #[cfg(feature = "opus")]
    codecs.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
    codecs
});

const BLOCK: u64 = 512 * 1024;
const KEEP: usize = 12;

/// A file read in blocks as it's needed, keeping the last few.
struct Remote {
    source: Arc<dyn RangeSource>,
    len: u64,
    pos: u64,
    blocks: Vec<(u64, Vec<u8>)>,
}

impl Remote {
    fn block(&mut self, index: u64) -> io::Result<&[u8]> {
        if let Some(i) = self.blocks.iter().position(|(b, _)| *b == index) {
            let entry = self.blocks.remove(i);
            self.blocks.push(entry);
        } else {
            let start = index * BLOCK;
            let end = (start + BLOCK).min(self.len) - 1;
            let data = self.source.read_range(start, end)?;

            if self.blocks.len() >= KEEP {
                self.blocks.remove(0);
            }

            self.blocks.push((index, data));
        }
        Ok(&self.blocks.last().unwrap().1)
    }
}

impl Read for Remote {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }

        let pos = self.pos;
        let block = self.block(pos / BLOCK)?;
        let offset = (pos % BLOCK) as usize;

        if offset >= block.len() {
            return Ok(0);
        }

        let n = buf.len().min(block.len() - offset);
        buf[..n].copy_from_slice(&block[offset..offset + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Remote {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::End(d) => self.len as i64 + d,
            SeekFrom::Current(d) => self.pos as i64 + d,
        };

        if pos < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"));
        }

        self.pos = pos as u64;
        Ok(self.pos)
    }
}

impl MediaSource for Remote {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

const CHUNK: usize = 1024;

/// A fixed-ratio resampler fed whatever comes, which keeps what doesn't fill a chunk yet.
struct Rate {
    fft: Fft<f32>,
    pending: Vec<f32>,
    out: Vec<f32>,
    skip: usize,
    taken: u64,
    given: u64,
    ratio: f64,
}

impl Rate {
    fn new(from: u32, to: u32) -> Result<Self, Error> {
        let fft = Fft::<f32>::new(from as usize, to as usize, CHUNK, 2, FixedSync::Input)
            .map_err(|e| error("resampler", e))?;

        let out = vec![0.0; fft.output_frames_max() * 2];
        let skip = fft.output_delay();
        Ok(Self { fft, pending: Vec::new(), out, skip, taken: 0, given: 0, ratio: to as f64 / from as f64 })
    }

    fn run(&mut self, frames: usize, partial: Option<usize>, into: &mut Vec<f32>) {
        let input = InterleavedSlice::new(&self.pending[..], 2, frames).expect("input fits");
        let cap = self.out.len() / 2;
        let mut output = InterleavedSlice::new_mut(&mut self.out[..], 2, cap).expect("output fits");
        let mut indexing = Indexing::new();
        indexing.partial_len = partial;
        let Ok((_, written)) = self.fft.process_into_buffer(&input, &mut output, Some(&indexing)) else { return };
        let drop = self.skip.min(written);
        self.skip -= drop;
        into.extend_from_slice(&self.out[drop * 2..written * 2]);
        self.given += (written - drop) as u64;
    }

    fn push(&mut self, samples: &[f32], into: &mut Vec<f32>) {
        self.pending.extend_from_slice(samples);
        self.taken += (samples.len() / 2) as u64;

        while self.pending.len() >= CHUNK * 2 {
            self.run(CHUNK, None, into);
            self.pending.drain(..CHUNK * 2);
        }
    }

    /// Whatever's left, and the tail the resampler still holds, cut to exactly as long as it should
    /// be.
    fn finish(&mut self, into: &mut Vec<f32>) {
        let expected = (self.taken as f64 * self.ratio).round() as u64;
        let left = self.pending.len() / 2;
        self.pending.resize(CHUNK * 2, 0.0);
        self.run(CHUNK, Some(left), into);
        self.pending.iter_mut().for_each(|s| *s = 0.0);
        let mut guard = 0;

        while self.given < expected && guard < 64 {
            self.run(CHUNK, Some(0), into);
            guard += 1;
        }

        if self.given > expected {
            let extra = (self.given - expected) as usize;
            into.truncate(into.len().saturating_sub(extra * 2));
            self.given = expected;
        }

        self.pending.clear();
    }
}

fn position_weights(pos: Position) -> (f32, f32) {
    const K: f32 = std::f32::consts::FRAC_1_SQRT_2;

    match pos {
        Position::FRONT_LEFT => (1.0, 0.0),
        Position::FRONT_RIGHT => (0.0, 1.0),
        Position::FRONT_CENTER => (K, K),
        Position::REAR_LEFT | Position::SIDE_LEFT | Position::FRONT_LEFT_CENTER => (K, 0.0),
        Position::REAR_RIGHT | Position::SIDE_RIGHT | Position::FRONT_RIGHT_CENTER => (0.0, K),
        Position::REAR_CENTER => (0.5, 0.5),
        Position::LFE1 | Position::LFE2 => (0.0, 0.0),
        _ => (0.0, 0.0),
    }
}

fn stereo(src: &[f32], channels: &Channels, into: &mut Vec<f32>) {
    match channels.count() {
        0 => {},
        1 => src.iter().for_each(|&s| into.extend_from_slice(&[s, s])),
        2 => into.extend_from_slice(src),
        n => {
            let weights: Vec<(f32, f32)> = match channels {
                Channels::Positioned(positions) => positions.iter().map(position_weights).collect(),
                Channels::Custom(labels) => labels
                    .iter()
                    .map(|label| match label {
                        ChannelLabel::Positioned(pos) => position_weights(*pos),
                        _ => (0.0, 0.0),
                    })
                    .collect(),
                _ => {
                    for f in src.chunks_exact(n) {
                        into.push(f[0]);
                        into.push(f[1]);
                    }
                    return;
                },
            };

            let max_l: f32 = weights.iter().map(|(l, _)| *l).sum();
            let max_r: f32 = weights.iter().map(|(_, r)| *r).sum();
            let norm = max_l.max(max_r);

            if norm == 0.0 {
                for _ in src.chunks_exact(n) {
                    into.push(0.0);
                    into.push(0.0);
                }
                return;
            }

            let scale = 1.0 / norm;

            for f in src.chunks_exact(n) {
                let mut l = 0.0;
                let mut r = 0.0;

                for (&s, &(wl, wr)) in f.iter().zip(&weights) {
                    l += s * wl;
                    r += s * wr;
                }

                into.push(l * scale);
                into.push(r * scale);
            }
        },
    }
}

/// One file being played.
pub struct Track {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    id: u32,
    rate: u32,
    out_rate: u32,
    duration: f64,
    resampler: Option<Rate>,
    ready: Vec<f32>,
    taken: usize,
    scratch: Vec<f32>,
    skip: u64,
    pub gain: f32,
    done: bool,
}

impl Track {
    /// Opens a file `size` bytes long (0 to ask the source; `ext` helps guess the format) to play
    /// at `out_rate`.
    pub fn open(source: Arc<dyn RangeSource>, size: u64, ext: &str, out_rate: u32) -> Result<Track, Error> {
        let len = if size > 0 { size } else { source.len().map_err(|e| Error(e.to_string()))? };

        if len == 0 {
            return Err(Error("the file is empty".into()));
        }

        let remote = Remote { source, len, pos: 0, blocks: Vec::new() };
        let mss = MediaSourceStream::new(Box::new(remote), Default::default());
        let mut hint = Hint::new();
        hint.with_extension(ext);

        let format = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| error("unsupported file", e))?;

        let track = format.default_track(TrackType::Audio).ok_or_else(|| Error("no audio in this file".into()))?;

        let params =
            track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| Error("no audio in this file".into()))?;

        let decoder = CODECS
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| error("unsupported codec", e))?;

        let rate = params.sample_rate.ok_or_else(|| Error("unknown sample rate".into()))?;

        let duration = match (track.num_frames, track.time_base) {
            (Some(n), Some(tb)) => n as f64 * tb.numer.get() as f64 / tb.denom.get() as f64,
            (Some(n), None) => n as f64 / rate as f64,
            _ => 0.0,
        };

        let id = track.id;
        let resampler = if rate == out_rate { None } else { Some(Rate::new(rate, out_rate)?) };

        Ok(Track {
            format,
            decoder,
            id,
            rate,
            out_rate,
            duration,
            resampler,
            ready: Vec::new(),
            taken: 0,
            scratch: Vec::new(),
            skip: 0,
            gain: 1.0,
            done: false,
        })
    }

    /// Seconds long, as far as the file says; 0 when it doesn't.
    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// The file's own rate.
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// Moves to `secs` in, to the sample.
    pub fn seek(&mut self, secs: f64) -> Result<(), Error> {
        // Half a frame on, so a time worked out from a frame count doesn't round to the one before.
        let secs = secs.max(0.0) + 0.5 / self.rate as f64;
        let time = Time::try_from_secs_f64(secs).ok_or_else(|| Error("bad position".into()))?;

        let to = self
            .format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.id) })
            .map_err(|e| error("can't seek", e))?;

        self.decoder.reset();
        let behind = (to.required_ts.get() - to.actual_ts.get()).max(0) as u64;
        let tb = self.format.tracks().iter().find(|t| t.id == self.id).and_then(|t| t.time_base);

        self.skip = match tb {
            Some(tb) => {
                (behind as f64 * tb.numer.get() as f64 / tb.denom.get() as f64 * self.rate as f64).round() as u64
            },
            None => behind,
        };

        if self.resampler.is_some() {
            self.resampler = Some(Rate::new(self.rate, self.out_rate)?);
        }

        self.ready.clear();
        self.taken = 0;
        self.done = false;
        Ok(())
    }

    fn decode_more(&mut self) -> Result<(), Error> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return self.finish(),
                Err(Symphonia::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => return self.finish(),
                Err(Symphonia::ResetRequired) => return self.finish(),
                Err(e) => return Err(error("can't read the file", e)),
            };

            if packet.track_id != self.id {
                continue;
            }

            let buf = match self.decoder.decode(&packet) {
                Ok(b) => b,
                Err(Symphonia::DecodeError(_)) => continue,
                Err(e) => return Err(error("can't decode", e)),
            };

            let spec_channels = buf.spec().channels();
            let channels = spec_channels.count().max(1);
            self.scratch.clear();
            buf.copy_to_vec_interleaved::<f32>(&mut self.scratch);
            let mut frames = &self.scratch[..];

            if self.skip > 0 {
                let n = (self.skip as usize).min(frames.len() / channels);
                frames = &frames[n * channels..];
                self.skip -= n as u64;
            }

            let mut two = Vec::with_capacity(frames.len() / channels * 2);
            stereo(frames, spec_channels, &mut two);

            match &mut self.resampler {
                Some(r) => r.push(&two, &mut self.ready),
                None => self.ready.extend_from_slice(&two),
            }

            if self.ready.len() > self.taken {
                return Ok(());
            }
        }
    }

    fn finish(&mut self) -> Result<(), Error> {
        if let Some(r) = &mut self.resampler {
            r.finish(&mut self.ready);
        }

        self.done = true;
        Ok(())
    }

    /// Fills `out` with stereo frames; returns how many. Fewer than fit means it's over.
    pub fn read(&mut self, out: &mut [f32]) -> Result<usize, Error> {
        let want = out.len() / 2;
        let mut written = 0;

        while written < want {
            if self.taken >= self.ready.len() {
                if self.done {
                    break;
                }

                if self.taken > 0 {
                    self.ready.drain(..self.taken);
                    self.taken = 0;
                }

                self.decode_more()?;
                continue;
            }

            let available = (self.ready.len() - self.taken) / 2;
            let n = available.min(want - written);
            let src = &self.ready[self.taken..self.taken + n * 2];

            for (o, s) in out[written * 2..(written + n) * 2].iter_mut().zip(src) {
                *o = s * self.gain;
            }

            self.taken += n * 2;
            written += n;
        }

        Ok(written)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const K: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const EPS: f32 = 1e-6;

    fn assert_close(actual: &[f32], expected: &[f32]) {
        assert_eq!(actual.len(), expected.len());
        for (i, (a, e)) in actual.iter().zip(expected).enumerate() {
            assert!((a - e).abs() < EPS, "index {i}: actual={a}, expected={e}");
        }
    }

    #[test]
    fn stereo_mono_1_0() {
        let channels = Channels::Positioned(Position::FRONT_CENTER);
        let mut out = Vec::new();
        stereo(&[0.25, -0.5], &channels, &mut out);
        assert_close(&out, &[0.25, 0.25, -0.5, -0.5]);
    }

    #[test]
    fn stereo_2_0() {
        let channels = Channels::Positioned(Position::FRONT_LEFT | Position::FRONT_RIGHT);
        let mut out = Vec::new();
        stereo(&[0.25, -0.5, 0.75, 1.0], &channels, &mut out);
        assert_close(&out, &[0.25, -0.5, 0.75, 1.0]);
    }

    #[test]
    fn stereo_quad_4_0() {
        let channels = Channels::Positioned(
            Position::FRONT_LEFT | Position::FRONT_RIGHT | Position::REAR_LEFT | Position::REAR_RIGHT,
        );
        let norm = 1.0 + K;
        let mut out = Vec::new();
        // FL=1.0, FR=0.0, RL=0.5, RR=0.25
        stereo(&[1.0, 0.0, 0.5, 0.25], &channels, &mut out);
        assert_close(&out, &[(1.0 + K * 0.5) / norm, (K * 0.25) / norm]);
    }

    #[test]
    fn stereo_5_0() {
        let channels = Channels::Positioned(
            Position::FRONT_LEFT
                | Position::FRONT_RIGHT
                | Position::FRONT_CENTER
                | Position::REAR_LEFT
                | Position::REAR_RIGHT,
        );
        let norm = 1.0 + 2.0 * K;
        let mut out = Vec::new();
        // FL=1.0, FR=0.2, FC=0.4, RL=0.6, RR=0.8
        stereo(&[1.0, 0.2, 0.4, 0.6, 0.8], &channels, &mut out);
        assert_close(&out, &[(1.0 + K * 0.4 + K * 0.6) / norm, (0.2 + K * 0.4 + K * 0.8) / norm]);
    }

    #[test]
    fn stereo_5_1() {
        let channels = Channels::Positioned(
            Position::FRONT_LEFT
                | Position::FRONT_RIGHT
                | Position::FRONT_CENTER
                | Position::LFE1
                | Position::REAR_LEFT
                | Position::REAR_RIGHT,
        );
        let norm = 1.0 + 2.0 * K;
        let mut out = Vec::new();
        // FL=1.0, FR=0.2, FC=0.4, LFE1=0.9 (skipped), RL=0.6, RR=0.8
        stereo(&[1.0, 0.2, 0.4, 0.9, 0.6, 0.8], &channels, &mut out);
        assert_close(&out, &[(1.0 + K * 0.4 + K * 0.6) / norm, (0.2 + K * 0.4 + K * 0.8) / norm]);
    }

    #[test]
    fn stereo_7_1() {
        let channels = Channels::Positioned(
            Position::FRONT_LEFT
                | Position::FRONT_RIGHT
                | Position::FRONT_CENTER
                | Position::LFE1
                | Position::REAR_LEFT
                | Position::REAR_RIGHT
                | Position::SIDE_LEFT
                | Position::SIDE_RIGHT,
        );
        let norm = 1.0 + 3.0 * K;
        let mut out = Vec::new();
        // FL=1.0, FR=0.1, FC=0.2, LFE1=0.9 (skipped), RL=0.3, RR=0.4, SL=0.5, SR=0.6
        stereo(&[1.0, 0.1, 0.2, 0.9, 0.3, 0.4, 0.5, 0.6], &channels, &mut out);
        assert_close(&out, &[(1.0 + K * 0.2 + K * 0.3 + K * 0.5) / norm, (0.1 + K * 0.2 + K * 0.4 + K * 0.6) / norm]);
    }
}
