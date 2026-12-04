// SPDX-License-Identifier: AGPL-3.0-or-later

//! What downloads, imports, episodes, requests and matches can be in, named as the database keeps
//! them, so rows read straight into them and GraphQL shows them as they are.

use async_graphql::Enum;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum DownloadState {
    Downloading,
    Seeding,
    Paused,
    Done,
    Failed,
    Removed,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum ImportState {
    Partial,
    Pending,
    Done,
    Failed,
    Skipped,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum EpisodeState {
    Idle,
    Wanted,
    Grabbed,
    Missing,
    Done,
    Skipped,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum RequestState {
    Pending,
    Approved,
    Declined,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum MatchState {
    Pending,
    Matched,
    Unmatched,
    Manual,
}
