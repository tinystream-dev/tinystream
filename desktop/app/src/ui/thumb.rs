// SPDX-License-Identifier: AGPL-3.0-or-later

//! A glass thumb sliding along a track on springs, as in a segmented control or a tab bar: the
//! edge in front leads and the one behind catches up, it lifts off the track while it travels or
//! is held, and held past the track's ends it's squeezed against them.

use iced_core::{Color, Rectangle};

use super::liquid::{Blob, Material};
use super::motion::Spring;

#[derive(Debug, Clone, Copy)]
pub struct Thumb {
    /// Its left and right edges.
    edges: [Spring; 2],
    lift: Spring,
    /// Where on it it was grabbed, from its middle, while it's held.
    grab: Option<f32>,
    /// Where its middle was dragged to, past the track's ends too.
    aim: Option<f32>,
    squeeze: Squeeze,
}

impl Thumb {
    pub fn new(left: f32, right: f32) -> Self {
        Self {
            edges: [Spring::new(left), Spring::new(right)],
            lift: Spring::new(0.0),
            grab: None,
            aim: None,
            squeeze: Squeeze::new(),
        }
    }

    /// Slides to `left`..`right`.
    pub fn go(&mut self, left: f32, right: f32) {
        self.edges[0].target = left;
        self.edges[1].target = right;
    }

    /// Where it's going.
    pub fn target(&self) -> (f32, f32) {
        (self.edges[0].target, self.edges[1].target)
    }

    pub fn held(&self) -> bool {
        self.grab.is_some()
    }

    /// Grabbed at `x`.
    pub fn hold(&mut self, x: f32) {
        self.grab = Some(x - self.middle());
        self.aim = None;
    }

    /// Held and dragged to `x`, between `start` and `end`: past them, it's squeezed against them.
    pub fn drag(&mut self, x: f32, start: f32, end: f32) {
        let Some(grab) = self.grab else { return };
        let half = (self.edges[1].target - self.edges[0].target) / 2.0;
        let wanted = x - grab;
        let middle = wanted.clamp(start + half, (end - half).max(start + half));
        self.go(middle - half, middle + half);
        self.squeeze.push(wanted - middle);
        self.aim = Some(wanted);
    }

    /// Let go: where its middle was dragged to, even past where it could go, or where it was headed
    /// if it wasn't dragged; so a wide thumb pulled hard against an end still reaches a narrow
    /// choice there.
    pub fn let_go(&mut self) -> f32 {
        self.grab = None;
        self.aim.take().unwrap_or((self.edges[0].target + self.edges[1].target) / 2.0)
    }

    fn middle(&self) -> f32 {
        (self.edges[0].value + self.edges[1].value) / 2.0
    }

    fn speed(&self) -> f32 {
        (self.edges[0].velocity + self.edges[1].velocity).abs() / 2.0
    }

    /// How wide it is where it's going.
    fn width(&self) -> f32 {
        (self.edges[1].target - self.edges[0].target).max(1.0)
    }

    /// How lifted it is: 0 sitting, 1 held.
    pub fn lift(&self) -> f32 {
        self.lift.value.clamp(0.0, 1.2)
    }

    /// Moves it on by `dt` seconds, or straight to where it's going when motion is reduced; whether
    /// it's still moving.
    pub fn step(&mut self, dt: f32, still: bool) -> bool {
        // Lifted while it's held, and as it travels, by how many of its widths a second.
        self.lift.target = if self.held() { 1.0 } else { (self.speed() / (7.0 * self.width())).min(1.0) };
        if still {
            for spring in self.springs() {
                spring.jump(spring.target);
            }
            self.squeeze.amount.jump(0.0);
            return false;
        }
        // The edge in front quick and bouncy, the one behind slower; held, both follow closely.
        let right = self.edges[1].target > self.edges[1].value;
        let (lead, trail) = ((0.3, 0.62), (0.46, 0.82));
        let (l, r) = if self.held() {
            ((0.18, 0.9), (0.18, 0.9))
        } else if right {
            (trail, lead)
        } else {
            (lead, trail)
        };
        self.edges[0].step(dt, l.0, l.1);
        self.edges[1].step(dt, r.0, r.1);
        self.lift.step(dt, 0.4, 0.6);
        self.squeeze.step(dt, self.held());

        let mut moving = false;
        for spring in &mut self.edges {
            moving |= !spring.settle(0.05);
        }
        for spring in [&mut self.lift, &mut self.squeeze.amount] {
            moving |= !spring.settle(0.001);
        }
        moving
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        self.edges.iter_mut().chain([&mut self.lift, &mut self.squeeze.amount])
    }

    /// Where it is now, sitting `top`..`top + height`: grown as it lifts, a little flatter as it
    /// rushes, and squeezed against the track's ends.
    pub fn bounds(&self, top: f32, height: f32) -> Rectangle {
        let lift = self.lift.value.max(0.0);
        let rush = (self.speed() / (24.0 * self.width())).min(1.0) * 0.07;
        let (grow_x, grow_y) = (0.14 * height * lift, (0.18 * lift - rush) * height);
        self.squeeze.apply(
            Rectangle {
                x: self.edges[0].value - grow_x,
                y: top - grow_y,
                width: (self.edges[1].value - self.edges[0].value + grow_x * 2.0).max(0.0),
                height: height + grow_y * 2.0,
            },
            0.5,
        )
    }

    /// Where it is now inside a non-glass track (`0`..`track`, `top`..`top + height`): clamped to
    /// the track and squeezed along it at the ends without spilling past its height.
    pub fn flat_bounds(&self, top: f32, height: f32, track: f32) -> Rectangle {
        let x = self.edges[0].value.clamp(0.0, track);
        let far = self.edges[1].value.clamp(x, track);
        let squeezed = self.squeeze.apply(Rectangle { x, y: top, width: (far - x).max(0.0), height }, 0.0);
        let x = squeezed.x.clamp(0.0, track);
        let far = (squeezed.x + squeezed.width).clamp(x, track);
        Rectangle { x, width: far - x, ..squeezed }
    }

    /// Its glass, at `bounds` (relative to where it's drawn) over a track `room` tall inside:
    /// lifted and grown past the track's edges, it magnifies enough that they stay out of it,
    /// and only ever shows what's under it, squeezed with it. Tinted with `tint`, which clears
    /// as it lifts.
    pub fn glass(&self, bounds: Rectangle, room: f32, tint: Color) -> (Blob, Material) {
        let lift = self.lift();
        let tall = (bounds.height / room).max(1.0 + 0.14 * lift);
        let wide = (bounds.height / self.squeeze.across(0.5) / room).max(1.0 + 0.14 * lift) * self.squeeze.along();
        let blob = Blob::new(bounds, bounds.height / 2.0).lift(lift).stretch(tall / wide);
        let material = Material {
            merge: 0.0,
            bezel: (bounds.height * 0.22).min(12.0),
            refraction: 1.2,
            dispersion: 0.14,
            blur: 0.0,
            saturate: 1.2,
            tint,
            light: 0.7,
            shadow: 0.18 * lift,
            // The shader adds 0.14 a lift.
            zoom: wide - 0.14 * lift,
            beyond: false,
        };
        (blob, material)
    }
}

/// How hard something held is pressed against a wall, as a share of its size: it gives like
/// rubber the further it's pushed, and wobbles back when it's let go.
#[derive(Debug, Clone, Copy)]
pub struct Squeeze {
    pub amount: Spring,
    /// Which side the wall is on: -1 before it, 1 after it.
    wall: f32,
}

impl Squeeze {
    /// Squeezed this hard by pushing as far past the wall as you like.
    const MOST: f32 = 0.4;

    pub fn new() -> Self {
        Self { amount: Spring::new(0.0), wall: 1.0 }
    }

    /// Pushed `past` the wall: how far past where it can go, below 0 for the wall before it.
    pub fn push(&mut self, past: f32) {
        if past != 0.0 {
            self.wall = past.signum();
        }
        self.amount.target = Self::MOST * (1.0 - (-past.abs() / 90.0).exp());
    }

    pub fn step(&mut self, dt: f32, held: bool) {
        if !held {
            self.amount.target = 0.0;
        }
        let (response, damping) = if held { (0.12, 0.9) } else { (0.42, 0.36) };
        self.amount.step(dt, response, damping);
    }

    /// How much taller it is across, fattened by `bulge` times as much as it's squeezed.
    pub fn across(&self, bulge: f32) -> f32 {
        1.0 + bulge * self.amount.value.min(0.6)
    }

    /// How much shorter it is along the squeeze.
    pub fn along(&self) -> f32 {
        1.0 - self.amount.value.min(0.6)
    }

    /// `r` squeezed along x against its wall, and fattened across by `bulge` times as much.
    pub fn apply(&self, r: Rectangle, bulge: f32) -> Rectangle {
        let width = r.width * self.along();
        let x = if self.wall > 0.0 { r.x + r.width - width } else { r.x };
        let height = r.height * self.across(bulge);
        Rectangle { x, y: r.center_y() - height / 2.0, width, height }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steps `thumb` at 120 Hz until it's still, failing after five seconds.
    fn settle(thumb: &mut Thumb) {
        for _ in 0..600 {
            if !thumb.step(1.0 / 120.0, false) {
                return;
            }
        }
        panic!("still moving after five seconds");
    }

    #[test]
    fn it_lifts_while_it_travels_and_settles_where_it_went() {
        let mut thumb = Thumb::new(0.0, 100.0);
        thumb.go(300.0, 400.0);
        let mut most = 0.0f32;
        for _ in 0..60 {
            thumb.step(1.0 / 120.0, false);
            most = most.max(thumb.lift());
        }
        assert!(most > 0.5, "only lifted {most}");
        settle(&mut thumb);
        assert_eq!(thumb.lift(), 0.0);
        assert_eq!(thumb.bounds(0.0, 40.0), Rectangle { x: 300.0, y: 0.0, width: 100.0, height: 40.0 });
    }

    #[test]
    fn held_past_the_end_it_squeezes_against_it_and_springs_back() {
        let mut thumb = Thumb::new(300.0, 400.0);
        thumb.hold(350.0);
        settle(&mut thumb);
        let held = thumb.bounds(0.0, 40.0);
        thumb.drag(520.0, 0.0, 400.0);
        settle(&mut thumb);
        let squeezed = thumb.bounds(0.0, 40.0);
        assert!(squeezed.width < held.width * 0.8, "only {} of {}", squeezed.width, held.width);
        assert!(squeezed.height > held.height);
        assert!((squeezed.x + squeezed.width - (held.x + held.width)).abs() < 0.5, "came off the end");

        assert_eq!(thumb.let_go(), 520.0, "lets go where it was pulled, past the end");
        let mut widest = 0.0f32;
        for _ in 0..120 {
            thumb.step(1.0 / 120.0, false);
            widest = widest.max(thumb.bounds(0.0, 40.0).width);
        }
        assert!(widest > 100.0, "didn't wobble back past its width");
        settle(&mut thumb);
        assert_eq!(thumb.bounds(0.0, 40.0), Rectangle { x: 300.0, y: 0.0, width: 100.0, height: 40.0 });
    }

    #[test]
    fn reduced_motion_jumps() {
        let mut thumb = Thumb::new(0.0, 100.0);
        thumb.go(300.0, 400.0);
        assert!(!thumb.step(1.0 / 120.0, true));
        assert_eq!(thumb.bounds(0.0, 40.0).x, 300.0);
    }
}
