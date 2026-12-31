//! The app: it gives what the user does to the shelf and to the reader, orders the work of the
//! threads, and shows the picture that comes out of it.

use crate::archive::Archive;
use crate::chrome::{self, Display, Key, TOOLBAR, Ticker};
use crate::covers::{self, Cover};
use crate::hands::{self, Hands};
use crate::motion::{Clock, Glide, Motions, Spring, smoothstep};
use crate::objc::{Id, NIL, class, pool, send};
use crate::panels::panels;
use crate::picture::{self, Picture};
use crate::press::{Frame, Gpu, Pill, Press, Stage, Tag};
use crate::reader::{Pic, Place, Read, Reader, Stand, Ways};
use crate::sel;
use crate::sheet::Sheet;
use crate::shelf::{About, Pile, Shelves};
use crate::store::{self, Comic, Record, Store};
use crate::strip::{SMALL, Scrub, Strip};
use coffee::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How many covers and small pages the threads read at the same time, and how many covers stay.
const COVERS: usize = 6;
const THUMBS: usize = 2;
const KEEP: usize = 240;
/// The time in which a book that is read goes off the table, in seconds.
const PART: f32 = 0.42;

pub struct App {
    pub dir: PathBuf,
    pub store: Store,
    pub comics: Vec<Comic>,
    titles: HashMap<PathBuf, String>,
    pub query: String,
    /// The series whose pile is open, and how far the shelves had rolled before.
    pub pile: Option<String>,
    rolled: f32,
    /// Whether the folders have been read.
    pub scanned: bool,
    pub shelves: Shelves,
    pub reader: Reader,
    pub strip: Strip,
    /// The files of the open comic, for the reader with this number.
    archive: Option<(u64, Arc<Archive>)>,
    /// Books that go off the table while the next one comes, and books that still fly back to the shelf
    /// while somebody takes another one.
    parting: Vec<(Stage, Glide)>,
    landing: Vec<Reader>,
    pub loading: HashSet<PathBuf>,
    /// The covers that threads read while the system makes the window.
    early: Option<Receiver<(PathBuf, Cover)>>,

    gpu: Option<Gpu>,
    press: Option<Press>,
    sheet: Option<Sheet>,
    /// The picture that the display has.
    drawn: Option<Frame>,

    pub clock: Clock,
    pub now: f64,
    pub dt: f32,
    pub moves: bool,
    /// The user has asked the system for less motion.
    pub still: bool,
    pub motions: Motions,
    pub size: Size,
    pub scale: f32,
    /// Whether the window fills the display.
    pub full: bool,

    // The toolbar
    pub brushed: Option<Pixels>,
    pub awake: f32,
    pub ticker: Ticker,
    /// The handle on the track of the display, and how far it still is from a hand that took it.
    pub handle: Spring,
    pub slide: Spring,
    /// How far the hand is from the middle of the handle, in points, and what it does with it.
    grip: f32,
    pub scrub: Option<Scrub>,
    /// How long the hand points at the same page.
    points: f32,
    /// Where the pointer is on the track: from 0 to 1, and in the window. How long it is there, and the
    /// page that it points at.
    pub over_track: Option<(f32, f32)>,
    rests: f32,
    peek: Option<Scrub>,
    pub over: Option<Key>,
    pub pushed: Option<Key>,
    pub acted: f64,
    pub on_bar: bool,
    pub wants_bar: bool,
    /// The lower edge of the toolbar.
    pub bar: f32,
    pub searches: bool,
    pub over_invite: bool,
    pub press_invite: bool,
    /// The knob beside the shelves: whether the pointer is on it, where a hand has it, and how it
    /// looks now. The place of the button in an empty library.
    over_knob: bool,
    knob: Option<f32>,
    pub pills: Vec<Pill>,

    save: Option<Timer>,
    /// A file to open when it is on the shelf.
    pending: Option<PathBuf>,
}

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {
    fn CACurrentMediaTime() -> f64;
}

/// The graphics card and its programs. A thread makes them while the app starts.
static EARLY: Mutex<Option<std::thread::JoinHandle<Option<Press>>>> = Mutex::new(None);

/// Starts the work that the first picture waits for.
pub fn warm_up() {
    *EARLY.lock().unwrap() = Some(std::thread::spawn(|| Press::new(Gpu::new()?)));
}

impl App {
    pub fn new(dir: PathBuf, press: Option<Press>) -> App {
        let store = Store::load(&dir);
        let mut app = App {
            comics: store::sorted(store.shelf.iter().cloned()),
            titles: HashMap::new(),
            query: String::new(),
            pile: None,
            rolled: 0.0,
            scanned: false,
            shelves: Shelves::new(store.high),
            reader: Reader::default(),
            strip: Strip::default(),
            archive: None,
            parting: Vec::new(),
            landing: Vec::new(),
            loading: HashSet::new(),
            early: None,
            gpu: press.as_ref().map(|p| p.gpu.clone()),
            press,
            sheet: None,
            drawn: None,
            clock: Clock::default(),
            now: 0.0,
            dt: 0.0,
            moves: false,
            still: reduce_motion(),
            motions: Motions::default(),
            size: size(0.0, 0.0),
            scale: 1.0,
            full: false,
            brushed: None,
            awake: 1.0,
            ticker: Ticker::default(),
            handle: Spring::default(),
            slide: Spring::default(),
            grip: 0.0,
            scrub: None,
            points: 0.0,
            over_track: None,
            rests: 0.0,
            peek: None,
            over: None,
            pushed: None,
            acted: 0.0,
            on_bar: false,
            wants_bar: false,
            bar: TOOLBAR,
            searches: false,
            over_invite: false,
            press_invite: false,
            over_knob: false,
            knob: None,
            pills: Vec::new(),
            save: None,
            pending: None,
            store,
            dir,
        };
        app.name_all();
        app.filter();
        app
    }

    // The library

    pub fn scan(&mut self, cx: &mut Cx) {
        let (sources, hidden) = (self.store.sources.clone(), self.store.hidden.clone());
        cx.spawn(&cx.entity(), move || store::scan(&sources, &hidden), |this: &mut App, comics, cx| {
            this.scanned = true;
            if this.store.note(&comics, store::now()) {
                this.changed(cx);
            }
            if this.comics != comics {
                this.comics = comics;
                this.name_all();
                this.store.shelf = this.comics.iter().map(|c| c.path.clone()).collect();
                this.filter();
                this.changed(cx);
            }
            if let Some(path) = this.pending.take() {
                this.open(path, cx);
            }
        });
    }

    fn name_all(&mut self) {
        self.titles = self.comics.iter().map(|c| (c.path.clone(), c.title.clone())).collect();
    }

    /// Puts the comics on the shelf that the user wants to see. The comics of a series lie on one pile, until
    /// somebody opens it or searches.
    fn filter(&mut self) {
        self.show(None);
    }

    /// The same, and the shelves go to `roll`.
    fn show(&mut self, roll: Option<f32>) {
        let words: Vec<String> = self.query.to_lowercase().split_whitespace().map(String::from).collect();
        let now = store::now();
        let mut groups: Vec<(String, Vec<&Comic>)> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for c in &self.comics {
            let name = store::series(&c.title);
            let i = *at.entry(name.to_lowercase()).or_insert_with(|| {
                groups.push((name.to_string(), Vec::new()));
                groups.len() - 1
            });
            groups[i].1.push(c);
        }
        // A pile can lose its comics.
        self.pile = self.pile.take().filter(|p| groups.iter().any(|(name, all)| name == p && all.len() > 1));
        let (mut order, mut piles) = (Vec::new(), Vec::new());
        let paths = |all: &[&Comic]| all.iter().map(|c| c.path.clone()).collect::<Vec<_>>();
        let mut many = self.comics.len();
        if !words.is_empty() {
            let fits = |c: &Comic| {
                let title = c.title.to_lowercase();
                words.iter().all(|w| title.contains(w.as_str()))
            };
            order = self.comics.iter().filter(|c| fits(c)).map(|c| c.path.clone()).collect();
        } else if let Some((_, all)) = self.pile.as_ref().and_then(|p| groups.iter().find(|g| g.0 == *p)) {
            order = paths(all);
            many = order.len();
        } else if self.store.loose {
            order = paths(&self.comics.iter().collect::<Vec<_>>());
        } else {
            for (name, all) in &groups {
                let of = |c: &&&Comic| self.store.records.get(&c.path);
                // On top is the one that somebody reads, or the next one to read.
                let front = all.iter().find(|c| of(c).is_some_and(Record::is_started)).or(all.iter().find(|c| of(c).is_none_or(|r| !r.read))).unwrap_or(&all[0]);
                order.push(front.path.clone());
                if all.len() > 1 {
                    let new = all.iter().any(|c| self.store.is_new(&c.path, now));
                    piles.push(Pile { name: name.clone(), front: front.path.clone(), all: paths(all), new });
                }
            }
            many = order.len();
        }
        let same = order == self.shelves.order() && piles.iter().all(|p| self.shelves.pile(&p.front) == Some(p)) && piles.len() == self.shelves.piles();
        if !same || roll.is_some() {
            self.shelves.arrange(order, piles, many, roll);
        }
    }

    /// Takes the comics of a pile apart on the shelf.
    pub fn open_pile(&mut self, name: String) {
        (self.pile, self.rolled) = (Some(name), self.shelves.roll.at);
        self.shelves.press = None;
        self.query.clear();
        self.show(Some(0.0));
    }

    /// Puts them on their pile again. False when none is open.
    fn leave_pile(&mut self) -> bool {
        if self.pile.take().is_none() {
            return false;
        }
        self.query.clear();
        self.show(Some(self.rolled));
        true
    }

    pub fn set_query(&mut self, query: String) {
        if self.query != query {
            let began = self.query.is_empty() != query.is_empty();
            self.query = query;
            // The first letter takes the piles apart, so all covers start from the top.
            if began { self.show(Some(0.0)) } else { self.filter() }
            self.shelves.roll.go(0.0);
        }
    }

    pub fn add(&mut self, paths: Vec<PathBuf>, cx: &mut Cx) {
        self.store.add(paths.into_iter().filter(|p| p.is_dir() || store::is_comic(p)));
        self.changed(cx);
        self.scan(cx);
    }

    pub fn pick(&mut self, cx: &mut Cx) {
        let panel = OpenPanel::any().multiple().prompt("Add").types(&["cbz", "cbr", "cb7", "cbt"]);
        cx.open_panel(panel, &cx.entity(), |this: &mut App, e, cx| this.add(e.paths.iter().cloned().collect(), cx));
    }

    pub fn open_chosen(&mut self, cx: &mut Cx) {
        if let Some(path) = self.shelves.order().get(self.shelves.keys.unwrap_or(0)).cloned() {
            self.take(path, cx);
        }
    }

    /// Opens what stands at the place of this comic: its pile, or the comic.
    fn take(&mut self, path: PathBuf, cx: &mut Cx) {
        match self.shelves.pile(&path).map(|p| p.name.clone()) {
            Some(name) => self.open_pile(name),
            None => self.open(path, cx),
        }
    }

    fn title_of(&self, path: &Path) -> String {
        self.titles.get(path).cloned().unwrap_or_else(|| store::title(path))
    }

    fn menu(&mut self, path: PathBuf, cx: &mut Cx) {
        if let Some(name) = self.shelves.pile(&path).map(|p| p.name.clone()) {
            return cx.context_menu(Menu::new("").action("Open", move |this: &mut App, _, _| this.open_pile(name.clone())));
        }
        let read = self.store.records.get(&path).is_some_and(|r| r.read);
        let (a, b, c, d) = (path.clone(), path.clone(), path.clone(), path);
        cx.context_menu(
            Menu::new("")
                .action("Open", move |this: &mut App, _, cx| this.open(a.clone(), cx))
                .action(if read { "Mark as Unread" } else { "Mark as Read" }, move |this: &mut App, _, cx| {
                    let r = this.store.records.entry(b.clone()).or_default();
                    (r.read, r.page, r.part) = (!read, 0, 0.0);
                    this.filter();
                    this.changed(cx);
                })
                .separator()
                .action("Show in Finder", move |_: &mut App, _, _| {
                    let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(&c).spawn();
                })
                .action("Remove from Library", move |this: &mut App, _, cx| {
                    this.store.remove(&d);
                    this.changed(cx);
                    this.scan(cx);
                }),
        );
    }

    // Opening and closing

    fn ways(&self, path: &Path) -> Ways {
        let back = self.store.records.get(path).is_some_and(|r| r.back);
        Ways { single: self.store.single, backwards: back, panels: self.store.panels, strip: self.store.strip }
    }

    /// Where the user stopped, the bookmarks, and the cover from the shelf.
    fn known(&self, path: &Path) -> (usize, std::collections::BTreeSet<usize>, Option<Pic>) {
        let r = self.store.records.get(path).cloned().unwrap_or_default();
        let cover = self.shelves.covers.get(path).cloned().flatten();
        let pic = cover.map(|c| Pic { texture: c.texture, size: c.size, paper: c.paper, age: 1.0, rough: true });
        // A finished comic starts over.
        (if r.read { 0 } else { r.page }, r.marks, pic)
    }

    /// Whether the book of this comic still flies back to the shelf.
    fn lands(&self, path: &Path) -> bool {
        self.landing.iter().any(|r| r.path == *path)
    }

    /// How much of the shelf the table hides.
    fn up(&self) -> f32 {
        self.landing.iter().map(Reader::cover_up).fold(self.reader.cover_up(), f32::max)
    }

    /// Starts to read a comic while the button is still down on its cover.
    fn touch(&mut self, path: &Path) {
        let r = &self.reader;
        // The book on its way back to this place can turn around later.
        if r.is_open() || r.show != Stand::Off && r.path == *path || self.lands(path) {
            return;
        }
        if r.show == Stand::On {
            // Another book is on its way back. It goes on alone.
            let next = r.after();
            self.landing.push(std::mem::replace(&mut self.reader, next));
        }
        let (start, marks, cover) = self.known(path);
        self.reader.touch(path, self.ways(path), start, marks, cover);
        self.stop_archive();
    }

    fn stop_archive(&mut self) {
        if let Some((_, a)) = self.archive.take() {
            a.stop();
        }
        self.strip.forget();
    }

    pub fn open(&mut self, path: PathBuf, cx: &mut Cx) {
        cx.blur();
        if self.reader.is_open() {
            if self.reader.path != path {
                self.follow(path, cx);
            }
            return;
        }
        if self.lands(&path) {
            return;
        }
        // A book that is on its way back turns around.
        if self.reader.path == path && self.reader.back_open() {
            self.fit_menus(cx);
            return;
        }
        self.heed_motion();
        self.touch(&path);
        let home = self.shelves.home(&path).unwrap_or_else(|| self.beside(false));
        self.reader.open(Some(home), self.shelves.thick(&path));
        self.shelves.keys = None;
        self.shelves.press = None;
        self.fit_menus(cx);
    }

    /// A place outside of the window: below it, or at the side where the next pages are.
    fn beside(&self, next: bool) -> Place {
        let f = self.reader.rest_place();
        let r = &self.reader;
        if next { Place { x: if r.backwards { -f.w - 60.0 } else { r.w + 60.0 }, ..f } } else { Place { x: (r.w - f.w) / 2.0, y: r.h + 50.0, ..f } }
    }

    /// Opens another comic while one is on the table. The old one goes away to the side.
    fn follow(&mut self, path: PathBuf, cx: &mut Cx) {
        self.keep_place(cx);
        if self.reader.show == Stand::On && !self.still {
            let mut way = Glide::default();
            way.send(1.0, PART, 0.6);
            let stage = Stage { leaves: Vec::new(), dim: 0.0, rim: 0.0, ..self.reader.stage() };
            self.parting.push((stage, way));
        }
        let (start, marks, cover) = self.known(&path);
        self.reader.follow(&path, self.ways(&path), start, marks, cover);
        self.stop_archive();
        self.reader.home = Some(self.beside(true)).map(|p| if self.reader.backwards { Place { x: self.reader.w - p.x - p.w, ..p } } else { p });
        self.reader.thick = 3.0;
        self.fit_menus(cx);
    }

    /// Whether the user wants less motion can change at any time. A test says it on its own.
    fn heed_motion(&mut self) {
        if self.clock.fixed.is_none() {
            self.still = reduce_motion();
        }
        self.reader.still = self.still;
    }

    /// With pages from right to left, the left arrow of the Go menu goes on.
    fn fit_menus(&self, cx: &mut Cx) {
        let back = self.reader.is_open() && self.reader.backwards;
        if BACK.swap(back, Ordering::Relaxed) != back {
            cx.menus_from(&cx.entity::<App>(), menus);
        }
    }

    /// The comic after the open one on the shelf.
    fn next_comic(&mut self, cx: &mut Cx) {
        // In a search it is the next one there. Else a pile can be closed, but its comics have an order.
        let all: Vec<&PathBuf> = if self.query.is_empty() { self.comics.iter().map(|c| &c.path).collect() } else { self.shelves.order().iter().collect() };
        let next = all.iter().position(|p| **p == self.reader.path).and_then(|n| all.get(n + 1)).map(|p| p.to_path_buf());
        if let Some(path) = next.filter(|_| self.reader.is_open()) {
            self.follow(path, cx);
        }
    }

    pub fn close(&mut self, cx: &mut Cx) {
        if !self.reader.is_open() {
            return;
        }
        self.keep_place(cx);
        let path = self.reader.path.clone();
        if self.reader.count > 0 && !self.store.records.contains_key(&path) {
            // Somebody has opened it, so it is not new any more.
            self.put_record(Record { marks: self.reader.marks.clone(), back: self.reader.backwards, ..Record::default() }, cx);
        }
        // The front of a pile can be another one now.
        self.filter();
        if self.shelves.home(&path).is_none()
            && let Some(n) = self.shelves.place_of(&path)
        {
            // Nobody sees the shelf now, so it can be anywhere.
            self.shelves.reveal(n);
            let to = self.shelves.roll.end();
            self.shelves.roll.jump(to);
        }
        let home = self.shelves.home(&path).unwrap_or_else(|| self.beside(false));
        self.reader.close(Some(home));
        self.shelves.pointer = None;
        (self.scrub, self.over_track) = (None, None);
        self.wants_bar = false;
        self.fit_menus(cx);
        cx.blur();
    }

    /// Closes the book, or the pile when no book is open.
    fn leave(&mut self, cx: &mut Cx) {
        if self.reader.is_open() {
            self.close(cx);
        } else {
            self.leave_pile();
        }
    }

    /// The way back: from the zoom to the whole book, from the panels to the pages, and then to the
    /// shelf.
    fn back(&mut self, cx: &mut Cx) {
        if !self.reader.back_to_whole() && !self.reader.leave_panels() {
            self.close(cx);
        }
        self.keep_ways(cx);
    }

    /// A comic that cannot be read.
    fn refuse(&mut self, id: u64, cx: &mut Cx) {
        if !self.reader.wants(id) {
            return;
        }
        let title = format!("“{}” can’t be opened", self.title_of(&self.reader.path));
        if self.reader.show == Stand::On { self.close(cx) } else { self.reader.leave() }
        cx.alert(Alert::new(&title).button("OK"), &cx.entity(), |_: &mut App, _, _| {});
    }

    /// Keeps the place in the comic, so that the end of the app loses nothing.
    fn keep_place(&mut self, cx: &mut Cx) {
        let r = &self.reader;
        if r.show != Stand::On || !r.is_open() || r.has_start() || !r.seen || r.count == 0 || r.book.is_held() {
            return;
        }
        let new = Record { page: r.page(), part: r.part(), read: r.at_end(), marks: r.marks.clone(), back: r.backwards };
        self.put_record(new, cx);
    }

    fn put_record(&mut self, new: Record, cx: &mut Cx) {
        if self.store.records.get(&self.reader.path) != Some(&new) {
            self.store.records.insert(self.reader.path.clone(), new);
            self.changed(cx);
        }
    }

    /// Keeps how the user reads.
    fn keep_ways(&mut self, cx: &mut Cx) {
        let (single, panels) = (self.reader.single, self.reader.view.on);
        if self.reader.is_open() && (self.store.single, self.store.panels) != (single, panels) {
            (self.store.single, self.store.panels) = (single, panels);
            self.changed(cx);
        }
    }

    pub fn changed(&mut self, cx: &mut Cx) {
        self.save = Some(cx.after(Duration::from_millis(400), &cx.entity(), |this: &mut App, cx| {
            let (store, dir) = (this.store.clone(), this.dir.clone());
            cx.spawn(&cx.entity(), move || store.save(&dir), |_: &mut App, result, _| {
                if let Err(e) = result {
                    eprintln!("the library is not saved: {e}");
                }
            });
        }));
    }

    // What the user does

    /// The time of the event that comes now.
    fn time(&self, cx: &Cx) -> f64 {
        let e: Id = cx.current_event();
        if self.clock.fixed.is_some() {
            self.now
        } else if e == NIL {
            unsafe { CACurrentMediaTime() }
        } else {
            unsafe { send(e, sel!("timestamp"), ()) }
        }
    }

    fn hand(&mut self, h: Hands, cx: &mut Cx) {
        self.reader.hands(h);
        self.keep_ways(cx);
    }

    pub fn turn(&mut self, on: bool, cx: &mut Cx) {
        let time = self.time(cx);
        self.hand(Hands::Turn { on, time }, cx);
    }

    pub fn go(&mut self, page: usize, cx: &mut Cx) {
        let time = self.time(cx);
        self.hand(Hands::Go { page, time }, cx);
    }

    pub fn end(&mut self, last: bool, cx: &mut Cx) {
        let time = self.time(cx);
        self.hand(Hands::End { last, time }, cx);
    }

    /// One page or two, as whole pages.
    fn set_single(&mut self, single: bool, cx: &mut Cx) {
        self.reader.leave_panels();
        if self.reader.is_open() {
            if self.reader.single != single {
                self.hand(Hands::Single, cx);
            }
            self.keep_ways(cx);
        } else {
            (self.store.single, self.store.panels) = (single, false);
            self.changed(cx);
        }
    }

    fn flip_panels(&mut self, cx: &mut Cx) {
        if self.reader.is_open() {
            self.hand(Hands::Panels, cx);
        } else {
            self.store.panels = !self.store.panels;
            self.changed(cx);
        }
    }

    pub fn flip_mark(&mut self, cx: &mut Cx) {
        self.reader.flip_mark();
        let mut r = self.store.records.get(&self.reader.path).cloned().unwrap_or_default();
        r.marks = self.reader.marks.clone();
        self.put_record(r, cx);
    }

    /// To the next or the previous bookmark.
    fn go_mark(&mut self, on: bool, cx: &mut Cx) {
        let here = self.reader.pages_of(self.reader.book.spread());
        let (lo, hi) = (here.iter().min().copied().unwrap_or(0), here.iter().max().copied().unwrap_or(0));
        let marks = &self.reader.marks;
        let to = if on { marks.range(hi + 1..).next() } else { marks.range(..lo).next_back() };
        if let Some(&page) = to {
            self.go(page, cx);
        }
    }

    fn flip_back(&mut self, cx: &mut Cx) {
        self.reader.flip_direction();
        let mut r = self.store.records.get(&self.reader.path).cloned().unwrap_or_default();
        r.back = self.reader.backwards;
        self.put_record(r, cx);
        self.fit_menus(cx);
    }

    fn near(&mut self, on: bool, cx: &mut Cx) {
        if !self.reader.is_open() {
            self.shelves.grow(if on { 1.15 } else { 1.0 / 1.15 });
        } else if self.reader.view.on && !on {
            // Farther away than a panel is its page.
            self.reader.leave_panels();
            self.keep_ways(cx);
        } else {
            self.hand(Hands::Near(on), cx);
        }
    }

    fn whole(&mut self, cx: &mut Cx) {
        if !self.reader.is_open() {
            self.shelves.fit_again();
        } else if self.reader.leave_panels() {
            self.keep_ways(cx);
        } else {
            self.hand(Hands::Whole, cx);
        }
    }

    /// Whether a key of the toolbar can do something now.
    pub fn can(&self, key: Key) -> bool {
        let (less, more) = if self.reader.is_open() {
            self.reader.zoom_room()
        } else {
            (self.shelves.want > store::LOW_MOST.0, self.shelves.want < store::LOW_MOST.1)
        };
        match key {
            Key::Farther => less,
            Key::Nearer => more,
            Key::Whole => if self.reader.is_open() { less } else { !self.shelves.fits },
            _ => true,
        }
    }

    pub fn act(&mut self, key: Key, cx: &mut Cx) {
        if !self.can(key) {
            return;
        }
        match key {
            Key::Farther => self.near(false, cx),
            Key::Whole => self.whole(cx),
            Key::Nearer => self.near(true, cx),
            Key::Add => self.pick(cx),
            Key::Library => self.leave(cx),
            Key::One => self.set_single(true, cx),
            Key::Two => self.set_single(false, cx),
            Key::Panels => self.flip_panels(cx),
            Key::Mark => self.flip_mark(cx),
        }
    }

    /// The place of a page on the track, from 0 to 1. Pages that show together have the same one, so the
    /// handle stays where a hand lets it go. From right to left, the track starts at its right side.
    fn place_on_track(&self, page: usize) -> f32 {
        let n = self.reader.book.spreads;
        let on = if n < 2 { 0.0 } else { self.reader.spread_of(page) as f32 / (n - 1) as f32 };
        if self.reader.backwards { 1.0 - on } else { on }
    }

    /// The first page at a place of the track.
    fn page_on_track(&self, part: f32) -> usize {
        let on = if self.reader.backwards { 1.0 - part } else { part };
        let spread = (on * self.reader.book.spreads.saturating_sub(1) as f32).round() as usize;
        self.reader.pages_of(spread).into_iter().min().unwrap_or(0)
    }

    /// A hand moves the handle of the display. `x` is its place on the track, that starts at `from` in the
    /// window and is `w` points long.
    pub fn scrubs(&mut self, x: f32, from: f32, w: f32, phase: Phase, cx: &mut Cx) {
        if !self.reader.is_open() || self.reader.count < 2 {
            return;
        }
        if phase == Phase::Began {
            // On the handle, the hand keeps the place where it took it. Beside it, the handle comes to the
            // hand.
            let off = self.handle.at * w - x;
            let on = off.abs() < 12.0;
            self.grip = if on { off } else { 0.0 };
            self.slide = Spring::rest(if on { 0.0 } else { off / w });
            self.points = 0.0;
        }
        let part = ((x + self.grip) / w).clamp(0.0, 1.0);
        let page = self.page_on_track(part);
        match phase {
            Phase::Ended | Phase::Cancelled => {
                if self.scrub.take().is_some() && phase == Phase::Ended {
                    self.go(page, cx);
                }
                // The book turns now, so the pointer does not point at a page for a moment.
                self.rests = -0.6;
            }
            _ => {
                let last = self.scrub.replace(Scrub { part, x: from + w * part, page }).map(|s| self.reader.spread_of(s.page));
                if last.is_some_and(|s| s != self.reader.spread_of(page)) {
                    self.points = 0.0;
                    // A finger feels the pages go by, when they are not too close together.
                    if w / self.reader.book.spreads as f32 > 3.0 && !cx.is_headless() {
                        tick();
                    }
                }
            }
        }
    }

    /// Looks which page a hand or the pointer points at on the track. True while it waits.
    fn point(&mut self, dt: f32) -> bool {
        // A page under a hand that rests can come soon, so the reader gets it now.
        self.points += dt;
        self.reader.hint = self.scrub.filter(|_| self.points > 0.06).map(|s| s.page);
        let over = self.over_track.filter(|_| self.scrub.is_none() && self.reader.is_open() && self.reader.count > 1);
        let Some((part, x)) = over else {
            (self.peek, self.rests) = (None, 0.0);
            return self.scrub.is_some() && self.points < 0.1;
        };
        self.rests += dt;
        let r = &self.reader;
        let page = self.page_on_track(part);
        let here = r.goes_to().map_or(r.book.spread(), |p| r.spread_of(p));
        // The pages that show already need no small picture.
        self.peek = (self.rests > 0.12 && r.spread_of(page) != here).then_some(Scrub { part, x, page });
        self.rests <= 0.12
    }

    /// What the display in the toolbar shows.
    pub fn display(&self) -> Display {
        let r = &self.reader;
        if r.is_open() {
            let n = r.count;
            // The page that a hand points at, or the one that the book goes to, or the one that shows.
            let goes = self.scrub.or(self.peek).map(|s| s.page).or(r.goes_to());
            let here = match (goes, self.strip.hot(r)) {
                (Some(p), _) if n > 0 => r.label_of(&r.pages_of(r.spread_of(p))),
                (_, Some(pages)) => r.label_of(pages),
                _ => r.numbers(),
            };
            let at = r.goes_to().unwrap_or(r.page());
            return Display {
                title: self.title_of(&r.path),
                track: Some(self.scrub.map_or(self.place_on_track(at), |s| s.part)),
                marks: r.marks.iter().map(|&m| self.place_on_track(m)).collect(),
                ends: ends(here, n, r.backwards),
                panels: r.view.on && !r.panels_here().is_empty(),
                live: true,
                back: r.backwards,
            };
        }
        let chosen = self.shelves.keys.and_then(|n| self.shelves.order().get(n));
        if let Some(path) = self.shelves.press.as_ref().or(self.shelves.hot()).or(chosen) {
            if let Some(p) = self.shelves.pile(path) {
                return Display { title: format!("{}, {}", p.name, comics(p.all.len())), ..Display::default() };
            }
            let record = self.store.records.get(path).filter(|r| r.is_started());
            let pages = self.shelves.covers.get(path).and_then(|c| c.as_ref()).map_or(0, |c| c.pages);
            return Display {
                title: self.title_of(path),
                track: record.map(|r| if r.back { 1.0 - r.part } else { r.part }),
                ends: ends(record.map_or(String::new(), |r| (r.page + 1).to_string()), pages, record.is_some_and(|r| r.back)),
                back: record.is_some_and(|r| r.back),
                ..Display::default()
            };
        }
        let count = if self.query.is_empty() && self.pile.is_none() { self.comics.len() } else { self.shelves.order().len() };
        let title = match (&self.pile, count) {
            (Some(name), n) if self.query.is_empty() => format!("{name}, {}", comics(n)),
            (_, 0) if !self.query.is_empty() => "Not found".into(),
            (_, 0) => "Longbox".into(),
            (_, n) => comics(n),
        };
        Display { title, ..Display::default() }
    }

    // The threads

    /// Starts to read the covers that show first in a window of this size. Only the ones whose small
    /// pictures are on the disk.
    fn read_early(&mut self, w: f32, h: f32, scale: f32) {
        let Some(gpu) = self.gpu.clone() else { return };
        self.shelves.resize(w, h, TOOLBAR, scale);
        let jobs: Vec<PathBuf> = self.shelves.shown(1).into_iter().cloned().collect();
        let (jobs, high) = (Arc::new(Mutex::new(jobs.into_iter())), self.cover_high(scale) * 1.25);
        let (give, take) = channel();
        for _ in 0..COVERS {
            let (jobs, give, gpu) = (jobs.clone(), give.clone(), gpu.clone());
            std::thread::spawn(move || {
                let dir = covers::dir();
                loop {
                    let Some(path) = jobs.lock().unwrap().next() else { return };
                    if let Some(cover) = covers::kept(&path, &dir, Some(&gpu), high)
                        && give.send((path, cover)).is_err()
                    {
                        return;
                    }
                }
            });
        }
        self.early = Some(take);
    }

    /// Takes the covers from the start. It waits only a moment for the last ones.
    fn take_early(&mut self) {
        let Some(all) = self.early.take() else { return };
        let until = Instant::now() + Duration::from_millis(50);
        while let Ok((path, cover)) = all.recv_timeout(until.saturating_duration_since(Instant::now())) {
            self.shelves.take(&path, Some(cover));
        }
    }

    /// The height in pixels that a cover needs now.
    fn cover_high(&self, scale: f32) -> f32 {
        (self.shelves.want * scale).min(1080.0)
    }

    /// Reads the covers that show and some shelves around them, the ones that show first.
    fn load_covers(&mut self, cx: &mut Cx) {
        if self.shelves.order().is_empty() || self.up() >= 1.0 {
            return;
        }
        self.shelves.forget(KEEP);
        let need = self.cover_high(self.scale);
        let wanted: Vec<PathBuf> = [0, 2].into_iter().flat_map(|more| self.shelves.shown(more)).cloned().collect();
        for path in &wanted {
            if self.loading.len() >= COVERS {
                return;
            }
            let small = |c: &Cover| c.texture.as_ref().is_some_and(|t| (t.h as f32) < need * 0.85);
            if self.loading.contains(path) || self.shelves.covers.get(path).is_some_and(|c| !c.as_ref().is_some_and(small)) {
                continue;
            }
            let path = path.clone();
            self.loading.insert(path.clone());
            let (from, gpu, dir, high) = (path.clone(), self.gpu.clone(), covers::dir(), need * 1.25);
            cx.spawn(&cx.entity(), move || covers::load(&from, &dir, gpu.as_ref(), high), move |this: &mut App, cover, _| {
                this.loading.remove(&path);
                this.shelves.take(&path, cover);
            });
        }
    }

    /// Orders what the reader needs from its files.
    fn load_pages(&mut self, cx: &mut Cx) {
        self.reader.need();
        let id = self.reader.id;
        for job in std::mem::take(&mut self.reader.reads) {
            if job == Read::Open {
                let path = self.reader.path.clone();
                cx.spawn(&cx.entity(), move || Archive::open(&path).map(Arc::new), move |this: &mut App, a, cx| {
                    let Some(a) = a else { return this.refuse(id, cx) };
                    if this.reader.wants(id) {
                        this.archive = Some((id, a.clone()));
                        this.reader.opened(id, a.count());
                    }
                });
                continue;
            }
            let Some(a) = self.archive.as_ref().filter(|a| a.0 == id).map(|a| a.1.clone()) else { continue };
            match job {
                Read::Open => {}
                Read::Sizes => cx.spawn(&cx.entity(), move || a.sizes(), move |this: &mut App, sizes, _| this.reader.sized(id, sizes)),
                Read::Page { n, finds } => {
                    let gpu = self.gpu.clone();
                    cx.spawn(&cx.entity(), move || read_page(&a, n, gpu.as_ref(), finds), move |this: &mut App, page, cx| {
                        let (pic, small) = page.map_or((None, None), |(p, s)| (Some(p), s));
                        this.reader.paged(id, n, pic);
                        let back = this.reader.backwards;
                        if let Some(small) = small.filter(|_| this.reader.wants(id)) {
                            cx.spawn(&cx.entity(), move || panels(&small, back), move |this: &mut App, all, _| this.reader.paneled(id, n, all, back));
                        }
                    });
                }
            }
        }
        let Some((_, a)) = self.archive.as_ref().filter(|a| a.0 == id) else { return };
        let high = SMALL * self.scale;
        for n in self.strip.wants(&self.reader, THUMBS) {
            let (a, gpu) = (a.clone(), self.gpu.clone());
            let work = move || {
                let bytes = a.read(n)?;
                let size = picture::size(&bytes)?;
                let longest = (high * (size.w as f32 / size.h as f32).max(1.0)) as u32;
                let p = Picture::read(&bytes, longest)?;
                gpu?.keep(&p.pixels()?, p.size.w, p.size.h)
            };
            cx.spawn(&cx.entity(), work, move |this: &mut App, t, _| this.strip.take(id, n, t));
        }
    }

    // Time

    /// Moves all that moves to the time of this picture. True while something moves.
    fn step(&mut self, cx: &mut Cx) -> bool {
        let dt = self.dt;
        self.reader.still = self.still;
        self.shelves.still = self.still;
        let ready = self.press.is_some() || self.clock.fixed.is_some();
        let mut moves = self.reader.step(dt, self.now, ready);
        if std::mem::take(&mut self.reader.lens.closes) {
            self.close(cx);
        }
        if std::mem::take(&mut self.reader.wants_next) {
            self.next_comic(cx);
        }
        if self.reader.show == Stand::Off && self.archive.is_some() {
            self.stop_archive();
        }
        moves |= self.point(dt);
        let r = &mut self.reader;
        // The strip does not come while the book flies.
        let strip = r.is_open() && r.show == Stand::On && (r.fly.at >= 1.0 || r.follows) && r.lens.is_whole() && (self.strip.is_wanted() || self.store.strip);
        if (r.foot.goal > 0.0) != strip {
            let time = r.time(crate::reader::RISE);
            r.foot.send(if strip { 1.0 } else { 0.0 }, time, crate::reader::PUSH);
            moves = true;
        }
        // A zoomed book keeps its room, so the place below the fingers does not move.
        if r.is_open() && r.fly.at >= 1.0 && r.lens.is_whole() {
            r.make_room(strip);
        }
        if r.show != Stand::Off {
            moves |= self.strip.step(dt, r, self.scrub.or(self.peek));
        }
        moves |= !self.parting.is_empty() || !self.landing.is_empty();
        self.parting.retain_mut(|(_, way)| {
            way.step(dt);
            !way.is_done()
        });
        // The shelf can roll while a book flies back.
        self.reader.move_home(self.shelves.home(&self.reader.path));
        self.landing.retain_mut(|r| {
            r.move_home(self.shelves.home(&r.path));
            r.step(dt, self.now, true);
            r.show == Stand::On
        });
        let out = self.landing.iter().chain([&self.reader]).filter(|r| r.show == Stand::On);
        self.shelves.gone = out.map(|r| (r.path.clone(), 1.0 - smoothstep(0.0, 0.3, r.fly.at))).collect();
        self.shelves.covered = self.reader.is_open();
        if self.up() < 1.0 {
            let (store, now) = (&self.store, store::now());
            moves |= self.shelves.step(dt, |p| about(store, p, now));
        }
        let high = (!self.shelves.fits).then_some(self.shelves.want);
        if self.store.high != high {
            self.store.high = high;
            self.changed(cx);
        }
        self.keep_place(cx);
        moves
    }

    /// The whole picture below the toolbar.
    pub fn frame(&self) -> Frame {
        let (px, r, up) = (self.scale, &self.reader, self.up());
        let (store, now) = (&self.store, store::now());
        let mut beside = r.stages_beside();
        beside.extend(self.landing.iter().map(|l| {
            // At the end of its way, it goes below the table with the shelf.
            let hides = r.cover_up() * (1.0 - smoothstep(0.05, 0.5, l.fly.at));
            let s = Stage { tag: self.shelves.tag(&l.path), ..l.stage() };
            if hides > 0.0 { Stage { open: [0.0; 4], dim: hides, rim: 0.0, ..s } } else { s }
        }));
        beside.extend(self.parting.iter().map(|(stage, way)| {
            // It goes to the side of the pages that are read.
            let far = (r.w * px * 0.5 + stage.page_w * 1.4) * way.at;
            Stage { spine: stage.spine - far, axis: stage.axis - far, tilt: -0.16 * way.at, ..stage.clone() }
        }));
        Frame {
            w: (self.size.w * px).round() as u32,
            h: (self.size.h * px).round() as u32,
            scale: px,
            top: r.top * px,
            bar: (self.bar * px).round(),
            shelf: (up < 1.0).then(|| self.shelves.picture(|p| about(store, p, now))),
            table: up,
            book: (r.show == Stand::On).then(|| Stage { tag: if r.follows { Tag::default() } else { self.shelves.tag(&r.path) }, ..r.stage() }),
            beside,
            pills: self.pills.clone(),
            plates: if r.show == Stand::On { self.strip.plates(r) } else { Vec::new() },
        }
    }

    /// Draws the picture, when it is another one than the last.
    fn paint(&mut self, cx: &mut Cx) {
        let frame = self.frame();
        let Some(press) = self.press.as_mut().filter(|_| self.drawn.as_ref() != Some(&frame)) else { return };
        let Some(sheet) = &mut self.sheet else { return };
        // SAFETY: the window is open while it renders, and this is the main thread.
        unsafe { sheet.hang(cx.ns_view(cx.this_window())) };
        if press.draw(&frame, sheet) {
            self.drawn = Some(frame);
        } else {
            // The next frame tries it again.
            self.moves = true;
        }
    }

    /// The picture without a window, for tests: its pixels, and the time of the card.
    pub fn shot(&mut self) -> Option<(Vec<u8>, f64)> {
        let frame = self.frame();
        self.press.as_mut()?.shot(&frame)
    }

    /// Reads the size and the state of the window.
    fn measure(&mut self, cx: &mut Cx) {
        let (size, scale) = (cx.window_size(), cx.scale_factor());
        // In full screen, the toolbar lies over the book and comes with the pointer.
        if self.clock.fixed.is_none() {
            self.full = cx.is_full_screen();
        }
        let top = if self.full && (self.reader.show == Stand::On || !self.landing.is_empty()) { 0.0 } else { TOOLBAR };
        if self.brushed.is_none() || self.scale != scale {
            self.brushed = Some(chrome::brushed(scale));
        }
        let r = &mut self.reader;
        let new = (size.w, size.h, scale) != (r.w, r.h, r.scale) || r.top != top;
        (r.w, r.h, r.top, r.scale) = (size.w, size.h, top, scale);
        for l in &mut self.landing {
            (l.w, l.h, l.top, l.scale) = (size.w, size.h, top, scale);
        }
        if new {
            r.fit_lens();
            r.view.jumps = r.view.away;
        }
        self.shelves.resize(size.w, size.h, TOOLBAR, scale);
        (self.size, self.scale) = (size, scale);
        if !cx.is_headless() && !self.full {
            let f = cx.window_frame(cx.this_window());
            let f = [f.x, f.y, f.w, f.h];
            if self.store.window != Some(f) && f[2] > 0.0 {
                self.store.window = Some(f);
                self.changed(cx);
            }
        }
    }

    /// The seconds between two pictures of the display.
    fn period(&self, cx: &Cx) -> f64 {
        let window: Id = cx.ns_window(cx.this_window());
        if window == NIL {
            return 1.0 / 60.0;
        }
        pool(|| unsafe {
            let screen: Id = send(window, sel!("screen"), ());
            let most: isize = if screen == NIL { 60 } else { send(screen, sel!("maximumFramesPerSecond"), ()) };
            1.0 / most.max(30) as f64
        })
    }

    // The layers that take the input. The pictures below them come from the card.

    fn library(&mut self, cx: &mut Cx) -> Node {
        let mut all = stack()
            .absolute()
            .left(0)
            .right(0)
            .top(TOOLBAR)
            .bottom(0)
            .clip()
            .on_move(|this: &mut App, e, _| this.shelves.pointer = Some((e.window_pos.x, e.window_pos.y)))
            .on_hover(|this: &mut App, e, _| {
                if e.value < 0.5 {
                    this.shelves.pointer = None;
                }
            })
            .on_wheel(|this: &mut App, e, cx| this.wheel_shelves(e, cx))
            .on_pinch(|this: &mut App, e, _| this.shelves.grow(1.0 + e.value));
        for n in self.shelves.visible(0) {
            let path = &self.shelves.order()[n];
            let Some(p) = self.shelves.home(path) else { continue };
            let (a, b, c) = (path.clone(), path.clone(), path.clone());
            all = all.child(
                stack()
                    .key(format!("cover-{}", path.display()))
                    .absolute()
                    .left(p.x)
                    .top(p.y - TOOLBAR)
                    .w(p.w)
                    .h(p.h)
                    .label(self.shelves.pile(path).map_or_else(|| self.title_of(path), |p| p.name.clone()))
                    .ax_selected(self.shelves.keys == Some(n))
                    .on_drag(move |this: &mut App, e, cx| {
                        this.shelves.pointer = Some((e.window_pos.x, e.window_pos.y));
                        match e.phase {
                            Phase::Began => {
                                this.shelves.press = Some(a.clone());
                                this.shelves.keys = None;
                                if this.shelves.pile(&a).is_none() {
                                    this.touch(&a);
                                }
                            }
                            Phase::Ended => {
                                let on = this.shelves.at(e.window_pos.x, e.window_pos.y) == Some(&a);
                                if this.shelves.press.take().is_some() && on {
                                    this.acted = this.now;
                                    this.take(a.clone(), cx);
                                } else {
                                    this.reader.untouch();
                                }
                            }
                            _ => {}
                        }
                    })
                    .on_click(move |this: &mut App, _, cx| {
                        if this.now - this.acted > 0.1 {
                            this.take(b.clone(), cx);
                        }
                    })
                    .on_right_click(move |this: &mut App, _, cx| this.menu(c.clone(), cx)),
            );
        }
        let knob = self.knob(cx);
        all.child(knob)
    }

    /// The knob at the right side of the shelves. It comes when they roll.
    fn knob(&mut self, _cx: &mut Cx) -> Option<Node> {
        let r = self.shelves.roll;
        let view = self.size.h - TOOLBAR;
        if r.most < 8.0 {
            return None;
        }
        let near = self.shelves.pointer.is_some_and(|(x, _)| x > self.size.w - 26.0);
        let shows = r.is_moving() || self.over_knob || self.knob.is_some() || near;
        let on = self.motions.to("knob", if shows { 1.0 } else { 0.0 }, if shows { 24.0 } else { 5.0 });
        let thick = self.motions.to("knob wide", if self.over_knob || self.knob.is_some() { 1.0 } else { 0.0 }, 22.0);
        let room = view - 12.0;
        let long = (room * view / (view + r.most)).max(44.0);
        let y = 6.0 + (room - long) * (r.at / r.most).clamp(0.0, 1.0);
        if on > 0.0 {
            // It lies on the wood, so the card draws it.
            let w = 7.0 + 3.0 * thick;
            let at = [self.size.w - 4.0 - w, TOOLBAR + y, w, long];
            let pill = |by: f32, rgb: [f32; 3], a: f32| {
                let [x, y, w, h] = at.map(|v| v * self.scale);
                Pill { at: [x - by, y - by, w + by * 2.0, h + by * 2.0], colour: [rgb[0], rgb[1], rgb[2], a * on], soft: 0.0, hole: false }
            };
            self.pills.extend([pill(self.scale, [0.0; 3], 0.42), pill(0.0, [0.96, 0.94, 0.91], 0.78)]);
        }
        Some(
            stack()
                .absolute()
                .right(0)
                .top(0)
                .bottom(0)
                .w(18)
                .when(on < 0.1, |n| n.passthrough())
                .on_hover(|this: &mut App, e, _| this.over_knob = e.value > 0.5)
                .on_drag(move |this: &mut App, e, _| match e.phase {
                    Phase::Began => {
                        // A press beside the knob brings it there.
                        let on = (y..y + long).contains(&e.pos.y);
                        this.knob = Some(if on { e.pos.y - y } else { long / 2.0 });
                        this.roll_to(e.pos.y, room, long);
                    }
                    Phase::Ended => this.knob = None,
                    _ => this.roll_to(e.pos.y, room, long),
                }),
        )
    }

    fn roll_to(&mut self, y: f32, room: f32, long: f32) {
        if let Some(from) = self.knob {
            let most = self.shelves.roll.most;
            self.shelves.roll.jump((y - from - 6.0) / (room - long).max(1.0) * most);
        }
    }

    fn wheel_shelves(&mut self, e: &Event, cx: &mut Cx) {
        let now = self.time(cx);
        let d = -e.delta.y;
        if e.mods.cmd {
            if e.momentum == Phase::None {
                self.shelves.grow((e.delta.y * if e.precise { 0.008 } else { 0.10 }).exp());
            }
            return;
        }
        roll(&mut self.shelves.roll, e, d, now, self.dt);
    }

    fn table(&mut self) -> Node {
        // The strip is a part of it, so the pointer does not leave the table there.
        let strip = self.strip_layer();
        let zoomed = self.reader.lens.zoomed() && !self.reader.view.on;
        let held = self.reader.hand.is_some_and(|h| h.pans);
        stack()
            .key("book")
            .absolute()
            .left(0)
            .right(0)
            .top(self.reader.top)
            .bottom(0)
            .label("Page")
            .ax_value(self.reader.numbers())
            .opaque()
            .cursor(if held {
                Cursor::Grabbing
            } else if zoomed {
                Cursor::Grab
            } else {
                Cursor::Arrow
            })
            .on_move(|this: &mut App, e, _| {
                let (x, y) = (e.window_pos.x, e.window_pos.y);
                this.strip.point(Some((x, y)), &this.reader);
                this.wants_bar = this.full && y < 4.0;
            })
            .on_hover(|this: &mut App, e, _| {
                if e.value < 0.5 {
                    this.strip.point(None, &this.reader);
                }
            })
            .on_drag(|this: &mut App, e, cx| {
                let (x, y, time) = (e.window_pos.x, e.window_pos.y, this.time(cx));
                let h = match e.phase {
                    Phase::Began => Hands::Down { x, y, time },
                    Phase::Ended => Hands::Up { time },
                    Phase::Cancelled => Hands::Stop,
                    _ => Hands::Move { x, y, time },
                };
                this.hand(h, cx);
            })
            .on_right_click(|this: &mut App, e, cx| this.hand(Hands::ZoomAt { x: e.window_pos.x, y: e.window_pos.y, by: 0.0 }, cx))
            .on_pinch(|this: &mut App, e, cx| {
                let (x, y) = (e.window_pos.x, e.window_pos.y);
                let h = if e.clicks == 2 { Hands::ZoomAt { x, y, by: 0.0 } } else { Hands::Pinch { x, y, by: e.value, phase: phase_of(e.phase) } };
                this.hand(h, cx);
            })
            .on_wheel(|this: &mut App, e, cx| {
                let time = this.time(cx);
                let (x, y) = (e.window_pos.x, e.window_pos.y);
                let (mut dx, mut dy) = (e.delta.x, e.delta.y);
                // The strip goes to the side, also when the wheel goes down.
                if this.strip.hot(&this.reader).is_some() || this.reader.foot.at > 0.5 && this.strip.pointer.is_some_and(|(_, y)| y > this.strip.place(&this.reader).y) {
                    let d = if dy.abs() > dx.abs() { -dy } else { -dx };
                    return roll(&mut this.strip.roll, e, d, time, this.dt);
                }
                let h = if e.mods.cmd {
                    if e.momentum != Phase::None {
                        return;
                    }
                    Hands::ZoomAt { x, y, by: if dy == 0.0 { return } else { dy * if e.precise { 0.012 } else { 0.22 } } }
                } else if !e.precise {
                    if e.mods.shift && dx == 0.0 {
                        (dx, dy) = (dy, 0.0);
                    }
                    Hands::Wheel { dx, dy, time }
                } else {
                    let momentum = e.momentum != Phase::None;
                    Hands::Swipe { dx, dy, phase: phase_of(if momentum { e.momentum } else { e.phase }), time, momentum }
                };
                this.hand(h, cx);
            })
            .child(strip)
    }

    fn strip_layer(&mut self) -> Option<Node> {
        let r = &self.reader;
        if r.foot.at < 0.5 {
            return None;
        }
        let p = self.strip.place(r);
        Some(
            stack().absolute().left(p.x).top(p.y - r.top).w(p.w).h(p.h).label("Pages").on_press(|this: &mut App, e, cx| {
                if let Some(page) = this.strip.page_at(e.window_pos.x, e.window_pos.y, &this.reader) {
                    this.go(page, cx);
                }
            })
            // The book does not get this press.
            .on_drag(|_: &mut App, _, _| {}),
        )
    }
}

fn about(store: &Store, path: &Path, now: u64) -> About {
    let r = store.records.get(path);
    About { new: store.is_new(path, now), started: r.is_some_and(Record::is_started), back: r.is_some_and(|r| r.back) }
}

fn comics(n: usize) -> String {
    if n == 1 { "1 comic".into() } else { format!("{n} comics") }
}

/// The words at the two ends of the track. From right to left, a comic starts at the right end.
fn ends(here: String, count: usize, back: bool) -> [String; 2] {
    let count = if count > 0 { count.to_string() } else { String::new() };
    if back { [count, here] } else { [here, count] }
}

fn phase_of(p: Phase) -> hands::Phase {
    match p {
        Phase::Began => hands::Phase::Start,
        Phase::Ended => hands::Phase::End,
        Phase::Cancelled => hands::Phase::Stop,
        _ => hands::Phase::Move,
    }
}

/// Gives a step of a wheel or of the fingers to a list. `d` is the way that it goes on.
fn roll(r: &mut crate::motion::Roll, e: &Event, d: f32, now: f64, dt: f32) {
    if !e.precise {
        return r.notch(-d, now);
    }
    if e.momentum != Phase::None {
        return r.coast(d, dt.max(1.0 / 120.0));
    }
    match e.phase {
        Phase::MayBegin | Phase::Began => {
            r.hold();
            r.drag(d);
        }
        Phase::Ended | Phase::Cancelled => {
            r.drag(d);
            r.let_go();
        }
        Phase::Changed => r.drag(d),
        Phase::None => {
            r.hold();
            r.drag(d);
            r.let_go();
        }
    }
}

/// Reads a page for the reader, and the small picture for the panel finder.
fn read_page(a: &Archive, n: usize, gpu: Option<&Gpu>, finds: bool) -> Option<(Pic, Option<crate::panels::Small>)> {
    let bytes = a.read(n)?;
    let size = picture::size(&bytes)?;
    let Some(gpu) = gpu else { return Some((Pic { size, ..Pic::default() }, None)) };
    let page = Picture::read(&bytes, size.w.max(size.h))?;
    let made = gpu.print(&page, finds)?;
    Some((Pic { texture: Some(made.texture), size: page.size, paper: made.paper, age: 0.0, rough: false }, made.small))
}

impl View for App {
    fn render(&mut self, cx: &mut Cx) -> Node {
        self.take_early();
        let period = self.period(cx);
        self.dt = self.clock.tick(unsafe { CACurrentMediaTime() }, period);
        self.now = if self.clock.fixed.is_some() { self.now + self.dt as f64 } else { unsafe { CACurrentMediaTime() } };
        self.measure(cx);
        self.moves = self.step(cx);
        self.motions.begin(self.dt, self.still);
        let awake = cx.is_key_window() || cx.is_headless();
        self.awake = self.motions.to("awake", if awake { 1.0 } else { 0.0 }, 18.0).clamp(0.0, 1.0);

        self.pills.clear();
        // One view for all pictures. It lets the input through to the nodes here.
        if self.sheet.is_none() && !cx.is_headless() {
            self.sheet = self.gpu.as_ref().and_then(|_| Sheet::new());
        }
        let open = self.reader.is_open();
        let body = if open { self.table() } else { self.library(cx) };
        let invitation = if open { None } else { self.invitation() };
        let bar = self.toolbar(self.up());

        self.load_covers(cx);
        self.load_pages(cx);
        self.paint(cx);
        // In a test the time can stand still.
        if (self.moves || self.motions.is_moving()) && self.clock.fixed != Some(0.0) {
            cx.next_frame(&cx.entity::<App>());
        } else {
            self.clock.rest();
        }

        stack()
            .size_full()
            .when(!cx.is_headless(), |n| n.bg(rgb(0x1c1512)))
            .on_drop(|this: &mut App, e, cx| {
                this.shelves.takes = false;
                // A drag in the window, of a page for example, brings no files.
                if !e.paths.is_empty() {
                    this.add(e.paths.iter().cloned().collect(), cx);
                }
            })
            .on_drag_over(|this: &mut App, e, _| {
                if !e.paths.is_empty() || e.phase == Phase::Ended {
                    this.shelves.takes = e.phase != Phase::Ended && !this.reader.is_open();
                }
            })
            .on_key("left", |this: &mut App, _, cx| this.arrow(-1, false, cx))
            .on_key("right", |this: &mut App, _, cx| this.arrow(1, false, cx))
            .on_key("up", |this: &mut App, _, cx| this.arrow(-1, true, cx))
            .on_key("down", |this: &mut App, _, cx| this.arrow(1, true, cx))
            .on_key("pageup", |this: &mut App, _, cx| this.page_key(false, cx))
            .on_key("pagedown", |this: &mut App, _, cx| this.page_key(true, cx))
            .on_key("home", |this: &mut App, _, cx| this.end_key(false, cx))
            .on_key("end", |this: &mut App, _, cx| this.end_key(true, cx))
            .on_key("space", |this: &mut App, _, cx| if this.reader.is_open() { this.turn(true, cx) } else { this.enter(cx) })
            .on_key("shift-space", |this: &mut App, _, cx| this.turn(false, cx))
            .on_key("enter", |this: &mut App, _, cx| this.enter(cx))
            // On some keyboards the plus needs the shift key, and people press only the key with it.
            .on_key("cmd-=", |this: &mut App, _, cx| this.near(true, cx))
            .on_key("shift-cmd-+", |this: &mut App, _, cx| this.near(true, cx))
            .on_key("escape", |this: &mut App, e, cx| {
                // A long press is one press: it does not close the book too.
                if this.reader.is_open() && !e.repeat {
                    this.back(cx);
                } else if !this.reader.is_open() {
                    // First the search goes, then the pile closes.
                    let searches = !this.query.is_empty();
                    this.shelves.keys = None;
                    this.set_query(String::new());
                    if !searches && !e.repeat {
                        this.leave_pile();
                    }
                }
            })
            .on_any_key(|this: &mut App, e, cx| {
                let types = !e.text.is_empty() && e.text.chars().all(|c| !c.is_control()) && !e.mods.cmd && !e.mods.ctrl;
                if this.reader.is_open() {
                    if types && !e.repeat && e.text.eq_ignore_ascii_case("b") {
                        this.flip_mark(cx);
                    }
                } else if types && !this.comics.is_empty() {
                    // Letters start a search.
                    let query = format!("{}{}", this.query, e.text);
                    let n = query.len();
                    this.set_query(query);
                    cx.focus_range("search", n..n);
                }
            })
            .child(body)
            .child(invitation)
            .child(bar)
    }
}

impl App {
    fn enter(&mut self, cx: &mut Cx) {
        if !self.reader.is_open() && self.shelves.keys.is_some() {
            self.open_chosen(cx);
        }
    }

    fn arrow(&mut self, way: i64, down: bool, cx: &mut Cx) {
        if self.reader.is_open() {
            // With pages from right to left, the left arrow goes on.
            let on = (way > 0) != (self.reader.backwards && !down);
            self.turn(on, cx);
        } else {
            self.shelves.choose(if down { way * self.shelves.columns() as i64 } else { way });
        }
    }

    fn page_key(&mut self, on: bool, cx: &mut Cx) {
        if self.reader.is_open() {
            self.turn(on, cx);
        } else {
            let r = &mut self.shelves.roll;
            let to = r.end() + if on { 0.85 } else { -0.85 } * r.view;
            r.go(to);
        }
    }

    fn end_key(&mut self, last: bool, cx: &mut Cx) {
        if self.reader.is_open() {
            self.end(last, cx);
        } else {
            let r = &mut self.shelves.roll;
            r.go(if last { r.most } else { 0.0 });
        }
    }
}

/// Whether the arrows of the Go menu are the ones of a comic from right to left.
static BACK: AtomicBool = AtomicBool::new(false);

fn menus(app: &Entity<App>, _cx: &mut Cx) -> Vec<Menu> {
    let reading = |a: &App| a.reader.is_open();
    let library = |a: &App| !a.reader.is_open();
    let marked = |a: &App| a.reader.is_open() && !a.reader.marks.is_empty();
    let (next, before) = if BACK.load(Ordering::Relaxed) { ("left", "right") } else { ("right", "left") };
    vec![
        Menu::app(),
        Menu::new("File")
            .item("Add Comics…", "cmd-o", app, |this: &mut App, _, cx| this.pick(cx))
            .separator()
            .item("Close", "cmd-w", app, |this: &mut App, _, cx| {
                if this.reader.is_open() {
                    this.close(cx);
                } else {
                    cx.close_window(cx.this_window());
                }
            }),
        Menu::edit()
            .separator()
            .item("Find", "cmd-f", app, |_: &mut App, _, cx| cx.focus("search"))
            .enabled(app, library),
        Menu::new("View")
            .item("Single Page", "cmd-1", app, |this: &mut App, _, cx| this.set_single(!this.store.single, cx))
            .checked(app, |a: &App| a.store.single)
            .item("Panel by Panel", "cmd-2", app, |this: &mut App, _, cx| this.flip_panels(cx))
            .checked(app, |a: &App| a.store.panels)
            .item("Page Strip", "cmd-3", app, |this: &mut App, _, cx| {
                this.store.strip = !this.store.strip;
                this.changed(cx);
            })
            .checked(app, |a: &App| a.store.strip)
            .item("Right to Left", "cmd-4", app, |this: &mut App, _, cx| this.flip_back(cx))
            .checked(app, |a: &App| a.reader.is_open() && a.reader.backwards)
            .enabled(app, reading)
            .separator()
            .item("Group by Series", "cmd-5", app, |this: &mut App, _, cx| {
                this.store.loose = !this.store.loose;
                this.pile = None;
                this.show(Some(0.0));
                this.changed(cx);
            })
            .checked(app, |a: &App| !a.store.loose)
            .enabled(app, library)
            .separator()
            .item("Zoom In", "cmd-+", app, |this: &mut App, _, cx| this.near(true, cx))
            .item("Zoom Out", "cmd--", app, |this: &mut App, _, cx| this.near(false, cx))
            .item("Actual Size", "cmd-0", app, |this: &mut App, _, cx| this.whole(cx))
            .separator()
            .item("Enter Full Screen", "ctrl-cmd-f", app, |_: &mut App, _, cx| cx.toggle_full_screen(cx.this_window())),
        Menu::new("Go")
            .item("Next Page", &format!("cmd-{next}"), app, |this: &mut App, _, cx| this.turn(true, cx))
            .enabled(app, reading)
            .item("Previous Page", &format!("cmd-{before}"), app, |this: &mut App, _, cx| this.turn(false, cx))
            .enabled(app, reading)
            .item("First Page", "cmd-up", app, |this: &mut App, _, cx| this.end(false, cx))
            .enabled(app, reading)
            .item("Last Page", "cmd-down", app, |this: &mut App, _, cx| this.end(true, cx))
            .enabled(app, reading)
            .separator()
            .item("Bookmark", "cmd-d", app, |this: &mut App, _, cx| this.flip_mark(cx))
            .checked(app, |a: &App| a.reader.is_open() && a.reader.has_mark())
            .enabled(app, reading)
            .item("Next Bookmark", &format!("alt-cmd-{next}"), app, |this: &mut App, _, cx| this.go_mark(true, cx))
            .enabled(app, marked)
            .item("Previous Bookmark", &format!("alt-cmd-{before}"), app, |this: &mut App, _, cx| this.go_mark(false, cx))
            .enabled(app, marked)
            .separator()
            .item("Next Comic", "cmd-]", app, |this: &mut App, _, cx| this.next_comic(cx))
            .enabled(app, reading)
            .item("Library", "cmd-l", app, |this: &mut App, _, cx| this.leave(cx))
            .enabled(app, |a: &App| a.reader.is_open() || a.pile.is_some()),
        Menu::window(),
    ]
}

pub fn setup(cx: &mut Cx) -> Entity<App> {
    let early = EARLY.lock().unwrap().take();
    let press = match early {
        Some(work) => work.join().ok().flatten(),
        None if cx.is_headless() && std::env::var_os("LONGBOX_DRAWS").is_none() => None,
        None => Gpu::new().and_then(Press::new),
    };
    let app = cx.new(App::new(store::dir(), press));
    cx.menus_from(&app, menus);
    let mut window = Window::new("Longbox").min_size(800.0, 480.0).transparent_titlebar().traffic_lights(18.0, (TOOLBAR - 14.0) / 2.0);
    if cx.is_headless() {
        // A test lays the pictures of the card below this window.
        window = window.transparent();
    }
    let place = app.read(cx).store.window.and_then(|f| Some((f, scale_at(f)?)));
    let (w, h, scale) = match place {
        Some(([x, y, w, h], scale)) => {
            window = window.position(x, y);
            (w, h, scale)
        }
        None => (1180.0, 800.0, 2.0),
    };
    app.update(cx, |this, _| this.read_early(w, h, scale));
    cx.window(window.size(w, h), app);
    app.update(cx, |this, cx| this.scan(cx));
    let old = covers::dir();
    cx.spawn_app(move || covers::trim(&old), |_, _| {});
    // Folders may have changed while another app was in front.
    cx.on_activate(&app, |this: &mut App, cx| {
        this.heed_motion();
        this.scan(cx);
    });
    cx.on_open_urls(&app, |this: &mut App, urls, cx| {
        let paths: Vec<PathBuf> = urls.iter().filter_map(|u| file_path(u)).collect();
        this.pending = paths.iter().find(|p| store::is_comic(p)).cloned();
        this.add(paths, cx);
    });
    cx.on_quit(&app, |this: &mut App, cx| {
        this.keep_place(cx);
        if this.save.is_some()
            && let Err(e) = this.store.save(&this.dir)
        {
            eprintln!("the library is not saved: {e}");
        }
    });
    app
}

fn file_path(url: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let rest = url.strip_prefix("file://")?;
    let bytes = &rest.as_bytes()[rest.find('/')?..];
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()))
            .flatten();
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    Some(std::ffi::OsString::from_vec(out).into())
}

/// The pixels of a point on the display that shows the toolbar of a window at this place. None when no
/// display does. `f` counts from the upper left corner of the main one.
fn scale_at([x, y, w, _]: [f32; 4]) -> Option<f32> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Area([f64; 4]);
    pool(|| unsafe {
        let all: Id = send(class(c"NSScreen"), sel!("screens"), ());
        let n: usize = send(all, sel!("count"), ());
        let screens: Vec<Id> = (0..n).map(|i| send(all, sel!("objectAtIndex:"), (i,))).collect();
        let area = |s: Id| send::<Area, _>(s, sel!("frame"), ()).0;
        let (mid, top) = ((x + w / 2.0) as f64, area(*screens.first()?)[3] - (y as f64 + 20.0));
        let on = screens.into_iter().find(|&s| {
            let a = area(s);
            (a[0]..a[0] + a[2]).contains(&mid) && (a[1]..a[1] + a[3]).contains(&top)
        })?;
        Some(send::<f64, _>(on, sel!("backingScaleFactor"), ()) as f32)
    })
}

/// A light tap of the trackpad under the finger.
fn tick() {
    pool(|| unsafe {
        let hand: Id = send(class(c"NSHapticFeedbackManager"), sel!("defaultPerformer"), ());
        // `NSHapticFeedbackPatternAlignment`, now.
        let _: () = send(hand, sel!("performFeedbackPattern:performanceTime:"), (1isize, 1usize));
    });
}

/// System Settings > Accessibility > Motion > Reduce motion.
fn reduce_motion() -> bool {
    pool(|| unsafe {
        let workspace: Id = send(class(c"NSWorkspace"), sel!("sharedWorkspace"), ());
        send(workspace, sel!("accessibilityDisplayShouldReduceMotion"), ())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_become_paths() {
        assert_eq!(file_path("file:///a/B%20%281%29.cbz"), Some("/a/B (1).cbz".into()));
        assert_eq!(file_path("file:///a/100%.cbz"), Some("/a/100%.cbz".into()));
        assert_eq!(file_path("https://a/b"), None);
    }
}
