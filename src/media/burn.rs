// SPDX-License-Identifier: AGPL-3.0-or-later

use std::ffi::c_int;
use std::path::Path;
use std::ptr;

use anyhow::{Context, bail};
use rustyass::{Margins, Renderer, Track};

use super::ff::{self, Frame, Input, Packet, ffi};
use super::{bitmaps, burn_simd};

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
            if c.a == 0 {
                continue;
            }

            planes.blend_const_mask(i.x, i.y, i.w, i.h, i.mask(), i.stride(), (c.r, c.g, c.b), c.a);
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
                planes.blend_rgba(p.x, p.y, p.w, p.h, &p.rgba);
            }
        }

        Ok(())
    }
}

/// `r` on a frame its canvas is fitted into the height of, and centred on, keeping its shape as
/// players do (and mpv, so the desktop app) when the video was cropped or isn't the canvas's shape.
fn picture(r: &ffi::AVSubtitleRect, scale: f64, left: f64) -> Option<Picture> {
    let palette = bitmaps::palette(r);
    let mut lut = [[0u8; 4]; 256];
    for (dst, &c) in lut.iter_mut().zip(palette.iter()) {
        *dst = [(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8];
    }

    let mut rgba = vec![0u8; (r.w * r.h * 4) as usize];
    let rw = r.w as usize;

    for y in 0..r.h {
        let dst_row = &mut rgba[y as usize * rw * 4..(y as usize + 1) * rw * 4];
        for (px, &idx) in dst_row.chunks_exact_mut(4).zip(bitmaps::row(r, y).iter()) {
            px.copy_from_slice(&lut[idx as usize]);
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

    #[allow(clippy::too_many_arguments)]
    fn blend_const_mask(
        &mut self,
        x0: i32,
        y0: i32,
        w: i32,
        h: i32,
        mask: &[u8],
        stride: usize,
        rgb: (u8, u8, u8),
        opacity: u8,
    ) {
        let (xa, xb) = (x0.max(0), (x0 + w).min(self.w));
        let (ya, yb) = (y0.max(0), (y0 + h).min(self.h));

        if xa >= xb || ya >= yb || opacity == 0 {
            return;
        }

        let (fy, fu, fv) = yuv(rgb.0, rgb.1, rgb.2);
        let src_y = fy.round().clamp(0.0, 255.0) as u8;
        let src_u = fu.round().clamp(0.0, 255.0) as u8;
        let src_v = fv.round().clamp(0.0, 255.0) as u8;

        let simd = burn_simd::dispatch();
        let len = (xb - xa) as usize;
        let mx_off = (xa - x0) as usize;

        for y in ya..yb {
            let my = (y - y0) as usize;
            unsafe {
                let dst_row = self.y.0.offset(y as isize * self.y.1 + xa as isize);
                let mask_row = mask.as_ptr().add(my * stride + mx_off);
                (simd.luma)(dst_row, mask_row, len, src_y, opacity);
            }
        }

        let xa_even = (xa + 1) & !1;
        let xb_even = xb & !1;
        let inner_clen = if xb_even > xa_even { ((xb_even - xa_even) / 2) as usize } else { 0 };
        let inner_cx0 = xa_even / 2;
        let inner_mx_off = (xa_even - x0) as usize;

        let blend_edge_chroma = |planes: &mut Self, cx: i32, cy: i32| {
            let mut sum = 0u16;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, y) = (cx * 2 + dx, cy * 2 + dy);
                if x < xa || x >= xb || y < ya || y >= yb {
                    continue;
                }
                sum += mask[(y - y0) as usize * stride + (x - x0) as usize] as u16;
            }
            if sum == 0 {
                return;
            }
            let avg = ((sum + 2) >> 2) as u8;
            let a = burn_simd::scale_alpha_scalar(avg, opacity);
            unsafe {
                let pu = planes.u.0.offset(cy as isize * planes.u.1 + cx as isize * planes.step);
                let pv = planes.v.0.offset(cy as isize * planes.v.1 + cx as isize * planes.step);
                *pu = burn_simd::blend_u8_scalar(*pu, src_u, a);
                *pv = burn_simd::blend_u8_scalar(*pv, src_v, a);
            }
        };

        for cy in ya / 2..(yb + 1) / 2 {
            let y_top = cy * 2;
            let full_row = y_top >= ya && y_top + 1 < yb;

            if full_row && inner_clen > 0 {
                if xa & 1 != 0 {
                    blend_edge_chroma(self, xa / 2, cy);
                }

                let my0 = (y_top - y0) as usize;
                let my1 = my0 + 1;
                unsafe {
                    let m0 = mask.as_ptr().add(my0 * stride + inner_mx_off);
                    let m1 = mask.as_ptr().add(my1 * stride + inner_mx_off);
                    if self.step == 1 {
                        let du = self.u.0.offset(cy as isize * self.u.1 + inner_cx0 as isize);
                        let dv = self.v.0.offset(cy as isize * self.v.1 + inner_cx0 as isize);
                        (simd.chroma_420)(du, dv, m0, m1, inner_clen, src_u, src_v, opacity);
                    } else {
                        let duv = self.u.0.offset(cy as isize * self.u.1 + inner_cx0 as isize * 2);
                        (simd.chroma_nv12)(duv, m0, m1, inner_clen, src_u, src_v, opacity);
                    }
                }

                if xb & 1 != 0 {
                    blend_edge_chroma(self, xb / 2, cy);
                }
            } else {
                for cx in xa / 2..(xb + 1) / 2 {
                    blend_edge_chroma(self, cx, cy);
                }
            }
        }
    }

    fn blend_rgba(&mut self, x0: i32, y0: i32, w: i32, h: i32, rgba: &[u8]) {
        let (xa, xb) = (x0.max(0), (x0 + w).min(self.w));
        let (ya, yb) = (y0.max(0), (y0 + h).min(self.h));

        if xa >= xb || ya >= yb {
            return;
        }

        let rw = w as usize;

        for y in ya..yb {
            let sy = (y - y0) as usize;
            let src_row = &rgba[(sy * rw + (xa - x0) as usize) * 4..(sy * rw + (xb - x0) as usize) * 4];
            let dst_row = unsafe { self.y.0.offset(y as isize * self.y.1 + xa as isize) };

            for (i, px) in src_row.chunks_exact(4).enumerate() {
                let a = px[3];
                if a == 0 {
                    continue;
                }
                let (luma, _, _) = burn_simd::rgb_to_yuv_fixed(px[0], px[1], px[2]);
                unsafe {
                    let p = dst_row.add(i);
                    *p = burn_simd::blend_u8_scalar(*p, luma, a);
                }
            }
        }

        for cy in ya / 2..(yb + 1) / 2 {
            for cx in xa / 2..(xb + 1) / 2 {
                let (mut cover, mut u_sum, mut v_sum) = (0u32, 0u32, 0u32);

                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (x, y) = (cx * 2 + dx, cy * 2 + dy);
                    if x < xa || x >= xb || y < ya || y >= yb {
                        continue;
                    }
                    let o = ((y - y0) as usize * rw + (x - x0) as usize) * 4;
                    let a = rgba[o + 3] as u32;
                    if a == 0 {
                        continue;
                    }
                    let (_, u, v) = burn_simd::rgb_to_yuv_fixed(rgba[o], rgba[o + 1], rgba[o + 2]);
                    cover += a;
                    u_sum += u as u32 * a;
                    v_sum += v as u32 * a;
                }

                if cover == 0 {
                    continue;
                }

                let u_val = ((u_sum + cover / 2) / cover) as u8;
                let v_val = ((v_sum + cover / 2) / cover) as u8;
                let alpha = ((cover + 2) >> 2) as u8;
                unsafe {
                    let pu = self.u.0.offset(cy as isize * self.u.1 + cx as isize * self.step);
                    let pv = self.v.0.offset(cy as isize * self.v.1 + cx as isize * self.step);
                    *pu = burn_simd::blend_u8_scalar(*pu, u_val, alpha);
                    *pv = burn_simd::blend_u8_scalar(*pv, v_val, alpha);
                }
            }
        }
    }

    #[cfg(test)]
    fn blend_reference(&mut self, x0: i32, y0: i32, w: i32, h: i32, px: impl Fn(i32, i32) -> (u8, u8, u8, u8)) {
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
    fn simd_burn_matches_float_reference_within_1() {
        let (w, h) = (128i32, 96i32);
        // Deliberately test odd clipped coordinates!
        let (x0, y0, mw, mh) = (13i32, 11i32, 79i32, 53i32);
        let stride = mw as usize;
        let mask: Vec<u8> = (0..(mw * mh) as usize).map(|i| ((i * 29 + 7) & 255) as u8).collect();
        let mut rgba = vec![0u8; (mw * mh * 4) as usize];
        for (i, &a) in mask.iter().enumerate() {
            rgba[i * 4] = 240;
            rgba[i * 4 + 1] = 210;
            rgba[i * 4 + 2] = 60;
            rgba[i * 4 + 3] = a;
        }

        // YUV420P
        let mut y_ref = vec![64u8; (w * h) as usize];
        let mut u_ref = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let mut v_ref = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let (mut y_simd, mut u_simd, mut v_simd) = (y_ref.clone(), u_ref.clone(), v_ref.clone());

        let mut p_ref = Planes {
            w,
            h,
            y: (y_ref.as_mut_ptr(), w as isize),
            u: (u_ref.as_mut_ptr(), (w / 2) as isize),
            v: (v_ref.as_mut_ptr(), (w / 2) as isize),
            step: 1,
        };
        let mut p_simd = Planes {
            w,
            h,
            y: (y_simd.as_mut_ptr(), w as isize),
            u: (u_simd.as_mut_ptr(), (w / 2) as isize),
            v: (v_simd.as_mut_ptr(), (w / 2) as isize),
            step: 1,
        };

        p_ref.blend_reference(x0, y0, mw, mh, |x, y| {
            let a = (mask[y as usize * stride + x as usize] as u32 * 230 + 127) / 255;
            (240, 210, 60, a as u8)
        });
        p_simd.blend_const_mask(x0, y0, mw, mh, &mask, stride, (240, 210, 60), 230);

        for (i, (&a, &b)) in y_ref.iter().zip(y_simd.iter()).enumerate() {
            assert!((a as i16 - b as i16).abs() <= 1, "Y420 diff at {i}: ref={a} simd={b}");
        }
        for (i, (&a, &b)) in u_ref.iter().zip(u_simd.iter()).enumerate() {
            assert!((a as i16 - b as i16).abs() <= 1, "U420 diff at {i}: ref={a} simd={b}");
        }
        for (i, (&a, &b)) in v_ref.iter().zip(v_simd.iter()).enumerate() {
            assert!((a as i16 - b as i16).abs() <= 1, "V420 diff at {i}: ref={a} simd={b}");
        }

        // NV12
        let mut y_ref2 = vec![64u8; (w * h) as usize];
        let mut uv_ref = vec![128u8; (w * (h / 2)) as usize];
        let (mut y_simd2, mut uv_simd) = (y_ref2.clone(), uv_ref.clone());
        let mut p_ref2 = Planes {
            w,
            h,
            y: (y_ref2.as_mut_ptr(), w as isize),
            u: (uv_ref.as_mut_ptr(), w as isize),
            v: (unsafe { uv_ref.as_mut_ptr().add(1) }, w as isize),
            step: 2,
        };
        let mut p_simd2 = Planes {
            w,
            h,
            y: (y_simd2.as_mut_ptr(), w as isize),
            u: (uv_simd.as_mut_ptr(), w as isize),
            v: (unsafe { uv_simd.as_mut_ptr().add(1) }, w as isize),
            step: 2,
        };
        p_ref2.blend_reference(x0, y0, mw, mh, |x, y| {
            let a = (mask[y as usize * stride + x as usize] as u32 * 230 + 127) / 255;
            (240, 210, 60, a as u8)
        });
        p_simd2.blend_const_mask(x0, y0, mw, mh, &mask, stride, (240, 210, 60), 230);
        for (i, (&a, &b)) in uv_ref.iter().zip(uv_simd.iter()).enumerate() {
            assert!((a as i16 - b as i16).abs() <= 1, "NV12 diff at {i}: ref={a} simd={b}");
        }

        // RGBA
        let mut y_ref3 = vec![64u8; (w * h) as usize];
        let mut u_ref3 = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let mut v_ref3 = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let (mut y_fast3, mut u_fast3, mut v_fast3) = (y_ref3.clone(), u_ref3.clone(), v_ref3.clone());
        let mut p_ref3 = Planes {
            w,
            h,
            y: (y_ref3.as_mut_ptr(), w as isize),
            u: (u_ref3.as_mut_ptr(), (w / 2) as isize),
            v: (v_ref3.as_mut_ptr(), (w / 2) as isize),
            step: 1,
        };
        let mut p_fast3 = Planes {
            w,
            h,
            y: (y_fast3.as_mut_ptr(), w as isize),
            u: (u_fast3.as_mut_ptr(), (w / 2) as isize),
            v: (v_fast3.as_mut_ptr(), (w / 2) as isize),
            step: 1,
        };
        p_ref3.blend_reference(x0, y0, mw, mh, |x, y| {
            let i = ((y * mw + x) * 4) as usize;
            (rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3])
        });
        p_fast3.blend_rgba(x0, y0, mw, mh, &rgba);
        for (i, (&a, &b)) in y_ref3.iter().zip(y_fast3.iter()).enumerate() {
            assert!((a as i16 - b as i16).abs() <= 2, "RGBA Y diff at {i}: ref={a} fast={b}");
        }
        for (i, (&a, &b)) in u_ref3.iter().zip(u_fast3.iter()).enumerate() {
            assert!((a as i16 - b as i16).abs() <= 2, "RGBA U diff at {i}: ref={a} fast={b}");
        }
        for (i, (&a, &b)) in v_ref3.iter().zip(v_fast3.iter()).enumerate() {
            assert!((a as i16 - b as i16).abs() <= 2, "RGBA V diff at {i}: ref={a} fast={b}");
        }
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
        let simd_name = super::burn_simd::dispatch().name;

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
            planes_420.blend_const_mask(x0, y0, mw, mh, &mask, stride, (240, 210, 60), 230);
        }
        let d_ass_420 = t0.elapsed();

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
            planes_nv12.blend_const_mask(x0, y0, mw, mh, &mask, stride, (240, 210, 60), 230);
        }
        let d_ass_nv12 = t0.elapsed();

        let t0 = Instant::now();
        for _ in 0..frames {
            planes_420.blend_rgba(x0, y0, mw, mh, &rgba);
        }
        let d_rgba_420 = t0.elapsed();

        let mpix = (mw as f64 * mh as f64 * frames as f64) / 1e6;
        println!("\n=== Subtitle Burn-In Benchmarks [{simd_name}] (60 frames x 1400x220 = {mpix:.2} MPix) ===");
        println!(
            "1. ASS YUV420P:  {:7.2}ms ({:7.1} MPix/s, {:.3}ms/frame)",
            d_ass_420.as_secs_f64() * 1000.0,
            mpix / d_ass_420.as_secs_f64(),
            d_ass_420.as_secs_f64() * 1000.0 / frames as f64,
        );
        println!(
            "2. ASS NV12:     {:7.2}ms ({:7.1} MPix/s, {:.3}ms/frame)",
            d_ass_nv12.as_secs_f64() * 1000.0,
            mpix / d_ass_nv12.as_secs_f64(),
            d_ass_nv12.as_secs_f64() * 1000.0 / frames as f64,
        );
        println!(
            "3. RGBA YUV420P: {:7.2}ms ({:7.1} MPix/s, {:.3}ms/frame)",
            d_rgba_420.as_secs_f64() * 1000.0,
            mpix / d_rgba_420.as_secs_f64(),
            d_rgba_420.as_secs_f64() * 1000.0 / frames as f64,
        );
        std::hint::black_box((&y_plane, &u_plane, &v_plane, &uv_plane));
    }
}
