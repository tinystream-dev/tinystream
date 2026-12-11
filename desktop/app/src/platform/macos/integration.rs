// SPDX-License-Identifier: AGPL-3.0-or-later

//! macOS' Now Playing and media keys, a menu bar item while music plays, notifications, and
//! `tinystream://` links. macOS keeps a bundled app to one instance by itself and hands it links
//! as Apple events, so there's nothing to hand over between launches.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplicationDidBecomeActiveNotification, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSArray, NSBundle, NSData, NSDictionary, NSError, NSNotification,
    NSNotificationCenter, NSNumber, NSString,
};
use objc2_media_player::{
    MPChangePlaybackPositionCommandEvent, MPChangePlaybackRateCommandEvent, MPMediaItemArtwork,
    MPMediaItemPropertyAlbumTitle, MPMediaItemPropertyArtist, MPMediaItemPropertyArtwork,
    MPMediaItemPropertyPlaybackDuration, MPMediaItemPropertyTitle, MPNowPlayingInfoCenter, MPNowPlayingInfoMediaType,
    MPNowPlayingInfoPropertyElapsedPlaybackTime, MPNowPlayingInfoPropertyMediaType,
    MPNowPlayingInfoPropertyPlaybackRate, MPNowPlayingPlaybackState, MPRemoteCommand, MPRemoteCommandCenter,
    MPRemoteCommandEvent, MPRemoteCommandHandlerStatus, MPSkipIntervalCommandEvent,
};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use tokio::sync::{mpsc, watch};

use crate::platform::integration::{Command, Integration, Media, Notification};

type Sender = Arc<dyn Fn(Command) + Send + Sync>;
/// What a remote command asks the app to do, if it can.
type Handler = Box<dyn Fn(&MPRemoteCommandEvent) -> Option<Command>>;

const SKIP: f64 = 10.0;
/// `'GURL'`, both the event class and ID of a link to open.
const GET_URL: u32 = u32::from_be_bytes(*b"GURL");
/// `keyDirectObject`, `'----'`.
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

define_class!(
    /// Receives the menu bar menu's choices and links macOS asks the app to open.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TinystreamShell"]
    #[ivars = Sender]
    struct Shell;

    impl Shell {
        #[unsafe(method(choose:))]
        fn choose(&self, item: &NSMenuItem) {
            let command = match item.tag() {
                1 => Command::Toggle,
                2 => Command::Previous,
                3 => Command::Next,
                4 => Command::Show,
                5 => Command::Quit,
                _ => return,
            };
            (self.ivars())(command);
        }

        #[unsafe(method(openURL:withReplyEvent:))]
        fn open_url(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let link: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT] };
            if let Some(link) = link.and_then(|link| link.stringValue()) {
                (self.ivars())(Command::Open(vec![link.to_string()]));
            }
        }
    }

    unsafe impl NSObjectProtocol for Shell {}
);

impl Shell {
    fn new(mtm: MainThreadMarker, send: Sender) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(send);
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    /// Shows notifications while the app is in front too, and opens what a clicked one links to.
    #[unsafe(super(NSObject))]
    #[name = "TinystreamNotifications"]
    #[ivars = Sender]
    struct Notifications;

    unsafe impl NSObjectProtocol for Notifications {}

    unsafe impl UNUserNotificationCenterDelegate for Notifications {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            handler.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            handler: &block2::DynBlock<dyn Fn()>,
        ) {
            let identifier = response.notification().request().identifier().to_string();
            let link = identifier.split_once(' ').map_or("", |(_, link)| link).to_owned();
            (self.ivars())(Command::Notification(link));
            handler.call(());
        }
    }
);

impl Notifications {
    fn new(send: Sender) -> Retained<Self> {
        let this = Self::alloc().set_ivars(send);
        unsafe { msg_send![super(this), init] }
    }
}

/// What lives on the main thread: the menu bar item and the objects macOS only holds weakly.
struct Main {
    shell: Retained<Shell>,
    item: Option<Retained<NSStatusItem>>,
    send: Sender,
    _observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
    _notifications: Option<Retained<Notifications>>,
    _commands: Vec<Retained<AnyObject>>,
}

thread_local! {
    static MAIN: RefCell<Option<Main>> = const { RefCell::new(None) };
}

pub async fn start(_arguments: Vec<String>, send: Sender) -> Result<Option<Integration>, String> {
    let mtm = MainThreadMarker::new().ok_or("desktop services must start on the main thread")?;
    let track = Arc::new(Mutex::new(String::new()));
    let shell = Shell::new(mtm, send.clone());

    // A link that launched the app arrives once it has finished launching, after this.
    let events = NSAppleEventManager::sharedAppleEventManager();
    let _: () = unsafe {
        msg_send![&*events, setEventHandler: &*shell, andSelector: sel!(openURL:withReplyEvent:),
            forEventClass: GET_URL, andEventID: GET_URL]
    };

    // Clicking the Dock icon brings back a window hidden to the menu bar.
    let reopen = send.clone();
    let observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidBecomeActiveNotification),
            None,
            None,
            &RcBlock::new(move |_: NonNull<NSNotification>| reopen(Command::Show)),
        )
    };

    let notifications = bundled().then(|| {
        let delegate = Notifications::new(send.clone());
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &RcBlock::new(|granted: Bool, _: *mut NSError| {
                if !granted.as_bool() {
                    tracing::info!("notifications aren't allowed");
                }
            }),
        );
        delegate
    });
    if notifications.is_none() {
        tracing::info!("not running from tinystream.app, so there are no notifications");
    }

    let commands = remote_commands(send.clone(), track.clone());
    MAIN.with_borrow_mut(|main| {
        *main = Some(Main {
            shell,
            item: None,
            send: send.clone(),
            _observer: observer,
            _notifications: notifications,
            _commands: commands,
        })
    });

    let (media, state) = watch::channel(Media::default());
    let (notifications, inbox) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        futures::future::join(media_loop(state, track), notifications_loop(inbox)).await;
    });
    Ok(Some(Integration { media, notifications, task }))
}

/// Whether the app runs from its bundle, which notifications need.
fn bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

/// Wires the media keys, Control Center and the Touch Bar to `send`.
fn remote_commands(send: Sender, track: Arc<Mutex<String>>) -> Vec<Retained<AnyObject>> {
    let center = unsafe { MPRemoteCommandCenter::sharedCommandCenter() };
    let mut targets = Vec::new();
    let mut add = |command: Retained<MPRemoteCommand>, handler: Handler| {
        let send = send.clone();
        let block =
            RcBlock::new(move |event: NonNull<MPRemoteCommandEvent>| match handler(unsafe { event.as_ref() }) {
                Some(command) => {
                    send(command);
                    MPRemoteCommandHandlerStatus::Success
                },
                None => MPRemoteCommandHandlerStatus::CommandFailed,
            });
        unsafe {
            command.setEnabled(true);
            targets.push(command.addTargetWithHandler(&block));
        }
    };
    unsafe {
        add(center.playCommand(), Box::new(|_| Some(Command::Play)));
        add(center.pauseCommand(), Box::new(|_| Some(Command::Pause)));
        add(center.stopCommand(), Box::new(|_| Some(Command::Stop)));
        add(center.togglePlayPauseCommand(), Box::new(|_| Some(Command::Toggle)));
        add(center.nextTrackCommand(), Box::new(|_| Some(Command::Next)));
        add(center.previousTrackCommand(), Box::new(|_| Some(Command::Previous)));
        let forward = center.skipForwardCommand();
        let backward = center.skipBackwardCommand();
        let interval = NSArray::from_retained_slice(&[NSNumber::new_f64(SKIP)]);
        forward.setPreferredIntervals(&interval);
        backward.setPreferredIntervals(&interval);
        let skip = |sign: f64| -> Handler {
            Box::new(move |event| {
                let event = &*(event as *const MPRemoteCommandEvent as *const MPSkipIntervalCommandEvent);
                Some(Command::Seek(sign * event.interval()))
            })
        };
        add(Retained::into_super(forward), skip(1.0));
        add(Retained::into_super(backward), skip(-1.0));
        add(
            Retained::into_super(center.changePlaybackPositionCommand()),
            Box::new(move |event| {
                let event = &*(event as *const MPRemoteCommandEvent as *const MPChangePlaybackPositionCommandEvent);
                let track = track.lock().unwrap().clone();
                (!track.is_empty()).then(|| Command::Position(track, event.positionTime()))
            }),
        );
        add(
            Retained::into_super(center.changePlaybackRateCommand()),
            Box::new(|event| {
                let event = &*(event as *const MPRemoteCommandEvent as *const MPChangePlaybackRateCommandEvent);
                Some(Command::Rate(event.playbackRate() as f64))
            }),
        );
    }
    targets
}

async fn media_loop(mut state: watch::Receiver<Media>, track: Arc<Mutex<String>>) {
    let mut previous = Media::default();
    // macOS moves the elapsed time on by itself from the rate, so it's only sent on changes.
    let mut timeline_at = f64::NAN;
    let mut art: Option<(String, Option<Vec<u8>>)> = None;
    loop {
        let current = state.borrow_and_update().clone();
        if current.art != art.as_ref().map_or("", |(url, _)| url.as_str()) {
            let bytes = artwork(&current.art).await;
            art = Some((current.art.clone(), bytes));
        }
        let timeline = current.discontinuities != previous.discontinuities
            || current.playing != previous.playing
            || current.track != previous.track
            || current.rate != previous.rate
            || (current.position - timeline_at).abs() >= 5.0
            // Paused, the timeline stands still, so any move is a seek.
            || (!current.playing && current.position != previous.position)
            || timeline_at.is_nan();
        if timeline {
            timeline_at = current.position;
        }
        // The position moves on its own while playing, which neither the menu nor the rest of
        // Now Playing needs to hear about between the timeline's updates.
        let changed = Media { position: 0.0, ..current.clone() } != Media { position: 0.0, ..previous.clone() };
        if timeline || changed {
            let (media, image) = (current.clone(), art.as_ref().and_then(|(_, bytes)| bytes.clone()));
            let track = track.clone();
            DispatchQueue::main().exec_async(move || {
                // SAFETY: the main queue runs on the main thread.
                let mtm = unsafe { MainThreadMarker::new_unchecked() };
                now_playing(&media, image.as_deref());
                // Control Center offers only what can happen, as the menu bar's menu does.
                unsafe {
                    let center = MPRemoteCommandCenter::sharedCommandCenter();
                    center.nextTrackCommand().setEnabled(media.next);
                    center.previousTrackCommand().setEnabled(media.previous);
                }
                // A seek from Now Playing is for the track it shows.
                track.lock().unwrap().clone_from(&media.track);
                if changed {
                    menu_bar(mtm, &media);
                }
            });
        }
        previous = current;
        if state.changed().await.is_err() {
            return;
        }
    }
}

async fn artwork(url: &str) -> Option<Vec<u8>> {
    let url = url::Url::parse(url).ok()?;
    if url.scheme() == "file" {
        return tokio::fs::read(url.to_file_path().ok()?).await.ok();
    }
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    // A host that stalls mid-picture can't hold back what's playing for longer than this.
    let fetch = async { crate::images::body(reqwest::get(url).await.ok()?.error_for_status().ok()?).await };
    tokio::time::timeout(Duration::from_secs(10), fetch).await.ok()?
}

fn now_playing(media: &Media, art: Option<&[u8]>) {
    let center = unsafe { MPNowPlayingInfoCenter::defaultCenter() };
    if media.track.is_empty() {
        unsafe {
            center.setNowPlayingInfo(None);
            center.setPlaybackState(MPNowPlayingPlaybackState::Stopped);
        }
        return;
    }
    let music = media.track.contains("/music/");
    let text = |value: &str| NSString::from_str(value);
    let length = if media.seek && media.length.is_finite() { media.length.max(0.0) } else { 0.0 };
    let rate =
        if media.playing { if media.rate.is_finite() && media.rate > 0.0 { media.rate } else { 1.0 } } else { 0.0 };
    let kind = if music { MPNowPlayingInfoMediaType::Audio } else { MPNowPlayingInfoMediaType::Video };
    let mut keys: Vec<&NSString> = Vec::new();
    let mut values: Vec<Retained<NSObject>> = Vec::new();
    let number = |value: f64| Retained::into_super(Retained::into_super(NSNumber::new_f64(value)));
    unsafe {
        keys.extend([
            MPMediaItemPropertyTitle,
            MPMediaItemPropertyArtist,
            MPMediaItemPropertyPlaybackDuration,
            MPNowPlayingInfoPropertyElapsedPlaybackTime,
            MPNowPlayingInfoPropertyPlaybackRate,
            MPNowPlayingInfoPropertyMediaType,
        ]);
        values.extend([
            Retained::into_super(text(&media.title)),
            Retained::into_super(text(&media.artist)),
            number(length),
            number(media.position.clamp(0.0, length.max(media.position))),
            number(rate),
            Retained::into_super(Retained::into_super(NSNumber::new_usize(kind.0))),
        ]);
        if music {
            keys.push(MPMediaItemPropertyAlbumTitle);
            values.push(Retained::into_super(text(&media.album)));
        }
        let image = art.and_then(|bytes| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(bytes)));
        if let Some(image) = image {
            let size = image.size();
            let artwork = MPMediaItemArtwork::initWithBoundsSize_requestHandler(
                MPMediaItemArtwork::alloc(),
                size,
                &RcBlock::new(move |_: CGSize| NonNull::from(&*image)),
            );
            keys.push(MPMediaItemPropertyArtwork);
            values.push(Retained::into_super(artwork));
        }
        let values: Vec<&AnyObject> = values.iter().map(|value| -> &AnyObject { value }).collect();
        let info = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &values);
        center.setNowPlayingInfo(Some(&info));
        center.setPlaybackState(if media.playing {
            MPNowPlayingPlaybackState::Playing
        } else {
            MPNowPlayingPlaybackState::Paused
        });
    }
}

/// Shows the menu bar item while the person wants one, its menu following what's playing.
fn menu_bar(mtm: MainThreadMarker, media: &Media) {
    MAIN.with_borrow_mut(|main| {
        let Some(main) = main else { return };
        if !media.tray {
            if let Some(item) = main.item.take() {
                NSStatusBar::systemStatusBar().removeStatusItem(&item);
                (main.send)(Command::Tray(false));
            }
            return;
        }
        // Closing the window hides it to the menu bar only once the item is there to bring it back.
        if main.item.is_none() {
            (main.send)(Command::Tray(true));
        }
        let item = main.item.get_or_insert_with(|| {
            let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
            if let Some(button) = item.button(mtm) {
                let symbol = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str("play.circle"),
                    Some(&NSString::from_str("tinystream")),
                );
                match symbol {
                    Some(image) => {
                        image.setTemplate(true);
                        button.setImage(Some(&image));
                    },
                    None => button.setTitle(&NSString::from_str("tinystream")),
                }
            }
            item
        });
        let tip =
            if media.title.is_empty() { "tinystream".to_owned() } else { format!("{} — tinystream", media.title) };
        if let Some(button) = item.button(mtm) {
            button.setToolTip(Some(&NSString::from_str(&tip)));
        }

        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let entry = |title: &str, tag: isize, enabled: bool| {
            let entry = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    Some(sel!(choose:)),
                    &NSString::new(),
                )
            };
            let target: &AnyObject = &main.shell;
            unsafe { entry.setTarget(Some(target)) };
            entry.setTag(tag);
            entry.setEnabled(enabled);
            menu.addItem(&entry);
        };
        entry(if media.title.is_empty() { "Nothing playing" } else { &media.title }, 0, false);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        entry(if media.playing { "Pause" } else { "Play" }, 1, !media.track.is_empty());
        entry("Previous", 2, media.previous);
        entry("Next", 3, media.next);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        entry("Show tinystream", 4, true);
        entry("Quit", 5, true);
        item.setMenu(Some(&menu));
    });
}

async fn notifications_loop(mut inbox: mpsc::UnboundedReceiver<Notification>) {
    if !bundled() {
        return;
    }
    let mut count = 0u64;
    while let Some(notification) = inbox.recv().await {
        count += 1;
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&notification.title));
        content.setBody(&NSString::from_str(&notification.body));
        // The link rides in the identifier, which comes back when the notification is clicked.
        let identifier = NSString::from_str(&format!("{count} {}", notification.link));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&identifier, &content, None);
        UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(
            &request,
            Some(&RcBlock::new(|error: *mut NSError| {
                if let Some(error) = unsafe { error.as_ref() } {
                    tracing::debug!("desktop notification failed: {}", error.localizedDescription());
                }
            })),
        );
    }
}
