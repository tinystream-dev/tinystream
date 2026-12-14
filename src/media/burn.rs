// SPDX-License-Identifier: AGPL-3.0-or-later

use std::ffi::c_int;
use std::path::Path;
use std::ptr;

use anyhow::{Context, bail};
use rustyass::{Margins, Renderer, Track};

use super::bitmaps;
use super::ff::{self, Frame, Input, Packet, ffi};

#[derive(Clone)]
pub enum Source {
    Text { ass: String, fonts: Vec<(String, Vec<u8>)> },
    Bitmap { stream: usize },
}

pub struct Fonts<'a> {
    pub dir: Option<&'a Path>,
    pub default: &'a Path,
}

pub enum Overlay {
    Text(Box<Ass>),
    Bitmap(Bitmaps),
}

impl Overlay {
    pub fn new(
        src: Source,
        video: &Path,
        fonts: &Fonts,
        size: (i32, i32),
        source: (i32, i32),
        from: f64,
        to: f64,
    ) -> anyhow::Result<Self> {
        Ok(match src {
            Source::Text { ass, fonts: attached } => {
                Overlay::Text(Box::new(Ass::new(&ass, &attached, fonts, size, source)?))
            },
            Source::Bitmap { stream } => Overlay::Bitmap(Bitmaps::read(video, stream, size, source, from, to)?),
        })
    }

    pub fn draw(&mut self, frame: &mut Frame, at: f64) -> anyhow::Result<()> {
        match self {
            Overlay::Text(a) => a.draw(frame, at),
            Overlay::Bitmap(b) => b.draw(frame, at),
        }
    }
}

pub struct Ass {
    renderer: Renderer,
    track: Track,
}

impl Ass {
    fn new(
        text: &str,
        attached: &[(String, Vec<u8>)],
        fonts: &Fonts,
        (w, h): (i32, i32),
        (sw, sh): (i32, i32),
    ) -> anyhow::Result<Self> {
        let track = Track::parse(text.as_bytes()).context("can't read these subtitles")?;
        let mut all = rustyass::Fonts::new();

        for (name, data) in attached {
            if all.add(data.as_slice()) == 0 {
                tracing::debug!("rustyass: no fonts in attachment {name}");
            }
        }

        for (name, data) in track.fonts() {
            if all.add(data) == 0 {
                tracing::debug!("rustyass: no fonts in embedded {name}");
            }
        }

        if let Some(dir) = fonts.dir {
            match all.add_dir(dir) {
                Ok(n) => tracing::debug!("rustyass: {n} fonts in {}", dir.display()),
                Err(e) => tracing::debug!("rustyass: can't read fonts from {}: {e}", dir.display()),
            }
        }

        match std::fs::read(fonts.default) {
            Ok(data) => all.set_default(data),
            Err(e) => tracing::debug!("rustyass: can't read the default font {}: {e}", fonts.default.display()),
        }

        let mut renderer = Renderer::new(all);
        renderer.set_frame((w, h), (sw, sh), Margins::default());
        Ok(Ass { renderer, track })
    }

    fn draw(&mut self, frame: &mut Frame, at: f64) -> anyhow::Result<()> {
        let images = self.renderer.render(&self.track, (at * 1000.0).round() as i64).images;

        if images.is_empty() {
            return Ok(());
        }

        let mut planes = Planes::of(frame)?;

        for i in images {
            let c = i.color();
            let (opacity, mask, stride) = (c.a as u32, i.mask(), i.stride());

            if opacity == 0 {
                continue;
            }

            planes.blend(i.x, i.y, i.w, i.h, |x, y| {
                let a = mask[y as usize * stride + x as usize] as u32 * opacity / 255;
                (c.r, c.g, c.b, a as u8)
            });
        }

        Ok(())
    }
}

struct Picture {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    rgba: Vec<u8>,
}

struct Shown {
    from: f64,
    to: f64,
    pictures: Vec<Picture>,
}

pub struct Bitmaps {
    shown: Vec<Shown>,
}

impl Bitmaps {
    fn read(
        video: &Path,
        stream: usize,
        (w, h): (i32, i32),
        (sw, sh): (i32, i32),
        from: f64,
        to: f64,
    ) -> anyhow::Result<Self> {
        let mut input = Input::open(video, true)?;
        let mut decoder = bitmaps::Decoder::new(input.stream(stream).context("no such subtitle track")?, (sw, sh))?;

        for (i, &s) in input.streams().iter().enumerate() {
            if i != stream {
                unsafe { (*s).discard = ffi::AVDISCARD_ALL };
            }
        }

        let seek = ((from - 30.0).max(0.0) * ffi::AV_TIME_BASE as f64) as i64;
        unsafe { ffi::av_seek_frame(input.0, -1, seek, ffi::AVSEEK_FLAG_BACKWARD as c_int) };

        let mut shown: Vec<Shown> = Vec::new();
        let mut pkt = Packet::new();

        while input.read(&mut pkt)? {
            if pkt.get().stream_index as usize != stream {
                pkt.unref();
                continue;
            }

            if decoder.time(&pkt).is_some_and(|t| t > to + 1.0) {
                pkt.unref();
                break;
            }

            let decoded = decoder.decode(&pkt);
            pkt.unref();

            let Some(sub) = decoded else { continue };
            let (cw, ch) = sub.canvas;

            if let Some(last) = shown.last_mut() {
                last.to = last.to.min(sub.start);
            }

            let scale = h as f64 / ch as f64;
            let left = (w as f64 - cw as f64 * scale) / 2.0;
            let pictures = sub.rects().filter_map(|r| picture(r, scale, left)).collect::<Vec<_>>();

            shown.push(Shown { from: sub.start, to: sub.end, pictures });
        }

        shown.retain(|s| !s.pictures.is_empty() && s.to > from && s.from < to);
        Ok(Self { shown })
    }

    fn draw(&mut self, frame: &mut Frame, at: f64) -> anyhow::Result<()> {
        let mut planes = None;

        for s in self.shown.iter().filter(|s| s.from <= at && at < s.to) {
            let planes = match &mut planes {
                Some(p) => p,
                None => planes.insert(Planes::of(frame)?),
            };

            for p in &s.pictures {
                planes.blend(p.x, p.y, p.w, p.h, |x, y| {
                    let i = ((y * p.w + x) * 4) as usize;
                    (p.rgba[i], p.rgba[i + 1], p.rgba[i + 2], p.rgba[i + 3])
                });
            }
        }

        Ok(())
    }
}

/// `r` on a frame its canvas is fitted into the height of, and centred on, keeping its shape as
/// players do (and mpv, so the desktop app) when the video was cropped or isn't the canvas's shape.
fn picture(r: &ffi::AVSubtitleRect, scale: f64, left: f64) -> Option<Picture> {
    let palette = bitmaps::palette(r);
    let mut rgba = vec![0u8; (r.w * r.h * 4) as usize];

    for y in 0..r.h {
        for (x, &idx) in bitmaps::row(r, y).iter().enumerate() {
            let c = palette[idx as usize];
            let o = ((y * r.w) as usize + x) * 4;
            rgba[o..o + 4].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8]);
        }
    }

    let (w, h) = (((r.w as f64 * scale).round() as i32).max(1), ((r.h as f64 * scale).round() as i32).max(1));
    let rgba = if (w, h) == (r.w, r.h) { rgba } else { scale_rgba(&rgba, (r.w, r.h), (w, h))? };
    Some(Picture { x: (left + r.x as f64 * scale).round() as i32, y: (r.y as f64 * scale).round() as i32, w, h, rgba })
}

fn scale_rgba(src: &[u8], (sw, sh): (i32, i32), (w, h): (i32, i32)) -> Option<Vec<u8>> {
    let mut out = vec![0u8; (w * h * 4) as usize];

    unsafe {
        let ctx = ffi::sws_getContext(
            sw,
            sh,
            ffi::AV_PIX_FMT_RGBA,
            w,
            h,
            ffi::AV_PIX_FMT_RGBA,
            ffi::SWS_BICUBIC as c_int,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
        );

        if ctx.is_null() {
            return None;
        }

        let src_planes = [src.as_ptr(), ptr::null(), ptr::null(), ptr::null()];
        let src_strides = [sw * 4, 0, 0, 0];
        let dst_planes = [out.as_mut_ptr(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut()];
        let dst_strides = [w * 4, 0, 0, 0];

        ffi::sws_scale(
            ctx,
            src_planes.as_ptr(),
            src_strides.as_ptr(),
            0,
            sh,
            dst_planes.as_ptr(),
            dst_strides.as_ptr(),
        );

        ffi::sws_freeContext(ctx);
    }

    Some(out)
}

struct Planes {
    w: i32,
    h: i32,
    y: (*mut u8, isize),
    u: (*mut u8, isize),
    v: (*mut u8, isize),
    step: isize,
}

impl Planes {
    fn of(frame: &mut Frame) -> anyhow::Result<Self> {
        ff::check(unsafe { ffi::av_frame_make_writable(frame.0) }, "frame")?;
        let f = frame.get();
        let plane = |i: usize| (f.data[i], f.linesize[i] as isize);

        Ok(match f.format {
            ffi::AV_PIX_FMT_NV12 => {
                let (uv, s) = plane(1);
                Planes { w: f.width, h: f.height, y: plane(0), u: (uv, s), v: (unsafe { uv.add(1) }, s), step: 2 }
            },
            ffi::AV_PIX_FMT_YUV420P | ffi::AV_PIX_FMT_YUVJ420P => {
                Planes { w: f.width, h: f.height, y: plane(0), u: plane(1), v: plane(2), step: 1 }
            },
            other => bail!("can't draw subtitles on pixel format {other}"),
        })
    }

    fn blend(&mut self, x0: i32, y0: i32, w: i32, h: i32, px: impl Fn(i32, i32) -> (u8, u8, u8, u8)) {
        let (xa, xb) = (x0.max(0), (x0 + w).min(self.w));
        let (ya, yb) = (y0.max(0), (y0 + h).min(self.h));

        if xa >= xb || ya >= yb {
            return;
        }

        let mix = |dst: *mut u8, value: f32, alpha: f32| unsafe {
            let d = *dst as f32;
            *dst = (d + (value - d) * alpha).round().clamp(0.0, 255.0) as u8;
        };

        for y in ya..yb {
            for x in xa..xb {
                let (r, g, b, a) = px(x - x0, y - y0);

                if a == 0 {
                    continue;
                }

                let (luma, _, _) = yuv(r, g, b);
                mix(unsafe { self.y.0.offset(y as isize * self.y.1 + x as isize) }, luma, a as f32 / 255.0);
            }
        }

        for cy in ya / 2..(yb + 1) / 2 {
            for cx in xa / 2..(xb + 1) / 2 {
                let (mut cover, mut u_sum, mut v_sum) = (0.0f32, 0.0f32, 0.0f32);

                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (x, y) = (cx * 2 + dx, cy * 2 + dy);

                    if x < xa || x >= xb || y < ya || y >= yb {
                        continue;
                    }

                    let (r, g, b, a) = px(x - x0, y - y0);
                    let a = a as f32 / 255.0;
                    let (_, u, v) = yuv(r, g, b);
                    cover += a;
                    u_sum += u * a;
                    v_sum += v * a;
                }

                if cover <= 0.0 {
                    continue;
                }

                let o = |p: (*mut u8, isize)| unsafe { p.0.offset(cy as isize * p.1 + cx as isize * self.step) };
                mix(o(self.u), u_sum / cover, cover / 4.0);
                mix(o(self.v), v_sum / cover, cover / 4.0);
            }
        }
    }
}

fn yuv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32, g as f32, b as f32);

    (
        16.0 + 0.1826 * r + 0.6142 * g + 0.0620 * b,
        128.0 - 0.1006 * r - 0.3386 * g + 0.4392 * b,
        128.0 + 0.4392 * r - 0.3989 * g - 0.0403 * b,
    )
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{Planes, yuv};

    #[test]
    fn bt709_limited() {
        let (y, u, v) = yuv(255, 255, 255);
        assert!((y - 235.0).abs() < 1.0 && (u - 128.0).abs() < 1.0 && (v - 128.0).abs() < 1.0);
        let (y, ..) = yuv(0, 0, 0);
        assert!((y - 16.0).abs() < 0.5);
    }

    #[test]
    #[ignore]
    fn bench_burn_blend() {
        let (w, h) = (1920i32, 1080i32);
        let (mw, mh) = (1400i32, 220i32);
        let (x0, y0) = (260i32, 800i32);
        let stride = mw as usize;

        let mut mask = vec![0u8; (mw * mh) as usize];
        for y in 0..mh as usize {
            for x in 0..mw as usize {
                mask[y * stride + x] = (((x * 7 + y * 13) & 255) as u8).saturating_sub(32);
            }
        }

        let mut rgba = vec![0u8; (mw * mh * 4) as usize];
        for (i, &a) in mask.iter().enumerate() {
            rgba[i * 4] = 240;
            rgba[i * 4 + 1] = 210;
            rgba[i * 4 + 2] = 60;
            rgba[i * 4 + 3] = a;
        }

        let mut y_plane = vec![64u8; (w * h) as usize];
        let mut u_plane = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let mut v_plane = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let mut uv_plane = vec![128u8; (w * (h / 2)) as usize];

        let frames = 60usize;

        // 1. ASS constant-color YUV420P (60 frames, 1400x220 overlay)
        let mut planes_420 = Planes {
            w,
            h,
            y: (y_plane.as_mut_ptr(), w as isize),
            u: (u_plane.as_mut_ptr(), (w / 2) as isize),
            v: (v_plane.as_mut_ptr(), (w / 2) as isize),
            step: 1,
        };
        let t0 = Instant::now();
        for _ in 0..frames {
            planes_420.blend(x0, y0, mw, mh, |x, y| {
                let a = mask[y as usize * stride + x as usize] as u32 * 230 / 255;
                (240, 210, 60, a as u8)
            });
        }
        let d_ass_420 = t0.elapsed();

        // 2. ASS constant-color NV12 (60 frames, 1400x220 overlay)
        let mut planes_nv12 = Planes {
            w,
            h,
            y: (y_plane.as_mut_ptr(), w as isize),
            u: (uv_plane.as_mut_ptr(), w as isize),
            v: (unsafe { uv_plane.as_mut_ptr().add(1) }, w as isize),
            step: 2,
        };
        let t0 = Instant::now();
        for _ in 0..frames {
            planes_nv12.blend(x0, y0, mw, mh, |x, y| {
                let a = mask[y as usize * stride + x as usize] as u32 * 230 / 255;
                (240, 210, 60, a as u8)
            });
        }
        let d_ass_nv12 = t0.elapsed();

        // 3. Bitmap RGBA YUV420P (60 frames, 1400x220 overlay)
        let t0 = Instant::now();
        for _ in 0..frames {
            planes_420.blend(x0, y0, mw, mh, |x, y| {
                let i = ((y * mw + x) * 4) as usize;
                (rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3])
            });
        }
        let d_rgba_420 = t0.elapsed();

        let mpix = (mw as f64 * mh as f64 * frames as f64) / 1e6;
        println!("\n=== Subtitle Burn-In Benchmarks (60 frames x 1400x220 = {mpix:.2} MPix) ===");
        println!(
            "1. ASS YUV420P:  {:7.2}ms ({:6.1} MPix/s, {:.2}ms/frame)",
            d_ass_420.as_secs_f64() * 1000.0,
            mpix / d_ass_420.as_secs_f64(),
            d_ass_420.as_secs_f64() * 1000.0 / frames as f64,
        );
        println!(
            "2. ASS NV12:     {:7.2}ms ({:6.1} MPix/s, {:.2}ms/frame)",
            d_ass_nv12.as_secs_f64() * 1000.0,
            mpix / d_ass_nv12.as_secs_f64(),
            d_ass_nv12.as_secs_f64() * 1000.0 / frames as f64,
        );
        println!(
            "3. RGBA YUV420P: {:7.2}ms ({:6.1} MPix/s, {:.2}ms/frame)",
            d_rgba_420.as_secs_f64() * 1000.0,
            mpix / d_rgba_420.as_secs_f64(),
            d_rgba_420.as_secs_f64() * 1000.0 / frames as f64,
        );
        std::hint::black_box((&y_plane, &u_plane, &v_plane, &uv_plane));
    }
}
