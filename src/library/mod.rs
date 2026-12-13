// SPDX-License-Identifier: AGPL-3.0-or-later

pub mod books;
pub mod music;
pub mod parse;
pub mod scanner;

mod art;

pub use art::{
    ARTWORK_MAX, BACKDROP_NAMES, IMAGE_EXTENSIONS, POSTER_NAMES, image_type, local_art, local_still, local_version,
    served_type, validate_image,
};
pub use scanner::Scanner;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, async_graphql::Enum, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum TitleKind {
    Show,
    Movie,
}

impl TitleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TitleKind::Show => "show",
            TitleKind::Movie => "movie",
        }
    }

    /// A kind from the database, where anything that isn't a movie is a show.
    pub fn parse(s: &str) -> Self {
        if s == "movie" { TitleKind::Movie } else { TitleKind::Show }
    }
}
