// SPDX-License-Identifier: AGPL-3.0-or-later

use std::env;

fn main() {
    // Only native/mpv's own build is on this path, made for the target, so cross-compiling is fine.
    unsafe {
        env::set_var("PKG_CONFIG_PATH", env::var_os("DEP_MPV_PKGCONFIG").expect("no metadata from mpv-src"));
        env::set_var("PKG_CONFIG_ALLOW_CROSS", "1");
    }

    pkg_config::Config::new()
        .statik(true)
        .cargo_metadata(true)
        .probe("mpv")
        .unwrap_or_else(|e| panic!("can't link libmpv: {e}"));
}
