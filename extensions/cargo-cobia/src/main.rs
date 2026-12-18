// SPDX-License-Identifier: MPL-2.0

//! `cargo cobia`: makes, builds, tries and signs Cobia extensions.

mod build;
mod dev;
mod new;
mod sign;

use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
Make, build, try and sign Cobia extensions.

Usage: cargo cobia <command>

Commands:
  new <path> [--template <t>] [--id <id>] [--sdk <path>]
        Makes an extension that works, from a template: notifier (the default), events,
        section (in people's settings) or timers. --sdk uses the SDK at a path.
  build [--debug]
        Builds the extension in this directory into one .wasm, with its manifest.
  key [--force]
        Makes the key `sign` signs with, and shows its public half.
  sign [<file.wasm>] [--key <file>]
        Adds a signature to a .wasm, the one `build` made by default.
  login <server> <username>
        Signs in to a Cobia server for `dev`. The password is read from
        COBIA_PASSWORD, or asked for without echoing it.
  dev [--server <url>] [--token <token>] [--release]
        Builds the extension, installs it unsigned on the server, shows its log, and
        builds and installs it again whenever its files change. Builds use the
        debug profile unless --release is given.
";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // `cargo cobia …` runs `cargo-cobia Cobia …`.
    if args.first().is_some_and(|a| a == "cobia") {
        args.remove(0);
    }

    let result = match args.first().map(String::as_str) {
        Some("new") => new::run(&args[1..]),
        Some("build") => build::run(&args[1..]),
        Some("key") => sign::key(&args[1..]),
        Some("sign") => sign::run(&args[1..]),
        Some("login") => dev::login(&args[1..]),
        Some("dev") => dev::run(&args[1..]),
        None | Some("help" | "--help" | "-h") => {
            print!("{HELP}");
            Ok(())
        },
        Some(other) => Err(format!("there's no command called {other}; see `cargo cobia help`")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        },
    }
}

/// Options given as `--name value`, or `--name` alone for switches, which have an empty value.
pub(crate) type Given = Vec<(String, String)>;

/// Splits arguments into positional ones and `--flag value` options. `switches` are flags without
/// a value.
pub(crate) fn parse(args: &[String], options: &[&str], switches: &[&str]) -> Result<(Vec<String>, Given), String> {
    let mut positional = Vec::new();
    let mut given = Vec::new();
    let mut args = args.iter();

    while let Some(arg) = args.next() {
        match arg.strip_prefix("--") {
            Some(name) if switches.contains(&name) => given.push((name.to_string(), String::new())),
            Some(name) if options.contains(&name) => {
                let value = args.next().ok_or_else(|| format!("--{name} needs a value"))?;
                given.push((name.to_string(), value.clone()));
            },
            Some(name) => return Err(format!("there's no option --{name}")),
            None => positional.push(arg.clone()),
        }
    }

    Ok((positional, given))
}

pub(crate) fn option<'a>(given: &'a [(String, String)], name: &str) -> Option<&'a str> {
    given.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

/// Where `cargo cobia` keeps its key and sign-ins.
pub(crate) fn config_dir() -> Result<PathBuf, String> {
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME").ok_or("HOME isn't set")?).join(".config"),
    };
    Ok(base.join("cobia"))
}

/// Writes a file only its owner can read.
pub(crate) fn write_private(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    file.write_all(bytes).map_err(|e| format!("can't write {}: {e}", path.display()))
}
