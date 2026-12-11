// SPDX-License-Identifier: AGPL-3.0-or-later

//! The web's select: a focusable field and a material menu, with native-style keyboard navigation.

use std::borrow::Cow;
use std::time::{Duration, Instant};

use iced_core::layout::{self, Layout};
use iced_core::widget::operation::Focusable;
use iced_core::widget::{Operation, Tree, tree};
use iced_core::{
    Alignment, Event, Length, Point, Rectangle, Renderer as _, Size, Theme, Transformation, Vector, Widget, keyboard,
    mouse, overlay, renderer, window,
};
use iced_widget::{Column, Element, Renderer, Widget as _, container, row, scrollable, space};

use super::controls::panel;
use super::icon::{Icon, icon};
use super::liquid::{self, Blob, Liquid};
use super::motion::Spring;
use super::overlay::{EDGE, fit};
use super::pressable::{Appearance, Status, pressable};
use super::squircle::{Outline, Paint, draw_over, draw_under};
use super::text::{self as type_, inherit};
use super::theme::{Look, Style};

pub fn select<'a, Message: Clone + 'a, T: Clone + PartialEq + 'a>(
    value: Option<T>,
    options: impl Into<Cow<'a, [T]>>,
    label: impl Fn(&T) -> String,
    on_change: impl Fn(T) -> Message + 'a,
    look: &Look,
) -> Element<'a, Message> {
    let options = options.into();
    let labels: Vec<_> = options.iter().map(label).collect();
    let chosen = value.as_ref().and_then(|v| options.iter().position(|o| o == v));
    let glass = look.style == Style::Glass;
    let content = container(
        row![
            inherit(chosen.map_or("", |i| labels[i].as_str()).to_owned(), type_::SM).width(Length::Fill),
            icon(Icon::ChevronDown, 16.0).color(if glass { look.ink.scale_alpha(0.72) } else { look.ink_3 }),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .center_y(36)
    .padding([0, if glass { 14 } else { 12 }])
    .boxed();
    Select {
        options,
        labels,
        chosen,
        on_change: Box::new(on_change),
        content,
        look: *look,
        menu_width: None,
        width: Length::Fill,
        filled: false,
    }
    .boxed()
}

pub fn icon_menu<'a, Message: Clone + 'a, T: Clone + PartialEq + 'a>(
    glyph: Icon,
    options: impl Into<Cow<'a, [T]>>,
    selected: Option<T>,
    label: impl Fn(&T) -> String,
    on_change: impl Fn(T) -> Message + 'a,
    look: &Look,
) -> Element<'a, Message> {
    let options = options.into();
    Select {
        labels: options.iter().map(label).collect(),
        chosen: selected.as_ref().and_then(|value| options.iter().position(|o| o == value)),
        options,
        on_change: Box::new(on_change),
        content: container(icon(glyph, 16.0)).center(36).boxed(),
        look: *look,
        menu_width: Some(224.0),
        width: Length::Fixed(36.0),
        filled: false,
    }
    .boxed()
}

/// A menu opened from `content` (a labelled button, say), with nothing in it chosen.
pub fn menu<'a, Message: Clone + 'a, T: Clone + PartialEq + 'a>(
    content: Element<'a, Message>,
    options: impl Into<Cow<'a, [T]>>,
    label: impl Fn(&T) -> String,
    on_change: impl Fn(T) -> Message + 'a,
    width: f32,
    look: &Look,
) -> Element<'a, Message> {
    let options = options.into();
    Select {
        labels: options.iter().map(label).collect(),
        options,
        chosen: None,
        on_change: Box::new(on_change),
        content,
        look: *look,
        menu_width: Some(width),
        width: Length::Shrink,
        filled: false,
    }
    .boxed()
}

/// A `menu` whose button is filled even at rest. `content` is only what's on the button: the
/// menu draws the fill, so it melts into the glass as the menu opens.
pub fn filled_menu<'a, Message: Clone + 'a, T: Clone + PartialEq + 'a>(
    content: Element<'a, Message>,
    options: impl Into<Cow<'a, [T]>>,
    label: impl Fn(&T) -> String,
    on_change: impl Fn(T) -> Message + 'a,
    width: f32,
    look: &Look,
) -> Element<'a, Message> {
    let options = options.into();
    Select {
        labels: options.iter().map(label).collect(),
        options,
        chosen: None,
        on_change: Box::new(on_change),
        content,
        look: *look,
        menu_width: Some(width),
        width: Length::Shrink,
        filled: true,
    }
    .boxed()
}

struct Select<'a, T: Clone, Message> {
    options: Cow<'a, [T]>,
    labels: Vec<String>,
    chosen: Option<usize>,
    on_change: Box<dyn Fn(T) -> Message + 'a>,
    content: Element<'a, Message>,
    look: Look,
    menu_width: Option<f32>,
    /// How wide the field or button opening the menu is.
    width: Length,
    /// Whether a menu's button is filled and edged even at rest, like a field.
    filled: bool,
}

#[derive(Default)]
struct State {
    focused: bool,
    /// Only keyboard focus shows a focus ring, not mouse clicks.
    focus_ring: bool,
    open: bool,
    active: usize,
    typed: String,
    typed_at: Option<Instant>,
    /// On Glass, the menu morphing from/to its trigger button.
    morph: Option<Morph>,
}

pub(super) struct Morph {
    /// Current menu rectangle, springing between the trigger and the open menu.
    rect: [Spring; 4],
    /// Whether the menu items are drawn (latched off while closing so they don't flicker on
    /// bounce).
    pub(super) items: bool,
    then: Option<Instant>,
}

impl Morph {
    pub(super) fn from(anchor: Rectangle) -> Self {
        Self {
            rect: [Spring::new(anchor.x), Spring::new(anchor.y), Spring::new(anchor.width), Spring::new(anchor.height)],
            items: true,
            then: None,
        }
    }

    pub(super) fn target(&mut self, to: Rectangle) {
        self.rect[0].target = to.x;
        self.rect[1].target = to.y;
        self.rect[2].target = to.width;
        self.rect[3].target = to.height;
    }

    pub(super) fn bounds(&self) -> Rectangle {
        Rectangle {
            x: self.rect[0].value,
            y: self.rect[1].value,
            width: self.rect[2].value.max(1.0),
            height: self.rect[3].value.max(1.0),
        }
    }

    pub(super) fn opened(&self, anchor: Rectangle, full: Rectangle) -> f32 {
        let dw = (full.width - anchor.width).abs();
        let dh = (full.height - anchor.height).abs();
        if dh >= dw && dh > 1.0 {
            ((self.rect[3].value - anchor.height) / (full.height - anchor.height)).clamp(0.0, 1.0)
        } else if dw > 1.0 {
            ((self.rect[2].value - anchor.width) / (full.width - anchor.width)).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    pub(super) fn step(&mut self, now: Instant, open: bool, anchor: Rectangle, full: Rectangle) -> bool {
        let dt = self.then.map_or(0.0, |then| now.saturating_duration_since(then).as_secs_f32());
        self.then = Some(now);
        self.target(if open { full } else { anchor });
        // The near edge pulls away faster while the far edge trails, stretching a liquid neck
        // out of the trigger before pinching off.
        self.rect[0].step(dt, 0.36, 0.72);
        self.rect[1].step(dt, 0.36, 0.72);
        self.rect[2].step(dt, 0.42, 0.7);
        self.rect[3].step(dt, 0.5, 0.64);
        if open {
            self.items = true;
        } else if self.opened(anchor, full) < 0.3 {
            self.items = false;
        }
        let mut moving = false;
        for spring in &mut self.rect {
            moving |= !spring.settle(0.15);
        }
        moving
    }
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
        self.focus_ring = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
        self.focus_ring = false;
        self.open = false;
    }
}

impl State {
    fn key(&mut self, key: &keyboard::Key, labels: &[String]) -> (bool, Option<usize>) {
        use keyboard::key::Named;
        if labels.is_empty() {
            return (false, None);
        }
        self.active = self.active.min(labels.len() - 1);
        match key.as_ref() {
            keyboard::Key::Named(Named::Tab) => {
                self.open = false;
                return (false, None);
            },
            keyboard::Key::Named(Named::Escape) if self.open => {
                self.open = false;
                return (true, None);
            },
            keyboard::Key::Named(Named::Enter | Named::Space) => {
                self.open = !self.open;
                return (true, (!self.open).then_some(self.active));
            },
            keyboard::Key::Named(Named::ArrowDown) => self.active = (self.active + 1).min(labels.len() - 1),
            keyboard::Key::Named(Named::ArrowUp) => self.active = self.active.saturating_sub(1),
            keyboard::Key::Named(Named::Home) => self.active = 0,
            keyboard::Key::Named(Named::End) => self.active = labels.len() - 1,
            keyboard::Key::Character(character) => {
                let now = Instant::now();
                if self.typed_at.is_none_or(|last| now.duration_since(last) > Duration::from_millis(700)) {
                    self.typed.clear();
                }
                self.typed_at = Some(now);
                self.typed.push_str(&character.to_lowercase());
                if let Some(i) = labels.iter().position(|l| l.to_lowercase().starts_with(&self.typed)) {
                    self.active = i;
                }
            },
            _ => return (false, None),
        }
        (true, (!self.open).then_some(self.active))
    }
}

impl<T: Clone, Message> iced_core::widget::Meta for Select<'_, T, Message> {}

impl<T: Clone, Message: Clone> Widget<Message, Theme, Renderer> for Select<'_, T, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State { active: self.chosen.unwrap_or(0), ..Default::default() })
    }

    fn diff(&mut self, tree: &mut Tree) {
        if tree.children.len() != 2 {
            tree.children = vec![Tree::new(&self.content), Tree::empty()];
        }
        tree.children[0].diff::<Message, Theme, Renderer>(&mut self.content);
        let state = tree.state.downcast_mut::<State>();
        if !state.open {
            state.active = self.chosen.unwrap_or(0);
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Fixed(36.0))
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        layout::padded(tree, limits, self.size().width, Length::Fixed(36.0), 0, |tree, limits| {
            self.content.layout(tree, renderer, limits);
            tree.size
        });
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout, _: &Rectangle, _: &Renderer, operation: &mut dyn Operation) {
        if !self.options.is_empty() {
            operation.focusable(None, layout.bounds(), tree.state.downcast_mut::<State>());
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        _: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if !self.options.is_empty() && !shell.is_event_captured() =>
            {
                if cursor.is_over(layout.bounds()) {
                    state.focused = true;
                    state.focus_ring = false;
                    state.open = !state.open;
                    shell.capture_event();
                } else {
                    state.focused = false;
                    state.focus_ring = false;
                    state.open = false;
                }
                shell.request_redraw();
            },
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if state.focused && !shell.is_event_captured() && !modifiers.command() && !modifiers.alt() =>
            {
                let (handled, pick) = state.key(key, &self.labels);
                if let Some(i) = pick {
                    shell.publish((self.on_change)(self.options[i].clone()));
                }
                if handled {
                    shell.capture_event();
                    shell.request_redraw();
                }
            },
            _ => {},
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let glass = self.look.style == Style::Glass;
        // While a Glass menu is morphing, the overlay draws both the trigger and the menu as one
        // melted piece of glass so they bridge and pinch off cleanly.
        if glass && !self.look.reduce_motion && super::backdrop::available() && state.morph.is_some() {
            return;
        }
        let shape = Outline {
            bounds: layout.bounds(),
            radius: if glass { layout.bounds().height / 2.0 } else { self.look.radius(9.0) },
            smoothing: if glass { 0.0 } else { self.look.corners().1 },
        };
        let hovered = cursor.is_over(layout.bounds());
        let active = hovered || state.open;
        let paint = Paint {
            fill: if self.menu_width.is_none() {
                Some(self.look.raised)
            } else if self.filled {
                Some(if hovered { self.look.hover } else { self.look.panel })
            } else if hovered {
                Some(self.look.hover)
            } else {
                None
            },
            material: if glass {
                if self.menu_width.is_none() || self.filled {
                    self.look.control_glass(if active { self.look.float } else { self.look.panel })
                } else if active {
                    self.look.control_glass(self.look.hover)
                } else {
                    None
                }
            } else {
                None
            },
            edge: self.menu_width.is_none() || self.filled,
            ring: (state.focused && state.focus_ring && !state.open).then_some(self.look.focus),
            ..Paint::NONE
        };
        draw_under(renderer, shape, &paint, &self.look, viewport, cursor);
        let (child, tree) = layout.iter(&tree.children).next().expect("field");
        renderer.with_layer(*viewport, |renderer| {
            self.content.draw(
                tree,
                renderer,
                theme,
                &renderer::Style { text_color: self.look.ink },
                child,
                cursor,
                viewport,
            );
        });
        draw_over(renderer, shape, &paint, &self.look, viewport);
    }

    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            mouse::Interaction::None
        } else if self.options.is_empty() {
            // Nothing to choose from, so it doesn't open.
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::Pointer
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        _: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        let morphing = self.look.style == Style::Glass && !self.look.reduce_motion && super::backdrop::available();
        if !state.open && (!morphing || state.morph.is_none()) {
            state.morph = None;
            return vec![];
        }
        let l = self.look;
        let options = &*self.options;
        let change = &self.on_change;
        let choices = self.labels.iter().enumerate().map(|(i, label)| {
            let active = i == state.active;
            let chosen = self.chosen == Some(i);
            pressable(
                row![
                    inherit(label.clone(), type_::SM).width(Length::Fill),
                    if chosen { icon(Icon::Check, 14.0).boxed() } else { space().width(14).boxed() }
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                8.0,
                &l,
                move |status| Appearance {
                    paint: Paint {
                        fill: (active || matches!(status, Status::Hovered | Status::Pressed)).then_some(l.hover),
                        ..Paint::NONE
                    },
                    ink: if active || chosen {
                        l.ink
                    } else if l.style == Style::Glass {
                        l.ink.scale_alpha(0.86)
                    } else {
                        l.ink_2
                    },
                },
            )
            .width(Length::Fill)
            .padding([8, 10])
            .on_press(change(options[i].clone()))
            .boxed()
        });
        let anchor = layout.bounds();
        let position = anchor.position() + translation;
        let anchor_at = Rectangle::new(position, anchor.size());
        let gap = if morphing { 12.0 } else { 8.0 };
        let menu_width = self.menu_width.unwrap_or(anchor.width).min(window.width - 2.0 * EDGE);
        let below = (window.height - position.y - anchor.height - gap).max(0.0);
        let above = (position.y - gap).max(0.0);
        let height = (self.options.len() as f32 * 36.0 + 12.0).min(320.0).min(below.max(above));
        let list = scrollable(Column::with_children(choices)).id("select-options").height((height - 12.0).max(0.0));
        let mut content = if morphing {
            container(list).padding(6).width(menu_width).boxed()
        } else {
            panel(list, 12.0, &l).padding(6).width(menu_width).boxed()
        };
        let [trigger_tree, popup] = tree.children.as_mut_slice() else { unreachable!() };
        popup.diff::<Message, Theme, Renderer>(&mut content);
        content.layout(popup, renderer, &layout::Limits::new(Size::ZERO, Size::new(menu_width, height)));
        let y = if below >= height { position.y + anchor.height + gap } else { (position.y - height - gap).max(0.0) };
        // Starts under the anchor's left edge, or ends under its right one when there's no room.
        let x = if position.x + menu_width + EDGE <= window.width {
            position.x
        } else {
            position.x + anchor.width - menu_width
        };
        let placed = Layout::new(popup.size).move_to(Point::new(fit(x, menu_width, window.width), y));
        if morphing && state.open && state.morph.is_none() {
            let mut m = Morph::from(anchor_at);
            m.target(placed.bounds());
            state.morph = Some(m);
        }
        let anchor_radius = anchor.height / 2.0;
        let trigger_layout = Layout::new(trigger_tree.size).move_to(position);
        vec![overlay::Element::new(Box::new(Menu {
            content,
            tree: popup,
            trigger: &self.content,
            trigger_tree,
            trigger_layout,
            state,
            layout: placed,
            anchor: anchor_at,
            anchor_radius,
            window,
            look: l,
            morphing,
            labels: &self.labels,
            options,
            change,
        }))]
    }
}

struct Menu<'a, 'b, T, Message> {
    content: Element<'b, Message>,
    tree: &'b mut Tree,
    trigger: &'b Element<'a, Message>,
    trigger_tree: &'b Tree,
    trigger_layout: Layout,
    state: &'b mut State,
    layout: Layout,
    anchor: Rectangle,
    anchor_radius: f32,
    window: Size,
    look: Look,
    morphing: bool,
    labels: &'b [String],
    options: &'b [T],
    change: &'b dyn Fn(T) -> Message,
}

/// Where a morphing menu's items are drawn: clipped to the glass, scaled about its middle and
/// shifted with it.
pub(super) struct Shown {
    pub(super) clip: Rectangle,
    pub(super) scale: f32,
    pub(super) pivot: Point,
    pub(super) shift: Vector,
}

impl Shown {
    /// Where a point drawn at `p` is laid out.
    pub(super) fn unmap(&self, p: Point) -> Point {
        Point::new(
            (p.x - self.pivot.x) / self.scale + self.pivot.x - self.shift.x,
            (p.y - self.pivot.y) / self.scale + self.pivot.y - self.shift.y,
        )
    }

    /// The clip, where the items are laid out.
    pub(super) fn laid_out_clip(&self) -> Rectangle {
        let (a, b) = (
            self.unmap(self.clip.position()),
            self.unmap(Point::new(self.clip.x + self.clip.width, self.clip.y + self.clip.height)),
        );
        Rectangle::new(a, Size::new(b.x - a.x, b.y - a.y))
    }
}

impl<T, Message> Menu<'_, '_, T, Message> {
    /// Where the items are drawn while the glass morphs, if they are.
    fn shown(&self) -> Option<Shown> {
        let morph = self.state.morph.as_ref().filter(|morph| self.morphing && morph.items)?;
        self.look.material()?;
        let (full, rect) = (self.layout.bounds(), morph.bounds());
        let clip = rect.intersection(&Rectangle::with_size(self.window))?;
        let scale = 0.94 + 0.06 * morph.opened(self.anchor, full);
        Some(Shown { clip, scale, pivot: rect.center(), shift: Vector::new(rect.x - full.x, rect.y - full.y) })
    }

    /// What the menu takes presses in: the glass as it's drawn while it morphs.
    fn area(&self) -> Rectangle {
        match &self.state.morph {
            Some(morph) if self.morphing && self.look.material().is_some() => morph.bounds(),
            _ => self.layout.bounds(),
        }
    }

    /// The cursor where the items are laid out, from where they're drawn.
    fn cursor(&self, cursor: mouse::Cursor) -> mouse::Cursor {
        let morphing = self.morphing && self.look.material().is_some() && self.state.morph.is_some();
        if !morphing {
            return cursor;
        }
        let Some(shown) = self.shown() else { return mouse::Cursor::Unavailable };
        match cursor.position() {
            Some(p) if shown.clip.contains(p) => mouse::Cursor::Available(shown.unmap(p)),
            _ => mouse::Cursor::Unavailable,
        }
    }
}

impl<T: Clone, Message: Clone> iced_core::Overlay<Message, Theme, Renderer> for Menu<'_, '_, T, Message> {
    fn draw(&self, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, cursor: mouse::Cursor) {
        let viewport = Rectangle::with_size(self.window);
        if self.morphing
            && let Some(morph) = &self.state.morph
            && let Some(material) = self.look.material()
        {
            let full = self.layout.bounds();
            let rect = morph.bounds();
            let opened = morph.opened(self.anchor, full);
            let radius = self.anchor_radius + (self.look.radius(12.0) - self.anchor_radius) * opened;
            let combined = self.anchor.union(&rect);
            let pad = Liquid::SHADOW;
            let area = combined.expand(pad);
            let shift = |r: Rectangle| Rectangle { x: r.x - area.x, y: r.y - area.y, ..r };
            let trigger_blob = Blob::new(shift(self.anchor), self.anchor_radius);
            let menu_blob = Blob::new(shift(rect), radius).smoothing(self.look.corners().1);
            let mut glass: liquid::Material = material.into();
            glass.merge = 20.0;
            let pointer = cursor.position().map(|p| Point::new(p.x - area.x, p.y - area.y));
            liquid::draw(renderer, viewport, area, Liquid::new([trigger_blob, menu_blob], glass, pointer));
            if let Some(clip) = self.anchor.intersection(&viewport) {
                renderer.with_layer(clip, |renderer| {
                    self.trigger.draw(
                        self.trigger_tree,
                        renderer,
                        theme,
                        &renderer::Style { text_color: self.look.ink },
                        self.trigger_layout,
                        cursor,
                        &clip,
                    );
                });
            }
            if let Some(shown) = self.shown() {
                let Shown { clip, scale, pivot, shift } = shown;
                // The items are drawn where they're laid out, so they're culled against the clip
                // there.
                let laid_out = shown.laid_out_clip();
                renderer.with_layer(clip, |renderer| {
                    renderer.with_transformation(
                        Transformation::translate(pivot.x, pivot.y)
                            * Transformation::scale(scale)
                            * Transformation::translate(-pivot.x + shift.x, -pivot.y + shift.y),
                        |renderer| {
                            self.content.draw(
                                self.tree,
                                renderer,
                                theme,
                                style,
                                self.layout,
                                self.cursor(cursor),
                                &laid_out,
                            );
                        },
                    );
                });
            }
            return;
        }
        self.content.draw(self.tree, renderer, theme, style, self.layout, cursor, &viewport);
    }

    fn update(
        &mut self,
        event: &Event,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
    ) {
        if self.morphing
            && let Event::Window(window::Event::RedrawRequested(now)) = event
            && let Some(morph) = &mut self.state.morph
        {
            let moving = morph.step(*now, self.state.open, self.anchor, self.layout.bounds());
            if moving {
                shell.request_redraw();
            } else if !self.state.open {
                self.state.morph = None;
            }
        }
        if !self.state.open {
            return;
        }
        if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event
            && !modifiers.command()
            && !modifiers.alt()
        {
            let (handled, pick) = self.state.key(key, self.labels);
            if let Some(i) = pick {
                shell.publish((self.change)(self.options[i].clone()));
            }
            if handled {
                shell.capture_event();
                let y = (self.state.active as f32 * 36.0 - self.layout.bounds().height / 2.0).max(0.0);
                let mut scroll = iced_core::widget::operation::scrollable::scroll_to::<()>(
                    "select-options".into(),
                    iced_core::widget::operation::scrollable::AbsoluteOffset { x: None, y: Some(y) },
                    iced_core::widget::operation::Animation::Instant,
                );
                self.content.operate(self.tree, self.layout, &self.layout.bounds(), renderer, &mut scroll);
            }
            shell.request_redraw();
            return;
        }
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)))
            && !cursor.is_over(self.area())
        {
            self.state.open = false;
            shell.capture_event();
            shell.request_redraw();
            return;
        }
        let cursor = self.cursor(cursor);
        self.content.update(self.tree, event, self.layout, cursor, renderer, shell, &self.layout.bounds());
        if shell.is_event_captured() && matches!(event, Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)))
        {
            self.state.open = false;
            shell.request_redraw();
        }
    }

    fn mouse_interaction(&self, cursor: mouse::Cursor, renderer: &Renderer) -> mouse::Interaction {
        if !self.state.open {
            return mouse::Interaction::None;
        }
        self.content.mouse_interaction(self.tree, self.layout, self.cursor(cursor), &self.layout.bounds(), renderer)
    }
}

#[cfg(test)]
mod tests {
    use keyboard::key::Named;

    use super::*;

    #[test]
    fn keyboard_selection_and_cancel_follow_native_behavior() {
        let labels = ["Home", "Library", "Calendar"].map(str::to_owned);
        let mut state = State::default();
        assert_eq!(state.key(&keyboard::Key::Named(Named::ArrowDown), &labels), (true, Some(1)));
        assert_eq!(state.key(&keyboard::Key::Named(Named::Enter), &labels), (true, None));
        assert!(state.open);
        assert_eq!(state.key(&keyboard::Key::Named(Named::End), &labels), (true, None));
        assert_eq!(state.key(&keyboard::Key::Named(Named::Escape), &labels), (true, None));
        assert!(!state.open);
        state.active = 1;
        state.key(&keyboard::Key::Named(Named::Space), &labels);
        assert_eq!(state.key(&keyboard::Key::Character("c".into()), &labels), (true, None));
        assert_eq!(state.key(&keyboard::Key::Named(Named::Enter), &labels), (true, Some(2)));
        assert!(!state.open);
    }

    #[test]
    fn glass_menu_morphs_open_and_latches_items_shut() {
        let anchor = Rectangle::new(Point::new(100.0, 100.0), Size::new(36.0, 36.0));
        let full = Rectangle::new(Point::new(100.0, 144.0), Size::new(224.0, 156.0));
        let mut morph = Morph::from(anchor);
        let start = Instant::now();
        let mut now = start;
        for frame in 1..=240 {
            now = start + Duration::from_secs_f64(frame as f64 / 120.0);
            if !morph.step(now, true, anchor, full) {
                break;
            }
        }
        assert!(morph.items);
        assert!((morph.bounds().height - full.height).abs() < 1.0);

        let mut hidden = false;
        let close_start = now;
        for frame in 1..=240 {
            let t = close_start + Duration::from_secs_f64(frame as f64 / 120.0);
            let moving = morph.step(t, false, anchor, full);
            hidden |= !morph.items;
            assert!(!hidden || !morph.items, "items came back on frame {frame}");
            if !moving {
                break;
            }
        }
        assert!(hidden);
    }
}
