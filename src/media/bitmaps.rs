// SPDX-License-Identifier: AGPL-3.0-or-later
//! Subtitles drawn as pictures (PGS, VobSub, DVB, XSUB), decoded into what's
//! on screen when.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use serde::Serialize;

use super::ff::{self, Codec, Dict, Packet, ffi};

pub const CODECS: &[ffi::AVCodecID] = &[
    ffi::AV_CODEC_ID_HDMV_PGS_SUBTITLE,
    ffi::AV_CODEC_ID_DVD_SUBTITLE,
    ffi::AV_CODEC_ID_DVB_SUBTITLE,
    ffi::AV_CODEC_ID_XSUB,
];

pub struct Decoder {
    dec: Codec,
    time_base: ffi::AVRational,
    canvas: (i32, i32),
}

/// What a packet puts on screen: its pictures, laid out on `canvas`, from `start` until `end`,
/// or until whatever's shown next when that's infinite.
pub struct Shown {
    pub start: f64,
    pub end: f64,
    pub canvas: (i32, i32),
    sub: ffi::AVSubtitle,
}

impl Decoder {
    /// `canvas` is what the pictures are laid out on when the track doesn't say: the video's size.
    pub fn new(st: &ffi::AVStream, canvas: (i32, i32)) -> anyhow::Result<Self> {
        let par = st.codecpar;
        let decoder = unsafe { ffi::avcodec_find_decoder((*par).codec_id) };

        if decoder.is_null() {
            bail!("no decoder for this subtitle track");
        }

        let mut dec = Codec::alloc(decoder)?;

        unsafe {
            ff::check(ffi::avcodec_parameters_to_context(dec.0, par), "decoder params")?;
            dec.get_mut().pkt_timebase = st.time_base;
        }

        dec.open(&mut Dict::new(&[]))?;
        Ok(Self { dec, time_base: st.time_base, canvas })
    }

    /// When `pkt` is, in seconds.
    pub fn time(&self, pkt: &Packet) -> Option<f64> {
        let p = pkt.get();
        let ts = if p.pts != ffi::AV_NOPTS_VALUE { p.pts } else { p.dts };
        (ts != ffi::AV_NOPTS_VALUE).then(|| ts as f64 * ff::q2d(self.time_base))
    }

    pub fn decode(&mut self, pkt: &Packet) -> Option<Shown> {
        let mut sub: ffi::AVSubtitle = unsafe { std::mem::zeroed() };
        let mut got = 0;
        let r = unsafe { ffi::avcodec_decode_subtitle2(self.dec.0, &mut sub, &mut got, pkt.0) };

        if r < 0 || got == 0 {
            return None;
        }

        let Some(at) = self
            .time(pkt)
            .or_else(|| (sub.pts != ffi::AV_NOPTS_VALUE).then(|| sub.pts as f64 / ffi::AV_TIME_BASE as f64))
        else {
            unsafe { ffi::avsubtitle_free(&mut sub) };
            return None;
        };

        let canvas = match (self.dec.get().width, self.dec.get().height) {
            (w, h) if w > 0 && h > 0 => (w, h),
            _ => self.canvas,
        };

        let end = if sub.end_display_time > sub.start_display_time && sub.end_display_time != u32::MAX {
            at + sub.end_display_time as f64 / 1000.0
        } else {
            f64::INFINITY
        };

        Some(Shown { start: at + sub.start_display_time as f64 / 1000.0, end, canvas, sub })
    }
}

impl Shown {
    pub fn rects(&self) -> impl Iterator<Item = &ffi::AVSubtitleRect> {
        let rects: &[*mut ffi::AVSubtitleRect] = if self.sub.rects.is_null() {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(self.sub.rects, self.sub.num_rects as usize) }
        };

        rects.iter().map(|&r| unsafe { &*r }).filter(|r| {
            r.type_ == ffi::SUBTITLE_BITMAP && r.w > 0 && r.h > 0 && !r.data[0].is_null() && !r.data[1].is_null()
        })
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        unsafe { ffi::avsubtitle_free(&mut self.sub) };
    }
}

/// The colors of a picture's palette, as 0xAARRGGBB.
pub fn palette(r: &ffi::AVSubtitleRect) -> &[u32] {
    unsafe { std::slice::from_raw_parts(r.data[1] as *const u32, 256) }
}

pub fn row(r: &ffi::AVSubtitleRect, y: i32) -> &[u8] {
    unsafe { std::slice::from_raw_parts(r.data[0].add((y * r.linesize[0]) as usize), r.w as usize) }
}

/// A picture as a fast-compressed PNG.
pub fn png(r: &ffi::AVSubtitleRect) -> anyhow::Result<Vec<u8>> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};

    let (w, h) = (r.w as usize, r.h as usize);
    let colors = palette(r);
    let mut lut = [[0u8; 4]; 256];
    for (dst, &argb) in lut.iter_mut().zip(colors.iter()) {
        *dst = [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8, (argb >> 24) as u8];
    }

    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..r.h {
        let src = row(r, y);
        let dst_row = &mut rgba[y as usize * w * 4..(y as usize + 1) * w * 4];
        for (px, &idx) in dst_row.chunks_exact_mut(4).zip(src.iter()) {
            px.copy_from_slice(&lut[idx as usize]);
        }
    }

    let mut out = Vec::with_capacity(w * h / 4);
    let enc = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::NoFilter);
    enc.write_image(&rgba, r.w as u32, r.h as u32, image::ExtendedColorType::Rgba8)
        .context("can't make a picture of these subtitles")?;
    Ok(out)
}

/// A track's pictures being written out, as PNGs one after another and then where each of them
/// starts (and where the last one ends), and how many there are; and when they show, for
/// [`Extraction::finish`] to give.
pub struct Extraction {
    decoder: Option<Decoder>,
    canvas: (i32, i32),
    part: PathBuf,
    file: BufWriter<File>,
    offsets: Vec<u64>,
    cues: Vec<Cue>,
    failed: bool,
}

struct Cue {
    start: f64,
    end: f64,
    canvas: (i32, i32),
    pictures: Vec<Placed>,
}

/// Where picture `id` goes on the track's canvas.
#[derive(Serialize)]
struct Placed {
    id: usize,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Serialize)]
struct Index {
    width: i32,
    height: i32,
    cues: Vec<Shows>,
}

/// Until `end`, or the end when that's null.
#[derive(Serialize)]
struct Shows {
    start: f64,
    end: Option<f64>,
    pictures: Vec<Placed>,
}

impl Extraction {
    pub fn new(st: &ffi::AVStream, canvas: (i32, i32), pictures: &Path) -> anyhow::Result<Self> {
        let decoder = Decoder::new(st, canvas)
            .inspect_err(|e| tracing::warn!("can't read subtitle track #{}: {e:#}", st.index))
            .ok();

        let part = pictures.with_extension("part");
        let file = BufWriter::new(File::create(&part)?);
        Ok(Self { decoder, canvas, part, file, offsets: vec![0], cues: Vec::new(), failed: false })
    }

    pub fn push(&mut self, pkt: &Packet) -> anyhow::Result<()> {
        let Some(shown) = self.decoder.as_mut().and_then(|d| d.decode(pkt)) else { return Ok(()) };

        if let Some(last) = self.cues.last_mut() {
            last.end = last.end.min(shown.start);
        }

        let mut pictures = Vec::new();

        for r in shown.rects() {
            let png = match png(r) {
                Ok(png) => png,
                Err(e) if !self.failed => {
                    tracing::warn!("{e:#}");
                    self.failed = true;
                    continue;
                },
                Err(_) => continue,
            };

            self.file.write_all(&png)?;
            pictures.push(Placed { id: self.offsets.len() - 1, x: r.x, y: r.y, width: r.w, height: r.h });
            self.offsets.push(self.offsets.last().unwrap() + png.len() as u64);
        }

        if !pictures.is_empty() {
            self.cues.push(Cue { start: shown.start, end: shown.end, canvas: shown.canvas, pictures });
        }

        Ok(())
    }

    /// Puts the pictures at `pictures`, and gives what shows when, as JSON.
    pub fn finish(mut self, pictures: &Path) -> anyhow::Result<String> {
        for offset in &self.offsets {
            self.file.write_all(&offset.to_le_bytes())?;
        }

        self.file.write_all(&(self.offsets.len() as u64 - 1).to_le_bytes())?;
        self.file.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&self.part, pictures)?;

        let (width, height) = self.cues.first().map_or(self.canvas, |c| c.canvas);
        let ms = |t: f64| (t * 1000.0).round() / 1000.0;

        let cues = self
            .cues
            .into_iter()
            .filter(|c| c.end > c.start)
            .map(|c| {
                let (sx, sy) = (width as f64 / c.canvas.0 as f64, height as f64 / c.canvas.1 as f64);
                let scale = |v: i32, s: f64| (v as f64 * s).round() as i32;

                let pictures = c
                    .pictures
                    .into_iter()
                    .map(|p| Placed {
                        x: scale(p.x, sx),
                        y: scale(p.y, sy),
                        width: scale(p.width, sx),
                        height: scale(p.height, sy),
                        ..p
                    })
                    .collect();

                Shows { start: ms(c.start), end: c.end.is_finite().then(|| ms(c.end)), pictures }
            })
            .collect();

        Ok(serde_json::to_string(&Index { width, height, cues })?)
    }
}

/// Picture `id` of those an [`Extraction`] put at `path`.
pub fn picture(path: &Path, id: usize) -> anyhow::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut word = [0u8; 8];
    file.seek(SeekFrom::End(-8))?;
    file.read_exact(&mut word)?;
    let count = u64::from_le_bytes(word);
    anyhow::ensure!((id as u64) < count, "there's no such picture");

    let table = count
        .checked_add(2)
        .and_then(|n| n.checked_mul(8))
        .and_then(|n| len.checked_sub(n))
        .context("these pictures are broken")?;

    let mut span = [0u8; 16];
    file.seek(SeekFrom::Start(table + id as u64 * 8))?;
    file.read_exact(&mut span)?;
    let (from, to) = (u64::from_le_bytes(span[..8].try_into()?), u64::from_le_bytes(span[8..].try_into()?));
    anyhow::ensure!(from <= to && to <= table, "these pictures are broken");

    let mut png = vec![0; (to - from) as usize];
    file.seek(SeekFrom::Start(from))?;
    file.read_exact(&mut png)?;
    Ok(png)
}
