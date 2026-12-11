// SPDX-License-Identifier: AGPL-3.0-or-later

use std::fs;

use native_support::Build;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const SOURCES: [&str; 15] = [
    "adler32.c",
    "compress.c",
    "crc32.c",
    "deflate.c",
    "gzclose.c",
    "gzlib.c",
    "gzread.c",
    "gzwrite.c",
    "infback.c",
    "inffast.c",
    "inflate.c",
    "inftrees.c",
    "trees.c",
    "uncompr.c",
    "zutil.c",
];

fn main() {
    let b = Build::new("zlib", VERSION, &[]);
    let url = format!("https://github.com/madler/zlib/releases/download/v{VERSION}/zlib-{VERSION}.tar.gz");
    let (include, lib) = (b.prefix.join("include"), b.prefix.join("lib"));

    b.once("", |b| {
        b.fetch(&url, &[]);
        fs::create_dir_all(&include).unwrap();

        for header in ["zlib.h", "zconf.h"] {
            fs::copy(b.src.join(header), include.join(header)).unwrap();
        }

        cc::Build::new()
            .files(SOURCES.map(|f| b.src.join(f)))
            .include(&b.src)
            .opt_level(2)
            .debug(false)
            .warnings(false)
            .cargo_metadata(false)
            .out_dir(&lib)
            .compile("z");
    });

    // For meson builds (like mpv's), which look zlib up with pkg-config.
    let pkgconfig = lib.join("pkgconfig");
    fs::create_dir_all(&pkgconfig).unwrap();
    fs::write(
        pkgconfig.join("zlib.pc"),
        format!(
            "Name: zlib\nDescription: zlib compression library\nVersion: {VERSION}\nLibs: -L{} -lz\nCflags: -I{}\n",
            lib.display(),
            include.display()
        ),
    )
    .unwrap();

    b.licenses(&url, &["LICENSE"]);

    println!("cargo::rustc-link-search=native={}", lib.display());
    println!("cargo::rustc-link-lib=static=z");
}
