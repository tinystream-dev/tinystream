// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tokens in the login keychain, one generic password per saved server.

use anyhow::{Result, anyhow};
use futures::future::BoxFuture;
use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

use crate::api::Token;
use crate::secrets::{Secrets, Stored};

const SERVICE: &str = "cobia";
/// `errSecItemNotFound`.
const NOT_FOUND: i32 = -25300;

#[derive(Default)]
pub struct MacSecrets {
    lock: tokio::sync::Mutex<()>,
}

fn account(id: u64) -> String {
    format!("server-{id}")
}

fn read(service: &str, id: u64) -> Result<Option<Token>> {
    match get_generic_password(service, &account(id)) {
        Ok(bytes) => {
            let token = String::from_utf8(bytes).map_err(|_| anyhow!("Invalid saved credential."))?;
            Ok(Some(Token(token)))
        },
        Err(error) if error.code() == NOT_FOUND => Ok(None),
        Err(_) => Err(anyhow!("Can't read the saved credential.")),
    }
}

fn write(service: &str, id: u64, token: Option<Token>) -> Result<()> {
    match token {
        Some(token) => set_generic_password(service, &account(id), token.0.as_bytes())
            .map_err(|_| anyhow!("Can't save the credential.")),
        None => match delete_generic_password(service, &account(id)) {
            Err(error) if error.code() != NOT_FOUND => Err(anyhow!("Can't remove the saved credential.")),
            _ => Ok(()),
        },
    }
}

impl Secrets for MacSecrets {
    fn get(&self, id: u64) -> BoxFuture<'_, Result<Stored>> {
        Box::pin(async move {
            let _guard = self.lock.lock().await;
            let token = tokio::task::spawn_blocking(move || match read(SERVICE, id)? {
                None => read("tinystream", id),
                token => Ok(token),
            })
            .await??;
            Ok(Stored { token, fallback: false })
        })
    }

    fn set(&self, id: u64, token: Option<Token>) -> BoxFuture<'_, Result<bool>> {
        Box::pin(async move {
            let _guard = self.lock.lock().await;
            tokio::task::spawn_blocking(move || {
                if token.is_none() {
                    write("tinystream", id, None)?;
                }
                write(SERVICE, id, token)
            })
            .await??;
            Ok(false)
        })
    }
}
