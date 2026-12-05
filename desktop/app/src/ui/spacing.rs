// SPDX-License-Identifier: AGPL-3.0-or-later

//! Room between and around things, on the web's 4 px grid: `S` is Tailwind's `gap-2`, `M`
//! `gap-3`, `L` `gap-4` and so on.

pub const XS: f32 = 4.0;
pub const S: f32 = 8.0;
pub const M: f32 = 12.0;
pub const L: f32 = 16.0;
pub const XL: f32 = 20.0;
pub const XXL: f32 = 24.0;

/// How big a round control is, by how much it matters where it is.
pub mod control {
    /// Beside a list item or in a dense header.
    pub const XS: f32 = 28.0;
    pub const S: f32 = 32.0;
    pub const M: f32 = 36.0;
    pub const L: f32 = 40.0;
    /// The one control a screen is about, like Play.
    pub const XL: f32 = 48.0;
}
