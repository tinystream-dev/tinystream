// SPDX-License-Identifier: MPL-2.0

//! Making an extension that works, from the SDK's examples.

use std::path::Path;

struct Template {
    name: &'static str,
    description: &'static str,
    capabilities: &'static str,
    source: &'static str,
}

const TEMPLATES: [Template; 4] = [
    Template {
        name: "notifier",
        description: "Sends people's notifications to their ntfy topics",
        capabilities: "http = [\"setting:server\"]\n",
        source: include_str!("../templates/ntfy/src/lib.rs"),
    },
    Template {
        name: "events",
        description: "Posts what was added and requested to a chat webhook",
        capabilities: "http = [\"setting:webhook\"]\n",
        source: include_str!("../templates/announcer/src/lib.rs"),
    },
    Template {
        name: "section",
        description: "Lets people choose what bots call them",
        capabilities: "store = true\n",
        source: include_str!("../templates/nickname/src/lib.rs"),
    },
    Template {
        name: "timers",
        description: "Checks that a site is up, and says when it goes down",
        capabilities: "http = [\"setting:url\", \"setting:alert\"]\nstore = true\n",
        source: include_str!("../templates/uptime/src/lib.rs"),
    },
];

pub fn run(args: &[String]) -> Result<(), String> {
    let (positional, given) = crate::parse(args, &["template", "id", "sdk"], &[])?;
    let [path] = positional.as_slice() else {
        return Err("`new` takes the directory to make, like `new my-extension`".into());
    };
    let path = Path::new(path);

    let name = path.file_name().and_then(|n| n.to_str()).ok_or("give the directory a name")?;
    let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return Err(format!("{name:?} can't be a package's name: use letters, digits, - and _"));
    }

    let template_name = crate::option(&given, "template").unwrap_or("notifier");
    let template = TEMPLATES.iter().find(|t| t.name == template_name).ok_or_else(|| {
        let names: Vec<&str> = TEMPLATES.iter().map(|t| t.name).collect();
        format!("there's no template called {template_name}; there are {}", names.join(", "))
    })?;

    let id = match crate::option(&given, "id") {
        Some(id) => id.to_string(),
        None => format!("dev.example.{}", name.to_lowercase().replace('_', "-")),
    };
    let dependency = match crate::option(&given, "sdk") {
        Some(sdk) => {
            let sdk = std::fs::canonicalize(sdk).map_err(|e| format!("can't find the SDK at {sdk}: {e}"))?;
            format!("{{ path = {:?} }}", sdk.display().to_string())
        },
        None => format!("{:?}", env!("CARGO_PKG_VERSION").rsplit_once('.').map_or("0.1", |(minor, _)| minor)),
    };

    if path.exists() && path.read_dir().map_err(|e| e.to_string())?.next().is_some() {
        return Err(format!("{} isn't empty", path.display()));
    }

    let cargo = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
description = "{description}"

[lib]
crate-type = ["cdylib"]

[dependencies]
tinystream = {dependency}

[profile.release]
opt-level = "s"
lto = true
codegen-units = 1
strip = true

# Who the extension is and what it may use. The admin approves it when they install it.
[package.metadata.tinystream]
id = "{id}"
{capabilities}"#,
        description = template.description,
        capabilities = template.capabilities,
    );

    let write = |file: &str, text: &str| {
        let file = path.join(file);
        std::fs::create_dir_all(file.parent().expect("has a parent")).map_err(|e| e.to_string())?;
        std::fs::write(&file, text).map_err(|e| format!("can't write {}: {e}", file.display()))
    };
    write("Cargo.toml", &cargo)?;
    write("src/lib.rs", template.source)?;
    write(".gitignore", "/target\n")?;

    println!("Made {id} in {}, from the {} template.", path.display(), template.name);
    println!("  cargo test               runs its tests");
    println!("  cargo tinystream build   builds it into one .wasm");
    println!("  cargo tinystream dev     tries it on a server, after `cargo tinystream login`");
    Ok(())
}
