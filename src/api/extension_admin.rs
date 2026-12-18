// SPDX-License-Identifier: AGPL-3.0-or-later

//! Installing, updating and removing extensions, for people who manage them.

use async_graphql::{ComplexObject, Context, Enum, Json, Object, SimpleObject, Upload};
use serde_json::Value;

use super::extension_ui::refused;
use super::schema::Ctx;
use crate::error::{ApiError, ApiResult};
use crate::extensions::logs::{self, Level};
use crate::extensions::manifest::{Approval, Manifest};
use crate::extensions::queue::{self, Kind};
use crate::extensions::signing::{self, Signers};
use crate::extensions::{Inspection, MAX_SIZE, Registry, Status, data, keys};
use crate::state::AppState;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionStatus {
    Starting,
    Running,
    /// It said it couldn't start; it waits for its settings to change.
    Failed,
    /// It crashed, and starts again shortly.
    Crashed,
    /// It asks for more than was approved.
    NeedsApproval,
    /// It can't be loaded.
    Broken,
    Disabled,
    /// Extensions don't run on this server.
    Stopped,
}

/// Who signed an extension.
#[derive(SimpleObject, Debug, Clone, PartialEq)]
pub struct ExtensionSigning {
    /// The author key it's signed with, in base64.
    author: Option<String>,
    /// The Cobia maintainers who reviewed it and signed it.
    maintainers: Vec<String>,
    /// The author key its updates have to be signed with.
    pinned: Option<String>,
    pinned_at: Option<i64>,
}

impl ExtensionSigning {
    fn new(signers: &Signers, pinned: Option<keys::Pinned>) -> Self {
        Self {
            author: signers.author(pinned.as_ref().map(|p| p.key.as_str())).map(str::to_string),
            maintainers: signers.maintainers.clone(),
            pinned_at: pinned.as_ref().map(|p| p.pinned_at),
            pinned: pinned.map(|p| p.key),
        }
    }
}

#[derive(SimpleObject)]
#[graphql(complex)]
pub struct InstalledExtension {
    id: String,
    name: String,
    version: String,
    description: Option<String>,
    authors: Vec<String>,
    license: Option<String>,
    status: ExtensionStatus,
    /// What went wrong, or what it's waiting to be allowed.
    problem: Option<String>,
    enabled: bool,
    signing: ExtensionSigning,
    /// What it's allowed, in plain words: its capabilities and the events it hears about.
    capabilities: Vec<String>,
    has_settings: bool,
    installed_at: i64,
    updated_at: i64,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionLogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(SimpleObject)]
pub struct ExtensionLogLine {
    id: i64,
    at: i64,
    level: ExtensionLogLevel,
    message: String,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionCallKind {
    /// Server events it hooks into.
    Event,
    /// A notification for someone's channel.
    Notification,
}

/// A call that kept failing for a day, which waits to be retried by hand.
#[derive(SimpleObject)]
pub struct FailedExtensionCall {
    id: i64,
    kind: ExtensionCallKind,
    /// What it was about, in a few words.
    summary: String,
    /// What it hands the extension, as JSON.
    items: Json<Vec<Value>>,
    attempts: i64,
    error: Option<String>,
    created_at: i64,
    failed_at: i64,
}

#[ComplexObject]
impl InstalledExtension {
    /// Its newest log lines, newest first.
    async fn logs(&self, ctx: &Context<'_>, #[graphql(default = 200)] limit: i64) -> ApiResult<Vec<ExtensionLogLine>> {
        let lines = logs::recent(&ctx.state().db, &self.id, limit.clamp(1, 1000)).await?;
        Ok(lines
            .into_iter()
            .map(|l| ExtensionLogLine {
                id: l.id,
                at: l.at,
                level: match l.level {
                    Level::Debug => ExtensionLogLevel::Debug,
                    Level::Info => ExtensionLogLevel::Info,
                    Level::Warn => ExtensionLogLevel::Warn,
                    Level::Error => ExtensionLogLevel::Error,
                },
                message: l.message,
            })
            .collect())
    }

    /// Calls that kept failing for a day, newest first.
    async fn failed_calls(&self, ctx: &Context<'_>) -> ApiResult<Vec<FailedExtensionCall>> {
        let failed = queue::failures(&ctx.state().db, &self.id).await?;
        Ok(failed
            .into_iter()
            .map(|f| FailedExtensionCall {
                id: f.id,
                kind: match f.kind {
                    Kind::Event => ExtensionCallKind::Event,
                    Kind::Notification => ExtensionCallKind::Notification,
                },
                summary: summary(f.kind, &f.items),
                items: Json(f.items),
                attempts: f.attempts,
                error: f.error,
                created_at: f.created_at / 1000,
                failed_at: f.failed_at / 1000,
            })
            .collect())
    }
}

/// A queued call in a few words, like "Frieren imported, and 2 more".
fn summary(kind: Kind, items: &[Value]) -> String {
    let text = |item: &Value, key: &str| item.get(key).and_then(Value::as_str).unwrap_or("?").to_string();
    let one = |item: &Value| match kind {
        Kind::Notification => text(item, "title"),
        Kind::Event => match item.get("type").and_then(Value::as_str) {
            Some("imported") => format!("{} imported", text(item, "show")),
            Some("scan-started") => format!("a scan of {} started", text(item, "library")),
            Some("scan-finished") => format!("a scan of {} finished", text(item, "library")),
            Some("request-created") => format!("{} requested", text(item, "name")),
            Some("request-approved") => format!("the request for {} approved", text(item, "name")),
            Some("request-declined") => format!("the request for {} declined", text(item, "name")),
            other => other.unwrap_or("an event").to_string(),
        },
    };

    match items {
        [] => "nothing".into(),
        [item] => one(item),
        [item, rest @ ..] => format!("{}, and {} more", one(item), rest.len()),
    }
}

type Row = (String, String, String, String, bool, i64, i64);

async fn installed(state: &AppState, row: Row) -> ApiResult<InstalledExtension> {
    let (id, manifest, approved, signers, enabled, installed_at, updated_at) = row;
    let manifest: Manifest = serde_json::from_str(&manifest).map_err(anyhow::Error::from)?;
    let approved: Approval = serde_json::from_str(&approved).unwrap_or_default();
    let keys: Vec<String> = serde_json::from_str(&signers).unwrap_or_default();
    let signers = Signers::of(&keys, &signing::maintainers());

    let (status, problem) = match state.extensions.status(&id).await {
        Some(Status::Starting) => (ExtensionStatus::Starting, None),
        Some(Status::Running) => (ExtensionStatus::Running, None),
        Some(Status::Failed(e)) => (ExtensionStatus::Failed, Some(e)),
        Some(Status::Crashed(e)) => (ExtensionStatus::Crashed, Some(e)),
        Some(Status::NeedsApproval(missing)) => (ExtensionStatus::NeedsApproval, Some(missing.join(", "))),
        Some(Status::Broken(e)) => (ExtensionStatus::Broken, Some(e)),
        Some(Status::Disabled) => (ExtensionStatus::Disabled, None),
        None => (ExtensionStatus::Stopped, None),
    };

    Ok(InstalledExtension {
        has_settings: state.extensions.registered(Registry::Settings).await.contains(&id),
        signing: ExtensionSigning::new(&signers, keys::pinned(&state.db, &id).await?),
        capabilities: approved.describe(),
        id,
        name: manifest.name,
        version: manifest.version,
        description: manifest.description,
        authors: manifest.authors,
        license: manifest.license,
        status,
        problem,
        enabled,
        installed_at,
        updated_at,
    })
}

const COLUMNS: &str = "id, manifest, approved, signers, enabled, installed_at, updated_at";

async fn get(state: &AppState, id: &str) -> ApiResult<InstalledExtension> {
    let row: Option<Row> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM extensions WHERE id = ?")))
            .bind(id)
            .fetch_optional(&state.db)
            .await?;

    installed(state, row.ok_or_else(|| ApiError::not_found("extension"))?).await
}

/// A `.wasm` that was looked at before installing it.
#[derive(SimpleObject)]
pub struct ExtensionPackage {
    /// What installing it takes.
    token: String,
    id: String,
    name: String,
    version: String,
    description: Option<String>,
    authors: Vec<String>,
    license: Option<String>,
    signing: ExtensionSigning,
    /// The version installed now, when it's an update.
    installed_version: Option<String>,
    /// What installing it approves, in plain words: everything it asks for and the events it
    /// hears about, or for an update, only what's new.
    asks: Vec<String>,
    /// It isn't signed by the author key it's pinned to, so installing it trusts its new key.
    key_changed: bool,
}

impl ExtensionPackage {
    fn new(token: String, inspection: Inspection, pinned: Option<keys::Pinned>) -> Self {
        let key_changed = inspection.key_changed();
        let m = inspection.manifest;
        Self {
            token,
            signing: ExtensionSigning::new(&inspection.signers, pinned),
            installed_version: inspection.installed,
            asks: inspection.asks.describe(),
            key_changed,
            id: m.id,
            name: m.name,
            version: m.version,
            description: m.description,
            authors: m.authors,
            license: m.license,
        }
    }
}

async fn download(http: &reqwest::Client, url: &str) -> ApiResult<Vec<u8>> {
    let url = url::Url::parse(url.trim()).map_err(|_| ApiError::bad_request("that isn't a link"))?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err(ApiError::bad_request("only http and https links can be downloaded"));
    }

    let failed = |e: reqwest::Error| ApiError::bad_request(format!("couldn't download it: {e}"));
    let mut response = http.get(url).send().await.map_err(failed)?;
    if !response.status().is_success() {
        return Err(ApiError::bad_request(format!("couldn't download it: the server said {}", response.status())));
    }

    let too_big = || ApiError::bad_request(format!("it's bigger than {} MB", MAX_SIZE >> 20));
    if response.content_length().is_some_and(|n| n > MAX_SIZE as u64) {
        return Err(too_big());
    }

    let mut wasm = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        wasm.extend_from_slice(&chunk);
        if wasm.len() > MAX_SIZE {
            return Err(too_big());
        }
    }
    Ok(wasm)
}

#[derive(Default)]
pub struct ExtensionAdminQuery;

#[Object]
impl ExtensionAdminQuery {
    async fn installed_extensions(&self, ctx: &Context<'_>) -> ApiResult<Vec<InstalledExtension>> {
        ctx.allowed(|p| p.manage_extensions)?;
        let state = ctx.state();
        let rows: Vec<Row> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM extensions ORDER BY id")))
                .fetch_all(&state.db)
                .await?;

        let mut out = Vec::new();
        for row in rows {
            out.push(installed(state, row).await?);
        }
        out.sort_by_key(|e| e.name.to_lowercase());
        Ok(out)
    }

    async fn installed_extension(&self, ctx: &Context<'_>, extension: String) -> ApiResult<InstalledExtension> {
        ctx.allowed(|p| p.manage_extensions)?;
        get(ctx.state(), &extension).await
    }

    /// The extensions that were uninstalled but kept their data, by ID.
    async fn kept_extension_data(&self, ctx: &Context<'_>) -> ApiResult<Vec<String>> {
        ctx.allowed(|p| p.manage_extensions)?;
        Ok(data::kept(&ctx.state().db).await?)
    }
}

#[derive(Default)]
pub struct ExtensionAdminMutation;

#[Object]
impl ExtensionAdminMutation {
    /// Checks a `.wasm`, uploaded as `file` or downloaded from `url`, and says what installing it
    /// would do. Nothing is installed until `installExtension` is called with its token.
    async fn inspect_extension(
        &self,
        ctx: &Context<'_>,
        file: Option<Upload>,
        url: Option<String>,
    ) -> ApiResult<ExtensionPackage> {
        let me = ctx.allowed(|p| p.manage_extensions)?;
        let state = ctx.state();

        let wasm = match (file, url) {
            (Some(file), None) => {
                let content = file.value(ctx).map_err(|e| ApiError::bad_request(e.to_string()))?.content;
                if content.len() > MAX_SIZE {
                    return Err(ApiError::bad_request(format!("it's bigger than {} MB", MAX_SIZE >> 20)));
                }
                content.to_vec()
            },
            (None, Some(url)) => download(&state.http, &url).await?,
            _ => return Err(ApiError::bad_request("give either a file or a link")),
        };

        let (token, inspection) = state.extensions.inspect(wasm).await.map_err(|e| refused("This extension", e))?;
        tracing::info!(
            "{} looked at {} {} to install it",
            me.username,
            inspection.manifest.id,
            inspection.manifest.version
        );
        let pinned = keys::pinned(&state.db, &inspection.manifest.id).await?;
        Ok(ExtensionPackage::new(token, inspection, pinned))
    }

    /// Installs or updates the extension that `inspectExtension` gave `token` for, approving what
    /// it asks for. When it isn't signed by the author key it's pinned to, `trustNewKey` has to be
    /// set, and its new key is pinned.
    async fn install_extension(
        &self,
        ctx: &Context<'_>,
        token: String,
        #[graphql(default)] trust_new_key: bool,
    ) -> ApiResult<InstalledExtension> {
        let me = ctx.allowed(|p| p.manage_extensions)?;
        let state = ctx.state();

        let manifest =
            state.extensions.install(&token, trust_new_key).await.map_err(|e| refused("This extension", e))?;
        tracing::info!("{} installed {} {}", me.username, manifest.id, manifest.version);
        get(state, &manifest.id).await
    }

    /// Uninstalls an extension. Its data stays, so installing it again brings it back, unless
    /// `removeData`.
    async fn uninstall_extension(
        &self,
        ctx: &Context<'_>,
        extension: String,
        #[graphql(default)] remove_data: bool,
    ) -> ApiResult<bool> {
        let me = ctx.allowed(|p| p.manage_extensions)?;
        let state = ctx.state();

        let removed = state.extensions.uninstall(&extension).await.map_err(ApiError::bad_request)?;
        if remove_data {
            data::remove(&state.db, &extension).await?;
        }
        if removed {
            tracing::info!("{} uninstalled {extension}{}", me.username, if remove_data { " and its data" } else { "" });
        }
        Ok(removed)
    }

    /// Deletes what an uninstalled extension kept: its settings, store, linked accounts, people's
    /// channels and pinned key.
    async fn remove_extension_data(&self, ctx: &Context<'_>, extension: String) -> ApiResult<bool> {
        let me = ctx.allowed(|p| p.manage_extensions)?;

        if !data::remove(&ctx.state().db, &extension).await? {
            return Err(ApiError::conflict("uninstall it before removing its data"));
        }
        tracing::info!("{} removed {extension}'s data", me.username);
        Ok(true)
    }

    async fn set_extension_enabled(
        &self,
        ctx: &Context<'_>,
        extension: String,
        enabled: bool,
    ) -> ApiResult<InstalledExtension> {
        ctx.allowed(|p| p.manage_extensions)?;
        let state = ctx.state();

        if !state.extensions.set_enabled(&extension, enabled).await.map_err(ApiError::bad_request)? {
            return Err(ApiError::not_found("extension"));
        }
        get(state, &extension).await
    }

    /// Takes a call off an extension's failed list and tries it again.
    async fn retry_extension_call(&self, ctx: &Context<'_>, extension: String, call: i64) -> ApiResult<bool> {
        ctx.allowed(|p| p.manage_extensions)?;
        let retried = ctx.state().extensions.retry(&extension, call).await.map_err(ApiError::bad_request)?;
        if retried { Ok(true) } else { Err(ApiError::not_found("failed call")) }
    }

    /// Pins an extension to another author key, in base64: its updates have to be signed with it.
    async fn pin_extension_key(
        &self,
        ctx: &Context<'_>,
        extension: String,
        key: String,
    ) -> ApiResult<InstalledExtension> {
        let me = ctx.allowed(|p| p.manage_extensions)?;
        let state = ctx.state();
        let key = key.trim();

        if !signing::valid_key(key) {
            return Err(ApiError::bad_request("that isn't a key: keys are 32 bytes in base64"));
        }
        let installed = get(state, &extension).await?;
        keys::pin(&state.db, &extension, key).await?;
        tracing::info!("{} pinned {extension} to the key {key}", me.username);
        get(state, &installed.id).await
    }

    /// Forgets the author key an extension is pinned to, so the next update pins its own.
    async fn unpin_extension_key(&self, ctx: &Context<'_>, extension: String) -> ApiResult<InstalledExtension> {
        let me = ctx.allowed(|p| p.manage_extensions)?;
        let state = ctx.state();

        let installed = get(state, &extension).await?;
        if keys::unpin(&state.db, &extension).await? {
            tracing::info!("{} unpinned {extension}'s key", me.username);
        }
        get(state, &installed.id).await
    }
}

#[cfg(test)]
mod tests {
    use async_graphql::{Request, Schema};
    use axum::http::HeaderMap;
    use serde_json::json;

    use super::super::schema::{Mutation, Query, Session, Subscription};
    use super::*;
    use crate::auth::User;
    use crate::auth::permissions::Permissions;

    #[tokio::test]
    async fn only_people_who_manage_extensions_reach_them() {
        let schema = Schema::build(Query::default(), Mutation::default(), Subscription::default()).finish();
        let bob = User {
            id: 2,
            handle: "bob".into(),
            username: "bob".into(),
            is_admin: false,
            avatar: None,
            permissions: Permissions { manage_extensions: false, ..Permissions::everything() },
        };

        for query in [
            "{ installedExtensions { id } }",
            r#"{ installedExtension(extension: "dev.example.bot") { id } }"#,
            "{ keptExtensionData }",
            r#"mutation { inspectExtension(url: "https://example.com/bot.wasm") { token } }"#,
            r#"mutation { installExtension(token: "x") { id } }"#,
            r#"mutation { uninstallExtension(extension: "dev.example.bot") }"#,
            r#"mutation { removeExtensionData(extension: "dev.example.bot") }"#,
            r#"mutation { setExtensionEnabled(extension: "dev.example.bot", enabled: false) { id } }"#,
            r#"mutation { retryExtensionCall(extension: "dev.example.bot", call: 1) }"#,
            r#"mutation { pinExtensionKey(extension: "dev.example.bot", key: "x") { id } }"#,
            r#"mutation { unpinExtensionKey(extension: "dev.example.bot") { id } }"#,
        ] {
            let session = Session {
                user: Some(bob.clone()),
                token: None,
                headers: HeaderMap::new(),
                ip: None,
                secure: false,
                passkey_origin: None,
            };
            let response = schema.execute(Request::new(query).data(session)).await;
            assert_eq!(response.errors.len(), 1, "{query}");
            assert_eq!(response.errors[0].message, ApiError::forbidden().message, "{query}");
        }
    }

    #[test]
    fn sums_up_failed_calls() {
        let imported = json!({"type": "imported", "library": "Anime", "show": "Frieren", "item": 1, "episodes": []});
        let request = json!({"type": "request-declined", "name": "Dune", "id": 1, "user": 2, "title-id": "x"});
        assert_eq!(summary(Kind::Event, std::slice::from_ref(&imported)), "Frieren imported");
        assert_eq!(
            summary(Kind::Event, &[request, imported.clone(), imported]),
            "the request for Dune declined, and 2 more"
        );
        assert_eq!(summary(Kind::Notification, &[json!({"title": "Frieren is ready"})]), "Frieren is ready");
    }
}
