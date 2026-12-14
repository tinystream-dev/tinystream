// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tokens in Windows' Credential Manager, one generic credential per saved server.

use anyhow::{Result, anyhow};
use futures::future::BoxFuture;
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{HSTRING, PWSTR};

use crate::api::Token;
use crate::secrets::{Secrets, Stored};

#[derive(Default)]
pub struct WindowsSecrets {
    lock: tokio::sync::Mutex<()>,
}

const SERVICE: &str = "cobia";

fn target(service: &str, id: u64) -> HSTRING {
    HSTRING::from(format!("{service}/server-{id}"))
}

fn read(service: &str, id: u64) -> Result<Option<Token>> {
    let mut credential = std::ptr::null_mut();
    if let Err(error) = unsafe { CredReadW(&target(service, id), CRED_TYPE_GENERIC, None, &mut credential) } {
        if error.code() == ERROR_NOT_FOUND.to_hresult() {
            return Ok(None);
        }
        return Err(anyhow!("Can't read the saved credential."));
    }
    let token = unsafe {
        let (blob, size) = ((*credential).CredentialBlob, (*credential).CredentialBlobSize as usize);
        // An empty credential has no blob at all.
        let blob = if blob.is_null() { &[][..] } else { std::slice::from_raw_parts(blob, size) };
        let token = String::from_utf8(blob.to_vec());
        CredFree(credential.cast());
        token
    };
    Ok(Some(Token(token.map_err(|_| anyhow!("Invalid saved credential."))?)))
}

fn write(service: &str, id: u64, token: Option<Token>) -> Result<()> {
    let target = target(service, id);
    let Some(token) = token else {
        return match unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) } {
            Err(error) if error.code() != ERROR_NOT_FOUND.to_hresult() => {
                Err(anyhow!("Can't remove the saved credential."))
            },
            _ => Ok(()),
        };
    };
    let mut blob = token.0.into_bytes();
    let mut user: Vec<u16> = "cobia".encode_utf16().chain([0]).collect();
    let credential = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr().cast_mut()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_mut_ptr()),
        ..Default::default()
    };
    let written = unsafe { CredWriteW(&credential, 0) };
    blob.fill(0);
    written.map_err(|_| anyhow!("Can't save the credential."))
}

impl Secrets for WindowsSecrets {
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
