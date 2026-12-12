// SPDX-License-Identifier: AGPL-3.0-or-later

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;

use futures::future::BoxFuture;
use windows::Win32::Foundation::{CloseHandle, HANDLE, SYSTEMTIME};
use windows::Win32::System::Power::{
    POWER_REQUEST_TYPE, PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired,
    PowerSetRequest,
};
use windows::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, GetTimeZoneInformationForYear, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    TIME_ZONE_INFORMATION,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{HSTRING, PWSTR, w};

use super::{Desktop, VideoSurface};

mod integration;
mod secrets;
mod webauthn;
mod wgl;

pub struct Windows;

/// Closes a handle Windows gave out.
pub fn close_handle(handle: *mut c_void) {
    unsafe {
        let _ = CloseHandle(HANDLE(handle));
    }
}

impl Desktop for Windows {
    /// Undecorated windows lose the shadow and Snap layouts otherwise.
    fn window_settings() -> iced_core::window::settings::PlatformSpecific {
        iced_core::window::settings::PlatformSpecific { undecorated_shadow: true, ..Default::default() }
    }

    fn audio_output() -> anyhow::Result<crate::music::output::Output> {
        crate::music::output::Output::open()
    }

    fn idle_inhibit(
        _window: Arc<iced_winit::winit::window::Window>,
        _runtime: tokio::runtime::Handle,
    ) -> Option<Box<dyn super::IdleInhibit>> {
        Inhibit::new().map(|inhibit| Box::new(inhibit) as Box<dyn super::IdleInhibit>)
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
        Arc::new(secrets::WindowsSecrets::default())
    }

    fn authenticator() -> Option<Box<dyn crate::passkeys::Authenticator>> {
        webauthn::WebAuthn::new().map(|api| Box::new(api) as Box<dyn crate::passkeys::Authenticator>)
    }

    fn open_url(url: String) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let opened = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
                // Anything above 32 is success, by ShellExecute's old convention.
                (opened.0 as usize > 32).then_some(()).ok_or_else(|| "Couldn't open the link.".to_string())
            })
            .await
            .map_err(|_| "Couldn't open the link.".to_string())?
        })
    }

    fn request_adapter(
        instance: &wgpu::Instance,
        surface: &wgpu::Surface<'_>,
        preference: wgpu::PowerPreference,
    ) -> Option<wgpu::Adapter> {
        // Video only reaches wgpu through Vulkan, so a Vulkan adapter wins over a DX12 one that
        // wgpu might rank higher; DX12 is left for machines without a Vulkan driver.
        let adapters = futures::executor::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
        let rank = |adapter: &wgpu::Adapter| match (adapter.get_info().device_type, preference) {
            (wgpu::DeviceType::DiscreteGpu, wgpu::PowerPreference::HighPerformance)
            | (wgpu::DeviceType::IntegratedGpu, wgpu::PowerPreference::LowPower) => 0,
            (wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu, _) => 1,
            _ => 2,
        };
        adapters.into_iter().filter(|adapter| adapter.is_surface_supported(surface)).min_by_key(rank)
    }

    fn request_device(
        adapter: &wgpu::Adapter,
        descriptor: &wgpu::DeviceDescriptor<'_>,
    ) -> Option<(wgpu::Device, wgpu::Queue)> {
        super::vulkan::request_device(adapter, descriptor)
    }

    fn utc_offset(at: i64) -> i64 {
        // FILETIMEs count 100 ns from 1601.
        const EPOCH: i64 = 11_644_473_600;
        let ticks = (at + EPOCH) * 10_000_000;
        let utc =
            windows::Win32::Foundation::FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let (mut utc_time, mut local_time) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        let mut local = windows::Win32::Foundation::FILETIME::default();
        let converted = unsafe {
            // The year's own rules, so dates from before a daylight saving change stay right.
            let mut zone = TIME_ZONE_INFORMATION::default();
            FileTimeToSystemTime(&utc, &mut utc_time).is_ok()
                && GetTimeZoneInformationForYear(utc_time.wYear, None, &mut zone).is_ok()
                && SystemTimeToTzSpecificLocalTime(Some(&zone), &utc_time, &mut local_time).is_ok()
                && SystemTimeToFileTime(&local_time, &mut local).is_ok()
        };
        if !converted {
            return 0;
        }
        let local = (local.dwHighDateTime as i64) << 32 | local.dwLowDateTime as i64;
        (local - ticks) / 10_000_000
    }

    fn video(
        device: &wgpu::Device,
        mpv: &mpv::Mpv,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Box<dyn VideoSurface>, String> {
        let interop = super::vulkan::Shared::<wgl::Wgl>::new(device)?;
        super::video::Surface::start(device, mpv, wake, interop)
            .map(|surface| Box::new(surface) as Box<dyn VideoSurface>)
    }

    fn watch_reduced_motion(send: Box<dyn Fn(bool) + Send + Sync>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            let mut last = None;
            loop {
                let mut animations = windows::core::BOOL(1);
                let read = unsafe {
                    SystemParametersInfoW(
                        SPI_GETCLIENTAREAANIMATION,
                        0,
                        Some((&raw mut animations).cast()),
                        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                    )
                };
                let reduced = read.is_ok() && !animations.as_bool();
                if last != Some(reduced) {
                    last = Some(reduced);
                    send(reduced);
                }
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        })
    }
}

/// Keeps the display on while something plays, through a power request Windows lists in
/// `powercfg /requests`.
struct Inhibit {
    request: HANDLE,
    /// Which of `KINDS` are set, so a failed call is retried without counting a request twice.
    active: [bool; 2],
}

// SAFETY: a power request handle can be used from any thread.
unsafe impl Send for Inhibit {}

const KINDS: [POWER_REQUEST_TYPE; 2] = [PowerRequestDisplayRequired, PowerRequestSystemRequired];

impl Inhibit {
    fn new() -> Option<Self> {
        let mut reason: Vec<u16> = "Playing media in tinystream".encode_utf16().chain([0]).collect();
        let context = REASON_CONTEXT {
            Version: 0,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(reason.as_mut_ptr()) },
        };
        match unsafe { PowerCreateRequest(&context) } {
            Ok(request) => Some(Self { request, active: [false; 2] }),
            Err(error) => {
                tracing::warn!("can't keep the display on while playing: {error}");
                None
            },
        }
    }
}

impl super::IdleInhibit for Inhibit {
    fn set(&mut self, active: bool) {
        for (kind, set) in KINDS.into_iter().zip(&mut self.active) {
            if *set == active {
                continue;
            }
            let result = unsafe {
                if active { PowerSetRequest(self.request, kind) } else { PowerClearRequest(self.request, kind) }
            };
            match result {
                Ok(()) => *set = active,
                Err(error) => tracing::debug!("power request {kind:?}: {error}"),
            }
        }
    }
}

impl Drop for Inhibit {
    fn drop(&mut self) {
        super::IdleInhibit::set(self, false);
        close_handle(self.request.0);
    }
}
