// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};

use image::{ImageReader, Limits};

pub const ARTWORK_MAX: usize = 8 * 1024 * 1024;
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif"];
pub const POSTER_NAMES: &[&str] = &["poster", "thumbnail", "folder", "cover"];
pub const BACKDROP_NAMES: &[&str] = &["backdrop", "banner", "fanart", "background"];

const DIR_CACHE_TTL: Duration = Duration::from_secs(30);
const DIR_CACHE_MAX: usize = 16_384;

struct DirArtEntry {
    checked: Instant,
    files: HashMap<String, (PathBuf, String)>,
}

#[derive(Default)]
struct DirArtCache {
    entries: HashMap<PathBuf, DirArtEntry>,
    generation: u64,
}

static DIR_ART_CACHE: LazyLock<RwLock<DirArtCache>> = LazyLock::new(|| RwLock::new(DirArtCache::default()));

pub fn clear_local_art_cache() {
    if let Ok(mut cache) = DIR_ART_CACHE.write() {
        cache.entries.clear();
        cache.generation += 1;
    }
}

pub(super) fn invalidate_local_art_cache(mut matches: impl FnMut(&Path) -> bool) {
    if let Ok(mut cache) = DIR_ART_CACHE.write() {
        cache.entries.retain(|dir, _| !matches(dir));
        cache.generation += 1;
    }
}

fn format_version(m: &std::fs::Metadata) -> String {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| format!("{}-{}", d.as_nanos(), m.len()))
        .unwrap_or_else(|| "0".into())
}

fn scan_dir_images(dir: &Path) -> HashMap<String, (PathBuf, String)> {
    let mut files = HashMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return files };

    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else { continue };
        let Some((_, ext)) = name_str.rsplit_once('.') else { continue };

        if !IMAGE_EXTENSIONS.contains(&ext) {
            continue;
        }

        let path = entry.path();
        let metadata = match entry.file_type() {
            Ok(ft) if ft.is_file() => entry.metadata().or_else(|_| path.metadata()),
            Ok(ft) if ft.is_symlink() => path.metadata(),
            _ => continue,
        };

        if let Ok(metadata) = metadata
            && metadata.is_file()
        {
            files.insert(name_str.to_string(), (path, format_version(&metadata)));
        }
    }

    files
}

fn find_in_map(files: &HashMap<String, (PathBuf, String)>, names: &[&str]) -> Option<(PathBuf, String)> {
    if files.is_empty() {
        return None;
    }

    for name in names {
        for ext in IMAGE_EXTENSIONS {
            let key = format!("{name}.{ext}");
            if let Some(hit) = files.get(&key) {
                return Some(hit.clone());
            }
        }
    }

    None
}

pub fn local_art_cached(dir: &Path, names: &[&str]) -> Option<(PathBuf, String)> {
    let now = Instant::now();

    let generation = match DIR_ART_CACHE.read() {
        Ok(cache) => {
            if let Some(entry) = cache.entries.get(dir)
                && now.duration_since(entry.checked) < DIR_CACHE_TTL
            {
                return find_in_map(&entry.files, names);
            }
            Some(cache.generation)
        },
        Err(_) => None,
    };

    let files = scan_dir_images(dir);
    let hit = find_in_map(&files, names);

    // A directory read already in flight must not refill the cache after a rescan invalidates it.
    if let Ok(mut cache) = DIR_ART_CACHE.write()
        && generation == Some(cache.generation)
    {
        if cache.entries.len() >= DIR_CACHE_MAX {
            cache.entries.clear();
        }
        cache.entries.insert(dir.to_path_buf(), DirArtEntry { checked: now, files });
    }

    hit
}

pub fn local_still_cached(video: &Path) -> Option<(PathBuf, String)> {
    let stem = video.file_stem()?.to_str()?;
    local_art_cached(video.parent()?, &[&format!("{stem}.thumbnail"), stem])
}

pub fn local_art(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    for name in names {
        for ext in IMAGE_EXTENSIONS {
            let p = dir.join(format!("{name}.{ext}"));

            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(test)]
pub fn local_still(video: &Path) -> Option<PathBuf> {
    let stem = video.file_stem()?.to_str()?;
    local_art(video.parent()?, &[&format!("{stem}.thumbnail"), stem])
}

pub fn local_version(path: Option<&Path>) -> String {
    path.and_then(|p| p.metadata().ok()).map(|m| format_version(&m)).unwrap_or_else(|| "0".into())
}

fn magic(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, b'P', b'N', b'G', 13, 10, 26, 10, ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
        _ => None,
    }
}

pub fn image_type(data: &[u8]) -> Result<&'static str, &'static str> {
    if data.len() > ARTWORK_MAX {
        return Err("that picture is too big (8 MB at most)");
    }
    magic(data).ok_or("pictures have to be PNG, JPEG, WebP or GIF")
}

/// The type to serve a picture as: what its bytes say, or else its extension's, as long as that's
/// an image a browser can't run anything in.
pub fn served_type(path: &Path, data: &[u8]) -> String {
    if let Some(mime) = magic(data) {
        return mime.into();
    }

    let guess = mime_guess::from_path(path).first_or_octet_stream();

    if guess.type_() == mime_guess::mime::IMAGE && guess.subtype() != mime_guess::mime::SVG {
        guess.to_string()
    } else {
        "application/octet-stream".into()
    }
}

pub fn validate_image(data: &[u8]) -> Result<(), &'static str> {
    image_type(data)?;

    let mut reader =
        ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|_| "that picture could not be decoded")?;

    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|_| "that picture is corrupt or exceeds the image limits")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn directory() -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);

        let p = std::env::temp_dir().join(format!(
            "cobia-art-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));

        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn title_aliases_and_existing_precedence() {
        let dir = directory();
        fs::write(dir.join("thumbnail.png"), []).unwrap();
        fs::write(dir.join("banner.webp"), []).unwrap();
        assert_eq!(local_art(&dir, POSTER_NAMES), Some(dir.join("thumbnail.png")));
        assert_eq!(local_art(&dir, BACKDROP_NAMES), Some(dir.join("banner.webp")));
        fs::write(dir.join("poster.jpg"), []).unwrap();
        assert_eq!(local_art(&dir, POSTER_NAMES), Some(dir.join("poster.jpg")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn episode_sidecars_are_specific_to_the_video() {
        let dir = directory();
        fs::write(dir.join("Episode 1.png"), []).unwrap();
        fs::write(dir.join("Episode 1.thumbnail.webp"), []).unwrap();
        let video = dir.join("Episode 1.mkv");
        assert_eq!(local_still(&video), Some(dir.join("Episode 1.thumbnail.webp")));
        assert_eq!(local_still(&dir.join("Episode 2.mkv")), None);
        fs::remove_file(dir.join("Episode 1.thumbnail.webp")).unwrap();
        assert_eq!(local_still(&video), Some(dir.join("Episode 1.png")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_jpeg_sidecars_and_all_image_formats_work() {
        let dir = directory();

        for ext in IMAGE_EXTENSIONS {
            let image = dir.join(format!("Episode.{ext}"));
            fs::write(&image, []).unwrap();
            assert_eq!(local_still(&dir.join("Episode.mp4")), Some(image.clone()));
            fs::remove_file(image).unwrap();
        }

        fs::create_dir(dir.join("thumbnail.png")).unwrap();
        fs::write(dir.join("thumbnail.svg"), []).unwrap();
        assert_eq!(local_art(&dir, POSTER_NAMES), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pictures_are_served_as_what_they_are() {
        let png = [0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0];
        assert_eq!(served_type(Path::new("a.jpg"), &png), "image/png");
        assert_eq!(served_type(Path::new("a.html"), &png), "image/png");
        assert_eq!(served_type(Path::new("a.avif"), b"...."), "image/avif");
        assert_eq!(served_type(Path::new("a.html"), b"<html>"), "application/octet-stream");
        assert_eq!(served_type(Path::new("a.svg"), b"<svg>"), "application/octet-stream");
    }

    #[test]
    fn replacing_a_sidecar_changes_its_cache_version() {
        let dir = directory();
        let image = dir.join("thumbnail.png");
        fs::write(&image, b"first").unwrap();
        let before = local_version(Some(&image));
        fs::write(&image, b"second picture").unwrap();
        assert_ne!(local_version(Some(&image)), before);
        assert_eq!(local_version(None), "0");
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_posters_and_stills_follow_the_target_revision() {
        use std::os::unix::fs::symlink;

        let dir = directory();
        let target = dir.join("design.jpg");
        let poster = dir.join("poster.jpg");
        let still = dir.join("Episode.thumbnail.jpg");
        let video = dir.join("Episode.mkv");
        fs::write(&target, b"first").unwrap();
        symlink("design.jpg", &poster).unwrap();
        symlink("design.jpg", &still).unwrap();

        let before = local_art_cached(&dir, POSTER_NAMES).unwrap();
        let still_before = local_still_cached(&video).unwrap();
        clear_local_art_cache();
        assert_eq!(local_art_cached(&dir, POSTER_NAMES), Some(before.clone()));
        assert_eq!(local_still_cached(&video), Some(still_before.clone()));

        fs::write(&target, b"replacement picture").unwrap();
        clear_local_art_cache();
        let after = local_art_cached(&dir, POSTER_NAMES).unwrap();
        let still_after = local_still_cached(&video).unwrap();
        assert_ne!(after.1, before.1);
        assert_ne!(still_after.1, still_before.1);
        assert_eq!(after, (poster, local_version(Some(&target))));
        assert_eq!(still_after, (still, after.1));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn uploads_use_content_type_and_reject_unsupported_or_oversized_data() {
        assert_eq!(image_type(b"\x89PNG\r\n\x1a\n"), Ok("image/png"));
        assert_eq!(image_type(b"\xff\xd8\xff"), Ok("image/jpeg"));
        assert_eq!(image_type(b"RIFF0000WEBP"), Ok("image/webp"));
        assert_eq!(image_type(b"GIF89a"), Ok("image/gif"));
        assert!(image_type(b"<svg></svg>").is_err());
        assert!(image_type(b"\x89PNG").is_err());
        assert!(image_type(&vec![0; ARTWORK_MAX + 1]).is_err());
    }

    #[test]
    fn uploads_require_decodable_images() {
        for header in [b"\x89PNG\r\n\x1a\n".as_slice(), b"\xff\xd8\xff", b"RIFF0000WEBP", b"GIF89a"] {
            assert!(validate_image(header).is_err());
        }

        let picture = image::DynamicImage::new_rgb8(2, 2);

        for format in
            [image::ImageFormat::Png, image::ImageFormat::Jpeg, image::ImageFormat::WebP, image::ImageFormat::Gif]
        {
            let mut data = Cursor::new(Vec::new());
            picture.write_to(&mut data, format).unwrap();
            assert_eq!(validate_image(data.get_ref()), Ok(()));
            let half = data.get_ref().len() / 2;
            data.get_mut().truncate(half);
            assert!(validate_image(data.get_ref()).is_err());
        }
    }

    #[test]
    fn uploads_limit_decoded_dimensions() {
        let picture = image::DynamicImage::new_luma8(8193, 1);
        let mut data = Cursor::new(Vec::new());
        picture.write_to(&mut data, image::ImageFormat::Png).unwrap();
        assert!(data.get_ref().len() < ARTWORK_MAX);
        assert!(validate_image(data.get_ref()).is_err());
    }
}
