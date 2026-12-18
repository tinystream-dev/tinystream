// SPDX-License-Identifier: AGPL-3.0-or-later

use std::ffi::c_int;
use std::path::Path;
use std::ptr;

use super::ff::{self, Codec, Dict, FilterGraph, Frame, Input, Packet, ffi};
use super::hw;

pub fn capture(path: &Path, width: i32) -> anyhow::Result<Vec<u8>> {
    encode(&mut grab(path, width, None, false)?, ffi::AV_CODEC_ID_MJPEG, Some(5))
}

pub fn preview(path: &Path, at: f64, width: i32) -> anyhow::Result<Vec<u8>> {
    encode(&mut grab(path, width, Some(at), true)?, ffi::AV_CODEC_ID_MJPEG, Some(6))
}

/// A picture made at most `width` pixels wide, or `None` when it is already that small.
pub fn picture(path: &Path, width: i32) -> anyhow::Result<Option<Vec<u8>>> {
    let (mut frame, tb) = decode(path, Some(0.0), true)?;
    let f = frame.get();

    if f.width <= width {
        return Ok(None);
    }

    let height = scaled_height(f.width, f.height, width);
    let mut graph = FilterGraph::video(f, tb, &format!("scale={width}:{height}:flags=bicubic,format=yuvj420p"), None)?;
    graph.push(Some(&mut frame))?;
    let mut out = Frame::new();
    anyhow::ensure!(graph.pull(&mut out)?, "scaling failed");
    Ok(Some(encode(&mut out, ffi::AV_CODEC_ID_MJPEG, Some(5))?))
}

/// A picture squashed to `size`×`size`, as packed RGB.
pub fn pixels(path: &Path, size: i32) -> anyhow::Result<Vec<u8>> {
    let (mut frame, tb) = decode(path, Some(0.0), true)?;
    let mut graph = FilterGraph::video(frame.get(), tb, &format!("scale={size}:{size}:flags=area,format=rgb24"), None)?;
    graph.push(Some(&mut frame))?;
    let mut out = Frame::new();
    anyhow::ensure!(graph.pull(&mut out)?, "scaling failed");
    let f = out.get();
    let row = size as usize * 3;
    let data = unsafe { std::slice::from_raw_parts(f.data[0], f.linesize[0] as usize * size as usize) };
    Ok(data.chunks(f.linesize[0] as usize).flat_map(|line| &line[..row]).copied().collect())
}

pub fn still(
    path: &Path,
    at: f64,
    width: i32,
    draw: impl FnOnce(&mut Frame) -> anyhow::Result<()>,
) -> anyhow::Result<Vec<u8>> {
    let mut frame = grab(path, width, Some(at), false)?;
    draw(&mut frame)?;
    encode(&mut frame, ffi::AV_CODEC_ID_MJPEG, Some(4))
}

pub fn scaled_height(w: i32, h: i32, width: i32) -> i32 {
    display_height(w, h, width, ff::q(1, 1))
}

fn display_height(w: i32, h: i32, width: i32, sar: ffi::AVRational) -> i32 {
    let sar = if sar.num > 0 && sar.den > 0 { ff::q2d(sar) } else { 1.0 };
    ((h as f64 * width as f64 / (w.max(1) as f64 * sar)) as i32 & !1).max(2)
}

fn grab(path: &Path, width: i32, at: Option<f64>, keyframe: bool) -> anyhow::Result<Frame> {
    let (mut frame, tb) = decode(path, at, keyframe)?;
    scale(&mut frame, tb, width)
}

fn scale(frame: &mut Frame, tb: ffi::AVRational, width: i32) -> anyhow::Result<Frame> {
    let f = frame.get();
    let height = display_height(f.width, f.height, width, f.sample_aspect_ratio);
    let mut desc = format!("scale={width}:{height}:flags=bicubic,setsar=1");
    if matches!(f.color_trc, ffi::AVCOL_TRC_SMPTE2084 | ffi::AVCOL_TRC_ARIB_STD_B67) {
        desc.push(',');
        desc.push_str(hw::SDR_TONEMAP);
    }
    desc.push_str(",format=yuvj420p");
    let mut graph = FilterGraph::video(f, tb, &desc, None)?;
    graph.push(Some(frame))?;
    let mut out = Frame::new();
    anyhow::ensure!(graph.pull(&mut out)?, "scaling failed");
    Ok(out)
}

pub(super) fn decode(path: &Path, at: Option<f64>, keyframe: bool) -> anyhow::Result<(Frame, ffi::AVRational)> {
    let mut input = Input::open(path, true)?;
    let v = unsafe { ffi::av_find_best_stream(input.0, ffi::AVMEDIA_TYPE_VIDEO, -1, -1, ptr::null_mut(), 0) };
    anyhow::ensure!(v >= 0, "no video track");
    let v = v as usize;

    for (i, &st) in input.streams().iter().enumerate() {
        if i != v {
            unsafe { (*st).discard = ffi::AVDISCARD_ALL };
        }
    }

    let st = input.stream(v).unwrap();
    let tb = st.time_base;
    let par = unsafe { &*st.codecpar };

    let duration = unsafe { (*input.0).duration };
    let at = at.unwrap_or(if duration > 0 { duration as f64 / ffi::AV_TIME_BASE as f64 / 3.0 } else { 60.0 });
    let target = (at / ff::q2d(tb)) as i64;

    let seek = (at * ffi::AV_TIME_BASE as f64) as i64;
    let keyframe = keyframe && (duration <= 0 || seek < duration);
    if seek > 0 {
        let seek = if duration > 0 { seek.min(duration - 1) } else { seek };
        unsafe {
            ffi::av_seek_frame(input.0, -1, seek, ffi::AVSEEK_FLAG_BACKWARD as c_int);
        }
    }

    let mut decoder = unsafe { ffi::avcodec_find_decoder(par.codec_id) };

    if par.codec_id == ffi::AV_CODEC_ID_AV1 {
        let d = unsafe { ffi::avcodec_find_decoder_by_name(c"libdav1d".as_ptr()) };

        if !d.is_null() {
            decoder = d;
        }
    }

    anyhow::ensure!(!decoder.is_null(), "no decoder");
    let mut dec = Codec::alloc(decoder)?;

    unsafe {
        ff::check(ffi::avcodec_parameters_to_context(dec.0, st.codecpar), "decoder params")?;
        dec.get_mut().pkt_timebase = tb;
        dec.get_mut().thread_count = 0;
    }

    dec.open(&mut Dict::new(&[]))?;

    let mut pkt = Packet::new();
    let mut frame = Frame::new();
    let mut last = Frame::new();
    let mut decoded = false;

    let mut selected = 'read: loop {
        let eof = !input.read(&mut pkt)?;
        if !eof && pkt.get().stream_index as usize != v {
            pkt.unref();
            continue;
        }

        dec.send_packet((!eof).then_some(&pkt))?;
        pkt.unref();

        while dec.receive_frame(&mut frame)? {
            let f = frame.get();
            let pts = if f.best_effort_timestamp != ffi::AV_NOPTS_VALUE { f.best_effort_timestamp } else { f.pts };

            if keyframe || pts == ffi::AV_NOPTS_VALUE || pts >= target {
                break 'read frame;
            }

            std::mem::swap(&mut frame, &mut last);
            frame.unref();
            decoded = true;
        }

        if eof {
            anyhow::ensure!(decoded, "no frame found");
            break last;
        }
    };
    let sar = unsafe { ffi::av_guess_sample_aspect_ratio(input.0, input.streams()[v], selected.0) };
    selected.get_mut().sample_aspect_ratio = sar;
    Ok((selected, tb))
}

pub(super) fn encode(frame: &mut Frame, codec: ffi::AVCodecID, quality: Option<c_int>) -> anyhow::Result<Vec<u8>> {
    let mut enc = Codec::alloc(unsafe { ffi::avcodec_find_encoder(codec) })?;

    {
        let e = enc.get_mut();
        e.width = frame.get().width;
        e.height = frame.get().height;
        e.pix_fmt = frame.get().format;
        e.time_base = ff::q(1, 25);

        if let Some(q) = quality {
            e.flags |= ffi::AV_CODEC_FLAG_QSCALE as c_int;
            e.global_quality = q * ffi::FF_QP2LAMBDA as c_int;
        }
    }

    let mut opts = if codec == ffi::AV_CODEC_ID_MJPEG { Dict::new(&[("huffman", "optimal")]) } else { Dict::new(&[]) };

    enc.open(&mut opts)?;

    if let Some(q) = quality {
        frame.get_mut().quality = q * ffi::FF_QP2LAMBDA as c_int;
    }

    frame.get_mut().pts = 0;
    enc.send_frame(Some(frame))?;
    enc.send_frame(None)?;
    let mut image = Packet::new();
    anyhow::ensure!(enc.receive_packet(&mut image)?, "encoding failed");
    Ok(image.data().to_vec())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn write_jpeg(w: u32, h: u32) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("cobia-thumb-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("art.jpg");
        let mut img = image::RgbImage::new(w, h);

        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = image::Rgb([
                ((x * 255 / w.max(1)) ^ (y * 17)) as u8,
                ((y * 255 / h.max(1)) ^ (x * 13)) as u8,
                (((x + y) * 7) % 256) as u8,
            ]);
        }

        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img).write_to(&mut buf, image::ImageFormat::Jpeg).unwrap();
        std::fs::write(&path, buf.into_inner()).unwrap();
        path
    }

    #[test]
    fn still_past_end_uses_last_frame_at_display_aspect_ratio() {
        let path = std::env::temp_dir().join(format!("cobia-thumb-{}.y4m", uuid::Uuid::new_v4()));
        let mut video = b"YUV4MPEG2 W72 H48 F25:1 Ip A32:27 C420jpeg\n".to_vec();
        for luma in [16, 235] {
            video.extend_from_slice(b"FRAME\n");
            video.extend([luma; 72 * 48]);
            video.extend([128; 72 * 48 / 2]);
        }
        std::fs::write(&path, video).unwrap();
        let jpeg = still(&path, 30.0, 64, |_| Ok(())).unwrap();
        std::fs::remove_file(path).unwrap();
        let image = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((image.width(), image.height()), (64, 36));
        assert!(image.to_rgb8().get_pixel(0, 0)[0] > 220);
    }

    #[test]
    fn hdr_thumbnails_are_tone_mapped_before_jpeg_encoding() {
        for transfer in [ffi::AVCOL_TRC_SMPTE2084, ffi::AVCOL_TRC_ARIB_STD_B67] {
            let mut frame = Frame::new();
            let f = frame.get_mut();
            f.width = 32;
            f.height = 32;
            f.format = ffi::AV_PIX_FMT_YUV420P10LE;
            f.color_primaries = ffi::AVCOL_PRI_BT2020;
            f.color_trc = transfer;
            f.colorspace = ffi::AVCOL_SPC_BT2020_NCL;
            f.color_range = ffi::AVCOL_RANGE_MPEG;
            ff::check(unsafe { ffi::av_frame_get_buffer(frame.0, 0) }, "frame buffer").unwrap();
            let f = frame.get();
            for plane in 0..3 {
                unsafe {
                    ptr::write_bytes(f.data[plane], 0, f.linesize[plane] as usize * if plane == 0 { 32 } else { 16 })
                };
            }
            let out = scale(&mut frame, ff::q(1, 24), 16).unwrap();
            assert_eq!(out.get().color_trc, ffi::AVCOL_TRC_BT709);
            assert_eq!(out.get().color_primaries, ffi::AVCOL_PRI_BT709);
            assert_eq!(out.get().format, ffi::AV_PIX_FMT_YUVJ420P);
        }
    }

    #[test]
    fn narrow_preview_has_at_least_two_rows() {
        assert_eq!(scaled_height(4096, 32, 96), 2);
    }

    #[test]
    fn picture_scales_down_and_never_upscales() {
        let path = write_jpeg(1000, 1500);
        let scaled = picture(&path, 384).unwrap().expect("should scale 1000px image to 384px");
        let decoded = image::load_from_memory(&scaled).unwrap();
        assert_eq!(decoded.width(), 384);
        assert_eq!(decoded.height(), 576);

        assert!(picture(&path, 1000).unwrap().is_none());
        assert!(picture(&path, 1280).unwrap().is_none());

        let rgb = pixels(&path, 16).unwrap();
        assert_eq!(rgb.len(), 16 * 16 * 3);

        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
