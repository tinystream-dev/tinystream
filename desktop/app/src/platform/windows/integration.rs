// SPDX-License-Identifier: AGPL-3.0-or-later

//! Windows' desktop services: one instance at a time (a second launch hands its arguments over a
//! named pipe), `cobia://` links, the media controls Windows shows over its volume flyout and
//! lock screen, a tray icon and toast notifications.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};
use tokio::sync::{mpsc, watch};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::StorageFile;
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::Foundation::{ERROR_PIPE_BUSY, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    SetCurrentProcessExplicitAppUserModelID, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, HICON, ICONINFO, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, RegisterClassW,
    RegisterWindowMessageW, SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage,
    WINDOW_EX_STYLE, WM_APP, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::platform::integration::{Command, Integration, Media, Notification};

const APP: &str = "org.getcobia.app";
type Sender = Arc<dyn Fn(Command) + Send + Sync>;

/// How far fast forward and rewind go, in seconds.
const SKIP: f64 = 10.0;

/// The tray icon's messages to the window.
const TRAY: u32 = WM_APP + 1;
/// Asks the window to show or hide the tray icon, after `media.tray` changed.
const TRAY_CHANGED: u32 = WM_APP + 2;

/// What the shell thread's window reads from the rest of the app.
struct Shell {
    send: Sender,
    media: Mutex<Media>,
    icon: HICON,
    shown: Mutex<bool>,
    taskbar_created: u32,
}

// SAFETY: the icon handle is only used by the shell thread, which owns the window.
unsafe impl Send for Shell {}
unsafe impl Sync for Shell {}

static SHELL: OnceLock<Shell> = OnceLock::new();

pub async fn start(arguments: Vec<String>, send: Sender) -> Result<Option<Integration>, String> {
    let pipe = pipe_name();
    let server = match ServerOptions::new().first_pipe_instance(true).create(&pipe) {
        Ok(server) => server,
        Err(_) => {
            hand_over(&pipe, arguments).await.map_err(|error| format!("Cobia is already open: {error}"))?;
            return Ok(None);
        },
    };

    if let Err(error) = tokio::task::spawn_blocking(register).await.map_err(|e| e.to_string())? {
        tracing::warn!("can't register Cobia with Windows: {error}");
    }

    let (media, state) = watch::channel(Media::default());
    let (notifications, inbox) = mpsc::unbounded_channel();
    let (window, opened) = std::sync::mpsc::sync_channel(1);
    let thread_send = send.clone();
    std::thread::Builder::new()
        .name("shell".into())
        .spawn(move || shell(thread_send, window))
        .map_err(|error| error.to_string())?;
    let window = opened.recv().map_err(|_| "the shell thread stopped".to_string())??;

    let controls = media_controls(HWND(window as *mut _), send.clone())
        .inspect_err(|error| tracing::warn!("no media controls: {error}"))
        .ok();
    let task = tokio::spawn(async move {
        let instances = serve(server, pipe, send.clone());
        let changes = media_loop(window, controls, state);
        let notices = notifications_loop(inbox, send);
        futures::future::join3(instances, changes, notices).await;
    });
    Ok(Some(Integration { media, notifications, task }))
}

fn pipe_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    format!(r"\\.\pipe\{APP}-{user}")
}

/// Gives a running instance this launch's arguments.
async fn hand_over(pipe: &str, arguments: Vec<String>) -> std::io::Result<()> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut client = loop {
        match ClientOptions::new().open(pipe) {
            Ok(client) => break client,
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {},
            Err(error) => return Err(error),
        }
        if tokio::time::Instant::now() > deadline {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    client.write_all(&serde_json::to_vec(&arguments)?).await?;
    client.shutdown().await
}

/// Takes the arguments of every later launch.
async fn serve(mut server: tokio::net::windows::named_pipe::NamedPipeServer, pipe: String, send: Sender) {
    loop {
        if server.connect().await.is_err() {
            return;
        }
        let Ok(next) = ServerOptions::new().create(&pipe) else { return };
        let mut connected = std::mem::replace(&mut server, next);
        let send = send.clone();
        tokio::spawn(async move {
            let mut bytes = Vec::new();
            let read = tokio::time::timeout(Duration::from_secs(5), connected.read_to_end(&mut bytes)).await;
            if let Ok(Ok(_)) = read
                && let Ok(arguments) = serde_json::from_slice::<Vec<String>>(&bytes)
            {
                send(Command::Open(arguments));
            }
        });
    }
}

/// Tells Windows how to open `cobia://` links and what to call the app's notifications.
fn register() -> windows::core::Result<()> {
    let exe = std::env::current_exe()
        .map_err(|_| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, "can't find the app"))?;
    let exe = exe.display().to_string();
    let set = |key: &str, name: Option<&str>, value: &str| -> windows::core::Result<()> {
        let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let name = name.map(HSTRING::from);
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(key),
                name.as_ref().map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr())),
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                (value.len() * 2) as u32,
            )
        }
        .ok()
    };
    let scheme = r"Software\Classes\cobia";
    set(scheme, None, "URL:cobia")?;
    set(scheme, Some("URL Protocol"), "")?;
    set(&format!(r"{scheme}\DefaultIcon"), None, &format!("\"{exe}\",0"))?;
    set(&format!(r"{scheme}\shell\open\command"), None, &format!("\"{exe}\" \"%1\""))?;

    let id = format!(r"Software\Classes\AppUserModelId\{APP}");
    set(&id, Some("DisplayName"), "Cobia")?;
    if let Some(dir) = crate::paths::cache_dir()
        && std::fs::create_dir_all(&dir).is_ok()
        && std::fs::write(dir.join("icon.png"), include_bytes!("../../../resources/tray.png")).is_ok()
    {
        set(&id, Some("IconUri"), &dir.join("icon.png").display().to_string())?;
    }
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP)) }
}

/// Runs the hidden window that owns the tray icon, until the process ends.
/// Sends the window's handle back as a number, which can cross threads.
fn shell(send: Sender, opened: std::sync::mpsc::SyncSender<Result<isize, String>>) {
    let window = (|| {
        let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
        let class = w!("cobia-shell");
        let description = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        unsafe { RegisterClassW(&description) };
        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        let _ = SHELL.set(Shell {
            send,
            media: Mutex::default(),
            icon: icon().unwrap_or_default(),
            shown: Mutex::new(false),
            taskbar_created,
        });
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                w!("Cobia"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }
        .map(|window| window.0 as isize)
        .map_err(|e| e.to_string())
    })();
    let ok = window.is_ok();
    let _ = opened.send(window);
    if !ok {
        return;
    }
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// The tray icon, from the same picture the Linux tray uses.
fn icon() -> Option<HICON> {
    let image = image::load_from_memory(include_bytes!("../../../resources/tray.png")).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width as i32,
        // Negative: rows from the top, like the image's.
        biHeight: -(height as i32),
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    unsafe {
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (width * height * 4) as usize);
        for (out, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(image.pixels()) {
            // Premultiplied BGRA.
            let alpha = pixel[3] as u16;
            let scale = |channel: u8| (channel as u16 * alpha / 255) as u8;
            out.copy_from_slice(&[scale(pixel[2]), scale(pixel[1]), scale(pixel[0]), pixel[3]]);
        }
        let mask = CreateBitmap(width as i32, height as i32, 1, 1, None);
        let icon =
            CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon.ok()
    }
}

fn tray_data(window: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: SHELL.get().map(|shell| shell.icon).unwrap_or_default(),
        ..Default::default()
    };
    let title = SHELL.get().map(|shell| shell.media.lock().unwrap().title.clone()).unwrap_or_default();
    let tip = if title.is_empty() { "Cobia".to_string() } else { format!("{title} — Cobia") };
    for (out, unit) in data.szTip.iter_mut().zip(tip.encode_utf16().take(127)) {
        *out = unit;
    }
    data
}

/// Shows the tray icon while the person wants one, keeping its tooltip on what's playing.
fn sync_tray(window: HWND, again: bool) {
    let Some(shell) = SHELL.get() else { return };
    let wanted = shell.media.lock().unwrap().tray;
    let mut shown = shell.shown.lock().unwrap();
    let data = tray_data(window);
    unsafe {
        match (wanted, *shown && !again) {
            (true, false) => {
                // Without the icon, closing the window mustn't leave the app unreachable.
                *shown = Shell_NotifyIconW(NIM_ADD, &data).as_bool();
                (shell.send)(Command::Tray(*shown));
            },
            (true, true) => {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
            },
            (false, _) if *shown => {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                *shown = false;
                (shell.send)(Command::Tray(false));
            },
            _ => {},
        }
    }
}

fn menu(window: HWND) {
    let Some(shell) = SHELL.get() else { return };
    let media = shell.media.lock().unwrap().clone();
    let label = |text: &str| HSTRING::from(text);
    let title = if media.title.is_empty() { label("Nothing playing") } else { label(&media.title) };
    let enabled = |on: bool| if on { MF_STRING } else { MF_STRING | MF_GRAYED };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 1, &title);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let toggle = if media.playing { label("Pause") } else { label("Play") };
        let _ = AppendMenuW(menu, enabled(!media.track.is_empty()), 2, &toggle);
        let _ = AppendMenuW(menu, enabled(media.previous), 3, w!("Previous"));
        let _ = AppendMenuW(menu, enabled(media.next), 4, w!("Next"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, 5, w!("Show cobia"));
        let _ = AppendMenuW(menu, MF_STRING, 6, w!("Quit"));
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        // Without this, the menu stays open when the person clicks elsewhere.
        let _ = SetForegroundWindow(window);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, cursor.x, cursor.y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        let command = match chosen.0 {
            2 => Command::Toggle,
            3 => Command::Previous,
            4 => Command::Next,
            5 => Command::Show,
            6 => Command::Quit,
            _ => return,
        };
        (shell.send)(command);
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(shell) = SHELL.get() else { return unsafe { DefWindowProcW(window, message, w, l) } };
    match message {
        TRAY => match l.0 as u32 {
            WM_LBUTTONUP => (shell.send)(Command::ToggleWindow),
            WM_RBUTTONUP => menu(window),
            _ => {},
        },
        TRAY_CHANGED => sync_tray(window, false),
        // Explorer restarted and forgot every tray icon.
        message if message == shell.taskbar_created => sync_tray(window, true),
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    LRESULT(0)
}

fn media_controls(window: HWND, send: Sender) -> windows::core::Result<SystemMediaTransportControls> {
    let interop = windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(window) }?;
    controls.SetIsEnabled(false)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsStopEnabled(true)?;
    let buttons = send.clone();
    controls.ButtonPressed(&TypedEventHandler::<
        SystemMediaTransportControls,
        windows::Media::SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_, args| {
        let args = args.ok()?;
        let command = match args.Button()? {
            SystemMediaTransportControlsButton::Play => Command::Play,
            SystemMediaTransportControlsButton::Pause => Command::Pause,
            SystemMediaTransportControlsButton::Stop => Command::Stop,
            SystemMediaTransportControlsButton::Next => Command::Next,
            SystemMediaTransportControlsButton::Previous => Command::Previous,
            SystemMediaTransportControlsButton::FastForward => Command::Seek(SKIP),
            SystemMediaTransportControlsButton::Rewind => Command::Seek(-SKIP),
            _ => return Ok(()),
        };
        buttons(command);
        Ok(())
    }))?;
    let seeks = send.clone();
    controls.PlaybackPositionChangeRequested(&TypedEventHandler::<
        SystemMediaTransportControls,
        windows::Media::PlaybackPositionChangeRequestedEventArgs,
    >::new(move |_, args| {
        let args = args.ok()?;
        let position = Duration::from(args.RequestedPlaybackPosition()?).as_secs_f64();
        let track = SHELL.get().map(|shell| shell.media.lock().unwrap().track.clone()).unwrap_or_default();
        seeks(Command::Position(track, position));
        Ok(())
    }))?;
    controls.PlaybackRateChangeRequested(&TypedEventHandler::<
        SystemMediaTransportControls,
        windows::Media::PlaybackRateChangeRequestedEventArgs,
    >::new(move |_, args| {
        let args = args.ok()?;
        send(Command::Rate(args.RequestedPlaybackRate()?));
        Ok(())
    }))?;
    Ok(controls)
}

fn span(seconds: f64) -> TimeSpan {
    let ticks = Duration::try_from_secs_f64(seconds).map_or(0, |duration| duration.as_nanos() / 100);
    TimeSpan { Duration: ticks.min(i64::MAX as u128) as i64 }
}

fn cover_art(art: &str) -> Option<RandomAccessStreamReference> {
    let url = url::Url::parse(art).ok()?;
    let result = match url.scheme() {
        "file" => {
            let path = url.to_file_path().ok()?;
            StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
                .and_then(|load| load.join())
                .and_then(|file| RandomAccessStreamReference::CreateFromFile(&file))
        },
        "http" | "https" => Uri::CreateUri(&HSTRING::from(url.as_str()))
            .and_then(|uri| RandomAccessStreamReference::CreateFromUri(&uri)),
        _ => return None,
    };
    result.inspect_err(|error| tracing::debug!("media controls cover art: {error}")).ok()
}

async fn media_loop(window: isize, controls: Option<SystemMediaTransportControls>, mut state: watch::Receiver<Media>) {
    let mut previous = Media::default();
    // What Windows was last told, kept apart from `previous` so a failed update is sent again;
    // none after a failure, when what Windows shows isn't known.
    let mut applied = Some(Media::default());
    // Windows doesn't move the timeline on by itself, so it's refreshed every few seconds.
    let mut timeline_at = f64::NAN;
    loop {
        let current = state.borrow_and_update().clone();
        if let Some(shell) = SHELL.get() {
            *shell.media.lock().unwrap() = current.clone();
        }
        if current.tray != previous.tray || current.title != previous.title {
            unsafe {
                let _ = PostMessageW(Some(HWND(window as *mut _)), TRAY_CHANGED, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(controls) = &controls {
            let timeline = applied.as_ref().is_none_or(|applied| {
                current.discontinuities != applied.discontinuities
                    || current.playing != applied.playing
                    || current.track != applied.track
                    || current.rate != applied.rate
            }) || (current.position - timeline_at).abs() >= 5.0
                || timeline_at.is_nan();
            match update_controls(controls, &current, applied.as_ref(), timeline) {
                Ok(()) => {
                    if timeline {
                        timeline_at = current.position;
                    }
                    applied = Some(current.clone());
                },
                Err(error) => {
                    tracing::debug!("media controls: {error}");
                    applied = None;
                    timeline_at = f64::NAN;
                },
            }
        }
        previous = current;
        // A failed update is tried again after a while, even if nothing else changes.
        let changed = state.changed();
        let result = if applied.is_none() {
            match tokio::time::timeout(Duration::from_secs(5), changed).await {
                Ok(result) => result,
                Err(_) => Ok(()),
            }
        } else {
            changed.await
        };
        if result.is_err() {
            return;
        }
    }
}

fn update_controls(
    controls: &SystemMediaTransportControls,
    current: &Media,
    previous: Option<&Media>,
    timeline: bool,
) -> windows::core::Result<()> {
    let updater = controls.DisplayUpdater()?;
    if current.track.is_empty() {
        if previous.is_none_or(|previous| !previous.track.is_empty()) {
            controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
            updater.ClearAll()?;
            updater.Update()?;
            controls.SetIsEnabled(false)?;
        }
        return Ok(());
    }
    controls.SetIsEnabled(true)?;
    controls.SetPlaybackStatus(if current.playing {
        MediaPlaybackStatus::Playing
    } else {
        MediaPlaybackStatus::Paused
    })?;
    controls.SetIsNextEnabled(current.next)?;
    controls.SetIsPreviousEnabled(current.previous)?;
    controls.SetIsFastForwardEnabled(current.seek)?;
    controls.SetIsRewindEnabled(current.seek)?;
    if current.rate.is_finite() && current.rate > 0.0 {
        controls.SetPlaybackRate(current.rate)?;
    }

    if previous.is_none_or(|previous| {
        current.track != previous.track
            || current.title != previous.title
            || current.artist != previous.artist
            || current.album != previous.album
            || current.art != previous.art
    }) {
        if current.track.contains("/music/") {
            updater.SetType(MediaPlaybackType::Music)?;
            let music = updater.MusicProperties()?;
            music.SetTitle(&HSTRING::from(&current.title))?;
            music.SetArtist(&HSTRING::from(&current.artist))?;
            music.SetAlbumTitle(&HSTRING::from(&current.album))?;
        } else {
            updater.SetType(MediaPlaybackType::Video)?;
            let video = updater.VideoProperties()?;
            video.SetTitle(&HSTRING::from(&current.title))?;
            video.SetSubtitle(&HSTRING::from(&current.artist))?;
        }
        let art = cover_art(&current.art);
        if let Err(error) = updater.SetThumbnail(art.as_ref()) {
            tracing::debug!("media controls thumbnail: {error}");
            let _ = updater.SetThumbnail(None);
        }
        updater.Update()?;
    }

    if timeline {
        let properties = SystemMediaTransportControlsTimelineProperties::new()?;
        let length = if current.seek && current.length.is_finite() { current.length.max(0.0) } else { 0.0 };
        properties.SetStartTime(span(0.0))?;
        properties.SetEndTime(span(length))?;
        properties.SetMinSeekTime(span(0.0))?;
        properties.SetMaxSeekTime(span(length))?;
        properties.SetPosition(span(current.position.min(length.max(current.position))))?;
        controls.UpdateTimelineProperties(&properties)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_timeline_durations_are_zero() {
        for seconds in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -1.0, f64::MAX] {
            assert_eq!(span(seconds).Duration, 0);
        }
        assert_eq!(span(1.25).Duration, 12_500_000);
    }

    #[test]
    fn missing_cached_cover_is_optional() {
        let cache = crate::test_support::Directory::new("smtc");
        let art = url::Url::from_file_path(cache.0.join("missing.png")).unwrap();
        assert!(cover_art(art.as_str()).is_none());
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

async fn notifications_loop(mut inbox: mpsc::UnboundedReceiver<Notification>, send: Sender) {
    let notifier = match ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP)) {
        Ok(notifier) => notifier,
        Err(error) => {
            tracing::warn!("no desktop notifications: {error}");
            return;
        },
    };
    while let Some(notification) = inbox.recv().await {
        let shown = (|| -> windows::core::Result<()> {
            let xml = XmlDocument::new()?;
            xml.LoadXml(&HSTRING::from(format!(
                "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
                escape(&notification.title),
                escape(&notification.body),
            )))?;
            let toast = ToastNotification::CreateToastNotification(&xml)?;
            let (send, link) = (send.clone(), notification.link);
            toast.Activated(&TypedEventHandler::<ToastNotification, windows::core::IInspectable>::new(
                move |_, _| {
                    send(Command::Notification(link.clone()));
                    Ok(())
                },
            ))?;
            notifier.Show(&toast)
        })();
        if let Err(error) = shown {
            tracing::debug!("desktop notification failed: {error}");
        }
    }
}
