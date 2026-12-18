// SPDX-License-Identifier: MPL-2.0

//! Building an extension into one `.wasm`, with the manifest its `#[export]`s embedded.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Map, Value};

const TARGET: &str = "wasm32-wasip2";

pub struct Built {
    pub path: PathBuf,
    pub manifest: Value,
}

impl Built {
    pub fn id(&self) -> &str {
        self.manifest["id"].as_str().unwrap_or_default()
    }

    pub fn version(&self) -> &str {
        self.manifest["version"].as_str().unwrap_or_default()
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (positional, given) = crate::parse(args, &[], &["debug"])?;
    if !positional.is_empty() {
        return Err("`build` takes no paths; run it in the extension's directory".into());
    }

    let built = build(crate::option(&given, "debug").is_none())?;
    let size = std::fs::metadata(&built.path).map(|m| m.len()).unwrap_or(0);
    println!("Built {} {} ({} KB): {}", built.id(), built.version(), size.div_ceil(1024), built.path.display());
    for line in describe(&built.manifest) {
        println!("  {line}");
    }
    Ok(())
}

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

struct Package {
    manifest: PathBuf,
    name: String,
    id: Option<String>,
    target: PathBuf,
}

/// The extension's package: its `Cargo.toml`, name, extension ID and target directory.
fn package() -> Result<Package, String> {
    let output = cargo()
        .args(["locate-project", "--message-format", "plain"])
        .output()
        .map_err(|e| format!("can't run cargo: {e}"))?;
    if !output.status.success() {
        return Err("there's no Cargo.toml here; run it in the extension's directory".into());
    }
    let manifest = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());

    let output = cargo()
        .args(["metadata", "--no-deps", "--format-version", "1", "--manifest-path"])
        .arg(&manifest)
        .output()
        .map_err(|e| format!("can't run cargo: {e}"))?;
    if !output.status.success() {
        return Err(format!("cargo can't read {}: {}", manifest.display(), String::from_utf8_lossy(&output.stderr)));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let target = PathBuf::from(metadata["target_directory"].as_str().unwrap_or("target"));
    let pkg = metadata["packages"]
        .as_array()
        .and_then(|packages| packages.iter().find(|p| p["manifest_path"].as_str() == manifest.to_str()))
        .ok_or_else(|| format!("{} isn't a package's", manifest.display()))?;
    let name = pkg["name"].as_str().ok_or_else(|| format!("{} isn't a package's", manifest.display()))?;
    let id = pkg["metadata"]["cobia"]["id"].as_str().map(str::to_owned);

    Ok(Package { manifest, name: name.to_string(), id, target })
}

fn check_target() -> Result<(), String> {
    let Ok(output) = Command::new("rustup").args(["target", "list", "--installed"]).output() else { return Ok(()) };
    if output.status.success() && !String::from_utf8_lossy(&output.stdout).lines().any(|l| l.trim() == TARGET) {
        return Err(format!("extensions build for {TARGET}; add it with `rustup target add {TARGET}`"));
    }
    Ok(())
}

/// Builds the extension in this directory, and copies it to
/// `target/cobia/<id>-<version>.wasm`.
pub fn build(release: bool) -> Result<Built, String> {
    check_target()?;
    let Package { manifest: manifest_path, name, target, .. } = package()?;

    let mut command = cargo();
    command.args(["build", "--target", TARGET, "--message-format", "json-render-diagnostics", "--manifest-path"]);
    command.arg(&manifest_path).args(["-p", &name]);
    if release {
        command.arg("--release");
    }
    let mut child = command.stdout(Stdio::piped()).spawn().map_err(|e| format!("can't run cargo: {e}"))?;

    let mut wasm = None;
    for line in BufReader::new(child.stdout.take().expect("piped")).lines() {
        let Ok(message) = serde_json::from_str::<Value>(&line.map_err(|e| e.to_string())?) else { continue };
        let ours = message["manifest_path"].as_str() == manifest_path.to_str();
        let cdylib = message["target"]["kind"].as_array().is_some_and(|k| k.iter().any(|k| k == "cdylib"));
        if message["reason"] == "compiler-artifact" && ours && cdylib {
            let files = message["filenames"].as_array().cloned().unwrap_or_default();
            wasm = files.iter().filter_map(Value::as_str).find(|f| f.ends_with(".wasm")).map(PathBuf::from);
        }
    }
    if !child.wait().map_err(|e| e.to_string())?.success() {
        return Err("it didn't build".into());
    }
    let wasm = wasm.ok_or_else(|| {
        format!("{name} didn't build a .wasm; give it `crate-type = [\"cdylib\"]` under [lib] in Cargo.toml")
    })?;

    let bytes = std::fs::read(&wasm).map_err(|e| format!("can't read {}: {e}", wasm.display()))?;
    let manifest = manifest(&bytes)?;
    let id = manifest["id"].as_str().unwrap_or(&name);
    let version = manifest["version"].as_str().unwrap_or("0");
    let out = target.join("cobia").join(format!("{id}-{version}.wasm"));
    std::fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    std::fs::write(&out, &bytes).map_err(|e| format!("can't write {}: {e}", out.display()))?;

    Ok(Built { path: out, manifest })
}

/// The manifest in a `.wasm`, joined from the parts in its `cobia:manifest` sections.
pub fn manifest(wasm: &[u8]) -> Result<Value, String> {
    let mut parts = Vec::new();
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        if let wasmparser::Payload::CustomSection(section) =
            payload.map_err(|e| format!("it isn't WebAssembly: {e}"))?
            && section.name() == "cobia:manifest"
        {
            parts.extend_from_slice(section.data());
        }
    }
    if parts.is_empty() {
        return Err("it has no manifest; mark its `impl Extension` with `#[export]`".into());
    }

    let mut manifest = Map::new();
    for part in serde_json::Deserializer::from_slice(&parts).into_iter::<Value>() {
        if let Value::Object(part) = part.map_err(|e| format!("its manifest isn't JSON: {e}"))? {
            manifest.extend(part);
        }
    }
    Ok(Value::Object(manifest))
}

/// What a manifest asks for, in a few lines.
pub fn describe(manifest: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(capabilities) = manifest["capabilities"].as_object() {
        for (name, value) in capabilities {
            match value {
                Value::Array(list) => {
                    let list: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
                    out.push(format!("{name}: {}", list.join(", ")));
                },
                _ => out.push(name.clone()),
            }
        }
    }
    if let Some(events) = manifest["events"].as_array() {
        let kinds: Vec<String> = events
            .iter()
            .map(|e| {
                let kind = e["type"].as_str().unwrap_or("?");
                match e.get("batch") {
                    Some(b) => format!("{kind} (batched by {})", b["by"].as_str().unwrap_or("?")),
                    None => kind.to_string(),
                }
            })
            .collect();
        out.push(format!("events: {}", kinds.join(", ")));
    }
    out
}

/// The newest `.wasm` `build` made for the extension in this directory.
pub fn last_built() -> Result<PathBuf, String> {
    let pkg = package()?;
    let id = pkg.id.as_deref().ok_or("give the extension an ID in [package.metadata.cobia]")?;
    last_built_in(&pkg.target.join("cobia"), id)
}

fn last_built_in(dir: &Path, id: &str) -> Result<PathBuf, String> {
    let prefix = format!("{id}-");
    let newest = std::fs::read_dir(dir)
        .map_err(|_| "nothing was built yet; run `cargo cobia build` first".to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(|name| name.strip_prefix(&prefix))
                .and_then(|rest| rest.strip_suffix(".wasm"))
                .is_some_and(|version| !version.is_empty())
                && std::fs::read(p)
                    .ok()
                    .and_then(|bytes| manifest(&bytes).ok())
                    .is_some_and(|manifest| manifest["id"].as_str() == Some(id))
        })
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
    newest.ok_or_else(|| format!("there's no {id} .wasm in {}; run `cargo cobia build` first", dir.display()))
}

/// When the extension's sources last changed, and how many there are.
pub fn sources_changed(dir: &Path) -> (std::time::SystemTime, usize) {
    fn walk(path: &Path, out: &mut (std::time::SystemTime, usize)) {
        let Ok(meta) = path.metadata() else { return };
        if meta.is_dir() {
            let Ok(entries) = std::fs::read_dir(path) else { return };
            for entry in entries.flatten() {
                walk(&entry.path(), out);
            }
        } else if let Ok(modified) = meta.modified() {
            out.0 = out.0.max(modified);
            out.1 += 1;
        }
    }

    let mut out = (std::time::SystemTime::UNIX_EPOCH, 0);
    walk(&dir.join("src"), &mut out);
    walk(&dir.join("Cargo.toml"), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cargo-cobia-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_with_mtime(path: &Path, id: &str, mtime: SystemTime) {
        use std::io::Write;

        let mut file = std::fs::File::create(path).unwrap();
        let data = format!(r#"{{"id":"{id}"}}"#);
        let name = b"cobia:manifest";
        file.write_all(b"\0asm\x01\0\0\0").unwrap();
        file.write_all(&[0, (1 + name.len() + data.len()).try_into().unwrap(), name.len() as u8]).unwrap();
        file.write_all(name).unwrap();
        file.write_all(data.as_bytes()).unwrap();
        file.set_modified(mtime).unwrap();
    }

    #[test]
    fn last_built_filters_by_extension_id() {
        let dir = temp_dir("last-built-filter");
        let now = SystemTime::now();

        let ext_a_old = dir.join("dev.cobia.alpha-0.1.0.wasm");
        let ext_a_new = dir.join("dev.cobia.alpha-0.2.0.wasm");
        let ext_b_newer = dir.join("dev.cobia.alpha-beta-0.1.0.wasm");
        write_with_mtime(&ext_a_old, "dev.cobia.alpha", now - Duration::from_secs(30));
        write_with_mtime(&ext_a_new, "dev.cobia.alpha", now - Duration::from_secs(20));
        write_with_mtime(&ext_b_newer, "dev.cobia.alpha-beta", now - Duration::from_secs(5));

        assert_eq!(last_built_in(&dir, "dev.cobia.alpha").unwrap(), ext_a_new);
        assert_eq!(last_built_in(&dir, "dev.cobia.alpha-beta").unwrap(), ext_b_newer);
        assert!(last_built_in(&dir, "dev.cobia.gamma").is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
