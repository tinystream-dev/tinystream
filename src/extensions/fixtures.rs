// SPDX-License-Identifier: AGPL-3.0-or-later

//! The extensions in `extensions/fixtures`, which `extensions/fixtures/build.sh` builds. Tests that
//! run one skip without it, except on CI, which builds them first.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use crate::sync::Locked;

/// The fixtures read so far, by name.
type Read = HashMap<&'static str, Option<&'static [u8]>>;

/// The fixture called `name`, or `None` when it isn't built.
pub fn fixture(name: &'static str) -> Option<&'static [u8]> {
    static READ: LazyLock<Mutex<Read>> = LazyLock::new(Default::default);

    let on_ci = std::env::var_os("CI").is_some();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("extensions/fixtures").join(format!("{name}.wasm"));
    let found = *READ.locked().entry(name).or_insert_with(|| {
        let bytes = std::fs::read(&path).ok().map(|b| &*b.leak());
        if bytes.is_none() && !on_ci {
            // Past the test harness's capture, so it shows; once for each fixture.
            let _ = writeln!(
                std::io::stderr(),
                "skipping the tests that run {}; build it with extensions/fixtures/build.sh",
                path.display()
            );
        }
        bytes
    });

    assert!(
        found.is_some() || !on_ci,
        "{} isn't built; CI builds it with extensions/fixtures/build.sh",
        path.display()
    );
    found
}
