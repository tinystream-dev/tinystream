// SPDX-License-Identifier: AGPL-3.0-or-later

//! Where the app keeps its files: the XDG directories on Linux, through `dirs` so other platforms
//! map onto their own.

use std::path::{Path, PathBuf};
use std::{fs, io};

const APP: &str = "cobia";

/// Files edited by hand, like `mpv.conf`.
pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join(APP))
}

/// What the app remembers between runs, like the window's size.
pub fn state_dir() -> Option<PathBuf> {
    dirs::state_dir().or_else(dirs::data_local_dir).map(|dir| dir.join(APP))
}

pub fn cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join(APP))
}

/// What the app keeps for you, like offline downloads (#97).
pub fn data_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|dir| dir.join(APP))
}

/// The server can share these directories. Move only desktop files, keeping each offline
/// index together with its media and leaving existing Cobia entries alone.
pub fn migrate() -> io::Result<()> {
    if let Some(dir) = state_dir() {
        migrate_entries(&dir, &["window.json", "notifications.json", "players", "recents", "tokens"])?;
    }
    if let Some(dir) = data_dir() {
        migrate_entries(&dir, &["offline"])?;
    }
    if let Some(dir) = config_dir() {
        migrate_entries(
            &dir,
            &["mpv.conf", "guest-name", "reader-size", "music-settings", "music-dismissed", "servers.json"],
        )?;
    }
    Ok(())
}

fn migrate_entries(dir: &Path, names: &[&str]) -> io::Result<()> {
    let legacy = dir.with_file_name("tinystream");
    for name in names {
        let source = legacy.join(name);
        let target = dir.join(name);
        if fs::symlink_metadata(&target).is_ok() || !source.try_exists()? {
            continue;
        }
        fs::create_dir_all(dir)?;
        fs::rename(source, target)?;
    }
    Ok(())
}
