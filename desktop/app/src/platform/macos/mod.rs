// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::PathBuf;
use std::sync::Arc;

use core_foundation::base::TCFType;
use core_foundation::string::CFString;
use core_foundation_sys::string::CFStringRef;
use futures::future::BoxFuture;

use super::{Desktop, VideoSurface};
use crate::chrome::{ButtonLayout, Control};

mod cgl;
mod hid;
mod integration;
mod secrets;

pub struct Mac;

impl Desktop for Mac {
    fn audio_output() -> anyhow::Result<crate::music::output::Output> {
        crate::music::output::Output::open()
    }

    fn idle_inhibit(
        _window: Arc<iced_winit::winit::window::Window>,
        _runtime: tokio::runtime::Handle,
    ) -> Option<Box<dyn super::IdleInhibit>> {
        Some(Box::new(Inhibit(None)))
    }

    fn integration(
        arguments: Vec<String>,
        send: Arc<dyn Fn(super::integration::Command) + Send + Sync>,
    ) -> BoxFuture<'static, Result<Option<super::integration::Integration>, String>> {
        Box::pin(integration::start(arguments, send))
    }

    fn choose_image() -> BoxFuture<'static, Result<Option<PathBuf>, String>> {
        Box::pin(async {
            let file = rfd::AsyncFileDialog::new()
                .set_title("Choose artwork")
                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif"])
                .pick_file()
                .await;
            Ok(file.map(|file| file.path().to_owned()))
        })
    }

    fn choose_extension() -> BoxFuture<'static, Result<Option<PathBuf>, String>> {
        Box::pin(async {
            let file = rfd::AsyncFileDialog::new()
                .set_title("Choose an extension")
                .add_filter("Extensions", &["wasm"])
                .pick_file()
                .await;
            Ok(file.map(|file| file.path().to_owned()))
        })
    }

    fn save_file(name: String, title: String) -> BoxFuture<'static, Result<Option<PathBuf>, String>> {
        Box::pin(async move {
            let mut dialog = rfd::AsyncFileDialog::new().set_title(title).set_file_name(name);
            if let Some(downloads) = dirs::download_dir() {
                dialog = dialog.set_directory(downloads);
            }
            Ok(dialog.save_file().await.map(|file| file.path().to_owned()))
        })
    }

    fn secrets() -> crate::secrets::Store {
        Arc::new(secrets::MacSecrets::default())
    }

    fn authenticator() -> Option<Box<dyn crate::passkeys::Authenticator>> {
        Some(Box::new(crate::passkeys::Ctap2::new(hid::find)))
    }

    fn open_url(url: String) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async move {
            tokio::task::spawn_blocking(move || std::process::Command::new("/usr/bin/open").arg(url).status())
                .await
                .map_err(|_| "Couldn't open the link.".to_string())?
                .map_err(|_| "Couldn't open the link.".to_string())?
                .success()
                .then_some(())
                .ok_or_else(|| "Couldn't open the link.".into())
        })
    }

    fn utc_offset(at: i64) -> i64 {
        /// Darwin's `struct tm`.
        #[repr(C)]
        struct Tm {
            fields: [std::ffi::c_int; 9],
            gmtoff: std::ffi::c_long,
            zone: *const std::ffi::c_char,
        }
        unsafe extern "C" {
            fn localtime_r(time: *const i64, tm: *mut Tm) -> *mut Tm;
        }
        let mut tm = Tm { fields: [0; 9], gmtoff: 0, zone: std::ptr::null() };
        // SAFETY: localtime_r only writes the struct it's given.
        if unsafe { localtime_r(&at, &mut tm) }.is_null() { 0 } else { tm.gmtoff as i64 }
    }

    fn video(
        device: &wgpu::Device,
        mpv: &mpv::Mpv,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Box<dyn VideoSurface>, String> {
        let interop = cgl::Surfaces::new(device)?;
        super::video::Surface::start(device, mpv, wake, interop)
            .map(|surface| Box::new(surface) as Box<dyn VideoSurface>)
    }

    fn watch_button_layout(send: Box<dyn Fn(ButtonLayout) + Send + Sync>) -> BoxFuture<'static, ()> {
        send(ButtonLayout { left: vec![Control::Close, Control::Minimize, Control::Maximize], right: Vec::new() });
        Box::pin(async {})
    }

    fn watch_reduced_motion(send: Box<dyn Fn(bool) + Send + Sync>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            let mut last = None;
            loop {
                let reduced = objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
                if last != Some(reduced) {
                    last = Some(reduced);
                    send(reduced);
                }
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        })
    }
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(kind: CFStringRef, level: u32, name: CFStringRef, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

/// `kIOPMAssertionLevelOn`.
const ASSERTION_ON: u32 = 255;

/// Keeps the display awake while something plays, through a power assertion `pmset -g assertions`
/// lists.
struct Inhibit(Option<u32>);

impl super::IdleInhibit for Inhibit {
    fn set(&mut self, active: bool) {
        match (active, self.0) {
            (true, None) => {
                let kind = CFString::from_static_string("PreventUserIdleDisplaySleep");
                let name = CFString::from_static_string("Playing media in tinystream");
                let mut id = 0;
                let result = unsafe {
                    IOPMAssertionCreateWithName(
                        kind.as_concrete_TypeRef(),
                        ASSERTION_ON,
                        name.as_concrete_TypeRef(),
                        &mut id,
                    )
                };
                if result == 0 {
                    self.0 = Some(id);
                } else {
                    tracing::debug!("can't keep the display on while playing ({result:#x})");
                }
            },
            (false, Some(id)) => {
                unsafe { IOPMAssertionRelease(id) };
                self.0 = None;
            },
            _ => {},
        }
    }
}

impl Drop for Inhibit {
    fn drop(&mut self) {
        super::IdleInhibit::set(self, false);
    }
}
