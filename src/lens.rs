//! The zoom of whole pages: how near the window is to them, and the part that it shows.

use crate::hands::Phase;
use crate::motion::settle;
use crate::reader::{Place, Reader, fit};

/// The least zoom that counts as nearer than the whole book.
pub const ZOOMED: f32 = 1.02;
/// The least zoom that is always possible, whatever the size of the pictures.
const LEAST: f32 = 3.0;
/// The most pixels of the screen for one of the picture. With more of them it is not sharp.
pub const SHARP: f32 = 2.2;
/// How much the fingers go over a limit, and how fast the springs come to rest.
const RUBBER: f32 = 0.35;
const PULL: f32 = 22.0;
/// The steps of the keys and of a wheel, and how far a line of a wheel moves the page.
const ZOOM_STEP: f32 = 1.4;
const PAN_LINE: f32 = 48.0;
/// The part of the window that a key goes on, and the zoom that goes back to the whole book by itself.
const PART: f32 = 0.85;
const NEARLY: f32 = 1.1;
/// The zoom at which fingers that pinch the whole book put it back on the shelf.
const AWAY: f32 = 0.86;
/// How far a fast hand goes on after it lets the page go, in seconds, and how near a double click is.
const GLIDE: f32 = 0.12;
const TAP: f64 = 0.35;
const TAP_FAR: f32 = 24.0;

/// What comes after the lens is back at the whole book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum After {
    #[default]
    None,
    Panels,
    Single,
    End(bool),
    Go(usize),
}

/// How near the window is to the book, and the place of the book that is in the middle. The present
/// values move to the goals by springs.
#[derive(Clone, Copy, Debug)]
pub struct Lens {
    /// How near the window is. 1 is the whole book.
    pub at: f32,
    pub goal: f32,
    v: f32,
    /// How far the frame moves after the scale about the middle of the window, in points.
    pub x: f32,
    pub y: f32,
    gx: f32,
    gy: f32,
    vx: f32,
    vy: f32,
    /// Whether the fingers hold the lens directly, and whether they began at the whole book.
    held: bool,
    whole: bool,
    /// An action that waits for the lens to be back at the whole book.
    after: After,
    /// Whether the fingers have put the book away.
    pub closes: bool,
}

impl Default for Lens {
    fn default() -> Lens {
        Lens { at: 1.0, goal: 1.0, v: 0.0, x: 0.0, y: 0.0, gx: 0.0, gy: 0.0, vx: 0.0, vy: 0.0, held: false, whole: false, after: After::None, closes: false }
    }
}

/// The least and most place of the lens on each side, and whether the book is larger than the window
/// there.
#[derive(Clone, Copy, Debug, Default)]
struct Bounds {
    lx: f32,
    hx: f32,
    ly: f32,
    hy: f32,
    wide: bool,
    tall: bool,
}

impl Bounds {
    fn keep(&self, x: f32, y: f32) -> (f32, f32) {
        (x.clamp(self.lx, self.hx), y.clamp(self.ly, self.hy))
    }
}

impl Lens {
    fn rests(&self) -> bool {
        self.v == 0.0 && self.vx == 0.0 && self.vy == 0.0 && !self.held
    }

    /// Whether the lens shows the whole book, with nothing left to move.
    pub fn is_whole(&self) -> bool {
        self.at == 1.0 && self.goal == 1.0 && self.x == 0.0 && self.y == 0.0 && self.gx == 0.0 && self.gy == 0.0 && self.rests()
    }

    /// Whether the lens is nearer than the whole book.
    pub fn zoomed(&self) -> bool {
        self.at > ZOOMED
    }

    /// Whether the lens has no more to move.
    pub fn is_still(&self) -> bool {
        self.at == self.goal && self.x == self.gx && self.y == self.gy && self.rests()
    }

    /// The place of `f` with the lens. A lens at the whole book changes nothing.
    pub fn place(&self, f: Place, cx: f32, cy: f32) -> Place {
        if self.at == 1.0 && self.x == 0.0 && self.y == 0.0 {
            return f;
        }
        Place { x: cx + (f.x - cx) * self.at + self.x, y: cy + (f.y - cy) * self.at + self.y, w: f.w * self.at, h: f.h * self.at }
    }

    /// Stops all movement of the lens at its goal.
    fn snap(&mut self) {
        (self.at, self.x, self.y) = (self.goal, self.gx, self.gy);
        (self.v, self.vx, self.vy, self.held) = (0.0, 0.0, 0.0, false);
    }

    /// The lens goes from where it is now.
    fn stay(&mut self) {
        (self.gx, self.gy, self.vx, self.vy) = (self.x, self.y, 0.0, 0.0);
    }
}

/// The places of one side where the book covers the window, or is in the middle of it when it is
/// smaller.
fn axis(c: f32, b0: f32, b1: f32, v0: f32, v1: f32, z: f32) -> (f32, f32, bool) {
    let a = c + (b0 - c) * z;
    let len = (b1 - b0) * z;
    if len <= v1 - v0 {
        let mid = (v0 + v1) * 0.5 - (a + len * 0.5);
        (mid, mid, false)
    } else {
        (v1 - (a + len), v0 - a, true)
    }
}

/// How much one side goes over its limit. A small part of the way stays there while the fingers move.
fn resist(cur: f32, next: f32, lo: f32, hi: f32) -> f32 {
    if next < lo {
        if cur < lo && next > cur {
            next
        } else if cur < lo {
            cur + (next - cur) * RUBBER
        } else {
            lo + (next - lo) * RUBBER
        }
    } else if next > hi {
        if cur > hi && next < cur {
            next
        } else if cur > hi {
            cur + (next - cur) * RUBBER
        } else {
            hi + (next - hi) * RUBBER
        }
    } else {
        next
    }
}

impl Reader {
    /// The left, top, right and bottom sides of a spread that is at `f`.
    fn box_of(&self, spread: usize, f: Place) -> [f32; 4] {
        let left = if self.left_of(spread).is_some() { f.x - f.w } else { f.x };
        let right = if self.right_of(spread).is_some() { f.x + f.w } else { f.x };
        [left, f.y, right, f.y + f.h]
    }

    fn bounds_of(&self, spread: usize, f: Place, z: f32) -> Bounds {
        if z <= 1.0 {
            return Bounds::default();
        }
        let [l, t, r, b] = self.box_of(spread, f);
        let (lx, hx, wide) = axis(self.w * 0.5, l, r, 0.0, self.w, z);
        let (ly, hy, tall) = axis(self.h * 0.5, t, b, self.top, self.h, z);
        Bounds { lx, hx, ly, hy, wide, tall }
    }

    fn bounds_at(&self, z: f32) -> Bounds {
        self.bounds_of(self.book.spread(), self.rest_place(), z)
    }

    /// The place of the lens for the zoom `z`, kept inside the limits.
    fn clamp_pan(&self, z: f32, x: f32, y: f32) -> (f32, f32) {
        if z <= 1.0 { (0.0, 0.0) } else { self.bounds_at(z).keep(x, y) }
    }

    /// The most zoom: some screen pixels for one picture pixel, but never less than 3.
    pub fn max_near(&self) -> f32 {
        let f = self.rest_place();
        let spread = self.book.spread();
        let form = if self.single { self.single_form(spread) } else { self.book.h };
        let faces = [self.left_of(spread), self.right_of(spread)].into_iter().flatten().map(|i| self.faces[i]);
        let near = faces.filter_map(|face| {
            let size = *self.sizes.get(face.page?)?;
            (size.w > 0).then(|| SHARP * size.w as f32 * fit(size, face.part, form, self.single)[2] / (f.w * self.scale))
        });
        near.reduce(f32::min).unwrap_or(LEAST).max(LEAST)
    }

    /// Whether the user can go farther away from the page, and nearer to it.
    pub fn zoom_room(&self) -> (bool, bool) {
        let near = self.lens.goal;
        (self.view.on || near > 1.0, !self.view.on && near < self.max_near())
    }

    /// Whether the lens cannot move now.
    fn no_zoom(&self) -> bool {
        self.view.on || self.view.away || self.fly.at < 1.0
    }

    fn send_lens(&mut self, goal: f32, x: f32, y: f32) {
        let l = &mut self.lens;
        (l.goal, l.gx, l.gy, l.held, l.after) = (goal, x, y, false, After::None);
        if self.still {
            l.snap();
        }
        self.tap = None;
        self.fresh = true;
    }

    /// Goes to `z` at the place `px`, `py` of the window, with a spring.
    fn go_near(&mut self, z: f32, px: f32, py: f32) {
        let to = z.clamp(1.0, self.max_near());
        let l = self.lens;
        let base = l.goal.max(1.0);
        let (cx, cy) = (self.w * 0.5, self.h * 0.5);
        let (rx, ry) = ((px - cx - l.gx) / base, (py - cy - l.gy) / base);
        let (gx, gy) = self.clamp_pan(to, px - cx - rx * to, py - cy - ry * to);
        self.send_lens(to, gx, gy);
    }

    /// Goes one step nearer to the page or farther away, about the middle of the window.
    pub(crate) fn zoom_step(&mut self, on: bool) {
        if self.no_zoom() {
            return;
        }
        let l = self.lens;
        let from = l.goal.max(1.0);
        let to = (if on { from * ZOOM_STEP } else { from / ZOOM_STEP }).clamp(1.0, self.max_near());
        if to == from {
            return;
        }
        // The point in the middle of the window stays there.
        let (gx, gy) = self.clamp_pan(to, l.gx * to / from, l.gy * to / from);
        self.send_lens(to, gx, gy);
    }

    /// Shows the whole page again.
    pub(crate) fn zoom_out(&mut self) {
        let l = &mut self.lens;
        (l.goal, l.gx, l.gy, l.held) = (1.0, 0.0, 0.0, false);
        if self.still || self.view.on || self.view.away {
            l.snap();
        }
        self.tap = None;
        self.fresh = true;
    }

    /// Goes to 2x at the pointer, or back to the whole book.
    pub(crate) fn zoom_toggle(&mut self, px: f32, py: f32) {
        if self.no_zoom() {
            return;
        }
        if self.lens.goal > 1.0 || self.lens.at > ZOOMED { self.zoom_out() } else { self.go_near(2.0, px, py) }
    }

    /// Zooms by `by` at the pointer, as a step of a wheel.
    pub(crate) fn zoom_by(&mut self, px: f32, py: f32, by: f32) {
        if self.no_zoom() {
            return;
        }
        let z = self.lens.goal * by.exp();
        if z <= 1.0 { self.zoom_out() } else { self.go_near(z, px, py) }
    }

    /// Takes the lens back to the whole book first, and does `what` after. True when the action waits.
    pub(crate) fn zoom_first(&mut self, what: After) -> bool {
        if self.lens.is_whole() {
            return false;
        }
        self.zoom_out();
        self.lens.after = what;
        if self.still {
            self.lens_arrive();
        }
        true
    }

    /// Goes back to the whole book when the lens is not there. True when it starts the way back.
    pub fn back_to_whole(&mut self) -> bool {
        if self.lens.is_whole() {
            return false;
        }
        self.lens.after = After::None;
        self.zoom_out();
        true
    }

    /// Does the action that waited for the whole book.
    fn lens_arrive(&mut self) {
        if !self.lens.is_whole() {
            return;
        }
        match std::mem::take(&mut self.lens.after) {
            After::None => return,
            After::Panels => self.flip_view(),
            After::Single => self.toggle_single(),
            After::End(last) => self.end_now(last),
            After::Go(page) => self.go_page(page),
        }
        self.fresh = true;
    }

    /// Moves the lens for `dt` seconds. True while it moves.
    pub(crate) fn step_lens(&mut self, dt: f32) -> bool {
        let l = &mut self.lens;
        if l.is_whole() {
            if l.after == After::None {
                return false;
            }
            self.lens_arrive();
            return true;
        }
        if l.held || l.is_still() {
            return false;
        }
        if l.goal <= 1.0 {
            (l.gx, l.gy) = (0.0, 0.0);
        }
        let far = ((l.at - l.goal).abs() * 400.0).max((l.x - l.gx).abs()).max((l.y - l.gy).abs());
        let fast = (l.v.abs() * 400.0).max(l.vx.abs()).max(l.vy.abs());
        if self.still || far + fast * 0.02 < 0.05 {
            l.snap();
            self.lens_arrive();
            return true;
        }
        settle(&mut l.at, &mut l.v, l.goal, PULL, dt);
        settle(&mut l.x, &mut l.vx, l.gx, PULL, dt);
        settle(&mut l.y, &mut l.vy, l.gy, PULL, dt);
        true
    }

    /// Fingers pinch on the trackpad: `by` is how much they spread.
    pub(crate) fn pinch(&mut self, x: f32, y: f32, by: f32, phase: Phase) {
        if self.no_zoom() {
            return;
        }
        let (cx, cy) = (self.w * 0.5, self.h * 0.5);
        let most = self.max_near();
        let mut l = self.lens;
        match phase {
            Phase::Start | Phase::Move => {
                if !l.held {
                    l.whole = l.at < 1.02;
                }
                l.held = true;
                l.after = After::None;
                l.v = 0.0;
                if by != 0.0 && l.at > 0.0 {
                    let z = resist(l.at, (l.at * (1.0 + by)).max(0.2), 1.0, most);
                    let (rx, ry) = ((x - cx - l.x) / l.at, (y - cy - l.y) / l.at);
                    (l.at, l.x, l.y) = (z, x - cx - rx * z, y - cy - ry * z);
                }
                l.goal = l.at;
                l.stay();
            }
            Phase::End | Phase::Stop => {
                l.held = false;
                l.closes = phase == Phase::End && l.whole && l.at < AWAY;
                l.goal = if l.at < NEARLY { 1.0 } else { l.at.min(most) };
                (l.gx, l.gy) = self.clamp_pan(l.goal, l.x, l.y);
                if self.still {
                    l.snap();
                }
            }
        }
        self.lens = l;
        self.fresh = true;
    }

    /// Goes on in the zoomed pages as an eye reads them: down, then to the top of the next side. False
    /// when the window is at the end of the pages.
    pub(crate) fn read_on(&mut self, on: bool) -> bool {
        let l = self.lens;
        let b = self.bounds_at(l.goal);
        let way = if on { -1.0 } else { 1.0 };
        let (mut gx, mut gy) = (l.gx, l.gy);
        if b.tall && (if on { gy > b.ly + 1.0 } else { gy < b.hy - 1.0 }) {
            gy += way * (self.h - self.top) * PART;
        } else if b.wide && (if on { gx > b.lx + 1.0 } else { gx < b.hx - 1.0 }) {
            gx += way * self.w * PART;
            if b.tall {
                gy = if on { b.hy } else { b.ly };
            }
        } else {
            return false;
        }
        let (x, y) = b.keep(gx, gy);
        self.send_lens(l.goal, x, y);
        true
    }

    /// Keeps a zoomed book inside a window with a new size.
    pub fn fit_lens(&mut self) {
        if self.lens.is_whole() || self.lens.held || self.lens.goal <= 1.0 {
            return;
        }
        self.lens.goal = self.lens.goal.min(self.max_near());
        (self.lens.gx, self.lens.gy) = self.clamp_pan(self.lens.goal, self.lens.gx, self.lens.gy);
        self.lens.snap();
    }

    /// Puts the view at the reading corner of the new spread: the upper left one for the next pages, the
    /// lower right one for the pages before.
    pub(crate) fn land_corner(&mut self, on: bool) {
        let z = self.lens.goal;
        let spread = self.book.spread();
        let f = self.place_at(spread);
        let [l, t, r, b] = self.box_of(spread, f);
        let (cx, cy) = (self.w * 0.5, self.h * 0.5);
        let far = |c: f32, v: f32| c + (v - c) * z;
        let (gx, gy) = if on { (-far(cx, l), self.top - far(cy, t)) } else { (self.w - far(cx, r), self.h - far(cy, b)) };
        let (gx, gy) = self.bounds_of(spread, f, z).keep(gx, gy);
        self.send_lens(z, gx, gy);
    }

    /// Whether the lens is near and stays there, so that a hand can move the page.
    fn can_pan(&self) -> bool {
        self.lens.zoomed() && self.lens.goal > 1.0
    }

    /// Two fingers on the trackpad move the page. `momentum` is the way that macOS adds after them.
    pub(crate) fn slide(&mut self, dx: f32, dy: f32, phase: Phase, momentum: bool) {
        if !self.can_pan() {
            return;
        }
        let b = self.bounds_at(self.lens.at);
        let ends = matches!(phase, Phase::End | Phase::Stop);
        let l = &mut self.lens;
        if momentum {
            if ends {
                l.stay();
            } else {
                // A side that is over its limit comes back with its spring.
                if (b.lx..=b.hx).contains(&l.x) {
                    l.x = (l.x + dx).clamp(b.lx, b.hx);
                    (l.gx, l.vx) = (l.x, 0.0);
                }
                if (b.ly..=b.hy).contains(&l.y) {
                    l.y = (l.y + dy).clamp(b.ly, b.hy);
                    (l.gy, l.vy) = (l.y, 0.0);
                }
            }
        } else {
            l.x = if b.wide { resist(l.x, l.x + dx, b.lx, b.hx) } else { l.x + dx * RUBBER };
            l.y = if b.tall { resist(l.y, l.y + dy, b.ly, b.hy) } else { l.y + dy * RUBBER };
            l.stay();
            if ends {
                (l.gx, l.gy) = b.keep(l.x, l.y);
                if self.still {
                    (l.x, l.y) = (l.gx, l.gy);
                }
            }
        }
        self.fresh = true;
    }

    /// A wheel without phases moves the page, with a smooth movement.
    pub(crate) fn wheel_pan(&mut self, dx: f32, dy: f32) {
        if self.can_pan() {
            let l = self.lens;
            let (x, y) = self.clamp_pan(l.goal, l.gx + dx * PAN_LINE, l.gy + dy * PAN_LINE);
            self.send_lens(l.goal, x, y);
        }
    }

    /// The mouse drags the page while it is zoomed. It stays inside its limits.
    pub(crate) fn zoom_drag(&mut self, dx: f32, dy: f32) {
        if self.can_pan() {
            (self.lens.x, self.lens.y) = self.clamp_pan(self.lens.at, self.lens.x + dx, self.lens.y + dy);
            self.lens.stay();
            self.lens.after = After::None;
        }
    }

    /// Lets the page go after a fast drag, with a short glide.
    pub(crate) fn zoom_release(&mut self, vx: f32, vy: f32) {
        if self.can_pan() {
            let l = self.lens;
            let (x, y) = self.clamp_pan(l.at, l.x + vx * GLIDE, l.y + vy * GLIDE);
            self.send_lens(l.goal, x, y);
            if !self.still {
                (self.lens.vx, self.lens.vy) = (vx, vy);
            }
        }
    }

    /// Whether a press is the second of a double click while the book is zoomed.
    pub(crate) fn is_tap_twice(&self, x: f32, y: f32, time: f64) -> bool {
        self.tap.is_some_and(|(t, tx, ty)| time - t <= TAP && (x - tx).hypot(y - ty) <= TAP_FAR)
    }
}
