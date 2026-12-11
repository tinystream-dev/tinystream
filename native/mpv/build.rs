// SPDX-License-Identifier: AGPL-3.0-or-later

use std::{env, fs};

use native_support::Build;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap();

    let deps: &[&str] = match os.as_str() {
        "linux" => &["ffmpeg", "placebo", "drm", "display-info"],
        "windows" => &["ffmpeg", "placebo", "z"],
        _ => &["ffmpeg", "placebo"],
    };

    let b = Build::new("mpv", VERSION, deps);

    // Only what the app uses: libmpv's render API on OpenGL and the platform's hardware decoding
    // and audio output. No windows of its own, scripting or discs, and no libass: text subtitles
    // are rustyass's.
    let mut options = vec![
        "--default-library=static",
        "--auto-features=disabled",
        "-Dlibmpv=true",
        "-Dcplayer=false",
        "-Dgpl=true",
        "-Dbuild-date=false",
        "-Dlua=disabled",
        "-Dlibass=disabled",
        "-Dgl=enabled",
        "-Dplain-gl=enabled",
        "-Dzlib=enabled",
        "-Dvector=enabled",
    ];

    options.extend(match os.as_str() {
        // EGL, VA-API (with a DRM render node the app passes in, so it works on Wayland, X11 and
        // offscreen alike) and NVDEC, and the PipeWire and ALSA outputs.
        "linux" => &[
            "-Degl=enabled",
            "-Ddrm=enabled",
            "-Dvaapi=enabled",
            "-Dvaapi-drm=enabled",
            "-Dcuda-hwaccel=enabled",
            "-Dcuda-interop=enabled",
            "-Dpipewire=enabled",
            "-Dalsa=enabled",
            "-Diconv=enabled",
        ][..],
        // WGL, NVDEC, and D3D11/DXVA2 decoding, shared with GL through WGL_NV_DX_interop.
        "windows" => &[
            "-Dwin32-threads=enabled",
            "-Dgl-win32=enabled",
            "-Dgl-dxinterop=enabled",
            "-Dd3d-hwaccel=enabled",
            "-Dd3d9-hwaccel=enabled",
            "-Dgl-dxinterop-d3d9=enabled",
            "-Dcuda-hwaccel=enabled",
            "-Dcuda-interop=enabled",
            "-Dwasapi=enabled",
        ][..],
        // CGL, VideoToolbox decoding into IOSurfaces GL can draw, and Core Audio. Cocoa is mpv's own
        // window, which needs its Swift sources; gl-without-cocoa.patch lets CGL go without it.
        "macos" => &[
            "-Dgl-cocoa=enabled",
            "-Dvideotoolbox-gl=enabled",
            "-Dvideotoolbox-pl=disabled",
            "-Dcoreaudio=enabled",
            "-Dcocoa=disabled",
            "-Diconv=enabled",
        ][..],
        other => panic!("libmpv isn't set up for {other}"),
    });

    let mut patches = vec!["patches/no-libass.patch"];
    if os == "macos" {
        patches.push("patches/gl-without-cocoa.patch");
    }
    let url = "https://github.com/mpv-player/mpv.git";
    let tag = format!("v{VERSION}");

    for patch in &patches {
        println!("cargo::rerun-if-changed={patch}");
    }

    let applied: String = patches.iter().map(|patch| fs::read_to_string(patch).unwrap()).collect();

    b.once(&format!("{} {applied}", options.join(" ")), |b| {
        b.git(url, &tag);

        for patch in &patches {
            b.exec(b.cmd("git").args(["apply", "--whitespace=nowarn"]).arg(fs::canonicalize(patch).unwrap()));
        }

        b.meson(&options);
    });

    b.export("include", b.prefix.join("include"));
    b.licenses(&format!("{url} ({tag})"), &["Copyright", "LICENSE.GPL"]);
}
