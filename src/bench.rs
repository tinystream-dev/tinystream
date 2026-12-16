// SPDX-License-Identifier: AGPL-3.0-or-later

//! Self-contained, reproducible performance benchmarks for Cobia's server hot paths.
//!
//! Run with:
//! ```sh
//! cargo test bench:: -- --ignored --nocapture --test-threads=1
//! ```
//!
//! Everything here seeds its own temporary SQLite database, synthetic media directories,
//! and synthetic FFmpeg frames — nothing depends on any user config or local library.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, HeaderValue, header};

use crate::api::schema::{self, AppSchema, Session};
use crate::auth::{self, User};
use crate::cli::Cli;
use crate::config::ConfigStore;
use crate::db::{self, now};
use crate::events::Events;
use crate::library::{self, POSTER_NAMES, local_art_cached, local_still_cached};
use crate::media;
use crate::paths::Paths;
use crate::state::AppState;

struct BenchEnv {
    root: PathBuf,
    state: Arc<AppState>,
    schema: AppSchema,
    user: User,
    token: String,
    title_dirs: Vec<PathBuf>,
    episode_paths: Vec<PathBuf>,
    custom_item_id: i64,
}

impl Drop for BenchEnv {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

async fn setup_env(title_count: usize, episodes_per_title: usize) -> BenchEnv {
    let id = uuid::Uuid::new_v4();
    let root = std::env::temp_dir().join(format!("cobia-bench-{id}"));
    let data_dir = root.join("data");
    let lib_dir = root.join("Anime");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&lib_dir).unwrap();

    let config_file = root.join("config.toml");
    let config_toml = format!(
        "[network]\nhost = \"127.0.0.1\"\nport = 0\n\n[[library]]\nname = \"Anime\"\npath = {:?}\n",
        lib_dir.to_string_lossy()
    );
    std::fs::write(&config_file, config_toml).unwrap();

    let paths = Paths::resolve(&Cli {
        config: Some(config_file.clone()),
        data_dir: Some(data_dir.clone()),
        secret_key_file: Some(data_dir.join("secret.key")),
        command: None,
    })
    .unwrap();

    let events = Events::new();
    let config = ConfigStore::load(&paths.config_file, events.clone()).unwrap();
    let db = db::open(paths.database()).await.unwrap();
    let secrets = Arc::new(crate::secrets::Secrets::open(&paths.secret_key, &db).await.unwrap());
    let http = reqwest::Client::new();
    let (scanner, _rx) = library::Scanner::new();
    let media_svc = Arc::new(media::MediaService::new(paths.cache_dir()));
    #[cfg(feature = "torrent")]
    let automation = Arc::new(crate::automation::Automation::new(&config.current()).unwrap());

    let state = Arc::new(AppState {
        #[cfg(feature = "torrent")]
        automation,
        paths,
        config,
        db,
        events,
        extensions: Default::default(),
        log: crate::logging::noop(),
        scanner,
        metadata: crate::metadata::MetadataService::new(http.clone()),
        subtitles: Default::default(),
        media: media_svc,
        passkeys: Default::default(),
        throttle: Default::default(),
        http,
        secrets,
        together: Default::default(),
        clips: Default::default(),
        music: Default::default(),
        books: Default::default(),
        tints: Default::default(),
        tailscale: Default::default(),
        permission_defaults: Default::default(),
    });

    let ts = now();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, handle, password_hash, is_admin, created_at) VALUES ('bench', 'bench', 'x', 1, ?) RETURNING id",
    )
    .bind(ts)
    .fetch_one(&state.db)
    .await
    .unwrap();

    let token = auth::create_session(&state, user_id).await.unwrap();
    let user = auth::load_user(&state, user_id).await.unwrap().unwrap();

    let mut title_dirs = Vec::with_capacity(title_count);
    let mut episode_paths = Vec::with_capacity(title_count * episodes_per_title);
    let mut custom_item_id = 0i64;

    let mut tx = state.db.begin().await.unwrap();
    for i in 0..title_count {
        let dir = lib_dir.join(format!("Show {i:04}"));
        std::fs::create_dir_all(&dir).unwrap();
        let dir_str = dir.to_string_lossy().to_string();
        let title = format!("Synthetic Anime Show {i:04}");
        let sort = format!("synthetic anime show {i:04}");

        let item_id: i64 = sqlx::query_scalar(
            "INSERT INTO items (library, kind, path, folder_title, title, sort_title, year, overview, genres, rating, poster, backdrop, match_state, provider, provider_id, added_at, updated_at, artwork_version)
             VALUES ('Anime', 'show', ?, ?, ?, ?, ?, 'A synthetic show overview for benchmarking.', '[\"Action\",\"Drama\"]', 8.5, ?, ?, 'matched', 'anilist', ?, ?, ?, 1)
             RETURNING id",
        )
        .bind(&dir_str)
        .bind(&title)
        .bind(&title)
        .bind(&sort)
        .bind(2000 + (i % 26) as i64)
        .bind(format!("https://example.invalid/poster/{i}.jpg"))
        .bind(format!("https://example.invalid/backdrop/{i}.jpg"))
        .bind(format!("{}", 10000 + i))
        .bind(ts)
        .bind(ts)
        .fetch_one(&mut *tx)
        .await
        .unwrap();

        if i == 0 {
            custom_item_id = item_id;
            let png = synthetic_png(256, 256);
            sqlx::query("UPDATE items SET poster_override = ?, artwork_version = 2 WHERE id = ?")
                .bind(&png)
                .bind(item_id)
                .execute(&mut *tx)
                .await
                .unwrap();
        }

        title_dirs.push(dir.clone());

        for ep in 1..=episodes_per_title {
            let ep_path = dir.join(format!("Show {i:04} - S01E{ep:02}.mkv"));
            let ep_str = ep_path.to_string_lossy().to_string();
            sqlx::query(
                "INSERT INTO media (item_id, path, season, episode, title, duration, size, mtime, added_at, artwork_version)
                 VALUES (?, ?, 1, ?, ?, 1440.0, 500000000, ?, ?, 1)",
            )
            .bind(item_id)
            .bind(&ep_str)
            .bind(ep as i64)
            .bind(format!("Episode {ep}"))
            .bind(ts)
            .bind(ts - (i as i64 * 60))
            .execute(&mut *tx)
            .await
            .unwrap();

            if i < 30 && ep <= 6 {
                let finished = ep < 6;
                sqlx::query(
                    "INSERT INTO progress (user_id, media_path, position, duration, finished, updated_at)
                     VALUES (?, ?, ?, 1440.0, ?, ?)",
                )
                .bind(user_id)
                .bind(&ep_str)
                .bind(if finished { 1440.0 } else { 720.0 })
                .bind(finished)
                .bind(ts - (i as i64 * 100))
                .execute(&mut *tx)
                .await
                .unwrap();
            }

            if ep == 1 {
                episode_paths.push(ep_path);
            }
        }
    }
    tx.commit().await.unwrap();

    let schema = schema::build(state.clone());

    BenchEnv { root, state, schema, user, token, title_dirs, episode_paths, custom_item_id }
}

fn synthetic_png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x & 255) as u8, (y & 255) as u8, 128]));
    let mut buf = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buf);
    img.write_to(&mut cursor, image::ImageFormat::Png).unwrap();
    buf
}

fn gql_req(query: &str, user: &User, token: &str) -> async_graphql::Request {
    async_graphql::Request::new(query).data(Session {
        user: Some(user.clone()),
        token: Some(token.to_string()),
        headers: HeaderMap::new(),
        ip: None,
        secure: false,
    })
}

fn fmt_ms(d: Duration) -> String {
    format!("{:.2}ms", d.as_secs_f64() * 1000.0)
}

#[tokio::test]
#[ignore]
async fn server_hot_paths() {
    let env = setup_env(500, 12).await;
    println!("\n=== Cobia Server Hot-Path Benchmarks (500 titles, 6,000 episodes) ===");

    // 1. Library::titles GraphQL query (with details + stats + art URLs)
    let lib_query = r#"
        query {
            library(name: "Anime") {
                titles {
                    id name year poster backdrop
                    overview genres rating
                    videoCount watchedCount progress freshCount
                }
            }
        }
    "#;
    let res = env.schema.execute(gql_req(lib_query, &env.user, &env.token)).await;
    assert!(res.errors.is_empty(), "library query errors: {:?}", res.errors);
    let mut times = Vec::new();
    for _ in 0..5 {
        let t0 = Instant::now();
        let res = env.schema.execute(gql_req(lib_query, &env.user, &env.token)).await;
        assert!(res.errors.is_empty());
        times.push(t0.elapsed());
    }
    times.sort();
    println!("1. GraphQL library.titles (500 titles, details+stats+art): median {}", fmt_ms(times[times.len() / 2]));

    // 2. Home continueWatching + recentlyAdded GraphQL query
    let home_query = r#"
        query {
            home {
                continueWatching {
                    position upNext newEpisode
                    video { id name still title { id name poster } }
                }
                recentlyAdded {
                    library
                    titles { id name poster backdrop videoCount watchedCount }
                }
            }
        }
    "#;
    let res = env.schema.execute(gql_req(home_query, &env.user, &env.token)).await;
    assert!(res.errors.is_empty(), "home query errors: {:?}", res.errors);
    let mut times = Vec::new();
    for _ in 0..10 {
        let t0 = Instant::now();
        let res = env.schema.execute(gql_req(home_query, &env.user, &env.token)).await;
        assert!(res.errors.is_empty());
        times.push(t0.elapsed());
    }
    times.sort();
    println!("2. GraphQL home (continueWatching + recentlyAdded):        median {}", fmt_ms(times[times.len() / 2]));

    // 3. Auth burst (200 concurrent user_from_token calls)
    let t0 = Instant::now();
    let futs = (0..200).map(|_| auth::user_from_token(&env.state, &env.token));
    let results = futures::future::join_all(futs).await;
    for r in results {
        assert!(r.unwrap().is_some());
    }
    let auth_elapsed = t0.elapsed();
    println!(
        "3. Auth burst (200 concurrent user_from_token):            {} ({:.2}ms/req avg)",
        fmt_ms(auth_elapsed),
        auth_elapsed.as_secs_f64() * 1000.0 / 200.0
    );

    // 4. Local art stat() storm (500 title dirs + 500 episode stills)
    let t0 = Instant::now();
    let mut found = 0usize;
    for dir in &env.title_dirs {
        if local_art_cached(dir, POSTER_NAMES).is_some() {
            found += 1;
        }
    }
    for ep in &env.episode_paths {
        if local_still_cached(ep).is_some() {
            found += 1;
        }
    }
    let art_elapsed = t0.elapsed();
    println!("4. local_art + local_still (500 titles + 500 eps, {found} hits): {}", fmt_ms(art_elapsed));

    // 5. Image 304 Not Modified path (custom poster override, 100 requests)
    let first = crate::api::images::item(
        axum::extract::State(env.state.clone()),
        env.user.clone(),
        axum::extract::Path((env.custom_item_id, "poster".to_string())),
        axum::extract::Query(Default::default()),
        HeaderMap::new(),
    )
    .await
    .unwrap();
    let etag = first.headers().get(header::ETAG).unwrap().clone();
    let mut inm = HeaderMap::new();
    inm.insert(header::IF_NONE_MATCH, HeaderValue::from_bytes(etag.as_bytes()).unwrap());
    let t0 = Instant::now();
    for _ in 0..100 {
        let resp = crate::api::images::item(
            axum::extract::State(env.state.clone()),
            env.user.clone(),
            axum::extract::Path((env.custom_item_id, "poster".to_string())),
            axum::extract::Query(Default::default()),
            inm.clone(),
        )
        .await
        .unwrap();
        assert_eq!(resp.status(), axum::http::StatusCode::NOT_MODIFIED);
    }
    let img_elapsed = t0.elapsed();
    println!("5. Custom poster 304 Not Modified (100 requests):          {}", fmt_ms(img_elapsed));

    // 6. Bitmap subtitle PNG encoding (200 synthetic 640x120 PAL8 rects)
    let w = 640i32;
    let h = 120i32;
    let mut pixels = vec![0u8; (w * h) as usize];
    for y in 0..h as usize {
        for x in 0..w as usize {
            pixels[y * w as usize + x] = if (x / 8 + y / 8) % 2 == 0 { ((x + y) % 16) as u8 } else { 0 };
        }
    }
    let mut palette = [0u32; 256];
    for (i, c) in palette.iter_mut().enumerate() {
        *c = if i == 0 { 0x00000000 } else { 0xFF000000 | ((i as u32 * 17) << 16) | ((i as u32 * 9) << 8) | 0xFF };
    }
    let mut rect: ffmpeg_sys::AVSubtitleRect = unsafe { std::mem::zeroed() };
    rect.w = w;
    rect.h = h;
    rect.nb_colors = 256;
    rect.data[0] = pixels.as_mut_ptr();
    rect.data[1] = palette.as_mut_ptr() as *mut u8;
    rect.linesize[0] = w;

    let t0 = Instant::now();
    let mut total_bytes = 0usize;
    for _ in 0..200 {
        let out = crate::media::bitmaps::png(&rect).unwrap();
        total_bytes += out.len();
    }
    let png_elapsed = t0.elapsed();
    println!(
        "6. Bitmap subtitle PNG encode (200 rects 640x120 PAL8):    {} ({:.1} KB total)",
        fmt_ms(png_elapsed),
        total_bytes as f64 / 1024.0
    );

    // 7. Tint lookup with uncached remote URL (should NOT stall 300ms per item when fixed)
    let uncached_source = crate::tint::Source::File(Path::new("/nonexistent/bench-tint.jpg").to_path_buf());
    let t0 = Instant::now();
    let _ = env.state.tints.get(&env.state, uncached_source).await;
    println!("7. Uncached tint lookup (missing/slow source):             {}", fmt_ms(t0.elapsed()));
}
