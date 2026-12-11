// SPDX-License-Identifier: AGPL-3.0-or-later

use std::env;

use native_support::Build;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let b = Build::new("zimg", VERSION, &[]);
    let apple = env::var("CARGO_CFG_TARGET_VENDOR").is_ok_and(|v| v == "apple");

    let mut args = vec![
        "--enable-static".to_string(),
        "--disable-shared".into(),
        "--with-pic".into(),
        format!("CXXFLAGS={}", b.cflags()),
    ];

    // zimg.pc names libstdc++ unless told otherwise, and Apple's runtime is libc++.
    if apple {
        args.push("STL_LIBS=-lc++".into());
    }

    let (url, branch) = ("https://github.com/sekrit-twc/zimg.git", format!("release-{VERSION}"));

    b.once(&args.join(" "), |b| {
        b.git(url, &branch);
        let mut autogen = b.cmd("./autogen.sh");

        if apple {
            autogen.env("LIBTOOLIZE", "glibtoolize");
        }

        b.exec(&mut autogen);
        b.configure(&args.iter().map(String::as_str).collect::<Vec<_>>());
    });

    b.licenses(&format!("{url} ({branch})"), &["COPYING"]);
}
