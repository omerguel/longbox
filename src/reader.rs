//! Reading: which spread is open, the pages kept ready round it, and moving through them.

use crate::app::App;
use crate::archive::{self, Page};
use crate::book::{self, Layout, Scene, Spread, ease};
use crate::chrome::{self, TOOLBAR};
use crate::{decode, texture};
use coffee::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

const TURN: f32 = 0.46;
const FLY: f32 = 0.42;
const REVEAL: f32 = 0.16;

pub struct Turn {
    from: Spread,
    start: Instant,
    /// Holds the leaf still at this point, for tests.
    pub hold: Option<f32>,
}

pub struct Reader {
    pub path: PathBuf,
    pub title: String,
    pub pages: Rc<Vec<Page>>,
    pub spreads: Vec<Spread>,
    pub at: usize,
    pub turn: Option<Turn>,
    pub zoom: f32,
    pan: Point,
    /// The page to open at, until the pages are known.
    resume: usize,
    pictures: HashMap<usize, Pixels>,
    /// The height each picture was last asked for at, whether or not it could be read.
    asked: HashMap<usize, u32>,
    busy: bool,
    serial: u64,
    revealed: Option<Instant>,
    swipe: f32,
    swiped: bool,
    drag: Option<Point>,
}

impl Reader {
    pub fn page(&self) -> usize {
        self.spreads.get(self.at).map_or(self.resume, Spread::first)
    }

    fn arrange(&mut self, single: bool) {
        let page = self.page();
        self.spreads = book::spreads(&self.pages, single);
        self.at = self.spreads.iter().position(|s| s.has(page)).unwrap_or(0);
        self.turn = None;
    }

    /// True once every page near this one has been read.
    pub fn settled(&self) -> bool {
        !self.busy && !self.pages.is_empty() && self.pictures.contains_key(&self.page())
    }
}

/// The cover on its way between the shelf and the table.
pub struct Flight {
    pub from: Rect,
    pub cover: Option<Pixels>,
    start: Instant,
    closing: bool,
}

impl App {
    /// The part of the body the book may fill.
    fn table(&self) -> Rect {
        let h = self.size.h - TOOLBAR;
        Rect::new(34.0, 22.0, (self.size.w - 68.0).max(50.0), (h - 50.0).max(50.0))
    }

    pub fn open(&mut self, path: PathBuf, cx: &mut Cx) {
        if self.reader.is_some() {
            return;
        }
        self.serial += 1;
        let serial = self.serial;
        let record = self.store.records.get(&path).cloned().unwrap_or_default();
        self.selected = None;
        self.hover = None;
        self.flight = cx.anchor(&crate::shelf::cover_key(&path)).filter(|_| !self.still).map(|r| Flight {
            from: Rect::new(r.x, r.y - TOOLBAR, r.w, r.h),
            cover: self.covers.get(&path).cloned().flatten(),
            start: Instant::now(),
            closing: false,
        });
        self.reader = Some(Reader {
            title: crate::store::title(&path),
            path: path.clone(),
            pages: Rc::default(),
            spreads: Vec::new(),
            at: 0,
            turn: None,
            zoom: 1.0,
            pan: pt(0.0, 0.0),
            // A finished comic starts over.
            resume: if record.read { 0 } else { record.page },
            pictures: HashMap::new(),
            asked: HashMap::new(),
            busy: false,
            serial,
            revealed: None,
            swipe: 0.0,
            swiped: false,
            drag: None,
        });
        cx.blur();
        cx.spawn(&cx.entity(), move || archive::index(&path), move |this: &mut App, pages, cx| {
            let single = this.store.single;
            let Some(r) = this.reader.as_mut().filter(|r| r.serial == serial) else { return };
            if pages.is_empty() {
                let title = format!("“{}” can’t be opened", r.title);
                this.reader = None;
                this.flight = None;
                cx.alert(Alert::new(&title).button("OK"), &cx.entity(), |_: &mut App, _, _| {});
                return;
            }
            r.pages = Rc::new(pages);
            r.arrange(single);
        });
    }

    pub fn close(&mut self, cx: &mut Cx) {
        let Some(r) = self.reader.take() else { return };
        self.keep_place(&r, cx);
        if let Some(n) = self.shown.iter().position(|&i| self.comics[i].path == r.path)
            && let Some(from) = self.slot_rect(n, cx)
            && !self.still
        {
            let cover = self.covers.get(&r.path).cloned().flatten();
            self.flight = Some(Flight { from, cover, start: Instant::now(), closing: true });
        } else {
            self.flight = None;
        }
    }

    fn keep_place(&mut self, r: &Reader, cx: &mut Cx) {
        if r.pages.is_empty() {
            return;
        }
        let record = self.store.records.entry(r.path.clone()).or_default();
        record.page = r.page();
        // Reaching the end finishes it; going back in starts it again.
        record.read = r.at + 1 == r.spreads.len();
        self.changed(cx);
    }

    fn moved(&mut self, cx: &mut Cx) {
        if let Some(r) = self.reader.take() {
            self.keep_place(&r, cx);
            self.reader = Some(r);
        }
    }

    pub fn turn(&mut self, by: i32, cx: &mut Cx) {
        let still = self.still;
        let Some(r) = &mut self.reader else { return };
        let to = r.at as i64 + by as i64;
        if by == 0 || !(0..r.spreads.len() as i64).contains(&to) {
            return;
        }
        let from = r.spreads[r.at];
        r.at = to as usize;
        r.pan = pt(0.0, 0.0);
        r.zoom = 1.0;
        r.turn = (!still).then(|| Turn { from, start: Instant::now(), hold: None });
        self.moved(cx);
    }

    /// A key held down turns pages one after another rather than starting each and dropping it.
    pub fn turn_key(&mut self, by: i32, repeat: bool, cx: &mut Cx) {
        if !(repeat && self.reader.as_ref().is_some_and(|r| r.turn.is_some())) {
            self.turn(by, cx);
        }
    }

    pub fn go_to(&mut self, page: usize, cx: &mut Cx) {
        let Some(r) = &mut self.reader else { return };
        if let Some(at) = r.spreads.iter().position(|s| s.has(page))
            && at != r.at
        {
            r.at = at;
            r.turn = None;
            self.moved(cx);
        }
    }

    pub fn scrub(&mut self, f: f32, cx: &mut Cx) {
        if let Some(r) = &self.reader {
            let last = r.pages.len().saturating_sub(1);
            self.go_to((f.clamp(0.0, 1.0) * last as f32).round() as usize, cx);
        }
    }

    pub fn set_single(&mut self, single: bool, cx: &mut Cx) {
        self.store.single = single;
        if let Some(r) = &mut self.reader {
            r.arrange(single);
        }
        self.changed(cx);
    }

    pub fn marked(&self) -> bool {
        self.reader.as_ref().is_some_and(|r| {
            let (Some(s), Some(record)) = (r.spreads.get(r.at), self.store.records.get(&r.path)) else { return false };
            record.marks.iter().any(|&m| s.has(m))
        })
    }

    pub fn toggle_mark(&mut self, cx: &mut Cx) {
        let marked = self.marked();
        let Some(r) = &self.reader else { return };
        let Some(s) = r.spreads.get(r.at).copied() else { return };
        let marks = &mut self.store.records.entry(r.path.clone()).or_default().marks;
        if marked {
            marks.retain(|&m| !s.has(m));
        } else {
            marks.insert(s.first());
        }
        self.changed(cx);
    }

    pub fn zoom_by(&mut self, k: f32) {
        self.zoom_to(self.reader.as_ref().map_or(1.0, |r| r.zoom * k));
    }

    pub fn zoom_to(&mut self, zoom: f32) {
        let Some(r) = &mut self.reader else { return };
        let zoom = zoom.clamp(1.0, 5.0);
        let k = zoom / r.zoom;
        r.pan = pt(r.pan.x * k, r.pan.y * k);
        r.zoom = zoom;
        self.pan_by(0.0, 0.0);
    }

    fn pan_by(&mut self, dx: f32, dy: f32) {
        let table = self.table();
        let Some(r) = &mut self.reader else { return };
        let Some(s) = r.spreads.get(r.at) else { return };
        let b = Layout::new(&r.pages, s, table, r.zoom, pt(0.0, 0.0)).rect();
        let (mx, my) = (((b.w - table.w) / 2.0).max(0.0), ((b.h - table.h) / 2.0).max(0.0));
        r.pan = pt((r.pan.x + dx).clamp(-mx, mx), (r.pan.y + dy).clamp(-my, my));
    }

    fn wheel(&mut self, e: &Event, cx: &mut Cx) {
        let Some(r) = &mut self.reader else { return };
        if r.zoom > 1.0 {
            let k = if e.precise { 1.0 } else { 12.0 };
            return self.pan_by(e.delta.x * k, e.delta.y * k);
        }
        if !e.precise {
            // A wheel has notches: one a page, once the last has landed.
            let by = e.delta.y + e.delta.x;
            if by != 0.0 && r.turn.is_none() {
                self.turn(if by < 0.0 { 1 } else { -1 }, cx);
            }
            return;
        }
        if e.phase == Phase::Began {
            (r.swipe, r.swiped) = (0.0, false);
        }
        if e.momentum != Phase::None || r.swiped {
            return;
        }
        if e.delta.x.abs() > e.delta.y.abs() {
            r.swipe += e.delta.x;
        }
        if r.swipe.abs() > 36.0 {
            r.swiped = true;
            let by = if r.swipe < 0.0 { 1 } else { -1 };
            self.turn(by, cx);
        }
    }

    /// Reads what the open spread needs, then its neighbours, sharp enough for the size they're at.
    pub fn load_pages(&mut self, cx: &mut Cx) {
        let table = self.table();
        let scale = cx.scale_factor();
        let Some(r) = &mut self.reader else { return };
        if r.busy || r.pages.is_empty() {
            return;
        }
        let near = r.at.saturating_sub(2)..(r.at + 4).min(r.spreads.len());
        let (first, last) = (r.spreads[near.start].first(), r.spreads[near.end - 1].last());
        r.pictures.retain(|p, _| (first..=last).contains(p));
        r.asked.retain(|p, _| (first..=last).contains(p));

        let mut jobs: Vec<(usize, u32)> = Vec::new();
        for at in [Some(r.at), Some(r.at + 1), r.at.checked_sub(1), Some(r.at + 2)].into_iter().flatten() {
            let Some(s) = r.spreads.get(at) else { continue };
            let zoom = if at == r.at { r.zoom } else { 1.0 };
            let h = Layout::new(&r.pages, s, table, zoom, pt(0.0, 0.0)).h * scale;
            for p in s.first()..=s.last() {
                // Pixel for pixel at rest; in steps while zooming, so a pinch doesn't read the page every frame.
                let want = if zoom > 1.0 { (h / 512.0).ceil() as u32 * 512 } else { h.round() as u32 };
                let want = want.min(r.pages[p].h);
                if r.asked.get(&p).is_none_or(|&had| had < want || had > want * 3 / 2) {
                    jobs.push((p, want));
                }
            }
            if !jobs.is_empty() {
                break;
            }
        }
        if jobs.is_empty() {
            return;
        }
        r.busy = true;
        r.asked.extend(jobs.iter().copied());
        let (path, serial) = (r.path.clone(), r.serial);
        let pages: Vec<Page> = jobs.iter().map(|j| r.pages[j.0]).collect();
        let work = move || {
            let read = archive::read(&path, &pages);
            std::thread::scope(|s| {
                let done: Vec<_> = read
                    .iter()
                    .map(|(i, bytes)| {
                        let (page, want) = jobs[*i];
                        let longest = want.max((want as f32 * pages[*i].aspect()).ceil() as u32);
                        s.spawn(move || (page, decode::pixels(bytes, longest)))
                    })
                    .collect();
                done.into_iter().filter_map(|t| t.join().ok()).collect::<Vec<_>>()
            })
        };
        cx.spawn(&cx.entity(), work, move |this: &mut App, done, _| {
            let Some(r) = this.reader.as_mut().filter(|r| r.serial == serial) else { return };
            r.busy = false;
            r.pictures.extend(done.into_iter().filter_map(|(p, pic)| Some((p, pic?))));
        });
    }

    fn linen(&self) -> Node {
        let linen = self.tex.linen.clone();
        canvas(move |c, b| {
            texture::fill(c, &linen, b, 0.0, 0.0);
            let lamp = [(0.0, Color::WHITE.alpha(0.10)), (0.45, Color::WHITE.alpha(0.02)), (1.0, Color::BLACK.alpha(0.0))];
            c.rect_gradient(b, 0.0, &Gradient::radial(&lamp).center(0.5, 0.42));
            let dusk = [(0.0, Color::BLACK.alpha(0.0)), (0.5, Color::BLACK.alpha(0.04)), (1.0, Color::BLACK.alpha(0.52))];
            c.rect_gradient(b, 0.0, &Gradient::radial(&dusk).center(0.5, 0.45));
        })
        .absolute()
        .inset(0)
    }

    /// Everything under the toolbar.
    pub fn body(&mut self, cx: &mut Cx) -> Node {
        let mut p = 1.0;
        let mut closing = false;
        if let Some(f) = &self.flight {
            p = f.start.elapsed().as_secs_f32() / FLY;
            closing = f.closing;
            if closing && p >= 1.0 {
                self.flight = None;
            } else if p < 1.0 {
                cx.next_frame(&cx.entity::<App>());
            }
        }
        let p = ease(p);
        let landed = p >= 1.0;
        let flying = self.flight.is_some();

        let shelves = (self.reader.is_none() || (flying && !landed)).then(|| self.shelves());
        let cloth = if closing && flying { 1.0 - p } else { p };
        let linen = (self.reader.is_some() || (flying && closing)).then(|| self.linen().opacity(cloth));

        let book = self.reader.is_some().then(|| self.book(landed, cx)).flatten();
        // Once the open book has faded in over it, the cover has done its part.
        if self.reader.as_ref().is_some_and(|r| r.revealed.is_some_and(|t| t.elapsed().as_secs_f32() >= REVEAL)) {
            self.flight = None;
        }
        let table = self.table();
        let cover = self.flight.as_ref().map(|f| {
            let aspect = f.from.w / f.from.h;
            let h = table.h.min(table.w / aspect);
            let w = h * aspect;
            let open = Rect::new(table.x + (table.w - w) / 2.0, table.y + (table.h - h) / 2.0, w, h);
            let t = if f.closing { 1.0 - p } else { p };
            let m = move |a: f32, b: f32| a + (b - a) * t;
            let (from, picture) = (f.from, f.cover.clone());
            canvas(move |c, b| {
                let r = Rect::new(b.x + m(from.x, open.x), b.y + m(from.y, open.y), m(from.w, open.w), m(from.h, open.h));
                book::drop_shadow(c, r);
                match &picture {
                    Some(p) => c.image(p, Rect::new(0.0, 0.0, p.width() as f32, p.height() as f32), r),
                    None => c.rect(r, rgb(0xb9b4aa)),
                }
                book::spine(c, r);
            })
            .absolute()
            .inset(0)
            .passthrough()
        });
        let edge = Gradient::linear(180.0, &[(0.0, Color::BLACK.alpha(0.42)), (1.0, Color::TRANSPARENT)]);
        stack()
            .absolute()
            .top(TOOLBAR)
            .left(0)
            .right(0)
            .bottom(0)
            .clip()
            .child(shelves)
            .child(linen)
            .child(cover)
            .child(book)
            .child(col().absolute().top(0).left(0).right(0).h(7).bg_gradient(edge).passthrough())
    }

    fn book(&mut self, landed: bool, cx: &mut Cx) -> Option<Node> {
        let table = self.table();
        let flying = self.flight.is_some();
        let marked = self.marked();
        let r = self.reader.as_mut()?;
        let to = *r.spreads.get(r.at)?;
        let ready = (to.first()..=to.last()).all(|p| r.pictures.contains_key(&p) || (r.asked.contains_key(&p) && !r.busy));
        if r.revealed.is_none() && landed && ready {
            r.revealed = Some(Instant::now());
        }
        let shown = if flying { ease(r.revealed?.elapsed().as_secs_f32() / REVEAL) } else { 1.0 };
        if shown < 1.0 {
            cx.next_frame(&cx.entity::<App>());
        }

        let mut t = 1.0;
        let mut from = to;
        if let Some(turn) = &r.turn {
            t = turn.hold.unwrap_or_else(|| turn.start.elapsed().as_secs_f32() / TURN);
            from = turn.from;
            if t >= 1.0 {
                r.turn = None;
                (t, from) = (1.0, to);
            } else if turn.hold.is_none() {
                cx.next_frame(&cx.entity::<App>());
            }
        }
        let layout = Layout::new(&r.pages, &to, table, r.zoom, r.pan).rect();
        let still = r.turn.is_none();
        let zoomed = r.zoom > 1.0;
        let scene = Scene { pages: r.pages.clone(), pictures: r.pictures.clone(), from, to, t, zoom: r.zoom, pan: r.pan };
        let hang = if marked && still { 58.0 } else { 0.0 };
        let ribbon = canvas(|c, b| {
            if b.h < 2.0 {
                return;
            }
            chrome::ribbon(c, Rect::new(b.x + 2.0, b.y + 1.0, b.w, b.h), rgba(0x00000040));
            chrome::ribbon(c, b, rgb(0xa81c1a));
            let sheen = [(0.0, rgba(0x00000040)), (0.25, rgba(0xffffff26)), (0.6, rgba(0xffffff00)), (1.0, rgba(0x00000033))];
            c.rect_gradient(Rect::new(b.x, b.y, b.w, (b.h - b.w * 0.42).max(0.0)), 0.0, &Gradient::linear(90.0, &sheen));
        })
        .key("ribbon")
        .absolute()
        .top(layout.y - 3.0)
        .left(layout.x + layout.w - 48.0)
        .w(18)
        .h(hang)
        .transition(if still { Spring::SNAPPY } else { Spring::NONE })
        .passthrough();

        Some(
            stack()
                .key("book")
                .absolute()
                .inset(0)
                .opacity(shown)
                .label("Page")
                .cursor(if zoomed { Cursor::Grab } else { Cursor::Arrow })
                .child(canvas(move |c, b| scene.paint(c, Rect::new(b.x + table.x, b.y + table.y, table.w, table.h))).absolute().inset(0))
                .child(ribbon)
                .on_click(|this: &mut App, e, cx| {
                    if this.reader.as_ref().is_some_and(|r| r.zoom <= 1.0) {
                        this.turn(if e.pos.x < this.size.w / 2.0 { -1 } else { 1 }, cx);
                    }
                })
                .on_drag(|this: &mut App, e, _| {
                    let Some(r) = this.reader.as_mut().filter(|r| r.zoom > 1.0) else { return };
                    let last = r.drag.replace(e.pos).filter(|_| e.phase != Phase::Began).unwrap_or(e.pos);
                    this.pan_by(e.pos.x - last.x, e.pos.y - last.y);
                })
                .on_wheel(|this: &mut App, e, cx| this.wheel(e, cx))
                .on_pinch(|this: &mut App, e, _| this.zoom_by(1.0 + e.value)),
        )
    }

    pub fn changed(&mut self, cx: &mut Cx) {
        self.save = Some(cx.after(Duration::from_millis(400), &cx.entity(), |this: &mut App, cx| {
            let (store, dir) = (this.store.clone(), this.dir.clone());
            cx.spawn(&cx.entity(), move || store.save(&dir), |_: &mut App, result, _| {
                if let Err(e) = result {
                    eprintln!("library not saved: {e}");
                }
            });
        }));
    }
}
