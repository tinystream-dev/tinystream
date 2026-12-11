// SPDX-License-Identifier: AGPL-3.0-or-later

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let pkgconfig = env::var_os("DEP_MPV_PKGCONFIG").expect("no metadata from mpv-src");
    // The prefixes native/ built into, from their `lib/pkgconfig`.
    let prefixes: Vec<_> =
        env::split_paths(&pkgconfig).filter_map(|dir| dir.parent()?.parent().map(|prefix| prefix.to_owned())).collect();

    // Only native/mpv's own build is on this path, made for the target, so cross-compiling is fine.
    unsafe {
        env::set_var("PKG_CONFIG_PATH", &pkgconfig);
        env::set_var("PKG_CONFIG_ALLOW_CROSS", "1");
    }

    let library = pkg_config::Config::new()
        .statik(true)
        .cargo_metadata(false)
        .probe("mpv")
        .unwrap_or_else(|e| panic!("can't link libmpv: {e}"));

    let windows = env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");

    for path in &library.link_paths {
        println!("cargo::rustc-link-search=native={}", path.display());
    }

    for path in &library.framework_paths {
        println!("cargo::rustc-link-search=framework={}", path.display());
    }

    for lib in &library.libs {
        // Windows has no libstdc++ of its own, so the app carries it.
        if windows && lib == "stdc++" {
            println!("cargo::rustc-link-lib=static:-bundle,+verbatim=libstdc++.a");
            continue;
        }

        let ours = library.link_paths.iter().any(|dir| {
            prefixes.iter().any(|prefix| dir.starts_with(prefix)) && dir.join(format!("lib{lib}.a")).exists()
        });
        println!("cargo::rustc-link-lib={}{lib}", if ours { "static=" } else { "" });
    }

    for framework in &library.frameworks {
        println!("cargo::rustc-link-lib=framework={framework}");
    }

    // FFmpeg's VideoToolbox code calls `@available`, which needs clang's runtime; rustc links with
    // -nodefaultlibs, and std's copy of it doesn't survive LTO.
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "macos") {
        let output = Command::new("cc").arg("-print-resource-dir").output().expect("can't run cc");
        let resources = PathBuf::from(String::from_utf8(output.stdout).unwrap().trim());
        println!("cargo::rustc-link-search=native={}", resources.join("lib/darwin").display());
        println!("cargo::rustc-link-lib=static:-bundle=clang_rt.osx");
    }

    for arg in library.ld_args.iter().flatten() {
        println!("cargo::rustc-link-arg={arg}");
    }
}
