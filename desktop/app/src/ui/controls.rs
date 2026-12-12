// SPDX-License-Identifier: AGPL-3.0-or-later

//! The pieces screens are made of, after `web/src/components/ui.tsx`.

use std::time::{Duration, Instant};

use iced_core::layout::{self, Layout};
use iced_core::widget::{Operation, Tree, tree};
use iced_core::{
    Alignment, Background, Border, Color, Event, Length, Padding, Point, Rectangle, Renderer as _, Size, Theme, Vector,
    Widget as CoreWidget, mouse, renderer, window,
};
use iced_wgpu::graphics::geometry::Renderer as _;
use iced_widget::canvas::path::Arc;
use iced_widget::canvas::{LineCap, Path, Stroke};
use iced_widget::{Element, Renderer, Row, Widget, column, container, row, space, text_input, tooltip};

use super::icon::{Icon, icon};
use super::liquid::{self, Liquid};
use super::pressable::{Appearance, Status, pressable};
use super::squircle::{Keyed, Paint, squircle};
use super::text::{self as type_, MEDIUM, inherit, text};
use super::theme::{Look, Rounded, Style};
use super::thumb::Thumb;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Variant {
    Primary,
    #[default]
    Quiet,
    Plain,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scale {
    Sm,
    #[default]
    Md,
    Lg,
}

/// Disabled things fade to 40%, as `disabled:opacity-40`.
fn fade(color: Color, disabled: bool) -> Color {
    if disabled { color.scale_alpha(0.4) } else { color }
}

/// How a button of `variant` looks in `status`.
pub fn button_style(look: &Look, variant: Variant) -> impl Fn(Status) -> Appearance + 'static {
    let look = *look;
    move |status| {
        let disabled = status == Status::Disabled;
        let glass = look.style == Style::Glass && !disabled;
        let (fill, material, ink, edge) = match (variant, status) {
            (Variant::Primary, Status::Hovered) => (
                Some(look.accent_hover),
                glass.then(|| look.tinted_glass(look.accent_hover)).flatten(),
                look.on_accent,
                false,
            ),
            (Variant::Primary, Status::Pressed) => {
                let c = look.accent.scale_alpha(0.85);
                (Some(c), glass.then(|| look.tinted_glass(c)).flatten(), look.on_accent, false)
            },
            (Variant::Primary, _) => {
                (Some(look.accent), glass.then(|| look.tinted_glass(look.accent)).flatten(), look.on_accent, false)
            },
            (Variant::Quiet, Status::Hovered) => {
                (Some(look.float), glass.then(|| look.control_glass(look.float)).flatten(), look.ink, true)
            },
            (Variant::Quiet, Status::Pressed) => {
                (Some(look.press), glass.then(|| look.control_glass(look.press)).flatten(), look.ink, true)
            },
            (Variant::Quiet, _) => {
                (Some(look.panel), glass.then(|| look.control_glass(look.panel)).flatten(), look.ink, true)
            },
            (Variant::Plain, Status::Hovered) => {
                (Some(look.hover), glass.then(|| look.control_glass(look.hover)).flatten(), look.ink, false)
            },
            (Variant::Plain, Status::Pressed) => {
                (Some(look.press), glass.then(|| look.control_glass(look.press)).flatten(), look.ink, false)
            },
            (Variant::Plain, _) => (None, None, look.ink_2, false),
            (Variant::Danger, Status::Hovered) => {
                let c = look.danger.scale_alpha(if glass { 0.24 } else { 0.1 });
                (Some(c), glass.then(|| look.tinted_glass(c)).flatten(), look.danger, false)
            },
            (Variant::Danger, Status::Pressed) => {
                let c = look.danger.scale_alpha(if glass { 0.34 } else { 0.15 });
                (Some(c), glass.then(|| look.tinted_glass(c)).flatten(), look.danger, false)
            },
            (Variant::Danger, _) => (None, None, look.danger, false),
        };
        Appearance {
            paint: Paint { fill: fill.map(|c| fade(c, disabled)), material, edge: edge && !disabled, ..Paint::NONE },
            ink: fade(ink, disabled),
        }
    }
}

/// `<Button>`.
pub struct Button<'a, Message> {
    look: Look,
    variant: Variant,
    scale: Scale,
    icon: Option<Icon>,
    label: Option<String>,
    width: Length,
    radius: Option<f32>,
    on_press: Option<Message>,
    content: Option<Element<'a, Message>>,
}

pub fn button<'a, Message>(label: impl Into<String>, look: &Look) -> Button<'a, Message> {
    Button {
        look: *look,
        variant: Variant::Quiet,
        scale: Scale::Md,
        icon: None,
        label: Some(label.into()),
        width: Length::Shrink,
        radius: None,
        on_press: None,
        content: None,
    }
}

impl<'a, Message: Clone + 'a> Button<'a, Message> {
    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    pub fn primary(self) -> Self {
        self.variant(Variant::Primary)
    }

    pub fn plain(self) -> Self {
        self.variant(Variant::Plain)
    }

    pub fn danger(self) -> Self {
        self.variant(Variant::Danger)
    }

    pub fn scale(mut self, scale: Scale) -> Self {
        self.scale = scale;
        self
    }

    pub fn small(self) -> Self {
        self.scale(Scale::Sm)
    }

    pub fn large(self) -> Self {
        self.scale(Scale::Lg)
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// `w-full`.
    pub fn fill(mut self) -> Self {
        self.width = Length::Fill;
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }

    /// Something other than an icon and a label, like a spinner.
    pub fn content(mut self, content: impl CoreWidget<Message, Theme, Renderer> + 'a) -> Self {
        self.content = Some(CoreWidget::_boxed(content));
        self
    }

    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }
}

impl<'a, Message: Clone + 'a> Button<'a, Message> {
    pub fn boxed(self) -> Element<'a, Message> {
        let b = self;
        let (height, pad, size, gap, glyph) = match b.scale {
            Scale::Sm => (28.0, 10.0, type_::S13, 6.0, 14.0),
            Scale::Md => (32.0, 12.0, type_::SM, 8.0, 16.0),
            Scale::Lg => (44.0, 20.0, type_::S15, 10.0, 18.0),
        };
        let content = b.content.unwrap_or_else(|| {
            let mut label = Row::new().spacing(gap).align_y(Alignment::Center);
            if let Some(i) = b.icon {
                label = label.push(icon(i, glyph).boxed());
            }
            if let Some(words) = b.label.filter(|l| !l.is_empty()) {
                let words = inherit(words, size).wrapping(iced_core::text::Wrapping::None);
                label = label.push(if b.scale == Scale::Lg { words.font(MEDIUM) } else { words }.boxed());
            }
            label.boxed()
        });
        let inner = container(content).center_y(Length::Fill);
        let inner = if b.width == Length::Fill { inner.center_x(Length::Fill) } else { inner };
        let pill = b.look.style == Style::Glass && b.radius.is_none();
        let radius =
            if pill { height / 2.0 } else { b.radius.unwrap_or(if b.scale == Scale::Lg { 14.0 } else { 9.0 }) };
        let widget = pressable(inner, radius, &b.look, button_style(&b.look, b.variant))
            .width(b.width)
            .height(height)
            .padding([0.0, pad])
            .on_press_maybe(b.on_press);
        if pill { widget.round().boxed() } else { widget.boxed() }
    }
}

/// `<IconButton>`: a square of an icon, with its label as a tip.
pub fn icon_button<'a, Message: Clone + 'a>(
    glyph: Icon,
    label: &'a str,
    message: Option<Message>,
    look: &Look,
) -> Element<'a, Message> {
    let l = *look;
    let pill = l.style == Style::Glass;
    let button =
        pressable(container(icon(glyph, 16.0)).center(32), if pill { 16.0 } else { 8.0 }, look, move |status| {
            let disabled = status == Status::Disabled;
            let (fill, ink) = match status {
                Status::Hovered => (Some(l.hover), l.ink),
                Status::Pressed => (Some(l.press), l.ink),
                _ => (None, if pill { l.ink.scale_alpha(0.82) } else { l.ink_2 }),
            };
            let material = (!disabled).then_some(fill).flatten().and_then(|c| l.control_glass(c));
            Appearance { paint: Paint { fill, material, ..Paint::NONE }, ink: fade(ink, disabled) }
        })
        .on_press_maybe(message);
    let button = if pill { button.round().boxed() } else { button.boxed() };
    tip(button, label, look)
}

/// A short label under something once the pointer rests on it (`useTip`).
pub fn tip<'a, Message: 'a>(
    content: impl CoreWidget<Message, Theme, Renderer> + 'a,
    label: &'a str,
    look: &Look,
) -> Element<'a, Message> {
    let glass = look.style == Style::Glass;
    let bubble =
        squircle(text(label, type_::XS, look.ink), if glass { 10.0 } else { 0.0 }, look).padding([4, 8]).paint(Paint {
            fill: Some(look.float),
            material: look.material().map(|mut m| {
                m.bezel = 8.0;
                m.blur = 10.0;
                m
            }),
            ..Paint::NONE
        });
    let bubble = if glass { bubble.round() } else { bubble };
    let l = *look;
    let radius = look.rounded(Rounded::Md);
    tooltip(content, bubble, tooltip::Position::Bottom)
        .gap(6)
        .delay(Duration::from_millis(500))
        .style(move |_| {
            if glass {
                container::Style::default()
            } else {
                container::Style {
                    border: Border { color: l.line_strong, width: 1.0, radius: radius.into() },
                    shadow: iced_core::Shadow {
                        color: l.shade.scale_alpha(0.45),
                        offset: Vector::new(0.0, 6.0),
                        blur_radius: 16.0,
                    },
                    ..container::Style::default()
                }
            }
        })
        .boxed()
}

/// `<Panel>`: a floating layer with a squircle, lit edge and deep shadow.
pub fn panel<'a, Message: 'a>(
    content: impl CoreWidget<Message, Theme, Renderer> + 'a,
    radius: f32,
    look: &Look,
) -> super::squircle::Squircle<'a, Message> {
    squircle(content, radius, look).fill(look.float).material(look.material()).edge().lift()
}

/// `<Field>`: a label over a control, with an optional hint under it.
pub fn field<'a, Message: 'a>(
    label: &'a str,
    control: impl CoreWidget<Message, Theme, Renderer> + 'a,
    hint: Option<&'a str>,
    look: &Look,
) -> Element<'a, Message> {
    let mut field = column![
        container(text(label, type_::S13, look.ink_2)).padding(Padding { bottom: 6.0, ..Padding::ZERO }),
        control
    ];
    if let Some(hint) = hint {
        field = field.push(
            container(text(hint, type_::XS, look.ink_3).line_height(iced_core::text::LineHeight::Relative(1.625)))
                .padding(Padding { top: 6.0, ..Padding::ZERO })
                .boxed(),
        );
    }
    field.width(Length::Fill).boxed()
}

/// `<Input>`: a text field in a raised squircle.
pub fn input<'a, Message: Clone + 'a>(
    id: &'static str,
    value: &'a str,
    placeholder: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    look: &Look,
) -> Input<'a, Message> {
    Input {
        id: id.into(),
        value: value.into(),
        placeholder: placeholder.into(),
        on_input: Box::new(on_input),
        on_submit: None,
        secure: false,
        look: *look,
    }
}

pub fn owned_input<'a, Message: Clone + 'a>(
    id: impl Into<String>,
    value: String,
    on_input: impl Fn(String) -> Message + 'a,
    look: &Look,
) -> Input<'a, Message> {
    Input {
        id: id.into(),
        value: value.into(),
        placeholder: "".into(),
        on_input: Box::new(on_input),
        on_submit: None,
        secure: false,
        look: *look,
    }
}

pub struct Input<'a, Message> {
    id: String,
    value: std::borrow::Cow<'a, str>,
    placeholder: std::borrow::Cow<'a, str>,
    on_input: Box<dyn Fn(String) -> Message + 'a>,
    on_submit: Option<Message>,
    secure: bool,
    look: Look,
}

impl<'a, Message> Input<'a, Message> {
    pub fn placeholder(mut self, placeholder: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn secure(mut self) -> Self {
        self.secure = true;
        self
    }

    pub fn on_submit(mut self, message: Message) -> Self {
        self.on_submit = Some(message);
        self
    }
}

impl<'a, Message: Clone + 'a> Input<'a, Message> {
    pub fn boxed(self) -> Element<'a, Message> {
        let i = self;
        let look = i.look;
        let mut field = text_input(i.placeholder, i.value)
            .id(i.id)
            .secure(i.secure)
            .on_input(i.on_input)
            .size(type_::SM.px)
            .line_height(iced_core::text::LineHeight::Absolute(20.0.into()))
            .padding([8, 12])
            .style(move |_: &Theme, status| text_input::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border {
                    color: if matches!(status, text_input::Status::Focused { .. }) {
                        look.focus
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 2.0,
                    radius: look.radius(9.0).into(),
                },
                placeholder: look.ink_3,
                value: look.ink,
                selection: look.selection,
            });
        if let Some(message) = i.on_submit {
            field = field.on_submit(message);
        }
        squircle(container(field).center_y(36), 9.0, &look).fill(look.raised).edge().width(Length::Fill).boxed()
    }
}

/// `<Toggle>`: a switch.
pub fn toggle<'a, Message: Clone + 'a>(
    on: bool,
    message: impl Fn(bool) -> Message,
    look: &Look,
) -> Element<'a, Message> {
    let l = *look;
    if l.style == Style::Glass && super::backdrop::available() {
        let knob = Knob { on, toggle: message(!on), look: l };
        return pressable(knob, 12.0, look, move |_| Appearance { paint: Paint::NONE, ink: l.ink })
            .round()
            .on_press(message(!on))
            .boxed();
    }
    let knob = container(space().width(16).height(16)).style(move |_| container::Style {
        background: Some((if on { l.on_accent } else { l.ink_2 }).into()),
        border: Border::default().rounded(8),
        ..container::Style::default()
    });
    let track = row![space().width(if on { 16 } else { 2 }), knob].padding(Padding { top: 2.0, ..Padding::ZERO });
    pressable(container(track).width(34).height(20), 10.0, look, move |status| Appearance {
        paint: Paint::fill(fade(if on { l.accent } else { l.press }, status == Status::Disabled)),
        ink: l.ink,
    })
    .round()
    .on_press(message(!on))
    .boxed()
}

/// A Glass toggle's track and knob: the knob is liquid glass, solid at rest and clearing as it
/// lifts while it slides over, and it can be dragged across.
struct Knob<Message> {
    on: bool,
    toggle: Message,
    look: Look,
}

#[derive(Default)]
struct KnobState {
    thumb: Option<Thumb>,
    /// When it last moved.
    then: Option<Instant>,
    /// Where it was grabbed, and whether it's been dragged since.
    grabbed: Option<f32>,
    dragged: bool,
}

impl<Message> Knob<Message> {
    const INSET: f32 = 2.0;
    const KNOB: f32 = 20.0;
    const SIZE: Size = Size { width: 44.0, height: 24.0 };

    /// Where the knob rests, across the track.
    fn rest(on: bool) -> (f32, f32) {
        if on {
            (Self::SIZE.width - Self::INSET - Self::KNOB, Self::SIZE.width - Self::INSET)
        } else {
            (Self::INSET, Self::INSET + Self::KNOB)
        }
    }

    /// How far over it is, from off (0) to on (1).
    fn over(thumb: &Thumb) -> f32 {
        let (left, right) = thumb.target();
        let middle = thumb.bounds(Self::INSET, Self::KNOB).center_x().max(left.min(right));
        let start = Self::INSET + Self::KNOB / 2.0;
        let span = Self::SIZE.width - 2.0 * Self::INSET - Self::KNOB;
        ((middle - start) / span).clamp(0.0, 1.0)
    }
}

impl<Message> iced_core::widget::Meta for Knob<Message> {}

impl<Message: Clone> CoreWidget<Message, Theme, Renderer> for Knob<Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<KnobState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(KnobState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(Self::SIZE.width), Length::Fixed(Self::SIZE.height))
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Self::SIZE.width, Self::SIZE.height);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<KnobState>();
        let (left, right) = Self::rest(self.on);
        let thumb = state.thumb.get_or_insert_with(|| Thumb::new(left, right));
        if !thumb.held() && thumb.target() != (left, right) {
            thumb.go(left, right);
            shell.request_redraw();
        }
        let shape = thumb.bounds(Self::INSET, Self::KNOB) + Vector::new(bounds.x, bounds.y);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.position().is_some_and(|p| shape.expand(2.0).contains(p)) =>
            {
                let x = cursor.position().map_or(0.0, |p| p.x - bounds.x);
                thumb.hold(x);
                state.grabbed = Some(x);
                state.dragged = false;
                shell.capture_event();
                shell.request_redraw();
            },
            Event::Mouse(mouse::Event::CursorMoved { .. }) if thumb.held() => {
                if let Some(p) = cursor.observe().position() {
                    let x = p.x - bounds.x;
                    state.dragged |= state.grabbed.is_some_and(|from| (x - from).abs() > 2.0);
                    thumb.drag(x, Self::INSET, Self::SIZE.width - Self::INSET);
                    shell.request_redraw();
                }
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if thumb.held() => {
                // Tapped, it toggles unless let go off it; dragged, it's on if it was let go past
                // the middle.
                let inside = cursor.observe().position().is_some_and(|p| bounds.contains(p));
                let on = if state.dragged {
                    thumb.let_go() > Self::SIZE.width / 2.0
                } else if inside {
                    !self.on
                } else {
                    self.on
                };
                if !state.dragged {
                    thumb.let_go();
                }
                state.grabbed = None;
                if on == self.on {
                    thumb.go(left, right);
                } else {
                    shell.publish(self.toggle.clone());
                }
                shell.capture_event();
                shell.request_redraw();
            },
            Event::Window(window::Event::RedrawRequested(now)) => {
                let dt = state.then.map_or(0.0, |then| now.saturating_duration_since(then).as_secs_f32());
                if thumb.step(dt, self.look.reduce_motion) {
                    state.then = Some(*now);
                    shell.request_redraw();
                } else {
                    state.then = None;
                }
            },
            _ => {},
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let l = &self.look;
        let thumb = tree.state.downcast_ref::<KnobState>().thumb.unwrap_or_else(|| {
            let (left, right) = Self::rest(self.on);
            Thumb::new(left, right)
        });
        // The track takes the accent as the knob comes over, and the knob its colour on it.
        let over = Self::over(&thumb);
        let mix = |a: Color, b: Color| super::theme::mix(b, a, over);
        let pad = Liquid::SHADOW;
        let area = bounds.expand(pad);
        let pointer = cursor.position().map(|p| Point::new(p.x - area.x, p.y - area.y));
        if let (Some(off), Some(on)) = (l.control_glass(l.press), l.tinted_glass(l.accent)) {
            let track = liquid::Blob::new(Rectangle::new(Point::new(pad, pad), bounds.size()), Self::SIZE.height / 2.0);
            let material = super::theme::Material {
                tint: mix(off.tint, on.tint),
                light: off.light + (on.light - off.light) * over,
                ..off
            };
            liquid::draw(renderer, *viewport, area, Liquid::new([track], material.into(), pointer));
        }
        let shape = thumb.bounds(Self::INSET, Self::KNOB) + Vector::new(pad, pad);
        let (blob, material) = thumb.glass(shape, Self::SIZE.height - 2.0, mix(l.ink_2, l.on_accent));
        liquid::draw(renderer, *viewport, area, Liquid::new([blob], material, pointer));
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        match &tree.state.downcast_ref::<KnobState>().thumb {
            Some(thumb) if thumb.held() => mouse::Interaction::Grabbing,
            _ if cursor.is_over(layout.bounds()) => mouse::Interaction::Pointer,
            _ => mouse::Interaction::None,
        }
    }
}

/// A checkbox.
pub fn checkbox<'a, Message: Clone + 'a>(on: bool, message: Option<Message>, look: &Look) -> Element<'a, Message> {
    let l = *look;
    let check: Element<'a, Message> = if on {
        icon(Icon::Check, 12.0).stroke(3.0).color(l.on_accent).boxed()
    } else {
        space().width(12).height(12).boxed()
    };
    pressable(container(check).center(16), 5.0, look, move |status| {
        let disabled = status == Status::Disabled;
        let fill = match (on, status) {
            (true, Status::Hovered | Status::Pressed) => l.accent_hover,
            (true, _) => l.accent,
            (false, Status::Hovered | Status::Pressed) => l.float,
            (false, _) => l.press,
        };
        let material = if !disabled && on { l.tinted_glass(fill) } else { None };
        Appearance {
            paint: Paint { fill: Some(fade(fill, disabled)), material, edge: !on && !disabled, ..Paint::NONE },
            ink: l.on_accent,
        }
    })
    .round()
    .on_press_maybe(message)
    .boxed()
}

pub const MENU_PADDING_Y: f32 = super::space::TIGHT;

/// `<MenuItem>` and the account menu's `MenuRow`: a row in a menu.
pub fn menu_item<'a, Message: Clone + 'a>(
    glyph: Option<Icon>,
    label: impl CoreWidget<Message, Theme, Renderer> + 'a,
    hint: Option<&'a str>,
    active: bool,
    message: Option<Message>,
    look: &Look,
) -> Element<'a, Message> {
    let l = *look;
    let mut content = Row::new().spacing(10).align_y(Alignment::Center);
    if let Some(glyph) = glyph {
        content = content.push(icon(glyph, 14.0).boxed());
    }
    content = content.push(container(label).width(Length::Fill).boxed());
    if let Some(hint) = hint {
        content = content.push(text(hint, type_::XS2, l.ink_3).boxed());
    }
    pressable(content, 8.0, look, move |status| {
        let hovered = matches!(status, Status::Hovered | Status::Pressed);
        let ink = if hovered || active {
            l.ink
        } else if l.style == Style::Glass {
            l.ink.scale_alpha(0.86)
        } else {
            l.ink_2
        };
        Appearance { paint: Paint { fill: (hovered || active).then_some(l.hover), ..Paint::NONE }, ink }
    })
    .width(Length::Fill)
    .padding([MENU_PADDING_Y, super::space::COMPACT])
    .on_press_maybe(message)
    .boxed()
}

/// `<ToggleChip>`: one of several choices that can be on at the same time (for a single choice, use
/// `segmented`).
pub fn toggle_chip<'a, Message: Clone + 'a>(
    label: impl AsRef<str>,
    on: bool,
    message: Message,
    look: &Look,
) -> Element<'a, Message> {
    let l = *look;
    let pill = l.style == Style::Glass;
    let widget = pressable(
        container(inherit(label.as_ref().to_owned(), type_::XS)).center_y(28),
        if pill { 14.0 } else { 8.0 },
        look,
        move |status| {
            let hovered = matches!(status, Status::Hovered | Status::Pressed);
            let (fill, material, ink) = if pill {
                let fill = if on { Some(l.press) } else { hovered.then_some(l.hover) };
                let material = if on {
                    l.control_glass(l.float)
                } else if hovered {
                    l.control_glass(l.hover)
                } else {
                    None
                };
                (fill, material, if on || hovered { l.ink } else { l.ink_2 })
            } else {
                let ink = if on {
                    l.canvas
                } else if hovered {
                    l.ink
                } else {
                    l.ink_2
                };
                (Some(if on { l.ink } else { l.panel }), None, ink)
            };
            Appearance { paint: Paint { fill, material, ..Paint::NONE }, ink }
        },
    )
    .padding([0, 10])
    .on_press(message);
    if pill { widget.round().boxed() } else { widget.boxed() }
}

/// `<Segmented>`: mutually exclusive choices, the chosen one lifted on a thumb that slides over.
pub fn segmented<'a, Message: Clone + 'a, T: Copy + PartialEq + 'a, L: AsRef<str>>(
    value: T,
    options: &[(T, L)],
    message: impl Fn(T) -> Message,
    look: &Look,
) -> Element<'a, Message> {
    segmented_with(value, options, message, 32, type_::S13, 12, false, look)
}

/// A compact `<Segmented>` (`size="sm"`).
pub fn segmented_small<'a, Message: Clone + 'a, T: Copy + PartialEq + 'a, L: AsRef<str>>(
    value: T,
    options: &[(T, L)],
    message: impl Fn(T) -> Message,
    look: &Look,
) -> Element<'a, Message> {
    segmented_with(value, options, message, 28, type_::XS, 10, false, look)
}

/// A full-width compact `<Segmented>` whose choices share the space equally.
pub fn segmented_fill<'a, Message: Clone + 'a, T: Copy + PartialEq + 'a, L: AsRef<str>>(
    value: T,
    options: &[(T, L)],
    message: impl Fn(T) -> Message,
    look: &Look,
) -> Element<'a, Message> {
    segmented_with(value, options, message, 28, type_::XS, 0, true, look)
}

#[allow(clippy::too_many_arguments)]
fn segmented_with<'a, Message: Clone + 'a, T: Copy + PartialEq + 'a, L: AsRef<str>>(
    value: T,
    options: &[(T, L)],
    message: impl Fn(T) -> Message,
    height: u32,
    font_size: type_::Size,
    pad_x: u16,
    fill: bool,
    look: &Look,
) -> Element<'a, Message> {
    let l = *look;
    let glass = l.style == Style::Glass;
    let messages: Vec<Message> = options.iter().map(|(option, _)| message(*option)).collect();
    let choices = options.iter().zip(&messages).map(|((option, label), chosen)| {
        let on = *option == value;
        let content = container(inherit(label.as_ref().to_owned(), font_size)).center_y(height).padding([0, pad_x]);
        let content = if fill { content.center_x(Length::Fill) } else { content };
        let item = pressable(content, 9.0, &l, move |status| {
            let ink = if on || matches!(status, Status::Hovered | Status::Pressed) {
                l.ink
            } else if glass {
                l.ink.scale_alpha(0.78)
            } else {
                l.ink_2
            };
            Appearance { paint: Paint::NONE, ink }
        })
        .on_press(chosen.clone());
        if fill { item.width(Length::Fill).boxed() } else { item.boxed() }
    });
    let on = options.iter().position(|(option, _)| *option == value);
    let mut row = Row::with_children(choices.collect::<Vec<_>>());
    if fill {
        row = row.width(Length::Fill);
    }
    let track = if glass {
        squircle(Segments { row, on, messages, look: l }, (height as f32 + 6.0) / 2.0, look)
            .round()
            .fill(look.raised)
            .material(look.control_glass(look.canvas))
            .padding(3)
    } else {
        squircle(Segments { row, on, messages, look: l }, 11.0, look).fill(look.raised).edge().padding(2)
    };
    if fill { track.width(Length::Fill).boxed() } else { track.boxed() }
}

/// The choices of a `Segmented`, with the thumb under (or, on Glass, over) the chosen one. The
/// thumb's leading edge springs toward a new choice and the trailing edge catches up, and in every
/// style it can be held and dragged to another choice.
struct Segments<'a, Message> {
    row: Row<Element<'a, Message>>,
    on: Option<usize>,
    /// What choosing each choice sends.
    messages: Vec<Message>,
    look: Look,
}

#[derive(Default)]
struct Slide {
    /// The thumb, relative to the choices, and when it last moved.
    thumb: Option<Thumb>,
    then: Option<Instant>,
    /// Where it was grabbed, and whether it's been dragged since.
    grabbed: Option<f32>,
    dragged: bool,
}

impl<Message> Segments<'_, Message> {
    /// Whether the thumb is liquid glass.
    fn liquid(&self) -> bool {
        self.look.style == Style::Glass && super::backdrop::available()
    }

    /// Where the thumb rests under the chosen choice, relative to the choices.
    fn rest(&self, row: Layout, choices: &[Tree]) -> Option<(f32, f32)> {
        let choice = row.iter(choices).nth(self.on?)?.0.bounds();
        let x = choice.x - row.bounds().x;
        Some((x, x + choice.width))
    }

    /// The thumb's hit box in window coordinates.
    fn hit(&self, thumb: &Thumb, track: Rectangle) -> Rectangle {
        let local = if self.liquid() {
            thumb.bounds(0.0, track.height)
        } else {
            thumb.flat_bounds(0.0, track.height, track.width)
        };
        local + Vector::new(track.x, track.y)
    }

    /// Handles holding, dragging, and stepping the thumb in every style; returns `(captured,
    /// redraw, picked)`.
    fn update_thumb(
        &self,
        slide: &mut Slide,
        event: &Event,
        row: Layout,
        choices: &[Tree],
        cursor: mouse::Cursor,
    ) -> (bool, bool, Option<usize>) {
        let Some((left, right)) = self.rest(row, choices) else {
            return (false, false, None);
        };
        let mut redraw = false;
        let thumb = slide.thumb.get_or_insert_with(|| Thumb::new(left, right));
        if !thumb.held() && thumb.target() != (left, right) {
            thumb.go(left, right);
            if self.look.reduce_motion {
                thumb.step(0.0, true);
            }
            redraw = true;
        }
        let track = row.bounds();
        let shape = self.hit(thumb, track);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.position().is_some_and(|p| shape.contains(p)) =>
            {
                let x = cursor.position().map_or(0.0, |p| p.x - track.x);
                thumb.hold(x);
                slide.grabbed = Some(x);
                slide.dragged = false;
                return (true, true, None);
            },
            Event::Mouse(mouse::Event::CursorMoved { .. }) if thumb.held() => {
                // Followed out of a scrollable too, where the cursor only levitates.
                if let Some(p) = cursor.observe().position() {
                    let x = p.x - track.x;
                    slide.dragged |= slide.grabbed.is_some_and(|from| (x - from).abs() > 3.0);
                    thumb.drag(x, 0.0, track.width);
                    redraw = true;
                }
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if thumb.held() => {
                // Dragged, it goes to the choice its middle was over; clicked, to the one clicked.
                let middle = track.x + thumb.let_go();
                slide.grabbed = None;
                let rects: Vec<_> = row.iter(choices).map(|(layout, _)| layout.bounds()).collect();
                let chosen = if std::mem::take(&mut slide.dragged) {
                    rects.iter().position(|choice| middle < choice.x + choice.width).or(rects.len().checked_sub(1))
                } else {
                    cursor.observe().position().and_then(|p| rects.iter().position(|choice| choice.contains(p)))
                };
                let picked = if let Some(chosen) = chosen
                    && Some(chosen) != self.on
                    && chosen < self.messages.len()
                {
                    Some(chosen)
                } else {
                    thumb.go(left, right);
                    None
                };
                return (true, true, picked);
            },
            Event::Window(window::Event::RedrawRequested(now)) => {
                let dt = slide.then.map_or(0.0, |then| now.saturating_duration_since(then).as_secs_f32());
                if thumb.step(dt, self.look.reduce_motion) {
                    slide.then = Some(*now);
                    redraw = true;
                } else {
                    slide.then = None;
                }
            },
            _ => {},
        }
        (false, redraw, None)
    }
}

impl<Message> iced_core::widget::Meta for Segments<'_, Message> {}

impl<Message: Clone> CoreWidget<Message, Theme, Renderer> for Segments<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Slide>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Slide::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.row));
        if self.on.is_none() {
            let slide = tree.state.downcast_mut::<Slide>();
            slide.thumb = None;
            slide.then = None;
        }
    }

    fn size(&self) -> Size<Length> {
        self.row.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.row.layout(&mut tree.children[0], renderer, limits);
        tree.size = tree.children[0].size;
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let (row, row_tree) = layout.iter_mut(&mut tree.children).next().expect("a row");
        self.row.operate(row_tree, row, viewport, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let (row, row_tree) = layout.iter_mut(&mut tree.children).next().expect("a row");
        let slide = tree.state.downcast_mut::<Slide>();
        let (captured, redraw, picked) = self.update_thumb(slide, event, row, &row_tree.children, cursor);
        if redraw {
            shell.request_redraw();
        }
        if let Some(chosen) = picked
            && let Some(message) = self.messages.get(chosen)
        {
            shell.publish(message.clone());
        }
        if captured {
            shell.capture_event();
            return;
        }
        self.row.update(row_tree, event, row, cursor, renderer, shell, viewport);
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced_core::Renderer as _;
        let (row, row_tree) = layout.iter(&tree.children).next().expect("a row");
        let slide = tree.state.downcast_ref::<Slide>();
        let thumb = slide.thumb.or_else(|| self.rest(row, &row_tree.children).map(|(l, r)| Thumb::new(l, r)));
        if self.liquid() {
            // The choices, then the thumb over them, bending them.
            self.row.draw(row_tree, renderer, theme, style, row, cursor, viewport);
            if let Some(thumb) = thumb {
                let track = row.bounds();
                let pad = Liquid::SHADOW;
                let area = track.expand(pad);
                let shape = thumb.bounds(0.0, track.height) + Vector::new(pad, pad);
                let (blob, material) = thumb.glass(shape, track.height + 2.0, self.look.thumb_tint());
                let pointer = cursor.position().map(|p| Point::new(p.x - area.x, p.y - area.y));
                let within = Rectangle::new(Point::new(pad, pad), track.size());
                liquid::draw(renderer, *viewport, area, Liquid::new([blob], material, pointer).within(within));
            }
            return;
        }
        if let Some(thumb) = thumb {
            let track = row.bounds();
            let bounds = thumb.flat_bounds(0.0, track.height, track.width) + Vector::new(track.x, track.y);
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border::default().rounded(self.look.radius(9.0)),
                    shadow: self.look.chip_shadow(),
                    ..renderer::Quad::default()
                },
                self.look.float,
            );
        }
        self.row.draw(row_tree, renderer, theme, style, row, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let (row, row_tree) = layout.iter(&tree.children).next().expect("a row");
        let slide = tree.state.downcast_ref::<Slide>();
        if let Some(thumb) = slide.thumb.or_else(|| self.rest(row, &row_tree.children).map(|(l, r)| Thumb::new(l, r))) {
            let track = row.bounds();
            if thumb.held() {
                return mouse::Interaction::Grabbing;
            }
            if cursor.position().is_some_and(|p| self.hit(&thumb, track).contains(p)) {
                return mouse::Interaction::Grab;
            }
        }
        self.row.mouse_interaction(row_tree, row, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<iced_core::overlay::Element<'b, Message, Theme, Renderer>> {
        let (row, row_tree) = layout.iter_mut(&mut tree.children).next().expect("a row");
        self.row.overlay(row_tree, row, renderer, viewport, translation, window)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Quiet,
    Ok,
    Danger,
    Live,
    Warn,
    Strong,
    /// Over artwork: `bg-media-shade/60 text-media-ink`.
    Media,
}

/// `<Badge>`: a small label.
pub fn badge<'a, Message: 'a>(label: impl Into<String>, tone: Tone, look: &Look) -> Element<'a, Message> {
    let (fill, ink) = match tone {
        Tone::Quiet => (look.panel, look.ink_2),
        Tone::Ok => (look.ok.scale_alpha(0.12), look.ok),
        Tone::Danger => (look.danger.scale_alpha(0.12), look.danger),
        Tone::Live => (look.info_deep.scale_alpha(0.12), look.info),
        Tone::Warn => (look.warn_deep.scale_alpha(0.12), look.warn),
        Tone::Strong => (look.ink, look.canvas),
        Tone::Media => (look.media_shade.scale_alpha(0.6), look.media_ink),
    };
    let radius = look.rounded(Rounded::Md);
    container(text(label.into(), type_::XS2, ink).font(MEDIUM))
        .center_y(20)
        .padding([0, 6])
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: Border::default().rounded(radius),
            ..container::Style::default()
        })
        .boxed()
}

/// `<Progress>`: a thin bar, sliding back and forth while there's no number yet.
pub fn progress<'a, Message: 'a>(value: Option<f32>, tone: Color, look: &Look) -> Element<'a, Message> {
    Bar { value, tone, track: look.press, still: look.reduce_motion }.boxed()
}

struct Bar {
    value: Option<f32>,
    tone: Color,
    track: Color,
    still: bool,
}

#[derive(Default)]
struct Clock {
    start: Option<Instant>,
    now: Option<Instant>,
    from: Option<f32>,
    to: Option<f32>,
}
impl Clock {
    fn value(&self, now: Instant) -> Option<f32> {
        self.to.map(|to| match (self.from, self.start) {
            (Some(from), Some(start)) => super::motion::lerp(
                from,
                to,
                (now.saturating_duration_since(start).as_secs_f32() / 2.0).clamp(0.0, 1.0),
            ),
            _ => to,
        })
    }
}

impl iced_core::widget::Meta for Bar {}

impl<Message> CoreWidget<Message, Theme, Renderer> for Bar {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Clock>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Clock::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        let clock = tree.state.downcast_mut::<Clock>();
        if self.value != clock.to {
            let now = Instant::now();
            clock.from = clock.value(now).or(self.value);
            clock.to = self.value;
            clock.start = Some(now);
            clock.now = Some(now);
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(4.0))
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Length::Fill, 4.0);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && !self.still
        {
            let clock = tree.state.downcast_mut::<Clock>();
            clock.start.get_or_insert(*now);
            clock.now = Some(*now);
            if self.value.is_none()
                || clock.start.is_some_and(|start| now.saturating_duration_since(start) < Duration::from_secs(2))
                    && clock.from != clock.to
            {
                shell.request_redraw();
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced_core::Renderer as _;
        let bounds = layout.bounds();
        let pill = |bounds: Rectangle| renderer::Quad {
            bounds,
            border: Border::default().rounded(2),
            ..renderer::Quad::default()
        };
        renderer.fill_quad(pill(bounds), self.track);
        let bar = match self.value {
            Some(value) => {
                let clock = tree.state.downcast_ref::<Clock>();
                let value = if self.still {
                    value
                } else {
                    clock.value(clock.now.unwrap_or_else(Instant::now)).unwrap_or(value)
                };
                Rectangle { width: bounds.width * value.clamp(0.0, 1.0), ..bounds }
            },
            None => {
                // `slide`: a third of the width, from a third off the left to past the right.
                let clock = tree.state.downcast_ref::<Clock>();
                let t = if self.still {
                    0.5
                } else {
                    match (clock.start, clock.now) {
                        (Some(start), Some(now)) => (now - start).as_secs_f32() % 1.2 / 1.2,
                        _ => 0.0,
                    }
                };
                let x = super::motion::lerp(-0.33, 1.0, super::motion::EASE_IN_OUT.at(t)) * bounds.width;
                let left = (bounds.x + x).max(bounds.x);
                let right = (bounds.x + x + bounds.width / 3.0).min(bounds.x + bounds.width);
                Rectangle { x: left, width: (right - left).max(0.0), ..bounds }
            },
        };
        if bar.width > 0.0 {
            renderer.with_layer(bounds, |renderer| renderer.fill_quad(pill(bar), self.tone));
        }
    }
}

/// `<Spinner>`: a ring with a quarter of it lit, turning.
pub fn spinner<'a, Message: 'a>(size: f32, look: &Look) -> Element<'a, Message> {
    Spinner { size, color: None, still: look.reduce_motion }.boxed()
}

struct Spinner {
    size: f32,
    color: Option<Color>,
    still: bool,
}

#[derive(Default)]
struct Spinning {
    clock: Clock,
    track: Keyed,
}

impl iced_core::widget::Meta for Spinner {}

impl<Message> CoreWidget<Message, Theme, Renderer> for Spinner {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Spinning>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Spinning::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size), Length::Fixed(self.size))
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, self.size, self.size);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && !self.still
        {
            let clock = &mut tree.state.downcast_mut::<Spinning>().clock;
            clock.start.get_or_insert(*now);
            clock.now = Some(*now);
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<Spinning>();
        let color = self.color.unwrap_or(style.text_color);
        let turn = match (state.clock.start, state.clock.now) {
            (Some(start), Some(now)) => (now - start).as_secs_f32() % 1.0,
            _ => 0.0,
        };
        // In a 24 box: a ring of 9.5 at 15%, and a quarter of it from the top, turning once a
        // second.
        let scale = self.size / 24.0;
        let center = Point::new(12.0 * scale, 12.0 * scale);
        let stroke = |c: Color| Stroke::default().with_width(2.5 * scale).with_color(c).with_line_cap(LineCap::Round);
        let key = [self.size, color.r, color.g, color.b, color.a];
        let ring = state.track.draw(renderer, bounds.size(), &key, |frame| {
            frame.stroke(&Path::circle(center, 9.5 * scale), stroke(color.scale_alpha(0.15)));
        });
        let start = -std::f32::consts::FRAC_PI_2 + turn * std::f32::consts::TAU;
        let mut frame = iced_widget::canvas::Frame::new(renderer, bounds.size());
        frame.stroke(
            &Path::new(|b| {
                b.arc(Arc {
                    center,
                    radius: 9.5 * scale,
                    start_angle: iced_core::Radians(start),
                    end_angle: iced_core::Radians(start + std::f32::consts::FRAC_PI_2),
                })
            }),
            stroke(color),
        );
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            renderer.draw_geometry(ring);
            renderer.draw_geometry(frame.into_geometry());
        });
    }
}

/// A hairline across (`h-px bg-line`).
pub fn divider<'a, Message: 'a>(look: &Look) -> Element<'a, Message> {
    let line = look.line;
    container(space().width(Length::Fill).height(1))
        .style(move |_| container::Style { background: Some(line.into()), ..container::Style::default() })
        .boxed()
}

/// The web's `or` between two ways of doing something.
pub fn or<'a, Message: 'a>(look: &Look) -> Element<'a, Message> {
    row![divider(look), text("or", type_::XS, look.ink_3), divider(look)].spacing(12).align_y(Alignment::Center).boxed()
}

/// A warning or notice, tinted by its tone (the mobile `MismatchBanner`).
pub fn banner<'a, Message: Clone + 'a>(
    glyph: Icon,
    tone: Color,
    body: impl CoreWidget<Message, Theme, Renderer> + 'a,
    dismiss: Option<Message>,
    look: &Look,
) -> Element<'a, Message> {
    let mut content = row![icon(glyph, 18.0).color(tone), container(body).width(Length::Fill)].spacing(12);
    if let Some(dismiss) = dismiss {
        content = content.push(icon_button(Icon::X, "Dismiss", Some(dismiss), look));
    }
    squircle(content.align_y(Alignment::Center), 14.0, look)
        .fill(tone.scale_alpha(0.1))
        .padding(14)
        .width(Length::Fill)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHOICES: [(f32, f32); 3] = [(0.0, 60.0), (60.0, 80.0), (140.0, 50.0)];

    /// The flat thumb's left and right edges sliding from one choice to another, `ms` ms in.
    fn thumb(from: usize, to: usize, ms: u64) -> (f32, f32) {
        let (fl, fw) = CHOICES[from];
        let (tl, tw) = CHOICES[to];
        let mut thumb = Thumb::new(fl, fl + fw);
        thumb.go(tl, tl + tw);
        let steps = (ms as f32 / (1000.0 / 120.0)).round() as usize;
        for _ in 0..steps {
            thumb.step(1.0 / 120.0, false);
        }
        let r = thumb.flat_bounds(0.0, 32.0, 190.0);
        (r.x, r.x + r.width)
    }

    #[test]
    fn thumb_rests_on_its_choice() {
        assert_eq!(thumb(1, 1, 0), (60.0, 140.0));
        assert_eq!(thumb(1, 1, 300), (60.0, 140.0));
    }

    #[test]
    fn thumb_leads_then_catches_up() {
        let (left, right) = thumb(0, 1, 120);
        assert!(left < 40.0 && right > 100.0, "{left} {right}");
        let (left, right) = thumb(0, 1, 1500);
        assert!((left - 60.0).abs() < 0.2 && (right - 140.0).abs() < 0.2, "{left} {right}");
    }

    #[test]
    fn thumb_stays_in_its_track() {
        for ms in (0..600).step_by(20) {
            let (left, right) = thumb(1, 0, ms);
            assert!(left >= 0.0 && right <= 190.0, "{ms}ms: {left} {right}");
        }
    }

    #[test]
    fn dragging_thumb_switches_choices_in_every_style() {
        for style in [Style::Layered, Style::Flat, Style::Glass] {
            let look = Look { style, ..Look::default() };
            let mut choices = [Tree::empty(), Tree::empty(), Tree::empty()];
            for (choice, (x, width)) in choices.iter_mut().zip(CHOICES) {
                choice.size = Size::new(width, 32.0);
                choice.translation = Vector::new(x, 0.0);
            }
            let segments = Segments { row: Row::new(), on: Some(0), messages: vec![0usize, 1, 2], look };
            let row = Layout::new(Size::new(190.0, 32.0));
            let mut slide = Slide::default();

            let (captured, _, picked) = segments.update_thumb(
                &mut slide,
                &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                row,
                &choices,
                mouse::Cursor::Available(Point::new(30.0, 16.0)),
            );
            assert!(captured && picked.is_none(), "style {style:?}");

            segments.update_thumb(
                &mut slide,
                &Event::Mouse(mouse::Event::CursorMoved { position: Point::new(165.0, 16.0) }),
                row,
                &choices,
                mouse::Cursor::Available(Point::new(165.0, 16.0)),
            );

            let (captured, _, picked) = segments.update_thumb(
                &mut slide,
                &Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                row,
                &choices,
                mouse::Cursor::Available(Point::new(165.0, 16.0)),
            );
            assert!(captured);
            assert_eq!(picked, Some(2), "style {style:?}");
        }
    }

    #[test]
    fn a_wide_thumb_dragged_hard_against_an_end_reaches_a_narrow_choice() {
        let mut choices = [Tree::empty(), Tree::empty(), Tree::empty()];
        for (choice, (x, width)) in choices.iter_mut().zip([(0.0, 40.0), (40.0, 110.0), (150.0, 70.0)]) {
            choice.size = Size::new(width, 32.0);
            choice.translation = Vector::new(x, 0.0);
        }
        let segments = Segments { row: Row::new(), on: Some(1), messages: vec![0usize, 1, 2], look: Look::default() };
        let row = Layout::new(Size::new(220.0, 32.0));
        let mut slide = Slide::default();
        let press = |x: f32| mouse::Cursor::Available(Point::new(x, 16.0));
        segments.update_thumb(
            &mut slide,
            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            row,
            &choices,
            press(95.0),
        );
        segments.update_thumb(
            &mut slide,
            &Event::Mouse(mouse::Event::CursorMoved { position: Point::new(-40.0, 16.0) }),
            row,
            &choices,
            press(-40.0),
        );
        let (_, _, picked) = segments.update_thumb(
            &mut slide,
            &Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            row,
            &choices,
            press(-40.0),
        );
        assert_eq!(picked, Some(0));
    }

    #[test]
    fn clicking_a_choice_the_moving_thumb_covers_picks_it() {
        let mut choices = [Tree::empty(), Tree::empty(), Tree::empty()];
        for (choice, (x, width)) in choices.iter_mut().zip(CHOICES) {
            choice.size = Size::new(width, 32.0);
            choice.translation = Vector::new(x, 0.0);
        }
        // The second was just chosen, and the thumb hasn't left the first yet.
        let segments = Segments { row: Row::new(), on: Some(1), messages: vec![0usize, 1, 2], look: Look::default() };
        let row = Layout::new(Size::new(190.0, 32.0));
        let (x, width) = CHOICES[0];
        let mut slide = Slide { thumb: Some(Thumb::new(x, x + width)), ..Slide::default() };
        let at = mouse::Cursor::Available(Point::new(x + width / 2.0, 16.0));

        let (captured, _, _) = segments.update_thumb(
            &mut slide,
            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            row,
            &choices,
            at,
        );
        assert!(captured);
        let (_, _, picked) = segments.update_thumb(
            &mut slide,
            &Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            row,
            &choices,
            at,
        );
        assert_eq!(picked, Some(0));
    }
}
