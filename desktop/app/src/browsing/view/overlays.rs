// SPDX-License-Identifier: AGPL-3.0-or-later

use iced_widget::{column, row};

use super::*;
use crate::ui::popover::Sheet;

pub enum PaletteTarget {
    Route(Route),
    Action(Action),
    Overlay(crate::app::Overlay),
    Discover(String),
}
pub struct PaletteItem {
    pub label: String,
    pub target: PaletteTarget,
    pub group: &'static str,
    pub image: Option<String>,
}
impl PaletteItem {
    pub fn message(&self, generation: u64) -> AppMessage {
        match &self.target {
            PaletteTarget::Route(route) => AppMessage::Navigate(route.clone()),
            PaletteTarget::Action(action) => AppMessage::Browsing(generation, Message::Act(action.clone())),
            PaletteTarget::Overlay(overlay) => AppMessage::Overlay(Some(*overlay)),
            PaletteTarget::Discover(query) => AppMessage::Browsing(generation, Message::FindShows(query.clone())),
        }
    }
}
pub fn palette(app: &App) -> Vec<PaletteItem> {
    let b = &app.browsing;
    let needle = app.query.trim().to_lowercase();
    let mut items = crate::shell::commands("")
        .into_iter()
        .filter(|(_, route)| allowed(b, route))
        .map(|(label, route)| PaletteItem {
            label: if route == Route::Discover && !b.can().manage_shows && !b.can().downloads {
                "Request media".into()
            } else {
                label.into()
            },
            target: PaletteTarget::Route(route),
            group: "Go to",
            image: None,
        })
        .filter(|item| item.label.to_lowercase().contains(&needle))
        .collect::<Vec<_>>();
    for l in b.libraries().iter().filter(|l| l.name.to_lowercase().contains(&needle)) {
        items.push(PaletteItem {
            label: l.name.clone(),
            target: PaletteTarget::Route(Route::Library(l.name.clone())),
            group: "Go to",
            image: None,
        });
    }
    for (label, target) in [
        ("Pause all downloads", PaletteTarget::Action(Action::Bulk(true))),
        ("Resume all downloads", PaletteTarget::Action(Action::Bulk(false))),
        ("Notifications", PaletteTarget::Overlay(crate::app::Overlay::Notifications)),
        ("Keyboard shortcuts", PaletteTarget::Overlay(crate::app::Overlay::Shortcuts)),
    ] {
        if label.to_lowercase().contains(&needle)
            && (!matches!(target, PaletteTarget::Action(_)) || (b.features() && b.can().downloads))
        {
            items.push(PaletteItem { label: label.into(), target, group: "Actions", image: None });
        }
    }
    if needle.is_empty() {
        for c in &b.recent {
            items.push(PaletteItem {
                label: c.name.clone(),
                target: PaletteTarget::Route(Route::Title(c.id as u64)),
                group: "Recent",
                image: c.poster.clone(),
            });
        }
    } else if b.search_query.to_lowercase() == needle
        && let Some(d) = b.data(&Key::Search(b.search_query.clone()))
    {
        if let Some(s) = &d.search {
            for c in &s.titles {
                items.push(PaletteItem {
                    label: c.name.clone(),
                    target: PaletteTarget::Route(Route::Title(c.id as u64)),
                    group: "Titles",
                    image: c.poster.clone(),
                });
            }
            for v in &s.videos {
                items.push(PaletteItem {
                    label: format!(
                        "{} · {} · {}",
                        v.title.name,
                        v.label.as_deref().unwrap_or(""),
                        v.name.as_deref().unwrap_or("")
                    ),
                    target: PaletteTarget::Route(Route::Watch(v.id as u64, None)),
                    group: "Episodes",
                    image: None,
                });
            }
        }
        if let Some(s) = &d.music_search {
            for a in &s.artists {
                items.push(PaletteItem {
                    label: a.name.clone(),
                    target: PaletteTarget::Route(Route::Artist(a.id as u64)),
                    group: "Artists",
                    image: a.cover.clone(),
                });
            }
            for a in &s.albums {
                items.push(PaletteItem {
                    label: format!("{} · {}", a.name, a.artist),
                    target: PaletteTarget::Route(Route::Album(a.id as u64)),
                    group: "Albums",
                    image: a.cover.clone(),
                });
            }
            for t in &s.tracks {
                let Some(album) = t.album_id else { continue };
                items.push(PaletteItem {
                    label: format!("{} · {}", t.title, t.artist),
                    target: PaletteTarget::Route(Route::Album(album as u64)),
                    group: "Songs",
                    image: t.cover.clone(),
                });
            }
        }
    }
    if !needle.is_empty() && b.features() && (b.can().manage_shows || b.can().downloads || b.can().request) {
        let add = b.can().manage_shows || b.can().downloads;
        items.push(PaletteItem {
            label: format!("{} “{}”", if add { "Add" } else { "Request" }, app.query.trim()),
            target: PaletteTarget::Discover(app.query.trim().into()),
            group: "Discover",
            image: None,
        });
    }
    items
}

enum SearchStatus {
    Loading,
    Failed(Key),
    Ready,
}

fn search_status(app: &App) -> SearchStatus {
    let query = app.query.trim();
    let b = &app.browsing;
    if query.is_empty() {
        return SearchStatus::Ready;
    }
    if query != b.search_query {
        return SearchStatus::Loading;
    }
    let key = Key::Search(query.into());
    match b.cache.get(&key) {
        Some(entry) if entry.error.is_some() => SearchStatus::Failed(key),
        Some(entry) if entry.data.is_some() => SearchStatus::Ready,
        _ => SearchStatus::Loading,
    }
}

pub fn search<'a>(app: &'a App, look: &Look) -> View<'a> {
    let b = &app.browsing;
    let mut results = Column::<View<'a>>::new().spacing(2).width(Fill);
    let mut group = "";
    let items = palette(app);
    for (index, item) in items.iter().enumerate() {
        if item.group != group {
            group = item.group;
            results = results.push(container(text(group, ty::XS2, look.ink_3)).padding([8, 10]).boxed());
        }
        let thumbnail = if item.image.is_some() {
            picture(b, item.image.as_deref(), 28.0, 42.0, 6.0, look)
        } else {
            container(crate::ui::icon::icon(Icon::Search, 18.0).color(look.ink_3)).center_x(28).center_y(28).boxed()
        };
        let content = row![thumbnail, text(item.label.clone(), ty::SM, look.ink).width(Fill)]
            .spacing(12)
            .align_y(Alignment::Center);
        results = results.push(
            iced_widget::mouse_area(menu_item(
                None,
                content,
                None,
                b.search_index == index,
                Some(item.message(b.generation)),
                look,
            ))
            .on_enter(AppMessage::SearchHover(index))
            .boxed(),
        );
    }
    results = match search_status(app) {
        SearchStatus::Loading => results.push(container(spinner(16.0, look)).padding(16).boxed()),
        SearchStatus::Failed(key) => results.push(container(pending(b, &key, look)).padding(16).boxed()),
        SearchStatus::Ready if items.is_empty() => results.push(
            container(text(format!("Nothing called “{}”.", app.query.trim()), ty::SM, look.ink_3)).padding(24).boxed(),
        ),
        SearchStatus::Ready => results,
    };
    let l = *look;
    let field = row![
        crate::ui::icon::icon(Icon::Search, 18.0).color(look.ink_3),
        iced_widget::text_input("Search, or jump anywhere", &app.query)
            .id(crate::shell::SEARCH)
            .on_input(AppMessage::Query)
            .on_submit(AppMessage::Submit)
            .size(15)
            .padding([16, 0])
            .style(move |_, _| iced_widget::text_input::Style {
                background: iced_core::Background::Color(Color::TRANSPARENT),
                border: iced_core::Border::default(),
                placeholder: l.ink_3,
                value: l.ink,
                selection: l.selection
            }),
        text("Esc", ty::XS2, look.ink_3)
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .padding([0, 16]);
    panel(
        column![
            field,
            divider(look),
            scrollable(results.padding([0, 8]))
                .direction(iced_widget::scrollable::Direction::Vertical(iced_widget::scrollable::Scrollbar::hidden()))
                .id("palette-results")
                .height(iced_core::Length::Shrink.max(440)),
            container(text("↑ ↓ Navigate    Enter Open    Esc Close", ty::XS2, look.ink_3)).padding([8, 16])
        ],
        16.0,
        look,
    )
    .width(640)
    .boxed()
}

/// The notifications panel.
pub const NOTIFICATIONS: Sheet = Sheet { radius: 16.0, padding: 0.0, width: 384.0 };

/// The notifications in their panel, for where there's no bell to grow out of.
pub fn notifications<'a>(app: &'a App, look: &Look) -> View<'a> {
    NOTIFICATIONS.wrap(notification_list(app, look), look)
}

/// What's in the notifications panel.
pub fn notification_list<'a>(app: &'a App, look: &Look) -> View<'a> {
    let b = &app.browsing;
    let inbox = b.data(&Key::Inbox).and_then(|d| d.notifications.as_ref());
    let unread = inbox.map_or(0, |i| i.unread);
    let mut items = Column::<View<'a>>::new();
    for clip in &app.clips.rendering {
        let title = if clip.name.is_empty() { &clip.source.name } else { &clip.name };
        let label = if clip.state == "RENDERING" {
            format!("{} · Rendering {:.0}%", title, clip.progress.unwrap_or(0.0) * 100.0)
        } else {
            format!("{} · Queued", title)
        };
        items = items.push(
            button(label, look)
                .plain()
                .on_press(crate::app::Message::Clips(app.session.generation, crate::clips::Message::Open(clip.id)))
                .boxed(),
        );
    }
    if let Some(i) = inbox {
        let headed = i.items.iter().any(|n| n.read_at.is_none()) && i.items.iter().any(|n| n.read_at.is_some());
        for fresh in [true, false] {
            if headed {
                items = items.push(
                    container(text(if fresh { "NEW" } else { "EARLIER" }, ty::XS2, look.ink_3).font(MEDIUM))
                        .padding(Padding { top: 10.0, right: 10.0, bottom: 4.0, left: 10.0 })
                        .boxed(),
                );
            }
            for n in i.items.iter().filter(|n| n.read_at.is_none() == fresh) {
                items = items.push(notice_row(b, n, look));
            }
        }
        if i.items.is_empty() && app.clips.rendering.is_empty() {
            items = items.push((layout::empty("Nothing yet", None, look)).boxed());
        }
    } else {
        items = items.push((pending(b, &Key::Inbox, look)).boxed());
    }
    column![
        row![
            text("Notifications", ty::SM, look.ink).font(MEDIUM).width(Fill),
            button(if unread > 0 { "Mark all read" } else { "Clear" }, look)
                .plain()
                .small()
                .on_press_maybe(
                    inbox
                        .filter(|i| !i.items.is_empty())
                        .map(|_| act(b, if unread > 0 { Action::Read(None) } else { Action::DeleteNotice(None) }))
                )
                .boxed()
        ]
        .spacing(8)
        .padding([8, 16]),
        divider(look),
        scrollable(items.padding(6)).height(iced_core::Length::Shrink.max(544))
    ]
    .boxed()
}

pub fn dialog<'a>(app: &'a App, look: &Look) -> Option<View<'a>> {
    let b = &app.browsing;
    let dialog = b.dialog.as_ref()?;
    let close = msg(b, Message::Dialog(None));
    let mut content = Column::<View<'a>>::new().spacing(16).width(Fill);
    let mut footer = Vec::new();
    match dialog {
        Dialog::Confirm { title, body, action } => {
            return Some(crate::ui::overlay::confirm(
                title,
                Some(body),
                "Confirm",
                true,
                move |yes| if yes { act(b, action.as_ref().clone()) } else { close.clone() },
                look,
            ));
        },
        Dialog::Pick(r) => {
            content = content.push(
                (row![
                    picture(b, r.poster.as_deref(), 80.0, 120.0, 10.0, look),
                    column![
                        text(&r.name, ty::S15, look.ink).font(SEMIBOLD),
                        text(r.overview.as_deref().unwrap_or(""), ty::S13, look.ink_2)
                    ]
                    .spacing(8)
                    .width(Fill)
                ]
                .spacing(16))
                .boxed(),
            );
            if b.can().manage_shows {
                let options = b.data(&Key::Options).and_then(|d| d.settings.as_ref());
                if let Some(options) = options {
                    let libraries: Vec<String> = options
                        .libraries
                        .iter()
                        .filter(|l| l.metadata_provider.as_deref() == Some(&r.provider))
                        .map(|l| l.name.clone())
                        .collect();
                    content = content.push(field(
                        "Library",
                        crate::ui::select::select(
                            (!b.pick_library.is_empty()).then(|| b.pick_library.clone()),
                            libraries,
                            Clone::clone,
                            move |name| msg(b, Message::PickLibrary(name)),
                            look,
                        ),
                        None,
                        look,
                    ));
                    if options.libraries.iter().find(|l| l.name == b.pick_library).is_some_and(|l| !l.managed) {
                        content = content.push(
                            (text(
                                format!("{} isn't managed; can't download into it.", b.pick_library),
                                ty::XS,
                                look.warn,
                            ))
                            .boxed(),
                        );
                    }
                    let profiles: Vec<String> =
                        std::iter::once(String::new()).chain(options.profiles.iter().map(|p| p.name.clone())).collect();
                    content = content.push(field(
                        "Quality",
                        crate::ui::select::select(
                            Some(b.profile.clone()),
                            profiles,
                            |name| if name.is_empty() { "Library default".into() } else { name.clone() },
                            move |name| msg(b, Message::Profile(name)),
                            look,
                        ),
                        None,
                        look,
                    ));
                } else {
                    content = content.push((pending(b, &Key::Options, look)).boxed());
                }
                content = content.push((text("Download", ty::S13, look.ink_2)).boxed()).push(segmented(
                    b.chosen_monitor(),
                    &[("NONE", "Off"), ("FUTURE", "New episodes"), ("MISSING", "Everything")],
                    move |v| msg(b, Message::Monitor(v.into())),
                    look,
                ));
                if b.chosen_monitor() == "MISSING"
                    && let Some(aired) = b
                        .data(&Key::Aired(r.provider.clone(), r.id.clone()))
                        .and_then(|d| d.aired_episodes)
                        .filter(|n| *n >= 100)
                {
                    content=content.push((text(format!("{} has {aired} aired episodes, and all of them will be downloaded. Pick Future to only get new ones.",r.name),ty::XS,look.warn)).boxed());
                }
                footer.push(
                    (button("Add show", look)
                        .primary()
                        .on_press_maybe((!b.busy && options.is_some() && !b.pick_library.is_empty()).then(|| {
                            act(
                                b,
                                Action::Add(
                                    r.clone(),
                                    b.pick_library.clone(),
                                    b.chosen_monitor().to_owned(),
                                    b.profile.clone(),
                                ),
                            )
                        }))
                        .boxed())
                    .boxed(),
                );
            } else {
                content = content.push(
                    (field(
                        "A note for the admin (optional)",
                        input(
                            "request-note",
                            &b.note,
                            "Dubbed if there is one, please",
                            move |n| msg(b, Message::Note(n)),
                            look,
                        )
                        .boxed(),
                        None,
                        look,
                    ))
                    .boxed(),
                );
                footer.push(
                    button("Request", look)
                        .primary()
                        .on_press_maybe((!b.busy).then(|| act(b, Action::Request(r.clone(), b.note.clone()))))
                        .boxed(),
                );
            }
        },
        Dialog::AddMedia(item) => {
            let can_download = b.can().manage_shows || b.can().downloads;
            let (width, height) = if item.kind == "MUSIC" { (80.0, 80.0) } else { (80.0, 120.0) };
            let mut about = column![text(&item.title, ty::S15, look.ink).font(SEMIBOLD)].spacing(4).width(Fill);
            if let Some(subtitle) = &item.subtitle {
                about = about.push(text(subtitle, ty::SM, look.ink_2).boxed());
            }
            about = about.push(text(super::discover::media_facts(item), ty::SM, look.ink_3).boxed());
            if let Some(overview) = &item.overview {
                about = about.push(
                    container(text(overview, ty::S13, look.ink_2))
                        .padding(Padding { top: 4.0, ..Padding::ZERO })
                        .boxed(),
                );
            }
            content = content
                .push(row![picture(b, item.poster.as_deref(), width, height, 10.0, look), about].spacing(16).boxed());
            let mut source = row![text(super::discover::media_source(item), ty::XS, look.ink_3)]
                .spacing(8)
                .align_y(Alignment::Center);
            if let Some(page) = &item.page {
                source = source.push(
                    button("Source", look).small().plain().on_press(msg(b, Message::OpenPage(page.clone()))).boxed(),
                );
            }
            content = content.push(column![text(&item.raw_title, ty::XS, look.ink_2), source].spacing(4).boxed());
            if can_download {
                let libraries = b.media_libraries(&item.kind);
                if libraries.is_empty() {
                    content = content.push(
                        text(
                            format!(
                                "No {} library exists yet. Add one in Settings → Libraries first.",
                                super::discover::kind_label(&item.kind).to_lowercase()
                            ),
                            ty::SM,
                            look.ink_2,
                        )
                        .boxed(),
                    );
                } else {
                    let names: Vec<String> = libraries.iter().map(|l| l.name.clone()).collect();
                    content = content.push(field(
                        "Library",
                        crate::ui::select::select(
                            (!b.pick_library.is_empty()).then(|| b.pick_library.clone()),
                            names,
                            Clone::clone,
                            move |name| msg(b, Message::PickLibrary(name)),
                            look,
                        ),
                        None,
                        look,
                    ));
                    if libraries.iter().find(|l| l.name == b.pick_library).is_some_and(|l| !l.managed) {
                        content = content.push(
                            text(
                                format!(
                                    "{} isn't managed; can't import into it until Managed is turned on in Settings.",
                                    b.pick_library
                                ),
                                ty::XS,
                                look.warn,
                            )
                            .boxed(),
                        );
                    }
                }
                footer.push(
                    button(if item.downloading { "Downloading" } else { "Download" }, look)
                        .primary()
                        .on_press_maybe(
                            (!b.busy && !item.downloading && !b.pick_library.is_empty())
                                .then(|| act(b, Action::AddMediaDownload(item.clone(), b.pick_library.clone()))),
                        )
                        .boxed(),
                );
            }
        },
        Dialog::Releases { series, season, episodes, name } => {
            content = content.push(
                row![
                    text(
                        format!(
                            "{name} · {}",
                            if episodes.len() == 1 { code(*season, episodes[0]) } else { format!("season {season}") }
                        ),
                        ty::S15,
                        look.ink
                    )
                    .font(MEDIUM)
                    .width(Fill)
                ]
                .boxed(),
            );
            content = content.push(
                row![
                    input(
                        "release-query",
                        &b.release_input,
                        "Search releases",
                        move |q| msg(b, Message::ReleaseQuery(q)),
                        look
                    )
                    .on_submit(msg(b, Message::ReleaseSubmit))
                    .boxed(),
                    button("Search", look).on_press(msg(b, Message::ReleaseSubmit)).boxed()
                ]
                .spacing(8)
                .boxed(),
            );
            if let Some(r) = &b.manual_release {
                let season = b.manual_season.parse::<i64>().ok().filter(|s| (0..=999).contains(s));
                let episode = b.manual_episode.parse::<i64>().ok().filter(|e| (1..=9999).contains(e));
                let candidate = season.zip(episode).map(|(season, episode)| {
                    let mut candidate = r.as_ref().clone();
                    candidate.episodes = vec![EpisodeNumber { season, episode }];
                    candidate
                });
                content = content.push(raised(
                    column![
                        text(
                            format!(
                                "Couldn't resolve the episode for {}. Choose it below, or search for another release.",
                                r.release.title
                            ),
                            ty::SM,
                            look.ink_2
                        ),
                        text("For a single-episode release only.", ty::XS, look.ink_3),
                        row![
                            input(
                                "manual-season",
                                &b.manual_season,
                                "Season",
                                move |s| msg(b, Message::ManualSeason(s)),
                                look
                            )
                            .boxed(),
                            input(
                                "manual-episode",
                                &b.manual_episode,
                                "Episode",
                                move |s| msg(b, Message::ManualEpisode(s)),
                                look
                            )
                            .boxed()
                        ]
                        .spacing(8),
                        button("Download this episode", look)
                            .primary()
                            .on_press_maybe(
                                candidate
                                    .filter(|_| !b.busy)
                                    .map(|r| act(b, Action::Grab(*series, std::sync::Arc::new(r))))
                            )
                            .boxed(),
                        button("Cancel", look).plain().on_press(msg(b, Message::ManualRelease(None))).boxed()
                    ]
                    .spacing(10)
                    .boxed(),
                    look,
                ));
            }
            let key = Key::Releases(*series, *season, episodes.clone(), b.release_query.clone());
            if let Some(s) = b.data(&key).and_then(|d| d.series.as_ref()) {
                let accepted = s.releases.iter().filter(|r| r.verdict.accepted && !r.episodes.is_empty()).count();
                let rejected = s.releases.iter().filter(|r| !r.verdict.accepted).count();
                content = content.push(
                    text(
                        format!(
                            "{accepted} good match{} out of {} result{}",
                            if accepted == 1 { "" } else { "es" },
                            s.releases.len(),
                            if s.releases.len() == 1 { "" } else { "s" }
                        ),
                        ty::SM,
                        look.ink_3,
                    )
                    .boxed(),
                );
                let mut list = Column::<View<'a>>::new().spacing(4);
                for (i, r) in s
                    .releases
                    .iter()
                    .filter(|r| (r.verdict.accepted && !r.episodes.is_empty()) || b.show_rejected)
                    .enumerate()
                {
                    let attributes = &r.attributes;
                    let mut labels = Vec::new();
                    if i == 0 && r.verdict.accepted && !r.verdict.nonstandard {
                        labels.push(badge("Best match", Tone::Strong, look));
                    }
                    for value in [
                        attributes.resolution.map(|n| format!("{n}p")),
                        attributes.group.clone(),
                        attributes.codec.clone(),
                        attributes.source.clone(),
                        if attributes.dual_audio { Some("Dual audio".into()) } else { None },
                        if r.batch { Some(format!("{} episodes", r.episodes.len())) } else { None },
                    ]
                    .into_iter()
                    .flatten()
                    {
                        labels.push(badge(value, Tone::Quiet, look));
                    }
                    for warning in &r.verdict.warnings {
                        labels.push(badge(warning.clone(), Tone::Warn, look));
                    }
                    let done = b.grabbed.contains(&r.release.link);
                    let message = if r.episodes.is_empty() {
                        msg(b, Message::ManualRelease(Some(std::sync::Arc::new(r.clone()))))
                    } else if !r.verdict.warnings.is_empty() || !r.verdict.accepted {
                        confirm(
                            b,
                            "Download this release?",
                            &r.verdict
                                .rejections
                                .iter()
                                .chain(&r.verdict.warnings)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", "),
                            Action::Grab(*series, std::sync::Arc::new(r.clone())),
                        )
                    } else {
                        act(b, Action::Grab(*series, std::sync::Arc::new(r.clone())))
                    };
                    list = list.push(raised(
                        column![
                            text(&r.release.title, ty::S13, look.ink).font(MEDIUM),
                            line(labels),
                            row![
                                text(
                                    format!(
                                        "{} · {} · {} seeds",
                                        r.release.source,
                                        bytes(r.release.size.unwrap_or(0)),
                                        r.release.seeders.unwrap_or(0)
                                    ),
                                    ty::XS,
                                    look.ink_3
                                )
                                .width(Fill),
                                button(if done { "Grabbed" } else { "Grab" }, look)
                                    .primary()
                                    .small()
                                    .on_press_maybe((!b.busy && !done).then_some(message))
                                    .boxed()
                            ]
                            .spacing(12)
                            .align_y(Alignment::Center),
                            text(r.verdict.rejections.join(" · "), ty::XS, look.warn)
                        ]
                        .spacing(6)
                        .boxed(),
                        look,
                    ));
                }
                if s.releases.is_empty() {
                    list = list.push(layout::empty("No results", None, look));
                }
                if rejected > 0 {
                    list = list.push(
                        button(
                            format!("{} {rejected} that don't fit", if b.show_rejected { "Hide" } else { "Show" }),
                            look,
                        )
                        .plain()
                        .small()
                        .on_press(msg(b, Message::ShowRejected))
                        .boxed(),
                    );
                }
                content = content.push(scrollable(list).height(iced_core::Length::Shrink.max(420)).boxed());
            } else {
                content = content.push(pending(b, &key, look));
            }
        },
        Dialog::SeriesSettings(s) => {
            let draft = &b.draft;
            content = content.push(text(&s.name, ty::S15, look.ink).font(MEDIUM).boxed());
            let mut form = Column::<View<'a>>::new().spacing(16);
            form = form.push(text("Quality profile", ty::S13, look.ink_2).boxed());
            if let Some(options) = b.data(&Key::Options).and_then(|d| d.settings.as_ref()) {
                let profiles: Vec<String> =
                    std::iter::once(String::new()).chain(options.profiles.iter().map(|p| p.name.clone())).collect();
                form = form.push(crate::ui::select::select(
                    Some(draft.profile.clone()),
                    profiles,
                    |name| if name.is_empty() { "Library default".into() } else { name.clone() },
                    move |name| msg(b, Message::Draft("profile", name)),
                    look,
                ));
                form = form.push(text("Sources", ty::S13, look.ink_2).boxed()).push(line(
                    std::iter::once(toggle_chip(
                        "All sources",
                        draft.sources.is_empty(),
                        msg(b, Message::Source(String::new())),
                        look,
                    ))
                    .chain(options.sources.iter().map(|source| {
                        toggle_chip(
                            &source.name,
                            draft.sources.contains(&source.name),
                            msg(b, Message::Source(source.name.clone())),
                            look,
                        )
                    }))
                    .collect(),
                ));
            }
            for (id, label, value) in [
                ("groups", "Preferred groups", &draft.groups),
                ("aliases", "Also known as", &draft.aliases),
                ("naming", "File names", &draft.naming),
            ] {
                form = form.push(field(
                    label,
                    input(id, value, "", move |value| msg(b, Message::Draft(id, value)), look).boxed(),
                    None,
                    look,
                ));
            }
            if let Some(preview) = b
                .data(&Key::Naming(s.id, draft.naming.clone()))
                .and_then(|d| d.series.as_ref())
                .and_then(|s| s.naming_preview.as_ref())
            {
                for sample in &preview.samples {
                    form = form.push(text(sample, ty::XS, look.ink_3).boxed());
                }
                if let Some(error) = &preview.error {
                    form = form.push(text(error, ty::XS, look.danger).boxed());
                }
            }
            form = form.push(text("Episode numbers in releases", ty::S13, look.ink_2).boxed()).push(segmented_small(
                draft.numbering.as_str(),
                &[("AUTO", "Work it out"), ("SEASONAL", "Per season"), ("ABSOLUTE", "From the first episode")],
                move |v| msg(b, Message::Draft("numbering", v.into())),
                look,
            ));
            form = form.push(text("Seeding", ty::S13, look.ink_2).boxed()).push(segmented_small(
                draft.seeding.as_str(),
                &[
                    ("default", "Default"),
                    ("none", "Don't seed"),
                    ("ratio", "Ratio 1.0"),
                    ("week", "7 days"),
                    ("forever", "Forever"),
                ],
                move |v| msg(b, Message::Draft("seeding", v.into())),
                look,
            ));
            content = content.push(
                scrollable(form.padding(Padding { right: 16.0, ..Padding::ZERO }))
                    .height(iced_core::Length::Shrink.max(440))
                    .boxed(),
            );
            footer.push(
                button("Save", look)
                    .primary()
                    .on_press_maybe((!b.busy).then(|| act(b, Action::UpdateSeries(s.id, draft.patch()))))
                    .boxed(),
            );
        },
        Dialog::Match(id) => {
            content = content
                .push((text("Fix match", ty::S15, look.ink).font(SEMIBOLD)).boxed())
                .push(
                    (input(
                        "match-query",
                        &b.match_input,
                        "Search titles",
                        move |q| msg(b, Message::MatchQuery(q)),
                        look,
                    )
                    .boxed())
                    .boxed(),
                )
                .push(segmented(
                    b.provider.as_str(),
                    &[("", "Library provider"), ("TMDB", "TMDB"), ("ANILIST", "AniList")],
                    move |v| msg(b, Message::Provider(v.into())),
                    look,
                ));
            let key = Key::Match(*id, b.match_query.clone(), b.provider.clone());
            if let Some(c) = b.data(&key).and_then(|d| d.title.as_ref()).and_then(|t| t.match_candidates.as_ref()) {
                let mut list = Column::<View<'a>>::new().spacing(8);
                for r in &c.results {
                    list = list.push(
                        (card_button(look)
                            .plain()
                            .content(
                                row![
                                    picture(b, r.poster.as_deref(), 48.0, 72.0, 8.0, look),
                                    column![
                                        text(&r.name, ty::SM, look.ink),
                                        text(r.year.map(|y| y.to_string()).unwrap_or_default(), ty::XS, look.ink_3)
                                    ]
                                ]
                                .spacing(12),
                            )
                            .on_press(act(b, Action::Match(*id, r.provider.clone(), r.id.clone())))
                            .boxed())
                        .boxed(),
                    );
                }
                content = content.push((scrollable(list).height(iced_core::Length::Shrink.max(420))).boxed());
            } else {
                content = content.push((pending(b, &key, look)).boxed());
            }
        },
        Dialog::Subtitles { video, name } => {
            content = content
                .push(text(format!("Download subtitles for “{name}”"), ty::S15, look.ink).font(SEMIBOLD).boxed())
                .push(
                    row![
                        container(
                            input(
                                "subtitle-query",
                                &b.subtitle_input,
                                "Filter by title or release (optional)",
                                move |q| msg(b, Message::SubtitleQuery(q)),
                                look,
                            )
                            .on_submit(msg(b, Message::SubtitleSubmit))
                            .boxed(),
                        )
                        .width(Fill),
                        container(
                            input(
                                "subtitle-langs",
                                &b.subtitle_langs_input,
                                "en, es",
                                move |l| msg(b, Message::SubtitleLangs(l)),
                                look,
                            )
                            .on_submit(msg(b, Message::SubtitleSubmit))
                            .boxed(),
                        )
                        .width(120),
                        button("Search", look).primary().on_press(msg(b, Message::SubtitleSubmit)).boxed()
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .boxed(),
                );
            let key = Key::Subtitles(*video, b.subtitle_query.clone(), b.subtitle_langs.clone());
            if let Some(d) = b.data(&key) {
                let mut list = Column::<View<'a>>::new().spacing(6);
                for c in &d.search_subtitles {
                    let mut badges = vec![badge(c.language.to_uppercase(), Tone::Quiet, look)];
                    if c.moviehash_match {
                        badges.push(badge("Exact match", Tone::Ok, look));
                    }
                    if c.hearing_impaired {
                        badges.push(badge("SDH", Tone::Quiet, look));
                    }
                    if c.foreign_parts_only {
                        badges.push(badge("Forced", Tone::Quiet, look));
                    }
                    if c.from_trusted {
                        badges.push(badge("Trusted", Tone::Quiet, look));
                    }
                    if c.ai_translated || c.machine_translated {
                        badges.push(badge("AI", Tone::Quiet, look));
                    }
                    let mut meta = vec![format!("{} downloads", c.download_count)];
                    if let Some(fps) = c.fps {
                        meta.push(format!("{fps} fps"));
                    }
                    if let Some(uploader) = &c.uploader {
                        meta.push(uploader.clone());
                    }
                    let done = b.downloaded_subs.contains(&c.file_id);
                    let action = act(
                        b,
                        Action::DownloadSubtitle {
                            video: *video,
                            file_id: c.file_id,
                            language: c.language.clone(),
                            hearing_impaired: c.hearing_impaired,
                            foreign_parts_only: c.foreign_parts_only,
                        },
                    );
                    list = list.push(raised(
                        column![
                            text(c.release.as_deref().unwrap_or(&c.file_name), ty::S13, look.ink).font(MEDIUM).boxed(),
                            line(badges),
                            row![
                                text(meta.join(" · "), ty::XS, look.ink_3).width(Fill),
                                button(if done { "Downloaded" } else { "Download" }, look)
                                    .primary()
                                    .small()
                                    .on_press_maybe((!b.busy && !done).then_some(action))
                                    .boxed()
                            ]
                            .spacing(12)
                            .align_y(Alignment::Center)
                        ]
                        .spacing(6)
                        .boxed(),
                        look,
                    ));
                }
                if d.search_subtitles.is_empty() {
                    list = list.push(layout::empty("No subtitles found", None, look));
                }
                content = content.push(scrollable(list).height(iced_core::Length::Shrink.max(420)).boxed());
            } else {
                content = content.push(pending(b, &key, look));
            }
        },
    }
    if let Some(error) = &b.error {
        content = content.push((text(error, ty::SM, look.danger)).boxed());
    }
    if b.busy {
        content = content.push((spinner(20.0, look)).boxed());
    }
    let cancel = if footer.is_empty() { "Close" } else { "Cancel" };
    footer.insert(0, button(cancel, look).plain().on_press(close.clone()).boxed());
    footer.insert(0, space().width(Fill).boxed());
    content = content.push(Row::with_children(footer).spacing(8).align_y(Alignment::Center).boxed());
    Some(crate::ui::overlay::dialog(content, 640.0, close, look))
}

/// What a notice is about, as the icon and colour beside its time (`KINDS` in `Notifications.tsx`).
fn notice_kind(n: &Notice, look: &Look) -> (Icon, Color) {
    match n.kind.as_str() {
        "AIRED" => (Icon::Radio, look.warn_soft),
        "READY" => (Icon::CirclePlay, look.info),
        "INVITE" => (Icon::Users, look.social),
        "REQUEST_APPROVED" => (Icon::CircleCheck, look.ok),
        "REQUEST_DECLINED" => (Icon::CircleX, look.danger),
        "CLIP" => (Icon::Send, look.highlight),
        "CLIP_READY" => (Icon::Scissors, look.highlight),
        _ => (Icon::Inbox, look.ink_2),
    }
}

/// A notice in the inbox: the whole row follows it, and under the pointer its dot gives way to a
/// button that removes it.
fn notice_row<'a>(b: &'a Browsing, n: &'a Notice, look: &Look) -> View<'a> {
    use crate::ui::pressable::{Appearance, Status, pressable};
    use crate::ui::squircle::Paint;
    let unread = n.read_at.is_none();
    let expired = n.kind == "INVITE" && n.expires_at.is_some_and(|at| at < super::now());
    let body = |trailing: View<'a>| {
        let (glyph, tint) = notice_kind(n, look);
        let mut when =
            row![crate::ui::icon::icon(glyph, 12.0).color(tint), text(relative(n.created_at), ty::XS2, look.ink_3)]
                .spacing(6)
                .align_y(Alignment::Center);
        if expired {
            when = when.push(text("· expired", ty::XS2, look.ink_3).boxed());
        }
        let mut details =
            column![text(&n.title, ty::S13, if unread { look.ink } else { look.ink_2 }).font(if unread {
                MEDIUM
            } else {
                ty::REGULAR
            })]
            .spacing(2)
            .width(Fill);
        if let Some(body) = &n.body {
            details = details.push(text(body, ty::XS, look.ink_3).boxed());
        }
        details = details.push(container(when).padding(Padding { top: 2.0, ..Padding::ZERO }).boxed());
        // A badge hanging past the artwork's corner takes 6px of the gap, as it would over it.
        let badged = n.image.is_some() && n.actor.is_some();
        row![notice_thumb(b, n, look), details, container(trailing).width(20).align_right(20)]
            .spacing(if badged { 6 } else { 12 })
            .padding(10)
            .width(Fill)
    };
    let dot = if unread {
        container(squircle(space().width(6).height(6), 3.0, look).fill(look.ink))
            .padding(Padding { top: 4.0, right: 2.0, ..Padding::ZERO })
            .boxed()
    } else {
        space().boxed()
    };
    let l = *look;
    let remove =
        pressable(container(crate::ui::icon::icon(Icon::X, 14.0)).center(20), 6.0, look, move |status| Appearance {
            paint: if matches!(status, Status::Hovered | Status::Pressed) { Paint::fill(l.press) } else { Paint::NONE },
            ink: if matches!(status, Status::Hovered | Status::Pressed) { l.ink } else { l.ink_3 },
        })
        .on_press(act(b, Action::DeleteNotice(Some(n.id))));
    let hovered = pressable(body(tip(remove, "Remove", look)), 10.0, look, move |status| Appearance {
        paint: Paint::fill(if status == Status::Pressed { l.press } else { l.hover }),
        ink: l.ink,
    })
    .width(Fill)
    .on_press(msg(b, Message::Follow(n.clone())));
    crate::ui::reveal::reveal(body(dot), hovered)
}

/// Artwork when there is some, with whoever caused it tucked in the corner; or their picture; or
/// what kind of notice it is.
fn notice_thumb<'a>(b: &'a Browsing, n: &'a Notice, look: &Look) -> View<'a> {
    let avatar = |actor: &'a Person, size: f32| {
        watch_image(
            b,
            actor.avatar.as_deref(),
            media::avatar(&actor.username, actor.avatar.as_deref().and_then(|p| b.images.get(p)), size, None, look),
        )
    };
    if let Some(image) = &n.image {
        let height = if matches!(n.kind.as_str(), "CLIP" | "CLIP_READY") { 36.0 } else { 54.0 };
        let art = picture(b, Some(image), 36.0, height, 7.0, look);
        let Some(actor) = &n.actor else { return art };
        // The badge hangs 6px past the corner, as `-right-1.5 -bottom-1.5` does.
        let float = look.float;
        let badge = container(avatar(actor, 18.0)).padding(2).style(move |_| container::Style {
            background: Some(float.into()),
            border: iced_core::Border { radius: 11.0.into(), ..Default::default() },
            ..Default::default()
        });
        return iced_widget::Stack::with_children([
            container(art).width(42).height(height + 6.0).boxed(),
            container(badge).width(42).height(height + 6.0).align_right(42).align_bottom(height + 6.0).boxed(),
        ])
        .boxed();
    }
    if let Some(actor) = &n.actor {
        return avatar(actor, 36.0);
    }
    let (glyph, color) = notice_kind(n, look);
    squircle(container(crate::ui::icon::icon(glyph, 16.0).color(color)).center(36), 9.0, look).fill(look.panel).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Api, Error};
    use crate::window_state::WindowState;

    #[test]
    fn search_failure_keeps_local_actions_and_retry_restores_results() {
        let api = Api::new(url::Url::parse("http://localhost:3000").unwrap(), None).unwrap();
        let mut app = App::new(Route::Home, WindowState::default());
        let mut effects = vec![];
        app.query = "Notifications".into();
        app.browsing.search_query = app.query.clone();
        let key = Key::Search(app.query.clone());
        let load = |b: &mut Browsing, result, effects: &mut Vec<_>| {
            let message = Message::Loaded(b.generation, key.clone(), b.cache[&key].serial, result);
            b.update(message, &api, &Route::Home, effects);
        };
        app.browsing.ensure(key.clone(), &api, &mut effects);
        load(&mut app.browsing, Err(Error::message("Offline")), &mut effects);
        assert!(matches!(search_status(&app), SearchStatus::Failed(k) if k == key));
        assert!(palette(&app).iter().any(|item| item.group == "Actions"));

        app.query.push('s');
        assert!(matches!(search_status(&app), SearchStatus::Loading));
        app.query.pop();
        app.browsing.update(Message::Retry(key.clone()), &api, &Route::Home, &mut effects);
        app.browsing.ensure(key.clone(), &api, &mut effects);
        assert!(matches!(search_status(&app), SearchStatus::Loading));
        assert!(palette(&app).iter().any(|item| item.group == "Actions"));
        let data = serde_json::from_value(json!({"search":{"titles":[{"name":"Notifications"}],"videos":[]}})).unwrap();
        load(&mut app.browsing, Ok(std::sync::Arc::new(data)), &mut effects);
        assert!(matches!(search_status(&app), SearchStatus::Ready));
        assert!(palette(&app).iter().any(|item| item.group == "Titles"));
    }
}
