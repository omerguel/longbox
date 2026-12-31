//! How things move: springs that keep their speed when they get a new goal, and the clock that
//! drives them.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Moves `x` with the speed `v` to `goal`. It starts softly and does not go over the goal. With a
/// larger `k` it takes less time.
pub fn settle(x: &mut f32, v: &mut f32, goal: f32, k: f32, dt: f32) {
    let far = *x - goal;
    let a = (*v + k * far) * dt;
    let e = (-k * dt).exp();
    *v = (*v - k * a) * e;
    *x = goal + (far + a) * e;
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A movement of a number to a goal in a set time. It can get a new goal at any time.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    pub at: f32,
    pub goal: f32,
    /// The speed.
    pub v: f32,
    /// The start, the speed there, the time and the part of it that is over.
    from: f32,
    v0: f32,
    time: f32,
    u: f32,
}

impl Default for Glide {
    fn default() -> Glide {
        Glide::rest(0.0)
    }
}

impl Glide {
    /// A number that lies still.
    pub fn rest(at: f32) -> Glide {
        Glide { at, goal: at, v: 0.0, from: at, v0: 0.0, time: 1.0, u: 1.0 }
    }

    pub fn is_done(&self) -> bool {
        self.u >= 1.0
    }

    /// Starts from the present place and speed. `push` is the least speed at the start: 1 is the
    /// mean speed.
    pub fn send(&mut self, goal: f32, time: f32, push: f32) {
        self.goal = goal;
        self.from = self.at;
        self.u = 0.0;
        self.time = time;
        let way = goal - self.at;
        // What is thrown does not go over its goal.
        let most = 3.0 * way;
        let v = self.v * time;
        self.v0 = if way >= 0.0 { v.clamp(0.0, most) } else { v.clamp(most, 0.0) };
        if self.v0.abs() < way.abs() * push {
            self.v0 = way * push;
        }
    }

    pub fn step(&mut self, dt: f32) {
        if self.u >= 1.0 {
            return;
        }
        self.u = (self.u + dt / self.time).min(1.0);
        let u = self.u;
        let next = self.from + self.v0 * (u * (1.0 - u) * (1.0 - u)) + (self.goal - self.from) * (u * u * (3.0 - 2.0 * u));
        if dt > 0.0 {
            self.v = (next - self.at) / dt;
        }
        self.at = if u >= 1.0 { self.goal } else { next };
        if u >= 1.0 {
            self.v = 0.0;
        }
    }
}

/// A value that follows its goal and keeps its speed when the goal changes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub at: f32,
    pub v: f32,
}

impl Spring {
    pub fn rest(at: f32) -> Spring {
        Spring { at, v: 0.0 }
    }

    /// One step to `goal`. `near` is how close counts as there. True while it moves.
    pub fn go(&mut self, goal: f32, k: f32, near: f32, dt: f32) -> bool {
        if self.at == goal && self.v == 0.0 {
            return false;
        }
        settle(&mut self.at, &mut self.v, goal, k, dt);
        if (self.at - goal).abs() < near && self.v.abs() < near * k {
            *self = Spring::rest(goal);
            return false;
        }
        true
    }
}

/// How fast a control answers a press, how fast it lets go, and how fast larger things move.
pub const PRESS: f32 = 60.0;
pub const RELEASE: f32 = 22.0;
pub const MOVE: f32 = 16.0;

/// Values that views ask for by name while they render, so a view only says where a value goes.
#[derive(Default)]
pub struct Motions {
    all: HashMap<u64, (Spring, u32)>,
    round: u32,
    dt: f32,
    still: bool,
    moving: bool,
}

fn key_of(key: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    h.finish()
}

impl Motions {
    /// Starts a render. A value that nobody has asked for in the last one is forgotten.
    pub fn begin(&mut self, dt: f32, still: bool) {
        let round = self.round;
        self.all.retain(|_, (_, r)| *r == round);
        self.round = round.wrapping_add(1);
        (self.dt, self.still, self.moving) = (dt, still, false);
    }

    /// The value with this name on its way to `goal`. The first time, it is there.
    pub fn to(&mut self, key: impl Hash, goal: f32, k: f32) -> f32 {
        self.from(key, goal, goal, k)
    }

    /// The same, but the first time it starts at `start`.
    pub fn from(&mut self, key: impl Hash, start: f32, goal: f32, k: f32) -> f32 {
        let (s, round) = self.all.entry(key_of(key)).or_insert((Spring::rest(start), 0));
        *round = self.round;
        if self.still {
            *s = Spring::rest(goal);
        } else {
            self.moving |= s.go(goal, k, 0.002, self.dt);
        }
        s.at
    }

    /// A press or a hover: it comes at once and goes away softly.
    pub fn touch(&mut self, key: impl Hash, on: bool) -> f32 {
        self.to(key, if on { 1.0 } else { 0.0 }, if on { PRESS } else { RELEASE })
    }

    pub fn is_moving(&self) -> bool {
        self.moving
    }
}

/// Turns the times of the renders into even steps. A display shows a picture at each refresh, but
/// the work for it starts a little sooner or later each time. A movement that used those times would
/// shake.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    /// The time of the last step on the grid of the display, or 0 after a rest.
    at: f64,
    /// Always this step, for tests.
    pub fixed: Option<f32>,
}

impl Default for Clock {
    fn default() -> Clock {
        Clock { at: 0.0, fixed: None }
    }
}

impl Clock {
    /// The seconds since the last step, for a display with `period` seconds for each picture.
    pub fn tick(&mut self, now: f64, period: f64) -> f32 {
        if let Some(dt) = self.fixed {
            return dt;
        }
        let gap = now - self.at;
        if self.at == 0.0 || !(0.0..0.25).contains(&gap) {
            self.at = now;
            return period as f32;
        }
        // Whole refreshes, and none when input asks for a second picture in the same one.
        let n = (gap / period).round();
        self.at += n * period;
        // The grid follows the real time slowly.
        self.at += (now - self.at) * 0.06;
        ((n * period) as f32).min(0.05)
    }

    /// After a rest the time starts new. Else the first step would be a jump.
    pub fn rest(&mut self) {
        self.at = 0.0;
    }
}

/// A list that moves up and down, or to the side: the fingers, a wheel or a goal move it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Roll {
    pub at: f32,
    v: f32,
    goal: Option<f32>,
    /// The most that it goes.
    pub most: f32,
    /// How much it shows, for the rubber band.
    pub view: f32,
    /// Whether fingers are on it, and whether what comes after them still counts.
    held: bool,
    coasts: bool,
    pace: f32,
    last: f64,
}

/// How fast a wheel movement comes to its place, and how fast the band pulls back.
const HASTE: f32 = 20.0;
const BAND: f32 = 13.0;
/// The way for one line of a wheel, and the least and the most way for one step of it.
const LINE: f32 = 50.0;
const NOTCH: f32 = 90.0;
const LEAP: f32 = 900.0;

/// How many times farther a step of a wheel goes when the steps come fast. `gap` is the time since
/// the last one.
fn wheel_pace(old: f32, gap: f32) -> f32 {
    if gap > 0.15 {
        return 1.0;
    }
    old + ((0.07 / gap.max(0.001)).clamp(1.0, 4.0) - old) * 0.35
}

/// The way for a step of a wheel.
fn wheel_way(lines: f32, pace: f32) -> f32 {
    let way = ((lines.abs() * LINE).max(NOTCH) * pace).min(LEAP);
    if lines < 0.0 { way } else { -way }
}

impl Roll {
    /// Tells how much there is. A list that is too far down comes back.
    pub fn fit(&mut self, most: f32, view: f32) {
        (self.most, self.view) = (most.max(0.0), view);
        if let Some(g) = &mut self.goal {
            *g = g.clamp(0.0, self.most);
        }
    }

    fn over(&self) -> f32 {
        if self.at < 0.0 { self.at } else { (self.at - self.most).max(0.0) }
    }

    pub fn is_moving(&self) -> bool {
        self.goal.is_some() || (!self.held && (self.over() != 0.0 || self.v != 0.0))
    }

    /// Where it is, or where it goes.
    pub fn end(&self) -> f32 {
        self.goal.unwrap_or(self.at).clamp(0.0, self.most)
    }

    pub fn jump(&mut self, to: f32) {
        self.at = to.clamp(0.0, self.most);
        (self.v, self.goal) = (0.0, None);
    }

    pub fn go(&mut self, to: f32) {
        self.goal = Some(to.clamp(0.0, self.most));
    }

    /// A step of a wheel with notches. Many steps are one movement.
    pub fn notch(&mut self, lines: f32, now: f64) {
        if lines == 0.0 {
            return;
        }
        self.pace = wheel_pace(self.pace, (now - self.last) as f32);
        self.last = now;
        let mut from = self.goal.unwrap_or(self.at);
        if (from - self.at) * lines > 0.0 {
            // The wheel turns back.
            from = self.at;
            self.v = 0.0;
            self.pace = 1.0;
        }
        self.go(from + wheel_way(lines, self.pace));
    }

    /// The fingers come to the trackpad.
    pub fn hold(&mut self) {
        (self.held, self.coasts, self.goal, self.v) = (true, true, None, 0.0);
    }

    /// The fingers move it by `d`. Over an end it follows only a part of the way.
    pub fn drag(&mut self, d: f32) {
        self.goal = None;
        let over = self.over();
        let gives = if over * d > 0.0 { 1.0 / (1.0 + over.abs() / (self.view * 0.12 + 1.0)).powi(2) * 0.55 } else { 1.0 };
        self.at += d * gives;
    }

    pub fn let_go(&mut self) {
        self.held = false;
    }

    /// The movement that macOS adds after the fingers. At an end it becomes a small bounce.
    pub fn coast(&mut self, d: f32, dt: f32) {
        if !self.coasts || self.held {
            return;
        }
        self.at += d;
        if self.over() != 0.0 {
            self.coasts = false;
            self.v = (d / dt.max(0.004)).clamp(-2600.0, 2600.0);
        }
    }

    /// True while it moves.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.held {
            return false;
        }
        let (goal, k) = match self.goal {
            Some(g) => (g, HASTE),
            None if self.over() != 0.0 || self.v != 0.0 => (self.at.clamp(0.0, self.most), BAND),
            None => return false,
        };
        settle(&mut self.at, &mut self.v, goal, k, dt);
        if (self.at - goal).abs() < 0.3 && self.v.abs() < 12.0 {
            (self.at, self.v, self.goal) = (goal, 0.0, None);
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glide_keeps_its_speed_and_ends_at_its_goal() {
        let mut g = Glide::default();
        g.send(1.0, 0.5, 0.5);
        for _ in 0..20 {
            g.step(0.01);
        }
        let (at, v) = (g.at, g.v);
        g.send(0.0, 0.5, 0.5);
        g.step(0.0001);
        assert!((g.at - at).abs() < 0.001 && v > 0.0);
        for _ in 0..60 {
            g.step(0.01);
        }
        assert!(g.is_done() && g.at == 0.0 && g.v == 0.0);
    }

    #[test]
    fn a_new_goal_does_not_stop_a_spring() {
        let mut m = Motions::default();
        let mut last = 0.0;
        for i in 0..20 {
            m.begin(1.0 / 175.0, false);
            last = m.from("x", 0.0, 1.0, MOVE);
            assert!(i == 0 || last > 0.0);
        }
        m.begin(1.0 / 175.0, false);
        let next = m.from("x", 0.0, 2.0, MOVE);
        assert!(next > last && m.is_moving());
        for _ in 0..400 {
            m.begin(1.0 / 175.0, false);
            m.to("x", 2.0, MOVE);
        }
        assert!(!m.is_moving());
        // Nobody asks for it any more, so it starts new.
        m.begin(0.01, false);
        m.begin(0.01, false);
        assert_eq!(m.to("x", 5.0, MOVE), 5.0);
    }

    #[test]
    fn uneven_renders_give_even_steps() {
        let p = 1.0 / 175.0;
        let mut c = Clock::default();
        let mut t = 100.0;
        c.tick(t, p);
        let shake = [0.0011, -0.0009, 0.0004, 0.0016, -0.0013];
        let mut sum = 0.0;
        for i in 0..350 {
            t += p;
            let dt = c.tick(t + shake[i % 5], p);
            assert!((dt as f64 - p).abs() < 1e-6, "{dt}");
            sum += dt as f64;
        }
        assert!((sum - 2.0).abs() < 0.01);
        // A second picture in the same refresh does not move anything.
        assert_eq!(c.tick(t + 0.0018, p), 0.0);
        // A lost picture is two steps.
        assert!((c.tick(t + 2.0 * p, p) as f64 - 2.0 * p).abs() < 1e-6);
    }

    #[test]
    fn the_steps_of_a_wheel_are_one_movement() {
        let mut r = Roll::default();
        r.fit(5000.0, 600.0);
        r.notch(-3.0, 1.0);
        let mut last = 0.0;
        for i in 0..400 {
            if i == 10 {
                r.notch(-3.0, 1.2);
            }
            r.step(1.0 / 175.0);
            // It never goes back and never too far.
            assert!(r.at >= last && r.at <= 300.5);
            last = r.at;
        }
        assert!(!r.is_moving() && r.at == 300.0);
        // The wheel turns back at once.
        r.notch(-3.0, 9.0);
        r.step(0.02);
        r.notch(3.0, 9.1);
        assert!(r.end() < 300.0);
        assert_eq!(wheel_way(-3.0, 1.0), 150.0);
        assert_eq!(wheel_way(-0.1, 1.0), 90.0);
        assert_eq!(wheel_way(-40.0, 4.0), 900.0);
        assert!((0..12).fold(1.0, |p, _| wheel_pace(p, 0.02)) > 3.0);
    }

    #[test]
    fn a_list_gives_way_at_its_end_and_comes_back() {
        let mut r = Roll::default();
        r.fit(1000.0, 600.0);
        r.hold();
        for _ in 0..40 {
            r.drag(-20.0);
        }
        assert!(r.at < -20.0 && r.at > -260.0);
        r.let_go();
        for _ in 0..300 {
            r.step(1.0 / 175.0);
        }
        assert_eq!(r.at, 0.0);
        // What macOS adds stops at the end, with a small bounce.
        r.jump(980.0);
        r.hold();
        r.let_go();
        let mut most = 0.0f32;
        for _ in 0..300 {
            r.coast(16.0, 1.0 / 120.0);
            r.step(1.0 / 175.0);
            most = most.max(r.at);
        }
        assert!(most > 1002.0 && most < 1120.0 && r.at == 1000.0);
    }
}
