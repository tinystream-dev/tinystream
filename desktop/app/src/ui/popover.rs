// SPDX-License-Identifier: AGPL-3.0-or-later

//! A panel that grows out of the button that opens it and shrinks back into it, as `select`'s
//! menus do. On Glass the button and the panel melt into one piece of liquid glass.

use iced_core::layout::{self, Layout};
use iced_core::widget::{Operation, Tree, tree};
use iced_core::{
    Event, Length, Point, Rectangle, Renderer as _, Size, Theme, Transformation, Vector, Widget, keyboard, mouse,
    overlay, renderer, window,
};
use iced_widget::{Element, Renderer, Widget as _, container};

use super::controls::panel;
use super::liquid::{self, Blob, Liquid};
use super::overlay::{EDGE, fit};
use super::select::{Morph, Shown};
use super::squircle::{Outline, Paint, draw_over, draw_under};
use super::theme::Look;

/// The panel around a popover's content: its corners, padding and width.
#[derive(Debug, Clone, Copy)]
pub struct Sheet {
    pub radius: f32,
    pub padding: f32,
    pub width: f32,
}

impl Sheet {
    /// `content` in the panel, standing on its own, for where there's no button to grow out of.
    pub fn wrap<'a, Message: 'a>(self, content: Element<'a, Message>, look: &Look) -> Element<'a, Message> {
        panel(content, self.radius, look).padding(self.padding).width(self.width).boxed()
    }
}

/// Which side of its button a popover opens on, and which of their edges line up.
#[derive(Debug, Clone, Copy)]
pub enum Place {
    Below(Align),
    Above(Align),
}

#[derive(Debug, Clone, Copy)]
pub enum Align {
    /// Their left edges.
    Start,
    /// Their right edges.
    End,
}

/// `trigger`, with `content` in a `sheet` over it while `open`. `content` is only built while it's
/// shown; `close` is published for a press outside it or Escape.
pub fn popover<'a, Message: Clone + 'a>(
    trigger: Element<'a, Message>,
    open: bool,
    content: impl Fn() -> Element<'a, Message> + 'a,
    sheet: Sheet,
    place: Place,
    close: Message,
    look: &Look,
) -> Element<'a, Message> {
    Popover { trigger, open, content: Box::new(content), sheet, place, close, look: *look }.boxed()
}

struct Popover<'a, Message> {
    trigger: Element<'a, Message>,
    open: bool,
    content: Box<dyn Fn() -> Element<'a, Message> + 'a>,
    sheet: Sheet,
    place: Place,
    close: Message,
    look: Look,
}

#[derive(Default)]
struct State {
    morph: Option<Morph>,
    suppress_tip: bool,
}

impl<Message> iced_core::widget::Meta for Popover<'_, Message> {}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Popover<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        if tree.children.len() != 2 {
            tree.children = vec![Tree::new(&self.trigger), Tree::empty()];
        }
        tree.children[0].diff::<Message, Theme, Renderer>(&mut self.trigger);
    }

    fn size(&self) -> Size<Length> {
        self.trigger.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let size = self.trigger.size();
        layout::padded(tree, limits, size.width, size.height, 0, |tree, limits| {
            self.trigger.layout(tree, renderer, limits);
            tree.size
        });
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
        let state = tree.state.downcast_mut::<State>();
        // The trigger's tooltip timer keeps running behind the panel. Wait for a fresh hover.
        state.suppress_tip = self.open || (state.suppress_tip && cursor.is_over(layout.bounds()));
        if self.open && state.morph.is_none() && Morph::enabled(&self.look) {
            shell.request_redraw();
        }
        let (child, tree) = layout.iter_mut(&mut tree.children).next().expect("popover trigger");
        self.trigger.update(tree, event, child, cursor, renderer, shell, viewport);
        // iced clears overlays on a captured press, but the button only toggles on release.
        if self.open && shell.is_event_captured() {
            shell.invalidate_overlay();
        }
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
        if tree.state.downcast_ref::<State>().morph.is_some() && Morph::enabled(&self.look) {
            return;
        }
        let (child, tree) = layout.iter(&tree.children).next().expect("popover trigger");
        self.trigger.draw(tree, renderer, theme, style, child, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let (child, tree) = layout.iter_mut(&mut tree.children).next().expect("popover trigger");
        self.trigger.operate(tree, child, viewport, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let (child, tree) = layout.iter(&tree.children).next().expect("popover trigger");
        self.trigger.mouse_interaction(tree, child, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        let moves = Morph::enabled(&self.look);
        let state = tree.state.downcast_mut::<State>();
        if !moves {
            state.morph = None;
        }
        if !self.open && state.morph.is_none() {
            // Forgotten while closed, so it's built afresh the next time it opens.
            tree.children[1] = Tree::empty();
            if state.suppress_tip {
                return vec![];
            }
            let (child, tree) = layout.iter_mut(&mut tree.children).next().expect("popover trigger");
            return self.trigger.overlay(tree, child, renderer, viewport, translation, window);
        }

        let sheet = self.sheet;
        let inner = (self.content)();
        let mut content = if moves {
            container(inner).padding(sheet.padding).width(sheet.width).boxed()
        } else {
            sheet.wrap(inner, &self.look)
        };
        let anchor = Rectangle::new(layout.bounds().position() + translation, layout.bounds().size());
        let gap = 8.0;
        let width = sheet.width.min(window.width - 2.0 * EDGE);
        let room = match self.place {
            Place::Below(_) => window.height - anchor.y - anchor.height - gap - EDGE,
            Place::Above(_) => anchor.y - gap - EDGE,
        };
        let [trigger_tree, popup] = tree.children.as_mut_slice() else { unreachable!() };
        popup.diff::<Message, Theme, Renderer>(&mut content);
        content.layout(popup, renderer, &layout::Limits::new(Size::ZERO, Size::new(width, room.max(0.0))));
        let size = popup.size;
        let x = match self.place {
            Place::Below(Align::Start) | Place::Above(Align::Start) => anchor.x,
            Place::Below(Align::End) | Place::Above(Align::End) => anchor.x + anchor.width - size.width,
        };
        let y = match self.place {
            Place::Below(_) => anchor.y + anchor.height + gap,
            Place::Above(_) => anchor.y - gap - size.height,
        };
        let placed = Layout::new(size).move_to(Point::new(fit(x, size.width, window.width), y.max(EDGE)));
        if moves && self.open && state.morph.is_none() {
            let mut morph = Morph::from(anchor);
            morph.target(placed.bounds());
            state.morph = Some(morph);
        }
        let trigger_layout = Layout::new(trigger_tree.size).move_to(anchor.position());
        vec![overlay::Element::new(Box::new(Open {
            content,
            tree: popup,
            trigger: &self.trigger,
            trigger_tree,
            trigger_layout,
            state,
            layout: placed,
            anchor,
            open: self.open,
            sheet,
            close: &self.close,
            window,
            look: self.look,
        }))]
    }
}

struct Open<'a, 'b, Message> {
    content: Element<'b, Message>,
    tree: &'b mut Tree,
    trigger: &'b Element<'a, Message>,
    trigger_tree: &'b Tree,
    trigger_layout: Layout,
    state: &'b mut State,
    layout: Layout,
    anchor: Rectangle,
    open: bool,
    sheet: Sheet,
    close: &'b Message,
    window: Size,
    look: Look,
}

impl<'a, Message> Open<'a, '_, Message> {
    fn growth(&self) -> Growth<'_, 'a, Message> {
        Growth {
            anchor: self.anchor,
            full: self.layout.bounds(),
            morph: self.state.morph.as_ref(),
            open: self.open,
            window: self.window,
            look: self.look,
            radius: self.sheet.radius,
            trigger: Some((self.trigger, self.trigger_tree, self.trigger_layout)),
        }
    }
}

/// A panel between closed in `anchor` and open at `full`, as `morph` has it: what's drawn where,
/// and what takes the pointer.
pub(super) struct Growth<'s, 'a, Message> {
    pub anchor: Rectangle,
    pub full: Rectangle,
    /// Holding still at `full` without one.
    pub morph: Option<&'s Morph>,
    pub open: bool,
    pub window: Size,
    pub look: Look,
    pub radius: f32,
    /// The button it grows out of, if any, to melt into and draw over.
    pub trigger: Option<(&'s Element<'a, Message>, &'s Tree, Layout)>,
}

impl<Message> Growth<'_, '_, Message> {
    /// Where the content is drawn while the panel grows or shrinks, if it is.
    fn shown(&self) -> Option<Shown> {
        let Some(morph) = self.morph else {
            return Some(Shown { clip: self.full, scale: 1.0, pivot: self.full.center(), shift: Vector::ZERO });
        };
        morph.shown(self.anchor, self.full, self.window)
    }

    /// What the panel covers as it's drawn.
    pub fn area(&self) -> Rectangle {
        self.morph.map_or(self.full, Morph::bounds)
    }

    /// The cursor where the content is laid out, from where it's drawn.
    pub fn cursor(&self, cursor: mouse::Cursor) -> mouse::Cursor {
        if !self.open {
            return mouse::Cursor::Unavailable;
        }
        let Some(shown) = self.shown() else { return mouse::Cursor::Unavailable };
        match cursor.position() {
            Some(p) if shown.clip.contains(p) => mouse::Cursor::Available(shown.unmap(p)),
            _ => mouse::Cursor::Unavailable,
        }
    }

    /// The panel's background as it grows: liquid glass melting into the button on Glass, or the
    /// panel's own fill and edge.
    fn draw_sheet(&self, renderer: &mut Renderer, theme: &Theme, cursor: mouse::Cursor, viewport: Rectangle) {
        let Some(morph) = self.morph else { return };
        let rect = morph.bounds();
        let opened = morph.opened(self.anchor, self.full);
        let anchor_radius = (self.anchor.height / 2.0).min(self.anchor.width / 2.0);
        let radius = anchor_radius + (self.look.radius(self.radius) - anchor_radius) * opened;
        if let Some(material) = self.look.material().filter(|_| super::backdrop::available()) {
            let area = self.anchor.union(&rect).expand(Liquid::SHADOW);
            let shift = |r: Rectangle| Rectangle { x: r.x - area.x, y: r.y - area.y, ..r };
            let sheet = Blob::new(shift(rect), radius).smoothing(self.look.corners().1);
            let glass = material.into();
            let pointer = cursor.position().map(|p| Point::new(p.x - area.x, p.y - area.y));
            let Some((trigger, tree, layout)) = self.trigger else {
                liquid::draw(renderer, viewport, area, Liquid::new([sheet], glass, pointer).morph(opened));
                return;
            };
            let button = Blob::new(shift(self.anchor), anchor_radius);
            liquid::draw(renderer, viewport, area, Liquid::new([button, sheet], glass, pointer).morph(opened));
            // The button stays on top of the glass it melts into.
            if let Some(clip) = self.anchor.intersection(&viewport) {
                renderer.with_layer(clip, |renderer| {
                    let style = renderer::Style { text_color: self.look.ink };
                    trigger.draw(tree, renderer, theme, &style, layout, cursor, &clip);
                });
            }
            return;
        }
        let outline = Outline { bounds: rect, radius, smoothing: self.look.corners().1 };
        let paint = Paint { fill: Some(self.look.float), edge: true, lift: true, ..Paint::NONE };
        draw_under(renderer, outline, &paint, &self.look, &viewport, cursor);
        draw_over(renderer, outline, &paint, &self.look, &viewport);
    }

    /// The panel and `content`, laid out at `full`, as they are now.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        cursor: mouse::Cursor,
        content: &Element<'_, Message>,
        tree: &Tree,
        layout: Layout,
    ) {
        let viewport = Rectangle::with_size(self.window);
        if self.morph.is_none() {
            if self.open {
                content.draw(tree, renderer, theme, style, layout, self.cursor(cursor), &viewport);
            }
            return;
        }
        self.draw_sheet(renderer, theme, cursor, viewport);
        let Some(shown) = self.shown() else { return };
        let Shown { clip, scale, pivot, shift } = shown;
        // The content is drawn where it's laid out, so it's culled against the clip there.
        let laid_out = shown.laid_out_clip();
        let cursor = self.cursor(cursor);
        renderer.with_layer(clip, |renderer| {
            renderer.with_transformation(
                Transformation::translate(pivot.x, pivot.y)
                    * Transformation::scale(scale)
                    * Transformation::translate(-pivot.x + shift.x, -pivot.y + shift.y),
                |renderer| content.draw(tree, renderer, theme, style, layout, cursor, &laid_out),
            );
        });
    }
}

impl<Message: Clone> iced_core::Overlay<Message, Theme, Renderer> for Open<'_, '_, Message> {
    fn draw(&self, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, cursor: mouse::Cursor) {
        self.growth().draw(renderer, theme, style, cursor, &self.content, self.tree, self.layout);
    }

    fn update(
        &mut self,
        event: &Event,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && let Some(morph) = &mut self.state.morph
        {
            if morph.step(*now, self.open, self.anchor, self.layout.bounds()) {
                shell.request_redraw();
            } else if !self.open {
                self.state.morph = None;
                shell.request_redraw();
            }
        }
        if !self.open {
            return;
        }
        if let Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            ..
        }) = event
        {
            shell.publish(self.close.clone());
            shell.capture_event();
            return;
        }
        let over = cursor.is_over(self.growth().area());
        // A press on the button is left to it, which closes the popover itself.
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_))) && !over && !cursor.is_over(self.anchor) {
            shell.publish(self.close.clone());
            shell.capture_event();
            return;
        }
        let mapped = self.growth().cursor(cursor);
        self.content.update(self.tree, event, self.layout, mapped, renderer, shell, &self.layout.bounds());
        if over && matches!(event, Event::Mouse(_)) {
            shell.capture_event();
        }
    }

    fn mouse_interaction(&self, cursor: mouse::Cursor, renderer: &Renderer) -> mouse::Interaction {
        if !self.open {
            return mouse::Interaction::None;
        }
        let cursor = self.growth().cursor(cursor);
        self.content.mouse_interaction(self.tree, self.layout, cursor, &self.layout.bounds(), renderer)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn speed_changes_preserve_the_open_player_popover() {
        use crate::player::{self, Menu, Message};

        fn quality(tree: &mut Tree) -> Option<&mut State> {
            if tree.tag == tree::Tag::of::<State>() {
                return Some(tree.state.downcast_mut());
            }
            tree.children.iter_mut().rev().find_map(quality)
        }

        let look = Look { style: crate::ui::Style::Glass, ..Look::default() };
        let mut player = player::tests::player();
        player.menu = Some(Menu::Quality);
        let mut tree = Tree::empty();
        let refresh = |tree: &mut Tree, player: &player::Player| {
            tree.diff::<Message, Theme, Renderer>(&mut player::view(player, (0.0, 0.0), &look));
        };
        refresh(&mut tree, &player);
        quality(&mut tree).unwrap().morph = Some(Morph::from(Rectangle::with_size(Size::new(32.0, 32.0))));
        player.update(Message::Rate(1.5), &mut Vec::new());
        refresh(&mut tree, &player);
        assert!(quality(&mut tree).unwrap().morph.is_some());
        player.hud = None;
        refresh(&mut tree, &player);
        assert!(quality(&mut tree).unwrap().morph.is_some());
    }

    #[test]
    fn grows_out_of_its_button_and_back_in() {
        let anchor = Rectangle::new(Point::new(200.0, 12.0), Size::new(32.0, 32.0));
        let full = Rectangle::new(Point::new(12.0, 52.0), Size::new(384.0, 420.0));
        let mut morph = Morph::from(anchor);
        morph.target(full);
        let start = Instant::now();
        let frame = |n: u32| start + Duration::from_secs_f64(f64::from(n) / 120.0);
        assert!(morph.bounds().width < 40.0);
        let mut n = 1;
        while morph.step(frame(n), true, anchor, full) && n < 480 {
            n += 1;
        }
        assert!((morph.bounds().width - full.width).abs() < 1.0);
        let opened = n;
        while morph.step(frame(n), false, anchor, full) && n < opened + 480 {
            let rect = morph.bounds();
            assert!(rect.width >= anchor.width && rect.height >= anchor.height, "{rect:?}");
            n += 1;
        }
        assert!((morph.bounds().width - anchor.width).abs() < 1.0);
        assert!(morph.shown(anchor, full, Size::new(800.0, 600.0)).is_none());
    }
}
