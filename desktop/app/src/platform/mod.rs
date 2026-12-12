// SPDX-License-Identifier: AGPL-3.0-or-later

//! What differs between desktops. Each platform implements [`Desktop`]; Linux, Windows and macOS
//! exist so far, and every other platform gets the defaults.

use std::sync::Arc;

use futures::future::BoxFuture;
use iced_wgpu::wgpu;

use crate::chrome::ButtonLayout;

pub mod integration;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod video;
#[cfg(any(target_os = "linux", windows))]
mod vulkan;
#[cfg(windows)]
mod windows;

pub trait IdleInhibit {
    fn set(&mut self, active: bool);
}

pub trait Desktop {
    fn audio_output() -> anyhow::Result<crate::music::output::Output> {
        anyhow::bail!("Music output is not available on this platform yet")
    }

    fn idle_inhibit(
        _window: Arc<iced_winit::winit::window::Window>,
        _runtime: tokio::runtime::Handle,
    ) -> Option<Box<dyn IdleInhibit>> {
        None
    }

    fn integration(
        _arguments: Vec<String>,
        _send: std::sync::Arc<dyn Fn(integration::Command) + Send + Sync>,
    ) -> BoxFuture<'static, Result<Option<integration::Integration>, String>> {
        Box::pin(async { Err("Desktop services are unavailable on this platform.".into()) })
    }

    fn secrets() -> crate::secrets::Store;

    /// What the main window needs on this platform alone.
    fn window_settings() -> iced_core::window::settings::PlatformSpecific {
        Default::default()
    }

    /// Reaches security keys for passkeys, or `None` where nothing can yet.
    fn authenticator() -> Option<Box<dyn crate::passkeys::Authenticator>> {
        None
    }

    fn choose_image() -> BoxFuture<'static, Result<Option<std::path::PathBuf>, String>> {
        Box::pin(async { Err("Choosing artwork is not supported on this platform.".into()) })
    }

    /// Asks for an extension's `.wasm`; `None` when the person cancelled.
    fn choose_extension() -> BoxFuture<'static, Result<Option<std::path::PathBuf>, String>> {
        Box::pin(async { Err("Choosing files is not supported on this platform.".into()) })
    }

    /// Asks where to save a file called `name`; `None` when the person cancelled.
    fn save_file(_name: String, _title: String) -> BoxFuture<'static, Result<Option<std::path::PathBuf>, String>> {
        Box::pin(async { Err("Saving files is not supported on this platform.".into()) })
    }

    fn picture_in_picture_attributes() -> iced_winit::winit::window::WindowAttributes {
        pip_attributes()
    }

    fn picture_in_picture_opened() {}

    /// Playback activity transitions, including detached video. OS integration (#92) owns the
    /// idle-inhibition guard; pausing, ending, leaving or exiting releases it.
    fn video_activity(_playing: bool) {}

    fn open_url(_url: String) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Err("Opening links is not supported on this platform.".into()) })
    }

    /// Picks the GPU adapter, or leaves it to wgpu's defaults with `None`.
    fn request_adapter(
        _instance: &wgpu::Instance,
        _surface: &wgpu::Surface<'_>,
        _preference: wgpu::PowerPreference,
    ) -> Option<wgpu::Adapter> {
        None
    }

    /// Opens the GPU device, or leaves it to wgpu's defaults with `None`.
    fn request_device(
        _adapter: &wgpu::Adapter,
        _descriptor: &wgpu::DeviceDescriptor<'_>,
    ) -> Option<(wgpu::Device, wgpu::Queue)> {
        None
    }

    /// How far local time is ahead of UTC at Unix time `at`, in seconds.
    fn utc_offset(_at: i64) -> i64 {
        0
    }

    /// Draws `mpv`'s video on `device`, calling `wake` from another thread whenever a frame is
    /// ready.
    fn video(
        _device: &wgpu::Device,
        _mpv: &mpv::Mpv,
        _wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Box<dyn VideoSurface>, String> {
        Err("Video can't be shown on this platform yet.".into())
    }

    /// Follows the desktop's window button layout, calling `send` now and whenever it changes.
    fn watch_button_layout(_send: Box<dyn Fn(ButtonLayout) + Send + Sync>) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }

    /// Follows whether the desktop asks for less motion, calling `send` now and whenever it
    /// changes.
    fn watch_reduced_motion(_send: Box<dyn Fn(bool) + Send + Sync>) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }
}

/// mpv's video, drawn into textures wgpu samples without copying them (Windows would share D3D11
/// handles, macOS IOSurfaces).
pub trait VideoSurface: Send + Sync {
    /// Asks for frames `width` by `height` physical pixels from now on.
    fn resize(&self, width: u32, height: u32);

    /// Replaces the text overlay without reloading or seeking the video.
    fn subtitles(&self, _document: Option<Arc<crate::player::subtitles::Document>>) {}

    fn subtitle_frame(&self, frame: SubtitleFrame);

    /// The newest finished frame. It's not drawn into again until a newer one has been taken.
    fn frame(&self) -> Option<VideoFrame>;

    /// Says the frame taken last has reached the screen, for mpv's timing.
    fn presented(&self);

    /// Why video can't be drawn, once that's known.
    fn failure(&self) -> Option<String>;
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SubtitleFrame {
    pub paused: bool,
    pub time: Option<f64>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub margins: [i32; 4],
}

#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub texture: wgpu::Texture,
    /// Counts up with each frame mpv renders.
    pub id: u64,
    pub subtitles: Option<Arc<tinystream_subtitle_renderer::Frame>>,
}

#[cfg(target_os = "linux")]
pub type Current = linux::Linux;

#[cfg(windows)]
pub type Current = windows::Windows;

#[cfg(target_os = "macos")]
pub type Current = macos::Mac;

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub type Current = Fallback;

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub struct Fallback;

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
impl Desktop for Fallback {
    fn secrets() -> crate::secrets::Store {
        std::sync::Arc::new(UnavailableSecrets)
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
struct UnavailableSecrets;

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
impl crate::secrets::Secrets for UnavailableSecrets {
    fn get(&self, _: u64) -> BoxFuture<'_, anyhow::Result<crate::secrets::Stored>> {
        Box::pin(async { anyhow::bail!("Credential storage is not supported on this platform.") })
    }

    fn set(&self, _: u64, _: Option<crate::api::Token>) -> BoxFuture<'_, anyhow::Result<bool>> {
        Box::pin(async { anyhow::bail!("Credential storage is not supported on this platform.") })
    }
}

fn pip_attributes() -> iced_winit::winit::window::WindowAttributes {
    use iced_winit::winit::dpi::LogicalSize;
    use iced_winit::winit::window::{Window, WindowLevel};
    Window::default_attributes()
        .with_title("Picture in picture — tinystream")
        .with_inner_size(LogicalSize::new(480.0, 270.0))
        .with_min_inner_size(LogicalSize::new(240.0, 135.0))
        .with_decorations(false)
        .with_window_level(WindowLevel::AlwaysOnTop)
}
