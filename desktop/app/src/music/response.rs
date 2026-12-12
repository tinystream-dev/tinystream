// SPDX-License-Identifier: AGPL-3.0-or-later

use super::model::{Gains, Ref, Track};
use super::{Card, DiscTitle, Repeat, player};
use crate::api;

// graphql_client generates a distinct copy of a shared fragment for each operation.
macro_rules! tracks {
    ($($query:ident),*) => {$(
        impl From<api::$query::MusicTrack> for Track {
            fn from(t: api::$query::MusicTrack) -> Self {
                Self {
                    id: t.id,
                    title: t.title,
                    artist: t.artist,
                    artists: t.artists.into_iter().map(|a| Ref { id: a.id, name: a.name }).collect(),
                    album: t.album,
                    album_id: t.album_id,
                    disc: t.disc,
                    number: t.number,
                    duration: t.duration,
                    codec: t.codec,
                    suffix: t.suffix,
                    size: t.size.try_into().unwrap_or_default(),
                    file: t.file,
                    flac: t.flac,
                    sample_rate: t.sample_rate.and_then(|n| n.try_into().ok()),
                    cover: t.cover,
                    cover_tint: t.cover_tint,
                    starred: t.starred,
                    rating: t.rating,
                    lossless: t.lossless,
                    bitrate: t.bitrate.and_then(|n| n.try_into().ok()),
                    bit_depth: t.bit_depth.and_then(|n| n.try_into().ok()),
                    channels: t.channels.and_then(|n| n.try_into().ok()),
                    gains: Gains {
                        track_gain: t.gains.track_gain,
                        track_peak: t.gains.track_peak,
                        album_gain: t.gains.album_gain,
                        album_peak: t.gains.album_peak,
                        pending: t.gains.pending,
                    },
                }
            }
        }
    )*};
}
tracks!(music_songs, music_album, music_artist, music_playlist, music_queue, music_track, music_measure, music_room);

macro_rules! albums {
    ($($query:ident),*) => {$(
        impl From<api::$query::AlbumCard> for Card {
            fn from(c: api::$query::AlbumCard) -> Self {
                Self {
                    id: c.id,
                    name: c.name,
                    artist: c.artist,
                    artists: c.artists.into_iter().map(|a| Ref { id: a.id, name: a.name }).collect(),
                    year: c.year,
                    cover: c.cover,
                    track_count: c.track_count,
                    duration: c.duration,
                    compilation: c.compilation,
                    starred: c.starred,
                    ..Self::default()
                }
            }
        }
    )*};
}
albums!(music_albums, music_album, music_more, music_artist);

macro_rules! artists {
    ($($query:ident),*) => {$(
        impl From<api::$query::ArtistCard> for Card {
            fn from(c: api::$query::ArtistCard) -> Self {
                Self {
                    id: c.id,
                    name: c.name,
                    album_count: c.album_count,
                    track_count: c.track_count,
                    cover: c.cover,
                    starred: c.starred,
                    ..Self::default()
                }
            }
        }
    )*};
}
artists!(music_artists, music_artist);

macro_rules! playlists {
    ($($query:ident),*) => {$(
        impl From<api::$query::PlaylistCard> for Card {
            fn from(c: api::$query::PlaylistCard) -> Self {
                Self {
                    id: c.id,
                    name: c.name,
                    comment: c.comment,
                    public: c.public,
                    mine: c.mine,
                    track_count: c.track_count,
                    duration: c.duration,
                    covers: c.covers,
                    owner: Ref { id: c.owner.id, name: c.owner.username },
                    ..Self::default()
                }
            }
        }
    )*};
}
playlists!(music_playlists, music_playlist);

impl From<api::music_album::MusicAlbumAlbum> for Card {
    fn from(a: api::music_album::MusicAlbumAlbum) -> Self {
        Self {
            cover_tint: a.cover_tint,
            release_date: a.release_date,
            original_date: a.original_date,
            genres: a.genres,
            release_types: a.release_types,
            labels: a.labels,
            disc_titles: a.disc_titles.into_iter().map(|d| DiscTitle { disc: d.disc, title: d.title }).collect(),
            tracks: a.tracks.into_iter().map(Track::from).collect(),
            ..a.album_card.into()
        }
    }
}

impl From<api::music_artist::MusicArtistArtist> for Card {
    fn from(a: api::music_artist::MusicArtistArtist) -> Self {
        Self {
            cover_tint: a.cover_tint,
            albums: a
                .albums
                .into_iter()
                .map(|c| Self { release_types: c.release_types, ..c.album_card.into() })
                .collect(),
            appears_on: a.appears_on.into_iter().map(Card::from).collect(),
            tracks: a.tracks.into_iter().map(Track::from).collect(),
            ..a.artist_card.into()
        }
    }
}

impl From<api::music_playlist::MusicPlaylistPlaylist> for Card {
    fn from(p: api::music_playlist::MusicPlaylistPlaylist) -> Self {
        Self { tracks: p.tracks.into_iter().map(Track::from).collect(), ..p.playlist_card.into() }
    }
}

impl From<api::music_queue::MusicQueuePlayQueue> for player::PlayQueue {
    fn from(q: api::music_queue::MusicQueuePlayQueue) -> Self {
        use api::music_queue::Repeat as Mode;
        Self {
            tracks: q.tracks.into_iter().map(Track::from).collect(),
            current: q.current.try_into().unwrap_or_default(),
            position: q.position,
            shuffled: q.shuffled,
            repeat: match q.repeat {
                Mode::ALL => Repeat::All,
                Mode::ONE => Repeat::One,
                Mode::OFF | Mode::Other(_) => Repeat::Off,
            },
        }
    }
}
