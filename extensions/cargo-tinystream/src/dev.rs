// SPDX-License-Identifier: MPL-2.0

//! Trying an extension on a tinystream server: building it, installing it unsigned, showing its
//! log, and doing it again whenever its files change.

use std::io::{BufRead, IsTerminal, Write};
use std::time::Duration;

use serde_json::{Value, json};

use crate::build::{self, Built};

struct Server {
    url: String,
    token: String,
}

impl Server {
    fn post(&self, content_type: &str, body: Vec<u8>) -> Result<Value, String> {
        let response = ureq::post(format!("{}/api/graphql", self.url.trim_end_matches('/')))
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", content_type)
            .config()
            .http_status_as_error(false)
            .build()
            .send(&body[..])
            .map_err(|e| format!("can't reach {}: {e}", self.url))?;

        let status = response.status();
        let text = response.into_body().read_to_string().map_err(|e| e.to_string())?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| format!("{} answered {status}, which isn't tinystream's API", self.url))?;

        if let Some(errors) = value["errors"].as_array().filter(|e| !e.is_empty()) {
            let messages: Vec<&str> = errors.iter().filter_map(|e| e["message"].as_str()).collect();
            return Err(messages.join("; "));
        }
        Ok(value["data"].clone())
    }

    fn query(&self, query: &str, variables: Value) -> Result<Value, String> {
        let body = json!({ "query": query, "variables": variables }).to_string();
        self.post("application/json", body.into_bytes())
    }

    /// Runs `query` with `file` as its `$file` variable, as a GraphQL multipart request.
    fn upload(&self, query: &str, name: &str, file: &[u8]) -> Result<Value, String> {
        let boundary = "tinystream-upload-c6f1b2a9";
        let operations = json!({ "query": query, "variables": { "file": null } }).to_string();
        let mut body = Vec::new();
        for (field, value) in [("operations", operations.as_str()), ("map", r#"{"0": ["variables.file"]}"#)] {
            write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n")
                .expect("writes to a Vec");
        }
        write!(
            body,
            "--{boundary}\r\nContent-Disposition: form-data; name=\"0\"; filename=\"{name}\"\r\n\
             Content-Type: application/wasm\r\n\r\n"
        )
        .expect("writes to a Vec");
        body.extend_from_slice(file);
        write!(body, "\r\n--{boundary}--\r\n").expect("writes to a Vec");

        self.post(&format!("multipart/form-data; boundary={boundary}"), body)
    }
}

fn saved() -> Result<std::path::PathBuf, String> {
    Ok(crate::config_dir()?.join("dev.json"))
}

pub fn login(args: &[String]) -> Result<(), String> {
    let (positional, _) = crate::parse(args, &[], &[])?;
    let [url, username] = positional.as_slice() else {
        return Err("`login` takes the server and a username, like `login http://localhost:8080 admin`".into());
    };

    let password = match std::env::var("TINYSTREAM_PASSWORD") {
        Ok(password) => password,
        Err(_) => read_password(username)?,
    };

    let server = Server { url: url.clone(), token: String::new() };
    let data = server.query(
        "mutation($username: String, $password: String!) { signIn(username: $username, password: $password) { token } }",
        json!({ "username": username, "password": password }),
    )?;
    let token = data["signIn"]["token"].as_str().ok_or("the server didn't give a session")?;

    let saved = saved()?;
    crate::write_private(&saved, json!({ "server": url, "token": token }).to_string().as_bytes())?;
    println!("Signed in to {url} as {username}. `cargo tinystream dev` installs extensions there now.");
    Ok(())
}

struct DevOptions {
    server: Option<String>,
    token: Option<String>,
    release: bool,
}

fn parse_dev_options(args: &[String]) -> Result<DevOptions, String> {
    let (positional, given) = crate::parse(args, &["server", "token"], &["release"])?;
    if !positional.is_empty() {
        return Err("`dev` takes no paths; run it in the extension's directory".into());
    }
    Ok(DevOptions {
        server: crate::option(&given, "server").map(String::from),
        token: crate::option(&given, "token").map(String::from),
        release: crate::option(&given, "release").is_some(),
    })
}

pub fn run(args: &[String]) -> Result<(), String> {
    let options = parse_dev_options(args)?;

    let stored: Value = std::fs::read(saved()?).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let url = options.server.or_else(|| stored["server"].as_str().map(String::from));
    let token = options
        .token
        .or_else(|| std::env::var("TINYSTREAM_TOKEN").ok())
        .or_else(|| stored["token"].as_str().map(String::from));
    let (Some(url), Some(token)) = (url, token) else {
        return Err("sign in to a server first, with `cargo tinystream login <server> <username>`".into());
    };
    let server = Server { url, token };
    let dir = std::env::current_dir().map_err(|e| e.to_string())?;

    let mut id = None;
    let mut stamp = build::sources_changed(&dir);
    match build_and_install(&server, options.release) {
        Ok(installed) => id = Some(installed),
        Err(e) => eprintln!("error: {e}"),
    }
    println!("Watching for changes; stop with Ctrl-C.");

    let (mut last_line, mut last_status) = (0, String::new());
    loop {
        std::thread::sleep(Duration::from_secs(1));

        if let Some(id) = &id
            && let Err(e) = follow(&server, id, &mut last_line, &mut last_status)
        {
            eprintln!("error: {e}");
        }

        let now = build::sources_changed(&dir);
        if now != stamp {
            stamp = now;
            println!("Its files changed; building it again.");
            match build_and_install(&server, options.release) {
                Ok(installed) => id = Some(installed),
                Err(e) => eprintln!("error: {e}"),
            }
        }
    }
}

/// Builds the extension and installs it, approving what it asks for, and gives its ID.
fn build_and_install(server: &Server, release: bool) -> Result<String, String> {
    let built = build::build(release)?;
    install(server, &built)?;
    Ok(built.id().to_string())
}

fn install(server: &Server, built: &Built) -> Result<(), String> {
    let wasm = std::fs::read(&built.path).map_err(|e| e.to_string())?;
    let name = built.path.file_name().and_then(|n| n.to_str()).unwrap_or("extension.wasm");
    let data = server.upload(
        "mutation($file: Upload) { inspectExtension(file: $file) { token installedVersion asks } }",
        name,
        &wasm,
    )?;
    let package = &data["inspectExtension"];
    let token = package["token"].as_str().ok_or("the server didn't look at it")?;

    let data = server.query(
        "mutation($token: String!) { installExtension(token: $token, trustNewKey: true) { id version } }",
        json!({ "token": token }),
    )?;
    let installed = &data["installExtension"];
    let verb = if package["installedVersion"].is_null() { "Installed" } else { "Updated" };
    println!(
        "{verb} {} {} on {}",
        installed["id"].as_str().unwrap_or("?"),
        installed["version"].as_str().unwrap_or("?"),
        server.url
    );
    for ask in package["asks"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        println!("  approved: {ask}");
    }
    Ok(())
}

/// Shows the extension's new log lines, and its status when it changes.
fn follow(server: &Server, id: &str, last_line: &mut i64, last_status: &mut String) -> Result<(), String> {
    let data = server.query(
        "query($id: String!) { installedExtension(extension: $id) { status problem logs(limit: 200) { id level message } } }",
        json!({ "id": id }),
    )?;
    let extension = &data["installedExtension"];

    let status = extension["status"].as_str().unwrap_or("?").to_lowercase().replace('_', " ");
    let shown = match extension["problem"].as_str() {
        Some(problem) => format!("{status}: {problem}"),
        None => status.clone(),
    };
    if shown != *last_status {
        println!("[{id}] {shown}");
        if status == "failed" {
            println!("  Its settings are on its page in {}'s settings, under Extensions.", server.url);
        }
        *last_status = shown;
    }

    let mut lines: Vec<&Value> = extension["logs"].as_array().into_iter().flatten().collect();
    lines.reverse();
    for line in lines {
        let line_id = line["id"].as_i64().unwrap_or(0);
        if line_id > *last_line {
            *last_line = line_id;
            let level = line["level"].as_str().unwrap_or("INFO").to_lowercase();
            println!("{level:>5} {}", line["message"].as_str().unwrap_or_default());
        }
    }
    Ok(())
}

#[cfg(unix)]
struct EchoGuard {
    fd: std::os::fd::RawFd,
    original: libc::termios,
}

#[cfg(unix)]
impl EchoGuard {
    fn disable(fd: std::os::fd::RawFd) -> Option<Self> {
        let mut termios = std::mem::MaybeUninit::uninit();
        if unsafe { libc::tcgetattr(fd, termios.as_mut_ptr()) } != 0 {
            return None;
        }
        let original = unsafe { termios.assume_init() };
        let mut masked = original;
        masked.c_lflag &= !libc::ECHO;
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &masked) } != 0 {
            return None;
        }
        Some(Self { fd, original })
    }
}

#[cfg(unix)]
impl Drop for EchoGuard {
    fn drop(&mut self) {
        unsafe {
            libc::tcsetattr(self.fd, libc::TCSANOW, &self.original);
        }
    }
}

fn read_password(username: &str) -> Result<String, String> {
    let stdin = std::io::stdin();
    let is_tty = stdin.is_terminal();

    #[cfg(unix)]
    let guard = if is_tty {
        use std::os::fd::AsRawFd;
        EchoGuard::disable(stdin.as_raw_fd())
    } else {
        None
    };

    #[cfg(not(unix))]
    let guard: Option<()> = None;

    if is_tty {
        if guard.is_some() {
            print!("Password for {username}: ");
        } else {
            print!("Password for {username} (it shows as you type): ");
        }
        std::io::stdout().flush().ok();
    }

    let mut line = String::new();
    let read = stdin.lock().read_line(&mut line);
    let hidden = guard.is_some();
    drop(guard);
    if hidden {
        println!();
    }

    read.map_err(|e| e.to_string())?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_defaults_to_debug_and_accepts_release() {
        let defaults = parse_dev_options(&[]).unwrap();
        assert!(!defaults.release);
        assert_eq!(defaults.server, None);
        assert_eq!(defaults.token, None);

        let args: Vec<String> = ["--server", "http://localhost:8080", "--token", "secret", "--release"]
            .into_iter()
            .map(String::from)
            .collect();
        let parsed = parse_dev_options(&args).unwrap();
        assert!(parsed.release);
        assert_eq!(parsed.server.as_deref(), Some("http://localhost:8080"));
        assert_eq!(parsed.token.as_deref(), Some("secret"));
    }

    #[test]
    fn dev_rejects_positional_args_and_unknown_flags() {
        assert!(parse_dev_options(&["path".into()]).is_err());
        assert!(parse_dev_options(&["--debug".into()]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn echo_guard_ignores_non_tty_fd() {
        let mut fds = [0; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        assert!(EchoGuard::disable(fds[0]).is_none());
        unsafe {
            libc::close(fds[0]);
            libc::close(fds[1]);
        }
    }
}
