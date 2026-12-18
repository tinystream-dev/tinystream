// SPDX-License-Identifier: AGPL-3.0-or-later

//! Security keys through `webauthn.dll`, the only way Windows lets apps reach them. Windows shows
//! its own prompts for the PIN and the touch, so the app's only says to follow them. It's loaded
//! when first used, so Windows builds without it (and Wine) still start, only without passkeys.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_CANCELLED, HMODULE, HWND, NTE_USER_CANCELLED};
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
    WEBAUTHN_USER_VERIFICATION_REQUIREMENT_PREFERRED, WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::{GUID, HRESULT, HSTRING, PCSTR, PCWSTR, s, w};

use crate::passkeys::{Assertion, Attestation, Authenticator, Error, GetAssertion, MakeCredential, Prompt};

/// The parts of webauthn.dll the app calls.
struct Api {
    make_credential: unsafe extern "system" fn(
        HWND,
        *const WEBAUTHN_RP_ENTITY_INFORMATION,
        *const WEBAUTHN_USER_ENTITY_INFORMATION,
        *const WEBAUTHN_COSE_CREDENTIAL_PARAMETERS,
        *const WEBAUTHN_CLIENT_DATA,
        *const WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS,
        *mut *mut WEBAUTHN_CREDENTIAL_ATTESTATION,
    ) -> HRESULT,
    get_assertion: unsafe extern "system" fn(
        HWND,
        PCWSTR,
        *const WEBAUTHN_CLIENT_DATA,
        *const WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS,
        *mut *mut WEBAUTHN_ASSERTION,
    ) -> HRESULT,
    free_attestation: unsafe extern "system" fn(*mut WEBAUTHN_CREDENTIAL_ATTESTATION),
    free_assertion: unsafe extern "system" fn(*mut WEBAUTHN_ASSERTION),
    cancellation_id: unsafe extern "system" fn(*mut GUID) -> HRESULT,
    cancel: unsafe extern "system" fn(*const GUID) -> HRESULT,
    error_name: unsafe extern "system" fn(HRESULT) -> PCWSTR,
}

impl Api {
    fn get() -> Option<&'static Api> {
        static API: OnceLock<Option<Api>> = OnceLock::new();
        API.get_or_init(|| {
            let api = unsafe { Api::load() };
            if api.is_none() {
                tracing::info!("webauthn.dll isn't available, so security keys aren't either");
            }
            api
        })
        .as_ref()
    }

    unsafe fn load() -> Option<Api> {
        let dll = unsafe { LoadLibraryExW(w!("webauthn.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
        unsafe {
            Some(Api {
                make_credential: symbol(dll, s!("WebAuthNAuthenticatorMakeCredential"))?,
                get_assertion: symbol(dll, s!("WebAuthNAuthenticatorGetAssertion"))?,
                free_attestation: symbol(dll, s!("WebAuthNFreeCredentialAttestation"))?,
                free_assertion: symbol(dll, s!("WebAuthNFreeAssertion"))?,
                cancellation_id: symbol(dll, s!("WebAuthNGetCancellationId"))?,
                cancel: symbol(dll, s!("WebAuthNCancelCurrentOperation"))?,
                error_name: symbol(dll, s!("WebAuthNGetErrorName"))?,
            })
        }
    }
}

/// `name` from `dll`, as the function pointer type `F`.
unsafe fn symbol<F: Copy>(dll: HMODULE, name: PCSTR) -> Option<F> {
    let address = unsafe { GetProcAddress(dll, name) }?;
    assert_eq!(size_of::<F>(), size_of_val(&address));
    Some(unsafe { std::mem::transmute_copy(&address) })
}

pub struct WebAuthn(&'static Api);

impl WebAuthn {
    pub fn new() -> Option<WebAuthn> {
        Api::get().map(WebAuthn)
    }
}

/// Windows' error, as the person should see it.
fn failure(api: &Api, code: HRESULT) -> Error {
    if code == NTE_USER_CANCELLED || code == ERROR_CANCELLED.to_hresult() {
        return Error::Cancelled;
    }
    let name = unsafe { (api.error_name)(code) };
    let name = if name.is_null() { String::new() } else { unsafe { name.to_string() }.unwrap_or_default() };
    tracing::warn!("webauthn.dll: {name} ({code:?})");
    Error::Failed(format!("Windows couldn't use the security key ({name})."))
}

/// Runs `ceremony` while cancelling it if the person closes the app's prompt, before or after
/// Windows' own prompt opens.
fn cancellable<T>(
    api: &Api,
    prompt: &dyn Prompt,
    ceremony: impl FnOnce(*mut GUID) -> Result<T, Error>,
) -> Result<T, Error> {
    if prompt.cancel().load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    let mut id = GUID::default();
    let _ = unsafe { (api.cancellation_id)(&mut id) };
    let (done, watched) = (AtomicBool::new(false), id);
    std::thread::scope(|scope| {
        let watch = scope.spawn(|| {
            // Cancelling before the operation exists does nothing, so it's repeated until it ends.
            while !done.load(Ordering::Relaxed) {
                if prompt.cancel().load(Ordering::Relaxed) {
                    let _ = unsafe { (api.cancel)(&watched) };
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

        let api = self.0;
        cancellable(api, prompt, |cancel| {
            let options = WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS {
                dwVersion: WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS_VERSION_3,
                dwTimeoutMilliseconds: request.timeout.as_millis().min(u32::MAX as u128) as u32,
                CredentialList: WEBAUTHN_CREDENTIALS {
                    cCredentials: exclude.len() as u32,
                    pCredentials: exclude.as_mut_ptr(),
                },
                dwAuthenticatorAttachment: WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM,
                dwUserVerificationRequirement: if request.require_verification {
                    WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED
                } else {
                    WEBAUTHN_USER_VERIFICATION_REQUIREMENT_PREFERRED
                },
                dwAttestationConveyancePreference: WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_NONE,
                pCancellationId: cancel,
                ..Default::default()
            };
            let mut made = std::ptr::null_mut();
            let code = unsafe {
                (api.make_credential)(GetForegroundWindow(), &rp, &user, &parameters, &data, &options, &mut made)
            };
            if code.is_err() || made.is_null() {
                return Err(failure(api, code));
            }
            let attestation: &WEBAUTHN_CREDENTIAL_ATTESTATION = unsafe { &*made };
            let result = unsafe {
                Attestation {
                    attestation_object: bytes(attestation.pbAttestationObject, attestation.cbAttestationObject),
                    credential_id: bytes(attestation.pbCredentialId, attestation.cbCredentialId),
                }
            };
            unsafe { (api.free_attestation)(made) };
            Ok(result)
        })
    }

    fn get_assertion(&self, request: &GetAssertion, prompt: &dyn Prompt) -> Result<Assertion, Error> {
        let rp_id = HSTRING::from(&request.rp_id);
        let mut allow = credentials(&request.allow);
        let data = client_data(&request.client_data);
        prompt.touch();

        let api = self.0;
        cancellable(api, prompt, |cancel| {
            let options = WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS {
                dwVersion: WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS_VERSION_3,
                dwTimeoutMilliseconds: request.timeout.as_millis().min(u32::MAX as u128) as u32,
                CredentialList: WEBAUTHN_CREDENTIALS {
                    cCredentials: allow.len() as u32,
                    pCredentials: allow.as_mut_ptr(),
                },
                dwAuthenticatorAttachment: WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM,
                dwUserVerificationRequirement: if request.require_verification {
                    WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED
                } else {
                    WEBAUTHN_USER_VERIFICATION_REQUIREMENT_PREFERRED
                },
                pCancellationId: cancel,
                ..Default::default()
            };
            let mut signed = std::ptr::null_mut();
            let code = unsafe {
                (api.get_assertion)(GetForegroundWindow(), PCWSTR(rp_id.as_ptr()), &data, &options, &mut signed)
            };
            if code.is_err() || signed.is_null() {
                return Err(failure(api, code));
            }
            let assertion: &WEBAUTHN_ASSERTION = unsafe { &*signed };
            let result = unsafe {
                Assertion {
                    credential_id: bytes(assertion.Credential.pbId, assertion.Credential.cbId),
                    authenticator_data: bytes(assertion.pbAuthenticatorData, assertion.cbAuthenticatorData),
                    signature: bytes(assertion.pbSignature, assertion.cbSignature),
                    user_handle: Some(bytes(assertion.pbUserId, assertion.cbUserId)).filter(|id| !id.is_empty()),
                }
            };
            unsafe { (api.free_assertion)(signed) };
            Ok(result)
        })
    }
}
