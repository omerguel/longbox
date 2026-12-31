//! The view of one panel at a time. The book lies as it does without it: the window comes near to a
//! panel, hides the rest of the page, and goes from panel to panel. No page turns for this. The next
//! pages lie beside the present ones, and the window goes on to them.

use crate::lens::{SHARP, ZOOMED};
use crate::motion::{settle, smoothstep};
use crate::panels::Panel;
use crate::reader::{FOOT, Place, Reader, fit};
use crate::turn::TURN;

/// How the window sees the book. Lengths are widths of a page, from the spine and the top.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shot {
    /// The place in the middle of the window.
    x: f32,
    y: f32,
    /// How near it is, as a power of 2.
    near: f32,
    /// The part that shows, and how much the rest is hidden.
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    dim: f32,
}

impl Shot {
    fn all(&self) -> [f32; 8] {
        [self.x, self.y, self.near, self.left, self.top, self.right, self.bottom, self.dim]
    }

    /// The largest difference between two views.
    fn far(&self, b: &Shot) -> f32 {
        self.all().iter().zip(b.all()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
    }

    fn moved(self, k: f32, x: f32, y: f32) -> Shot {
        Shot {
            x: self.x * k + x,
            y: self.y * k + y,
            left: self.left * k + x,
            top: self.top * k + y,
            right: self.right * k + x,
            bottom: self.bottom * k + y,
            ..self
        }
    }
}

/// Pages beside the present ones that the window still sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beside {
    pub spread: usize,
    /// How far they are to the right of their usual place, in points without the view.
    pub shift: f32,
}

#[derive(Clone, Debug, Default)]
pub struct View {
    pub on: bool,
    /// The page and its panel. `LAST` is the last panel, also before the panels are there.
    pub page: usize,
    pub panel: usize,
    /// Whether the window is not at its usual place.
    pub away: bool,
    /// Where it is, and how fast that changes.
    at: Shot,
    v: Shot,
    pub beside: Vec<Beside>,
    /// The spread that shows also outside of the panel, while the window comes near to it. The others
    /// show only in the part for the panel.
    lit: usize,
    /// Whether the pages have a new order. Then the window is at the present panel at once.
    pub jumps: bool,
}

impl View {
    pub fn new(on: bool) -> View {
        View { on, ..View::default() }
    }
}

const LAST: usize = usize::MAX;
/// How fast the window goes to a panel, and how fast the rest of the page comes back.
const GLANCE: f32 = 11.0;
const LIGHT_UP: f32 = 20.0;
/// The part of a turn that is left when the window goes to the panel on the new page.
const LAND: f32 = 0.35;

impl Reader {
    /// The panels of the present page, when they are known.
    pub fn panels_here(&self) -> &[Panel] {
        self.panels.get(&self.view.page).map_or(&[], |all| all)
    }

    /// Which panel of its page the window shows.
    pub fn panel(&self) -> usize {
        self.view.panel.min(self.panels_here().len().saturating_sub(1))
    }

    /// The present panel, or the whole page before its panels are there.
    fn now(&self) -> Panel {
        self.panels_here().get(self.panel()).copied().unwrap_or_default()
    }

    /// Ends the view of the panels. False when there is none.
    pub fn leave_panels(&mut self) -> bool {
        if !self.view.on {
            return false;
        }
        self.hands(crate::hands::Hands::Panels);
        // While the book opens, the view cannot change.
        !self.view.on
    }

    /// Starts or ends the view of the panels. On the same pages, it starts again where it has ended.
    pub(crate) fn flip_view(&mut self) {
        self.view.on = !self.view.on;
        if self.view.on {
            self.find_place();
        }
    }

    /// The book can go to other pages by itself. Then the first panel there is the present one.
    fn find_place(&mut self) {
        let all = self.pages_of(self.book.spread());
        if let Some(&first) = all.first().filter(|_| !all.contains(&self.view.page)) {
            (self.view.page, self.view.panel) = (first, 0);
        }
    }

    /// Goes to the next or the previous panel, also on other pages.
    pub(crate) fn step_panel(&mut self, on: bool) {
        self.start = 0;
        self.find_place();
        let now = self.panel();
        if on && now + 1 < self.panels_here().len() {
            self.view.panel = now + 1;
            return;
        }
        if !on && now > 0 {
            self.view.panel = now - 1;
            return;
        }
        let was = self.book.spread();
        let all = self.pages_of(was);
        let at = all.iter().position(|&p| p == self.view.page).unwrap_or(0);
        if on && at + 1 < all.len() {
            self.view.page = all[at + 1];
        } else if !on && at > 0 {
            self.view.page = all[at - 1];
        } else {
            if on || was > 0 {
                self.pass_to(if on { was + 1 } else { was - 1 });
            }
            let new = self.pages_of(self.book.spread());
            if self.book.spread() == was || new.is_empty() {
                return;
            }
            self.view.page = if on { new[0] } else { new[new.len() - 1] };
        }
        self.view.panel = if on { 0 } else { LAST };
    }

    /// Goes to the first panel of the first or the last pages.
    pub(crate) fn end_panel(&mut self, last: bool) {
        self.pass_to(if last { self.book.spreads - 1 } else { 0 });
        if let Some(&p) = self.pages_of(self.book.spread()).first() {
            (self.view.page, self.view.panel) = (p, 0);
        }
    }

    /// Shows other pages without a turn. They lie at the side of the present ones, and the window is
    /// still where it was. `step_view` brings it to them.
    fn pass_to(&mut self, to: usize) {
        let now = self.book.spread();
        if to == now || to >= self.book.spreads {
            return;
        }
        let f = self.rest_place();
        if !self.view.away && self.near_shot(f).is_some() {
            self.begin_view(f);
        }
        if !self.view.away || !self.book.leaves.is_empty() {
            // The whole book shows while it opens, so its page turns.
            if to.abs_diff(now) == 1 { self.book.turn(to > now) } else { self.book.jump(to, TURN) }
            return;
        }
        self.book.show(to);
        let g = self.place_at(to);
        let (a, b) = self.sides(now, f);
        let (c, d) = self.sides(to, g);
        let known = self.view.beside.iter().find(|x| x.spread == to).map(|x| x.shift);
        let shift = known.unwrap_or(if to > now { b - c } else { a - d });
        let w = &mut self.view;
        w.beside.retain(|x| x.spread != to);
        w.beside.push(Beside { spread: now, shift: 0.0 });
        w.beside.iter_mut().for_each(|x| x.shift -= shift);
        // The same place for the new pages, which can have another size.
        let k = f.w / g.w;
        w.at = w.at.moved(k, (f.x - shift - g.x) / g.w, (f.y - g.y) / g.w);
        w.v = w.v.moved(k, 0.0, 0.0);
    }

    /// The left and the right side of the pages of a spread, when the book is at `f`.
    fn sides(&self, spread: usize, f: Place) -> (f32, f32) {
        (if self.left_of(spread).is_some() { f.x - f.w } else { f.x }, if self.right_of(spread).is_some() { f.x + f.w } else { f.x })
    }

    /// The usual view, of the whole book.
    fn wide_shot(&self, f: Place) -> Shot {
        let r = self.room();
        // A cover has only one side.
        let (a, b) = if self.book.leaves.is_empty() { self.sides(self.book.spread(), f) } else { (f.x - f.w, f.x + f.w) };
        Shot { x: (r.x + r.w * 0.5 - f.x) / f.w, y: (r.y + r.h * 0.5 - f.y) / f.w, left: (a - f.x) / f.w, right: (b - f.x) / f.w, bottom: f.h / f.w, ..Shot::default() }
    }

    /// The view of the present panel. None while the book flies or a page turns.
    fn near_shot(&self, f: Place) -> Option<Shot> {
        if !self.view.on || self.start > 0 || self.fly.at < 1.0 || self.fly.goal <= 0.0 {
            return None;
        }
        if self.book.leaves.iter().any(|l| (l.p.goal - l.p.at).abs() > LAND) {
            return None;
        }
        // On a wide cover, a panel can be on the side that does not show.
        self.shot_of(f, self.now()).or_else(|| self.shot_of(f, Panel::default()))
    }

    /// The view of a part of the present page.
    fn shot_of(&self, f: Place, p: Panel) -> Option<Shot> {
        let spread = self.book.spread();
        let (left, right) = (self.left_of(spread), self.right_of(spread));
        for (side, from) in [(left, -1.0), (right, 0.0)] {
            let Some(i) = side else { continue };
            let Some(size) = self.sizes.get(self.view.page).filter(|_| self.faces[i].page == Some(self.view.page)) else { continue };
            let form = if self.single { self.single_form(spread) } else { self.book.h };
            let [x, y, w, h] = fit(*size, self.faces[i].part, form, self.single);
            // A picture over two sides can have a side that does not show.
            let least = if left.is_some() { -1.0 } else { 0.0 };
            let most = if right.is_some() { 1.0 } else { 0.0 };
            let a = (from + (p.x - x) / w).clamp(least, most);
            let b = (from + (p.x + p.w - x) / w).clamp(least, most);
            let top = ((p.y - y) / h).clamp(0.0, 1.0) * form;
            let bottom = ((p.y + p.h - y) / h).clamp(0.0, 1.0) * form;
            if b - a < 0.02 || bottom - top < 0.02 {
                continue;
            }
            let room = self.room();
            let whole = room.w.min(room.h / form) / f.w;
            let most_near = (SHARP * size.w as f32 * w / (f.w * self.scale)).max(whole * 2.0);
            let k = (room.w / ((b - a) * f.w)).min(room.h / ((bottom - top) * f.w)).min(most_near);
            return Some(Shot { x: (a + b) * 0.5, y: (top + bottom) * 0.5, near: k.log2(), left: a, top, right: b, bottom, dim: 1.0 });
        }
        None
    }

    /// Starts at the usual view.
    fn begin_view(&mut self, f: Place) {
        self.view.away = true;
        self.view.at = self.wide_shot(f);
        self.view.v = Shot::default();
        self.view.beside.clear();
        self.view.lit = self.book.spread();
    }

    /// Whether the window still sees the pages `b` when the book is at `f`.
    fn sees(&self, b: &Beside, f: Place) -> bool {
        let w = &self.view;
        let (left, right) = self.sides(b.spread, self.place_at(b.spread));
        let inside = right + b.shift > f.x + w.at.left * f.w + 0.5 && left + b.shift < f.x + w.at.right * f.w - 0.5;
        inside || b.spread == w.lit && w.at.dim < 0.99
    }

    /// Moves the window for `dt` seconds. True while it moves.
    pub(crate) fn step_view(&mut self, dt: f32) -> bool {
        if self.view.on {
            self.find_place();
        } else if !self.view.away {
            return false;
        }
        let f = self.rest_place();
        let near = self.near_shot(f);
        let jumps = std::mem::take(&mut self.view.jumps);
        if !self.view.away {
            if near.is_none() {
                return false;
            }
            self.begin_view(f);
        }
        let to = near.unwrap_or_else(|| self.wide_shot(f));
        let spread = self.book.spread();
        let w = &mut self.view;
        let far = w.at.far(&to) + w.v.far(&Shot::default()) * 0.02;
        if self.still || jumps || far < 0.0004 {
            (w.at, w.v, w.lit) = (to, Shot::default(), spread);
            w.beside.clear();
            // The usual view needs no work.
            w.away = near.is_some();
            return far > 0.0;
        }
        let dark = if to.dim < w.at.dim { LIGHT_UP } else { GLANCE };
        settle(&mut w.at.x, &mut w.v.x, to.x, GLANCE, dt);
        settle(&mut w.at.y, &mut w.v.y, to.y, GLANCE, dt);
        settle(&mut w.at.near, &mut w.v.near, to.near, GLANCE, dt);
        settle(&mut w.at.left, &mut w.v.left, to.left, GLANCE, dt);
        settle(&mut w.at.top, &mut w.v.top, to.top, GLANCE, dt);
        settle(&mut w.at.right, &mut w.v.right, to.right, GLANCE, dt);
        settle(&mut w.at.bottom, &mut w.v.bottom, to.bottom, GLANCE, dt);
        settle(&mut w.at.dim, &mut w.v.dim, to.dim, dark, dt);
        if w.at.dim > 0.99 || to.dim <= w.at.dim {
            w.lit = spread;
        }
        let beside = std::mem::take(&mut self.view.beside).into_iter().filter(|b| self.sees(b, f)).collect();
        self.view.beside = beside;
        true
    }

    /// The window sees the place `g` here. The present pages are at `f`.
    pub(crate) fn seen_place(&self, f: Place, g: Place) -> Place {
        let w = &self.view;
        if !w.away {
            return g;
        }
        let k = w.at.near.exp2();
        let r = self.room();
        Place { x: r.x + r.w * 0.5 + (g.x - f.x - w.at.x * f.w) * k, y: r.y + r.h * 0.5 + (g.y - f.y - w.at.y * f.w) * k, w: g.w * k, h: g.h * k }
    }

    /// The part of the window that shows when the book is at `f`: its left, top, right and bottom side.
    /// Then how much the rest of a spread is hidden, and the strength of the shadow around that part.
    pub(crate) fn open_part(&self, f: Place) -> ([f32; 4], f32, f32) {
        if self.view.away {
            let a = &self.view.at;
            return ([f.x + a.left * f.w, f.y + a.top * f.w, f.x + a.right * f.w, f.y + a.bottom * f.w], self.hides(self.book.spread()), self.flat());
        }
        if !self.lens.is_whole() && self.lens.at > 1.0 {
            // The zoomed book stays below the toolbar, and above a strip that goes away.
            return ([0.0, self.top, self.w, self.h - self.foot.at * FOOT], smoothstep(1.0, ZOOMED, self.lens.at), 0.0);
        }
        ([0.0; 4], 0.0, 0.0)
    }

    /// How flat the pages lie. Only whole pages go down into the spine: from panel to panel, all sides
    /// of a page are the same.
    pub(crate) fn flat(&self) -> f32 {
        if self.view.away { self.view.at.dim.clamp(0.0, 1.0) } else { 0.0 }
    }

    /// How much a spread is hidden outside of the part for the panel.
    pub(crate) fn hides(&self, spread: usize) -> f32 {
        if spread == self.view.lit { self.flat() } else { 1.0 }
    }
}
