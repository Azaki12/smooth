//! Springs that can be interrupted at any moment without a jump, and the motion
//! tokens the shell is built from. No OS code.

use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

/// A mass-1 spring. `omega` is the undamped angular frequency in rad/s, `zeta` the damping ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub omega: f32,
    pub zeta: f32,
}

impl Spring {
    pub const fn new(omega: f32, zeta: f32) -> Self {
        Self { omega, zeta }
    }

    /// What Windows calls the period of a spring animation. Despite the name it is not the time of
    /// one oscillation but the inverse of the angular frequency (measured, not documented).
    pub fn period(&self) -> Duration {
        Duration::from_secs_f32(1.0 / self.omega)
    }

    /// Position and velocity `t` seconds after starting at `x0` with velocity `v0`.
    pub fn sample(&self, x0: f32, v0: f32, target: f32, t: f32) -> (f32, f32) {
        let (w, z, d) = (self.omega, self.zeta, x0 - target);
        if t <= 0.0 {
            return (x0, v0);
        }
        if (z - 1.0).abs() < 1e-3 {
            let c = v0 + w * d;
            let e = (-w * t).exp();
            return (target + (d + c * t) * e, (c - w * (d + c * t)) * e);
        }
        if z < 1.0 {
            let wd = w * (1.0 - z * z).sqrt();
            let e = (-z * w * t).exp();
            let b = (v0 + z * w * d) / wd;
            let (s, c) = (wd * t).sin_cos();
            let x = e * (d * c + b * s);
            let v = -z * w * x + e * wd * (b * c - d * s);
            return (target + x, v);
        }
        let q = w * (z * z - 1.0).sqrt();
        let (r1, r2) = (-z * w + q, -z * w - q);
        let c2 = (v0 - r1 * d) / (r2 - r1);
        let c1 = d - c2;
        let (e1, e2) = ((r1 * t).exp(), (r2 * t).exp());
        (target + c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
    }

    /// Time until the envelope is within `eps` of the travelled distance.
    pub fn settle(&self, eps: f32) -> f32 {
        let decay = if self.zeta <= 1.0 { self.zeta * self.omega } else { self.omega * (self.zeta - (self.zeta * self.zeta - 1.0).sqrt()) };
        -eps.ln() / decay
    }

    pub fn overshoot(&self) -> f32 {
        if self.zeta >= 1.0 {
            0.0
        } else {
            (-self.zeta * std::f32::consts::PI / (1.0 - self.zeta * self.zeta).sqrt()).exp()
        }
    }
}

/// A value on a spring. Mirrors what the compositor runs, so a new target can start
/// from the exact position and velocity on screen.
#[derive(Clone, Copy, Debug)]
pub struct Animated {
    pub spring: Spring,
    from: f32,
    velocity: f32,
    target: f32,
    start: Instant,
    instant: bool,
}

impl Animated {
    pub fn new(value: f32) -> Self {
        Self { spring: Spring::new(15.0, 1.0), from: value, velocity: 0.0, target: value, start: Instant::now(), instant: true }
    }
    pub fn target(&self) -> f32 {
        self.target
    }
    pub fn at(&self, now: Instant) -> (f32, f32) {
        if self.instant {
            return (self.target, 0.0);
        }
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        if t > self.spring.settle(0.0005) {
            return (self.target, 0.0);
        }
        self.spring.sample(self.from, self.velocity, self.target, t)
    }
    pub fn value(&self, now: Instant) -> f32 {
        self.at(now).0
    }
    /// How long until it is within `eps` of its target and stays there.
    pub fn left(&self, now: Instant, eps: f32) -> Duration {
        if self.settled(now) {
            return Duration::ZERO;
        }
        let gone = now.saturating_duration_since(self.start).as_secs_f32();
        const STEP: f32 = 0.004;
        let steps = ((self.spring.settle(0.0005) - gone) / STEP).max(0.0) as u32;
        let far = |i: &u32| (self.spring.sample(self.from, self.velocity, self.target, gone + *i as f32 * STEP).0 - self.target).abs() > eps;
        (0..=steps).rev().find(far).map_or(Duration::ZERO, |i| Duration::from_secs_f32((i + 1) as f32 * STEP))
    }
    pub fn settled(&self, now: Instant) -> bool {
        self.instant || now.saturating_duration_since(self.start).as_secs_f32() > self.spring.settle(0.0005)
    }
    pub fn set(&mut self, value: f32) {
        *self = Self { target: value, from: value, velocity: 0.0, instant: true, ..*self };
    }
    /// Head for `target`, keeping position and velocity. Returns the starting velocity.
    pub fn go(&mut self, now: Instant, target: f32, spring: Option<Spring>) -> f32 {
        let Some(spring) = spring else {
            self.set(target);
            return 0.0;
        };
        let (x, v) = self.at(now);
        *self = Self { spring, from: x, velocity: v, target, start: now, instant: (x - target).abs() < 1e-4 && v.abs() < 1e-3 };
        v
    }
}

/// One notch of a wheel, in the unit Windows counts in.
pub const NOTCH: i32 = 120;
/// How far a turn of the wheel scrolls. `lines` is what Windows is set to for one notch, and there is a value for a whole page. `view` is as
/// much as can be seen.
pub fn wheel(delta: i32, lines: u32, view: f32) -> f32 {
    const LINE: f32 = 40.0;
    // A little of what was there stays, to go on from.
    let page = (view * 0.9).max(LINE);
    let notch = if lines == u32::MAX { page } else { (lines as f32 * LINE).min(page) };
    -delta as f32 / NOTCH as f32 * notch
}

/// Something long that scrolls under a window of the height `view`. It is painted in strips of the height `tile`, and only some of them are there.
#[derive(Clone, Copy, Debug)]
pub struct Strips {
    pub tile: f32,
    pub total: f32,
    pub view: f32,
}
impl Strips {
    /// The strips that are needed where the scrolling is at `y`, and a little more on both sides.
    pub fn around(&self, y: f32) -> RangeInclusive<i32> {
        let last = ((self.total / self.tile).ceil() as i32 - 1).max(0);
        let at = |y: f32| ((y / self.tile).floor() as i32).clamp(0, last);
        at(y - self.tile * 0.5)..=at(y + self.view + self.tile * 0.5)
    }
    /// For a way from `at`, where it is now, to `to`: where it begins, and the strips that are needed until it has arrived. Nobody can see what flies past
    /// for many pages, and painting all that would take longer than the way, so a long one begins not far from its end.
    pub fn way(&self, at: f32, to: f32) -> (f32, RangeInclusive<i32>) {
        let far = self.view * 2.0;
        let begin = at.clamp(to - far, to + far);
        let (a, b) = (self.around(begin), self.around(to));
        (begin, *a.start().min(b.start())..=*a.end().max(b.end()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Springy,
    Calm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Speed {
    Relaxed,
    #[default]
    Normal,
    Snappy,
}

/// Every duration and spring in the shell comes from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Motion {
    pub style: Style,
    pub speed: Speed,
    /// Windows' "Animation effects" is off: everything arrives at once.
    pub reduced: bool,
}

impl Motion {
    fn k(&self) -> f32 {
        match self.speed {
            Speed::Relaxed => 0.72,
            Speed::Normal => 1.0,
            Speed::Snappy => 1.4,
        }
    }
    fn spring(&self, omega: f32, zeta: f32) -> Option<Spring> {
        if self.reduced {
            return None;
        }
        let zeta = if self.style == Style::Calm { 1.0 } else { zeta };
        Some(Spring::new(omega * self.k(), zeta))
    }
    fn time(&self, ms: f32) -> Duration {
        if self.reduced {
            Duration::ZERO
        } else {
            Duration::from_secs_f32(ms / 1000.0 / self.k())
        }
    }
    /// The pill growing into a panel, an island opening.
    pub fn panel(&self) -> Option<Spring> {
        self.spring(15.0, 0.78)
    }
    /// Shrinking back never overshoots: a bounce on the way out reads as a glitch.
    pub fn retreat(&self) -> Option<Spring> {
        self.spring(19.0, 1.0)
    }
    /// Selection rings, dragged things finding their place, icon magnification.
    pub fn follow(&self) -> Option<Spring> {
        self.spring(22.0, 0.82)
    }
    /// What is scrolled, with the wheel or `fine`, by a touchpad: that one is under the finger, and only the single steps are smoothed out.
    /// Never slower than this, as waiting for a page is no motion anybody asked for.
    pub fn scroll(&self, fine: bool) -> Option<Spring> {
        let omega = if fine { 90.0 } else { 42.0 };
        (!self.reduced).then(|| Spring::new(omega * self.k().max(1.0), 1.0))
    }
    pub fn content_in(&self) -> Duration {
        self.time(150.0)
    }
    pub fn content_out(&self) -> Duration {
        self.time(80.0)
    }
    pub fn popover(&self) -> Duration {
        self.time(140.0)
    }
    /// Coming over the edge of the screen. `near` is 1 at the pointer and falls to 0 far from it:
    /// what is close swings the most, so the bar looks fullest where the pointer is.
    pub fn emerge(&self, near: f32) -> Option<Spring> {
        self.spring(23.0 + 4.0 * near, 0.78 - 0.24 * near)
    }
    /// Going back over it.
    pub fn sink(&self) -> Option<Spring> {
        self.spring(24.0, 1.0)
    }
    /// When the wave that starts at the pointer gets `far` away from it.
    pub fn wave(&self, far: f32) -> Duration {
        self.time((far / 8.0).clamp(0.0, 120.0))
    }
    /// Something small that was let go, or has just appeared.
    pub fn bounce(&self) -> Option<Spring> {
        self.spring(25.0, 0.42)
    }
    /// What hangs on the pointer swings back.
    pub fn swing(&self) -> Option<Spring> {
        self.spring(13.0, 0.5)
    }
    /// One hop of an icon, from the ground to the ground.
    pub fn hop(&self) -> Duration {
        if self.style == Style::Calm {
            Duration::ZERO
        } else {
            self.time(520.0)
        }
    }
    /// Light spreading from a click.
    pub fn bloom(&self) -> Duration {
        self.time(420.0)
    }
    /// A picture on its way across the screen; not at all for those who like it calm.
    pub fn flight(&self) -> Duration {
        if self.style == Style::Calm {
            Duration::ZERO
        } else {
            self.time(560.0)
        }
    }
    /// Hover and press feedback drawn by the app itself.
    pub fn feedback(&self) -> Option<Spring> {
        self.spring(32.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrives_and_overshoots_as_configured() {
        let s = Spring::new(15.0, 0.7);
        let peak = (0..2000).map(|i| s.sample(0.0, 0.0, 1.0, i as f32 / 1000.0).0).fold(0.0, f32::max);
        assert!((peak - 1.0 - s.overshoot()).abs() < 1e-3);
        assert!((s.sample(0.0, 0.0, 1.0, 3.0).0 - 1.0).abs() < 1e-4);
    }

    #[test]
    fn it_is_there_when_it_says_so() {
        let t0 = Instant::now();
        for z in [0.5, 0.78, 1.0, 1.6] {
            let mut a = Animated::new(0.0);
            assert_eq!(a.left(t0, 1.0), Duration::ZERO);
            a.go(t0, 300.0, Some(Spring::new(21.0, z)));
            let there = a.left(t0, 1.0);
            assert!((a.value(t0 + there - Duration::from_millis(4)) - 300.0).abs() > 1.0, "{z}: not sooner");
            for ms in (0..1000).step_by(5) {
                assert!((a.value(t0 + there + Duration::from_millis(ms)) - 300.0).abs() <= 1.0, "{z}: and it stays");
            }
            let later = a.left(t0 + there / 2, 1.0);
            assert!(later.abs_diff(there / 2) <= Duration::from_millis(5), "{z}: {later:?} of {there:?}");
        }
    }
    #[test]
    fn a_page_comes_along_with_the_wheel() {
        let at = |s: Spring, ms: f32| s.sample(0.0, 0.0, 1.0, ms / 1000.0).0;
        for speed in [Speed::Relaxed, Speed::Normal, Speed::Snappy] {
            let m = Motion { speed, ..Default::default() };
            let (wheel, touch) = (m.scroll(false).unwrap(), m.scroll(true).unwrap());
            assert!(at(wheel, 100.0) > 0.9 && at(touch, 45.0) > 0.9, "{speed:?}");
            assert_eq!((wheel.overshoot(), touch.overshoot()), (0.0, 0.0));
        }
        // Two fingers that move evenly: how far the page is behind them, in pixels.
        let (mut a, t0, spring) = (Animated::new(0.0), Instant::now(), Motion::default().scroll(true));
        let mut behind: f32 = 0.0;
        for i in 1..60u64 {
            let now = t0 + Duration::from_millis(i * 8);
            behind = behind.max(i as f32 * 8.0 - a.value(now));
            a.go(now, i as f32 * 8.0, spring);
        }
        assert!(behind < 32.0, "{behind} at 1000 pixels a second");
        assert_eq!(Motion { reduced: true, ..Default::default() }.scroll(false), None);
    }
    #[test]
    fn a_notch_is_what_windows_says() {
        assert_eq!((wheel(-120, 3, 600.0), wheel(120, 3, 600.0), wheel(-240, 1, 600.0)), (120.0, -120.0, 80.0));
        assert_eq!(wheel(-30, 3, 600.0), 30.0);
        // A whole page, or more lines than there are, leaves some of what was there.
        assert_eq!((wheel(-120, u32::MAX, 600.0), wheel(-120, 100, 600.0)), (540.0, 540.0));
        assert_eq!((wheel(-120, 0, 600.0), wheel(0, 3, 600.0)), (0.0, 0.0));
        assert!(wheel(-120, u32::MAX, 0.0) > 0.0);
    }
    /// Plays somebody who scrolls: at these moments to these places. Gives back for how many milliseconds a part of the page was empty, and how many strips
    /// there were at most.
    fn plays(s: Strips, goes: &[(u64, f32)], spring: Option<Spring>, whole_way: bool) -> (u32, usize) {
        let (t0, mut a) = (Instant::now(), Animated::new(0.0));
        let mut there: std::collections::BTreeSet<i32> = s.around(0.0).collect();
        let (mut empty, mut most) = (0, 0);
        for ms in 0..goes.last().unwrap().0 + 400 {
            let now = t0 + Duration::from_millis(ms);
            for (_, to) in goes.iter().filter(|g| g.0 == ms) {
                let (begin, need) = if whole_way { s.way(a.value(now), *to) } else { (a.value(now), s.around(*to)) };
                there.retain(|i| (need.start() - 1..=need.end() + 1).contains(i));
                there.extend(need);
                if (begin - a.value(now)).abs() > 1e-3 {
                    a.set(begin);
                }
                a.go(now, *to, spring);
            }
            if a.left(now, 1.0).is_zero() {
                let need = s.around(a.target());
                there.retain(|i| (need.start() - 1..=need.end() + 1).contains(i));
            }
            most = most.max(there.len());
            let y = a.value(now).max(0.0);
            let seen = (y / s.tile).floor() as i32..=(((y + s.view).min(s.total) - 0.5) / s.tile).floor() as i32;
            empty += seen.into_iter().any(|i| !there.contains(&i)) as u32;
        }
        (empty, most)
    }
    #[test]
    fn a_page_is_never_empty_on_the_way() {
        let (wheel, follow) = (Motion::default().scroll(false), Spring::new(22.0, 1.0));
        let long = Strips { tile: 480.0, total: 12_000.0, view: 700.0 };
        let end = long.total - long.view;
        let spun: Vec<(u64, f32)> = (1..60).map(|i| (i * 8, (i as f32 * 540.0).min(end))).collect();
        let back: Vec<(u64, f32)> = (1..40).map(|i| (i * 30, if i % 2 == 0 { 0.0 } else { 3000.0 })).collect();
        for (what, goes, spring) in [
            ("Tab from one end to the other", vec![(10, end), (400, 0.0), (460, end)], follow),
            ("a wheel set to a whole page", (1..20).map(|i| (i * 60, (i as f32 * 630.0).min(end))).collect(), wheel.unwrap()),
            ("a wheel that spins freely", spun, wheel.unwrap()),
            ("there and back", back, wheel.unwrap()),
        ] {
            assert!(plays(long, &goes, Some(spring), false).0 > 20, "{what}: with the strips of the end only it would be");
            let (empty, most) = plays(long, &goes, Some(spring), true);
            assert_eq!(empty, 0, "{what}");
            assert!(most as f32 * long.tile <= long.view * 3.0 + long.tile * 5.0, "{what}: {most} strips");
        }
        assert_eq!(plays(long, &[(5, end)], None, true).0, 0, "without motion");
    }
    #[test]
    fn only_the_strips_near_by_are_there() {
        let s = Strips { tile: 480.0, total: 5000.0, view: 600.0 };
        assert_eq!((s.around(0.0), s.around(4400.0)), (0..=1, 8..=10));
        assert_eq!(s.way(0.0, 100.0), (0.0, 0..=1));
        assert_eq!(s.way(0.0, 4400.0).0, 3200.0);
        assert_eq!(s.way(4400.0, 0.0).0, 1200.0);
        assert_eq!(Strips { total: 100.0, ..s }.way(0.0, 0.0).1, 0..=0);
    }
    #[test]
    fn velocity_is_the_derivative() {
        for z in [0.5, 0.8, 1.0, 1.6] {
            let s = Spring::new(12.0, z);
            let h = 1e-3;
            for t in [0.05f32, 0.2, 0.5] {
                let d = (s.sample(3.0, -4.0, 8.0, t + h).0 - s.sample(3.0, -4.0, 8.0, t - h).0) / (2.0 * h);
                assert!((d - s.sample(3.0, -4.0, 8.0, t).1).abs() < 0.05, "zeta {z} t {t}");
            }
        }
    }

    #[test]
    fn interrupting_does_not_jump() {
        let t0 = Instant::now();
        let mut a = Animated::new(0.0);
        a.go(t0, 100.0, Some(Spring::new(15.0, 0.75)));
        let mid = t0 + Duration::from_millis(90);
        let (x, v) = a.at(mid);
        a.go(mid, 20.0, Some(Spring::new(19.0, 1.0)));
        let (x2, v2) = a.at(mid);
        assert!((x - x2).abs() < 1e-3 && (v - v2).abs() < 1e-2 && v > 0.0);
    }

    #[test]
    fn reduced_motion_is_instant() {
        let m = Motion { reduced: true, ..Default::default() };
        assert!(m.panel().is_none() && m.content_in().is_zero());
        let mut a = Animated::new(0.0);
        a.go(Instant::now(), 5.0, m.panel());
        assert_eq!(a.value(Instant::now()), 5.0);
    }

    #[test]
    fn the_wave_starts_at_the_pointer() {
        let m = Motion::default();
        assert!(m.wave(0.0).is_zero() && m.wave(-5.0).is_zero());
        assert!(m.wave(100.0) < m.wave(300.0) && m.wave(1e6) <= Duration::from_millis(121));
        assert!(m.emerge(1.0).unwrap().overshoot() > m.emerge(0.0).unwrap().overshoot());
    }

    #[test]
    fn calm_never_overshoots() {
        let m = Motion { style: Style::Calm, ..Default::default() };
        assert_eq!(m.panel().unwrap().overshoot(), 0.0);
        assert_eq!(m.emerge(1.0).unwrap().overshoot(), 0.0);
        assert!(m.hop().is_zero());
    }
}
