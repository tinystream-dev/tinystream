// SPDX-License-Identifier: AGPL-3.0-or-later

//! What floats over the page: dialogs (`Dialog`), toasts (`feedback.tsx`) and dropdowns (`Select`).

use iced_core::{Alignment, Event, Length, Padding, Rectangle, Theme, Widget as CoreWidget, mouse};
use iced_widget::{Column, Element, Renderer, Row, Widget, container, mouse_area, opaque, row, space, stack};

use super::controls::{button, icon_button, panel};
use super::effects::{Entrance, enter};
use super::icon::{Icon, icon};
use super::squircle::squircle;
use super::text::{self as type_, MEDIUM, text, truncate};
use super::theme::Look;

/// How far menus keep from the window's edges.
pub const EDGE: f32 = 8.0;

/// Where something `size` long starts along a side of the window `room` long: at `at` if it fits,
/// otherwise as near as it can while keeping `EDGE` from both ends.
pub fn fit(at: f32, size: f32, room: f32) -> f32 {
    at.min(room - size - EDGE).max(EDGE)
}

/// Handles mouse events for an open menu overlay: dismisses on any outside button press, forwards
/// events to the menu content, closes on a captured left-release, and absorbs mouse events over
/// `area` so hover and scroll do not leak to widgets behind it. Returns `true` when the menu
/// should close.
pub(super) fn menu_mouse<Message>(
    event: &Event,
    cursor: mouse::Cursor,
    area: Rectangle,
    shell: &mut iced_core::Shell<'_, Message>,
    forward: impl FnOnce(&mut iced_core::Shell<'_, Message>),
) -> bool {
    let over = cursor.is_over(area);
    if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_))) && !over {
        shell.capture_event();
        shell.request_redraw();
        return true;
    }
    forward(shell);
    let picked =
        shell.is_event_captured() && matches!(event, Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)));
    if picked {
        shell.request_redraw();
    }
    if over && matches!(event, Event::Mouse(_)) {
        shell.capture_event();
    }
    picked
}

/// A centred floating panel over the dimmed page; a click outside closes it (`Dialog`).
pub fn dialog<'a, Message: Clone + 'a>(
    content: impl CoreWidget<Message, Theme, Renderer> + 'a,
    width: f32,
    on_close: Message,
    look: &Look,
) -> Element<'a, Message> {
    let scrim = look.scrim();
    let backdrop = mouse_area(
        container(space().width(Length::Fill).height(Length::Fill))
            .style(move |_| container::Style { background: Some(scrim.into()), ..container::Style::default() }),
    )
    .on_press(on_close);
    let floating = enter(panel(content, 20.0, look).padding(20).width(Length::Fill), Entrance::pop(look), look);
    stack![
        backdrop,
        container(opaque(container(floating).width(Length::Fill.max(width))))
            .center_x(Length::Fill)
            .padding(Padding { top: 64.0, ..Padding::ZERO })
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

/// `ask()`'s dialog: a question, and whether to go ahead.
pub fn confirm<'a, Message: Clone + 'a>(
    title: &'a str,
    body: Option<&'a str>,
    action: &'a str,
    danger: bool,
    answer: impl Fn(bool) -> Message,
    look: &Look,
) -> Element<'a, Message> {
    let mut content = Column::new().push(text(title, type_::S15, look.ink).font(MEDIUM).boxed());
    if let Some(body) = body {
        content = content.push(
            container(text(body, type_::SM, look.ink_2).line_height(iced_core::text::LineHeight::Relative(1.625)))
                .padding(Padding { top: 6.0, ..Padding::ZERO })
                .boxed(),
        );
    }
    let go = button(action, look).primary();
    let go = if danger { go.variant(super::controls::Variant::Danger) } else { go };
    content = content.push(
        container(
            row![button("Cancel", look).plain().on_press(answer(false)).boxed(), go.on_press(answer(true)).boxed()]
                .spacing(8),
        )
        .align_right(Length::Fill)
        .padding(Padding { top: 24.0, ..Padding::ZERO })
        .boxed(),
    );
    dialog(content, 384.0, answer(false), look)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Quiet,
    Ok,
    Danger,
}

/// A passing notice, bottom right.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub title: String,
    pub body: Option<String>,
    pub tone: Tone,
}

/// The toasts on screen, newest at the bottom.
pub fn toasts<'a, Message: Clone + 'a>(
    toasts: &'a [Toast],
    dismiss: impl Fn(u64) -> Message,
    look: &Look,
) -> Element<'a, Message> {
    let cards = toasts.iter().map(|toast| {
        let mut content = Row::new().spacing(12).align_y(Alignment::Center);
        let tone = match toast.tone {
            Tone::Ok => Some((Icon::CircleCheck, look.ok)),
            Tone::Danger => Some((Icon::CircleAlert, look.danger)),
            Tone::Quiet => None,
        };
        if let Some((glyph, color)) = tone {
            content = content.push(icon(glyph, 18.0).color(color).boxed());
        }
        let mut words = Column::new().push(truncate(toast.title.as_str(), type_::SM, look.ink).font(MEDIUM).boxed());
        if let Some(body) = &toast.body {
            words = words.push(
                container(
                    text(body.as_str(), type_::XS, look.ink_2)
                        .line_height(iced_core::text::LineHeight::Relative(1.625)),
                )
                .padding(Padding { top: 2.0, ..Padding::ZERO })
                .boxed(),
            );
        }
        content = content.push(words.width(Length::Fill).boxed());
        let card = squircle(
            row![content, icon_button(Icon::X, "Dismiss", Some(dismiss(toast.id)), look)]
                .spacing(8)
                .align_y(Alignment::Center),
            16.0,
            look,
        )
        .fill(look.float)
        .material(look.material())
        .edge()
        .lift()
        .padding(Padding { top: 10.0, right: 8.0, bottom: 10.0, left: 12.0 })
        .width(Length::Fill);
        enter(container(card).width(Length::Fill.max(384)), Entrance::rise(), look)
    });
    container(Column::with_children(cards).spacing(8).align_x(Alignment::End).width(384))
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(20)
        .boxed()
}

pub use super::select::select;

/// A sheet attached to the right edge, with the same material and dismiss behavior as a dialog.
pub fn sheet<'a, Message: Clone + 'a>(
    content: impl CoreWidget<Message, Theme, Renderer> + 'a,
    on_close: Message,
    look: &Look,
) -> Element<'a, Message> {
    let scrim = look.scrim();
    let backdrop = mouse_area(
        container(space().width(Length::Fill).height(Length::Fill))
            .style(move |_| container::Style { background: Some(scrim.into()), ..container::Style::default() }),
    )
    .on_press(on_close);
    let surface = panel(content, 20.0, look).padding(24).width(Length::Fill).height(Length::Fill);
    stack![
        backdrop,
        container(opaque(container(surface).width(Length::Fill.max(440)).height(Length::Fill)))
            .align_right(Length::Fill)
            .height(Length::Fill)
            .padding(12)
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod tests {
    use iced_core::{Point, Size, window};

    use super::*;

    fn run(
        event: &Event,
        cursor: mouse::Cursor,
        area: Rectangle,
        forward: impl FnOnce(&mut iced_core::Shell<'_, ()>),
    ) -> (bool, bool) {
        let waker = iced_core::shell::Waker::new(|| {});
        let mut bus = iced_core::shell::Bus::new();
        let mut shell = iced_core::Shell::new(&window::Headless, waker, &mut bus);
        let closed = menu_mouse(event, cursor, area, &mut shell, forward);
        (closed, shell.is_event_captured())
    }

    #[test]
    fn menu_mouse_captures_hover_and_scroll_over_open_area() {
        let area = Rectangle::new(Point::new(10.0, 20.0), Size::new(200.0, 150.0));
        let inside = mouse::Cursor::Available(Point::new(50.0, 60.0));
        let outside = mouse::Cursor::Available(Point::new(5.0, 5.0));

        for event in [
            Event::Mouse(mouse::Event::CursorMoved { position: Point::new(50.0, 60.0) }),
            Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 } }),
        ] {
            assert_eq!(run(&event, inside, area, |_| {}), (false, true));
            assert_eq!(run(&event, outside, area, |_| {}), (false, false));
        }
    }

    #[test]
    fn menu_mouse_dismisses_on_any_outside_button_press() {
        let area = Rectangle::new(Point::new(10.0, 20.0), Size::new(200.0, 150.0));
        let outside = mouse::Cursor::Available(Point::new(5.0, 5.0));

        for button in [mouse::Button::Left, mouse::Button::Right, mouse::Button::Middle] {
            let mut forwarded = false;
            let event = Event::Mouse(mouse::Event::ButtonPressed(button));
            let (closed, captured) = run(&event, outside, area, |_| forwarded = true);
            assert!(closed, "{button:?} outside should dismiss");
            assert!(captured, "{button:?} outside should capture");
            assert!(!forwarded);
        }
    }

    #[test]
    fn menu_mouse_only_closes_on_left_release_captured_by_item() {
        let area = Rectangle::new(Point::new(10.0, 20.0), Size::new(200.0, 150.0));
        let inside = mouse::Cursor::Available(Point::new(50.0, 60.0));
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));

        assert_eq!(run(&release, inside, area, |_| {}), (false, true));
        assert_eq!(run(&release, inside, area, |shell| shell.capture_event()), (true, true));
    }
}
