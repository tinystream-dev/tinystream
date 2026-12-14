// SPDX-License-Identifier: AGPL-3.0-or-later

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};

use crate::cli::Cli;

#[derive(Debug, Clone, Copy)]
pub enum Source {
    Flag,
    Default,
    LegacyDefault,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Source::Flag => "flag/env",
            Source::Default => "default",
            Source::LegacyDefault => "tinystream default",
        })
    }
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub config_file: PathBuf,
    pub config_source: Source,
    pub data_dir: PathBuf,
    pub data_source: Source,
    pub secret_key: PathBuf,
    database: PathBuf,
    pub other_databases: Vec<PathBuf>,
}

impl Paths {
    pub fn resolve(cli: &Cli) -> anyhow::Result<Self> {
        let legacy_config = legacy_env("TINYSTREAM_CONFIG");
        let (config_file, config_source) = match cli.config.as_ref().or(legacy_config.as_ref()) {
            Some(p) => (absolute(p)?, Source::Flag),
            None => {
                let base = dirs::config_local_dir()
                    .context("can't find a config directory: set $HOME (or $XDG_CONFIG_HOME), or pass --config")?;
                default_config(&base)?
            },
        };

        let legacy_data = legacy_env("TINYSTREAM_DATA_DIR");
        let (data_dir, fallback) = match cli.data_dir.as_ref().or(legacy_data.as_ref()) {
            Some(p) => (absolute(p)?, None),
            None => {
                let base = dirs::data_local_dir()
                    .context("can't find a data directory: set $HOME (or $XDG_DATA_HOME), or pass --data-dir")?;
                (base.join("cobia"), Some(base.join("tinystream")))
            },
        };
        let (database, other_databases) = find_database(&data_dir, fallback.as_deref())?;
        let (data_dir, data_source) = match fallback {
            Some(legacy) if database.starts_with(&legacy) => (legacy, Source::LegacyDefault),
            Some(_) => (data_dir, Source::Default),
            None => (data_dir, Source::Flag),
        };

        let legacy_key = legacy_env("TINYSTREAM_SECRET_KEY_FILE");
        let secret_key = match cli.secret_key_file.as_ref().or(legacy_key.as_ref()) {
            Some(p) => absolute(p)?,
            None => data_dir.join("secret.key"),
        };

        Ok(Self { config_file, config_source, data_dir, data_source, secret_key, database, other_databases })
    }

    pub fn config_dir(&self) -> &Path {
        self.config_file.parent().unwrap_or(Path::new("/"))
    }

    pub fn database(&self) -> &Path {
        &self.database
    }

    pub fn current_log(&self) -> PathBuf {
        self.data_dir.join("current.log")
    }

    pub fn previous_log(&self) -> PathBuf {
        self.data_dir.join("previous.log")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.data_dir.join("cache")
    }

    #[cfg(feature = "extensions")]
    pub fn extensions_dir(&self) -> PathBuf {
        self.data_dir.join("extensions")
    }
}

fn legacy_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn default_config(base: &Path) -> anyhow::Result<(PathBuf, Source)> {
    let current = base.join("cobia/config.toml");
    let legacy = base.join("tinystream/config.toml");
    if !exists(&current)? && exists(&legacy)? {
        Ok((legacy, Source::LegacyDefault))
    } else {
        Ok((current, Source::Default))
    }
}

fn find_database(data_dir: &Path, fallback: Option<&Path>) -> anyhow::Result<(PathBuf, Vec<PathBuf>)> {
    let current = data_dir.join("cobia.db");
    let mut existing = Vec::new();
    for dir in std::iter::once(data_dir).chain(fallback) {
        for name in ["cobia.db", "tinystream.db"] {
            let path = dir.join(name);
            if exists(&path)? {
                existing.push(path);
            }
        }
    }

    let mut existing = existing.into_iter();
    let database = existing.next().unwrap_or(current);
    Ok((database, existing.collect()))
}

fn exists(path: &Path) -> anyhow::Result<bool> {
    path.try_exists().with_context(|| format!("can't check {}", path.display()))
}

fn absolute(p: &Path) -> anyhow::Result<PathBuf> {
    let p = expand_tilde(p)?;
    if p.is_absolute() { Ok(p) } else { Ok(std::env::current_dir()?.join(p)) }
}

/// The variable `~` stands for.
pub const HOME: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };

pub fn home() -> Option<PathBuf> {
    std::env::var_os(HOME).filter(|h| !h.is_empty()).map(PathBuf::from)
}

pub fn expand_tilde(p: &Path) -> anyhow::Result<PathBuf> {
    let Ok(rest) = p.strip_prefix("~") else {
        return Ok(p.to_path_buf());
    };

    match home() {
        Some(home) => Ok(home.join(rest)),
        None => bail!(
            "`{}` starts with `~`, but {HOME} is not set. When running as a service, set {HOME} in \
             the service definition (e.g. `export HOME=/home/you` in your runit `run` script) or \
             use an absolute path",
            p.display()
        ),
    }
}

pub fn resolve_config_path(raw: &str, config_dir: &Path) -> anyhow::Result<PathBuf> {
    let p = expand_tilde(Path::new(raw))?;
    Ok(if p.is_absolute() { p } else { config_dir.join(p) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_existing_database_and_config_without_moving_them() {
        let root = std::env::temp_dir().join(format!("cobia-paths-{}", uuid::Uuid::new_v4()));
        let current = root.join("cobia");
        let legacy = root.join("tinystream");
        std::fs::create_dir_all(&current).unwrap();
        std::fs::create_dir_all(&legacy).unwrap();

        let before = find_database(&current, Some(&legacy)).unwrap();
        assert_eq!(before, (current.join("cobia.db"), Vec::new()));

        let old_config = legacy.join("config.toml");
        let old_database = legacy.join("tinystream.db");
        std::fs::write(&old_config, "old config").unwrap();
        std::fs::write(&old_database, "old database").unwrap();
        assert_eq!(default_config(&root).unwrap().0, old_config);
        assert_eq!(find_database(&current, Some(&legacy)).unwrap(), (old_database.clone(), Vec::new()));
        assert_eq!(find_database(&legacy, None).unwrap(), (old_database.clone(), Vec::new()));
        assert_eq!(find_database(&current, None).unwrap(), before);

        let new_config = current.join("config.toml");
        let new_database = current.join("cobia.db");
        let same_dir_legacy = current.join("tinystream.db");
        std::fs::write(&new_config, "new config").unwrap();
        std::fs::write(&same_dir_legacy, "mounted database").unwrap();
        assert_eq!(default_config(&root).unwrap().0, new_config);
        assert_eq!(find_database(&current, None).unwrap(), (same_dir_legacy.clone(), Vec::new()));
        std::fs::write(&new_database, "new database").unwrap();
        assert_eq!(
            find_database(&current, Some(&legacy)).unwrap(),
            (new_database, vec![same_dir_legacy, old_database.clone()])
        );
        assert_eq!(std::fs::read_to_string(old_database).unwrap(), "old database");
        std::fs::remove_dir_all(root).unwrap();
    }
}
