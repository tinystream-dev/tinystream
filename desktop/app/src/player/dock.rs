// SPDX-License-Identifier: AGPL-3.0-or-later

//! The player's controls on Glass: one floating piece of liquid glass holding the timeline and a
//! row of buttons. A lens slides between the buttons under the pointer on springs, lifting off as
//! it travels, and a menu melts up out of the dock from its button, and back into it as it closes.

use std::time::Instant;

use iced_core::layout::{self, Layout};
use iced_core::widget::{Operation, Tree, tree};
use iced_core::{
    Color, Event, Length, Padding, Point, Rectangle, Renderer as _, Size, Theme, Vector, Widget, mouse, overlay,
    renderer, window,
};
use iced_wgpu::primitive::Renderer as _;
use iced_widget::{Element, Renderer, Widget as _, space};

use crate::ui::fill::Fill;
use crate::ui::liquid::{self, Blob, Liquid};
use crate::ui::motion::Spring;
use crate::ui::thumb::Thumb;
use crate::ui::{Look, backdrop};

/// How far the dock floats in from the stage's sides and bottom.
pub const MARGIN: f32 = 16.0;
/// Between the dock's edge and what's in it.
pub const PADDING: Padding = Padding { top: 10.0, right: 14.0, bottom: 10.0, left: 14.0 };
/// Between the timeline and the buttons.
const ROWS: f32 = 6.0;
/// How tall the dock is, with the timeline over a row of 40 px buttons.
pub const HEIGHT: f32 = PADDING.top + 20.0 + ROWS + 40.0 + PADDING.bottom;
/// Between the buttons.
const SPACING: f32 = 4.0;
/// Between the dock and a menu over it, close enough that they melt together.
const GAP: f32 = 10.0;
const MERGE: f32 = 18.0;
const RADIUS: f32 = 24.0;
const MENU_RADIUS: f32 = 18.0;
/// The timeline's and the menu's places in the children, before the buttons.
const TIMELINE: usize = 0;
const MENU: usize = 1;
const FIRST: usize = 2;

pub struct Dock<'a, Message> {
    /// The timeline, the menu (or nothing), then the row.
    children: Vec<Element<'a, Message>>,
    /// Which of the row's items the lens comes to.
    lens: Vec<bool>,
    /// The item the menu came out of, while there's one.
    anchor: Option<usize>,
    look: Look,
    /// How much of the chrome shows as it fades away.
    alpha: f32,
}

/// The dock, with `timeline` over its row, `alpha` shown.
pub fn dock<'a, Message: 'a>(timeline: Element<'a, Message>, alpha: f32, look: &Look) -> Dock<'a, Message> {
    Dock { children: vec![timeline, space().boxed()], lens: Vec::new(), anchor: None, look: *look, alpha }
}

impl<'a, Message: 'a> Dock<'a, Message> {
    /// Something in the row the lens passes by.
    pub fn push(mut self, item: Element<'a, Message>) -> Self {
        self.children.push(item);
        self.lens.push(false);
        self
    }

    /// A button in the row the lens comes to under the pointer.
    pub fn button(mut self, item: Element<'a, Message>) -> Self {
        self.children.push(item);
        self.lens.push(true);
        self
    }

    /// Where the next item pushed goes in the row.
    pub fn next(&self) -> usize {
        self.lens.len()
    }

    /// `menu` open over the row's `anchor`th item, which it melts out of.
    pub fn menu(mut self, anchor: usize, menu: Element<'a, Message>) -> Self {
        self.children[MENU] = menu;
        self.anchor = Some(anchor);
        self
    }
}

struct State {
    then: Option<Instant>,
    /// Where the dock is, and its row's items, relative to the stage.
    dock: Rectangle,
    items: Vec<Rectangle>,
    /// Where the open menu is laid out, relative to the stage.
    laid: Option<Rectangle>,
    hovered: Option<usize>,
    pressed: bool,
    lens: Option<Thumb>,
    /// The lens' top and height.
    row: (f32, f32),
    shown: Spring,
    /// Swollen (above 0) under the pointer, squished (below 0) while pressed.
    bounce: Spring,
    /// The menu's left, top, right and bottom edges, relative to the stage.
    menu: [Spring; 4],
    /// The item the menu came out of, while it shows or melts back in.
    anchor: Option<usize>,
    open: bool,
}

impl State {
    fn new() -> Self {
        Self {
            then: None,
            dock: Rectangle::default(),
            items: Vec::new(),
            laid: None,
            hovered: None,
            pressed: false,
            lens: None,
            row: (0.0, 0.0),
            shown: Spring::new(0.0),
            bounce: Spring::new(0.0),
            menu: [Spring::new(0.0); 4],
            anchor: None,
            open: false,
        }
    }

    /// Where the lens and the menu are going, for what's hovered and open.
    fn aim(&mut self, anchor: Option<usize>) {
        let item = |i: Option<usize>| i.and_then(|i| self.items.get(i)).copied();
        if let Some(r) = item(self.hovered).or(item(anchor)) {
            match &mut self.lens {
                Some(lens) if self.shown.value > 0.05 => lens.go(r.x, r.x + r.width),
                _ => self.lens = Some(Thumb::new(r.x, r.x + r.width)),
            }
            self.row = (r.y, r.height);
            self.shown.target = 1.0;
        } else {
            self.shown.target = 0.0;
        }
        self.bounce.target = match (self.hovered, self.pressed) {
            (Some(_), true) => -1.0,
            (Some(_), false) => 1.0,
            _ => 0.0,
        };

        match (anchor, self.laid) {
            (Some(anchor), Some(laid)) => {
                if !self.open || self.anchor != Some(anchor) {
                    if let Some(from) = item(Some(anchor)).filter(|_| self.anchor.is_none()) {
                        for (spring, edge) in self.menu.iter_mut().zip(edges(from)) {
                            spring.jump(edge);
                        }
                    }
                    self.open = true;
                    self.anchor = Some(anchor);
                }
                for (spring, edge) in self.menu.iter_mut().zip(edges(laid)) {
                    spring.target = edge;
                }
            },
            _ => {
                self.open = false;
                if let Some(to) = item(self.anchor) {
                    for (spring, edge) in self.menu.iter_mut().zip(edges(to)) {
                        spring.target = edge;
                    }
                }
            },
        }
    }

    /// Where everything's going, to tell when that changes.
    fn aims(&self) -> ([f32; 2], [f32; 6]) {
        let lens = self.lens.map_or((0.0, 0.0), |lens| lens.target());
        let [a, b, c, d] = self.menu.map(|spring| spring.target);
        ([lens.0, lens.1], [self.shown.target, self.bounce.target, a, b, c, d])
    }

    /// Moves everything on to `now`; whether anything's still moving.
    fn step(&mut self, now: Instant, still: bool) -> bool {
        let dt = self.then.map_or(0.0, |then| now.saturating_duration_since(then).as_secs_f32());
        let mut moving = self.lens.as_mut().is_some_and(|lens| lens.step(dt, still));
        if still {
            for spring in self.springs() {
                spring.jump(spring.target);
            }
        } else {
            self.shown.step(dt, 0.32, 0.7);
            self.bounce.step(dt, 0.32, 0.42);
            // The top leads, quick and bouncy; the bottom trails, drawing out a neck of glass.
            let [left, top, right, bottom] = &mut self.menu;
            top.step(dt, 0.34, 0.6);
            left.step(dt, 0.4, 0.72);
            right.step(dt, 0.4, 0.72);
            bottom.step(dt, 0.5, 0.82);
            for spring in [&mut self.shown, &mut self.bounce] {
                moving |= !spring.settle(0.002);
            }
            for spring in &mut self.menu {
                moving |= !spring.settle(0.05);
            }
        }
        if !self.open && self.menu.iter().all(|spring| spring.velocity == 0.0) {
            self.anchor = None;
        }
        self.then = moving.then_some(now);
        moving
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        [&mut self.shown, &mut self.bounce].into_iter().chain(&mut self.menu)
    }

    /// The menu's glass where it is now, relative to the stage, while it shows or melts back in.
    fn menu_now(&self) -> Option<Rectangle> {
        self.anchor?;
        let [left, top, right, bottom] = self.menu.map(|spring| spring.value);
        Some(Rectangle { x: left, y: top, width: (right - left).max(0.0), height: (bottom - top).max(0.0) })
    }

    /// Whether the menu has opened far enough for what's in it to show.
    fn ready(&self) -> bool {
        let (Some(laid), Some(now)) = (self.laid, self.menu_now()) else { return false };
        self.open && now.height >= laid.height * 0.8 && now.width >= laid.width * 0.8
    }
}

fn edges(r: Rectangle) -> [f32; 4] {
    [r.x, r.y, r.x + r.width, r.y + r.height]
}

fn offset(r: Rectangle, by: Vector) -> Rectangle {
    Rectangle { x: r.x + by.x, y: r.y + by.y, ..r }
}

impl<Message> iced_core::widget::Meta for Dock<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for Dock<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new())
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut self.children);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let size = layout::atomic(limits, Length::Fill, Length::Fill);
        tree.size = size;
        let inner = (size.width - MARGIN * 2.0 - PADDING.left - PADDING.right).max(0.0);

        // The row, as a `Row` lays it out: what fills shares what's left.
        let items = self.children.len() - FIRST;
        let mut used = SPACING * items.saturating_sub(1) as f32;
        let mut fills = 0u32;
        for (child, tree) in self.children[FIRST..].iter_mut().zip(&mut tree.children[FIRST..]) {
            let width = child.size().width;
            if width.is_fill() {
                fills += u32::from(width.fill_factor());
                continue;
            }
            let loose = layout::Limits::new(Size::ZERO, Size::new((inner - used).max(0.0), f32::INFINITY));
            child.layout(tree, renderer, &loose);
            used += tree.size.width;
        }
        let share = (inner - used).max(0.0) / fills.max(1) as f32;
        for (child, tree) in self.children[FIRST..].iter_mut().zip(&mut tree.children[FIRST..]) {
            let width = child.size().width;
            if width.is_fill() {
                let width = share * f32::from(width.fill_factor());
                child.layout(
                    tree,
                    renderer,
                    &layout::Limits::new(Size::new(width, 0.0), Size::new(width, f32::INFINITY)),
                );
            }
        }
        let row = tree.children[FIRST..].iter().map(|tree| tree.size.height).fold(0.0, f32::max);

        let timeline = &mut tree.children[TIMELINE];
        self.children[TIMELINE].layout(
            timeline,
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(inner, f32::INFINITY)),
        );
        let height = PADDING.top + timeline.size.height + ROWS + row + PADDING.bottom;
        let dock = Rectangle {
            x: MARGIN,
            y: size.height - MARGIN - height,
            width: (size.width - MARGIN * 2.0).max(0.0),
            height,
        };
        timeline.translation = Vector::new(dock.x + PADDING.left, dock.y + PADDING.top);
        let top = timeline.translation.y + timeline.size.height + ROWS;

        let mut x = dock.x + PADDING.left;
        let mut bounds = Vec::with_capacity(items);
        for tree in &mut tree.children[FIRST..] {
            tree.translation = Vector::new(x, top + (row - tree.size.height) / 2.0);
            bounds.push(Rectangle::new(Point::new(x, top + (row - tree.size.height) / 2.0), tree.size));
            x += tree.size.width + SPACING;
        }

        // The menu over its button, its right edge lined up with the button's, kept on the stage.
        let menu = &mut tree.children[MENU];
        let room = Size::new(size.width - MARGIN * 2.0, (dock.y - GAP - MARGIN).max(0.0));
        self.children[MENU].layout(menu, renderer, &layout::Limits::new(Size::ZERO, room));
        let laid = self.anchor.and_then(|anchor| bounds.get(anchor)).map(|button| {
            let width = menu.size.width;
            let right = (button.x + button.width + PADDING.right / 2.0).clamp(MARGIN + width, size.width - MARGIN);
            Rectangle::new(Point::new(right - width, dock.y - GAP - menu.size.height), menu.size)
        });
        menu.translation = laid.map_or(Vector::ZERO, |laid| Vector::new(laid.x, laid.y));

        let state = tree.state.downcast_mut::<State>();
        state.dock = dock;
        state.items = bounds;
        state.laid = laid;
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds(), viewport);
        operation.traverse(&mut |operation| {
            for (child, (layout, tree)) in self.children.iter_mut().zip(layout.iter_mut(&mut tree.children)) {
                child.operate(tree, layout, viewport, renderer, operation);
            }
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
        let bounds = layout.bounds();
        let origin = Vector::new(bounds.x, bounds.y);
        let ready = tree.state.downcast_ref::<State>().ready();
        for (i, (child, (layout, tree))) in
            self.children.iter_mut().zip(layout.iter_mut(&mut tree.children)).enumerate()
        {
            if i == MENU && !ready {
                continue;
            }
            child.update(tree, event, layout, cursor, renderer, shell, viewport);
        }

        let state = tree.state.downcast_mut::<State>();
        let at = cursor.position().map(|p| Point::new(p.x - origin.x, p.y - origin.y));
        let on_glass = at.is_some_and(|p| state.dock.contains(p) || state.menu_now().is_some_and(|m| m.contains(p)));
        let was = state.aims();
        state.hovered = at.and_then(|p| {
            state.items.iter().zip(&self.lens).position(|(r, &lens)| lens && r.expand(SPACING / 2.0).contains(p))
        });
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.pressed = state.hovered.is_some();
                // Glass between the buttons isn't the picture, which would play or pause.
                if on_glass && !shell.is_event_captured() {
                    shell.capture_event();
                }
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => state.pressed = false,
            _ => {},
        }
        state.aim(self.anchor);
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if state.step(*now, self.look.reduce_motion) {
                shell.request_redraw();
            }
        } else if was != state.aims() {
            shell.request_redraw();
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
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        let origin = Vector::new(bounds.x, bounds.y);
        let dock = offset(state.dock, origin);
        let menu = state.menu_now().map(|menu| offset(menu, origin));
        let l = &self.look;
        let (_, smoothing) = l.corners();

        // Only as much of the frame as the glass covers is read back and blurred.
        let pad = Liquid::SHADOW;
        let area = menu.map_or(dock, |menu| dock.union(&menu)).expand(pad);
        let local = |r: Rectangle| offset(r, Vector::new(-area.x, -area.y));
        let pointer = cursor.position().map(|p| Point::new(p.x - area.x, p.y - area.y));
        let glass = l.media_glass().filter(|_| backdrop::available());
        renderer.with_layer(*viewport, |renderer| match glass {
            Some(material) => {
                let mut material: liquid::Material = material.into();
                let a = self.alpha;
                material.merge = MERGE;
                material.tint = material.tint.scale_alpha(a);
                material.refraction *= a;
                material.light *= a;
                material.shadow *= a;
                material.blur *= a;
                let mut blobs = vec![Blob::new(local(dock), RADIUS).smoothing(smoothing)];
                if let Some(menu) = menu {
                    blobs.push(Blob::new(local(menu), MENU_RADIUS.min(menu.height / 2.0)).smoothing(smoothing));
                }
                let within = local(bounds);
                renderer.draw_primitive(area, Liquid::new(blobs, material, pointer).within(within));
            },
            None => {
                let fill = l.media_panel.scale_alpha(0.85 * self.alpha);
                renderer.draw_primitive(Fill::bounds(dock), Fill::new(fill, RADIUS, smoothing));
                if let Some(menu) = menu {
                    renderer.draw_primitive(Fill::bounds(menu), Fill::new(fill, MENU_RADIUS, smoothing));
                }
            },
        });
        liquid::seal(renderer, *viewport);

        for (i, (child, (layout, tree))) in self.children.iter().zip(layout.iter(&tree.children)).enumerate() {
            if i == MENU {
                continue;
            }
            renderer.with_layer(*viewport, |renderer| {
                child.draw(tree, renderer, theme, style, layout, cursor, viewport);
            });
        }
        if state.ready()
            && let Some(clip) = menu.and_then(|menu| menu.intersection(viewport))
            && let Some((layout, tree)) = layout.iter(&tree.children).nth(MENU)
        {
            renderer.with_layer(clip, |renderer| {
                self.children[MENU].draw(tree, renderer, theme, style, layout, cursor, &clip);
            });
        }

        // The lens is glass on the dock, over the buttons, so they bend and grow under it.
        if glass.is_some()
            && let Some(lens) = &state.lens
            && state.shown.value > 0.02
        {
            let (top, height) = state.row;
            let full = lens.bounds(top, height);
            let scale = state.shown.value * (1.0 + 0.05 * state.bounce.value);
            let (width, tall) = (full.width * scale, full.height * scale);
            let at =
                Rectangle { x: full.center_x() - width / 2.0, y: full.center_y() - tall / 2.0, width, height: tall };
            let tint = Color { a: 0.12 * self.alpha, ..l.media_ink };
            let (blob, material) = lens.glass(local(offset(at, origin)), height, tint);
            liquid::draw(renderer, *viewport, area, Liquid::new([blob], material, pointer).within(local(dock)));
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let ready = state.ready();
        let inner = self
            .children
            .iter()
            .zip(layout.iter(&tree.children))
            .enumerate()
            .filter(|&(i, _)| i != MENU || ready)
            .map(|(_, (child, (layout, tree)))| child.mouse_interaction(tree, layout, cursor, viewport, renderer))
            .max()
            .unwrap_or_default();
        let bounds = layout.bounds();
        let on_glass = cursor.position().is_some_and(|p| {
            let p = Point::new(p.x - bounds.x, p.y - bounds.y);
            state.dock.contains(p) || state.menu_now().is_some_and(|m| m.contains(p))
        });
        if inner == mouse::Interaction::None && on_glass { mouse::Interaction::Idle } else { inner }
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
        overlay::from_children(&mut self.children, tree, layout, renderer, viewport, translation, window)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn state() -> State {
        let mut state = State::new();
        state.dock = Rectangle::new(Point::new(16.0, 500.0), Size::new(800.0, 86.0));
        state.items =
            (0..4).map(|i| Rectangle::new(Point::new(30.0 + 44.0 * i as f32, 536.0), Size::new(40.0, 40.0))).collect();
        state
    }

    /// Steps `state` at 120 Hz until it's still, failing after five seconds.
    fn settle(state: &mut State, anchor: Option<usize>) {
        let start = Instant::now();
        state.then = Some(start);
        for frame in 1..=600 {
            state.aim(anchor);
            if !state.step(start + Duration::from_secs_f64(frame as f64 / 120.0), false) {
                return;
            }
        }
        panic!("still moving after five seconds");
    }

    #[test]
    fn the_lens_follows_the_pointer_and_goes_when_it_leaves() {
        let mut state = state();
        state.hovered = Some(1);
        settle(&mut state, None);
        assert_eq!(state.lens.expect("a lens").bounds(536.0, 40.0).x, 74.0);
        assert_eq!(state.shown.value, 1.0);
        state.hovered = Some(3);
        settle(&mut state, None);
        assert_eq!(state.lens.expect("a lens").bounds(536.0, 40.0).x, 162.0);
        state.hovered = None;
        settle(&mut state, None);
        assert_eq!(state.shown.value, 0.0);
    }

    #[test]
    fn a_menu_melts_out_of_its_button_and_back_in() {
        let mut state = state();
        let laid = Rectangle::new(Point::new(100.0, 200.0), Size::new(256.0, 290.0));
        state.laid = Some(laid);
        state.aim(Some(2));
        assert_eq!(state.menu_now(), Some(state.items[2]), "it starts as its button");
        assert!(!state.ready());
        settle(&mut state, Some(2));
        assert_eq!(state.menu_now(), Some(laid));
        assert!(state.ready());

        state.laid = None;
        state.aim(None);
        assert!(!state.ready(), "what's in it goes as soon as it closes");
        settle(&mut state, None);
        assert_eq!(state.menu_now(), None);
    }

    #[test]
    fn reduced_motion_jumps() {
        let mut state = state();
        state.hovered = Some(2);
        state.aim(None);
        assert!(!state.step(Instant::now(), true));
        assert_eq!(state.shown.value, 1.0);
    }
}
