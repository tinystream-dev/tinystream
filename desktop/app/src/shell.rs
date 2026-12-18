// SPDX-License-Identifier: AGPL-3.0-or-later

//! The web's desktop layout (`web/src/components/Shell.tsx`): a 240 px sidebar beside a single
//! scrolling page, with dialogs over both. Focus screens take the whole window.

use std::time::Instant;

use iced_core::Length::Fill;
use iced_core::{Alignment, Border, Padding, Theme, Vector};
use iced_widget::{
    Column, Element, Row, Widget, center_x, column, container, mouse_area, opaque, responsive, row, scrollable, space,
    stack,
};

use crate::app::{App, Message, Overlay, SCROLL};
use crate::chrome::{DRAG_STRIP, PILL_BOTTOM, PILL_INSET, Side};
use crate::keys;
use crate::route::Route;
use crate::ui::Look;
use crate::ui::controls::{banner, divider, icon_button, menu_item, panel};
use crate::ui::effects::{Entrance, enter, page_transition, veil};
use crate::ui::icon::{Icon, icon};
use crate::ui::layout::{PAGE_PADDING, empty, page as page_column};
use crate::ui::logo::logo;
use crate::ui::media::avatar;
use crate::ui::popover::{Align, Place, Sheet, popover};
use crate::ui::pressable::{Appearance, Status, pressable};
use crate::ui::squircle::Paint;
use crate::ui::text::{self as type_, MEDIUM, SEMIBOLD, inherit, text, truncate};

pub const SEARCH: &str = "search";

/// How wide the sidebar is (`w-60`).
pub const SIDEBAR_WIDTH: f32 = 240.0;

/// How far below the floating window controls a page's header starts.
const CONTROLS_GAP: f32 = 10.0;

/// The pages the sidebar and the command palette can go to before anything is loaded from a server.
const PAGES: &[(&str, Route, &str, Icon)] = &[
    ("Home", Route::Home, "G H", Icon::House),
    ("Clips", Route::Clips, "G X", Icon::Scissors),
    ("Calendar", Route::Calendar, "G C", Icon::CalendarDays),
    ("Add media", Route::Discover, "G A", Icon::Plus),
    ("Downloads", Route::Downloads, "G D", Icon::ArrowDownToLine),
    ("Wanted", Route::Wanted, "G W", Icon::ListTodo),
    ("Requests", Route::Requests, "G R", Icon::Inbox),
    ("Settings", Route::Settings, "G S", Icon::Settings),
];

pub fn view(app: &App) -> Element<'_, Message> {
    let screen = screen(app);
    let screen = if app.music.current().is_some()
        && !app.music.player.suspended
        && !app.music.player.dismissed
        && !app.music.fullscreen
        && !(matches!(app.history.current().route, Route::Listen(_)) && app.music.room_code.is_some())
    {
        let generation = app.session.generation;
        let pill = crate::music::pill(&app.music, &app.session.look()).map(move |m| Message::Music(generation, m));
        iced_widget::Stack::with_children([
            screen,
            container(pill).align_bottom(Fill).center_x(Fill).padding(20).boxed(),
        ])
        .width(Fill)
        .height(Fill)
        .boxed()
    } else {
        screen
    };
    if app.toasts.is_empty() {
        return screen;
    }
    let look = app.session.look();
    iced_widget::Stack::with_children([screen, crate::ui::overlay::toasts(&app.toasts, Message::DismissToast, &look)])
        .width(Fill)
        .height(Fill)
        .boxed()
}

fn screen(app: &App) -> Element<'_, Message> {
    if app.music.fullscreen && !app.music.player.suspended && !app.music.player.dismissed {
        let look = app.session.look();
        let generation = app.session.generation;
        let content = crate::music::now_playing(&app.music, &look).map(move |m| Message::Music(generation, m)).boxed();
        return chrome(app, content, true, &look);
    }
    if let Some(viewer) = &app.local_video {
        let look = app.session.look();
        let left = app.chrome.pill_clearance(Side::Left);
        let left_inset = if left > 0.0 { left + 12.0 } else { 20.0 };
        return chrome(app, viewer.view(left_inset, &look).map(Message::LocalVideo).boxed(), true, &look);
    }
    if let Some(gallery) = &app.gallery {
        let look = gallery.look(app.reduce_motion);
        return chrome(app, gallery.view(&look).map(Message::Gallery).boxed(), true, &look);
    }
    let look = app.session.look();
    if let Some(player) = crate::clips::view::expanded(app, &look) {
        return chrome(app, player, true, &look);
    }
    let route = &app.history.current().route;
    // Guests join rooms without signing in, as on web.
    let in_room = (matches!(route, Route::Together(_)) && app.together.is_some())
        || (matches!(route, Route::Listen(_)) && app.music.room_code.is_some());
    let signed_in = app.session.screen == crate::session::Screen::Ready || in_room;
    let focus = route.is_focus() || (matches!(route, Route::Read(_)) && app.books.focused) || !signed_in;

    let base: Element<'_, Message> = if !signed_in {
        app.session.view()
    } else if focus {
        page(app, &look)
    } else {
        let line = look.line;
        row![
            sidebar(app, route, &look),
            container(space().width(1).height(Fill))
                .style(move |_| container::Style { background: Some(line.into()), ..container::Style::default() }),
            page(app, &look)
        ]
        .boxed()
    };
    let base = chrome(app, base, focus, &look);
    let layer = if let Some(link) = &app.unknown_link {
        use crate::ui::controls::button;
        let mut actions = row![
            button("Cancel", &look).on_press(Message::LinkChoice(0)).boxed(),
            button("Add server", &look).primary().on_press(Message::LinkChoice(1)).boxed()
        ]
        .spacing(8);
        if crate::together::link(link).is_some()
            || url::Url::parse(link)
                .ok()
                .and_then(|u| Route::parse(u.path()))
                .is_some_and(|r| matches!(r, Route::Listen(_)))
        {
            actions = actions.push(button("Join as guest", &look).on_press(Message::LinkChoice(2)).boxed());
        }
        let host = url::Url::parse(link).map(|url| url.authority().to_owned()).unwrap_or_default();
        let content = column![
            text("Open a server link", type_::XL, look.ink),
            text(format!("{host} isn't in your saved servers."), type_::SM, look.ink_3),
            actions
        ]
        .spacing(16);
        Some((
            iced_widget::center(panel(container(content).padding(24), 24.0, &look).width(480)).boxed(),
            Message::LinkChoice(0),
        ))
    } else if signed_in
        && let Some(server) = app.session.removing.and_then(|id| app.session.config.servers.iter().find(|s| s.id == id))
    {
        Some((app.session.confirm_remove(server, &look), Message::Session(crate::session::Message::AskRemove(None))))
    } else {
        None
    };
    crate::ui::modal::optional(base, layer)
}

/// Everything around the screen: the canvas under it, the window's controls and resize edges
/// over it, and whatever overlay is open.
fn chrome<'a>(app: &'a App, base: Element<'a, Message>, focus: bool, look: &Look) -> Element<'a, Message> {
    let canvas = look.canvas;
    let mut layers = vec![];
    // Wherever a focus screen leaves its top band free, that band moves the window too.
    if focus {
        layers.push(app.chrome.drag_area(space().width(Fill).height(PILL_BOTTOM), Message::Chrome));
    }
    layers.push(
        container(base)
            .style(move |_| container::Style { background: Some(canvas.into()), ..container::Style::default() })
            .width(Fill)
            .height(Fill)
            .boxed(),
    );
    if focus {
        layers.push(app.chrome.drag_area(space().width(Fill).height(DRAG_STRIP), Message::Chrome));
    }
    // Over the player, the window's controls come and go with its own.
    let alpha = app
        .player
        .as_ref()
        .filter(|player| {
            matches!(app.history.current().route, Route::Watch(..) | Route::Together(_))
                && !player.pip
                && player.clipping.is_none()
        })
        .map_or(1.0, |player| if look.reduce_motion { f32::from(player.show_chrome()) } else { player.chrome_alpha() });
    let hidden = alpha == 0.0;
    if !hidden && let Some(pill) = app.chrome.pill(Side::Right, look, alpha) {
        layers.push(
            container(pill.map(Message::Chrome))
                .align_right(Fill)
                .padding(Padding { top: PILL_INSET, right: PILL_INSET, ..Padding::ZERO })
                .boxed(),
        );
    }
    if focus
        && !hidden
        && let Some(pill) = app.chrome.pill(Side::Left, look, alpha)
    {
        layers.push(
            container(pill.map(Message::Chrome))
                .padding(Padding { top: PILL_INSET, left: PILL_INSET, ..Padding::ZERO })
                .boxed(),
        );
    }
    layers.push(app.chrome.edges().map(Message::Chrome).boxed());
    let base = iced_widget::Stack::with_children(layers).width(Fill).height(Fill).boxed();
    crate::ui::modal::optional(base, layer(app, focus, look))
}

/// The dialog or overlay over the screen, if one is open, and what closes it. While the sidebar is
/// there, its popovers grow out of their buttons instead.
fn layer<'a>(app: &'a App, focus: bool, look: &Look) -> Option<(Element<'a, Message>, Message)> {
    if let Some(dialog) = crate::browsing::dialog(app, look) {
        return Some((dialog, Message::Browsing(app.session.generation, crate::browsing::Message::Dialog(None))));
    }
    if let Some(dialog) = crate::music::dialog(&app.music, look) {
        let generation = app.session.generation;
        return Some((
            dialog.map(move |m| Message::Music(generation, m)).boxed(),
            Message::Music(generation, crate::music::Message::Dialog(None)),
        ));
    }
    if let Some(dialog) = crate::clips::view::dialog(app, look) {
        let close = match app.clips.open.as_ref().filter(|open| open.confirm) {
            Some(_) => Message::Clips(app.session.generation, crate::clips::Message::Confirm(false)),
            None => Message::Clips(app.session.generation, crate::clips::Message::Close),
        };
        return Some((dialog, close));
    }
    if app.gallery.is_none()
        && let Some(overlay) = app.overlay
        && (focus || !matches!(overlay, Overlay::Notifications | Overlay::Account))
    {
        return Some((self::overlay(app, overlay, look), Message::Overlay(None)));
    }
    None
}

fn sidebar<'a>(app: &'a App, route: &Route, look: &Look) -> Element<'a, Message> {
    let l = *look;
    let notifications = app.overlay == Some(Overlay::Notifications);
    let bell = stack![
        icon_button(
            Icon::Bell,
            "Notifications",
            Some(Message::Overlay((!notifications).then_some(Overlay::Notifications))),
            look
        ),
        if app.browsing.unread() > 0 {
            container(
                container(text(
                    if app.browsing.unread() > 9 { "9+".into() } else { app.browsing.unread().to_string() },
                    type_::Size { px: 9.0, line: 14.0 },
                    look.canvas,
                ))
                .center(14)
                .style(move |_| container::Style {
                    background: Some(l.ink.into()),
                    border: Border::default().rounded(8),
                    ..Default::default()
                }),
            )
            .align_right(32)
            .boxed()
        } else {
            space().boxed()
        }
    ];
    let bell = popover(
        bell.boxed(),
        notifications && app.gallery.is_none(),
        move || crate::browsing::notification_list(app, &l),
        crate::browsing::NOTIFICATIONS,
        Place::Below(Align::End),
        Message::Overlay(None),
        look,
    );
    let brand = row![logo(20.0, look), space().width(Fill), bell].spacing(10).align_y(Alignment::Center);

    let brand_row =
        container(brand).height(36).align_y(Alignment::Center).padding(Padding { left: 10.0, ..Padding::ZERO });
    let header: Element<'_, Message> = match app.chrome.controls(Side::Left, look) {
        Some(controls) => column![
            app.chrome.drag_area(
                container(controls.map(Message::Chrome)).width(Fill).padding(Padding { bottom: 6.0, ..Padding::ZERO }),
                Message::Chrome,
            ),
            app.chrome.drag_area(brand_row, Message::Chrome),
        ]
        .boxed(),
        None => app.chrome.drag_area(brand_row, Message::Chrome),
    };

    let search = pressable(
        row![
            icon(Icon::Search, 16.0),
            inherit("Search", type_::SM).width(Fill),
            text(keys::label::SEARCH_HINT, type_::XS2, look.ink_3),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        9.0,
        look,
        move |status| Appearance {
            paint: Paint { fill: Some(l.panel), edge: true, ..Paint::NONE },
            ink: if matches!(status, Status::Hovered | Status::Pressed) { l.ink_2 } else { l.ink_3 },
        },
    )
    .width(Fill)
    .height(32)
    .padding([0, 10])
    .on_press(Message::Overlay(Some(Overlay::Search)));

    let mut nav = column![nav_link("Home", Icon::House, Route::Home, route, look)].spacing(2);
    if app.browsing.data(&crate::browsing::Key::Shell).and_then(|d| d.server.as_ref()).is_some_and(|s| s.clips) {
        nav = nav.push(nav_link("Clips", Icon::Scissors, Route::Clips, route, look));
    }
    if app.downloads.any() || app.session.offline {
        nav = nav.push(nav_link("Downloaded", Icon::HardDriveDownload, Route::Offline, route, look));
    }
    if app.browsing.features() {
        nav = nav.push(
            container(text("Shows", type_::XS, look.ink_3))
                .padding(Padding { top: 20.0, bottom: 4.0, left: 10.0, ..Padding::ZERO })
                .boxed(),
        );
        for (label, to, glyph) in [
            ("Calendar", Route::Calendar, Icon::CalendarDays),
            ("Add media", Route::Discover, Icon::Plus),
            ("Requests", Route::Requests, Icon::Inbox),
            ("Downloads", Route::Downloads, Icon::ArrowDownToLine),
            ("Wanted", Route::Wanted, Icon::ListTodo),
        ] {
            if crate::browsing::allowed(&app.browsing, &to) {
                nav = nav.push(nav_link(
                    if to == Route::Discover && !app.browsing.can().manage_shows && !app.browsing.can().downloads {
                        "Request media"
                    } else {
                        label
                    },
                    glyph,
                    to,
                    route,
                    look,
                ));
            }
        }
    }
    if !app.browsing.libraries().is_empty() {
        nav = nav.push(
            container(text("Libraries", type_::XS, look.ink_3))
                .padding(Padding { top: 20.0, bottom: 4.0, left: 10.0, ..Padding::ZERO })
                .boxed(),
        );
    }
    for library in app.browsing.libraries() {
        nav = nav.push(nav_link(
            &library.name,
            if library.kind == "BOOKS" {
                Icon::BookOpen
            } else if library.kind == "MUSIC" {
                Icon::Music
            } else {
                Icon::Clapperboard
            },
            Route::Library(library.name.clone()),
            route,
            look,
        ));
    }

    let user = app.session.config.active().and_then(|server| server.user.as_ref());
    let name = user.map_or("Signed out", |u| u.username.as_str());
    let picture = user.and_then(|u| u.avatar.as_deref()).and_then(|path| app.session.images.get(path));
    let open = app.overlay == Some(Overlay::Account);
    let account = pressable(
        row![
            avatar(name, picture, 24.0, None, look),
            truncate(name, type_::SM, look.ink_2).width(Fill),
            icon(Icon::Ellipsis, 16.0).color(look.ink_3),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        10.0,
        look,
        move |status| Appearance {
            paint: Paint {
                fill: (open || matches!(status, Status::Hovered | Status::Pressed)).then_some(l.hover),
                ..Paint::NONE
            },
            ink: l.ink_2,
        },
    )
    .width(Fill)
    .height(40)
    .padding([0, 8])
    .on_press(Message::Overlay(if open { None } else { Some(Overlay::Account) }));
    let account = popover(
        account.boxed(),
        open && app.gallery.is_none(),
        move || account_items(app, &l),
        ACCOUNT,
        Place::Above(Align::Start),
        Message::Overlay(None),
        look,
    );

    let raised = look.raised.scale_alpha(0.6);
    container(
        column![
            header,
            container(search).padding(Padding { top: 6.0, bottom: 12.0, ..Padding::ZERO }),
            scrollable(nav).height(Fill),
            account,
        ]
        .height(Fill),
    )
    .width(SIDEBAR_WIDTH)
    .height(Fill)
    .padding([12, 10])
    .style(move |_| container::Style { background: Some(raised.into()), ..container::Style::default() })
    .boxed()
}

/// `NavLink`: a page in the sidebar.
fn nav_link<'a>(label: &'a str, glyph: Icon, to: Route, current: &Route, look: &Look) -> Element<'a, Message> {
    let active = *current == to;
    let l = *look;
    pressable(
        row![icon(glyph, 16.0), inherit(label, type_::SM).width(Fill)].spacing(10).align_y(Alignment::Center),
        8.0,
        look,
        move |status| {
            let hovered = matches!(status, Status::Hovered | Status::Pressed);
            Appearance {
                paint: Paint { fill: if active { Some(l.press) } else { hovered.then_some(l.hover) }, ..Paint::NONE },
                ink: if active || hovered { l.ink } else { l.ink_2 },
            }
        },
    )
    .width(Fill)
    .height(32)
    .padding([0, 10])
    .on_press(Message::Navigate(to))
    .boxed()
}

/// The page, in the window's single scroll container, under a strip that moves the window. While
/// the route changes, the old page blurs away and the new one sharpens in.
fn page<'a>(app: &'a App, look: &Look) -> Element<'a, Message> {
    if matches!(app.history.current().route, Route::Listen(_)) && app.music.room_code.is_some() {
        let generation = app.session.generation;
        let signed_in = app.session.screen == crate::session::Screen::Ready;
        return crate::music::room(&app.music, signed_in, look).map(move |m| Message::Music(generation, m)).boxed();
    }
    if matches!(app.history.current().route, Route::Book(_) | Route::Read(_)) {
        let generation = app.session.generation;
        return crate::books::view(&app.books, matches!(app.history.current().route, Route::Read(_)), look)
            .map(move |message| Message::Books(generation, message))
            .boxed();
    }
    if let (Route::Watch(..), Some(player)) = (&app.history.current().route, &app.player) {
        let serial = player.serial;
        let insets = (app.chrome.pill_clearance(Side::Left), app.chrome.pill_clearance(Side::Right));
        return crate::player::view(player, insets, look).map(move |message| Message::Player(serial, message)).boxed();
    }
    if let Route::Together(_) = &app.history.current().route {
        return crate::together::view(app, look);
    }
    let l = *look;
    let transition = app.transition.as_ref().filter(|_| !look.reduce_motion).and_then(|(start, from)| {
        page_transition(Instant::now().saturating_duration_since(*start)).map(|(arrived, veil)| (arrived, veil, from))
    });
    let route = match transition {
        Some((false, _, from)) => from,
        _ => &app.history.current().route,
    };
    let offline = app.session.offline
        && !matches!(route, Route::Settings | Route::Album(_) | Route::Playlist(_) | Route::Watch(..));
    let content: Element<'a, Message> = if *route == Route::Offline || offline {
        crate::offline::view::page(app, look)
    } else if *route == Route::Settings {
        crate::settings::view::view(app, look)
    } else if matches!(route, Route::Clips | Route::Clip(_)) && crate::browsing::allowed(&app.browsing, route) {
        let page = crate::ui::layout::page(crate::clips::view::page(app, look), false);
        if app.clips.list().is_some() {
            crate::ui::effects::enter(page, crate::ui::effects::Entrance::arrive(0), look)
        } else {
            page
        }
    } else if app.music.owns(route) {
        let generation = app.session.generation;
        let counts = match route {
            Route::Library(name) => {
                app.browsing.libraries().iter().find(|l| &l.name == name).map(|l| (l.album_count, l.track_count))
            },
            _ => None,
        };
        crate::music::page(&app.music, &app.downloads, counts, look).map(move |m| Message::Music(generation, m)).boxed()
    } else if let Some(content) = crate::browsing::view(app, route, look) {
        content
    } else {
        let title = route_title(route);
        responsive(move |_| {
            page_column(
                column![
                    page_title_owned(title.clone(), &l),
                    empty("Nothing here yet", Some("This part of the app is on its way."), &l)
                ],
                false,
            )
        })
        .boxed()
    };

    let mut notices = Column::new().spacing(8);
    let any = app.session.mismatch().is_some()
        || app.session.config.release.is_some()
        || !app.session.online
        || app.session.error.is_some();
    if let Some(version) = app.session.mismatch() {
        notices = notices.push(banner(
            Icon::TriangleAlert,
            look.warn,
            text(
                format!("This app is {}, your server is {version}. Some things may not work.", crate::updates::VERSION),
                type_::SM,
                look.ink,
            ),
            Some(Message::Session(crate::session::Message::DismissMismatch)),
            look,
        ));
    }
    if let Some(release) = &app.session.config.release {
        notices = notices.push(banner(
            Icon::Sparkles,
            look.info,
            row![
                text(format!("Version {} of Cobia is out.", release.version), type_::SM, look.ink).width(Fill),
                crate::ui::controls::button("See what's new", look)
                    .small()
                    .on_press(Message::Session(crate::session::Message::OpenRelease))
                    .boxed(),
            ]
            .align_y(Alignment::Center),
            None,
            look,
        ));
    }
    if !app.session.online {
        let what = if app.session.offline {
            "Can't reach the server. Downloads play from this computer until it's back…"
        } else {
            "Reconnecting to live updates…"
        };
        let mut line = row![crate::ui::controls::spinner(14.0, look), text(what, type_::S13, look.ink_2)]
            .spacing(8)
            .align_y(Alignment::Center);
        if !app.session.offline && app.downloads.any() && *route != Route::Offline {
            line = line.push(
                crate::ui::controls::button("Downloaded", look)
                    .plain()
                    .small()
                    .on_press(Message::Navigate(Route::Offline))
                    .boxed(),
            );
        }
        notices = notices.push(line.boxed());
    }
    if let Some(error) = &app.session.error {
        notices =
            notices.push(banner(Icon::CircleAlert, look.danger, text(error.as_str(), type_::SM, look.ink), None, look));
    }
    let notices: Element<'a, Message> = if !any {
        space().boxed()
    } else {
        center_x(container(notices).width(Fill.max(1400)).padding(Padding { bottom: 0.0, ..PAGE_PADDING.into() }))
            .boxed()
    };

    // Headers put their actions in the top-right corner, so they start below the controls there.
    let clearance = if app.chrome.layout.right.is_empty() { 0.0 } else { PILL_BOTTOM + CONTROLS_GAP - PAGE_PADDING };
    let scroll = scrollable(column![space().height(clearance), notices, content])
        .id(SCROLL)
        .direction(iced_widget::scrollable::Direction::Vertical(iced_widget::scrollable::Scrollbar::hidden()))
        .width(Fill)
        .height(Fill)
        .on_scroll(|scroll| Message::Scrolled(scroll.viewport.absolute_offset().y));

    // The whole band above the page moves the window. It's under the page, so anything there that
    // takes the pointer, like a header's buttons scrolled under it, still gets it.
    let strip = column![app.chrome.drag_area(space().width(Fill).height(PAGE_PADDING + clearance), Message::Chrome)];
    let mut layers = vec![strip.boxed(), scroll.boxed()];
    if let Some((_, veiled, _)) = transition {
        layers.push(veil(veiled, look));
    }
    iced_widget::Stack::with_children(layers).width(Fill).height(Fill).boxed()
}

fn page_title_owned<'a>(title: String, look: &Look) -> Element<'a, Message> {
    container(type_::truncate(title, type_::TITLE, look.ink).font(SEMIBOLD))
        .padding(Padding { bottom: 32.0, ..Padding::ZERO })
        .boxed()
}

fn route_title(route: &Route) -> String {
    match route {
        Route::Home => "Home".into(),
        Route::Calendar => "Calendar".into(),
        Route::Clips | Route::Clip(_) => "Clips".into(),
        Route::Discover => "Add media".into(),
        Route::Downloads => "Downloads".into(),
        Route::Offline => "Downloaded".into(),
        Route::Requests => "Requests".into(),
        Route::Settings => "Settings".into(),
        Route::Wanted => "Wanted".into(),
        Route::Library(name) => name.clone(),
        Route::Series { series, .. } => series.clone(),
        Route::Title(id) => format!("Title {id}"),
        Route::Watch(id, _) => format!("Watching {id}"),
        Route::Artist(id) => format!("Artist {id}"),
        Route::Album(id) => format!("Album {id}"),
        Route::Playlist(id) => format!("Playlist {id}"),
        Route::Book(id) => format!("Book {id}"),
        Route::Read(id) => format!("Reading {id}"),
        Route::Together(code) => format!("Watch Together {code}"),
        Route::Listen(code) => format!("Listen Together {code}"),
    }
}

/// The command palette's pages matching `query`, best first.
pub fn commands(query: &str) -> Vec<(&'static str, Route)> {
    let needle = query.trim().to_lowercase();

    PAGES
        .iter()
        .filter(|(title, ..)| title.to_lowercase().contains(&needle))
        .map(|(title, route, ..)| (*title, route.clone()))
        .collect()
}

fn overlay<'a>(app: &'a App, overlay: Overlay, look: &Look) -> Element<'a, Message> {
    let (content, dim, at): (Element<'_, Message>, bool, Placement) = match overlay {
        Overlay::Administration => (crate::settings::view::administration(app, look), true, Placement::Dialog),
        Overlay::Credits => (crate::ui::credits::credits(Message::Overlay(None), look), true, Placement::Dialog),
        Overlay::Search => (crate::browsing::search(app, look), true, Placement::Palette),
        Overlay::Shortcuts => (shortcuts(look), true, Placement::Dialog),
        Overlay::Notifications => (crate::browsing::notifications(app, look), false, Placement::TopLeft),
        Overlay::Account => (ACCOUNT.wrap(account_items(app, look), look), false, Placement::BottomLeft),
    };
    // Popovers grow out of the corner by the button that opened them; dialogs pop in.
    let entrance = match at {
        Placement::TopLeft => Entrance::expand(look, Vector::new(0.0, 0.0)),
        Placement::BottomLeft => Entrance::expand(look, Vector::new(0.0, 1.0)),
        Placement::Palette | Placement::Dialog => Entrance::pop(look),
    };
    let content = enter(content, entrance, look);

    let placed: Element<'_, Message> = match at {
        Placement::Palette => container(opaque(content))
            .center_x(Fill)
            .padding(Padding { top: 96.0, left: 16.0, right: 16.0, ..Padding::ZERO })
            .height(Fill)
            .boxed(),
        Placement::Dialog => container(opaque(content))
            .center_x(Fill)
            .padding(Padding { top: 64.0, left: 16.0, right: 16.0, ..Padding::ZERO })
            .height(Fill)
            .boxed(),
        Placement::TopLeft => {
            let top = if app.chrome.controls(Side::Left, look).is_some() { 86.0 } else { 52.0 };
            container(opaque(content)).padding(Padding { top, left: 12.0, ..Padding::ZERO }).boxed()
        },
        Placement::BottomLeft => container(opaque(content))
            .align_bottom(Fill)
            .padding(Padding { bottom: 60.0, left: 10.0, ..Padding::ZERO })
            .boxed(),
    };

    let scrim = look.scrim();
    let backdrop = mouse_area(container(space().width(Fill).height(Fill)).style(move |_: &Theme| {
        if dim {
            container::Style { background: Some(scrim.into()), ..container::Style::default() }
        } else {
            container::Style::default()
        }
    }))
    .on_press(Message::Overlay(None));

    stack![backdrop, placed].width(Fill).height(Fill).boxed()
}

enum Placement {
    Palette,
    Dialog,
    TopLeft,
    BottomLeft,
}

fn shortcuts<'a>(look: &Look) -> Element<'a, Message> {
    let l = *look;
    let groups = keys::SHEET.iter().map(|(group, keys)| {
        let rows = keys.iter().map(|(combo, what)| {
            let parts = combo.split_whitespace().map(|part| -> Element<'a, Message> {
                if part == "then" {
                    text("then", type_::XS2, l.ink_3).boxed()
                } else {
                    container(text(part, type_::XS2, l.ink))
                        .padding([2, 6])
                        .style(move |_| container::Style {
                            background: Some(l.panel.into()),
                            border: Border {
                                color: l.line_strong,
                                width: 1.0,
                                radius: l.rounded(crate::ui::theme::Rounded::Md).into(),
                            },
                            ..container::Style::default()
                        })
                        .boxed()
                }
            });
            row![
                text(*what, type_::SM, l.ink_2).width(Fill),
                Row::with_children(parts).spacing(4).align_y(Alignment::Center)
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .boxed()
        });
        column![text(*group, type_::XS, l.ink_3), Column::with_children(rows).spacing(6)].spacing(8).width(Fill).boxed()
    });

    container(
        panel(
            column![
                text("Keyboard shortcuts", type_::S15, look.ink).font(MEDIUM),
                Row::with_children(groups).spacing(32)
            ]
            .spacing(20),
            20.0,
            look,
        )
        .padding(20)
        .width(Fill),
    )
    .width(Fill.max(672))
    .boxed()
}

/// `AccountMenu`, with the server list from the mobile app's switcher at the top.
/// The account menu's panel.
const ACCOUNT: Sheet = Sheet { radius: 14.0, padding: 6.0, width: 360.0 };

/// What's in the account menu.
fn account_items<'a>(app: &'a App, look: &Look) -> Element<'a, Message> {
    let item = |glyph: Icon, label: &'a str, hint: Option<&'a str>, message: Message| {
        menu_item(Some(glyph), inherit(label, type_::S13), hint, false, Some(message), look)
    };
    let mut menu = Column::new().spacing(0).width(Fill);
    menu = menu.push(
        container(text("Servers", type_::XS, look.ink_3))
            .padding(Padding { top: 4.0, right: 10.0, bottom: 4.0, left: 10.0 })
            .boxed(),
    );
    menu = menu.push(app.session.server_list(28.0, look));
    menu = menu.push(item(Icon::Plus, "Add server", None, Message::Session(crate::session::Message::Add)));
    menu = menu.push(container(divider(look)).padding([4, 0]).boxed());
    menu = menu.push(item(Icon::Settings, "Settings", Some("G S"), Message::Navigate(Route::Settings)));
    if app.can_administer() {
        menu = menu.push(item(Icon::Server, "Administration", None, Message::Overlay(Some(Overlay::Administration))));
    }
    menu = menu.push(item(Icon::Keyboard, "Keyboard shortcuts", Some("?"), Message::Overlay(Some(Overlay::Shortcuts))));
    menu = menu.push(container(divider(look)).padding([4, 0]).boxed());
    if let Some(id) = app.session.config.active {
        menu = menu.push(item(Icon::LogOut, "Sign out", None, Message::Session(crate::session::Message::SignOut(id))));
    }
    menu.boxed()
}
