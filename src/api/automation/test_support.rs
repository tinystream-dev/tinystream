// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::PathBuf;
use std::sync::Arc;

use async_graphql::Request;

use crate::api::schema::{self, AppSchema, Session};
use crate::auth::User;
use crate::auth::permissions::Permissions;
use crate::cli::Cli;
use crate::config::ConfigStore;
use crate::events::Events;
use crate::paths::Paths;
use crate::state::AppState;

pub(crate) struct Fixture {
    pub state: Arc<AppState>,
    schema: AppSchema,
    dir: PathBuf,
}

impl Fixture {
    pub async fn new(config: &str, http: reqwest::Client) -> Self {
        let dir = std::env::temp_dir().join(format!("cobia-req-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = Paths::resolve(&Cli {
            config: Some(dir.join("config.toml")),
            data_dir: Some(dir.clone()),
            secret_key_file: Some(dir.join("secret.key")),
            command: None,
        })
        .unwrap();
        let events = Events::new();
        std::fs::write(
            &paths.config_file,
            format!("[downloads]\nport = 0\ndht = false\nupnp = false\nbind-interface = '127.0.0.1'\n{config}"),
        )
        .unwrap();
        let config = ConfigStore::load(&paths.config_file, events.clone()).unwrap();
        let db = crate::db::open(paths.database()).await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, handle, username, password_hash, is_admin, created_at)
             VALUES (1, 'manager', 'manager', '', 1, 1), (2, 'owner', 'owner', '', 0, 1)",
        )
        .execute(&db)
        .await
        .unwrap();
        let secrets = Arc::new(crate::secrets::Secrets::open(&paths.secret_key, &db).await.unwrap());
        let (scanner, _scan_rx) = crate::library::Scanner::new();
        let media = Arc::new(crate::media::MediaService::new(paths.cache_dir()));
        let automation = Arc::new(crate::automation::Automation::new(&config.current()).unwrap());
        let state = Arc::new(AppState {
            automation,
            paths,
            config,
            db,
            events,
            extensions: Default::default(),
            log: crate::logging::LogHandle::noop(),
            scanner,
            metadata: crate::metadata::MetadataService::new(http.clone()),
            subtitles: Default::default(),
            media,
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
        let schema = schema::build(state.clone());
        Self { state, schema, dir }
    }

    pub async fn execute(&self, user: User, query: impl Into<String>) -> async_graphql::Response {
        let session = Session { user: Some(user), token: None, headers: Default::default(), ip: None, secure: false };
        self.schema.execute(Request::new(query).data(session)).await
    }

    pub async fn close(self) {
        self.state.db.close().await;
        std::fs::remove_dir_all(self.dir).unwrap();
    }
}

pub(crate) fn user(manager: bool) -> User {
    let (id, name) = if manager { (1, "manager") } else { (2, "owner") };
    User {
        id,
        username: name.into(),
        handle: name.into(),
        is_admin: manager,
        avatar: None,
        permissions: Permissions { request: true, manage_requests: manager, ..Default::default() },
    }
}
