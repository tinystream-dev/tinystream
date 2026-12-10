// SPDX-License-Identifier: AGPL-3.0-or-later

use native_support::Build;

fn main() {
    let version = env!("CARGO_PKG_VERSION").strip_suffix(".0").unwrap_or(env!("CARGO_PKG_VERSION"));

    let apple = std::env::var("CARGO_CFG_TARGET_VENDOR").is_ok_and(|v| v == "apple");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|v| v == "windows");
    let nvenc = std::env::var_os("CARGO_FEATURE_NVENC").is_some() && !apple;
    let nvdec = std::env::var_os("CARGO_FEATURE_NVDEC").is_some() && !apple;

    let mut deps = vec!["nasm", "dav1d", "x264", "zimg", "opus", "mp3lame"];

    if !apple && !windows {
        deps.push("va");
    }

    if windows {
        deps.push("z");
    }

    if nvdec {
        deps.push("ffnvcodec");
    }

    let b = Build::variant("ffmpeg", version, if nvenc { Some("nvenc") } else { nvdec.then_some("nvdec") }, &deps);

    let lame = std::env::var("DEP_MP3LAME_PREFIX").expect("no metadata from lame-src");
    let mut includes = format!("-I{lame}/include");
    let mut libs = format!("-L{lame}/lib");

    if let Ok(zlib) = std::env::var("DEP_Z_PREFIX") {
        includes.push_str(&format!(" -I{zlib}/include"));
        libs.push_str(&format!(" -L{zlib}/lib"));
    }

    // Windows' is static, which ffmpeg-sys links itself: pkg-config would ask for the DLL.
    let cxx = if apple {
        "-lc++ "
    } else if windows {
        ""
    } else {
        "-lstdc++ "
    };

    let mut args = vec![
        "--pkg-config-flags=--static".to_string(),
        format!("--extra-cflags={} {includes}", b.cflags()),
        format!("--extra-ldflags={libs}"),
        "--enable-static".into(),
        "--disable-shared".into(),
        "--enable-pic".into(),
        format!("--extra-libs={cxx}-lm"),
        "--enable-gpl".into(),
        "--enable-libx264".into(),
        "--enable-libdav1d".into(),
        "--disable-libdrm".into(),
        // Only for bzip2-compressed Matroska tracks, which nothing writes, and Debian's libbz2.so.1.0
        // is libbz2.so.1 on Fedora, so binaries built on Ubuntu wouldn't start there.
        "--disable-bzlib".into(),
        "--enable-libzimg".into(),
        "--enable-libopus".into(),
        "--enable-libmp3lame".into(),
        "--disable-programs".into(),
        "--disable-doc".into(),
        "--disable-network".into(),
        "--disable-indevs".into(),
        "--disable-outdevs".into(),
        "--disable-debug".into(),
        "--enable-optimizations".into(),
        "--enable-runtime-cpudetect".into(),
    ];

    if apple {
        // Homebrew's X11 would otherwise be found and linked, which no Mac has.
        args.extend(["--enable-videotoolbox".into(), "--disable-xlib".into(), "--disable-libxcb".into()]);
    } else if !windows {
        args.push("--enable-vaapi".into());
    }

    if let Some(triple) = &b.cross {
        let arch = triple.split('-').next().unwrap();

        args.extend([
            "--enable-cross-compile".into(),
            "--target-os=mingw32".into(),
            format!("--arch={arch}"),
            format!("--cross-prefix={triple}-"),
            "--pkg-config=pkg-config".into(),
        ]);
    }

    if nvdec {
        args.extend(["--enable-ffnvcodec".into(), "--enable-nvdec".into(), "--enable-cuvid".into()]);
    }

    if nvenc {
        args.extend([
            "--enable-nvenc".into(),
            "--enable-cuda-llvm".into(),
            "--disable-cuda-nvcc".into(),
            "--disable-libnpp".into(),
        ]);
    }

    let url = format!("https://ffmpeg.org/releases/ffmpeg-{version}.tar.gz");

    b.once(&args.join(" "), |b| {
        b.fetch(&url, &[]);
        b.configure_as_is(&args.iter().map(String::as_str).collect::<Vec<_>>());
    });

    b.licenses(&url, &["LICENSE.md", "COPYING.GPLv2", "COPYING.LGPLv2.1"]);
}
