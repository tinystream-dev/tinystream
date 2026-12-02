// SPDX-License-Identifier: MPL-2.0

use std::rc::Rc;

use crate::{Result, Settings};

/// An extension. Every extension implements it, marked with [`#[export]`](crate::export), and
/// plugs into tinystream's registries by implementing their traits for the same type.
///
/// tinystream calls [`start`](Extension::start) with the saved settings when the extension starts,
/// and again, on a fresh instance, whenever they change: rather than updating its state, an
/// extension starts over. An error stops it until its settings change, and shows on its page.
#[allow(async_fn_in_trait)]
pub trait Extension: Sized + 'static + crate::__private::Exported {
    /// The settings page admins fill in, from [`#[derive(Settings)]`](derive@crate::Settings), or
    /// `()` for none.
    type Settings: Settings;

    async fn start(settings: Self::Settings) -> Result<Self>;

    /// The running extension, once [`start`](Extension::start) gave it.
    ///
    /// It's for code that isn't handed the extension, like the functions that give a setting's
    /// options with `#[setting(options = …)]`: the settings form is also asked for while the
    /// extension isn't running, so the settings can be fixed, and then this is `None`.
    fn running() -> Option<Rc<Self>> {
        crate::sys::running::<Self>()
    }
}
