// SPDX-License-Identifier: AGPL-3.0-or-later

use async_graphql::{Context, Json, Object, SimpleObject};
use serde_json::{Map, Value};
use sqlx::SqlitePool;

use super::extension_ui::{self, ExtensionReply, ExtensionSettings, ExtensionView, FormField, refused};
use super::notifications::NotificationKind;
use super::schema::Ctx;
use crate::auth::User;
use crate::error::{ApiError, ApiResult};
use crate::extensions::channels::{self, Channel};
use crate::extensions::{Registry, SaveError, links, settings};

/// What an extension's link would connect to your account.
#[derive(SimpleObject)]
pub struct AccountLink {
    extension: String,
    /// The extension's name, or its ID if it isn't installed any more.
    extension_name: String,
    /// The account somewhere else, like a Discord username.
    identity: String,
    /// What the extension may do as whoever links: `request`, `invite`.
    can: Vec<String>,
    expires_at: i64,
}

#[derive(SimpleObject)]
pub struct LinkedAccount {
    extension: String,
    extension_name: String,
    identity: String,
    linked_at: i64,
}

/// A page or section an extension adds to Cobia.
#[derive(SimpleObject)]
pub struct Contribution {
    extension: String,
    extension_name: String,
}

/// What extensions add to Cobia for you.
#[derive(SimpleObject)]
pub struct Contributions {
    /// Extensions' settings pages, for people who manage extensions.
    settings_pages: Vec<Contribution>,
    /// Sections in your settings, from extensions that are running.
    user_sections: Vec<Contribution>,
}

/// An extension that delivers notifications somewhere else, like ntfy, and whether you turned
/// it on.
#[derive(SimpleObject)]
pub struct NotificationChannel {
    extension: String,
    extension_name: String,
    /// What you fill in to get notifications this way.
    form: Vec<FormField>,
    on: bool,
    /// What you filled in, as a JSON object with a key per field.
    recipient: Json<Map<String, Value>>,
    /// The kinds it gets; every kind when none.
    kinds: Option<Vec<NotificationKind>>,
}

async fn channel(
    ctx: &Context<'_>,
    me: &User,
    extension: String,
    saved: Option<Channel>,
) -> ApiResult<NotificationChannel> {
    let state = ctx.state();
    let extension_name = name(&state.db, &extension).await?;

    let form = state.extensions.recipient_form(&extension).await.map_err(|e| refused(&extension_name, e))?;
    Ok(NotificationChannel {
        form: extension_ui::form(form, &me.libraries(state).await?),
        on: saved.is_some(),
        recipient: Json(saved.as_ref().map(|c| c.recipient.clone()).unwrap_or_default()),
        kinds: saved.and_then(|c| c.kinds).map(|kinds| kinds.iter().map(|k| NotificationKind::parse(k)).collect()),
        extension,
        extension_name,
    })
}

async fn contributions(db: &SqlitePool, ids: Vec<String>) -> ApiResult<Vec<Contribution>> {
    let mut out = Vec::new();
    for extension in ids {
        out.push(Contribution { extension_name: name(db, &extension).await?, extension });
    }
    Ok(out)
}

async fn approved(db: &SqlitePool, extension: &str) -> ApiResult<Vec<String>> {
    let approved: Option<String> =
        sqlx::query_scalar("SELECT approved FROM extensions WHERE id = ?").bind(extension).fetch_optional(db).await?;

    Ok(approved
        .and_then(|a| serde_json::from_str::<crate::extensions::manifest::Approval>(&a).ok())
        .map(|a| a.capabilities.users)
        .unwrap_or_default())
}

async fn name(db: &SqlitePool, extension: &str) -> ApiResult<String> {
    let manifest: Option<String> =
        sqlx::query_scalar("SELECT manifest FROM extensions WHERE id = ?").bind(extension).fetch_optional(db).await?;

    Ok(manifest
        .and_then(|m| serde_json::from_str::<serde_json::Value>(&m).ok())
        .and_then(|m| m.get("name")?.as_str().map(str::to_string))
        .unwrap_or_else(|| extension.to_string()))
}

async fn settings_page(ctx: &Context<'_>, me: &User, extension: String) -> ApiResult<ExtensionSettings> {
    let state = ctx.state();
    let extension_name = name(&state.db, &extension).await?;

    let form = state.extensions.settings_form(&extension).await.map_err(|e| refused(&extension_name, e))?;
    let shown = settings::shown(&state.db, &state.secrets, &extension).await?;
    let libraries = me.libraries(state).await?;
    Ok(ExtensionSettings::new(extension, extension_name, form, shown, &libraries))
}

#[derive(Default)]
pub struct ExtensionQuery;

#[Object]
impl ExtensionQuery {
    async fn account_link(&self, ctx: &Context<'_>, code: String) -> ApiResult<Option<AccountLink>> {
        let db = &ctx.state().db;
        ctx.user()?;

        let Some(pending) = links::pending(db, &code).await? else {
            return Ok(None);
        };

        Ok(Some(AccountLink {
            extension_name: name(db, &pending.extension).await?,
            can: approved(db, &pending.extension).await?,
            extension: pending.extension,
            identity: pending.identity.name,
            expires_at: pending.expires_at,
        }))
    }

    async fn extension_contributions(&self, ctx: &Context<'_>) -> ApiResult<Contributions> {
        let state = ctx.state();
        let me = ctx.user()?;

        let pages = if me.permissions.manage_extensions {
            state.extensions.registered(Registry::Settings).await
        } else {
            Vec::new()
        };
        let mut sections = Vec::new();
        for id in state.extensions.registered(Registry::UserSettings).await {
            if state.extensions.running(&id).await {
                sections.push(id);
            }
        }

        Ok(Contributions {
            settings_pages: contributions(&state.db, pages).await?,
            user_sections: contributions(&state.db, sections).await?,
        })
    }

    /// An extension's settings page, for people who manage extensions.
    async fn extension_settings(&self, ctx: &Context<'_>, extension: String) -> ApiResult<ExtensionSettings> {
        let me = ctx.allowed(|p| p.manage_extensions)?;
        settings_page(ctx, me, extension).await
    }

    /// Your view of an extension's section in your settings.
    async fn extension_view(&self, ctx: &Context<'_>, extension: String) -> ApiResult<ExtensionView> {
        let state = ctx.state();
        let me = ctx.user()?;
        let extension_name = name(&state.db, &extension).await?;

        let view = state.extensions.user_view(&extension, me.id).await.map_err(|e| refused(&extension_name, e))?;
        Ok(ExtensionView::new(extension, extension_name, view, &me.libraries(state).await?))
    }

    /// The extensions you can get notifications through, besides Cobia's own inbox.
    async fn notification_channels(&self, ctx: &Context<'_>) -> ApiResult<Vec<NotificationChannel>> {
        let state = ctx.state();
        let me = ctx.user()?;
        let mut mine = channels::of(&state.db, me.id).await?;
        let mut out = Vec::new();

        for id in state.extensions.registered(Registry::Notifier).await {
            if !state.extensions.running(&id).await {
                continue;
            }
            let saved = mine.iter().position(|c| c.extension == id).map(|i| mine.swap_remove(i));
            match channel(ctx, me, id.clone(), saved).await {
                Ok(channel) => out.push(channel),
                Err(e) => tracing::warn!("can't show {id} as a notification channel: {}", e.message),
            }
        }

        Ok(out)
    }

    /// The accounts elsewhere that extensions linked to yours.
    async fn linked_accounts(&self, ctx: &Context<'_>) -> ApiResult<Vec<LinkedAccount>> {
        let db = &ctx.state().db;
        let mut out = Vec::new();

        for linked in links::linked(db, ctx.user()?.id).await? {
            out.push(LinkedAccount {
                extension_name: name(db, &linked.extension).await?,
                extension: linked.extension,
                identity: linked.identity.name,
                linked_at: linked.linked_at,
            });
        }

        Ok(out)
    }
}

#[derive(Default)]
pub struct ExtensionMutation;

#[Object]
impl ExtensionMutation {
    /// Links the account in the code to yours, replacing what either was linked to before.
    async fn confirm_account_link(&self, ctx: &Context<'_>, code: String) -> ApiResult<LinkedAccount> {
        let db = &ctx.state().db;
        let me = ctx.user()?;

        let extension = links::confirm(db, &code, me.id)
            .await?
            .ok_or_else(|| ApiError::bad_request("that link doesn't work any more; ask for a new one"))?;
        let identity = links::identity_of(db, &extension, me.id).await?.ok_or_else(|| ApiError::not_found("link"))?;
        let linked_at = crate::db::now();

        Ok(LinkedAccount { extension_name: name(db, &extension).await?, extension, identity: identity.name, linked_at })
    }

    /// Saves the settings in `values`, a JSON object with a key per field, and starts the
    /// extension again with them. Settings left out stay as they are, and `null` removes one.
    async fn save_extension_settings(
        &self,
        ctx: &Context<'_>,
        extension: String,
        values: Json<Map<String, Value>>,
    ) -> ApiResult<ExtensionSettings> {
        let me = ctx.allowed(|p| p.manage_extensions)?;
        let state = ctx.state();

        match state.extensions.save_settings(&extension, &values).await {
            Ok(()) => {},
            Err(SaveError::Refused(e)) => return Err(refused(&name(&state.db, &extension).await?, e)),
            Err(SaveError::Failed(e)) => return Err(e.into()),
        }

        settings_page(ctx, me, extension).await
    }

    /// Presses a button with `action` in an extension's section in your settings. `values` holds
    /// the view's inputs, as a JSON object with a key per input.
    async fn extension_action(
        &self,
        ctx: &Context<'_>,
        extension: String,
        action: String,
        values: Json<Map<String, Value>>,
    ) -> ApiResult<ExtensionReply> {
        let state = ctx.state();
        let me = ctx.user()?;
        let extension_name = name(&state.db, &extension).await?;

        let reply =
            state.extensions.act(&extension, me.id, &action, &values).await.map_err(|e| refused(&extension_name, e))?;
        Ok(ExtensionReply::new(extension, extension_name, reply, &me.libraries(state).await?))
    }

    /// Turns an extension on as a channel for your notifications of `kinds`, every kind when
    /// none, or changes what it gets. `recipient` is its form filled in, as a JSON object.
    async fn save_notification_channel(
        &self,
        ctx: &Context<'_>,
        extension: String,
        recipient: Json<Map<String, Value>>,
        kinds: Option<Vec<NotificationKind>>,
    ) -> ApiResult<NotificationChannel> {
        let state = ctx.state();
        let me = ctx.user()?;
        let kinds: Option<Vec<String>> = kinds.map(|k| k.into_iter().map(|k| k.as_str().to_string()).collect());

        match state.extensions.save_channel(&extension, me.id, &recipient, kinds.as_deref()).await {
            Ok(()) => {},
            Err(SaveError::Refused(e)) => return Err(refused(&name(&state.db, &extension).await?, e)),
            Err(SaveError::Failed(e)) => return Err(e.into()),
        }

        let saved = channels::get(&state.db, &extension, me.id).await?;
        channel(ctx, me, extension, saved).await
    }

    async fn remove_notification_channel(&self, ctx: &Context<'_>, extension: String) -> ApiResult<bool> {
        channels::remove(&ctx.state().db, &extension, ctx.user()?.id).await?;
        Ok(true)
    }

    async fn unlink_account(&self, ctx: &Context<'_>, extension: String) -> ApiResult<bool> {
        Ok(links::unlink(&ctx.state().db, &extension, ctx.user()?.id).await?)
    }
}

#[cfg(test)]
mod tests {
    use async_graphql::{Request, Schema};
    use axum::http::HeaderMap;

    use super::super::schema::{Mutation, Query, Session, Subscription};
    use super::*;
    use crate::auth::permissions::Permissions;

    #[tokio::test]
    async fn only_people_who_manage_extensions_see_settings_pages() {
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
            r#"{ extensionSettings(extension: "dev.example.bot") { extension } }"#,
            r#"mutation { saveExtensionSettings(extension: "dev.example.bot", values: {token: "x"}) { extension } }"#,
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
}
