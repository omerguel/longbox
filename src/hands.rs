//! What the hand does with an open book: clicks, held pages, swipes and wheels.

use crate::lens::After;
use crate::motion::lerp;
use crate::press::EYE;
use crate::reader::{Place, Reader, Stand};
use crate::turn::{Drop, Grip, Spot, TURN, spot};

/// The way of the pointer that is more than a click, and the one of the fingers that tells where they
/// go.
const SLOP: f32 = 7.0;
const START: f32 = 4.0;
/// The longest way of a click when no page can go with it.
const SLIP: f32 = 20.0;
/// The shortest time between two turns with a wheel, in seconds.
const STEP: f64 = 0.14;
/// The way that turns a page when pages have no movement.
const FAR: f32 = 40.0;
/// The time without a movement after which the hand rests, in seconds.
const REST: f64 = 0.07;
/// The time that the book lies still on its last spread before a turn goes to the next comic.
const STILL_END: f64 = 0.6;

/// The pointer while its button is down.
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    /// Where it is, and where it was at the start.
    x: f32,
    y: f32,
    x0: f32,
    y0: f32,
    /// The time of the last movement.
    last: f64,
    /// Whether it holds a page.
    holds: bool,
    /// Whether it is more than a click.
    moved: bool,
    /// Whether it moves a zoomed page.
    pub(crate) pans: bool,
    /// How fast it moves, in points for each second.
    vx: f32,
    vy: f32,
    /// The place of the book for it in the last step.
    under: Option<Place>,
}

/// A movement of two fingers on the trackpad.
#[derive(Clone, Copy, Debug)]
pub struct Swipe {
    /// The way to the side and the one up or down.
    sum: f32,
    up: f32,
    last: f64,
    /// The side of its page: 1 is the right one.
    side: f32,
    /// Whether it holds a page.
    holds: bool,
    /// Whether it wanted the next page, but the book has no more.
    end: bool,
    /// Whether it does nothing more: it goes up or down, or there is no page.
    over: bool,
}

/// The part of a movement of the fingers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Start,
    Move,
    End,
    Stop,
}

/// What the user does in the reader.
#[derive(Clone, Copy, Debug)]
pub enum Hands {
    Down { x: f32, y: f32, time: f64 },
    Move { x: f32, y: f32, time: f64 },
    Up { time: f64 },
    Stop,
    /// The fingers on the trackpad. macOS tells when they leave it. `momentum` is the way after them.
    Swipe { dx: f32, dy: f32, phase: Phase, time: f64, momentum: bool },
    /// A step of a wheel, to the sides and up or down.
    Wheel { dx: f32, dy: f32, time: f64 },
    /// Fingers pinch: how much they spread, and where the pointer is.
    Pinch { x: f32, y: f32, by: f32, phase: Phase },
    /// A zoom at the pointer, or a toggle of 2x and the whole book when `by` is 0.
    ZoomAt { x: f32, y: f32, by: f32 },
    /// To the next or the previous pages.
    Turn { on: bool, time: f64 },
    /// To the last or the first page.
    End { last: bool, time: f64 },
    /// One page or two.
    Single,
    /// One panel at a time, or whole pages.
    Panels,
    /// To a page.
    Go { page: usize, time: f64 },
    /// Nearer to the page or farther away, by one step.
    Near(bool),
    /// The whole page again.
    Whole,
}

impl Reader {
    /// A book from right to left is the mirror of the model: the hand is mirrored before the model
    /// gets it.
    pub fn hands(&mut self, h: Hands) {
        let w = self.w;
        self.model(if !self.backwards {
            h
        } else {
            match h {
                Hands::Down { x, y, time } => Hands::Down { x: w - x, y, time },
                Hands::Move { x, y, time } => Hands::Move { x: w - x, y, time },
                Hands::Swipe { dx, dy, phase, time, momentum } => Hands::Swipe { dx: -dx, dy, phase, time, momentum },
                Hands::Wheel { dx, dy, time } => Hands::Wheel { dx: -dx, dy, time },
                Hands::Pinch { x, y, by, phase } => Hands::Pinch { x: w - x, y, by, phase },
                Hands::ZoomAt { x, y, by } => Hands::ZoomAt { x: w - x, y, by },
                h => h,
            }
        });
    }

    fn model(&mut self, h: Hands) {
        if self.show != Stand::On || self.fly.goal <= 0.0 {
            return;
        }
        // The second click of a double click on a cover is not for the book.
        if matches!(h, Hands::Down { .. }) && self.is_new() {
            return;
        }
        if self.fly.at < 1.0 && self.has_start() && !matches!(h, Hands::Move { .. } | Hands::Go { .. }) {
            return;
        }
        match h {
            Hands::Down { x, y, time } => {
                // The end of the last press can be lost.
                self.let_go();
                self.press(Hand { x, y, x0: x, y0: y, last: time, holds: false, moved: false, pans: false, vx: 0.0, vy: 0.0, under: None });
            }
            Hands::Move { x, y, time } => self.hand_moves(x, y, time),
            Hands::Up { time } => {
                let Some(hand) = self.hand.take() else { return };
                let (way, up) = (hand.x - hand.x0, hand.y - hand.y0);
                if hand.pans {
                    if hand.moved {
                        self.zoom_release(hand.vx, hand.vy);
                    }
                } else if hand.holds {
                    self.book.drop(if time - hand.last > REST { Drop::Rested } else { Drop::Free });
                } else if !hand.moved {
                    if way.hypot(up) < SLIP {
                        let on = self.is_next(hand.x);
                        self.go_on(on, time);
                    }
                } else if way.abs() > FAR && way.abs() > up.abs() {
                    self.go_on(way < 0.0, time);
                }
            }
            Hands::Stop => self.stop_hand(),
            Hands::Swipe { dx, dy, phase, time, momentum } => self.swipe(dx, dy, phase, time, momentum),
            Hands::Wheel { dx, dy, time } => {
                if self.lens.zoomed() && !self.view.on {
                    self.wheel_pan(dx, dy);
                } else {
                    self.wheel_turn(if dy != 0.0 { dy } else { dx }, time);
                }
            }
            Hands::Pinch { x, y, by, phase } => {
                if phase == Phase::Start {
                    self.free_page();
                }
                self.pinch(x, y, by, phase);
            }
            Hands::ZoomAt { x, y, by } => {
                self.free_page();
                if by == 0.0 { self.zoom_toggle(x, y) } else { self.zoom_by(x, y, by) }
            }
            Hands::Turn { on, time } => self.go_on(on, time),
            Hands::End { last, time } => {
                self.start = 0;
                self.turn = time;
                if !self.zoom_first(After::End(last)) {
                    self.end_now(last);
                }
            }
            Hands::Single => {
                if !self.zoom_first(After::Single) {
                    self.toggle_single();
                }
            }
            Hands::Panels => {
                self.let_go();
                if !self.zoom_first(After::Panels) {
                    self.flip_view();
                }
            }
            Hands::Go { page, time } => {
                self.let_go();
                self.start = 0;
                self.turn = time;
                if !self.zoom_first(After::Go(page)) {
                    self.go_page(page);
                }
            }
            Hands::Near(on) => {
                self.free_page();
                self.zoom_step(on);
            }
            Hands::Whole => self.zoom_out(),
        }
        self.fresh = true;
    }

    /// Lets go of all that a hand or the fingers hold.
    pub fn let_go(&mut self) {
        self.let_swipe_go();
        self.stop_hand();
    }

    fn stop_hand(&mut self) {
        if self.hand.take().is_some_and(|h| h.holds) {
            self.book.drop(Drop::Back);
        }
    }

    /// One page or two.
    pub(crate) fn toggle_single(&mut self) {
        let page = self.page();
        self.single = !self.single;
        self.bind(page);
    }

    /// To the last or the first page.
    pub(crate) fn end_now(&mut self, last: bool) {
        self.start = 0;
        if self.view.on {
            self.end_panel(last);
        } else {
            self.book.jump(if last { self.book.spreads - 1 } else { 0 }, TURN);
        }
    }

    /// Starts to go to `page`. The pages wait in `start` until they are there.
    pub(crate) fn go_page(&mut self, page: usize) {
        if self.count == 0 {
            return;
        }
        let at = page.min(self.count - 1);
        let to = self.spread_of(at);
        self.start = 0;
        if to == self.book.spread() || at == 0 {
            if self.view.on {
                (self.view.page, self.view.panel) = (at, 0);
            }
            if to != self.book.spread() {
                self.book.jump(0, TURN);
            }
            return;
        }
        // A book that lies still changes the page at once, when its pages are there.
        if self.book.still && self.known && self.has_spread(to) {
            (self.view.page, self.view.panel) = (at, 0);
            self.book.jump(to, TURN);
        } else {
            self.start = at;
        }
    }

    /// Turns one page with a wheel, without two steps too near to each other.
    fn wheel_turn(&mut self, way: f32, time: f64) {
        if self.hand.is_some() || way == 0.0 || time - self.wheel < STEP {
            return;
        }
        self.wheel = time;
        self.go_on(way < 0.0, time);
    }

    /// Turns one page without a hand on it, or goes to the next or the previous panel. One more turn
    /// on the last spread, after a rest, goes to the next comic.
    fn go_on(&mut self, on: bool, time: f64) {
        self.start = 0;
        let since = time - self.turn;
        self.turn = time;
        let at_end = |s: &Reader| s.book.leaves.is_empty() && s.at_end();
        if self.view.on {
            if !on {
                return self.step_panel(false);
            }
            let was = (self.view.page, self.panel(), self.book.spread());
            self.step_panel(true);
            if (self.view.page, self.panel(), self.book.spread()) == was && at_end(self) && since >= STILL_END {
                self.wants_next = true;
            }
            return;
        }
        if self.lens.zoomed() && self.book.leaves.is_empty() && self.read_on(on) {
            return;
        }
        if on && at_end(self) {
            self.wants_next = since >= STILL_END;
            return;
        }
        let was = self.book.spread();
        self.book.turn(on);
        if self.lens.zoomed() && self.book.spread() != was {
            self.land_corner(on);
        }
    }

    /// Whether a place in the window is for the next page: the right half is, and the left one is for
    /// the page before.
    fn is_next(&self, x: f32) -> bool {
        if self.view.on {
            return x >= self.w * 0.3;
        }
        let f = self.book_place();
        x >= if self.single { f.x + f.w * 0.3 } else { f.x }
    }

    /// The page comes up a little while the button is down, so it is clear which one moves. With one
    /// page, only the movement tells that.
    fn press(&mut self, mut hand: Hand) {
        if self.lens.zoomed() && !self.view.on {
            if self.is_tap_twice(hand.x, hand.y, hand.last) {
                self.zoom_out();
                self.start = 0;
                return;
            }
            self.tap = Some((hand.last, hand.x, hand.y));
            hand.pans = true;
            self.hand = Some(hand);
            return;
        }
        if !self.single && !self.view.on {
            let f = self.book_place();
            hand.holds = self.book.take(self.is_next(hand.x), self.on_book(f, hand.x, hand.y), Grip::Press);
            hand.under = Some(f);
            if hand.holds {
                self.start = 0;
            }
        }
        self.hand = Some(hand);
    }

    /// A place in the window as a place on the open book, which is at `f`. A held page is above the
    /// book and shows larger, so this makes it smaller again.
    fn on_book(&self, f: Place, x: f32, y: f32) -> Spot {
        let k = 1.0 - self.book.height() * f.w / (f.h * EYE);
        let (cx, cy) = (self.w * 0.5, self.h * 0.5);
        spot((cx + (x - cx) * k - f.x) / f.w, (cy + (y - cy) * k - f.y) / f.w)
    }

    fn hand_moves(&mut self, x: f32, y: f32, time: f64) {
        let Some(mut hand) = self.hand else { return };
        let (way, lift) = (x - hand.x, y - hand.y);
        (hand.x, hand.y) = (x, y);
        let dt = (time - hand.last).max(0.0) as f32;
        hand.last = time;
        if hand.pans {
            if !hand.moved && (x - hand.x0).hypot(y - hand.y0) > SLOP {
                hand.moved = true;
                self.tap = None;
            }
            self.zoom_drag(way, lift);
            if dt > 0.0 {
                let k = 1.0 - (-dt * 30.0).exp();
                hand.vx += (way / dt - hand.vx) * k;
                hand.vy += (lift / dt - hand.vy) * k;
            }
            self.hand = Some(hand);
            return;
        }
        let (side, up) = ((x - hand.x0).abs(), (y - hand.y0).abs());
        // With one page the direction tells which page the hand takes, so the hand must go to a side.
        if !hand.moved && (if self.single { side > SLOP && side > up } else { side.hypot(up) > SLOP }) {
            hand.moved = true;
            if hand.holds {
                self.book.pull();
            } else if !self.view.on {
                let next = if self.single { x < hand.x0 } else { self.is_next(hand.x0) };
                let at = self.on_book(self.book_place(), hand.x0, hand.y0);
                hand.holds = self.book.take(next, at, if self.single && !next { Grip::Slide } else { Grip::Pull });
                if hand.holds {
                    self.start = 0;
                }
            }
        }
        if hand.holds {
            self.book.feel(way / self.book_place().w, dt);
        }
        self.hand = Some(hand);
    }

    /// Brings the held page to the pointer. The book can move below it, so this is for each step.
    pub(crate) fn follow_hand(&mut self, dt: f32) {
        let Some(mut h) = self.hand.filter(|h| h.holds) else { return };
        let mut f = self.book_place();
        let was = h.under.unwrap_or(f);
        if self.single {
            // One page alone changes its size with its own movement. The hand takes that slowly, else
            // the two move each other to and fro.
            let k = 1.0 - (-dt * 25.0).exp();
            f = Place { x: lerp(was.x, f.x, k), y: lerp(was.y, f.y, k), w: lerp(was.w, f.w, k), h: lerp(was.h, f.h, k) };
        }
        h.under = Some(f);
        self.hand = Some(h);
        let to = self.on_book(f, h.x, h.y);
        let slip = to.x - self.on_book(was, h.x, h.y).x;
        self.book.drag(to, slip);
    }

    /// Lets a held page go back. The fingers want to zoom.
    fn free_page(&mut self) {
        if !self.view.on {
            self.let_go();
        }
    }

    /// Ends a movement of the fingers that has no end of its own.
    fn let_swipe_go(&mut self) {
        if self.swipe.take().is_some_and(|w| w.holds) {
            self.book.drop(Drop::Free);
        }
    }

    fn swipe(&mut self, by: f32, dy: f32, phase: Phase, time: f64, momentum: bool) {
        if self.hand.is_some() {
            return;
        }
        if self.lens.zoomed() && !self.view.on {
            self.slide(by, dy, phase, momentum);
            self.tap = None;
            return;
        }
        if momentum {
            return;
        }
        let mut dx = by;
        if phase == Phase::Start {
            self.let_swipe_go();
            self.swipe = Some(Swipe { sum: 0.0, up: 0.0, last: time, side: 1.0, holds: false, end: false, over: false });
        }
        let Some(mut w) = self.swipe else { return };
        let gap = time - w.last;
        let dt = gap.clamp(0.0, 0.1) as f32;
        w.sum += dx;
        w.up += dy;
        w.last = time;
        if matches!(phase, Phase::End | Phase::Stop) {
            self.swipe = None;
            if w.holds {
                self.book.drop(if phase == Phase::Stop {
                    Drop::Back
                } else if gap > REST {
                    Drop::Rested
                } else {
                    Drop::Free
                });
            } else if phase == Phase::End && !self.view.on && w.sum.abs() > FAR && w.sum.abs() > w.up.abs() && (self.book.still || w.end) {
                // A book that lies still, or the end of the book: there is no page to take.
                self.go_on(w.sum < 0.0, time);
            }
            return;
        }
        let far = w.sum.abs().max(w.up.abs());
        // The hand does not move a panel. One movement goes one panel on.
        if self.view.on && !w.holds && !w.over && far > FAR {
            w.over = true;
            self.swipe = Some(w);
            if w.sum.abs() > w.up.abs() {
                self.go_on(w.sum < 0.0, time);
            }
            return;
        }
        if !w.holds && !w.over && !self.view.on && !self.book.still && far > START {
            // The first part of the movement tells what the user wants.
            if w.sum.abs() > w.up.abs() {
                self.start = 0;
                w.side = if w.sum < 0.0 { 1.0 } else { -1.0 };
                w.holds = self.book.take(w.sum < 0.0, spot(w.side, 0.0), Grip::Swipe);
                // At the end of the book the hand keeps the whole movement for the next comic.
                if w.holds {
                    (w.sum, dx) = (0.0, 0.0);
                } else if w.sum < 0.0 {
                    w.end = true;
                }
            }
            w.over = !w.holds;
        }
        if w.holds {
            let one = 1.5 / self.book_place().w;
            self.book.drag(spot(w.side + w.sum * one, 0.0), 0.0);
            self.book.feel(dx * one, dt);
        }
        self.swipe = Some(w);
    }
}
