// SPDX-License-Identifier: AGPL-3.0-or-later

//! The server events extensions can hook into.

use crate::events::Event;

/// Each kind of event, with the fields its batches can be keyed by.
pub const KINDS: [(&str, &[&str]); 6] = [
    ("imported", &["library", "show", "item"]),
    ("scan-started", &["library"]),
    ("scan-finished", &["library"]),
    ("request-created", &["library", "user"]),
    ("request-approved", &["library", "user"]),
    ("request-declined", &["library", "user"]),
];

/// Whether extensions hear about `event`: the ones they can hook into, and notifications for their
/// channels.
pub fn heard(event: &Event) -> bool {
    matches!(
        event,
        Event::Imported { .. }
            | Event::ScanStarted { .. }
            | Event::ScanFinished { .. }
            | Event::Requested { .. }
            | Event::RequestDecided { .. }
            | Event::Notified { .. }
    )
}
