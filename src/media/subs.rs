// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use super::bitmaps;
use super::ff::{self, Input, Packet, ffi};
use super::probe::{SubtitleTrack, TEXT_SUBTITLE_CODECS};

const SIDECAR_EXTENSIONS: &[&str] = &["ass", "ssa", "srt", "vtt"];

pub fn sidecars(video: &Path) -> Vec<SubtitleTrack> {
    sidecar_files(video)
        .into_iter()
        .map(|(path, label)| {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();

            SubtitleTrack {
                id: sidecar_id(&path),
                codec: ext,
                language: sidecar_language(&label),
                title: Some(if label.is_empty() { "External".into() } else { label.clone() }),
                default: false,
                forced: label.to_lowercase().contains("forced"),
                supported: true,
                image: false,
            }
        })
        .collect()
}

fn is_language_tag(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    if matches!(lower.as_str(), "sdh" | "hi" | "cc" | "forced" | "default") {
        return false;
    }
    match lower.split_once('-') {
        Some((lang, region)) => {
            (2..=3).contains(&lang.len())
                && lang.bytes().all(|b| b.is_ascii_lowercase())
                && (2..=4).contains(&region.len())
                && region.bytes().all(|b| b.is_ascii_alphanumeric())
        },
        None => (2..=3).contains(&lower.len()) && lower.bytes().all(|b| b.is_ascii_lowercase()),
    }
}

fn sidecar_language(label: &str) -> Option<String> {
    label.split('.').find(|p| is_language_tag(p)).map(|p| p.to_ascii_lowercase())
}

fn sanitize_language(language: &str) -> String {
    let clean: String = language
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c == '_' { '-' } else { c })
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let clean = clean.trim_matches('-');
    if clean.is_empty() || clean.contains("--") { "und".into() } else { clean.to_string() }
}

pub fn write_sidecar(
    video: &Path,
    language: &str,
    hearing_impaired: bool,
    foreign_parts_only: bool,
    ext: &str,
    content: &str,
) -> std::io::Result<(PathBuf, SubtitleTrack)> {
    let dir = video
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "video path has no folder"))?;
    let stem = video
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "video path has no file name"))?;

    let ext = match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "ass" => "ass",
        "ssa" => "ssa",
        "vtt" => "vtt",
        _ => "srt",
    };

    let mut tags = vec![sanitize_language(language)];
    if foreign_parts_only {
        tags.push("forced".into());
    }
    if hearing_impaired {
        tags.push("sdh".into());
    }
    let suffix = tags.join(".");

    let dest = std::iter::once(dir.join(format!("{stem}.{suffix}.{ext}")))
        .chain((2..=99).map(|n| dir.join(format!("{stem}.{suffix}.{n}.{ext}"))))
        .find(|p| !p.exists())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::AlreadyExists, "too many subtitle files"))?;

    let tmp = dir.join(format!(".{stem}.{}.part", uuid::Uuid::new_v4()));
    std::fs::write(&tmp, content)?;
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    let id = sidecar_id(&dest);
    let track = sidecars(video)
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| std::io::Error::other("written subtitle file could not be indexed"))?;
    Ok((dest, track))
}

fn sidecar_id(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    format!("x{}", hex::encode(Sha256::digest(path.file_name().unwrap_or_default().as_encoded_bytes())))
}

fn sidecar_files(video: &Path) -> Vec<(PathBuf, String)> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str())) else {
        return Vec::new();
    };

    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };

    let mut out: Vec<(PathBuf, String)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| SIDECAR_EXTENSIONS.contains(&e.to_lowercase().as_str()))
        })
        .filter_map(|p| {
            let s = p.file_stem()?.to_str()?;
            let suffix = s.strip_prefix(stem)?;
            if !suffix.is_empty() && !suffix.starts_with(['.', ' ', '_', '-']) {
                return None;
            }
            let label = suffix.trim_start_matches(['.', ' ', '_', '-']).to_string();
            Some((p.clone(), label))
        })
        .collect();

    out.sort();
    out
}

pub enum Subtitles {
    /// An ASS script.
    Script(String),
    /// What the track's pictures are and when they show, as JSON; [`picture`] gives each one.
    Pictures(String),
}

pub fn load(video: &Path, track: &str, cache_dir: &Path) -> anyhow::Result<Subtitles> {
    if track.starts_with('x') {
        let (path, _) = sidecar_files(video)
            .into_iter()
            .find(|(path, _)| sidecar_id(path) == track)
            .ok_or_else(|| anyhow::anyhow!("no such subtitle file"))?;

        let bytes = std::fs::read(&path)?;
        let text = crate::books::txt::decode(&bytes);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();

        return Ok(Subtitles::Script(match ext.as_str() {
            "ass" | "ssa" => text,
            _ => cues_to_ass(&text),
        }));
    }

    let index = embedded_index(track)?;

    if let Some(subtitles) = cached(video, index, cache_dir) {
        return Ok(subtitles);
    }

    extract_all(video, cache_dir)?;
    cached(video, index, cache_dir).ok_or_else(|| anyhow::anyhow!("track #{index} isn't a subtitle track"))
}

/// Picture `id` of an embedded track's, once it's been extracted.
pub fn picture(video: &Path, track: &str, id: usize, cache_dir: &Path) -> anyhow::Result<Vec<u8>> {
    let path = cache_path(video, embedded_index(track)?, cache_dir).with_extension("pictures");
    bitmaps::picture(&path, id)
}

fn embedded_index(track: &str) -> anyhow::Result<usize> {
    Ok(track.strip_prefix('s').ok_or_else(|| anyhow::anyhow!("bad track id"))?.parse()?)
}

fn cached(video: &Path, index: usize, cache_dir: &Path) -> Option<Subtitles> {
    let path = cache_path(video, index, cache_dir);

    if let Ok(script) = std::fs::read_to_string(path.with_extension("ass")) {
        return Some(Subtitles::Script(script));
    }

    std::fs::read_to_string(path.with_extension("json")).ok().map(Subtitles::Pictures)
}

pub fn is_cached(video: &Path, index: usize, cache_dir: &Path) -> bool {
    let path = cache_path(video, index, cache_dir);
    path.with_extension("ass").exists() || path.with_extension("json").exists()
}

fn cache_path(video: &Path, index: usize, cache_dir: &Path) -> PathBuf {
    use sha2::{Digest, Sha256};

    let mtime = std::fs::metadata(video)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let key = hex::encode(&Sha256::digest(format!("{}\0{mtime}", video.display()))[..12]);
    cache_dir.join("subtitles").join(format!("{key}-{index}"))
}

struct Collected {
    codec: ffi::AVCodecID,
    header: String,
    time_base: ffi::AVRational,
    events: Vec<(i64, String)>,
}

fn extract_all(video: &Path, cache_dir: &Path) -> anyhow::Result<()> {
    let started = std::time::Instant::now();
    let mut input = Input::open(video, false)?;
    let mut tracks: HashMap<usize, Collected> = HashMap::new();
    let mut pictures: HashMap<usize, bitmaps::Extraction> = HashMap::new();
    std::fs::create_dir_all(cache_dir.join("subtitles"))?;

    let canvas = input
        .streams()
        .iter()
        .map(|&st| unsafe { &*(*st).codecpar })
        .find(|par| par.codec_type == ffi::AVMEDIA_TYPE_VIDEO && par.width > 0 && par.height > 0)
        .map_or((1920, 1080), |par| (par.width, par.height));

    for (i, &st) in input.streams().iter().enumerate() {
        let st = unsafe { &mut *st };
        let par = unsafe { &*st.codecpar };

        if par.codec_type == ffi::AVMEDIA_TYPE_SUBTITLE && bitmaps::CODECS.contains(&par.codec_id) {
            let path = cache_path(video, i, cache_dir).with_extension("pictures");
            pictures.insert(i, bitmaps::Extraction::new(st, canvas, &path)?);
        } else if par.codec_type == ffi::AVMEDIA_TYPE_SUBTITLE && TEXT_SUBTITLE_CODECS.contains(&par.codec_id) {
            let header = if par.extradata.is_null() || par.extradata_size <= 0 {
                String::new()
            } else {
                String::from_utf8_lossy(unsafe {
                    std::slice::from_raw_parts(par.extradata, par.extradata_size as usize)
                })
                .into_owned()
            };

            tracks.insert(i, Collected { codec: par.codec_id, header, time_base: st.time_base, events: Vec::new() });
        } else {
            st.discard = ffi::AVDISCARD_ALL;
        }
    }

    if tracks.is_empty() && pictures.is_empty() {
        return Ok(());
    }

    let mut pkt = Packet::new();
    let mut order = 0i64;

    while input.read(&mut pkt)? {
        let p = pkt.get();

        if let Some(t) = tracks.get_mut(&(p.stream_index as usize)) {
            let start = if p.pts == ffi::AV_NOPTS_VALUE { p.dts } else { p.pts };
            let start = start as f64 * ff::q2d(t.time_base);
            let end = start + p.duration as f64 * ff::q2d(t.time_base);
            let data = String::from_utf8_lossy(pkt.data()).into_owned();
            order += 1;

            if let Some(ev) = dialogue(t.codec, &data, start, end, order) {
                t.events.push(ev);
            }
        } else if let Some(extraction) = pictures.get_mut(&(p.stream_index as usize)) {
            extraction.push(&pkt)?;
        }

        pkt.unref();
    }

    for (index, extraction) in pictures {
        let path = cache_path(video, index, cache_dir);
        let shows = extraction.finish(&path.with_extension("pictures"))?;
        write_whole(&path.with_extension("json"), shows)?;
    }

    for (index, t) in tracks {
        let mut events = t.events;
        events.sort_by_key(|e| e.0);

        let mut out = if t.codec == ffi::AV_CODEC_ID_ASS || t.codec == ffi::AV_CODEC_ID_SSA {
            ass_header(&t.header)
        } else {
            DEFAULT_HEADER.to_string()
        };

        for (_, line) in events {
            out.push_str(&line);
            out.push('\n');
        }

        write_whole(&cache_path(video, index, cache_dir).with_extension("ass"), out)?;
    }

    tracing::debug!("extracted subtitles from {} in {:.1?}", video.display(), started.elapsed());
    Ok(())
}

/// Readers mustn't see a track half written, or the browser keeps it for an hour.
fn write_whole(file: &Path, contents: String) -> std::io::Result<()> {
    let tmp = file.with_extension("part");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, file)
}

fn ass_header(extradata: &str) -> String {
    let mut h = extradata.trim_end().to_string();

    if !h.contains("[Events]") {
        h.push_str("\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text");
    }

    h.push('\n');
    h
}

fn dialogue(codec: ffi::AVCodecID, data: &str, start: f64, end: f64, order: i64) -> Option<(i64, String)> {
    let (s, e) = (ass_time(start), ass_time(end));

    if codec == ffi::AV_CODEC_ID_ASS || codec == ffi::AV_CODEC_ID_SSA {
        let mut parts = data.splitn(9, ',');
        let read_order: i64 = parts.next()?.trim().parse().unwrap_or(order);
        let layer = parts.next()?;
        let rest: Vec<&str> = parts.collect();

        if rest.len() != 7 {
            return None;
        }

        return Some((read_order, format!("Dialogue: {layer},{s},{e},{}", rest.join(","))));
    }

    Some((order, format!("Dialogue: 0,{s},{e},Default,,0,0,0,,{}", html_to_ass(data))))
}

fn ass_time(secs: f64) -> String {
    let cs = (secs.max(0.0) * 100.0).round() as u64;
    format!("{}:{:02}:{:02}.{:02}", cs / 360000, cs / 6000 % 60, cs / 100 % 60, cs % 100)
}

fn html_to_ass(text: &str) -> String {
    let mut s = text.trim().replace("\r\n", "\n").replace('\n', "\\N");

    for (from, to) in [
        ("<i>", "{\\i1}"),
        ("</i>", "{\\i0}"),
        ("<b>", "{\\b1}"),
        ("</b>", "{\\b0}"),
        ("<u>", "{\\u1}"),
        ("</u>", "{\\u0}"),
    ] {
        s = s.replace(from, to).replace(&from.to_uppercase(), to);
    }

    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;

    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {},
        }
    }

    out
}

const DEFAULT_HEADER: &str = "[Script Info]
ScriptType: v4.00+
PlayResX: 1920
PlayResY: 1080
ScaledBorderAndShadow: yes
WrapStyle: 0

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00101010,&H80000000,0,0,0,0,100,100,0,0,1,3,1,2,120,120,64,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
";

fn parse_cue_time(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();

    let (h, m, sec) = match parts.as_slice() {
        [h, m, s] => (h.parse::<f64>().ok()?, m.parse::<f64>().ok()?, s.parse::<f64>().ok()?),
        [m, s] => (0.0, m.parse::<f64>().ok()?, s.parse::<f64>().ok()?),
        _ => return None,
    };

    Some(h * 3600.0 + m * 60.0 + sec)
}

fn cues_to_ass(text: &str) -> String {
    let mut out = DEFAULT_HEADER.to_string();
    let text = text.replace("\r\n", "\n");

    for block in text.split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some(timing) = lines.next() else { continue };
        let mut t = timing.split("-->");
        let (Some(a), Some(b)) = (t.next(), t.next()) else { continue };
        let b = b.split_whitespace().next().unwrap_or_default();
        let (Some(start), Some(end)) = (parse_cue_time(a), parse_cue_time(b)) else { continue };
        let body: Vec<&str> = lines.collect();

        let _ = writeln!(
            out,
            "Dialogue: 0,{},{},Default,,0,0,0,,{}",
            ass_time(start),
            ass_time(end),
            html_to_ass(&body.join("\n"))
        );
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecars_match_boundaries_and_keep_their_identity() {
        let dir = std::env::temp_dir().join(format!("tinystream-sidecars-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("Episode1.mkv");
        std::fs::write(dir.join("Episode10.en.srt"), "wrong").unwrap();
        std::fs::write(dir.join("Episode1Extra.srt"), "wrong").unwrap();
        std::fs::write(dir.join("Episode1.en.srt"), "1\n00:00:01,000 --> 00:00:02,000\nEnglish\n").unwrap();
        let tracks = sidecars(&video);
        assert_eq!(tracks.len(), 1);
        let id = tracks[0].id.clone();
        std::fs::write(dir.join("Episode1.de.srt"), "German").unwrap();
        assert!(matches!(load(&video, &id, &dir).unwrap(), Subtitles::Script(s) if s.contains("English")));
        std::fs::remove_file(dir.join("Episode1.en.srt")).unwrap();
        assert!(load(&video, &id, &dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn image_tracks_become_pictures_and_when_they_show() {
        let video = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/desktop/mpv/tests/data/bitmap.mkv"));
        let cache = std::env::temp_dir().join(format!("tinystream-pictures-{}", uuid::Uuid::new_v4()));

        // A PGS track that clears at 0.7s, and a VobSub one that says how long it shows.
        for (track, end) in [("s1", 0.7), ("s2", 745.642)] {
            let Subtitles::Pictures(index) = load(video, track, &cache).unwrap() else {
                panic!("{track} isn't pictures")
            };
            let index: serde_json::Value = serde_json::from_str(&index).unwrap();
            assert_eq!((index["width"].as_i64(), index["height"].as_i64()), (Some(320), Some(180)));

            let cues = index["cues"].as_array().unwrap();
            assert_eq!(cues.len(), 1, "{track}");
            assert_eq!((cues[0]["start"].as_f64(), cues[0]["end"].as_f64()), (Some(0.0), Some(end)), "{track}");

            let p = &cues[0]["pictures"][0];
            let [id, x, y, width, height] = ["id", "x", "y", "width", "height"].map(|k| p[k].as_i64().unwrap());
            assert!(x <= 100 && y <= 80 && x + width >= 200 && y + height >= 100, "{track}: {p}");

            let png = picture(video, track, id as usize, &cache).unwrap();
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
            let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as i64;
            assert_eq!((size(16), size(20)), (width, height));
            assert!(picture(video, track, id as usize + 1, &cache).is_err());
        }

        assert!(is_cached(video, 1, &cache) && is_cached(video, 2, &cache));
        std::fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn srt() {
        let ass = cues_to_ass(
            "1\n00:00:01,000 --> 00:00:02,500\n<i>Hello</i>\nthere\n\n2\n00:01:00,000 --> 00:01:01,000\nBye\n",
        );

        assert!(ass.contains("Dialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,{\\i1}Hello{\\i0}\\Nthere"));
        assert!(ass.contains("0:01:00.00,0:01:01.00"));
    }

    #[test]
    fn matroska_ass_packet() {
        let (order, line) = dialogue(ffi::AV_CODEC_ID_ASS, "12,0,Default,,0,0,0,,Hi, you", 1.0, 2.0, 0).unwrap();
        assert_eq!(order, 12);
        assert_eq!(line, "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hi, you");
    }

    #[test]
    fn sidecar_language_parses_bcp47_and_ignores_flags() {
        assert_eq!(sidecar_language("pt-br.hi"), Some("pt-br".into()));
        assert_eq!(sidecar_language("zh-CN.sdh"), Some("zh-cn".into()));
        assert_eq!(sidecar_language("hi.sdh.cc.en.forced"), Some("en".into()));
        assert_eq!(sidecar_language("part1.es-419"), Some("es-419".into()));

        let dir = std::env::temp_dir().join(format!("tinystream-sidecar-lang-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("Episode1.mkv");
        std::fs::write(dir.join("Episode1.pt-br.hi.srt"), "Oi").unwrap();
        std::fs::write(dir.join("Episode1.en.forced.srt"), "Sign").unwrap();

        let tracks = sidecars(&video);
        assert_eq!(tracks.len(), 2);
        let pt = tracks.iter().find(|t| t.title.as_deref() == Some("pt-br.hi")).unwrap();
        assert_eq!(pt.language.as_deref(), Some("pt-br"));
        assert!(!pt.forced);
        let en = tracks.iter().find(|t| t.title.as_deref() == Some("en.forced")).unwrap();
        assert_eq!(en.language.as_deref(), Some("en"));
        assert!(en.forced);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn write_sidecar_avoids_clobbering_and_loads_back() {
        let dir = std::env::temp_dir().join(format!("tinystream-write-sidecar-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("Movie (2024).mkv");

        let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";
        let (first, t1) = write_sidecar(&video, "en", false, false, ".SRT", srt).unwrap();
        assert_eq!(first.file_name().unwrap(), "Movie (2024).en.srt");
        assert_eq!(t1.language.as_deref(), Some("en"));
        assert!(!t1.forced);

        let (second, t2) = write_sidecar(&video, "en", false, false, "srt", "alt").unwrap();
        assert_eq!(second.file_name().unwrap(), "Movie (2024).en.2.srt");
        assert_ne!(t1.id, t2.id);

        let (forced, t3) = write_sidecar(&video, "pt_BR", true, true, "unknown", srt).unwrap();
        assert_eq!(forced.file_name().unwrap(), "Movie (2024).pt-br.forced.sdh.srt");
        assert_eq!(t3.language.as_deref(), Some("pt-br"));
        assert!(t3.forced);

        // Non-UTF-8 sidecar saved alongside loads with encoding detection.
        let win1252 = b"1\n00:00:01,000 --> 00:00:02,000\nCaf\xe9\n";
        std::fs::write(dir.join("Movie (2024).fr.srt"), win1252).unwrap();
        let fr = sidecars(&video).into_iter().find(|t| t.language.as_deref() == Some("fr")).unwrap();
        assert!(matches!(load(&video, &fr.id, &dir).unwrap(), Subtitles::Script(s) if s.contains("Café")));

        assert!(matches!(load(&video, &t1.id, &dir).unwrap(), Subtitles::Script(s) if s.contains("Hello")));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
