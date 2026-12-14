// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::Duration;

use anyhow::{bail, ensure};
use reqwest::dns::{Name, Resolve, Resolving};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex as AsyncMutex;
use url::{Host, Url};

use crate::library::{ARTWORK_MAX, IMAGE_EXTENSIONS, validate_image};

static DOWNLOADS: LazyLock<Mutex<HashMap<PathBuf, Weak<AsyncMutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn download_lock(file: &Path) -> Arc<AsyncMutex<()>> {
    let mut downloads = DOWNLOADS.lock().unwrap_or_else(|e| e.into_inner());
    downloads.retain(|_, lock| lock.strong_count() > 0);

    if let Some(lock) = downloads.get(file).and_then(Weak::upgrade) {
        return lock;
    }

    let lock = Arc::new(AsyncMutex::new(()));
    downloads.insert(file.to_path_buf(), Arc::downgrade(&lock));
    lock
}

fn extension(url: &Url) -> String {
    Path::new(url.path())
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| IMAGE_EXTENSIONS.contains(&e.as_str()))
        .unwrap_or_else(|| "jpg".into())
}

fn public_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => !matches!(
            ip.octets(),
            [0 | 10 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
        ),
        IpAddr::V6(ip) => {
            if let Some(ip) = ip.to_ipv4_mapped() {
                return public_address(ip.into());
            }

            let [first, second, ..] = ip.segments();
            (0x2000..=0x3FFF).contains(&first)
                && !matches!((first, second), (0x2001, 0..=0x1FF | 0xDB8) | (0x2002 | 0x3FFF, _))
        },
    }
}

fn validate_url(url: &Url) -> anyhow::Result<()> {
    ensure!(matches!(url.scheme(), "http" | "https"), "remote images require HTTP or HTTPS");
    match url.host() {
        Some(Host::Domain(_)) => Ok(()),
        Some(Host::Ipv4(ip)) if public_address(ip.into()) => Ok(()),
        Some(Host::Ipv6(ip)) if public_address(ip.into()) => Ok(()),
        _ => bail!("remote images require a public host"),
    }
}

struct PublicDns;

impl Resolve for PublicDns {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let addresses: Vec<_> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|address| public_address(address.ip()))
                .collect();
            if addresses.is_empty() {
                return Err(std::io::Error::other("remote images require a public host").into());
            }
            Ok(Box::new(addresses.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent(concat!("cobia/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .no_proxy()
        .dns_resolver(Arc::new(PublicDns))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if let Err(e) = validate_url(attempt.url()) {
                attempt.error(e.to_string())
            } else if attempt.previous().len() >= 10 {
                attempt.error("too many image redirects")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .expect("image HTTP client")
});

pub(crate) async fn remote(dir: &Path, url: &str) -> anyhow::Result<PathBuf> {
    let url = Url::parse(url)?;
    validate_url(&url)?;
    download(&HTTP, dir, url).await
}

async fn download(http: &reqwest::Client, dir: &Path, url: Url) -> anyhow::Result<PathBuf> {
    let key = hex::encode(&Sha256::digest(url.as_str().as_bytes())[..16]);
    let file = dir.join(format!("verified-{key}.{}", extension(&url)));

    if tokio::fs::try_exists(&file).await? {
        return Ok(file);
    }

    let lock = download_lock(&file);
    let _guard = lock.lock().await;

    if tokio::fs::try_exists(&file).await? {
        return Ok(file);
    }

    let mut res = http.get(url).send().await?.error_for_status()?;
    ensure!(res.status().is_success(), "remote image download did not succeed");
    ensure!(res.content_length().is_none_or(|len| len <= ARTWORK_MAX as u64), "remote image exceeds 8 MB");

    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await? {
        ensure!(bytes.len() + chunk.len() <= ARTWORK_MAX, "remote image exceeds 8 MB");
        bytes.extend_from_slice(&chunk);
    }

    let out = file.clone();
    tokio::task::spawn_blocking(move || write_image(&out, &bytes)).await??;
    Ok(file)
}

fn write_image(file: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    validate_image(bytes).map_err(anyhow::Error::msg)?;
    std::fs::create_dir_all(file.parent().unwrap())?;
    let tmp = file.with_extension(format!("{}.part", uuid::Uuid::new_v4()));
    let result = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, file));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(result?)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::Notify;
    use tokio::task::{JoinHandle, JoinSet};

    use super::*;

    fn image_bytes() -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(1, 1).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    async fn remote_with_test_client(http: &reqwest::Client, dir: &Path, url: &str) -> anyhow::Result<PathBuf> {
        download(http, dir, Url::parse(url)?).await
    }

    struct Server {
        url: String,
        count: Arc<AtomicUsize>,
        task: JoinHandle<()>,
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    async fn server(body: Vec<u8>, chunked: bool, fail_first: bool, gate: Option<Arc<Notify>>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let c = count.clone();
        let body = Arc::new(body);

        let task = tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let c = c.clone();
                let gate = gate.clone();
                let body = body.clone();

                tokio::spawn(async move {
                    let mut buf = [0; 4096];
                    stream.read(&mut buf).await.unwrap();
                    let n = c.fetch_add(1, Ordering::SeqCst);

                    if let Some(gate) = gate {
                        gate.notified().await;
                    } else {
                        tokio::time::sleep(Duration::from_millis(60)).await;
                    }

                    let status = if fail_first && n == 0 { "500 Internal Server Error" } else { "200 OK" };

                    let length = if chunked {
                        "Transfer-Encoding: chunked".into()
                    } else {
                        format!("Content-Length: {}", body.len())
                    };
                    let headers = format!("HTTP/1.1 {status}\r\n{length}\r\nConnection: close\r\n\r\n");
                    if stream.write_all(headers.as_bytes()).await.is_err() {
                        return;
                    }
                    if chunked {
                        for chunk in body.chunks(64 * 1024) {
                            let header = format!("{:x}\r\n", chunk.len());
                            if stream.write_all(header.as_bytes()).await.is_err()
                                || stream.write_all(chunk).await.is_err()
                                || stream.write_all(b"\r\n").await.is_err()
                            {
                                return;
                            }
                        }
                        let _ = stream.write_all(b"0\r\n\r\n").await;
                    } else {
                        let _ = stream.write_all(&body).await;
                    }
                });
            }
        });

        Server { url, count, task }
    }

    fn dir(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cobia-image-cache-{name}-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ))
    }

    #[test]
    fn only_image_extensions_come_from_the_path() {
        let ext = |url| extension(&Url::parse(url).unwrap());
        assert_eq!(ext("https://a.io/x"), "jpg");
        assert_eq!(ext("https://a.io/b.png"), "png");
        assert_eq!(ext("https://a.io/b.WEBP?size=w500"), "webp");
        assert_eq!(ext("https://a.io/b.html"), "jpg");
        assert_eq!(ext("https://a.io/b.svg#c.png"), "jpg");
        assert_eq!(ext("https://a.io/b.d/e"), "jpg");
    }

    #[tokio::test]
    async fn concurrent_requests_share_one_download_and_cache_original_bytes() {
        let body = image_bytes();
        let server = server(body.clone(), false, false, None).await;
        let dir = dir("shared");
        let client = reqwest::Client::new();
        let mut jobs = JoinSet::new();

        for _ in 0..20 {
            let client = client.clone();
            let dir = dir.clone();
            let url = format!("{}/poster.jpg", server.url);
            jobs.spawn(async move { remote_with_test_client(&client, &dir, &url).await.unwrap() });
        }

        let mut files = vec![];

        while let Some(file) = jobs.join_next().await {
            files.push(file.unwrap());
        }

        assert!(files.iter().all(|f| f == &files[0]));
        assert_eq!(server.count.load(Ordering::SeqCst), 1);
        assert_eq!(tokio::fs::read(&files[0]).await.unwrap(), body);
        server.task.abort();
        assert_eq!(
            remote_with_test_client(&client, &dir, &format!("{}/poster.jpg", server.url)).await.unwrap(),
            files[0]
        );
        tokio::fs::remove_dir_all(dir).await.unwrap();
    }

    #[tokio::test]
    async fn failed_download_can_retry_without_poisoning_cache() {
        let body = image_bytes();
        let server = server(body.clone(), false, true, None).await;
        let dir = dir("retry");
        let client = reqwest::Client::new();
        let url = format!("{}/poster.jpg", server.url);
        assert!(remote_with_test_client(&client, &dir, &url).await.is_err());
        let file = remote_with_test_client(&client, &dir, &url).await.unwrap();
        assert_eq!(tokio::fs::read(file).await.unwrap(), body);
        assert_eq!(server.count.load(Ordering::SeqCst), 2);
        tokio::fs::remove_dir_all(dir).await.unwrap();
    }

    #[tokio::test]
    async fn successful_http_response_with_invalid_image_is_not_cached() {
        for body in [b"<html>not an image</html>".to_vec(), b"\x89PNG\r\n\x1a\n".to_vec()] {
            let server = server(body, false, false, None).await;
            let dir = dir("invalid");
            let result =
                remote_with_test_client(&reqwest::Client::new(), &dir, &format!("{}/poster.jpg", server.url)).await;
            let created_cache = dir.exists();
            if created_cache {
                tokio::fs::remove_dir_all(dir).await.unwrap();
            }
            assert!(result.is_err());
            assert!(!created_cache);
        }
    }

    #[tokio::test]
    async fn remote_image_size_limit_applies_with_and_without_content_length() {
        for chunked in [false, true] {
            let server = server(vec![0; ARTWORK_MAX + 1], chunked, false, None).await;
            let dir = dir("oversize");
            let result = remote_with_test_client(&reqwest::Client::new(), &dir, &server.url).await;
            assert_eq!(result.unwrap_err().to_string(), "remote image exceeds 8 MB");
            assert!(!dir.exists());
        }
    }

    #[tokio::test]
    async fn old_unverified_image_cache_entry_is_ignored() {
        let body = image_bytes();
        let server = server(body.clone(), false, false, None).await;
        let dir = dir("unverified");
        let url = format!("{}/poster.png", server.url);
        let key = hex::encode(&Sha256::digest(url.as_bytes())[..16]);
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(dir.join(format!("{key}.png")), b"not an image").await.unwrap();
        let file = remote_with_test_client(&reqwest::Client::new(), &dir, &url).await.unwrap();
        assert_eq!(tokio::fs::read(file).await.unwrap(), body);
        assert_eq!(server.count.load(Ordering::SeqCst), 1);
        tokio::fs::remove_dir_all(dir).await.unwrap();
    }

    #[tokio::test]
    async fn remote_images_require_public_http_destinations() {
        for address in [
            "ftp://example.com/image.png",
            "http://127.0.0.1/image.png",
            "https://10.2.3.4/image.png",
            "http://169.254.1.1/image.png",
            "https://[::1]/image.png",
            "https://[::ffff:10.2.3.4]/image.png",
            "https://[fc00::1]/image.png",
        ] {
            assert!(validate_url(&Url::parse(address).unwrap()).is_err());
        }
        assert!(validate_url(&Url::parse("https://8.8.8.8/image.png").unwrap()).is_ok());
        assert!(PublicDns.resolve("localhost".parse().unwrap()).await.is_err());
    }

    #[test]
    fn failed_image_publish_cleans_temporary_file() {
        let dir = dir("publish");
        let file = dir.join("poster.png");
        std::fs::create_dir_all(&file).unwrap();
        let result = write_image(&file, &image_bytes());
        let num_entries = std::fs::read_dir(&dir).unwrap().count();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(result.is_err());
        assert_eq!(num_entries, 1);
    }

    #[tokio::test]
    async fn different_images_download_in_parallel() {
        let gate = Arc::new(Notify::new());
        let server = server(image_bytes(), false, false, Some(gate.clone())).await;
        let dir = dir("parallel");
        let client = reqwest::Client::new();
        let mut jobs = JoinSet::new();

        for image in ["one", "two"] {
            let dir = dir.clone();
            let client = client.clone();
            let url = format!("{}/{image}.jpg", server.url);
            jobs.spawn(async move { remote_with_test_client(&client, &dir, &url).await.unwrap() });
        }

        tokio::time::timeout(Duration::from_secs(3), async {
            while server.count.load(Ordering::SeqCst) < 2 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();

        gate.notify_waiters();

        while let Some(result) = jobs.join_next().await {
            assert!(result.is_ok());
        }

        tokio::fs::remove_dir_all(dir).await.unwrap();
    }
}
