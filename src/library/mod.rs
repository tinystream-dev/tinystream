// SPDX-License-Identifier: AGPL-3.0-or-later

pub mod books;
mod files;
pub mod music;
pub mod parse;
pub mod scanner;

mod art;

pub use art::{
    ARTWORK_MAX, BACKDROP_NAMES, IMAGE_EXTENSIONS, POSTER_NAMES, image_type, local_art, local_still, local_version,
    served_type, validate_image,
};
pub use scanner::Scanner;
