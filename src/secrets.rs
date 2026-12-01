// SPDX-License-Identifier: AGPL-3.0-or-later

//! The key encryption key, which seals the secrets kept in the database: extensions' secret
//! settings.
//!
//! It's a file in the data directory, made on first start, or wherever `--secret-key-file` says
//! (for Docker secrets). Losing it only loses the secrets: they show as needing to be entered
//! again, and nothing else is affected.

use std::path::Path;

use anyhow::Context;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

const NONCE: usize = 24;

#[derive(Clone)]
struct Key {
    bytes: [u8; 32],
    id: String,
}

impl Key {
    fn generate() -> Self {
        let mut bytes = [0u8; 32];
        rand::rng().fill_bytes(&mut bytes);
        Self::new(bytes)
    }

    fn new(bytes: [u8; 32]) -> Self {
        let digest = Sha256::new().chain_update(b"tinystream secret key\0").chain_update(bytes).finalize();
        Self { bytes, id: hex::encode(&digest[..8]) }
    }

    fn read(path: &Path) -> anyhow::Result<Option<Self>> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("can't read {}", path.display())),
        };

        let bytes = STANDARD
            .decode(text.trim())
            .ok()
            .and_then(|b| <[u8; 32]>::try_from(b).ok())
            .with_context(|| format!("{} isn't a key: it should hold 32 bytes in base64", path.display()))?;

        Ok(Some(Self::new(bytes)))
    }

    fn write(&self, path: &Path) -> anyhow::Result<()> {
        use std::io::Write;

        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }

        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);

        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);

        let mut file = options.open(path).with_context(|| format!("can't write {}", path.display()))?;
        writeln!(file, "{}", STANDARD.encode(self.bytes))?;
        file.sync_all()?;
        Ok(())
    }

    fn seal(&self, aad: &[u8], plain: &[u8]) -> Vec<u8> {
        let mut nonce = [0u8; NONCE];
        rand::rng().fill_bytes(&mut nonce);

        let sealed = XChaCha20Poly1305::new((&self.bytes).into())
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad })
            .expect("XChaCha20-Poly1305 seals anything");

        [&nonce[..], &sealed].concat()
    }

    fn open(&self, aad: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, sealed) = sealed.split_at_checked(NONCE)?;
        XChaCha20Poly1305::new((&self.bytes).into())
            .decrypt(XNonce::from_slice(nonce), Payload { msg: sealed, aad })
            .ok()
    }
}

/// Binds a sealed setting to its extension and name, so it can't be moved to another one.
fn aad(extension: &str, name: &str) -> Vec<u8> {
    format!("extension setting\0{extension}\0{name}").into_bytes()
}

pub struct Sealed {
    pub bytes: Vec<u8>,
    pub key_id: String,
}

pub struct Secrets {
    key: Key,
}

impl Secrets {
    /// Reads the key at `path`, or makes one there if there's none.
    pub async fn open(path: &Path, db: &SqlitePool) -> anyhow::Result<Self> {
        let key = match Key::read(path)? {
            Some(key) => key,
            None => {
                let key = Key::generate();
                key.write(path)?;

                match sealed_with_another(db, &key.id).await? {
                    0 => tracing::info!("made a key encryption key at {}", path.display()),
                    lost => tracing::warn!(
                        "there was no key encryption key at {}, so I made a new one; {lost} secret {} to be \
                         entered again",
                        path.display(),
                        if lost == 1 { "setting needs" } else { "settings need" }
                    ),
                }

                key
            },
        };

        Ok(Self { key })
    }

    pub fn seal_setting(&self, extension: &str, name: &str, plain: &[u8]) -> Sealed {
        Sealed { bytes: self.key.seal(&aad(extension, name), plain), key_id: self.key.id.clone() }
    }

    /// `None` when another key sealed it, so it needs entering again.
    pub fn open_setting(&self, extension: &str, name: &str, key_id: &str, sealed: &[u8]) -> Option<Vec<u8>> {
        if self.key.id != key_id {
            return None;
        }

        self.key.open(&aad(extension, name), sealed)
    }
}

async fn sealed_with_another(db: &SqlitePool, key_id: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM extension_settings WHERE secret IS NOT NULL AND key_id <> ?")
        .bind(key_id)
        .fetch_one(db)
        .await
}

#[cfg(test)]
pub mod tests {
    use std::path::PathBuf;

    use super::*;

    pub async fn setup() -> (SqlitePool, PathBuf) {
        let dir = std::env::temp_dir().join(format!("tinystream-secrets-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        (crate::db::open(&dir.join("tinystream.db")).await.unwrap(), dir.join("secret.key"))
    }

    async fn store(db: &SqlitePool, secrets: &Secrets, extension: &str, name: &str, plain: &str) {
        let sealed = secrets.seal_setting(extension, name, plain.as_bytes());
        sqlx::query("INSERT INTO extension_settings (extension_id, name, secret, key_id) VALUES (?, ?, ?, ?)")
            .bind(extension)
            .bind(name)
            .bind(sealed.bytes)
            .bind(sealed.key_id)
            .execute(db)
            .await
            .unwrap();
    }

    async fn stored(db: &SqlitePool, secrets: &Secrets, extension: &str, name: &str) -> Option<String> {
        let (key_id, sealed): (String, Vec<u8>) =
            sqlx::query_as("SELECT key_id, secret FROM extension_settings WHERE extension_id = ? AND name = ?")
                .bind(extension)
                .bind(name)
                .fetch_one(db)
                .await
                .unwrap();
        secrets.open_setting(extension, name, &key_id, &sealed).map(|p| String::from_utf8(p).unwrap())
    }

    #[tokio::test]
    async fn the_key_survives_a_restart() {
        let (db, path) = setup().await;
        let secrets = Secrets::open(&path, &db).await.unwrap();
        store(&db, &secrets, "bot", "token", "hunter2").await;

        let again = Secrets::open(&path, &db).await.unwrap();
        assert_eq!(stored(&db, &again, "bot", "token").await.as_deref(), Some("hunter2"));
    }

    #[tokio::test]
    async fn a_sealed_setting_only_opens_where_it_was_sealed() {
        let (db, path) = setup().await;
        let secrets = Secrets::open(&path, &db).await.unwrap();
        let sealed = secrets.seal_setting("bot", "token", b"hunter2");

        assert!(secrets.open_setting("bot", "token", &sealed.key_id, &sealed.bytes).is_some());
        assert!(secrets.open_setting("bot", "other", &sealed.key_id, &sealed.bytes).is_none());
        assert!(secrets.open_setting("evil", "token", &sealed.key_id, &sealed.bytes).is_none());
    }

    #[tokio::test]
    async fn losing_the_key_only_loses_the_secrets() {
        let (db, path) = setup().await;
        let secrets = Secrets::open(&path, &db).await.unwrap();
        store(&db, &secrets, "bot", "token", "hunter2").await;
        std::fs::remove_file(&path).unwrap();

        let fresh = Secrets::open(&path, &db).await.unwrap();
        assert!(path.is_file());
        assert_eq!(stored(&db, &fresh, "bot", "token").await, None);

        store(&db, &fresh, "bot", "other", "new").await;
        assert_eq!(stored(&db, &fresh, "bot", "other").await.as_deref(), Some("new"));
    }
}
