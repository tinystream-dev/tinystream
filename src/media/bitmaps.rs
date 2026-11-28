// SPDX-License-Identifier: AGPL-3.0-or-later
//! Subtitles drawn as pictures (PGS, VobSub, DVB, XSUB), decoded into what's
//! on screen when.

use anyhow::bail;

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
    pub fn time(&self, pkt: &Packet) -> f64 {
        let p = pkt.get();
        let ts = if p.pts != ffi::AV_NOPTS_VALUE { p.pts } else { p.dts };
        ts as f64 * ff::q2d(self.time_base)
    }

    pub fn decode(&mut self, pkt: &Packet) -> Option<Shown> {
        let at = self.time(pkt);
        let mut sub: ffi::AVSubtitle = unsafe { std::mem::zeroed() };
        let mut got = 0;
        let r = unsafe { ffi::avcodec_decode_subtitle2(self.dec.0, &mut sub, &mut got, pkt.0) };

        if r < 0 || got == 0 {
            return None;
        }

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
