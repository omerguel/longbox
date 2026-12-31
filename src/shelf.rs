//! The library: covers that stand on walnut shelves. This knows where each one is and how it moves.

use crate::covers::Cover;
use crate::motion::{Roll, Spring, lerp, smoothstep};
use crate::press::{self, Card, Tag};
use crate::reader::Place;
use crate::store::{HIGH, LOW_MOST};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The free space at the sides of the window. The other lengths are for covers with the usual height: the
/// space between two of them and above them, the upper side of a board that shows, its front, and how far
/// a cover stands behind its edge.
const SIDE: f32 = 44.0;
const GAP: f32 = 40.0;
const AIR: f32 = 32.0;
const BOARD: f32 = 13.0;
const FRONT: f32 = 14.0;
const STAND: f32 = 4.0;
/// How many shelves a window shows, when the user has not chosen a size, and the covers for that.
const ROWS: f32 = 3.0;
const FITS: (f32, f32) = (190.0, 400.0);
/// With only a few things on the shelf, they can be larger.
const FEW: f32 = 520.0;
/// How many covers show behind the front of a pile. Each one leans a little more to the side, in radians,
/// and still more when the pointer is there. How far each one comes out at its foot.
const BEHIND: usize = 4;
const LEANS: (f32, f32) = (0.030, 0.058);
const FOOT: f32 = 3.0;
/// The width of a usual comic for the height 1.
const PAPERBACK: f32 = 0.652;
/// How fast covers go to a new place, come and go, answer the pointer and answer a press.
const GO: f32 = 13.0;
const COME: f32 = 12.0;
const LEAVE: f32 = 26.0;
const HOVER: f32 = 17.0;
const PUSH: f32 = 55.0;
/// The time between two covers that come at the same time, and the most of them that wait.
const AFTER: f32 = 0.028;
const WAITS: usize = 14;

/// What the shelf must know about a comic.
#[derive(Clone, Copy, Debug, Default)]
pub struct About {
    pub new: bool,
    /// Whether somebody is in the middle of it.
    pub started: bool,
    /// Whether its pages go from right to left.
    pub back: bool,
}

/// The comics of a series, one behind the other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pile {
    pub name: String,
    /// The one whose cover shows, and all of them in their order.
    pub front: PathBuf,
    pub all: Vec<PathBuf>,
    /// Whether one of them is new.
    pub new: bool,
}

impl Pile {
    /// The comics that show behind the front: the ones that come after it.
    fn behind(&self) -> impl Iterator<Item = &PathBuf> {
        let at = self.all.iter().position(|p| *p == self.front).unwrap_or(0);
        (1..self.all.len()).map(move |i| &self.all[(at + i) % self.all.len()]).take(BEHIND)
    }
}

/// What a cover does now.
#[derive(Clone, Debug, Default)]
struct Spot {
    /// Where it is in the order, and in which column and row.
    n: usize,
    cell: (usize, usize),
    /// How far it still is from its place, how much larger it still is, and how fast it goes there.
    dx: Spring,
    dy: Spring,
    extra: Spring,
    pace: f32,
    /// How deep it lies in a pile: 0 is the front. How far the pile is open below the pointer.
    deep: Spring,
    depth: f32,
    fan: Spring,
    /// How much it is there, and how long it still waits to come.
    show: Spring,
    waits: f32,
    /// Whether it goes away, and whether it goes into a pile for that.
    leaves: bool,
    gathers: bool,
    lean: Spring,
    turn: Spring,
    out: Spring,
    follow: Spring,
    ring: Spring,
    /// How much its picture shows on its paper.
    mix: Spring,
    /// The sash and the ribbon at its corner.
    sash: Spring,
    ribbon: Spring,
}

pub struct Shelves {
    // The window: its size, the lower edge of the toolbar, and the pixels of a point.
    pub w: f32,
    pub h: f32,
    pub top: f32,
    pub scale: f32,
    pub still: bool,
    /// The height of a cover now, and what it goes to.
    high: Spring,
    pub want: f32,
    /// Whether the size of the covers goes with the window.
    pub fits: bool,
    pub roll: Roll,
    /// The comics that show, in their order. A pile has its front here.
    order: Vec<PathBuf>,
    piles: HashMap<PathBuf, Pile>,
    /// How many things there are without a search. The size of the covers goes with that.
    many: usize,
    /// How much larger the boards still are, and how far they still are from their place.
    boards: Spring,
    slide: Spring,
    spots: HashMap<PathBuf, Spot>,
    pub covers: HashMap<PathBuf, Option<Cover>>,
    /// Where the pointer is, when it is over the shelf.
    pub pointer: Option<(f32, f32)>,
    /// The comic under a button that is down.
    pub press: Option<PathBuf>,
    /// The comic that the keys have chosen.
    pub keys: Option<usize>,
    /// The comics that are not on the shelf now, and how much of their shadows is still there.
    pub gone: Vec<(PathBuf, f32)>,
    /// Whether a book lies over the shelf. Then the covers do not answer the pointer.
    pub covered: bool,
    /// Whether files from outside are above the window.
    pub takes: bool,
    glow: Spring,
    /// Whether the shelf had comics before. The first ones are there at once.
    filled: bool,
    /// Whether somebody has seen it.
    seen: bool,
}

impl Default for Shelves {
    fn default() -> Shelves {
        Shelves {
            w: 0.0,
            h: 0.0,
            top: 0.0,
            scale: 1.0,
            still: false,
            high: Spring::rest(HIGH),
            want: HIGH,
            fits: true,
            roll: Roll::default(),
            order: Vec::new(),
            piles: HashMap::new(),
            many: 0,
            boards: Spring::default(),
            slide: Spring::default(),
            spots: HashMap::new(),
            covers: HashMap::new(),
            pointer: None,
            press: None,
            keys: None,
            gone: Vec::new(),
            covered: false,
            takes: false,
            glow: Spring::default(),
            filled: false,
            seen: false,
        }
    }
}

impl Shelves {
    /// With the height of the covers that the user has chosen.
    pub fn new(high: Option<f32>) -> Shelves {
        let h = high.unwrap_or(HIGH);
        Shelves { high: Spring::rest(h), want: h, fits: high.is_none(), ..Shelves::default() }
    }

    // Where things are. The rows start at 0, and the shelf rolls below the toolbar.

    /// Everything on the shelf goes with the size of the covers.
    fn k(&self) -> f32 {
        self.high.at / HIGH
    }

    pub fn row_high(&self) -> f32 {
        (AIR + HIGH + STAND + FRONT) * self.k()
    }

    /// The covers that fill this window: three shelves of them, or two when that is enough. Not less than
    /// four beside each other.
    fn fit(&self) -> f32 {
        let wide = (self.w - SIDE * 2.0) / 4.0 / (HIGH * PAPERBACK + GAP);
        let size = |rows: f32, most: f32| ((self.view() / rows / (AIR + HIGH + STAND + FRONT)).min(wide) * HIGH).clamp(FITS.0, most).round();
        let large = size(ROWS - 1.0, FEW);
        if self.many > 0 && self.many <= self.columns_for(large) * 2 { large } else { size(ROWS, FITS.1) }
    }

    pub fn columns(&self) -> usize {
        self.columns_for(self.high.at)
    }

    fn columns_for(&self, high: f32) -> usize {
        let k = high / HIGH;
        (((self.w - SIDE * 2.0 + GAP * k * 0.5) / ((HIGH * PAPERBACK + GAP) * k)) as usize).max(1)
    }

    fn slot(&self) -> f32 {
        (self.w - SIDE * 2.0) / self.columns() as f32
    }

    fn view(&self) -> f32 {
        (self.h - self.top).max(1.0)
    }

    /// The width and the height of a cover.
    fn size_of(&self, path: &Path) -> (f32, f32) {
        let form = match self.covers.get(path) {
            Some(Some(c)) if c.size.h > 0 => c.size.w as f32 / c.size.h as f32,
            _ => PAPERBACK,
        };
        let w = (self.high.at * form).min(self.slot() - GAP * self.k() * 0.4);
        (w, w / form)
    }

    /// The place of a comic on the shelves, before they roll.
    fn place(&self, path: &Path, (column, row): (usize, usize)) -> Place {
        let (w, h) = self.size_of(path);
        let slot = self.slot();
        Place { x: SIDE + slot * column as f32 + (slot - w) / 2.0, y: self.row_high() * (row + 1) as f32 - (FRONT + STAND) * self.k() - h, w, h }
    }

    fn cell(&self, n: usize) -> (usize, usize) {
        let columns = self.columns();
        (n % columns, n / columns)
    }

    /// The place in the window for a place on the shelves. At rest it is on whole pixels.
    fn seen(&self, p: Place, moves: bool) -> Place {
        let p = Place { y: p.y + self.top - self.roll.at, ..p };
        if moves || self.roll.is_moving() || self.high.v != 0.0 {
            return p;
        }
        let on = |v: f32| (v * self.scale).round() / self.scale;
        Place { x: on(p.x), y: on(p.y), w: on(p.w), h: on(p.h) }
    }

    /// Where a cover is in the window now, on its way or at its place.
    fn drawn(&self, path: &Path, s: &Spot) -> Place {
        let moves = s.dx.at != 0.0 || s.dy.at != 0.0 || s.extra.at != 0.0 || s.show.at != 1.0 || s.deep.at != 0.0;
        let p = self.place(path, s.cell);
        let (w, h) = (p.w * (1.0 + s.extra.at), p.h * (1.0 + s.extra.at));
        let foot = s.deep.at * FOOT * self.k();
        self.seen(Place { x: p.x + (p.w - w) / 2.0 + s.dx.at + foot, y: p.y + p.h - h + s.dy.at, w, h }, moves)
    }

    pub fn piles(&self) -> usize {
        self.piles.len()
    }

    /// The pile with this front.
    pub fn pile(&self, front: &Path) -> Option<&Pile> {
        self.piles.get(front)
    }

    /// The comic that shows for this one: itself, or the front of its pile.
    fn face<'a>(&'a self, path: &'a Path) -> &'a Path {
        if self.spots.get(path).is_some_and(|s| !s.leaves && s.depth == 0.0) {
            return path;
        }
        self.piles.values().find(|p| p.all.iter().any(|c| c == path)).map_or(path, |p| &p.front)
    }

    /// Where the cover of a comic is in the window, when it shows there. One in a pile is at the front.
    pub fn home(&self, path: &Path) -> Option<Place> {
        let path = self.face(path);
        let s = self.spots.get(path).filter(|s| !s.leaves)?;
        let p = self.seen(self.place(path, s.cell), false);
        (p.y + p.h > self.top + 4.0 && p.y < self.h - 4.0).then_some(p)
    }

    /// The thickness of the pages of a comic on the shelf.
    pub fn thick(&self, path: &Path) -> f32 {
        match self.covers.get(path) {
            Some(Some(c)) => (1.0 + c.pages as f32 * 0.006).min(6.0),
            _ => 1.0,
        }
    }

    /// The comic at a place of the window.
    pub fn at(&self, x: f32, y: f32) -> Option<&PathBuf> {
        if y < self.top {
            return None;
        }
        let (row, column) = (((y - self.top + self.roll.at) / self.row_high()).floor(), ((x - SIDE) / self.slot()).floor());
        if row < 0.0 || column < 0.0 || column >= self.columns() as f32 {
            return None;
        }
        let path = self.order.get(row as usize * self.columns() + column as usize)?;
        let p = self.seen(self.place(path, (column as usize, row as usize)), false);
        // The space near a cover belongs to it too, and so does the rest of its pile.
        let more = if self.piles.contains_key(path) { p.h * LEANS.0 * BEHIND as f32 } else { 6.0 };
        ((p.x - 4.0..p.x + p.w + more).contains(&x) && (p.y - 4.0..p.y + p.h + STAND * self.k() + 2.0).contains(&y)).then_some(path)
    }

    /// The comic under the pointer, when the shelf does not roll.
    pub fn hot(&self) -> Option<&PathBuf> {
        let (x, y) = self.pointer.filter(|_| !self.roll.is_moving())?;
        self.at(x, y)
    }

    /// The comics whose rows show, with `more` rows around them.
    pub fn visible(&self, more: usize) -> Range<usize> {
        let (columns, high) = (self.columns(), self.row_high());
        let first = (self.roll.at.max(0.0) / high) as usize;
        let last = ((self.roll.at + self.view()) / high).max(0.0).ceil() as usize;
        let n = self.order.len();
        (first.saturating_sub(more) * columns).min(n)..((last + more) * columns).min(n)
    }

    pub fn order(&self) -> &[PathBuf] {
        &self.order
    }

    pub fn is_filled(&self) -> bool {
        self.filled
    }

    // What changes it

    /// Takes the size of the window. The covers go with it, but one that comes to another row glides
    /// there.
    pub fn resize(&mut self, w: f32, h: f32, top: f32, scale: f32) {
        if (self.w, self.h, self.top, self.scale) != (w, h, top, scale) {
            (self.w, self.h, self.top, self.scale) = (w, h, top, scale);
            if self.fits {
                self.want = self.fit();
                self.high = Spring::rest(self.want);
            }
            self.settle();
        }
    }

    /// Puts other comics on the shelves, or the same ones in another order. `many` is how many things there
    /// are without a search. The shelves go to `roll`, when that is given. What the eye sees does not change
    /// now: each cover glides from where it is, out of its pile or into it.
    pub fn arrange(&mut self, order: Vec<PathBuf>, piles: Vec<Pile>, many: usize, roll: Option<f32>) {
        let first = !self.filled || self.w <= 0.0;
        // How everything looks before.
        let was: HashMap<PathBuf, Place> = self.spots.iter().filter(|(_, s)| !s.leaves).map(|(p, s)| (p.clone(), self.drawn(p, s))).collect();
        let (high, rolled) = (self.high.at, self.roll.at);
        let old = std::mem::replace(&mut self.piles, piles.into_iter().map(|p| (p.front.clone(), p)).collect());
        // Where a comic lies that shows only now: in the pile that opens.
        let from: HashMap<&PathBuf, &PathBuf> = old.values().flat_map(|p| p.all.iter().map(|c| (c, &p.front))).collect();
        let out_of = |path: &PathBuf| from.get(path).and_then(|front| was.get(*front)).copied();

        self.many = many;
        self.order = order;
        self.keys = None;
        if self.fits && self.w > 0.0 {
            self.want = self.fit();
            self.high = Spring::rest(self.want);
        }
        // The new places: the number of each thing, and how deep a comic lies there.
        let mut new: HashMap<PathBuf, (usize, f32)> = HashMap::new();
        for (n, front) in self.order.iter().enumerate() {
            new.insert(front.clone(), (n, 0.0));
            for (i, p) in self.piles.get(front).into_iter().flat_map(Pile::behind).enumerate() {
                new.insert(p.clone(), (n, (i + 1) as f32));
            }
        }
        let into: HashMap<&PathBuf, &PathBuf> = self.piles.values().flat_map(|p| p.all.iter().map(|c| (c, &p.front))).collect();
        for (path, s) in &mut self.spots {
            (s.leaves, s.gathers, s.pace) = (!new.contains_key(path), false, GO);
            if s.leaves {
                // It goes behind the last one of its pile, and then nobody sees it.
                if let Some(&(n, _)) = into.get(path).and_then(|front| new.get(*front)) {
                    (s.gathers, s.n, s.depth) = (true, n, BEHIND as f32);
                }
            }
        }
        for (path, &(n, depth)) in &new {
            let has = self.covers.get(path).is_some_and(|c| c.as_ref().is_some_and(|c| c.texture.is_some()));
            let piled = out_of(path);
            let s = self.spots.entry(path.clone()).or_insert_with(|| {
                let there = first || piled.is_some();
                Spot {
                    show: Spring::rest(if there { 1.0 } else { 0.0 }),
                    dy: Spring::rest(if there { 0.0 } else { -22.0 }),
                    deep: Spring::rest(if piled.is_some() { BEHIND as f32 } else { depth }),
                    mix: Spring::rest(if has { 1.0 } else { 0.0 }),
                    waits: if there { 0.0 } else { AFTER * n.min(WAITS) as f32 },
                    pace: GO,
                    ..Spot::default()
                }
            });
            (s.n, s.depth) = (n, depth);
            // The ones that come out of a pile spread one after the other.
            if piled.is_some() {
                s.pace = GO * (1.1 - 0.4 * (n.min(24) as f32 / 24.0));
            }
        }
        let columns = self.columns();
        self.spots.values_mut().filter(|s| !s.leaves || s.gathers).for_each(|s| s.cell = (s.n % columns, s.n / columns));
        self.fit_roll();
        if let Some(r) = roll {
            self.roll.jump(r);
        }
        self.filled |= !self.order.is_empty();
        if first || self.still {
            return;
        }
        // From the old look to the new one.
        let ways: Vec<(PathBuf, f32, f32, f32)> = self
            .spots
            .iter()
            .filter_map(|(path, s)| {
                let from = was.get(path).copied().or_else(|| out_of(path))?;
                let to = self.place(path, s.cell);
                let y = to.y + self.top - self.roll.at;
                Some((path.clone(), from.x + from.w / 2.0 - to.x - to.w / 2.0, from.y + from.h - y - to.h, from.h / to.h - 1.0))
            })
            .collect();
        // A long way is not worth a look.
        let far = self.h * 1.2;
        for (path, x, y, more) in ways {
            let s = self.spots.get_mut(&path).unwrap();
            (s.dx.at, s.dy.at, s.extra.at) = (x, y.clamp(-far, far), more);
        }
        self.boards.at = high * (1.0 + self.boards.at) / self.high.at - 1.0;
        let row = self.row_high();
        self.slide.at = (self.slide.at + self.roll.at - rolled) % row;
    }

    /// Gives each cover its cell. What the eye sees does not change now: the way to the new cell is in
    /// `dx` and `dy`.
    fn settle(&mut self) {
        if self.w <= 0.0 {
            return;
        }
        let (slot, high) = (self.slot(), self.row_high());
        let columns = self.columns();
        for s in self.spots.values_mut().filter(|s| !s.leaves || s.gathers) {
            let cell = (s.n % columns, s.n / columns);
            if cell != s.cell && !self.still {
                s.dx.at += (s.cell.0 as f32 - cell.0 as f32) * slot;
                s.dy.at += (s.cell.1 as f32 - cell.1 as f32) * high;
                // A long way is not worth a look.
                let far = self.h * 1.2;
                s.dy.at = s.dy.at.clamp(-far, far);
            }
            s.cell = cell;
        }
        self.fit_roll();
    }

    fn fit_roll(&mut self) {
        let (rows, view) = (self.order.len().div_ceil(self.columns()), self.view());
        self.roll.fit(rows as f32 * self.row_high() + 6.0 - view, view);
    }

    /// Makes the covers larger or smaller.
    pub fn grow(&mut self, by: f32) {
        self.want = (self.want * by).clamp(LOW_MOST.0, LOW_MOST.1);
        self.fits = false;
    }

    /// Lets the size of the covers go with the window again.
    pub fn fit_again(&mut self) {
        self.fits = true;
        self.want = self.fit();
    }

    /// What the corner of a comic shows now.
    pub fn tag(&self, path: &Path) -> Tag {
        self.spots.get(path).map_or(Tag::default(), |s| Tag { new: s.sash.at.clamp(0.0, 1.0), ribbon: s.ribbon.at.max(0.0) })
    }

    /// Moves the choice of the keys. `by` is in comics.
    pub fn choose(&mut self, by: i64) {
        if self.order.is_empty() {
            return;
        }
        let last = self.order.len() as i64 - 1;
        let n = match self.keys {
            Some(n) => n as i64 + by,
            // The first press of a key starts at the first cover that shows.
            None => self.visible(0).start as i64,
        };
        // A step down in the last but one row goes to the last comic.
        let n = if n > last && by > 1 && self.cell(self.keys.unwrap_or(0)).1 < self.cell(last as usize).1 { last } else { n };
        if (0..=last).contains(&n) {
            self.keys = Some(n as usize);
            self.reveal(n as usize);
        }
    }

    /// Rolls the shelves so that a comic shows.
    pub fn reveal(&mut self, n: usize) {
        let (high, view) = (self.row_high(), self.view());
        let y = self.cell(n).1 as f32 * high;
        let at = self.roll.end();
        if y < at {
            self.roll.go(y);
        } else if y + high > at + view {
            self.roll.go(y + high - view + 6.0);
        }
    }

    pub fn place_of(&self, path: &Path) -> Option<usize> {
        let path = self.face(path);
        self.order.iter().position(|p| p == path)
    }

    /// The comics whose covers show, with `more` rows around them: first the ones in front. When the pointer
    /// is on a pile, also the first ones that come out of it.
    pub fn shown(&self, more: usize) -> Vec<&PathBuf> {
        let fronts = || self.order[self.visible(more)].iter();
        let mut out: Vec<&PathBuf> = fronts().collect();
        out.extend(fronts().filter_map(|p| self.piles.get(p)).flat_map(Pile::behind));
        out.extend(self.hot().and_then(|p| self.piles.get(p)).into_iter().flat_map(|p| p.all.iter().take(40)));
        out
    }

    /// Takes a cover that a thread has read.
    pub fn take(&mut self, path: &Path, cover: Option<Cover>) {
        if let Some(s) = self.spots.get_mut(path).filter(|_| !self.seen && cover.as_ref().is_some_and(|c| c.texture.is_some())) {
            s.mix = Spring::rest(1.0);
        }
        self.covers.insert(path.to_path_buf(), cover);
    }

    /// Forgets the covers that are far from the ones that show.
    pub fn forget(&mut self, most: usize) {
        if self.covers.len() > most {
            let near = self.visible(4);
            let keep: HashSet<&PathBuf> = self.order[near].iter().chain(self.spots.keys()).chain(self.gone.iter().map(|g| &g.0)).collect();
            self.covers.retain(|p, _| keep.contains(p));
        }
    }

    // Time

    /// Moves all covers for `dt` seconds. True while something moves.
    pub fn step(&mut self, dt: f32, about: impl Fn(&Path) -> About) -> bool {
        let still = self.still;
        let go = |s: &mut Spring, goal: f32, k: f32, near: f32| {
            if still {
                *s = Spring::rest(goal);
            }
            s.go(goal, k, near, dt)
        };
        let first = !std::mem::replace(&mut self.seen, true);
        let mut moves = self.roll.step(dt);
        if self.high.at != self.want || self.high.v != 0.0 {
            // The part of the shelves that shows stays the same.
            let part = self.roll.at / self.roll.most.max(1.0);
            moves |= go(&mut self.high, self.want, 15.0, 0.05);
            self.settle();
            self.roll.jump(part * self.roll.most);
        }
        moves |= go(&mut self.boards, 0.0, GO, 0.0004) | go(&mut self.slide, 0.0, GO, 0.05);
        moves |= go(&mut self.glow, if self.takes { 1.0 } else { 0.0 }, 16.0, 0.004);

        let hot = self.hot().filter(|_| !self.covered).cloned();
        let near = self.visible(1);
        let pointer = self.pointer.unwrap_or_default();
        let hot_at = hot.as_ref().and_then(|p| self.home(p));
        let hot_n = hot.as_ref().and_then(|p| self.spots.get(p)).map(|s| s.n);
        for (path, s) in &mut self.spots {
            if s.waits > 0.0 && !s.leaves {
                s.waits -= dt;
                moves = true;
                continue;
            }
            let far = !near.contains(&s.n) && !s.leaves;
            if far && s.dy.at == 0.0 && s.show.at == 1.0 && s.deep.at == s.depth {
                continue;
            }
            let is_gone = self.gone.iter().any(|g| g.0 == *path);
            let is_hot = hot.as_ref() == Some(path) && !is_gone;
            let is_down = self.press.as_ref() == Some(path) && is_hot;
            let mut m = false;
            if !s.leaves || s.gathers {
                m |= go(&mut s.dx, 0.0, s.pace, 0.05);
                m |= go(&mut s.dy, 0.0, s.pace, 0.05);
                m |= go(&mut s.extra, 0.0, s.pace, 0.0005);
                m |= go(&mut s.deep, s.depth, s.pace, 0.002);
            }
            // One that goes into a pile stays until it is there.
            let stays = !s.leaves || s.gathers && s.dx.at.abs() + s.dy.at.abs() > 14.0;
            m |= go(&mut s.show, if stays { 1.0 } else { 0.0 }, if s.leaves { LEAVE } else { COME }, 0.004);
            m |= go(&mut s.fan, if hot_n == Some(s.n) && !s.leaves { 1.0 } else { 0.0 }, 14.0, 0.002);
            // The cover comes out below the pointer and turns to it. A press puts it back.
            let (mut lean, mut turn, mut out) = (0.0, 0.0, 0.0);
            if let Some(p) = hot_at.filter(|_| is_hot && !is_down) {
                let u = ((pointer.0 - p.x) / p.w).clamp(0.0, 1.0) - 0.5;
                let v = ((pointer.1 - p.y) / p.h).clamp(0.0, 1.0) - 0.5;
                (lean, turn, out) = (0.085 - v * 0.07, -u * 0.17, 12.0);
            }
            if is_down {
                out = -5.0;
            }
            let k = if is_down { PUSH } else { HOVER };
            if is_gone {
                (s.lean, s.turn, s.out, s.follow) = Default::default();
            }
            m |= go(&mut s.lean, lean, k, 0.0005);
            m |= go(&mut s.turn, turn, k, 0.0005);
            m |= go(&mut s.out, out, k, 0.03);
            m |= go(&mut s.follow, if is_hot { 1.0 } else { 0.0 }, HOVER, 0.004);
            m |= go(&mut s.ring, if self.keys == Some(s.n) && !s.leaves { 1.0 } else { 0.0 }, 24.0, 0.004);
            let has = matches!(self.covers.get(path), Some(Some(c)) if c.texture.is_some());
            m |= go(&mut s.mix, if has { 1.0 } else { 0.0 }, 15.0, 0.004);
            let mut a = about(path);
            if let Some(p) = self.piles.get(path) {
                // There is one corner, so there is one sign.
                (a.new, a.started) = (p.new, a.started && !p.new);
            }
            // Only the front of a pile has something at its corner.
            let there = !is_gone && !s.leaves && s.depth == 0.0;
            // Both go away while the book comes to the table. The ribbon falls down when it is back.
            let (sash, ribbon) = (if a.new && there { 1.0 } else { 0.0 }, if a.started && there { 1.0 } else { 0.0 });
            if first {
                (s.sash, s.ribbon) = (Spring::rest(sash), Spring::rest(ribbon));
            }
            m |= go(&mut s.sash, sash, 13.0, 0.004);
            m |= go(&mut s.ribbon, ribbon, if there { 11.0 } else { 26.0 }, 0.004);
            moves |= m;
        }
        self.spots.retain(|_, s| !(s.leaves && s.show.at < 0.01));
        moves
    }

    // How it looks

    /// The shelves for the card.
    pub fn picture(&self, about: impl Fn(&Path) -> About) -> press::Shelf {
        let px = self.scale;
        let (row, first) = (self.row_high(), self.top - self.roll.at);
        let near = self.visible(1);
        let mut all: Vec<(&PathBuf, &Spot)> = self.spots.iter().filter(|(_, s)| near.contains(&s.n) || s.dy.at != 0.0 || s.leaves).filter(|(_, s)| s.waits <= 0.0).collect();
        // The ones that come out are above the others, and the front of a pile is above the rest of it. So the
        // covers fly out from behind the front, and back to there.
        let up = |s: &Spot| !s.leaves && (s.out.at > 0.5 || s.fan.at > 0.02);
        let goes = |s: &Spot| s.leaves && !s.gathers;
        all.sort_by(|a, b| up(a.1).cmp(&up(b.1)).then(goes(b.1).cmp(&goes(a.1))).then(b.1.deep.at.total_cmp(&a.1.deep.at)).then(b.1.n.cmp(&a.1.n)).then(b.0.cmp(a.0)));
        let mut cards = Vec::with_capacity(all.len());
        for (path, s) in all {
            let mut p = self.drawn(path, s);
            if p.y > self.h + 60.0 || p.y + p.h < self.top - 60.0 {
                continue;
            }
            let gone = self.gone.iter().find(|g| g.0 == *path).map(|g| g.1);
            let show = s.show.at.clamp(0.0, 1.0);
            // One that comes or goes is a little smaller.
            let k = 0.94 + 0.06 * smoothstep(0.0, 1.0, show);
            p = Place { x: p.x + p.w * (1.0 - k) / 2.0, y: p.y + p.h * (1.0 - k), w: p.w * k, h: p.h * k };
            let cover = self.covers.get(path).and_then(Option::as_ref);
            cards.push(Card {
                at: [p.x, p.y, p.w, p.h].map(|v| v * px),
                lean: s.lean.at,
                turn: s.turn.at,
                out: s.out.at * px,
                opacity: if gone.is_some() { 0.0 } else { show },
                radius: 2.0 * px,
                thick: self.thick(path) * px,
                shadow: gone.unwrap_or(show),
                pointer: self.pointer.map_or([0.5; 2], |(x, y)| [((x - p.x) / p.w).clamp(0.0, 1.0), ((y - p.y) / p.h).clamp(0.0, 1.0)]),
                follow: s.follow.at.clamp(0.0, 1.0),
                ring: s.ring.at.clamp(0.0, 1.0) * show,
                back: about(path).back,
                tag: self.tag(path),
                paper: cover.map_or(0xb9b2a6, |c| c.paper),
                mix: s.mix.at.clamp(0.0, 1.0),
                light: (1.0 + 0.006 * s.out.at) * (1.0 - 0.06 * s.deep.at),
                spin: s.deep.at * lerp(LEANS.0, LEANS.1, s.fan.at),
                picture: cover.and_then(|c| c.texture.clone()),
                ..Card::default()
            });
        }
        let (row, first, k) = (row * (1.0 + self.boards.at), first + self.slide.at, self.k() * (1.0 + self.boards.at));
        press::Shelf { row: row * px, board: BOARD * k * px, front: FRONT * k * px, first: first * px, glow: self.glow.at.max(0.0), light: 1.0, cards }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leaves::Size;

    fn paths(n: usize) -> Vec<PathBuf> {
        (0..n).map(|i| format!("/c/{i}.cbz").into()).collect()
    }

    fn shelves(n: usize) -> Shelves {
        let mut s = Shelves::new(Some(HIGH));
        s.resize(1180.0, 800.0, 62.0, 1.0);
        s.arrange(paths(n), Vec::new(), n, None);
        s
    }

    impl Shelves {
        fn run(&mut self, time: f32) {
            for _ in 0..(time * 175.0) as usize {
                self.step(1.0 / 175.0, |_| About::default());
            }
        }

        /// Where the eye sees a cover.
        fn eye(&self, p: &str) -> (f32, f32) {
            let s = &self.spots[Path::new(p)];
            let at = self.place(Path::new(p), s.cell);
            (at.x + s.dx.at, at.y + s.dy.at)
        }
    }

    #[test]
    fn the_first_covers_are_there_at_once() {
        let mut s = shelves(30);
        assert!(s.columns() == 6 && s.visible(0) == (0..18));
        s.run(1.0);
        assert!(!s.step(0.01, |_| About::default()));
        let p = s.picture(|_| About::default());
        assert!(p.cards.len() == 18 && p.cards.iter().all(|c| c.opacity == 1.0));
        // Each cover stands on its board, and on whole pixels.
        let foot = p.first + p.row - p.front - STAND;
        assert!(p.cards[12..].iter().all(|c| (c.at[1] + c.at[3] - foot).abs() < 1.0 && c.at[0].fract() == 0.0));
    }

    #[test]
    fn a_cover_answers_the_pointer_and_a_press() {
        let mut s = shelves(3);
        s.run(0.5);
        let home = s.home(Path::new("/c/1.cbz")).unwrap();
        s.pointer = Some((home.x + home.w * 0.9, home.y + 20.0));
        assert_eq!(s.hot().unwrap(), Path::new("/c/1.cbz"));
        assert!(s.step(0.01, |_| About::default()));
        s.run(0.6);
        let c = s.picture(|_| About::default()).cards.pop().unwrap();
        assert!(c.out > 11.0 && c.lean > 0.08 && c.turn < -0.05 && c.follow > 0.95);
        s.press = Some("/c/1.cbz".into());
        s.run(0.1);
        assert!(s.spots[Path::new("/c/1.cbz")].out.at < 0.0);
        // Between two covers there is none, and none below the toolbar.
        assert!(s.at(home.x - 15.0, home.y + 50.0).is_none() && s.at(home.x + 5.0, 30.0).is_none());
        s.pointer = None;
        s.press = None;
        s.run(1.0);
        assert!(!s.step(0.01, |_| About::default()));
    }

    #[test]
    fn covers_glide_to_a_new_place_without_a_jump() {
        let mut s = shelves(12);
        s.run(0.5);
        let was = s.eye("/c/5.cbz");
        // The window gets smaller: the sixth cover comes to the next row.
        s.resize(1010.0, 800.0, 62.0, 1.0);
        assert_eq!(s.columns(), 5);
        let now = s.eye("/c/5.cbz");
        assert!((now.0 - was.0).abs() < 60.0 && (now.1 - was.1).abs() < 0.5, "{was:?} {now:?}");
        let mut last = now;
        for _ in 0..200 {
            s.step(1.0 / 175.0, |_| About::default());
            let at = s.eye("/c/5.cbz");
            assert!((at.0 - last.0).abs() < 40.0 && (at.1 - last.1).abs() < 20.0);
            last = at;
        }
        assert_eq!(s.spots[Path::new("/c/5.cbz")].dx, Spring::default());
        // One that stays in its place goes with the window at once.
        assert_eq!(s.spots[Path::new("/c/0.cbz")].dx, Spring::default());
    }

    #[test]
    fn a_search_lets_covers_go_and_brings_them_back() {
        let mut s = shelves(12);
        s.run(0.5);
        s.arrange(paths(12).split_off(10), Vec::new(), 12, None);
        assert!(s.picture(|_| About::default()).cards.len() == 12 && s.home(Path::new("/c/0.cbz")).is_none());
        s.run(0.7);
        assert_eq!((s.spots.len(), s.picture(|_| About::default()).cards.len()), (2, 2));
        s.arrange(paths(12), Vec::new(), 12, None);
        s.step(0.01, |_| About::default());
        // They come one after the other.
        let there = s.picture(|_| About::default()).cards.iter().filter(|c| c.opacity == 1.0).count();
        assert!(there == 2);
        s.run(1.6);
        assert!(s.picture(|_| About::default()).cards.iter().all(|c| c.opacity == 1.0));
    }

    #[test]
    fn the_keys_go_over_the_shelves() {
        let mut s = shelves(40);
        s.choose(1);
        assert_eq!(s.keys, Some(0));
        s.choose(-1);
        assert_eq!(s.keys, Some(0));
        s.choose(6);
        s.choose(6);
        assert_eq!(s.keys, Some(12));
        // The third row does not show completely, so the shelves roll.
        assert!(s.roll.is_moving());
        s.run(1.0);
        let home = s.home(Path::new("/c/12.cbz")).unwrap();
        assert!(home.y > 62.0 && home.y + home.h < 800.0);
        (0..3).for_each(|_| s.choose(6));
        s.choose(3);
        assert_eq!(s.keys, Some(33));
        // There is no comic below, but the last row has some.
        s.choose(6);
        assert_eq!(s.keys, Some(39));
        s.choose(6);
        assert_eq!(s.keys, Some(39));
    }

    #[test]
    fn larger_covers_keep_the_part_that_shows() {
        let mut s = shelves(60);
        s.roll.jump(s.roll.most);
        s.grow(1.5);
        s.run(1.5);
        assert!((s.high.at - HIGH * 1.5).abs() < 0.1 && (s.roll.at - s.roll.most).abs() < 1.0 && s.columns() == 4);
        s.grow(9.0);
        assert_eq!(s.want, LOW_MOST.1);
    }

    #[test]
    fn a_comic_on_the_table_is_not_on_the_shelf() {
        let mut s = shelves(3);
        let path = PathBuf::from("/c/1.cbz");
        s.take(&path, Some(Cover { size: Size { w: 200, h: 100 }, pages: 836, ..Cover::default() }));
        // A wide cover stands on the board too.
        let home = s.home(&path).unwrap();
        assert!(home.w > home.h && (home.y + home.h - (62.0 + s.row_high() - FRONT - STAND)).abs() < 1.0);
        assert_eq!(s.thick(&path), 6.0);
        s.gone = vec![(path.clone(), 0.4)];
        s.pointer = Some((home.x + 5.0, home.y + 5.0));
        let about = |p: &Path| About { started: p == path, new: p != path, back: false };
        for _ in 0..200 {
            s.step(1.0 / 175.0, about);
        }
        let p = s.picture(about);
        assert!(p.cards.iter().any(|c| c.opacity == 0.0 && c.shadow == 0.4 && c.tag == Tag::default()));
        assert!(p.cards.iter().filter(|c| c.tag == Tag { new: 1.0, ribbon: 0.0 }).count() == 2);
        // It comes back, and then its ribbon falls down.
        s.gone.clear();
        s.pointer = None;
        s.step(0.05, about);
        assert!(s.tag(&path).ribbon > 0.0 && s.tag(&path).ribbon < 0.6 && s.tag(&path).new == 0.0);
    }

    #[test]
    fn the_covers_fill_the_window_until_the_user_chooses_a_size() {
        let mut s = Shelves::new(None);
        s.arrange(paths(26), Vec::new(), 26, None);
        s.resize(3440.0, 1400.0, 62.0, 1.0);
        assert!(s.high.at > 340.0 && s.columns() == 11 && s.visible(0) == (0..26));
        s.resize(1180.0, 800.0, 62.0, 1.0);
        assert!(s.high.at < 215.0);
        s.grow(1.15);
        let own = s.want;
        s.resize(3440.0, 1400.0, 62.0, 1.0);
        assert!(!s.fits && s.want == own);
        s.fit_again();
        s.run(1.0);
        assert!(s.high.at > 340.0);
    }

    #[test]
    fn a_pile_opens_and_closes_without_a_jump() {
        let mut s = Shelves::new(None);
        s.resize(3440.0, 1400.0, 62.0, 1.0);
        let all = paths(26);
        let pile = Pile { name: "A".into(), front: all[2].clone(), all: all[..25].to_vec(), new: true };
        s.arrange(vec![all[2].clone(), all[25].clone()], vec![pile.clone()], 2, None);
        s.run(1.0);
        // Two things: large covers, and four covers behind the front.
        assert!(s.want > 450.0 && s.spots.len() == 6 && s.shown(0).len() == 6);
        let p = s.picture(|_| About::default());
        assert!(p.cards.len() == 6 && p.cards[3].spin > 0.0 && p.cards[5].spin == 0.0 && p.cards[5].tag.new == 1.0);
        // A comic in the pile is at its front.
        let home = s.home(&all[2]).unwrap();
        assert!(s.home(&all[20]) == Some(home) && s.place_of(&all[20]) == Some(0) && s.at(home.x + home.w + 20.0, home.y + 50.0) == Some(&all[2]));
        // It opens: all covers start at the pile, with the size that they have there.
        s.arrange(all[..25].to_vec(), Vec::new(), 25, Some(0.0));
        assert!(s.want < 400.0);
        let at = |s: &Shelves, i: usize| s.drawn(&all[i], &s.spots[&all[i]]);
        for i in [0, 2, 24] {
            let p = at(&s, i);
            assert!((p.y + p.h - home.y - home.h).abs() < 1.0 && (p.h - home.h).abs() < 1.0 && (p.x - home.x).abs() < 40.0, "{i} {p:?} {home:?}");
        }
        s.run(2.0);
        assert!(s.spots.len() == 25 && at(&s, 24) == s.home(&all[24]).unwrap());
        // And it closes: the ones without a place in the pile stay until they are there.
        let from = at(&s, 20);
        s.arrange(vec![all[2].clone(), all[25].clone()], vec![pile], 2, None);
        assert!((at(&s, 20).x + at(&s, 20).w / 2.0 - from.x - from.w / 2.0).abs() < 1.0);
        s.run(0.05);
        assert!(s.spots[&all[20]].show.at == 1.0);
        s.run(2.0);
        assert!(s.spots.len() == 6 && s.home(&all[2]) == Some(home));
    }
}
