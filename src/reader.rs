//! The reader: the open comic, its pages and where they are in the window. Nothing here knows the
//! window itself.

use crate::hands::{Hand, Swipe};
use crate::leaves::{Face, Part, Size, faces, single_faces};
use crate::lens::Lens;
use crate::motion::{Glide, RELEASE, Spring, lerp, smoothstep};
use crate::panels::Panel;
use crate::press::{PAPER, Roll, Shown, Stage, Texture};
use crate::turn::{Book, Fold, TURN};
use crate::view::View;
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::f32::consts::PI;
use std::path::{Path, PathBuf};

/// Whether the reader shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stand {
    #[default]
    Off,
    /// The first page is not there yet.
    Wait,
    On,
}

/// A picture of a page in the memory of the graphics card.
#[derive(Clone, Debug, Default)]
pub struct Pic {
    pub texture: Option<Texture>,
    pub size: Size,
    /// The colour of its edge.
    pub paper: u32,
    /// How long it is there, in seconds.
    pub age: f32,
    /// Whether it is only the small picture from the shelf.
    pub rough: bool,
}

#[derive(Clone, Debug)]
enum Sheet {
    Asked,
    /// The page cannot be read.
    Bad,
    Ready(Pic),
}

/// What a thread must read for the open comic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// The list of the pages.
    Open,
    Sizes,
    /// A page. `finds` tells to look for its panels too.
    Page { n: usize, finds: bool },
}

/// Where the book is in the window: the spine, the top and the size of a page. Or where a cover is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Default)]
pub struct Reader {
    // The window: its size, the height of its toolbar, and the pixels of a point.
    pub w: f32,
    pub h: f32,
    pub top: f32,
    pub scale: f32,
    /// Whether the user wants less movement.
    pub still: bool,

    /// The number of this comic. The results for older ones are of no use.
    pub id: u64,
    pub path: PathBuf,
    pub show: Stand,
    /// Whether the reader shows another comic while its pages come. The last picture stays.
    pub follows: bool,
    /// The time of the last turn, in seconds.
    pub turn: f64,
    /// Whether the user has let the button go.
    go: bool,
    /// The cover on the shelf, or none when it does not show there, and the thickness of its pages.
    pub home: Option<Place>,
    pub thick: f32,
    /// How many pages there are, when that is known.
    pub count: usize,
    pub(crate) sizes: Vec<Size>,
    /// The form of most pages, or 0 when it must be found again.
    form: Cell<f32>,
    /// Whether the sizes have come, and whether the leaves have them.
    sized: bool,
    pub(crate) known: bool,
    pub single: bool,
    /// Whether the pages go from right to left.
    pub backwards: bool,
    pub(crate) faces: Vec<Face>,
    pub book: Book,
    pub view: View,
    /// The zoom of the whole pages.
    pub lens: Lens,
    /// How much of the strip shows: 0 is nothing. A zoomed book ends above it.
    pub foot: Glide,
    /// The time and the place of a click that did nothing while zoomed.
    pub(crate) tap: Option<(f64, f32, f32)>,
    /// The panels of the pages that a thread has read.
    pub(crate) panels: HashMap<usize, Vec<Panel>>,
    /// The pages that must be read again for their panels, because the direction has changed.
    redo: Vec<usize>,
    sheets: HashMap<usize, Sheet>,
    asked: usize,
    /// How far the book is from the shelf (0) to its place in the window (1).
    pub fly: Glide,
    /// How much room the book leaves for the strip of pages below it, from 0 to 1.
    pub lift: Glide,
    /// How long the book is on the screen, in seconds.
    since: f32,
    /// The page where the user stopped the last time.
    pub start: usize,
    pub(crate) hand: Option<Hand>,
    pub(crate) swipe: Option<Swipe>,
    /// The time of the last turn with a wheel.
    pub(crate) wheel: f64,
    /// Whether the user has seen more than the cover.
    pub seen: bool,
    /// The pages with a bookmark, and how far each ribbon hangs down.
    pub marks: BTreeSet<usize>,
    ribbons: HashMap<usize, Spring>,
    /// A page that a hand points at. Its pictures come before somebody asks to go there.
    pub hint: Option<usize>,
    /// Whether the last turn asked for the comic after this one.
    pub wants_next: bool,
    /// Whether there is something new to draw.
    pub fresh: bool,
    pub reads: Vec<Read>,
}

/// The longest time between the two clicks of a double click, in seconds.
const DOUBLE: f32 = 0.5;
/// How many pages the threads read at the same time.
const READS: usize = 3;
/// The time for the way from the shelf and for the one back, in seconds.
const OPEN: f32 = 0.62;
pub const CLOSE: f32 = 0.56;
/// The time in which the next comic comes in after the old one, in seconds.
const FOLLOW: f32 = 0.42;
/// The time in which a late page comes on its paper.
const APPEAR: f32 = 0.16;
/// How much of a picture comes through its paper.
const THROUGH: f32 = 0.3;
/// How far a single page goes over the left side of the book when it turns, for each radius of its
/// roll.
const BRIM: f32 = 0.5;
/// The part of the window that the book leaves free for the strip, from the lower side.
pub const FOOT: f32 = 146.0;
/// The time in which the strip comes and goes, and its speed at the start. The book has the same
/// movement, so the two never touch each other.
pub const RISE: f32 = 0.34;
pub const PUSH: f32 = 2.2;

/// What the reader keeps for the next comic.
pub struct Ways {
    pub single: bool,
    pub backwards: bool,
    pub panels: bool,
    /// Whether the strip stays.
    pub strip: bool,
}

impl Reader {
    /// A reader without a comic, in a window of this size.
    pub fn new(w: f32, h: f32, top: f32, scale: f32) -> Reader {
        Reader { w, h, top, scale, ..Reader::default() }
    }

    /// A time for a movement, or almost none when the user wants less movement.
    pub(crate) fn time(&self, t: f32) -> f32 {
        if self.still { 0.001 } else { t }
    }

    // Opening

    /// Starts to read a comic. The book opens after `open`. With a `cover` from the shelf it does not
    /// have to wait for the first page.
    pub fn touch(&mut self, path: &Path, ways: Ways, start: usize, marks: BTreeSet<usize>, cover: Option<Pic>) {
        if self.show == Stand::On && self.fly.goal > 0.0 {
            return;
        }
        self.begin(path, ways, start, marks, cover, false);
    }

    /// Starts another comic while the old one goes away.
    pub fn follow(&mut self, path: &Path, ways: Ways, start: usize, marks: BTreeSet<usize>, cover: Option<Pic>) {
        self.begin(path, ways, start, marks, cover, true);
        self.go = true;
    }

    fn begin(&mut self, path: &Path, ways: Ways, start: usize, marks: BTreeSet<usize>, cover: Option<Pic>, follows: bool) {
        let shown = self.show == Stand::On || self.follows;
        // A strip that stays has its room from the start, and a follow keeps its room.
        let lift = if follows { self.lift } else { Glide::rest(if ways.strip { 1.0 } else { 0.0 }) };
        let foot = if follows { self.foot } else { Glide::rest(0.0) };
        let mut sheets = HashMap::new();
        let mut sizes = Vec::new();
        if let Some(c) = cover {
            sizes.push(c.size);
            sheets.insert(0, Sheet::Ready(c));
        }
        *self = Reader {
            still: self.still,
            id: self.id + 1,
            path: path.to_path_buf(),
            show: Stand::Wait,
            follows: follows && shown,
            single: ways.single,
            backwards: ways.backwards,
            view: View::new(ways.panels),
            ribbons: marks.iter().map(|&m| (m, Spring::rest(1.0))).collect(),
            marks,
            start,
            lift,
            foot,
            sheets,
            sizes,
            fresh: true,
            reads: vec![Read::Open],
            ..Reader::new(self.w, self.h, self.top, self.scale)
        };
        self.bind(0);
    }

    /// Opens the book from its cover at `home`.
    pub fn open(&mut self, home: Option<Place>, thick: f32) {
        if self.show != Stand::Wait {
            return;
        }
        self.go = true;
        self.home = self.home_place(home);
        self.thick = thick;
    }

    /// The book goes to the table again when it is on its way to the shelf.
    pub fn back_open(&mut self) -> bool {
        if self.show != Stand::On || self.fly.goal > 0.0 {
            return false;
        }
        let time = self.time(OPEN);
        self.fly.send(1.0, time, 0.6);
        self.fresh = true;
        true
    }

    /// The place of the cover on the shelf as the model sees it. A book from right to left is the
    /// mirror of the model, so its cover is on the other side there.
    fn home_place(&self, home: Option<Place>) -> Option<Place> {
        home.map(|c| if self.backwards { Place { x: self.w - c.x - c.w, ..c } } else { c })
    }

    /// Changes the place of the cover while the book is on its way back to it.
    pub fn move_home(&mut self, home: Option<Place>) {
        if home.is_some() && self.show == Stand::On && self.fly.goal <= 0.0 {
            self.home = self.home_place(home);
        }
    }

    /// A reader for another comic, while this one still puts its book back.
    pub fn after(&self) -> Reader {
        Reader { still: self.still, id: self.id + 1, ..Reader::new(self.w, self.h, self.top, self.scale) }
    }

    /// The hand has left the cover.
    pub fn untouch(&mut self) {
        if self.show == Stand::Wait && !self.go {
            self.leave();
        }
    }

    /// Ends the reader.
    pub fn leave(&mut self) {
        // The next number makes the results that still come old.
        *self = self.after();
    }

    /// Whether the user reads, and is not on the way back to the shelf.
    pub fn is_open(&self) -> bool {
        self.show == Stand::On && self.fly.goal > 0.0 || self.show == Stand::Wait && self.go
    }

    /// Whether the book must still open where the user has stopped.
    pub fn has_start(&self) -> bool {
        self.start > 0
    }

    /// Whether the book has just come. A press can still be a part of a double click on the cover.
    pub fn is_new(&self) -> bool {
        self.fly.at < 1.0 || self.since < DOUBLE
    }

    /// Whether a result is for this comic.
    pub fn wants(&self, id: u64) -> bool {
        self.id == id && self.show != Stand::Off
    }

    /// Takes the number of the pages. False when there is none: then the comic cannot be read.
    pub fn opened(&mut self, id: u64, count: usize) -> bool {
        if !self.wants(id) {
            return true;
        }
        if count == 0 {
            return false;
        }
        self.count = count;
        self.sizes.resize(count, Size::default());
        self.form.set(0.0);
        self.start = self.start.min(count - 1);
        self.marks.retain(|&m| m < count);
        self.reads.push(Read::Sizes);
        let page = self.page();
        self.bind(page);
        true
    }

    pub fn sized(&mut self, id: u64, sizes: Vec<Size>) {
        if !self.wants(id) || sizes.len() != self.count {
            return;
        }
        self.sizes = sizes;
        self.form.set(0.0);
        self.sized = true;
        self.fresh = true;
    }

    /// Takes a page, or none when it cannot be read.
    pub fn paged(&mut self, id: u64, n: usize, pic: Option<Pic>) {
        if !self.wants(id) {
            return;
        }
        self.asked = self.asked.saturating_sub(1);
        self.fresh = true;
        let Some(mut p) = pic else {
            // The picture from the shelf is better than nothing.
            if !matches!(self.sheets.get(&n), Some(Sheet::Ready(_))) {
                self.sheets.insert(n, Sheet::Bad);
            }
            return;
        };
        // A better picture takes the place of the old one at once.
        if let Some(Sheet::Ready(old)) = self.sheets.get(&n) {
            p.age = old.age.max(APPEAR);
        }
        if let Some(s) = self.sizes.get_mut(n).filter(|s| !self.known || s.w == 0) {
            *s = p.size;
            self.form.set(0.0);
        }
        self.sheets.insert(n, Sheet::Ready(p));
        if n == 0 && !self.known {
            let page = self.page();
            self.bind(page);
        }
    }

    /// Takes the panels of a page. A result for the other direction is of no use now.
    pub fn paneled(&mut self, id: u64, n: usize, all: Vec<Panel>, back: bool) {
        if self.wants(id) && back == self.backwards {
            self.panels.insert(n, all);
            self.fresh = true;
        }
    }

    // The pages on the leaves

    /// Puts the pages on the leaves and shows `page`.
    pub fn bind(&mut self, page: usize) {
        let all = if self.single { single_faces(&self.sizes) } else { faces(&self.sizes, 1) };
        self.put(all);
        self.book.one = self.single;
        let to = self.spread_of(page);
        self.book.show(to);
        self.view.jumps = true;
    }

    fn put(&mut self, all: Vec<Face>) {
        self.book.spreads = if self.single { all.len().max(1) } else { all.len() / 2 + 1 };
        self.faces = all;
        self.view.beside.clear();
        self.fresh = true;
    }

    /// Uses the sizes of all pages: a wide one gets two sides. The sides that show stay where they
    /// are. When that is not possible, this waits for a book that lies still.
    fn take_sizes(&mut self) -> bool {
        if !self.single {
            let n = self.book.end() * 2 + 1;
            let all = faces(&self.sizes, n);
            let keep = n.min(self.faces.len());
            if all.get(..keep) == Some(&self.faces[..keep]) {
                self.put(all);
            } else if self.book.leaves.is_empty() {
                let page = self.page();
                self.bind(page);
            } else {
                return false;
            }
        }
        self.sized = false;
        self.known = true;
        true
    }

    /// The spread with the page.
    pub fn spread_of(&self, page: usize) -> usize {
        self.faces.iter().position(|f| f.page == Some(page)).map_or(0, |i| if self.single { i } else { i.div_ceil(2) })
    }

    /// The side on the left and on the right of a spread, when the book has it.
    pub fn left_of(&self, spread: usize) -> Option<usize> {
        (!self.single && spread > 0 && spread * 2 <= self.faces.len()).then(|| spread * 2 - 1)
    }
    pub fn right_of(&self, spread: usize) -> Option<usize> {
        let i = if self.single { spread } else { spread * 2 };
        (i < self.faces.len()).then_some(i)
    }

    /// The pages of a spread.
    pub fn pages_of(&self, spread: usize) -> Vec<usize> {
        let mut out: Vec<usize> = [self.left_of(spread), self.right_of(spread)].into_iter().flatten().filter_map(|i| self.faces[i].page).collect();
        out.dedup();
        out
    }

    /// Whether the page `p` shows now: in the present spread, or on the page of the panel view.
    pub fn at_page(&self, p: usize) -> bool {
        if self.view.on { self.page() == p } else { self.pages_of(self.book.spread()).contains(&p) }
    }

    /// The first page that shows, or the one with the present panel.
    pub fn page(&self) -> usize {
        let at = self.book.spread();
        if at == 0 {
            return 0;
        }
        let all = self.pages_of(at);
        if self.view.on && self.view.page > 0 && all.contains(&self.view.page) {
            return self.view.page;
        }
        // The back of a wide cover is the page 0 too.
        all.first().copied().filter(|&p| p != 0).unwrap_or(self.count.saturating_sub(1))
    }

    /// The numbers of the pages that show, as the user counts them.
    pub fn numbers(&self) -> String {
        let mut all = self.pages_of(self.book.spread());
        if self.view.on && all.contains(&self.view.page) {
            all = vec![self.view.page];
        }
        self.label_of(&all)
    }

    pub fn label_of(&self, pages: &[usize]) -> String {
        match pages {
            [] => String::new(),
            [a] => (a + 1).to_string(),
            [a, .., b] => format!("{}–{}", a.min(b) + 1, a.max(b) + 1),
        }
    }

    /// How far the user is in the comic, from 0 to 1.
    pub fn part(&self) -> f32 {
        let n = self.book.spreads;
        if n < 2 { 0.0 } else { self.book.spread() as f32 / (n - 1) as f32 }
    }

    /// The height of a page with the width 1. Most pages of a comic have the same form.
    fn form(&self) -> f32 {
        if self.form.get() == 0.0 {
            self.form.set(self.middle_form());
        }
        self.form.get()
    }

    fn middle_form(&self) -> f32 {
        let tall = self.sizes.iter().filter(|z| z.w > 0 && !z.is_wide()).map(|z| z.h as f32 / z.w as f32);
        let mut all: Vec<f32> = tall.collect();
        if all.is_empty() {
            // All pages are wide. Each one is two sides.
            all = self.sizes.iter().filter(|z| z.w > 0).map(|z| z.h as f32 * 2.0 / z.w as f32).collect();
        }
        if all.is_empty() {
            return 1.54;
        }
        all.sort_by(f32::total_cmp);
        all[all.len() / 2]
    }

    /// The form of the only page that shows.
    pub(crate) fn single_form(&self, spread: usize) -> f32 {
        match self.sizes.get(spread.min(self.sizes.len().saturating_sub(1))) {
            Some(z) if z.w > 0 => z.h as f32 / z.w as f32,
            _ => self.form(),
        }
    }

    /// The width of a page for the height 1.
    pub fn width_of(&self, page: usize) -> f32 {
        match self.sizes.get(page) {
            Some(z) if z.h > 0 => z.w as f32 / z.h as f32,
            _ => 1.0 / self.form(),
        }
    }

    // Where the book is

    /// How far the spine is from the middle of the window, in pages. A closed book has its only page
    /// in the middle.
    fn middle(&self, spread: usize) -> f32 {
        if self.single || self.left_of(spread).is_none() {
            -0.5
        } else if self.right_of(spread).is_none() {
            0.5
        } else {
            0.0
        }
    }

    /// Gives the strip its room below the book, or takes it back.
    pub fn make_room(&mut self, on: bool) {
        let goal = if on { 1.0 } else { 0.0 };
        // A book on its way to the shelf does not need the room any more.
        if self.lift.goal == goal || (self.fly.goal <= 0.0 && !self.follows) {
            return;
        }
        let time = self.time(RISE);
        self.lift.send(goal, time, PUSH);
        self.fresh = true;
    }

    /// The part of the window for the book, from its left side.
    pub fn room(&self) -> Place {
        let top = self.top + 18.0;
        let w = (self.w - 64.0).max(60.0);
        let below = lerp(28.0, FOOT, self.lift.at);
        Place { x: (self.w - w) * 0.5, y: top, w, h: (self.h - top - below).max(60.0) }
    }

    /// The place of the book in the window without the flight and without a view of its panels.
    pub fn rest_place(&self) -> Place {
        let mut off = self.middle(self.book.at);
        let mut form = if self.single { self.single_form(self.book.at) } else { self.book.h };
        for l in &self.book.leaves {
            let t = smoothstep(0.0, 1.0, l.t());
            off += (self.middle(l.hi) - self.middle(l.lo)) * t;
            if self.single {
                form += (self.single_form(l.hi) - self.single_form(l.lo)) * t;
            }
        }
        self.place_of(off, form)
    }

    /// The same for a book that lies still at `spread`.
    pub fn place_at(&self, spread: usize) -> Place {
        self.place_of(self.middle(spread), if self.single { self.single_form(spread) } else { self.book.h })
    }

    /// The place of pages with this form. The spine is `off` pages from the middle.
    fn place_of(&self, off: f32, form: f32) -> Place {
        let room = self.room();
        let w = (if self.single { room.w } else { room.w * 0.5 }).min(room.h / form);
        // While the size changes, the steps of whole pixels would show.
        if !self.lift.is_done() || self.book.h != self.form() {
            return Place { x: self.w * 0.5 + off * w, y: room.y + (room.h - w * form) * 0.5, w, h: w * form };
        }
        // Whole pixels keep the edges sharp.
        let px = self.scale;
        let on = |v: f32| (v * px).round() / px;
        let (pw, ph) = (on(w), on(w * form));
        Place { x: on(self.w * 0.5 + off * pw), y: on(room.y + (room.h - ph) * 0.5), w: pw, h: ph }
    }

    /// The place of the cover on the shelf.
    fn home_at(&self, rest: Place) -> Place {
        self.home.unwrap_or_else(|| {
            // There is no cover on the shelf. The book gets smaller in the middle.
            let (w, h) = (rest.w * 0.7, rest.h * 0.7);
            Place { x: (self.w - w) * 0.5, y: rest.y + (rest.h - h) * 0.5, w, h }
        })
    }

    pub fn book_place(&self) -> Place {
        let rest = self.rest_place();
        let to = self.seen_place(rest, rest);
        let q = self.fly.at;
        let f = if q >= 1.0 {
            to
        } else {
            let from = self.home_at(to);
            Place { x: lerp(from.x, to.x, q), y: lerp(from.y, to.y, q), w: lerp(from.w, to.w, q), h: lerp(from.h, to.h, q) }
        };
        let out = self.lens.place(f, self.w * 0.5, self.h * 0.5);
        if self.lens.is_whole() || !self.lens.is_still() || q < 1.0 || self.view.away {
            return out;
        }
        // Whole pixels keep the edges sharp at rest.
        let on = |v: f32| (v * self.scale).round() / self.scale;
        Place { x: on(out.x), y: on(out.y), w: on(out.w), h: on(out.h) }
    }

    // Time

    /// Whether the picture of the page is there, or cannot be.
    fn has(&self, page: usize) -> bool {
        matches!(self.sheets.get(&page), Some(Sheet::Ready(_) | Sheet::Bad))
    }

    /// Whether all pages of a spread are there.
    pub(crate) fn has_spread(&self, spread: usize) -> bool {
        self.pages_of(spread).iter().all(|&p| self.has(p))
    }

    /// Moves all that moves for `dt` seconds, to the time `now`. True while something moves. `ready`
    /// tells that the card can draw.
    pub fn step(&mut self, mut dt: f32, now: f64, ready: bool) -> bool {
        if self.show == Stand::Off {
            return false;
        }
        if self.show == Stand::Wait {
            if !self.go || !ready || !self.has(0) {
                return false;
            }
            self.show = Stand::On;
            self.book.h = self.form();
            self.book.still = self.still;
            let (time, push) = if self.follows { (FOLLOW, 1.0) } else { (OPEN, 1.5) };
            let time = self.time(time);
            self.fly.send(1.0, time, push);
            self.turn = now;
            dt = 0.0;
        }
        let was_open = self.fly.at >= 1.0;
        self.fly.step(dt);
        if self.follows && self.fly.is_done() && self.fly.at >= 1.0 {
            self.follows = false;
            self.fresh = true;
        }
        self.since += dt;
        let lifts = !self.lift.is_done() || !self.foot.is_done();
        self.lift.step(dt);
        self.foot.step(dt);
        let mut hangs = false;
        let still = self.still;
        for (p, r) in &mut self.ribbons {
            let goal = if self.marks.contains(p) { 1.0 } else { 0.0 };
            if still {
                *r = Spring::rest(goal);
            }
            hangs |= r.go(goal, RELEASE * 0.8, 0.002, dt);
        }
        self.follow_hand(dt);
        let mut moves = self.move_pages(dt);
        if lifts || hangs {
            self.fresh = true;
            moves = true;
        }
        if self.step_view(dt) {
            self.fresh = true;
            moves = true;
        }
        if self.step_lens(dt) {
            self.fresh = true;
            moves = true;
        }
        if self.fly.goal <= 0.0 && self.fly.is_done() && self.book.leaves.is_empty() {
            self.leave();
            self.fresh = true;
            return false;
        }
        // The time goes on until a press is not a part of the click that opened the book.
        let flies = !self.fly.is_done() || self.since < DOUBLE;
        if flies || !was_open {
            self.fresh = true;
        }
        moves || flies
    }

    fn move_pages(&mut self, dt: f32) -> bool {
        // The picture without the last leaf is new too.
        let had = !self.book.leaves.is_empty();
        let mut moves = self.book.step(dt);
        if self.book.spread() != 0 {
            self.seen = true;
        }
        // The new order of the sides can need other pages.
        if self.sized && self.take_sizes() {
            moves = true;
        }
        let form = self.form();
        if self.book.h != form {
            self.book.h = if (self.book.h - form).abs() < 0.001 { form } else { form + (self.book.h - form) * (-14.0 * dt).exp() };
            moves = true;
        }
        // The book opens where the user has stopped, when its pages are there.
        if self.start > 0 && self.fly.goal > 0.0 && self.known {
            let to = self.spread_of(self.start);
            if to == 0 {
                self.start = 0;
            } else if self.fly.at > 0.45 && self.has_spread(to) {
                self.view.page = self.start;
                if self.view.on {
                    self.view.panel = 0;
                }
                self.start = 0;
                self.book.jump(to, TURN);
                moves = true;
            }
        }
        for s in self.sheets.values_mut() {
            if let Sheet::Ready(p) = s
                && p.age < APPEAR
            {
                p.age += dt;
                moves = true;
            }
        }
        if moves || had {
            self.fresh = true;
        }
        moves
    }

    /// Asks for the pages that show soon and lets the others go.
    pub fn need(&mut self) {
        if self.count == 0 {
            return;
        }
        let now = self.book.spread();
        let mut spreads = vec![now];
        if self.start > 0 {
            spreads.push(self.spread_of(self.start));
        }
        spreads.extend(self.book.leaves.iter().flat_map(|l| [l.lo, l.hi]));
        spreads.extend(self.view.beside.iter().map(|b| b.spread));
        spreads.extend(self.hint.or(self.goes_to()).map(|p| self.spread_of(p)));
        spreads.extend([now + 1, now.saturating_sub(1), now + 2]);
        let mut want: Vec<usize> = Vec::new();
        // The way back to the shelf needs the cover.
        for p in spreads.into_iter().flat_map(|k| self.pages_of(k)).chain([0]) {
            if !want.contains(&p) {
                want.push(p);
            }
        }
        for &p in &want {
            if self.asked >= READS {
                break;
            }
            let again = self.redo.contains(&p);
            let rough = matches!(self.sheets.get(&p), Some(Sheet::Ready(s)) if s.rough);
            if self.sheets.contains_key(&p) && !again && !rough {
                continue;
            }
            if again {
                self.redo.retain(|&x| x != p);
            }
            match self.sheets.get_mut(&p) {
                Some(Sheet::Ready(s)) => s.rough = false,
                _ => _ = self.sheets.insert(p, Sheet::Asked),
            }
            self.asked += 1;
            self.reads.push(Read::Page { n: p, finds: !self.panels.contains_key(&p) });
        }
        self.sheets.retain(|p, s| want.contains(p) || matches!(s, Sheet::Asked));
        self.redo.retain(|p| self.sheets.contains_key(p));
    }

    /// Whether no thread works for this comic.
    pub fn is_quiet(&self) -> bool {
        self.asked == 0 && self.reads.is_empty()
    }

    /// Whether the pages that show are there, for tests and pictures.
    pub fn is_ready(&self) -> bool {
        self.known && !self.has_start() && self.has_spread(self.book.spread()) && self.asked == 0
    }

    // How it looks

    /// How the side `i` shows.
    fn shown(&self, i: Option<usize>, right: bool, form: f32) -> Shown {
        let mut out = Shown { right, ..Shown::default() };
        let Some(at) = i else { return out };
        let face = self.faces[at];
        // The two sides of the cover do not go down into a spine.
        if self.single || at == 0 || at + 1 == self.faces.len() && !right {
            out.crease = 0.3;
        }
        out.crease *= 1.0 - self.flat();
        let Some(page) = face.page else { return out };
        out.ribbon = self.ribbons.get(&page).map_or(0.0, |r| r.at.max(0.0)) * if face.part == Part::Left { 0.0 } else { 1.0 };
        let Some(Sheet::Ready(p)) = self.sheets.get(&page) else { return out };
        let part = if self.backwards { swapped(face.part) } else { face.part };
        let half = |part: Part| (if part == Part::Right { 0.5 } else { 0.0 }, if part == Part::Left { 0.5 } else { 1.0 });
        let mut uv = fit(p.size, part, form, self.single);
        (out.lo, out.hi) = half(part);
        let q = smoothstep(0.55, 1.0, self.fly.at);
        if at == 0 && q < 1.0 {
            // The cover on the shelf shows the right part of a wide cover, so the flight starts there.
            let from = fit(p.size, face.part, form, true);
            for (a, b) in uv.iter_mut().zip(from) {
                *a = lerp(b, *a, q);
            }
            let (lo, hi) = half(face.part);
            (out.lo, out.hi) = (lerp(lo, out.lo, q), lerp(hi, out.hi, q));
        }
        out.picture = p.texture.clone();
        [out.x, out.y, out.w, out.h] = uv;
        // The paper around a picture gets its colour. Before the picture comes, it is white.
        if p.age >= APPEAR {
            out.paper = p.paper;
        }
        out.mix = if at == 0 && self.fly.at < 1.0 { 1.0 } else { smoothstep(0.0, APPEAR, p.age) };
        out
    }

    /// The back of a single page. It has no picture of its own, so the one of its front comes through.
    fn behind(&self, spread: usize, form: f32) -> Shown {
        let mut out = self.shown(self.right_of(spread), true, form);
        out.mix *= THROUGH;
        out.paper = PAPER;
        out.ribbon = 0.0;
        out
    }

    /// The picture of the book for the card.
    pub fn stage(&self) -> Stage {
        let f = self.book_place();
        let (px, q) = (self.scale, self.fly.at);
        let form = f.h / f.w;
        let b = &self.book;
        let (left, right) = (self.left_of(b.at), self.right_of(b.end()));
        let mut turned = b.at as f32;
        let mut leaves = Vec::with_capacity(b.leaves.len());
        for l in &b.leaves {
            let k = l.fold(form);
            turned += (l.hi - l.lo) as f32 * smoothstep(0.0, 1.0, l.t());
            leaves.push(Roll {
                fold: Fold { x: k.x, y: k.y, c: k.c * f.w * px, r: k.r * f.w * px },
                right: l.right,
                on_right: self.shown(self.right_of(l.lo), true, form),
                on_left: if self.single { self.behind(l.lo, form) } else { self.shown(self.left_of(l.hi), false, form) },
            });
        }
        let all = (b.spreads - 1) as f32;
        let up = (PI * q).sin();
        let (open, dim, rim) = self.open_part(f);
        Stage {
            spine: f.x * px,
            top: f.y * px,
            page_w: f.w * px,
            page_h: f.h * px,
            tilt: up * 0.20,
            axis: (f.x + f.w * 0.5) * px,
            radius: lerp(2.0, 1.0, q) * px,
            to_left: if left.is_some() { 1.0 } else { 0.0 },
            to_right: if right.is_some() { 1.0 } else { 0.0 },
            thick_left: if left.is_some() { thickness(turned) * px * q } else { 0.0 },
            thick_right: if right.is_some() { lerp(self.thick, thickness(all - turned), q) * px } else { 0.0 },
            shadow: smoothstep(0.0, 0.2, q),
            height: up,
            brim: if self.single { BRIM } else { 0.0 },
            open: open.map(|v| v * px),
            dim,
            rim,
            back: self.backwards,
            tag: crate::press::Tag::default(),
            gloss: if self.follows { 0.0 } else { 1.0 - smoothstep(0.0, 0.35, q) },
            left: left.map(|_| self.shown(left, false, form)),
            right: right.map(|_| self.shown(right, true, form)),
            leaves,
        }
    }

    /// The pages beside the present ones, for the card.
    pub fn stages_beside(&self) -> Vec<Stage> {
        if self.view.beside.is_empty() || self.fly.at < 1.0 {
            return Vec::new();
        }
        let px = self.scale;
        let rest = self.rest_place();
        let base = Stage { leaves: Vec::new(), left: None, right: None, ..self.stage() };
        let one = |b: &crate::view::Beside| {
            let g = self.place_at(b.spread);
            let f = self.seen_place(rest, Place { x: g.x + b.shift, ..g });
            let form = f.h / f.w;
            let (left, right) = (self.left_of(b.spread), self.right_of(b.spread));
            Stage {
                spine: f.x * px,
                top: f.y * px,
                page_w: f.w * px,
                page_h: f.h * px,
                to_left: if left.is_some() { 1.0 } else { 0.0 },
                to_right: if right.is_some() { 1.0 } else { 0.0 },
                thick_left: 0.0,
                thick_right: 0.0,
                left: left.map(|_| self.shown(left, false, form)),
                right: right.map(|_| self.shown(right, true, form)),
                dim: self.hides(b.spread),
                rim: 0.0,
                ..base.clone()
            }
        };
        self.view.beside.iter().map(one).collect()
    }

    // Closing

    /// Closes the book and puts it back on the shelf. `home` is its place there.
    pub fn close(&mut self, home: Option<Place>) {
        if self.show == Stand::Wait {
            self.leave();
        }
        if self.show != Stand::On || self.fly.goal <= 0.0 {
            return;
        }
        // A page in the hand is not turned yet.
        if self.book.is_held() {
            self.book.drop(crate::turn::Drop::Back);
        }
        self.home = self.home_place(home);
        self.zoom_out();
        self.view.on = false;
        (self.hand, self.swipe, self.start) = (None, None, 0);
        let time = self.time(CLOSE);
        self.book.jump(0, time);
        self.fly.send(0.0, time, 0.4);
        self.fresh = true;
    }

    /// Whether the user is at the last pages.
    pub fn at_end(&self) -> bool {
        self.book.spreads > 1 && self.book.spread() + 1 == self.book.spreads
    }

    /// Changes the direction of the open book. The page stays where it is. The panels of all pages are
    /// found again for the new direction.
    pub fn flip_direction(&mut self) {
        if self.show == Stand::Off {
            return;
        }
        // A held page goes first.
        self.let_go();
        self.backwards = !self.backwards;
        // The cover on the shelf keeps its place, which is the other side of the mirror now.
        self.home = self.home.map(|h| Place { x: self.w - h.x - h.w, ..h });
        self.fresh = true;
        self.panels.clear();
        if self.view.on {
            self.view.panel = 0;
            self.view.jumps = true;
        }
        self.redo = self.sheets.keys().copied().collect();
    }

    /// Puts a bookmark on the present page or takes it away.
    pub fn flip_mark(&mut self) {
        if self.show != Stand::On || self.count == 0 {
            return;
        }
        let here: Vec<usize> = self.marks.iter().copied().filter(|&m| self.at_page(m)).collect();
        if here.is_empty() {
            // The ribbon hangs at the outer side of the right page, when there is one.
            let all = self.pages_of(self.book.spread());
            let page = if self.view.on { self.page() } else { all.last().copied().unwrap_or(0) };
            self.marks.insert(page);
            self.ribbons.entry(page).or_default();
        }
        for m in here {
            self.marks.remove(&m);
        }
        self.fresh = true;
    }

    pub fn has_mark(&self) -> bool {
        self.marks.iter().any(|&m| self.at_page(m))
    }

    /// How much the ground of the reader hides the library.
    pub fn cover_up(&self) -> f32 {
        if self.follows {
            1.0
        } else if self.show == Stand::On {
            smoothstep(0.0, 0.65, self.fly.at)
        } else {
            0.0
        }
    }
}

/// Where a picture starts in its page and how much of it shows. `fill` cuts the picture and keeps its
/// right side, as the covers on the shelf do. Without it the whole picture shows.
pub fn fit(pic: Size, part: Part, form: f32, fill: bool) -> [f32; 4] {
    let w = if part == Part::Whole { pic.w as f32 } else { pic.w as f32 * 0.5 };
    if w <= 0.0 {
        return [0.0, 0.0, 1.0, 1.0];
    }
    let own = pic.h as f32 / w;
    let (mut x, mut y, mut sx, mut sy) = (0.0, 0.0, 1.0, 1.0);
    if fill {
        if own < form { sx = own / form } else { sy = form / own }
        x = 1.0 - sx;
        y = (1.0 - sy) * 0.5;
    } else if (own / form - 1.0).abs() > 0.05 {
        // The empty part is paper. The two halves of a wide picture stay together.
        if own < form { sy = form / own } else { sx = own / form }
        y = (1.0 - sy) * 0.5;
        x = match part {
            Part::Whole => (1.0 - sx) * 0.5,
            Part::Left => 1.0 - sx,
            Part::Right => 0.0,
        };
    }
    match part {
        Part::Whole => [x, y, sx, sy],
        Part::Left => [x * 0.5, y, sx * 0.5, sy],
        Part::Right => [0.5 + x * 0.5, y, sx * 0.5, sy],
    }
}

/// Which half of a wide picture a side shows. A book from right to left is the mirror of the model, so
/// each side of the model takes the other half of the picture.
fn swapped(p: Part) -> Part {
    match p {
        Part::Left => Part::Right,
        Part::Right => Part::Left,
        Part::Whole => Part::Whole,
    }
}

/// The thickness of `n` leaves in points.
pub fn thickness(n: f32) -> f32 {
    if n > 0.0 { (1.0 + n * 0.22).min(7.0) } else { 0.0 }
}
