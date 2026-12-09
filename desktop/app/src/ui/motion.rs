// SPDX-License-Identifier: AGPL-3.0-or-later

//! Timing: the web's easing curves, and how far along something is.

use std::time::{Duration, Instant};

/// A CSS `cubic-bezier()` timing function.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve(pub f32, pub f32, pub f32, pub f32);

pub const EASE_IN: Curve = Curve(0.42, 0.0, 1.0, 1.0);
pub const EASE_OUT: Curve = Curve(0.0, 0.0, 0.58, 1.0);
pub const EASE_IN_OUT: Curve = Curve(0.42, 0.0, 0.58, 1.0);
/// `cubic-bezier(0.16, 1, 0.3, 1)`: a fast start that settles slowly, for things arriving.
pub const SETTLE: Curve = Curve(0.16, 1.0, 0.3, 1.0);
/// `cubic-bezier(0.2, 0.8, 0.2, 1)`: things that move into place.
pub const GLIDE: Curve = Curve(0.2, 0.8, 0.2, 1.0);
/// `cubic-bezier(0.3, 1.35, 0.5, 1)`: overshoots, for bouncy entrances.
pub const SPRING: Curve = Curve(0.3, 1.35, 0.5, 1.0);

impl Curve {
    /// The eased value at `t` (0 to 1).
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if t == 0.0 || t == 1.0 {
            return t;
        }
        let Curve(x1, y1, x2, y2) = self;
        let bezier = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
        };
        // The curve's parameter for x = t, by bisection (x is monotonic for valid curves).
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if bezier(x1, x2, mid) < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        bezier(y1, y2, (lo + hi) / 2.0)
    }
}

/// How far (0 to 1) something that started at `start` and lasts `duration` is at `now`.
pub fn progress(start: Instant, duration: Duration, now: Instant) -> f32 {
    if duration.is_zero() {
        return 1.0;
    }
    (now.saturating_duration_since(start).as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
}

pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// A damped spring pulling `value` to `target`. It keeps its speed when the target moves, so
/// motion that's interrupted carries on instead of starting over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl Spring {
    pub fn new(value: f32) -> Self {
        Self { value, velocity: 0.0, target: value }
    }

    /// Moves `dt` seconds along a spring that would swing back and forth every `response`
    /// seconds without damping, damped by `damping` (1 settles without overshooting, lower
    /// overshoots). Long gaps between frames are cut short so nothing jumps, and stiff springs
    /// take steps short enough to stay stable.
    pub fn step(&mut self, dt: f32, response: f32, damping: f32) {
        let stiffness = (std::f32::consts::TAU / response.max(1e-3)).powi(2);
        let friction = 2.0 * damping * stiffness.sqrt();
        let most = (1.0 / 480.0f32).min(0.1 / stiffness.sqrt().max(friction));
        let left = dt.clamp(0.0, 1.0 / 20.0);
        if left.is_nan() || left <= 0.0 || !most.is_finite() || most <= 0.0 {
            return;
        }
        // However it's tuned, a step takes no more than this many substeps.
        let steps = (left / most).ceil().min(4096.0);
        let h = left / steps;
        // Implicit in the velocity, so it can't blow up even when a substep is long for the spring.
        for _ in 0..steps as u32 {
            self.velocity =
                (self.velocity + stiffness * (self.target - self.value) * h) / (1.0 + friction * h + stiffness * h * h);
            self.value += self.velocity * h;
        }
    }

    /// Whether it's come to rest within `within` of its target, where it's put exactly.
    pub fn settle(&mut self, within: f32) -> bool {
        let rest = (self.target - self.value).abs() < within && self.velocity.abs() < within * 10.0;
        if rest {
            self.jump(self.target);
        }
        rest
    }

    /// Puts it at `value` and holds it there.
    pub fn jump(&mut self, value: f32) {
        *self = Self::new(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves() {
        assert_eq!(EASE_OUT.at(0.0), 0.0);
        assert_eq!(EASE_OUT.at(1.0), 1.0);
        assert!((Curve(0.0, 0.0, 1.0, 1.0).at(0.3) - 0.3).abs() < 1e-3);
        assert!(SETTLE.at(0.2) > 0.6);
        assert!(EASE_IN.at(0.2) < 0.1);
    }

    #[test]
    fn springs_settle_on_their_target() {
        let run = |damping: f32| {
            let mut spring = Spring::new(0.0);
            spring.target = 100.0;
            let mut peak = 0.0f32;
            for frame in 0..240 {
                spring.step(1.0 / 120.0, 0.4, damping);
                peak = peak.max(spring.value);
                if spring.settle(0.01) {
                    return (peak, frame);
                }
            }
            panic!("still moving after two seconds: {spring:?}");
        };
        let (critical, _) = run(1.0);
        assert!(critical <= 100.01, "critical damping overshot to {critical}");
        let (bouncy, _) = run(0.5);
        assert!(bouncy > 110.0, "a bouncy spring only reached {bouncy}");
    }

    #[test]
    fn stiff_springs_stay_stable() {
        for response in [1e-3, 0.01, 0.05] {
            let mut spring = Spring::new(0.0);
            spring.target = 100.0;
            let mut peak = 0.0f32;
            for _ in 0..240 {
                spring.step(1.0 / 480.0, response, 1.0);
                peak = peak.max(spring.value);
            }
            assert!(peak <= 100.01, "a {response}s spring overshot to {peak}");
            assert!((spring.value - 100.0).abs() < 0.01, "a {response}s spring stopped at {}", spring.value);
        }
    }

    #[test]
    fn heavily_damped_springs_still_step() {
        let mut spring = Spring::new(0.0);
        spring.target = 100.0;
        spring.step(1.0 / 20.0, 1e-3, 10_000.0);
        assert!(spring.value.is_finite() && (0.0..=100.0).contains(&spring.value), "{spring:?}");
    }

    #[test]
    fn springs_keep_their_speed_when_retargeted() {
        let mut spring = Spring::new(0.0);
        spring.target = 100.0;
        for _ in 0..10 {
            spring.step(1.0 / 120.0, 0.4, 0.8);
        }
        let speed = spring.velocity;
        spring.target = 0.0;
        spring.step(1.0 / 480.0, 0.4, 0.8);
        assert!(spring.velocity > speed * 0.8, "{} after {speed}", spring.velocity);
    }

    #[test]
    fn long_frames_are_cut_short() {
        let mut spring = Spring::new(0.0);
        spring.target = 100.0;
        spring.step(2.0, 0.4, 1.0);
        assert!(spring.value < 60.0, "{}", spring.value);
    }
}
