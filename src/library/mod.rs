// SPDX-License-Identifier: AGPL-3.0-or-later

pub mod books;
pub mod music;
pub mod parse;
pub mod scanner;

mod art;

pub use art::{
    ARTWORK_MAX, BACKDROP_NAMES, IMAGE_EXTENSIONS, POSTER_NAMES, clear_local_art_cache, image_type, local_art,
    local_art_with_version, local_still, local_still_with_version, local_version, served_type, validate_image,
};
pub use scanner::Scanner;
