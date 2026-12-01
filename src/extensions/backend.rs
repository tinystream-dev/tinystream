// SPDX-License-Identifier: AGPL-3.0-or-later

//! What extensions reach in the running server.

use super::runtime::Backend;
use crate::state::AppState;

/// Holds the server weakly: the server holds the runtime, which holds this.
pub struct Server(pub std::sync::Weak<AppState>);

impl Backend for Server {
    fn public_url(&self) -> Option<String> {
        self.0.upgrade()?.public_url()
    }
}
