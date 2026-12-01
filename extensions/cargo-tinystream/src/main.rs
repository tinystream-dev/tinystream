// SPDX-License-Identifier: MPL-2.0

//! `cargo tinystream`: makes, builds, tries and signs tinystream extensions.

mod build;
mod new;

use std::process::ExitCode;

const HELP: &str = "\
Make, build, try and sign tinystream extensions.

Usage: cargo tinystream <command>

Commands:
  new <path> [--template <t>] [--id <id>] [--sdk <path>]
        Makes an extension that works, from a template: notifier (the default), events,
        section (in people's settings) or timers. --sdk uses the SDK at a path.
  build [--debug]
        Builds the extension in this directory into one .wasm, with its manifest.
";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // `cargo tinystream …` runs `cargo-tinystream tinystream …`.
    if args.first().is_some_and(|a| a == "tinystream") {
        args.remove(0);
    }

    let result = match args.first().map(String::as_str) {
        Some("new") => new::run(&args[1..]),
        Some("build") => build::run(&args[1..]),
        None | Some("help" | "--help" | "-h") => {
            print!("{HELP}");
            Ok(())
        },
        Some(other) => Err(format!("there's no command called {other}; see `cargo tinystream help`")),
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
