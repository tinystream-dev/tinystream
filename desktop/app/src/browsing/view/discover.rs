// SPDX-License-Identifier: AGPL-3.0-or-later

use iced_widget::column;

use super::*;

/// The kinds the Add media page filters by, as the server names them.
const MEDIA_KINDS: &[&str] = &["", "SHOW", "MOVIE", "BOOK", "MUSIC"];
pub(super) fn kind_label(kind: &str) -> &str {
    match kind {
        "SHOW" => "Show",
        "MOVIE" => "Movie",
        "BOOK" => "Book",
        "MUSIC" => "Music",
        other => other,
    }
}
fn kind_plural(kind: &str) -> &str {
    match kind {
        "" => "All media",
        "SHOW" => "Shows",
        "MOVIE" => "Movies",
        "BOOK" => "Books",
        "MUSIC" => "Music",
        other => other,
    }
}
/// `MediaHoverDetails`: what the item is, in one line.
pub(super) fn media_facts(item: &AddMediaItem) -> String {
    [
        Some(kind_label(&item.kind).to_owned()),
        item.year.map(|y| y.to_string()),
        item.format.clone(),
        item.size.filter(|n| *n > 0).map(bytes),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}
pub(super) fn media_source(item: &AddMediaItem) -> String {
    match item.seeders {
        Some(n) => format!("{} · {n} seeders", item.source),
        None => item.source.clone(),
    }
}

pub(super) fn discover<'a>(b: &'a Browsing, look: &Look) -> View<'a> {
    let can = b.can();
    let can_download = can.manage_shows || can.downloads;
    let name = if can_download { "Add media" } else { "Request media" };
    if !can_download && !can.request {
        return column![heading(name, look), layout::empty("You can't add or request media", None, look)].boxed();
    }
    let key = b.add_media_key();
    let fetching = b.discover_input.trim() != b.query || b.cache.get(&key).is_some_and(|e| e.pending);
    let shown = b.data(&key).or_else(|| b.previous_discover.as_ref().and_then(|k| b.data(k)));
    let catalog = shown.and_then(|d| d.add_media.as_ref());
    let l = *look;
    let field = row![
        crate::ui::icon::icon(Icon::Search, 18.0).color(look.ink_3),
        iced_widget::text_input("Search RSS or Torznab sources", &b.discover_input)
            .id("discover-query")
            .on_input(move |q| msg(b, Message::Query(q)))
            .size(15)
            .padding([14, 0])
            .style(move |_, _| iced_widget::text_input::Style {
                background: iced_core::Background::Color(Color::TRANSPARENT),
                border: iced_core::Border::default(),
                placeholder: l.ink_3,
                value: l.ink,
                selection: l.selection,
            })
    ]
    .push(if fetching { spinner(16.0, look) } else { space().boxed() })
    .spacing(12)
    .align_y(Alignment::Center);
    let mut controls =
        row![squircle(field, 14.0, look).fill(look.raised).edge().padding([0, 16]).height(48).width(Fill)]
            .spacing(8)
            .align_y(Alignment::Center);
    if let Some(c) = catalog
        && c.sources.len() > 1
    {
        let sources: Vec<String> = std::iter::once(String::new()).chain(c.sources.iter().cloned()).collect();
        controls = controls.push(
            container(crate::ui::select::select(
                Some(b.media_source.clone()),
                sources,
                |s| if s.is_empty() { "All sources".into() } else { s.clone() },
                move |s| msg(b, Message::MediaSource(s)),
                look,
            ))
            .width(192)
            .boxed(),
        );
    }
    let kind = MEDIA_KINDS.iter().copied().find(|k| *k == b.media_kind);
    controls = controls.push(
        container(crate::ui::select::select(
            kind,
            MEDIA_KINDS,
            |k| kind_plural(k).to_owned(),
            move |k| msg(b, Message::MediaKind(k.into())),
            look,
        ))
        .width(176)
        .boxed(),
    );
    let title = page_title(name, None, look);
    let mut page = column![controls];
    let Some(c) = catalog else {
        if b.query.chars().count() != 1 {
            page = page.push(pending(b, &key, look));
        }
        return column![title, page.spacing(20)].boxed();
    };
    if let Some(error) = b.cache.get(&key).and_then(|e| e.error.as_ref()) {
        page = page.push(text(error.as_str(), ty::SM, look.danger).boxed());
    }
    if !c.errors.is_empty() {
        page = page.push(
            text(format!("Some sources couldn't be reached: {}", c.errors.join(" · ")), ty::XS, look.warn).boxed(),
        );
    }
    if !c.has_sources {
        page = page.push(layout::empty(
            "No RSS or Torznab sources yet",
            Some("Add an RSS feed or Torznab indexer in Settings to browse and download media here."),
            look,
        ));
        if b.viewer().is_some_and(|v| v.is_admin) {
            page = page.push(
                container(
                    button("Open Settings", look).primary().on_press(AppMessage::Navigate(Route::Settings)).boxed(),
                )
                .center_x(Fill)
                .boxed(),
            );
        }
        return column![title, page.spacing(20)].boxed();
    }
    if b.query.is_empty() && b.media_kind.is_empty() {
        let total = c.shows.len() + c.movies.len() + c.books.len() + c.music.len();
        if total == 0 {
            page = page.push(layout::empty(
                "No items returned from your sources",
                Some("Your configured RSS or Torznab feeds didn't return any releases right now."),
                look,
            ));
        }
        for (name, items, square, show_kind) in [
            ("Recommended for you", &c.recommendations, false, true),
            ("Shows", &c.shows, false, false),
            ("Movies", &c.movies, false, false),
            ("Books", &c.books, false, false),
            ("Music", &c.music, true, false),
        ] {
            if items.is_empty() {
                continue;
            }
            let width = if square { 160 } else { 152 };
            page = page.push(section(
                name,
                shelf(
                    b,
                    format!("add-media/{name}"),
                    items
                        .iter()
                        .map(|item| container(media_card(b, item, square, show_kind, look)).width(width).boxed())
                        .collect(),
                    look,
                ),
                look,
            ));
        }
    } else {
        let results: Vec<&AddMediaItem> = if b.media_kind.is_empty() {
            c.shows.iter().chain(&c.movies).chain(&c.books).chain(&c.music).collect()
        } else {
            c.kind(&b.media_kind).iter().collect()
        };
        if results.is_empty() {
            let plural = kind_plural(&b.media_kind).to_lowercase();
            let empty = if b.query.is_empty() {
                format!("No {plural} found")
            } else if b.media_kind.is_empty() {
                format!("Nothing called “{}”", b.query)
            } else {
                format!("Nothing called “{}” in {plural}", b.query)
            };
            page = page.push(layout::empty(empty, None, look));
        } else {
            let square = b.media_kind == "MUSIC";
            let show_kind = b.media_kind.is_empty();
            let l = *look;
            page = page
                .push(layout::poster_grid(results.len(), move |i| media_card(b, results[i], square, show_kind, &l)));
        }
    }
    column![title, page.spacing(20)].boxed()
}
/// `AddMediaCard`: a release from the sources, opened into its download dialog.
fn media_card<'a>(b: &'a Browsing, item: &'a AddMediaItem, square: bool, show_kind: bool, look: &Look) -> View<'a> {
    let can = b.can();
    let can_download = can.manage_shows || can.downloads;
    let status = if item.in_library {
        Some("In your library")
    } else if item.downloading {
        Some("Downloading")
    } else {
        None
    };
    let size = item.size.filter(|n| *n > 0).map(bytes);
    let caption = if let Some(because) = &item.because {
        format!("Like {because}")
    } else if show_kind {
        [Some(kind_label(&item.kind).to_owned()), item.year.map(|y| y.to_string()).or(item.format.clone()).or(size)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    } else {
        [Some(item.subtitle.clone().or(item.format.clone()).unwrap_or_else(|| item.source.clone())), size]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let picture = item.poster.as_deref().and_then(|p| b.images.get(p)).cloned();
    let missing = picture.is_none();
    let art = crate::ui::tilt::art(picture, 14.0, if square { 1.0 } else { 1.5 }, look);
    let mut layers = vec![art.boxed()];
    if missing {
        layers.push(
            container(text(&item.title, ty::S15, look.ink_2).font(MEDIUM))
                .align_bottom(Fill)
                .padding(12)
                .width(Fill)
                .boxed(),
        );
    }
    if let Some(status) = status {
        layers.push(container(badge(status, Tone::Media, look)).align_right(Fill).padding(8).boxed());
    }
    let card = card_button(look)
        .content(
            column![
                iced_widget::Stack::with_children(layers),
                truncate(&item.title, ty::S13, look.ink).font(MEDIUM),
                truncate(caption, ty::XS, look.ink_3)
            ]
            .spacing(6),
        )
        .plain()
        .on_press(msg(b, Message::Dialog(Some(Dialog::AddMedia(std::sync::Arc::new(item.clone()))))))
        .boxed();
    let hint = if item.in_library {
        Some("In your library")
    } else if item.downloading {
        Some("Downloading")
    } else if can_download {
        Some("Click to download")
    } else {
        None
    };
    let mut details = column![text(&item.title, ty::S15, look.ink).font(SEMIBOLD)].spacing(8);
    if let Some(subtitle) = &item.subtitle {
        details = details.push(text(subtitle, ty::S13, look.ink_2).boxed());
    }
    details = details.push(text(media_facts(item), ty::XS, look.ink_3).boxed());
    if let Some(because) = &item.because {
        details = details.push(text(format!("Similar to {because}"), ty::XS, look.ink_2).boxed());
    }
    if let Some(overview) = &item.overview {
        details = details.push(text(overview, ty::S13, look.ink_2).boxed());
    }
    details = details.push(text(&item.raw_title, ty::XS, look.ink_3).boxed());
    if let Some(hint) = hint {
        details = details.push(
            row![text(hint, ty::XS, look.ink_3).width(Fill), text(media_source(item), ty::XS, look.ink_3)].boxed(),
        );
    }
    iced_widget::tooltip(
        watch_image(b, item.poster.as_deref(), card),
        panel(details, 14.0, look).padding(16).width(320),
        iced_widget::tooltip::Position::FollowCursor,
    )
    .boxed()
}
pub(super) fn discover_card<'a>(b: &'a Browsing, r: &'a Discover, look: &Look) -> View<'a> {
    let status = if r.title_id.is_some() {
        Some("In your library")
    } else if r.series_id.is_some() && r.monitor.as_deref().is_some_and(|m| m != "NONE") {
        Some("Downloading")
    } else if r.request_state.as_deref() == Some("PENDING") {
        Some("Requested")
    } else {
        None
    };
    let action = if let Some(id) = r.title_id {
        Some(AppMessage::Navigate(Route::Title(id as u64)))
    } else if status.is_none() && r.category != "MOVIES" && (b.can().manage_shows || b.can().request) {
        Some(msg(b, Message::Dialog(Some(Dialog::Pick(std::sync::Arc::new(r.clone()))))))
    } else {
        None
    };
    let art = crate::ui::tilt::art(r.poster.as_deref().and_then(|p| b.images.get(p)).cloned(), 14.0, 1.5, look);
    let mut layers = vec![art.boxed()];
    if let Some(status) = status {
        layers.push(container(badge(status, Tone::Media, look)).align_right(Fill).padding(8).boxed());
    }
    let card = card_button(look)
        .content(
            column![
                iced_widget::Stack::with_children(layers),
                truncate(&r.name, ty::S13, look.ink).font(MEDIUM),
                truncate(
                    format!(
                        "{} · {}",
                        media_label(&r.category),
                        r.because
                            .as_ref()
                            .map(|s| format!("Like {s}"))
                            .unwrap_or_else(|| r.year.map(|y| y.to_string()).unwrap_or("Upcoming".into()))
                    ),
                    ty::XS,
                    look.ink_3
                )
            ]
            .spacing(6),
        )
        .plain()
        .on_press_maybe(action)
        .boxed();
    iced_widget::tooltip(
        watch_image(b, r.poster.as_deref(), card),
        panel(
            column![
                text(&r.name, ty::S15, look.ink).font(SEMIBOLD),
                text(r.overview.as_deref().unwrap_or(""), ty::S13, look.ink),
                if r.category == "MOVIES" {
                    text(
                        "Place a movie folder in your library to watch. Automatic downloads are available for shows.",
                        ty::XS,
                        look.ink_2,
                    )
                    .boxed()
                } else {
                    space().boxed()
                }
            ]
            .spacing(8),
            14.0,
            look,
        )
        .padding(16)
        .width(320),
        iced_widget::tooltip::Position::FollowCursor,
    )
    .boxed()
}
