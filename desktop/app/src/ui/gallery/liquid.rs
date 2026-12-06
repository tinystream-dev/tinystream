// SPDX-License-Identifier: AGPL-3.0-or-later

//! Liquid glass, tried out: a tab bar whose thumb lifts off as a lens while it travels, a button
//! that a toolbar melts out of, one that swells into a menu, and a lens to drag around, which
//! melts into whatever glass it touches. Everything moves on springs.

use std::time::Instant;

use iced_core::layout::{self, Layout};
use iced_core::widget::{Tree, tree};
use iced_core::{
    Color, Event, Length, Point, Rectangle, Renderer as _, Size, Theme, Transformation, Vector, Widget, mouse,
    renderer, window,
};
use iced_wgpu::primitive::Renderer as _;
use iced_widget::{Element, Renderer};

use crate::ui::liquid::{Blob, Liquid, Material};
use crate::ui::motion::Spring;
use crate::ui::theme::Look;

pub const HEIGHT: f32 = 440.0;
const PAD: f32 = 28.0;
const TABS: usize = 4;
const BAR: f32 = 64.0;
const BUTTON: f32 = 56.0;
const TOOLBAR: f32 = 220.0;
const ROW: f32 = PAD + BAR + 36.0;
const MENU: Size = Size { width: 232.0, height: 148.0 };
const LENS: f32 = 104.0;
/// How much bigger the lens is lifted, as when it's held.
const LENS_LIFT: f32 = 0.08;
/// The furthest the lens' middle comes to the stage's sides, lifted.
const LENS_REACH: f32 = LENS * (1.0 + LENS_LIFT) / 2.0;

/// What's drawn on the glass, in this order.
pub struct Content<'a, Message> {
    /// One per tab, each an icon over its name.
    pub tabs: [Element<'a, Message>; TABS],
    /// The toolbar's three buttons.
    pub tools: [Element<'a, Message>; 3],
    pub plus: Element<'a, Message>,
    pub close: Element<'a, Message>,
    pub more: Element<'a, Message>,
    /// The menu's three items.
    pub items: [Element<'a, Message>; 3],
}

pub struct Stage<'a, Message> {
    tab: usize,
    on_tab: Box<dyn Fn(usize) -> Message + 'a>,
    content: Vec<Element<'a, Message>>,
    look: Look,
}

pub fn stage<'a, Message: 'a>(
    tab: usize,
    on_tab: impl Fn(usize) -> Message + 'a,
    content: Content<'a, Message>,
    look: &Look,
) -> Stage<'a, Message> {
    let Content { tabs, tools, plus, close, more, items } = content;
    let content = tabs.into_iter().chain(tools).chain([plus, close, more]).chain(items).collect();
    Stage { tab, on_tab: Box::new(on_tab), content, look: *look }
}

const TOOLS: usize = TABS;
const PLUS: usize = TOOLS + 3;
const CLOSE: usize = PLUS + 1;
const MORE: usize = CLOSE + 1;
const ITEMS: usize = MORE + 1;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Tab(usize),
    Thumb,
    Plus,
    Tool,
    More,
    Item(usize),
    Lens,
}

struct State {
    now: Option<Instant>,
    width: f32,
    tab: usize,
    /// The thumb's left and right edges, and how far it's lifted off the bar.
    thumb: [Spring; 2],
    lift: Spring,
    /// Where on the thumb it was grabbed, while it's dragged.
    sliding: Option<f32>,
    /// How hard the thumb is pressed against the bar's ends.
    thumb_squeeze: Squeeze,
    /// The toolbar's left and right edges: tucked into the plus button, or out beside it.
    toolbar: [Spring; 2],
    open: bool,
    /// The menu's width and height, from the button's to its own.
    menu: [Spring; 2],
    menu_open: bool,
    /// Whether the menu's items show: from when it opens until it has mostly closed, so they don't
    /// come back as it bounces shut.
    items: bool,
    /// The lens' middle, where on it it was grabbed, and how lifted it is.
    lens: [Spring; 2],
    grab: Option<Vector>,
    /// How hard the lens is pressed against the stage's sides and its top or bottom.
    lens_squeeze: [Squeeze; 2],
    lens_lift: Spring,
    /// How pressed (below 0) or hovered (above 0) the plus and more buttons are.
    plus_press: Spring,
    more_press: Spring,
    pressed: Option<Part>,
    pointer: Option<Point>,
    /// The pointer's last position and when, to throw the lens with.
    trail: Option<(Point, Instant)>,
    throw: Vector,
}

impl State {
    fn new(tab: usize) -> Self {
        let rest = rest(tab);
        let plus = plus_box();
        Self {
            now: None,
            width: 0.0,
            tab,
            thumb: [Spring::new(rest.x), Spring::new(rest.x + rest.width)],
            lift: Spring::new(0.0),
            sliding: None,
            thumb_squeeze: Squeeze::new(),
            toolbar: [Spring::new(plus.x), Spring::new(plus.x + plus.width)],
            open: false,
            menu: [Spring::new(BUTTON), Spring::new(BUTTON)],
            menu_open: false,
            items: false,
            lens: [Spring::new(PAD + 300.0), Spring::new(ROW + BUTTON + 34.0 + LENS / 2.0)],
            grab: None,
            lens_squeeze: [Squeeze::new(); 2],
            lens_lift: Spring::new(0.0),
            plus_press: Spring::new(0.0),
            more_press: Spring::new(0.0),
            pressed: None,
            pointer: None,
            trail: None,
            throw: Vector::ZERO,
        }
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        self.thumb
            .iter_mut()
            .chain(self.toolbar.iter_mut())
            .chain(self.menu.iter_mut())
            .chain(self.lens.iter_mut())
            .chain([&mut self.lift, &mut self.lens_lift, &mut self.plus_press, &mut self.more_press])
            .chain(
                std::iter::once(&mut self.thumb_squeeze)
                    .chain(&mut self.lens_squeeze)
                    .map(|squeeze| &mut squeeze.amount),
            )
    }

    /// Sends the thumb to `tab`: the edge in front leads, the one behind catches up.
    fn slide(&mut self, tab: usize) {
        self.tab = tab;
        let to = rest(tab);
        self.thumb[0].target = to.x;
        self.thumb[1].target = to.x + to.width;
    }

    fn toggle(&mut self) {
        self.open = !self.open;
        let plus = plus_box();
        let (left, right) = if self.open { (PAD, PAD + TOOLBAR) } else { (plus.x, plus.x + plus.width) };
        self.toolbar[0].target = left;
        self.toolbar[1].target = right;
    }

    fn show_menu(&mut self, open: bool) {
        self.menu_open = open;
        self.items |= open;
        let size = if open { MENU } else { Size::new(BUTTON, BUTTON) };
        self.menu[0].target = size.width;
        self.menu[1].target = size.height;
    }

    /// Moves every spring on to `now`; whether any is still moving.
    fn step(&mut self, now: Instant, still: bool) -> bool {
        let dt = self.now.map_or(0.0, |then| now.saturating_duration_since(then).as_secs_f32());
        self.now = Some(now);
        let speed = (self.thumb[0].velocity + self.thumb[1].velocity).abs() / 2.0;
        self.lift.target = if self.sliding.is_some() { 1.0 } else { (speed / 700.0).min(1.0) };
        self.lens_lift.target = match (self.grab, self.pressed) {
            (Some(_), _) => 1.0,
            _ if self.hovering(Part::Lens) => 0.3,
            _ => 0.0,
        };
        let press = |part: Part, state: &Self| {
            if state.pressed == Some(part) {
                -1.0
            } else if state.hovering(part) {
                1.0
            } else {
                0.0
            }
        };
        self.plus_press.target = press(Part::Plus, self);
        self.more_press.target = press(Part::More, self);
        if still {
            for spring in self.springs() {
                spring.jump(spring.target);
            }
            self.items = self.menu_open;
            return false;
        }

        // The thumb's edges: the one in front quick and bouncy, the one behind slower.
        let right = self.thumb[1].target > self.thumb[1].value;
        let (lead, trail) = ((0.3, 0.62), (0.46, 0.82));
        let (l, r) = if right { (trail, lead) } else { (lead, trail) };
        if self.sliding.is_some() {
            self.thumb[0].step(dt, 0.18, 0.9);
            self.thumb[1].step(dt, 0.18, 0.9);
        } else {
            self.thumb[0].step(dt, l.0, l.1);
            self.thumb[1].step(dt, r.0, r.1);
        }
        self.lift.step(dt, 0.4, 0.6);
        // The toolbar's far edge travels furthest, so it's slower: the bar stretches out of the
        // button and the gap between them pinches off.
        self.toolbar[0].step(dt, 0.55, 0.66);
        self.toolbar[1].step(dt, 0.38, 0.72);
        self.menu[0].step(dt, 0.42, 0.7);
        self.menu[1].step(dt, 0.5, 0.64);
        let (response, damping) = if self.grab.is_some() { (0.16, 0.85) } else { (0.5, 0.62) };
        self.lens[0].step(dt, response, damping);
        self.lens[1].step(dt, response, damping);
        self.lens_lift.step(dt, 0.35, 0.5);
        self.plus_press.step(dt, 0.32, 0.42);
        self.more_press.step(dt, 0.32, 0.42);
        self.thumb_squeeze.step(dt, self.sliding.is_some());
        for squeeze in &mut self.lens_squeeze {
            squeeze.step(dt, self.grab.is_some());
        }
        if !self.menu_open && self.scene().opened < 0.3 {
            self.items = false;
        }

        let mut moving = false;
        for spring in self.thumb.iter_mut().chain(&mut self.toolbar).chain(&mut self.menu).chain(&mut self.lens) {
            moving |= !spring.settle(0.05);
        }
        for spring in
            [&mut self.lift, &mut self.lens_lift, &mut self.plus_press, &mut self.more_press].into_iter().chain(
                std::iter::once(&mut self.thumb_squeeze)
                    .chain(&mut self.lens_squeeze)
                    .map(|squeeze| &mut squeeze.amount),
            )
        {
            moving |= !spring.settle(0.001);
        }
        moving
    }

    fn hovering(&self, part: Part) -> bool {
        self.pressed.is_none() && self.pointer.is_some_and(|p| self.hit(p) == Some(part))
    }

    /// What's under `p`, topmost first.
    fn hit(&self, p: Point) -> Option<Part> {
        let scene = self.scene();
        if self.menu_open {
            for i in 0..3 {
                if item_box(&scene.menu, i).contains(p) {
                    return Some(Part::Item(i));
                }
            }
        }
        if round_contains(&scene.lens, p) {
            return Some(Part::Lens);
        }
        if scene.thumb.contains(p) {
            return Some(Part::Thumb);
        }
        if scene.track.contains(p) {
            let tab = ((p.x - scene.track.x) / (scene.track.width / TABS as f32)) as usize;
            return Some(Part::Tab(tab.min(TABS - 1)));
        }
        if round_contains(&scene.plus, p) {
            return Some(Part::Plus);
        }
        if self.open && scene.toolbar.contains(p) {
            return Some(Part::Tool);
        }
        if scene.menu.contains(p) && !self.menu_open {
            return Some(Part::More);
        }
        None
    }

    fn scene(&self) -> Scene {
        let track = Rectangle::new(Point::new(PAD, PAD), Size::new(track_width(), BAR));

        let speed = (self.thumb[0].velocity + self.thumb[1].velocity).abs() / 2.0;
        let squash = (speed / 2500.0).min(1.0) * 4.0;
        let lift = self.lift.value.max(0.0);
        let (grow_x, grow_y) = (8.0 * lift, 10.0 * lift - squash);
        let thumb = self.thumb_squeeze.apply(
            Rectangle {
                x: self.thumb[0].value - grow_x,
                y: PAD + 4.0 - grow_y,
                width: (self.thumb[1].value - self.thumb[0].value + grow_x * 2.0).max(0.0),
                height: BAR - 8.0 + grow_y * 2.0,
            },
            0.5,
        );

        let plus = scaled(plus_box(), 1.0 + 0.05 * self.plus_press.value.clamp(-1.6, 1.6));
        let toolbar = Rectangle {
            x: self.toolbar[0].value,
            y: ROW,
            width: (self.toolbar[1].value - self.toolbar[0].value).max(0.0),
            height: BUTTON,
        };

        let (w, h) = (self.menu[0].value.max(BUTTON * 0.5), self.menu[1].value.max(BUTTON * 0.5));
        let opened = ((w - BUTTON) / (MENU.width - BUTTON)).clamp(0.0, 1.0);
        let press = 1.0 + 0.05 * self.more_press.value.clamp(-1.6, 1.6) * (1.0 - opened);
        let right = self.width - PAD;
        let menu = scaled(Rectangle::new(Point::new(right - w, ROW), Size::new(w, h)), press);
        let menu_radius = BUTTON / 2.0 + (22.0 - BUTTON / 2.0) * opened;

        let lift = self.lens_lift.value.max(0.0);
        let d = LENS * (1.0 + LENS_LIFT * lift);
        let (vx, vy) = (self.lens[0].velocity, self.lens[1].velocity);
        let (sx, sy) = ((vx.abs() / 3500.0).min(0.2), (vy.abs() / 3500.0).min(0.2));
        let (lw, lh) = (d * (1.0 + sx - sy * 0.6), d * (1.0 + sy - sx * 0.6));
        let lens =
            Rectangle { x: self.lens[0].value - lw / 2.0, y: self.lens[1].value - lh / 2.0, width: lw, height: lh };
        let [across, down] = self.lens_squeeze;
        let lens = transpose(down.apply(transpose(across.apply(lens, 0.8)), 0.8));

        Scene {
            track,
            thumb,
            thumb_squeezed: (self.thumb_squeeze.along(), self.thumb_squeeze.across(0.5)),
            plus,
            toolbar,
            menu,
            menu_radius,
            opened,
            lens,
        }
    }
}

/// Where everything is this frame, relative to the stage.
struct Scene {
    track: Rectangle,
    thumb: Rectangle,
    /// How much narrower and taller the thumb is for being squeezed.
    thumb_squeezed: (f32, f32),
    plus: Rectangle,
    toolbar: Rectangle,
    menu: Rectangle,
    menu_radius: f32,
    /// How far the menu has opened, 0 to 1.
    opened: f32,
    lens: Rectangle,
}

/// How hard something held is pressed against a wall, as a share of its size: it gives like
/// rubber the further it's pushed, and wobbles back when it's let go.
#[derive(Debug, Clone, Copy)]
struct Squeeze {
    amount: Spring,
    /// Which side the wall is on: -1 before it, 1 after it.
    wall: f32,
}

impl Squeeze {
    /// Squeezed this hard by pushing as far past the wall as you like.
    const MOST: f32 = 0.4;

    fn new() -> Self {
        Self { amount: Spring::new(0.0), wall: 1.0 }
    }

    /// Pushed `past` the wall: how far past where it can go, below 0 for the wall before it.
    fn push(&mut self, past: f32) {
        if past != 0.0 {
            self.wall = past.signum();
        }
        self.amount.target = Self::MOST * (1.0 - (-past.abs() / 90.0).exp());
    }

    fn step(&mut self, dt: f32, held: bool) {
        if !held {
            self.amount.target = 0.0;
        }
        let (response, damping) = if held { (0.12, 0.9) } else { (0.42, 0.36) };
        self.amount.step(dt, response, damping);
    }

    /// How much taller it is across, fattened by `bulge` times as much as it's squeezed.
    fn across(&self, bulge: f32) -> f32 {
        1.0 + bulge * self.amount.value.min(0.6)
    }

    /// How much shorter it is along the squeeze.
    fn along(&self) -> f32 {
        1.0 - self.amount.value.min(0.6)
    }

    /// `r` squeezed along x against its wall, and fattened across by `bulge` times as much.
    fn apply(&self, r: Rectangle, bulge: f32) -> Rectangle {
        let width = r.width * self.along();
        let x = if self.wall > 0.0 { r.x + r.width - width } else { r.x };
        let height = r.height * self.across(bulge);
        Rectangle { x, y: r.center_y() - height / 2.0, width, height }
    }
}

fn transpose(r: Rectangle) -> Rectangle {
    Rectangle { x: r.y, y: r.x, width: r.height, height: r.width }
}

fn track_width() -> f32 {
    440.0
}

/// The thumb at rest under `tab`.
fn rest(tab: usize) -> Rectangle {
    let segment = track_width() / TABS as f32;
    Rectangle::new(Point::new(PAD + segment * tab as f32 + 4.0, PAD + 4.0), Size::new(segment - 8.0, BAR - 8.0))
}

fn plus_box() -> Rectangle {
    Rectangle::new(Point::new(PAD + TOOLBAR + 16.0, ROW), Size::new(BUTTON, BUTTON))
}

fn item_box(menu: &Rectangle, i: usize) -> Rectangle {
    Rectangle::new(Point::new(menu.x + 8.0, menu.y + 8.0 + 44.0 * i as f32), Size::new(menu.width - 16.0, 44.0))
}

fn scaled(r: Rectangle, by: f32) -> Rectangle {
    let (w, h) = (r.width * by, r.height * by);
    Rectangle { x: r.center_x() - w / 2.0, y: r.center_y() - h / 2.0, width: w, height: h }
}

fn round_contains(r: &Rectangle, p: Point) -> bool {
    let (dx, dy) = ((p.x - r.center_x()) / (r.width / 2.0), (p.y - r.center_y()) / (r.height / 2.0));
    dx * dx + dy * dy <= 1.0
}

impl<Message> iced_core::widget::Meta for Stage<'_, Message> {}

impl<'a, Message: Clone + 'a> Widget<Message, Theme, Renderer> for Stage<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(self.tab))
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut self.content);
        let state = tree.state.downcast_mut::<State>();
        if state.tab != self.tab && state.sliding.is_none() {
            state.slide(self.tab);
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Length::Fill, HEIGHT);
        let loose = layout::Limits::new(Size::ZERO, Size::new(MENU.width, BAR));
        for (child, tree) in self.content.iter_mut().zip(&mut tree.children) {
            child.layout(tree, renderer, &loose);
        }
        let width = tree.size.width;
        let state = tree.state.downcast_mut::<State>();
        if state.width == 0.0 {
            state.lens[0].jump(width.min(1100.0) - PAD - LENS * 1.4);
        }
        state.width = width;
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
        let state = tree.state.downcast_mut::<State>();
        let at = cursor.position_in(bounds);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                if state.step(*now, self.look.reduce_motion) {
                    shell.request_redraw();
                }
            },
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let was = state.pointer;
                state.pointer = at;
                if let Some(p) = at {
                    let now = Instant::now();
                    if let Some((then, when)) = state.trail {
                        let dt = now.saturating_duration_since(when).as_secs_f32().max(1e-3);
                        let v = Vector::new((p.x - then.x) / dt, (p.y - then.y) / dt);
                        state.throw = state.throw * 0.6 + v * 0.4;
                    }
                    state.trail = Some((p, now));
                }
                // Held things follow the cursor out of the scrollable too, where it only levitates.
                let anywhere = cursor.observe().position().map(|c| Point::new(c.x - bounds.x, c.y - bounds.y));
                // Held past where it can go, it's squeezed against the wall instead.
                if let (Some(grab), Some(p)) = (state.grab, anywhere) {
                    let (x, y) = (p.x - grab.x, p.y - grab.y);
                    state.lens[0].target = x.clamp(LENS_REACH, state.width - LENS_REACH);
                    state.lens[1].target = y.clamp(LENS_REACH, HEIGHT - LENS_REACH);
                    state.lens_squeeze[0].push(x - state.lens[0].target);
                    state.lens_squeeze[1].push(y - state.lens[1].target);
                }
                if let (Some(grab), Some(p)) = (state.sliding, anywhere) {
                    let segment = track_width() / TABS as f32;
                    let half = (segment - 8.0) / 2.0;
                    let wanted = p.x - grab;
                    let middle = wanted.clamp(PAD + 4.0 + half, PAD + track_width() - 4.0 - half);
                    state.thumb[0].target = middle - half;
                    state.thumb[1].target = middle + half;
                    state.thumb_squeeze.push(wanted - middle);
                }
                if was.is_some() || at.is_some() {
                    shell.request_redraw();
                }
            },
            Event::Mouse(mouse::Event::CursorLeft) => {
                state.pointer = None;
                shell.request_redraw();
            },
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = at else { return };
                let part = state.hit(p);
                state.pressed = part;
                match part {
                    Some(Part::Lens) => {
                        state.grab = Some(Vector::new(p.x - state.lens[0].value, p.y - state.lens[1].value));
                        state.throw = Vector::ZERO;
                    },
                    Some(Part::Thumb) => {
                        let middle = (state.thumb[0].value + state.thumb[1].value) / 2.0;
                        state.sliding = Some(p.x - middle);
                    },
                    Some(Part::Item(_)) => state.show_menu(false),
                    Some(Part::More) => state.show_menu(true),
                    Some(Part::Plus | Part::Tab(_) | Part::Tool) => {},
                    None => {
                        if state.menu_open {
                            state.show_menu(false);
                        }
                        return;
                    },
                }
                shell.capture_event();
                shell.request_redraw();
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let Some(part) = state.pressed.take() else { return };
                match part {
                    Part::Lens => {
                        state.grab = None;
                        let throw = state.throw * 0.14;
                        let width = state.width;
                        state.lens[0].target = (state.lens[0].target + throw.x).clamp(LENS_REACH, width - LENS_REACH);
                        state.lens[1].target = (state.lens[1].target + throw.y).clamp(LENS_REACH, HEIGHT - LENS_REACH);
                    },
                    Part::Thumb => {
                        state.sliding = None;
                        let segment = track_width() / TABS as f32;
                        let middle = (state.thumb[0].target + state.thumb[1].target) / 2.0;
                        let tab = (((middle - PAD) / segment) as usize).min(TABS - 1);
                        state.slide(tab);
                        if tab != self.tab {
                            shell.publish((self.on_tab)(tab));
                        }
                    },
                    Part::Tab(tab) if at.is_some_and(|p| state.hit(p) == Some(Part::Tab(tab))) => {
                        state.slide(tab);
                        if tab != self.tab {
                            shell.publish((self.on_tab)(tab));
                        }
                    },
                    Part::Plus if at.is_some_and(|p| state.hit(p) == Some(Part::Plus)) => state.toggle(),
                    _ => {},
                }
                shell.capture_event();
                shell.request_redraw();
            },
            _ => {},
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
        let scene = state.scene();
        let l = &self.look;
        let pointer = state.pointer;
        let pad = Liquid::SHADOW;
        let area = bounds.expand(pad);
        let shift = |r: Rectangle| Rectangle { x: r.x + pad, y: r.y + pad, ..r };
        let stage = shift(Rectangle::new(Point::ORIGIN, bounds.size()));

        // The bar, toolbar, buttons and lens are one piece of glass, so they melt together.
        let chrome = Material {
            merge: 22.0,
            bezel: 16.0,
            refraction: 1.0,
            dispersion: 0.1,
            blur: 12.0,
            saturate: 1.6,
            tint: Color { a: 0.3, ..l.canvas },
            light: 0.55,
            shadow: 0.22,
            zoom: 1.0,
            beyond: true,
        };
        let blobs = [
            Blob { bounds: shift(scene.track), radius: BAR / 2.0, lift: 0.0, stretch: 1.0 },
            Blob { bounds: shift(scene.toolbar), radius: BUTTON / 2.0, lift: 0.0, stretch: 1.0 },
            Blob { bounds: shift(scene.plus), radius: scene.plus.width / 2.0, lift: 0.0, stretch: 1.0 },
            Blob { bounds: shift(scene.menu), radius: scene.menu_radius, lift: 0.0, stretch: 1.0 },
            Blob {
                bounds: shift(scene.lens),
                radius: scene.lens.width.min(scene.lens.height) / 2.0,
                lift: 1.0,
                stretch: 1.0,
            },
        ];
        let at = pointer.map(|p| Point::new(p.x + pad, p.y + pad));
        renderer.with_layer(*viewport, |renderer| {
            renderer.draw_primitive(area, Liquid::new(blobs, chrome, at).within(stage));
        });

        let children: Vec<_> = self.content.iter().zip(&tree.children).collect();
        let place = |renderer: &mut Renderer, i: usize, middle: Point, scale: f32, clip: Rectangle| {
            let (child, tree) = children[i];
            let size = tree.size;
            let at = Point::new(bounds.x + middle.x - size.width / 2.0, bounds.y + middle.y - size.height / 2.0);
            let clip = Rectangle { x: bounds.x + clip.x, y: bounds.y + clip.y, ..clip };
            let Some(clip) = clip.intersection(viewport) else { return };
            if scale <= 0.01 {
                return;
            }
            let pivot = Vector::new(bounds.x + middle.x, bounds.y + middle.y);
            renderer.with_layer(clip, |renderer| {
                renderer.with_transformation(
                    Transformation::translate(pivot.x, pivot.y)
                        * Transformation::scale(scale)
                        * Transformation::translate(-pivot.x, -pivot.y),
                    |renderer| {
                        child.draw(tree, renderer, theme, style, Layout::new(size).move_to(at), cursor, viewport);
                    },
                );
            });
        };
        // Content is clipped to its own glass, never to the whole stage: iced merges a layer into
        // the one below when their clips match, and the glass would then cover what's inside it.
        let segment = scene.track.width / TABS as f32;
        for i in 0..TABS {
            let middle = Point::new(scene.track.x + segment * (i as f32 + 0.5), scene.track.center_y());
            place(renderer, i, middle, 1.0, scene.track);
        }

        // The toolbar's buttons are uncovered as it slides out, never inside the plus button.
        let reveal = Rectangle {
            width: (scene.toolbar.width.min(scene.plus.x - 6.0 - scene.toolbar.x)).max(0.0),
            ..scene.toolbar
        };
        let slide = (scene.toolbar.x - PAD) * 0.5;
        for i in 0..3 {
            let middle = Point::new(PAD + 40.0 + 70.0 * i as f32 + slide, ROW + BUTTON / 2.0);
            place(renderer, TOOLS + i, middle, 1.0, reveal);
        }
        let opened = ((plus_box().x - scene.toolbar.x) / (plus_box().x - PAD)).clamp(0.0, 1.0);
        let press = scene.plus.width / BUTTON;
        let plus = Point::new(scene.plus.center_x(), scene.plus.center_y());
        place(renderer, PLUS, plus, (1.0 - opened * 1.6).max(0.0) * press, scene.plus);
        place(renderer, CLOSE, plus, (opened * 1.6 - 0.6).clamp(0.0, 1.0) * press, scene.plus);

        let more = Point::new(scene.menu.x + scene.menu.width - BUTTON / 2.0, scene.menu.y + BUTTON / 2.0);
        place(
            renderer,
            MORE,
            more,
            (1.0 - scene.opened * 2.5).max(0.0) * (scene.menu.height / BUTTON).min(1.0),
            scene.menu,
        );
        if state.items {
            let inside = Rectangle { x: scene.menu.x + 4.0, width: (scene.menu.width - 8.0).max(0.0), ..scene.menu };
            for i in 0..3 {
                let item = item_box(&Rectangle::new(scene.menu.position(), MENU), i);
                let middle = Point::new(scene.menu.x + 16.0 + item.width / 2.0 - 8.0, item.center_y());
                place(renderer, ITEMS + i, middle, 0.92 + 0.08 * scene.opened, inside);
            }
        }

        // The thumb is glass over the bar and its tabs, so they bend and grow under it as it lifts.
        // It only ever shows the bar's inside: magnified enough as it grows past the bar's edges
        // that they stay out of it (the shader adds 0.14 a lift to the zoom), and never what's past
        // its own edge. Squeezed, what shows through is squeezed with it.
        let lift = state.lift.value.clamp(0.0, 1.2);
        let (along, across) = scene.thumb_squeezed;
        let tall = (scene.thumb.height / (BAR - 6.0)).max(1.0 + 0.14 * lift);
        let wide = (scene.thumb.height / across / (BAR - 6.0)).max(1.0 + 0.14 * lift) * along;
        let thumb = Material {
            merge: 0.0,
            bezel: 12.0,
            refraction: 1.2,
            dispersion: 0.14,
            blur: 0.0,
            saturate: 1.2,
            tint: Color { a: if l.dark { 0.14 } else { 0.45 }, ..Color::WHITE },
            light: 0.7,
            shadow: 0.18 * lift,
            zoom: wide - 0.14 * lift,
            beyond: false,
        };
        let blob = Blob { bounds: shift(scene.thumb), radius: scene.thumb.height / 2.0, lift, stretch: tall / wide };
        renderer.with_layer(*viewport, |renderer| {
            renderer.draw_primitive(area, Liquid::new([blob], thumb, at).within(stage));
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.grab.is_some() || state.sliding.is_some() {
            return mouse::Interaction::Grabbing;
        }
        match cursor.position_in(layout.bounds()).and_then(|p| state.hit(p)) {
            Some(Part::Lens | Part::Thumb) => mouse::Interaction::Grab,
            Some(Part::Tool) | None => mouse::Interaction::None,
            Some(_) => mouse::Interaction::Pointer,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Steps `state` at 120 Hz until it's still, returning how long that took.
    fn settle(state: &mut State) -> Duration {
        let start = state.now.unwrap_or_else(Instant::now);
        state.now = Some(start);
        for frame in 1..=600 {
            let now = start + Duration::from_secs_f64(frame as f64 / 120.0);
            if !state.step(now, false) {
                return now - start;
            }
        }
        panic!("still moving after five seconds");
    }

    #[test]
    fn a_stage_at_rest_asks_for_no_frames() {
        let mut state = State::new(0);
        state.width = 1000.0;
        assert!(!state.step(Instant::now(), false));
        assert!(!state.step(Instant::now() + Duration::from_millis(8), false));
    }

    #[test]
    fn everything_comes_to_rest() {
        let mut state = State::new(0);
        state.width = 1000.0;
        state.slide(3);
        state.toggle();
        state.show_menu(true);
        assert!(settle(&mut state) < Duration::from_secs(3));
        let scene = state.scene();
        assert_eq!(scene.toolbar.x, PAD);
        assert_eq!(scene.menu.width, MENU.width);
        assert_eq!(state.thumb[0].value, rest(3).x);
    }

    #[test]
    fn the_thumb_lifts_while_it_travels() {
        let mut state = State::new(0);
        state.width = 1000.0;
        state.slide(3);
        let start = Instant::now();
        state.now = Some(start);
        let mut most = 0.0f32;
        for frame in 1..=60 {
            state.step(start + Duration::from_secs_f64(frame as f64 / 120.0), false);
            most = most.max(state.lift.value);
        }
        assert!(most > 0.5, "only lifted {most}");
        settle(&mut state);
        assert_eq!(state.lift.value, 0.0);
    }

    #[test]
    fn held_past_the_end_the_thumb_squeezes_and_springs_back() {
        let mut state = State::new(3);
        state.width = 1000.0;
        state.sliding = Some(0.0);
        settle(&mut state);
        let held = state.scene().thumb;
        state.thumb_squeeze.push(120.0);
        settle(&mut state);
        let squeezed = state.scene().thumb;
        assert!(squeezed.width < held.width * 0.8, "only {} of {}", squeezed.width, held.width);
        assert!(squeezed.height > held.height);
        assert!((squeezed.x + squeezed.width - (held.x + held.width)).abs() < 0.5, "came off the wall");

        state.sliding = None;
        let start = state.now.expect("stepped");
        let mut widest = 0.0f32;
        for frame in 1..=120 {
            state.step(start + Duration::from_secs_f64(frame as f64 / 120.0), false);
            widest = widest.max(state.scene().thumb.width);
        }
        assert!(widest > rest(3).width, "didn't wobble back past its width");
        settle(&mut state);
        assert_eq!(state.scene().thumb, rest(3));
    }

    #[test]
    fn a_closing_menu_hides_its_items_for_good() {
        let mut state = State::new(0);
        state.width = 1000.0;
        state.show_menu(true);
        settle(&mut state);
        assert!(state.items);
        state.show_menu(false);
        let start = state.now.expect("stepped");
        let mut hidden = false;
        for frame in 1..=240 {
            state.step(start + Duration::from_secs_f64(frame as f64 / 120.0), false);
            hidden |= !state.items;
            assert!(!hidden || !state.items, "the items came back on frame {frame}");
        }
        assert!(hidden);
    }

    #[test]
    fn reduced_motion_jumps() {
        let mut state = State::new(0);
        state.width = 1000.0;
        state.toggle();
        assert!(!state.step(Instant::now(), true));
        assert_eq!(state.scene().toolbar.x, PAD);
    }
}
