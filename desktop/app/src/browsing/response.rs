// SPDX-License-Identifier: AGPL-3.0-or-later

//! Project the distinct types generated for each operation into the shared browsing cache.

use super::model::*;
use crate::api;

macro_rules! project {
    ($($source:ty),+ => $target:ident, |$s:ident| $body:expr) => {
        $(impl From<$source> for $target {
            fn from($s: $source) -> Self {
                $body
            }
        })+
    };
}

macro_rules! labels {
    ($name:ident $values:tt in $($module:ident),+) => {
        $(labels!(@one $name $module $values);)+
    };
    (@one $name:ident $module:ident { $($variant:ident),+ }) => {
        impl From<api::$module::$name> for String {
            fn from(value: api::$module::$name) -> Self {
                use api::$module::$name;
                match value {
                    $($name::$variant => stringify!($variant).into(),)+
                    $name::Other(value) => value,
                }
            }
        }
    };
}

impl From<api::browse_home::TitleKind> for TitleKind {
    fn from(value: api::browse_home::TitleKind) -> Self {
        use api::browse_home::TitleKind as Wire;
        match value {
            Wire::SHOW => Self::Show,
            Wire::MOVIE => Self::Movie,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_library::TitleKind> for TitleKind {
    fn from(value: api::browse_library::TitleKind) -> Self {
        use api::browse_library::TitleKind as Wire;
        match value {
            Wire::SHOW => Self::Show,
            Wire::MOVIE => Self::Movie,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_recents::TitleKind> for TitleKind {
    fn from(value: api::browse_recents::TitleKind) -> Self {
        use api::browse_recents::TitleKind as Wire;
        match value {
            Wire::SHOW => Self::Show,
            Wire::MOVIE => Self::Movie,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_search::TitleKind> for TitleKind {
    fn from(value: api::browse_search::TitleKind) -> Self {
        use api::browse_search::TitleKind as Wire;
        match value {
            Wire::SHOW => Self::Show,
            Wire::MOVIE => Self::Movie,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_similar::TitleKind> for TitleKind {
    fn from(value: api::browse_similar::TitleKind) -> Self {
        use api::browse_similar::TitleKind as Wire;
        match value {
            Wire::SHOW => Self::Show,
            Wire::MOVIE => Self::Movie,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_title::TitleKind> for TitleKind {
    fn from(value: api::browse_title::TitleKind) -> Self {
        use api::browse_title::TitleKind as Wire;
        match value {
            Wire::SHOW => Self::Show,
            Wire::MOVIE => Self::Movie,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
labels!(Monitor { NONE, FUTURE, MISSING } in browse_calendar, browse_coming_up, browse_discover, browse_for_you, browse_options, browse_similar, browse_title_schedule, browse_title_series);
impl From<api::browse_calendar::EpisodeState> for EpisodeState {
    fn from(value: api::browse_calendar::EpisodeState) -> Self {
        use api::browse_calendar::EpisodeState as Wire;
        match value {
            Wire::IDLE => Self::Idle,
            Wire::WANTED => Self::Wanted,
            Wire::GRABBED => Self::Grabbed,
            Wire::MISSING => Self::Missing,
            Wire::DONE => Self::Done,
            Wire::SKIPPED => Self::Skipped,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_coming_up::EpisodeState> for EpisodeState {
    fn from(value: api::browse_coming_up::EpisodeState) -> Self {
        use api::browse_coming_up::EpisodeState as Wire;
        match value {
            Wire::IDLE => Self::Idle,
            Wire::WANTED => Self::Wanted,
            Wire::GRABBED => Self::Grabbed,
            Wire::MISSING => Self::Missing,
            Wire::DONE => Self::Done,
            Wire::SKIPPED => Self::Skipped,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_title_schedule::EpisodeState> for EpisodeState {
    fn from(value: api::browse_title_schedule::EpisodeState) -> Self {
        use api::browse_title_schedule::EpisodeState as Wire;
        match value {
            Wire::IDLE => Self::Idle,
            Wire::WANTED => Self::Wanted,
            Wire::GRABBED => Self::Grabbed,
            Wire::MISSING => Self::Missing,
            Wire::DONE => Self::Done,
            Wire::SKIPPED => Self::Skipped,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_title_series::EpisodeState> for EpisodeState {
    fn from(value: api::browse_title_series::EpisodeState) -> Self {
        use api::browse_title_series::EpisodeState as Wire;
        match value {
            Wire::IDLE => Self::Idle,
            Wire::WANTED => Self::Wanted,
            Wire::GRABBED => Self::Grabbed,
            Wire::MISSING => Self::Missing,
            Wire::DONE => Self::Done,
            Wire::SKIPPED => Self::Skipped,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_wanted::EpisodeState> for EpisodeState {
    fn from(value: api::browse_wanted::EpisodeState) -> Self {
        use api::browse_wanted::EpisodeState as Wire;
        match value {
            Wire::IDLE => Self::Idle,
            Wire::WANTED => Self::Wanted,
            Wire::GRABBED => Self::Grabbed,
            Wire::MISSING => Self::Missing,
            Wire::DONE => Self::Done,
            Wire::SKIPPED => Self::Skipped,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
labels!(TorrentStage { CHECKING, METADATA, DOWNLOADING, SEEDING } in browse_calendar, browse_coming_up, browse_downloads);
impl From<api::browse_discover::MediaCategory> for MediaCategory {
    fn from(value: api::browse_discover::MediaCategory) -> Self {
        use api::browse_discover::MediaCategory as Wire;
        match value {
            Wire::EPISODES => Self::Episodes,
            Wire::SPECIALS => Self::Specials,
            Wire::MOVIES => Self::Movies,
            Wire::OTHER => Self::Other,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_for_you::MediaCategory> for MediaCategory {
    fn from(value: api::browse_for_you::MediaCategory) -> Self {
        use api::browse_for_you::MediaCategory as Wire;
        match value {
            Wire::EPISODES => Self::Episodes,
            Wire::SPECIALS => Self::Specials,
            Wire::MOVIES => Self::Movies,
            Wire::OTHER => Self::Other,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
impl From<api::browse_similar::MediaCategory> for MediaCategory {
    fn from(value: api::browse_similar::MediaCategory) -> Self {
        use api::browse_similar::MediaCategory as Wire;
        match value {
            Wire::EPISODES => Self::Episodes,
            Wire::SPECIALS => Self::Specials,
            Wire::MOVIES => Self::Movies,
            Wire::OTHER => Self::Other,
            Wire::Other(_) => Self::Unknown,
        }
    }
}
labels!(Provider { ANILIST, TMDB } in browse_discover, browse_for_you, browse_match_candidates, browse_options, browse_similar, browse_title);
labels!(RequestState { PENDING, APPROVED, DECLINED } in browse_discover, browse_for_you, browse_requests, browse_similar);
labels!(MatchState { PENDING, MATCHED, UNMATCHED, MANUAL } in browse_title);
labels!(DownloadState { DOWNLOADING, SEEDING, PAUSED, DONE, FAILED, REMOVED } in browse_downloads);
labels!(ImportState { PARTIAL, PENDING, DONE, FAILED, SKIPPED } in browse_downloads);
labels!(MediaCategory { EPISODES, SPECIALS, MOVIES, OTHER } in browse_downloads);
labels!(Numbering { AUTO, SEASONAL, ABSOLUTE } in browse_title_series);
labels!(NotificationKind { AIRED, READY, INVITE, REQUEST, REQUEST_APPROVED, REQUEST_DECLINED, CLIP, CLIP_READY, OTHER } in browse_inbox);
impl From<api::browse_shell::LibraryKind> for LibraryKind {
    fn from(value: api::browse_shell::LibraryKind) -> Self {
        use api::browse_shell::LibraryKind as Wire;
        match value {
            Wire::VIDEO => Self::Video,
            Wire::MUSIC => Self::Music,
            Wire::BOOKS => Self::Books,
            Wire::Other(_) => Self::Unknown,
        }
    }
}

impl From<api::browse_home::BrowseHomeHomeContinueWatchingVideoTitle> for Card {
    fn from(s: api::browse_home::BrowseHomeHomeContinueWatchingVideoTitle) -> Self {
        Card {
            id: s.id,
            name: s.name,
            poster: s.poster,
            backdrop: s.backdrop,
            poster_tint: s.poster_tint,
            backdrop_tint: s.backdrop_tint,
            ..Default::default()
        }
    }
}

impl From<api::browse_home::BrowseHomeHomeContinueWatchingVideo> for Video {
    fn from(s: api::browse_home::BrowseHomeHomeContinueWatchingVideo) -> Self {
        Video {
            id: s.id,
            label: s.label,
            name: s.name,
            duration: s.duration,
            still: Some(s.still),
            title: s.title.into(),
            ..Default::default()
        }
    }
}

impl From<api::browse_home::BrowseHomeHomeContinueWatching> for Continue {
    fn from(s: api::browse_home::BrowseHomeHomeContinueWatching) -> Self {
        Continue { position: s.position, up_next: s.up_next, new_episode: s.new_episode, video: s.video.into() }
    }
}

project!(
    api::browse_home::Card,
    api::browse_library::Card,
    api::browse_title::Card,
    api::browse_similar::Card,
    api::browse_search::Card,
    api::browse_recents::Card => Card,
    |s| Card { id: s.id, name: s.name, library: s.library, year: s.year, poster: s.poster, backdrop: s.backdrop, watched_count: s.watched_count, video_count: s.video_count, progress: s.progress, fresh_count: s.fresh_count, kind: s.kind.into(), ..Default::default() }
);

impl From<api::browse_home::BrowseHomeHomeRecentlyAdded> for Shelf {
    fn from(s: api::browse_home::BrowseHomeHomeRecentlyAdded) -> Self {
        Shelf { library: s.library, titles: s.titles.into_iter().map(Into::into).collect() }
    }
}

impl From<api::browse_home::BrowseHomeHomePopularHere> for Popular {
    fn from(s: api::browse_home::BrowseHomeHomePopularHere) -> Self {
        Popular { people: s.people, title: s.title.into() }
    }
}

impl From<api::browse_home::BrowseHomeHome> for Home {
    fn from(s: api::browse_home::BrowseHomeHome) -> Self {
        Home {
            continue_watching: s.continue_watching.into_iter().map(Into::into).collect(),
            recently_added: s.recently_added.into_iter().map(Into::into).collect(),
            popular_here: s.popular_here.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<api::browse_home::ResponseData> for Document {
    fn from(s: api::browse_home::ResponseData) -> Self {
        Document { home: Some(s.home.into()), ..Default::default() }
    }
}

project!(
    api::browse_coming_up::CalendarEntryFieldsTitle,
    api::browse_coming_up::CalendarEntryFieldsVideo,
    api::browse_calendar::CalendarEntryFieldsTitle,
    api::browse_calendar::CalendarEntryFieldsVideo,
    api::browse_requests::BrowseRequestsRequestsTitle,
    api::browse_downloads::DownloadFieldsTitle,
    api::browse_title_series::SeriesEpisodeFieldsVideo,
    api::browse_title_schedule::SeriesEpisodeFieldsVideo => Id,
    |s| Id { id: s.id }
);

project!(
    api::browse_coming_up::CalendarEntryFieldsDownload,
    api::browse_calendar::CalendarEntryFieldsDownload => Live,
    |s| Live { progress: s.progress, download_rate: s.download_rate, eta: s.eta, stage: s.stage.into(), ..Default::default() }
);

project!(
    api::browse_coming_up::CalendarEntryFields,
    api::browse_calendar::CalendarEntryFields => CalendarEntry,
    |s| CalendarEntry { series_id: s.series_id, library: s.library, show: s.show, poster: s.poster, backdrop: s.backdrop, backdrop_tint: s.backdrop_tint, season: s.season, episode: s.episode, name: s.name, air_at: s.air_at, title: s.title.map(Into::into), monitor: s.monitor.into(), state: s.state.into(), video: s.video.map(Into::into), download: s.download.map(Into::into) }
);

project!(
    api::browse_coming_up::ResponseData,
    api::browse_calendar::ResponseData => Document,
    |s| Document { calendar: s.calendar.into_iter().map(Into::into).collect(), ..Default::default() }
);

project!(
    api::browse_music_home::AlbumCard,
    api::browse_search::BrowseSearchMusicSearchAlbums => Album,
    |s| Album { id: s.id, name: s.name, artist: s.artist, cover: s.cover }
);

impl From<api::browse_music_home::BrowseMusicHomeMusicHome> for MusicHome {
    fn from(s: api::browse_music_home::BrowseMusicHomeMusicHome) -> Self {
        MusicHome {
            recently_played: s.recently_played.into_iter().map(Into::into).collect(),
            recently_added: s.recently_added.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<api::browse_music_home::ResponseData> for Document {
    fn from(s: api::browse_music_home::ResponseData) -> Self {
        Document { music_home: Some(s.music_home.into()), ..Default::default() }
    }
}

project!(
    api::browse_discover::DiscoverResultFields,
    api::browse_for_you::DiscoverResultFields,
    api::browse_similar::DiscoverResultFields => Discover,
    |s| Discover { id: s.id, name: s.name, romaji: s.romaji, year: s.year, poster: s.poster, overview: s.overview, library: s.library, title_id: s.title_id, series_id: s.series_id, because: s.because, category: s.category.into(), provider: s.provider.into(), monitor: s.monitor.map(Into::into), request_state: s.request_state.map(Into::into) }
);

impl From<api::browse_discover::BrowseDiscoverDiscover> for Discovery {
    fn from(s: api::browse_discover::BrowseDiscoverDiscover) -> Self {
        Discovery { library: Some(s.library), results: s.results.into_iter().map(Into::into).collect() }
    }
}

impl From<api::browse_discover::ResponseData> for Document {
    fn from(s: api::browse_discover::ResponseData) -> Self {
        Document { discover: Some(s.discover.into()), ..Default::default() }
    }
}

impl From<api::browse_for_you::BrowseForYouForYouShelves> for DiscoverShelf {
    fn from(s: api::browse_for_you::BrowseForYouForYouShelves) -> Self {
        DiscoverShelf { key: s.key, name: s.name, results: s.results.into_iter().map(Into::into).collect() }
    }
}

impl From<api::browse_for_you::BrowseForYouForYou> for Recommendations {
    fn from(s: api::browse_for_you::BrowseForYouForYou) -> Self {
        Recommendations { shelves: s.shelves.into_iter().map(Into::into).collect() }
    }
}

impl From<api::browse_for_you::ResponseData> for Document {
    fn from(s: api::browse_for_you::ResponseData) -> Self {
        Document { for_you: Some(s.for_you.into()), ..Default::default() }
    }
}

impl From<api::browse_library::BrowseLibraryLibrary> for LibraryTitles {
    fn from(s: api::browse_library::BrowseLibraryLibrary) -> Self {
        LibraryTitles { titles: s.titles.into_iter().map(Into::into).collect() }
    }
}

impl From<api::browse_library::ResponseData> for Document {
    fn from(s: api::browse_library::ResponseData) -> Self {
        Document { library: s.library.map(Into::into), ..Default::default() }
    }
}

impl From<api::browse_title::VideoRow> for Video {
    fn from(s: api::browse_title::VideoRow) -> Self {
        Video {
            id: s.id,
            label: s.label,
            name: s.name,
            overview: s.overview,
            custom_still: s.custom_still,
            duration: s.duration,
            position: s.position,
            season: s.season,
            episode: s.episode,
            air_date: s.air_date,
            still: Some(s.still),
            finished: s.finished.unwrap_or_default(),
            ..Default::default()
        }
    }
}

impl From<api::browse_title::TitleDetailSeasons> for Season {
    fn from(s: api::browse_title::TitleDetailSeasons) -> Self {
        Season {
            number: s.number,
            name: s.name,
            title: s.title,
            episodes: s.episodes.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<api::browse_title::TitleDetailNextUp> for Next {
    fn from(s: api::browse_title::TitleDetailNextUp) -> Self {
        Next { resuming: s.resuming, video: s.video.into() }
    }
}

impl From<api::browse_title::TitleDetail> for Title {
    fn from(s: api::browse_title::TitleDetail) -> Self {
        Title {
            overview: s.overview,
            genres: s.genres,
            rating: s.rating,
            custom_poster: s.custom_poster,
            custom_backdrop: s.custom_backdrop,
            card: Card { poster_tint: s.poster_tint, backdrop_tint: s.backdrop_tint, ..s.card.into() },
            match_state: s.match_state.into(),
            library_provider: s.library_provider.map(Into::into),
            seasons: s.seasons.into_iter().map(Into::into).collect(),
            movie: s.movie.map(Into::into),
            next_up: s.next_up.map(Into::into),
            ..Default::default()
        }
    }
}

project!(
    api::browse_title::ResponseData,
    api::browse_similar::ResponseData,
    api::browse_match_candidates::ResponseData,
    api::browse_title_series::ResponseData,
    api::browse_title_schedule::ResponseData => Document,
    |s| Document { title: s.title.map(Into::into), ..Default::default() }
);

impl From<api::browse_similar::BrowseSimilarTitleSimilar> for Similar {
    fn from(s: api::browse_similar::BrowseSimilarTitleSimilar) -> Self {
        Similar {
            recommendations: s.recommendations.into_iter().map(Into::into).collect(),
            also_watched: s.also_watched.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<api::browse_similar::BrowseSimilarTitle> for Title {
    fn from(s: api::browse_similar::BrowseSimilarTitle) -> Self {
        Title { similar: Some(s.similar.into()), ..Default::default() }
    }
}

impl From<api::browse_match_candidates::BrowseMatchCandidatesTitleMatchCandidatesResults> for Discover {
    fn from(s: api::browse_match_candidates::BrowseMatchCandidatesTitleMatchCandidatesResults) -> Self {
        Discover {
            id: s.id,
            name: s.name,
            year: s.year,
            poster: s.poster,
            overview: s.overview,
            provider: s.provider.into(),
            ..Default::default()
        }
    }
}

impl From<api::browse_match_candidates::BrowseMatchCandidatesTitleMatchCandidates> for Candidates {
    fn from(s: api::browse_match_candidates::BrowseMatchCandidatesTitleMatchCandidates) -> Self {
        Candidates { results: s.results.into_iter().map(Into::into).collect() }
    }
}

impl From<api::browse_match_candidates::BrowseMatchCandidatesTitle> for Title {
    fn from(s: api::browse_match_candidates::BrowseMatchCandidatesTitle) -> Self {
        Title { match_candidates: Some(s.match_candidates.into()), ..Default::default() }
    }
}

project!(
    api::browse_requests::Person,
    api::browse_inbox::Person => Person,
    |s| Person { id: s.id, username: s.username, avatar: s.avatar }
);

impl From<api::browse_requests::BrowseRequestsRequests> for Request {
    fn from(s: api::browse_requests::BrowseRequestsRequests) -> Self {
        Request {
            id: s.id,
            name: s.name,
            year: s.year,
            poster: s.poster,
            library: s.library,
            note: s.note,
            created_at: s.created_at,
            have: s.have,
            aired: s.aired,
            user: s.user.map(Into::into),
            state: s.state.into(),
            title: s.title.map(Into::into),
        }
    }
}

impl From<api::browse_requests::ResponseData> for Document {
    fn from(s: api::browse_requests::ResponseData) -> Self {
        Document { requests: s.requests.into_iter().map(Into::into).collect(), ..Default::default() }
    }
}

impl From<api::browse_wanted::BrowseWantedWantedTitle> for TitleArt {
    fn from(s: api::browse_wanted::BrowseWantedWantedTitle) -> Self {
        TitleArt { id: s.id, poster: s.poster, backdrop: s.backdrop }
    }
}

impl From<api::browse_wanted::BrowseWantedWanted> for Wanted {
    fn from(s: api::browse_wanted::BrowseWantedWanted) -> Self {
        Wanted {
            series_id: s.series_id,
            show: s.show,
            season: s.season,
            episode: s.episode,
            name: s.name,
            air_at: s.air_at,
            aired: s.aired,
            attempts: s.attempts,
            searched_at: s.searched_at,
            next_search: s.next_search,
            title: s.title.map(Into::into),
            state: s.state.into(),
        }
    }
}

impl From<api::browse_wanted::ResponseData> for Document {
    fn from(s: api::browse_wanted::ResponseData) -> Self {
        Document { wanted: s.wanted.into_iter().map(Into::into).collect(), ..Default::default() }
    }
}

impl From<api::browse_downloads::DownloadFieldsLive> for Live {
    fn from(s: api::browse_downloads::DownloadFieldsLive) -> Self {
        Live {
            paused: s.paused,
            progress: s.progress,
            download_rate: s.download_rate,
            upload_rate: s.upload_rate,
            done: s.done,
            uploaded: s.uploaded,
            ratio: s.ratio,
            peers: s.peers,
            seeds: s.seeds,
            eta: s.eta,
            stage: s.stage.into(),
        }
    }
}

project!(
    api::browse_downloads::DownloadFieldsEpisodes,
    api::browse_releases::ReleaseCandidateFieldsEpisodes => EpisodeNumber,
    |s| EpisodeNumber { season: s.season, episode: s.episode }
);

impl From<api::browse_downloads::DownloadFieldsSeedGoal> for SeedGoal {
    fn from(s: api::browse_downloads::DownloadFieldsSeedGoal) -> Self {
        SeedGoal { ratio: s.ratio }
    }
}

impl From<api::browse_downloads::DownloadFields> for Download {
    fn from(s: api::browse_downloads::DownloadFields) -> Self {
        Download {
            id: s.id,
            name: s.name,
            series_id: s.series_id,
            series_name: s.series_name,
            poster: s.poster,
            source: s.source,
            size: s.size,
            import_error: s.import_error,
            error: s.error,
            finished_at: s.finished_at,
            title: s.title.map(Into::into),
            state: s.state.into(),
            import_state: s.import_state.into(),
            live: s.live.map(Into::into),
            save_path: Some(s.save_path),
            episodes: s.episodes.into_iter().map(Into::into).collect(),
            category: s.category.into(),
            seed_goal: s.seed_goal.into(),
        }
    }
}

impl From<api::browse_downloads::ResponseData> for Document {
    fn from(s: api::browse_downloads::ResponseData) -> Self {
        Document { downloads: s.downloads.into_iter().map(Into::into).collect(), ..Default::default() }
    }
}

impl From<api::browse_engine::EngineFields> for Engine {
    fn from(s: api::browse_engine::EngineFields) -> Self {
        Engine {
            version: s.version,
            download_path: s.download_path,
            download_rate: s.download_rate,
            upload_rate: s.upload_rate,
            active: s.active,
            kill_switch: s.kill_switch,
            listen_error: s.listen_error,
            slow_hours: s.slow_hours,
        }
    }
}

impl From<api::browse_engine::ResponseData> for Document {
    fn from(s: api::browse_engine::ResponseData) -> Self {
        Document { download_engine: Some(s.download_engine.into()), ..Default::default() }
    }
}

impl From<api::browse_aired_episodes::ResponseData> for Document {
    fn from(s: api::browse_aired_episodes::ResponseData) -> Self {
        Document { aired_episodes: Some(s.aired_episodes), ..Default::default() }
    }
}

impl From<api::browse_title_series::SeriesFieldsStyle> for NamingStyle {
    fn from(s: api::browse_title_series::SeriesFieldsStyle) -> Self {
        NamingStyle { file: s.file, samples: s.samples, agreement: s.agreement }
    }
}

project!(
    api::browse_title_series::SeriesEpisodeFields,
    api::browse_title_schedule::SeriesEpisodeFields => SeriesEpisode,
    |s| SeriesEpisode { season: s.season, episode: s.episode, name: s.name, air_at: s.air_at, aired: s.aired, state: s.state.into(), video: s.video.map(Into::into) }
);

impl From<api::browse_title_series::SeedingFields> for Seeding {
    fn from(s: api::browse_title_series::SeedingFields) -> Self {
        Seeding { ratio: s.ratio, time: s.time, idle: s.idle }
    }
}

impl From<api::browse_title_series::SeriesFieldsCounts> for Counts {
    fn from(s: api::browse_title_series::SeriesFieldsCounts) -> Self {
        Counts {
            have: s.have,
            wanted: s.wanted,
            missing: s.missing,
            grabbed: s.grabbed,
            total: s.total,
            upcoming: s.upcoming,
            skipped: s.skipped,
        }
    }
}

impl From<api::browse_title_series::SeriesFields> for Series {
    fn from(s: api::browse_title_series::SeriesFields) -> Self {
        Series {
            id: s.id,
            status: s.status,
            name: s.name,
            library: s.library,
            managed: s.managed,
            profile: s.profile,
            effective_profile: s.effective_profile,
            sources: s.sources,
            groups: s.groups,
            aliases: s.aliases,
            naming: s.naming,
            monitor: s.monitor.into(),
            numbering: s.numbering.into(),
            style: s.style.into(),
            next: s.next.map(Into::into),
            seeding: s.seeding.map(Into::into),
            counts: s.counts.into(),
            episodes: s.episodes.into_iter().map(Into::into).collect(),
            ..Default::default()
        }
    }
}

project!(
    api::browse_title_series::BrowseTitleSeriesTitle,
    api::browse_title_schedule::BrowseTitleScheduleTitle => Title,
    |s| Title { series: s.series.map(Into::into), ..Default::default() }
);

impl From<api::browse_title_schedule::BrowseTitleScheduleTitleSeries> for Series {
    fn from(s: api::browse_title_schedule::BrowseTitleScheduleTitleSeries) -> Self {
        Series {
            id: s.id,
            status: s.status,
            monitor: s.monitor.into(),
            next: s.next.map(Into::into),
            ..Default::default()
        }
    }
}

impl From<api::browse_naming_preview::BrowseNamingPreviewSeriesNamingPreview> for NamingPreview {
    fn from(s: api::browse_naming_preview::BrowseNamingPreviewSeriesNamingPreview) -> Self {
        NamingPreview { samples: s.samples, error: s.error }
    }
}

impl From<api::browse_naming_preview::BrowseNamingPreviewSeries> for Series {
    fn from(s: api::browse_naming_preview::BrowseNamingPreviewSeries) -> Self {
        Series { naming_preview: Some(s.naming_preview.into()), ..Default::default() }
    }
}

project!(
    api::browse_naming_preview::ResponseData,
    api::browse_releases::ResponseData => Document,
    |s| Document { series: s.series.map(Into::into), ..Default::default() }
);

impl From<api::browse_releases::ReleaseCandidateFieldsRelease> for Release {
    fn from(s: api::browse_releases::ReleaseCandidateFieldsRelease) -> Self {
        Release {
            title: s.title,
            source: s.source,
            link: s.link,
            info_hash: s.info_hash,
            size: s.size,
            seeders: s.seeders,
            leechers: s.leechers,
            published: s.published,
            page: s.page,
        }
    }
}

impl From<api::browse_releases::ReleaseCandidateFieldsVerdict> for Verdict {
    fn from(s: api::browse_releases::ReleaseCandidateFieldsVerdict) -> Self {
        Verdict { accepted: s.accepted, rejections: s.rejections, warnings: s.warnings, nonstandard: s.nonstandard }
    }
}

impl From<api::browse_releases::ReleaseCandidateFieldsAttributes> for Attributes {
    fn from(s: api::browse_releases::ReleaseCandidateFieldsAttributes) -> Self {
        Attributes {
            group: s.group,
            resolution: s.resolution,
            codec: s.codec,
            source: s.source,
            dual_audio: s.dual_audio,
            version: s.version,
        }
    }
}

impl From<api::browse_releases::ReleaseCandidateFields> for ReleaseCandidate {
    fn from(s: api::browse_releases::ReleaseCandidateFields) -> Self {
        ReleaseCandidate {
            batch: s.batch,
            release: s.release.into(),
            verdict: s.verdict.into(),
            episodes: s.episodes.into_iter().map(Into::into).collect(),
            attributes: s.attributes.into(),
        }
    }
}

impl From<api::browse_releases::BrowseReleasesSeries> for Series {
    fn from(s: api::browse_releases::BrowseReleasesSeries) -> Self {
        Series { releases: s.releases.into_iter().map(Into::into).collect(), ..Default::default() }
    }
}

impl From<api::browse_inbox::NotificationFields> for Notice {
    fn from(s: api::browse_inbox::NotificationFields) -> Self {
        Notice {
            id: s.id,
            priority: s.priority,
            title: s.title,
            body: s.body,
            image: s.image,
            link: s.link,
            created_at: s.created_at,
            expires_at: s.expires_at,
            read_at: s.read_at,
            kind: s.kind.into(),
            actor: s.actor.map(Into::into),
        }
    }
}

impl From<api::browse_inbox::InboxFields> for Inbox {
    fn from(s: api::browse_inbox::InboxFields) -> Self {
        Inbox { unread: s.unread, items: s.items.into_iter().map(Into::into).collect() }
    }
}

impl From<api::browse_inbox::ResponseData> for Document {
    fn from(s: api::browse_inbox::ResponseData) -> Self {
        Document { notifications: Some(s.notifications.into()), ..Default::default() }
    }
}

impl From<api::browse_search::BrowseSearchSearchVideosTitle> for Card {
    fn from(s: api::browse_search::BrowseSearchSearchVideosTitle) -> Self {
        Card { name: s.name, ..Default::default() }
    }
}

impl From<api::browse_search::BrowseSearchSearchVideos> for Video {
    fn from(s: api::browse_search::BrowseSearchSearchVideos) -> Self {
        Video { id: s.id, label: s.label, name: s.name, title: s.title.into(), ..Default::default() }
    }
}

impl From<api::browse_search::BrowseSearchSearch> for Search {
    fn from(s: api::browse_search::BrowseSearchSearch) -> Self {
        Search {
            titles: s.titles.into_iter().map(Into::into).collect(),
            videos: s.videos.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<api::browse_search::BrowseSearchMusicSearchArtists> for Album {
    fn from(s: api::browse_search::BrowseSearchMusicSearchArtists) -> Self {
        Album { id: s.id, name: s.name, cover: s.cover, ..Default::default() }
    }
}

impl From<api::browse_search::MusicTrack> for Track {
    fn from(s: api::browse_search::MusicTrack) -> Self {
        Track { album_id: s.album_id, cover: s.cover, id: s.id, title: s.title, artist: s.artist }
    }
}

impl From<api::browse_search::BrowseSearchMusicSearch> for MusicSearch {
    fn from(s: api::browse_search::BrowseSearchMusicSearch) -> Self {
        MusicSearch {
            artists: s.artists.into_iter().map(Into::into).collect(),
            albums: s.albums.into_iter().map(Into::into).collect(),
            tracks: s.tracks.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<api::browse_search::ResponseData> for Document {
    fn from(s: api::browse_search::ResponseData) -> Self {
        Document { search: Some(s.search.into()), music_search: Some(s.music_search.into()), ..Default::default() }
    }
}

impl From<api::browse_shell::PermissionsFields> for Permissions {
    fn from(s: api::browse_shell::PermissionsFields) -> Self {
        Permissions {
            request: s.request,
            manage_shows: s.manage_shows,
            manage_requests: s.manage_requests,
            downloads: s.downloads,
            edit_metadata: s.edit_metadata,
            watch_together: s.watch_together,
            clip: s.clip,
            offline_downloads: s.offline_downloads,
            invite: s.invite,
            manage_extensions: s.manage_extensions,
        }
    }
}

impl From<api::browse_shell::Viewer> for Viewer {
    fn from(s: api::browse_shell::Viewer) -> Self {
        Viewer { is_admin: s.is_admin, id: s.person.id, username: s.person.username, permissions: s.permissions.into() }
    }
}

impl From<api::browse_shell::BrowseShellLibraries> for Library {
    fn from(s: api::browse_shell::BrowseShellLibraries) -> Self {
        Library {
            name: s.name,
            show_count: s.show_count,
            movie_count: s.movie_count,
            album_count: s.album_count,
            track_count: s.track_count,
            book_count: s.book_count,
            kind: s.kind.into(),
            ..Default::default()
        }
    }
}

impl From<api::browse_shell::BrowseShellServer> for Features {
    fn from(s: api::browse_shell::BrowseShellServer) -> Self {
        Features { downloads: s.downloads, clips: s.clips, public_url: s.public_url }
    }
}

impl From<api::browse_shell::ResponseData> for Document {
    fn from(s: api::browse_shell::ResponseData) -> Self {
        Document {
            viewer: s.viewer.map(Into::into),
            libraries: s.libraries.into_iter().map(Into::into).collect(),
            server: Some(s.server.into()),
            ..Default::default()
        }
    }
}

project!(
    api::browse_books::BookCardReading,
    api::browse_book_home::BookCardReading => Reading,
    |s| Reading { updated_at: s.updated_at, progress: s.progress, finished: s.finished, position: s.position as f64 }
);

project!(
    api::browse_books::BookCard,
    api::browse_book_home::BookCard => Book,
    |s| Book { id: s.id, library: s.library, title: s.title, authors: s.authors, series: s.series, series_index: s.series_index, year: s.year, cover: s.cover, added_at: s.added_at, reading: s.reading.map(Into::into) }
);

impl From<api::browse_books::ResponseData> for Document {
    fn from(s: api::browse_books::ResponseData) -> Self {
        Document { books: s.books.into_iter().map(Into::into).collect(), ..Default::default() }
    }
}

project!(
    api::browse_options::BrowseOptionsSettingsSources,
    api::browse_options::BrowseOptionsSettingsProfiles => Named,
    |s| Named { name: s.name }
);

impl From<api::browse_options::BrowseOptionsSettingsLibraries> for Library {
    fn from(s: api::browse_options::BrowseOptionsSettingsLibraries) -> Self {
        Library {
            name: s.name,
            managed: s.managed,
            profile: s.profile,
            metadata_provider: s.metadata_provider.map(Into::into),
            ..Default::default()
        }
    }
}

impl From<api::browse_options::BrowseOptionsSettingsAutomation> for Automation {
    fn from(s: api::browse_options::BrowseOptionsSettingsAutomation) -> Self {
        Automation { default_monitor: s.default_monitor.into() }
    }
}

impl From<api::browse_options::BrowseOptionsSettings> for Options {
    fn from(s: api::browse_options::BrowseOptionsSettings) -> Self {
        Options {
            sources: s.sources.into_iter().map(Into::into).collect(),
            libraries: s.libraries.into_iter().map(Into::into).collect(),
            profiles: s.profiles.into_iter().map(Into::into).collect(),
            automation: s.automation.into(),
        }
    }
}

impl From<api::browse_options::ResponseData> for Document {
    fn from(s: api::browse_options::ResponseData) -> Self {
        Document { settings: Some(s.settings.into()), ..Default::default() }
    }
}

impl From<api::browse_book_home::BrowseBookHomeNewBooks> for BookShelf {
    fn from(s: api::browse_book_home::BrowseBookHomeNewBooks) -> Self {
        BookShelf { library: s.library, books: s.books.into_iter().map(Into::into).collect() }
    }
}

impl From<api::browse_book_home::ResponseData> for Document {
    fn from(s: api::browse_book_home::ResponseData) -> Self {
        Document {
            reading_now: s.reading_now.into_iter().map(Into::into).collect(),
            new_books: s.new_books.into_iter().map(Into::into).collect(),
            ..Default::default()
        }
    }
}

impl From<api::browse_recents::ResponseData> for Document {
    fn from(s: api::browse_recents::ResponseData) -> Self {
        Document { titles: s.titles.into_iter().map(Into::into).collect(), ..Default::default() }
    }
}
