// SPDX-License-Identifier: AGPL-3.0-or-later

//! The server events extensions can hook into.

/// Each kind of event, with the fields its batches can be keyed by.
pub const KINDS: [(&str, &[&str]); 6] = [
    ("imported", &["library", "show", "item"]),
    ("scan-started", &["library"]),
    ("scan-finished", &["library"]),
    ("request-created", &["library", "user"]),
    ("request-approved", &["library", "user"]),
    ("request-declined", &["library", "user"]),
];
