// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::Arc;

use sqlx::SqlitePool;

use crate::auth::passkeys::Challenges;
use crate::config::{ConfigStore, SignInStyle};
use crate::events::Events;
use crate::library::Scanner;
use crate::logging::LogHandle;
use crate::media::MediaService;
use crate::metadata::MetadataService;
use crate::paths::Paths;
use crate::together::Together;

pub struct AppState {
    #[cfg(feature = "torrent")]
    pub automation: Arc<crate::automation::Automation>,
    pub paths: Paths,
    pub config: Arc<ConfigStore>,
    pub db: SqlitePool,
    pub events: Events,
    #[cfg_attr(not(feature = "extensions"), allow(dead_code))]
    pub extensions: crate::extensions::Extensions,
    pub log: LogHandle,
    pub scanner: Scanner,
    pub metadata: MetadataService,
    pub subtitles: Arc<crate::subtitles::SubtitlesService>,
    pub media: Arc<MediaService>,
    pub passkeys: Challenges,
    pub throttle: crate::auth::throttle::Throttle,
    pub http: reqwest::Client,
    #[cfg_attr(not(feature = "extensions"), allow(dead_code))]
    pub secrets: Arc<crate::secrets::Secrets>,
    pub together: Arc<Together>,
    pub clips: Arc<crate::clips::Clips>,
    pub music: crate::music::Music,
    pub books: crate::books::Books,
    pub tints: crate::tint::Tints,
    pub tailscale: crate::tailscale::Tailscale,
    pub permission_defaults: std::sync::RwLock<Option<crate::auth::permissions::Permissions>>,
}

impl AppState {
    /// Where people open Cobia: `[network] public-url`, or else where the tailnet reaches it.
    pub fn public_url(&self) -> Option<String> {
        self.config.current().network.public_base().map(str::to_string).or_else(|| self.tailscale.url())
    }

    pub fn sign_in_style(&self) -> SignInStyle {
        self.config.current().sign_in_style(self.tailscale.funnel())
    }

    pub fn link(&self, path: &str) -> Option<String> {
        Some(format!("{}/{}", self.public_url()?, path.trim_start_matches('/')))
    }
}
