// SPDX-License-Identifier: AGPL-3.0-or-later

//! Security keys through `webauthn.dll`, the only way Windows lets apps reach them. Windows shows
//! its own prompts for the PIN and the touch, so the app's only says to follow them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_CANCELLED, NTE_USER_CANCELLED};
use windows::Win32::Networking::WindowsWebServices::{
    WEBAUTHN_ASSERTION, WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_NONE,
    WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM, WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS,
    WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS_VERSION_3, WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS,
    WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS_VERSION_3, WEBAUTHN_CLIENT_DATA,
    WEBAUTHN_CLIENT_DATA_CURRENT_VERSION, WEBAUTHN_COSE_CREDENTIAL_PARAMETER,
    WEBAUTHN_COSE_CREDENTIAL_PARAMETER_CURRENT_VERSION, WEBAUTHN_COSE_CREDENTIAL_PARAMETERS, WEBAUTHN_CREDENTIAL,
    WEBAUTHN_CREDENTIAL_ATTESTATION, WEBAUTHN_CREDENTIAL_CURRENT_VERSION, WEBAUTHN_CREDENTIALS,
    WEBAUTHN_HASH_ALGORITHM_SHA_256, WEBAUTHN_RP_ENTITY_INFORMATION, WEBAUTHN_RP_ENTITY_INFORMATION_CURRENT_VERSION,
    WEBAUTHN_USER_ENTITY_INFORMATION, WEBAUTHN_USER_ENTITY_INFORMATION_CURRENT_VERSION,
    WEBAUTHN_USER_VERIFICATION_REQUIREMENT_PREFERRED, WebAuthNAuthenticatorGetAssertion,
    WebAuthNAuthenticatorMakeCredential, WebAuthNCancelCurrentOperation, WebAuthNFreeAssertion,
    WebAuthNFreeCredentialAttestation, WebAuthNGetCancellationId, WebAuthNGetErrorName,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::{GUID, HSTRING, PCWSTR, w};

use crate::passkeys::{Assertion, Attestation, Authenticator, Error, GetAssertion, MakeCredential, Prompt};

pub struct WebAuthn;

/// Windows' error, as the person should see it.
fn failure(error: windows::core::Error) -> Error {
    let code = error.code();
    if code == NTE_USER_CANCELLED || code == ERROR_CANCELLED.to_hresult() {
        return Error::Cancelled;
    }
    let name = unsafe { WebAuthNGetErrorName(code) };
    let name = if name.is_null() { String::new() } else { unsafe { name.to_string() }.unwrap_or_default() };
    tracing::warn!("webauthn.dll: {name} ({code:?})");
    Error::Failed(format!("Windows couldn't use the security key ({name})."))
}

/// Runs `ceremony` while cancelling it if the person closes the app's prompt.
fn cancellable<T>(prompt: &dyn Prompt, ceremony: impl FnOnce(*mut GUID) -> T) -> T {
    let mut id = unsafe { WebAuthNGetCancellationId() }.unwrap_or_default();
    let (done, watched) = (AtomicBool::new(false), id);
    std::thread::scope(|scope| {
        let watch = scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                if prompt.cancel().load(Ordering::Relaxed) {
                    let _ = unsafe { WebAuthNCancelCurrentOperation(&watched) };
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let result = ceremony(&mut id);
        done.store(true, Ordering::Relaxed);
        let _ = watch.join();
        result
    })
}

/// A credential list webauthn.dll reads, pointing into `ids`.
fn credentials(ids: &[Vec<u8>]) -> Vec<WEBAUTHN_CREDENTIAL> {
    ids.iter()
        .map(|id| WEBAUTHN_CREDENTIAL {
            dwVersion: WEBAUTHN_CREDENTIAL_CURRENT_VERSION,
            cbId: id.len() as u32,
            pbId: id.as_ptr().cast_mut(),
            pwszCredentialType: w!("public-key"),
        })
        .collect()
}

fn client_data(json: &[u8]) -> WEBAUTHN_CLIENT_DATA {
    WEBAUTHN_CLIENT_DATA {
        dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
        cbClientDataJSON: json.len() as u32,
        pbClientDataJSON: json.as_ptr().cast_mut(),
        pwszHashAlgId: WEBAUTHN_HASH_ALGORITHM_SHA_256,
    }
}

unsafe fn bytes(pointer: *const u8, length: u32) -> Vec<u8> {
    if pointer.is_null() {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(pointer, length as usize) }.to_vec()
    }
}

impl Authenticator for WebAuthn {
    fn make_credential(&self, request: &MakeCredential, prompt: &dyn Prompt) -> Result<Attestation, Error> {
        let (rp_id, rp_name) = (HSTRING::from(&request.rp_id), HSTRING::from(&request.rp_name));
        let (name, display_name) = (HSTRING::from(&request.user_name), HSTRING::from(&request.user_display_name));
        let rp = WEBAUTHN_RP_ENTITY_INFORMATION {
            dwVersion: WEBAUTHN_RP_ENTITY_INFORMATION_CURRENT_VERSION,
            pwszId: PCWSTR(rp_id.as_ptr()),
            pwszName: PCWSTR(rp_name.as_ptr()),
            pwszIcon: PCWSTR::null(),
        };
        let user = WEBAUTHN_USER_ENTITY_INFORMATION {
            dwVersion: WEBAUTHN_USER_ENTITY_INFORMATION_CURRENT_VERSION,
            cbId: request.user_id.len() as u32,
            pbId: request.user_id.as_ptr().cast_mut(),
            pwszName: PCWSTR(name.as_ptr()),
            pwszIcon: PCWSTR::null(),
            pwszDisplayName: PCWSTR(display_name.as_ptr()),
        };
        let mut algorithms: Vec<_> = request
            .algorithms
            .iter()
            .map(|&alg| WEBAUTHN_COSE_CREDENTIAL_PARAMETER {
                dwVersion: WEBAUTHN_COSE_CREDENTIAL_PARAMETER_CURRENT_VERSION,
                pwszCredentialType: w!("public-key"),
                lAlg: alg as i32,
            })
            .collect();
        let parameters = WEBAUTHN_COSE_CREDENTIAL_PARAMETERS {
            cCredentialParameters: algorithms.len() as u32,
            pCredentialParameters: algorithms.as_mut_ptr(),
        };
        let mut exclude = credentials(&request.exclude);
        let data = client_data(&request.client_data);
        prompt.touch();

        cancellable(prompt, |cancel| {
            let options = WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS {
                dwVersion: WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS_VERSION_3,
                dwTimeoutMilliseconds: request.timeout.as_millis().min(u32::MAX as u128) as u32,
                CredentialList: WEBAUTHN_CREDENTIALS {
                    cCredentials: exclude.len() as u32,
                    pCredentials: exclude.as_mut_ptr(),
                },
                dwAuthenticatorAttachment: WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM,
                dwUserVerificationRequirement: WEBAUTHN_USER_VERIFICATION_REQUIREMENT_PREFERRED,
                dwAttestationConveyancePreference: WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_NONE,
                pCancellationId: cancel,
                ..Default::default()
            };
            let made = unsafe {
                WebAuthNAuthenticatorMakeCredential(
                    GetForegroundWindow(),
                    &rp,
                    &user,
                    &parameters,
                    &data,
                    Some(&options),
                )
            }
            .map_err(failure)?;
            let attestation: &WEBAUTHN_CREDENTIAL_ATTESTATION = unsafe { &*made };
            let result = unsafe {
                Attestation {
                    attestation_object: bytes(attestation.pbAttestationObject, attestation.cbAttestationObject),
                    credential_id: bytes(attestation.pbCredentialId, attestation.cbCredentialId),
                }
            };
            unsafe { WebAuthNFreeCredentialAttestation(Some(made)) };
            Ok(result)
        })
    }

    fn get_assertion(&self, request: &GetAssertion, prompt: &dyn Prompt) -> Result<Assertion, Error> {
        let rp_id = HSTRING::from(&request.rp_id);
        let mut allow = credentials(&request.allow);
        let data = client_data(&request.client_data);
        prompt.touch();

        cancellable(prompt, |cancel| {
            let options = WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS {
                dwVersion: WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS_VERSION_3,
                dwTimeoutMilliseconds: request.timeout.as_millis().min(u32::MAX as u128) as u32,
                CredentialList: WEBAUTHN_CREDENTIALS {
                    cCredentials: allow.len() as u32,
                    pCredentials: allow.as_mut_ptr(),
                },
                dwAuthenticatorAttachment: WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM,
                dwUserVerificationRequirement: WEBAUTHN_USER_VERIFICATION_REQUIREMENT_PREFERRED,
                pCancellationId: cancel,
                ..Default::default()
            };
            let signed =
                unsafe { WebAuthNAuthenticatorGetAssertion(GetForegroundWindow(), &rp_id, &data, Some(&options)) }
                    .map_err(failure)?;
            let assertion: &WEBAUTHN_ASSERTION = unsafe { &*signed };
            let result = unsafe {
                Assertion {
                    credential_id: bytes(assertion.Credential.pbId, assertion.Credential.cbId),
                    authenticator_data: bytes(assertion.pbAuthenticatorData, assertion.cbAuthenticatorData),
                    signature: bytes(assertion.pbSignature, assertion.cbSignature),
                    user_handle: Some(bytes(assertion.pbUserId, assertion.cbUserId)).filter(|id| !id.is_empty()),
                }
            };
            unsafe { WebAuthNFreeAssertion(signed) };
            Ok(result)
        })
    }
}
