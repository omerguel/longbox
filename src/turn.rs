//! The movement of the pages of a book. A page has the width 1 here, and the spine is at x = 0.

use crate::motion::{Glide, settle, smoothstep};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
}

pub fn spot(x: f32, y: f32) -> Spot {
    Spot { x, y }
}

impl Spot {
    fn far(self, b: Spot) -> f32 {
        (self.x - b.x).hypot(self.y - b.y)
    }
}

/// How a page is rolled. The part of the page that is more than `c` along the direction `x`, `y`
/// goes around a cylinder with the radius `r`, and then back over the page. The page starts at the
/// spine and goes to the positive x, for the pages of both sides. With a negative `c` the page is
/// already in the roll at the spine, but it stays bound there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    pub x: f32,
    pub y: f32,
    pub c: f32,
    pub r: f32,
}

/// The radius of the roll in the middle of a turn.
const ROLL: f32 = 0.13;
/// How far the corner goes up in a turn without a hand.
const LIFT: f32 = 0.17;
/// The most that a roll stands at an angle, as its height for each width.
const TILT: f32 = 0.8;
/// How many times farther than the edge in the hand the corner goes when the page starts to move.
const LEAD: f32 = 4.0;
/// How far a page comes up when the button of the pointer is down on it, and how softly the hand
/// takes it from there. 1 is a full turn.
const PEEK: f32 = 0.04;
const SOFT: f32 = 0.03;
/// How fast the edge of a page comes to the hand. Then it stays there.
const CATCH: f32 = 17.0;
/// A page that the hand moves faster than this goes on by itself, in turns for each second.
const FLICK: f32 = 0.55;
/// The time for a full turn, in seconds.
pub const TURN: f32 = 0.68;
/// The most leaves that move at the same time.
pub const LEAVES: usize = 4;

/// How a hand has a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    /// The button is down and the pointer does not move. The page comes up a little.
    Press,
    /// The outer edge of the page comes to the pointer and stays there.
    Pull,
    /// The page moves with the fingers on the trackpad, from where it is.
    Swipe,
    /// The roll of the page moves with the pointer, which is somewhere on the book.
    Slide,
}

impl Grip {
    /// The way of the edge for a way of the hand. The edge goes two times as far as the roll.
    fn reach(self) -> f32 {
        if self == Grip::Slide { 2.0 } else { 1.0 }
    }
}

/// The hand on a leaf. For it, x goes from the spine to the side where the leaf started.
#[derive(Clone, Copy, Debug)]
struct Hold {
    grip: Grip,
    x: f32,
    y: f32,
    /// Where the hand was when it took the page.
    from: f32,
    /// How far the edge is from the hand, how fast that changes, and what it goes to.
    off: f32,
    v: f32,
    rest: f32,
    /// How much the hand has the page above the others, from 0 to 1, and how fast that changes.
    up: f32,
    vu: f32,
    /// How far the page must be so that it goes on when the hand lets it go.
    need: f32,
    /// The speed of the hand, in turns for each second.
    speed: f32,
}

impl Hold {
    /// Whether the held page is past the middle of its way. It counts where the edge will be, also
    /// when it is not there yet.
    fn is_past(&self, more: f32) -> bool {
        self.grip != Grip::Press && (1.0 - self.x - self.rest) * 0.5 + more > self.need
    }

    /// Whether the held page goes to the other side when the hand lets it go.
    fn goes(&self) -> bool {
        if self.grip == Grip::Press {
            return true;
        }
        if self.speed.abs() > FLICK {
            return self.speed > 0.0;
        }
        self.is_past(self.speed * 0.2)
    }
}

/// A leaf that moves. It is between the spreads `lo` and `hi`.
#[derive(Clone, Copy, Debug)]
pub struct Leaf {
    pub lo: usize,
    pub hi: usize,
    /// Whether it started on the right side.
    pub right: bool,
    /// Where it is: 0 at the side where it started, 1 at the other side.
    pub p: Glide,
    /// The height on its outer edge where something moves it.
    g: f32,
    /// Which corner goes first: 1 is the lower one, -1 the upper one.
    lean: f32,
    vl: f32,
    /// How much the hand turns the roll by its way up or down.
    pull: f32,
    vp: f32,
    hold: Option<Hold>,
}

impl Leaf {
    /// How much of the leaf is on the left: 0 is right, 1 is left.
    pub fn t(&self) -> f32 {
        if self.right { self.p.at } else { 1.0 - self.p.at }
    }

    /// Whether the leaf goes to the left side.
    fn goes_on(&self) -> bool {
        self.right == (self.p.goal > 0.5)
    }

    fn send(&mut self, goal: f32, time: f32) {
        self.hold = None;
        // A short way takes less time, but not much less: the page still has to roll.
        self.p.send(goal, time * (0.45 + 0.55 * (goal - self.p.at).abs()), 0.5);
    }

    /// The angle of the roll, as its height for each width. `h` is the height of the page.
    fn tilt(&self, h: f32) -> f32 {
        let p = self.p.at.clamp(0.001, 1.0);
        let want = self.lean * LIFT * h * (PI * p).sin() / (2.0 * p) + self.pull;
        // The page is bound: its roll does not go over a corner at the spine.
        let b = if want > 0.0 { h - self.g } else { self.g };
        let bound = (((b * b + 4.0 * p * (1.0 - p)).sqrt() - b) / (2.0 * p)).min(TILT);
        // At the start no part of the page is far from its place, so the roll starts without an angle.
        let start = 2.0 * p * LEAD / (b + 0.02);
        // It also ends without one, some time before the page lies down.
        let end = (1.0 - p) * LEAD;
        let most = 1.0 / (1.0 / (bound + 0.00001) + 1.0 / start + 1.0 / (end + 0.00001));
        if most < 0.0001 { 0.0 } else { most * (want / most).tanh() }
    }

    /// The roll of the page.
    pub fn fold(&self, h: f32) -> Fold {
        let g = spot(1.0, self.g);
        let m = spot(1.0 - 2.0 * self.p.at, self.g - self.tilt(h) * 2.0 * self.p.at);
        let d = g.far(m);
        if d < 0.0002 {
            return Fold { x: 1.0, y: 0.0, c: 8.0, r: 0.0001 };
        }
        let x = (g.x - m.x) / d;
        let y = (g.y - m.y) / d;
        // The roll is thin when the page leaves its side, and it goes away when the page lies down.
        let left = m.far(spot(-1.0, g.y));
        let r = (ROLL * (d / (PI * ROLL)).tanh() * (left / 0.12).tanh()).max(0.0001);
        let c = (g.x * x + g.y * y + m.x * x + m.y * y - PI * r) * 0.5;
        // The page is bound at the spine, and there it goes up at most. So the roll never lies over
        // the middle of the book when the page comes down.
        let least = (h * y).max(0.0) - PI * 0.5 * r;
        // It stands up there some time before it lies down, so its inner side shows early.
        let up = 1.0 - smoothstep(0.1, 0.5, left);
        Fold { x, y, c: (c + (least - c) * up).max(least), r }
    }

    /// Moves a held page with its hand.
    fn follow(&mut self, mut o: Hold, h: f32, dt: f32) {
        // The edge comes to the hand without a jump, and the movement of the hand counts at once.
        settle(&mut o.off, &mut o.v, o.rest, CATCH, dt);
        settle(&mut o.up, &mut o.vu, 1.0, CATCH, dt);
        let mut p = (1.0 - o.x - o.off) * 0.5;
        if matches!(o.grip, Grip::Press | Grip::Pull) {
            // A page in the hand never lies down completely, also when the hand is beside the book.
            let free = p.clamp(0.0, 1.0);
            p = free + (1.0 - lifted(1.0 - lifted(p)) - free) * o.up;
        }
        p = p.clamp(0.0, 1.0);
        if dt > 0.0 {
            self.p.v += ((p - self.p.at) / dt - self.p.v) * (1.0 - (-dt * 40.0).exp());
        }
        self.p.at = p;
        self.p.goal = if o.is_past(0.0) { 1.0 } else { 0.0 };
        if o.grip != Grip::Swipe {
            // A way up or down turns the roll, but only as far as paper lets it.
            settle(&mut self.pull, &mut self.vp, (o.from - o.y) / (2.0 * p + 0.35), 40.0, dt);
            // The edge is below the hand, so its place on the edge changes.
            let g = (o.y + self.tilt(h) * 2.0 * p).clamp(0.0, h);
            self.g += (g - self.g) * (1.0 - (-dt * 25.0).exp());
        }
        self.hold = Some(o);
    }
}

/// `p`, but not less than a page in the hand is above its place. It has no corner there.
fn lifted(p: f32) -> f32 {
    (p + PEEK + (p - PEEK).hypot(SOFT)) * 0.5
}

/// How a hand lets a page go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    /// The page falls to the side where the hand moves it. A pressed page turns.
    Free,
    /// The same, but the hand did not move at the end.
    Rested,
    /// The page returns.
    Back,
}

/// The pages of an open book.
#[derive(Clone, Debug)]
pub struct Book {
    /// How many spreads there are.
    pub spreads: usize,
    /// The spread on the left side of all leaves that move.
    pub at: usize,
    /// The leaves that move. The first one is nearest to the left side.
    pub leaves: Vec<Leaf>,
    /// The height of a page.
    pub h: f32,
    /// The turns that wait: positive ones go forward.
    more: i32,
    /// Whether only one page shows.
    pub one: bool,
    /// Whether pages change without a movement.
    pub still: bool,
}

impl Default for Book {
    fn default() -> Book {
        Book { spreads: 1, at: 0, leaves: Vec::new(), h: 1.5, more: 0, one: false, still: false }
    }
}

/// The height on the edge for a turn without a hand: near the lower corner.
const LOW: f32 = 0.86;

impl Book {
    /// The spread where the book will be.
    pub fn spread(&self) -> usize {
        self.leaves.iter().filter(|l| l.goes_on()).fold(self.at, |_, l| l.hi)
    }

    /// The spread on the right side of all leaves that move.
    pub fn end(&self) -> usize {
        self.leaves.last().map_or(self.at, |l| l.hi)
    }

    pub fn is_held(&self) -> bool {
        self.leaves.iter().any(|l| l.hold.is_some())
    }

    /// Puts a leaf to the next or the previous spread into the list. It still lies at its place. One
    /// page alone has no left side, so the page before it comes back on the way on which it went.
    fn add(&mut self, lo: usize, hi: usize, on: bool, g: f32, lean: f32) {
        let at = if self.one && !on { 1.0 } else { 0.0 };
        let l = Leaf { lo, hi, right: on || self.one, p: Glide::rest(at), g, lean, vl: 0.0, pull: 0.0, vp: 0.0, hold: None };
        if on {
            self.leaves.push(l);
        } else {
            self.at = lo;
            self.leaves.insert(0, l);
        }
    }

    /// Turns to the next or the previous spread. A page that goes the other way comes back first.
    pub fn turn(&mut self, on: bool) {
        if self.is_held() {
            return;
        }
        if self.still {
            let to = if on { (self.end() + 1).min(self.spreads - 1) } else { self.at.saturating_sub(1) };
            return self.show(to);
        }
        let n = self.leaves.len();
        for k in 0..n {
            let l = &mut self.leaves[if on { k } else { n - 1 - k }];
            if l.goes_on() != on {
                self.more = 0;
                return l.send(1.0 - l.p.goal, TURN);
            }
        }
        if n >= LEAVES {
            self.more = if on { 1 } else { -1 };
            return;
        }
        // Many fast turns take less time.
        let time = if n == 0 { TURN } else { TURN * 0.8 };
        if on && self.end() + 1 < self.spreads {
            self.start(self.end(), self.end() + 1, true, time);
        }
        if !on && self.at > 0 {
            self.start(self.at - 1, self.at, false, time);
        }
    }

    /// Turns from the present spread to `to` with one leaf, in `time` seconds.
    pub fn jump(&mut self, to: usize, time: f32) {
        let now = self.spread();
        let goal = to.min(self.spreads - 1);
        if goal == now && self.leaves.is_empty() {
            return;
        }
        self.show(now);
        if goal == now {
            return;
        }
        if self.still {
            self.show(goal);
        } else if goal > now {
            self.start(now, goal, true, time);
        } else {
            self.start(goal, now, false, time);
        }
    }

    /// Shows a spread at once.
    pub fn show(&mut self, at: usize) {
        self.leaves.clear();
        self.more = 0;
        self.at = at.min(self.spreads - 1);
    }

    fn start(&mut self, lo: usize, hi: usize, on: bool, time: f32) {
        self.add(lo, hi, on, self.h * LOW, 1.0);
        let i = if on { self.leaves.len() - 1 } else { 0 };
        let l = &mut self.leaves[i];
        l.send(1.0 - l.p.at, time);
    }

    /// Takes the right or the left page. `at` is the place of the hand on the open book: the left
    /// side has a negative x. A page that still moves to the hand is caught in the air. False when
    /// there is no page.
    pub fn take(&mut self, right: bool, at: Spot, grip: Grip) -> bool {
        if self.is_held() || self.still {
            return false;
        }
        let n = self.leaves.len();
        let mut i = (0..n).map(|k| if right { k } else { n - 1 - k }).find(|&j| self.leaves[j].goes_on() != right).unwrap_or(n);
        if i < n && grip == Grip::Press {
            return false;
        }
        if i == n {
            if n >= LEAVES || right && self.end() + 1 >= self.spreads || !right && self.at == 0 {
                return false;
            }
            let (lo, hi) = if right { (self.end(), self.end() + 1) } else { (self.at - 1, self.at) };
            let swipe = grip == Grip::Swipe;
            let g = if swipe { self.h * LOW } else { at.y.clamp(0.0, self.h) };
            // Near a corner that corner goes first.
            let lean = if swipe { 1.0 } else { ((g / self.h - 0.35) * 2.2).clamp(-1.0, 1.0) };
            self.add(lo, hi, right, g, lean);
            i = if right { n } else { 0 };
        }
        // One page alone has turned when it has left a third of its place, and it is back when it has
        // a third of it again. Two pages have the spine.
        let need = match (self.one, right) {
            (false, _) => 0.5,
            (true, true) => 0.34,
            (true, false) => 0.66,
        };
        let l = &mut self.leaves[i];
        let x = (if l.right { at.x } else { -at.x }) * grip.reach();
        let off = 1.0 - 2.0 * l.p.at - x;
        // A page that is caught in the air keeps its speed at first. Then it stops, without a way back.
        let v = -2.0 * l.p.v;
        let rest = match grip {
            Grip::Press => 1.0 - x,
            Grip::Pull => 0.0,
            Grip::Swipe | Grip::Slide => off + v / CATCH,
        };
        l.hold = Some(Hold { grip, x, y: at.y, from: at.y, off, v, rest, up: 0.0, vu: 0.0, need, speed: 0.0 });
        true
    }

    fn holds(&mut self) -> impl Iterator<Item = (bool, &mut Hold)> {
        self.leaves.iter_mut().filter_map(|l| l.hold.as_mut().map(|o| (l.right, o)))
    }

    /// The hand starts to pull the page that it presses.
    pub fn pull(&mut self) {
        for (_, o) in self.holds() {
            if o.grip == Grip::Press {
                (o.grip, o.rest) = (Grip::Pull, 0.0);
            }
        }
    }

    /// Moves the hand to `to`, a place of the open book. `slip` is the part of the way that came
    /// from the book, which has moved below the hand.
    pub fn drag(&mut self, to: Spot, slip: f32) {
        for (right, o) in self.holds() {
            o.x = (if right { to.x } else { -to.x }) * o.grip.reach();
            o.y = to.y;
            if matches!(o.grip, Grip::Press | Grip::Slide) {
                // The hand is not on the edge of this page, so the book does not move the page.
                let by = (if right { slip } else { -slip }) * o.grip.reach();
                o.off -= by;
                o.rest -= by;
            }
        }
    }

    /// Takes the speed of the hand: `way` pages to the right in `dt` seconds.
    pub fn feel(&mut self, way: f32, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        for (right, o) in self.holds() {
            let now = (if right { -way } else { way }) * o.grip.reach() * 0.5 / dt;
            o.speed += (now - o.speed) * (1.0 - (-dt * 45.0).exp());
        }
    }

    /// How far the held page is above the book, for the hand. It starts at 0 when the hand takes the
    /// page, so a page that is caught in the air does not jump.
    pub fn height(&self) -> f32 {
        self.leaves.iter().find_map(|l| l.hold.map(|o| 2.0 * l.fold(self.h).r * o.up)).unwrap_or(0.0)
    }

    /// Lets the held page go.
    pub fn drop(&mut self, how: Drop) {
        for l in &mut self.leaves {
            let Some(mut o) = l.hold else { continue };
            if how == Drop::Rested {
                o.speed = 0.0;
            }
            l.send(if how != Drop::Back && o.goes() { 1.0 } else { 0.0 }, TURN);
        }
    }

    /// Moves the pages for `dt` seconds. True while one of them is not at its place.
    pub fn step(&mut self, dt: f32) -> bool {
        for l in &mut self.leaves {
            if let Some(o) = l.hold {
                l.follow(o, self.h, dt);
            } else {
                l.p.step(dt);
                settle(&mut l.pull, &mut l.vp, 0.0, 11.0, dt);
                // In the air one corner goes first.
                let corner = if l.lean < 0.0 { -1.0 } else { 1.0 };
                settle(&mut l.lean, &mut l.vl, corner, 8.0, dt);
            }
        }
        // A page cannot go through the one that is nearer to the left side.
        for i in 1..self.leaves.len() {
            let most = self.leaves[i - 1].t();
            let l = &mut self.leaves[i];
            if l.t() > most {
                l.p.at = if l.right { most } else { 1.0 - most };
            }
        }
        // The pages that lie down leave the list.
        loop {
            if let Some(l) = self.leaves.first().filter(|l| l.hold.is_none() && l.goes_on() && l.p.is_done()) {
                self.at = l.hi;
                self.leaves.remove(0);
            } else if self.leaves.last().is_some_and(|l| l.hold.is_none() && !l.goes_on() && l.p.is_done()) {
                self.leaves.pop();
            } else {
                break;
            }
        }
        if self.more != 0 && self.leaves.len() < LEAVES {
            let on = self.more > 0;
            self.more = 0;
            self.turn(on);
        }
        !self.leaves.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(spreads: usize) -> Book {
        Book { spreads, ..Book::default() }
    }

    impl Book {
        /// Moves the book for `time` seconds.
        fn run(&mut self, time: f32) {
            for _ in 0..(time * 120.0) as usize {
                self.step(1.0 / 120.0);
            }
        }

        /// Where the outer edge of the page is, at the height where the hand has it.
        fn edge(&self) -> Spot {
            let (l, f) = (&self.leaves[0], self.leaves[0].fold(self.h));
            let far = f.x + l.g * f.y - f.c;
            let back = 2.0 * far - PI * f.r;
            spot(1.0 - f.x * back, l.g - f.y * back)
        }
    }

    #[test]
    fn a_turn_goes_on_and_a_turn_back_stops_it() {
        let mut b = book(5);
        b.turn(false);
        assert!(b.leaves.is_empty());
        b.turn(true);
        assert!(b.spread() == 1 && b.at == 0 && b.end() == 1);
        b.run(0.3);
        let t = b.leaves[0].t();
        assert!(t > 0.1 && t < 0.9);
        // The page comes back from where it is.
        b.turn(false);
        assert!(b.leaves.len() == 1 && b.leaves[0].t() == t && b.spread() == 0);
        b.run(1.0);
        assert!(b.leaves.is_empty() && b.at == 0);
    }

    #[test]
    fn fast_turns_move_more_pages_at_the_same_time() {
        let mut b = book(20);
        for _ in 0..3 {
            b.turn(true);
            b.run(0.1);
        }
        assert!(b.leaves.len() == 3 && b.spread() == 3);
        for i in 1..3 {
            assert!(b.leaves[i].t() < b.leaves[i - 1].t());
        }
        for _ in 0..9 {
            b.turn(true);
        }
        assert_eq!(b.leaves.len(), LEAVES);
        b.run(2.0);
        // One more turn has waited.
        assert!(b.leaves.is_empty() && b.at == 5);
        b.turn(false);
        b.turn(false);
        assert!(b.at == 3 && b.end() == 5);
        b.run(2.0);
        assert!(b.leaves.is_empty() && b.at == 3);
    }

    #[test]
    fn the_last_spread_has_no_page_after_it() {
        let mut b = book(2);
        b.turn(true);
        b.turn(true);
        b.run(2.0);
        assert!(b.at == 1 && b.leaves.is_empty());
        assert!(!b.take(true, spot(0.9, 1.0), Grip::Pull));
        b.jump(9, TURN);
        assert!(b.at == 1 && b.leaves.is_empty());
        b.jump(0, TURN);
        assert!(b.leaves.len() == 1 && b.at == 0 && b.spread() == 0);
        b.run(2.0);
        assert!(b.leaves.is_empty() && b.at == 0);
    }

    #[test]
    fn a_pressed_page_comes_up_a_little_and_then_turns() {
        let mut b = book(3);
        assert!(b.take(true, spot(0.5, 1.2), Grip::Press));
        // It does not jump: the first step is small.
        b.run(0.01);
        assert!(b.leaves[0].p.at < 0.002);
        b.run(1.0);
        let up = b.leaves[0].p.at;
        assert!(up > 0.03 && up < 0.05 && b.spread() == 0);
        b.drop(Drop::Free);
        assert_eq!(b.spread(), 1);
        b.run(1.0);
        assert!(b.leaves.is_empty() && b.at == 1);
    }

    #[test]
    fn the_edge_of_the_page_comes_to_the_hand_and_stays_there() {
        for right in [true, false] {
            let mut b = Book { at: 1, ..book(3) };
            let side = if right { 1.0 } else { -1.0 };
            // The hand takes the page in its middle, and the page does not fold there.
            assert!(b.take(right, spot(side * 0.5, 0.9), Grip::Press));
            b.pull();
            b.drag(spot(side * 0.48, 0.9), 0.0);
            b.run(0.02);
            assert!(b.leaves[0].p.at < 0.05);
            b.run(1.0);
            for x in [0.48, 0.1, -0.4] {
                b.drag(spot(side * x, 0.8), 0.0);
                b.run(0.5);
                let e = b.edge();
                assert!((e.x - x).abs() < 0.01 && (e.y - 0.8).abs() < 0.02);
            }
            b.drop(Drop::Back);
            b.run(1.0);
            assert!(b.leaves.is_empty() && b.at == 1);
        }
    }

    #[test]
    fn a_fast_hand_turns_the_page_and_a_hand_that_rests_does_not() {
        for (step, rested, want) in [(-0.05, false, 1), (-0.05, true, 0), (-0.004, false, 0)] {
            let mut b = book(3);
            assert!(b.take(true, spot(0.9, 1.2), Grip::Pull));
            for i in 1..7 {
                b.drag(spot(0.9 + i as f32 * step, 1.2), 0.0);
                b.feel(step, 0.01);
                b.step(0.01);
            }
            b.drop(if rested { Drop::Rested } else { Drop::Free });
            assert_eq!(b.spread(), want);
            b.run(1.0);
            assert!(b.at == want && b.leaves.is_empty());
        }
    }

    #[test]
    fn a_hand_catches_a_page_in_the_air() {
        let mut b = Book { at: 1, ..book(4) };
        b.turn(true);
        b.run(0.35);
        let at = b.leaves[0].p.at;
        // The page goes to the left, and the hand takes it there. It does not stop at once.
        assert!(b.take(false, spot(1.0 - 2.0 * at, 1.2), Grip::Pull));
        assert!(b.leaves.len() == 1 && b.leaves[0].p.at == at);
        b.run(0.02);
        let now = b.leaves[0].p.at;
        assert!(now > at + 0.01 && now < at + 0.03);
        b.drag(spot(0.8, 1.2), 0.0);
        b.run(0.4);
        b.drop(Drop::Rested);
        b.run(1.0);
        assert!(b.leaves.is_empty() && b.at == 1);
    }

    #[test]
    fn one_page_in_the_air_goes_with_the_hand() {
        // The page before comes back, and the hand pulls it away again.
        let mut b = Book { at: 5, one: true, ..book(9) };
        b.turn(false);
        b.run(0.25);
        assert!(b.take(true, spot(0.85, 1.0), Grip::Pull));
        b.drag(spot(0.1, 1.0), 0.0);
        b.run(0.6);
        b.drop(Drop::Rested);
        b.run(1.0);
        assert!(b.leaves.is_empty() && b.at == 5);
        // The page goes away, and the hand pulls it back.
        b.turn(true);
        b.run(0.13);
        assert!(b.take(false, spot(0.5, 1.0), Grip::Slide));
        b.run(0.6);
        let at = b.leaves[0].p.at;
        assert!(at < 0.3);
        // The roll goes as far as the hand.
        b.drag(spot(0.5 + at * 0.5, 1.0), 0.0);
        b.run(0.6);
        assert!((b.leaves[0].p.at - at * 0.5).abs() < 0.01);
        b.drop(Drop::Rested);
        b.run(1.0);
        assert!(b.leaves.is_empty() && b.at == 5);
    }

    #[test]
    fn one_page_alone_comes_back_on_the_way_on_which_it_went() {
        let mut b = Book { at: 5, one: true, ..book(9) };
        b.turn(false);
        assert!(b.leaves[0].t() == 1.0 && b.spread() == 4 && b.at == 4);
        b.run(0.3);
        let back = b.leaves[0].t();
        assert!(back > 0.1 && back < 0.9 && b.leaves[0].fold(1.5).x > 0.0);
        b.run(1.0);
        assert!(b.leaves.is_empty() && b.at == 4);
        // The hand brings it, or not when it moves only a little.
        for (way, want) in [(0.2, 4), (0.45, 3)] {
            assert!(b.take(false, spot(0.3, 1.0), Grip::Slide));
            assert!(b.leaves[0].t() == 1.0 && b.spread() == 4);
            b.drag(spot(0.3 + way, 1.0), 0.0);
            b.run(0.3);
            assert!((b.leaves[0].t() - (1.0 - way)).abs() < 0.01);
            b.drop(Drop::Rested);
            b.run(1.0);
            assert!(b.leaves.is_empty() && b.at == want);
        }
    }

    #[test]
    fn a_page_that_comes_out_does_not_push_the_one_in_the_air() {
        let mut b = Book { at: 5, one: true, ..book(9) };
        b.turn(false);
        b.run(0.13);
        let mut was = b.leaves[0].t();
        assert!(was > 0.7);
        assert!(b.take(false, spot(0.5, 1.0), Grip::Slide));
        for _ in 0..60 {
            b.step(1.0 / 120.0);
            let now = b.leaves[1].t();
            assert!(was - now < 0.04);
            was = now;
        }
    }

    #[test]
    fn the_page_never_leaves_the_spine() {
        let h = 1.54;
        for right in [true, false] {
            for y in [0.0, 0.4, 0.8, 1.54] {
                for lift in [-1.5, -0.4, 0.0, 0.3, 1.5] {
                    for i in 0..21 {
                        let mut b = Book { at: 1, h, ..book(3) };
                        let x = if right { 1.0 } else { -1.0 };
                        assert!(b.take(right, spot(x, y), Grip::Pull));
                        b.drag(spot(x * (1.0 - i as f32 * 0.1), y + lift), 0.0);
                        b.run(0.5);
                        let f = b.leaves[0].fold(h);
                        assert!((f.x.hypot(f.y) - 1.0).abs() < 0.001);
                        // The roll stands at an angle, but it does not lie down.
                        assert!(f.y.abs() < 0.64);
                        // At the spine the page goes up at most. Then its roll does not come over it.
                        assert!(f.c >= (h * f.y).max(0.0) - PI * 0.5 * f.r - 0.0001 && f.r > 0.0);
                    }
                }
            }
        }
    }

    impl Fold {
        /// How far a roll moves a point back that is `d` behind its start.
        fn bend(&self, d: f32) -> f32 {
            if d <= 0.0 {
                0.0
            } else if d < PI * self.r {
                d - self.r * (d / self.r).sin()
            } else {
                2.0 * d - PI * self.r
            }
        }

        /// Where a point of the page is, as the graphics card draws it.
        fn place(&self, m: Spot) -> Spot {
            let by = self.bend(m.y * self.y - self.c) - self.bend(m.x * self.x + m.y * self.y - self.c);
            spot(m.x + self.x * by, m.y + self.y * by)
        }
    }

    /// Watches points of a page and keeps the largest sudden change of their speed, in pages for each
    /// step. A page that jumps has a large one.
    #[derive(Default)]
    struct Watch {
        old: Vec<Spot>,
        before: Vec<Spot>,
        worst: f32,
    }

    impl Watch {
        fn look(&mut self, b: &Book) {
            let mut now = Vec::new();
            for i in 0..5 {
                for k in 0..5 {
                    let m = spot(i as f32 * 0.25, b.h * k as f32 * 0.25);
                    // A page that lies still has no leaf.
                    now.push(match b.leaves.first() {
                        Some(l) => l.fold(b.h).place(m),
                        None if b.at > 0 => spot(-m.x, m.y),
                        None => m,
                    });
                }
            }
            for ((a, o), n) in self.before.iter().zip(&self.old).zip(&now) {
                self.worst = self.worst.max((n.x - 2.0 * o.x + a.x).hypot(n.y - 2.0 * o.y + a.y));
            }
            self.before = std::mem::replace(&mut self.old, now);
        }
    }

    /// Plays a hand: it is at the points of `way` at their times, and it lets go at the last one.
    fn play(from: Spot, way: &[(f32, f32, f32)], then: f32) -> f32 {
        let mut b = book(3);
        let mut w = Watch::default();
        let dt = 1.0 / 120.0;
        (0..3).for_each(|_| w.look(&b));
        assert!(b.take(true, from, Grip::Press));
        let (mut t, mut at, mut pulls) = (0.0, from, false);
        for &(time, x, y) in way {
            let n = ((time - t) / dt).round().max(1.0);
            let start = at;
            for i in 1..=n as usize {
                // A hand starts and stops softly.
                let k = smoothstep(0.0, 1.0, i as f32 / n);
                let next = spot(start.x + (x - start.x) * k, start.y + (y - start.y) * k);
                if !pulls && next.far(from) > 0.015 {
                    pulls = true;
                    b.pull();
                }
                b.drag(next, 0.0);
                b.feel(next.x - at.x, dt);
                at = next;
                b.step(dt);
                w.look(&b);
            }
            t = time;
        }
        b.drop(Drop::Free);
        for _ in 0..(then / dt) as usize {
            b.step(dt);
            w.look(&b);
        }
        assert!(b.leaves.is_empty());
        w.worst
    }

    #[test]
    fn no_part_of_the_paper_jumps() {
        let mut worst = 0.0f32;
        for y in [0.05, 0.4, 0.8, 1.2, 1.4, 1.48] {
            for x in [0.3, 0.7, 0.95, 1.0, 1.1] {
                let ways: [&[(f32, f32, f32)]; 5] = [
                    // A click, and a long press.
                    &[(0.08, x, y)],
                    &[(0.6, x, y)],
                    // Small movements near the place of the press, also over the edge of the page.
                    &[(0.2, x, y), (0.5, x - 0.06, y - 0.05), (0.8, x + 0.12, y + 0.04), (1.1, x - 0.02, y - 0.1), (1.4, x + 0.05, y)],
                    // To the other side, up and down on the way, and back.
                    &[(0.7, -0.6, y), (1.2, -0.6, y - 0.4), (1.8, 0.2, y + 0.3), (2.4, 0.8, y)],
                    &[(0.8, -1.05, y - 0.1), (1.2, -1.2, y)],
                ];
                for way in ways {
                    worst = worst.max(play(spot(x, y), way, 1.5));
                }
            }
        }
        assert!(worst < 0.02, "{worst}");
    }
}
