//! The strip of small pages at the lower side of the reader, and the bubble with a page that hangs
//! below the display while a hand moves along the track.

use crate::chrome::TOOLBAR;
use crate::motion::{Roll, Spring};
use crate::press::{Card, Mark, Plate, Texture};
use crate::reader::{FOOT, Place, Reader};
use std::collections::{HashMap, HashSet};

/// The height of a page in the strip and in the bubble, and of the small picture for both.
const PAGE: f32 = 90.0;
const LARGE: f32 = 172.0;
pub const SMALL: f32 = 260.0;
/// The space around the pages, between two of them, and below the strip.
const PAD: f32 = 14.0;
const SPACE: f32 = 13.0;
const UNDER: f32 = 14.0;
/// The strip comes when the pointer is this near to the lower side of the window. It goes some time
/// after the pointer has left it.
const NEAR: f32 = 54.0;
const STAYS: f32 = 0.30;
/// How far beside the strip the pictures are made, in widths of the strip, and how many stay.
const AHEAD: f32 = 1.5;
const KEEP: usize = 300;
/// How many pages around the present one get their small picture before somebody wants to see it.
const EARLY: usize = 110;

/// The pages that show together, as one thing in the strip.
#[derive(Clone, Debug, PartialEq)]
struct Leaflet {
    pages: Vec<usize>,
    /// The width of each page.
    wide: Vec<f32>,
    x: f32,
    w: f32,
}

/// A hand on the track of the display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrub {
    /// Where it is on the track, from 0 to 1, and in the window.
    pub part: f32,
    pub x: f32,
    pub page: usize,
}

#[derive(Default)]
pub struct Strip {
    /// What the leaflets are made of.
    made: Option<(u64, usize, usize, bool, bool, bool)>,
    leaflets: Vec<Leaflet>,
    wide: f32,
    pub roll: Roll,
    thumbs: HashMap<usize, Option<Texture>>,
    mixes: HashMap<usize, Spring>,
    asked: HashSet<usize>,
    /// Whether the pointer is near, and how long it is away.
    near: bool,
    away: f32,
    pub pointer: Option<(f32, f32)>,
    lifts: HashMap<usize, (Spring, Spring)>,
    /// The leaflet with the present page.
    at: Option<usize>,
    /// The last place of a hand on the track, and how much the bubble is there.
    last: Option<Scrub>,
    bubble: Spring,
}

impl Strip {
    /// Tells where the pointer is in the reader.
    pub fn point(&mut self, at: Option<(f32, f32)>, r: &Reader) {
        self.pointer = at;
        let far = if self.near { FOOT + 4.0 } else { NEAR };
        self.near = at.is_some_and(|(_, y)| y > r.h - far);
        if self.near {
            self.away = 0.0;
        }
    }

    /// Whether the pointer wants the strip.
    pub fn is_wanted(&self) -> bool {
        self.near || self.away < STAYS && self.away > 0.0
    }

    pub fn forget(&mut self) {
        *self = Strip::default();
    }

    /// Makes the leaflets of the open comic.
    fn fill(&mut self, r: &Reader) {
        let made = (r.id, r.count, r.faces.len(), r.known, r.single, r.backwards);
        if self.made == Some(made) {
            return;
        }
        if self.made.is_some_and(|m| m.0 != made.0) {
            self.forget();
        }
        self.made = Some(made);
        self.leaflets.clear();
        let mut x = PAD;
        let mut all: Vec<Vec<usize>> = Vec::new();
        for s in 0..r.book.spreads {
            // The back of a wide cover is not a page of its own.
            let pages: Vec<usize> = r.pages_of(s).into_iter().filter(|&p| s == 0 || p != 0).collect();
            if !pages.is_empty() {
                all.push(pages);
            }
        }
        // From right to left, the last pages come first.
        if r.backwards {
            all.reverse();
            all.iter_mut().for_each(|p| p.reverse());
        }
        for pages in all {
            let wide: Vec<f32> = pages.iter().map(|&p| (r.width_of(p).clamp(0.2, 2.5) * PAGE).round()).collect();
            let w = wide.iter().sum();
            self.leaflets.push(Leaflet { pages, wide, x, w });
            x += w + SPACE;
        }
        self.wide = x - SPACE + PAD;
        self.lifts.clear();
        self.at = None;
    }

    /// Where the strip is in the window.
    pub fn place(&self, r: &Reader) -> Place {
        let w = self.wide.min(r.w - 32.0).max(80.0);
        let h = PAGE + PAD * 2.0;
        Place { x: ((r.w - w) / 2.0).round(), y: r.h + 10.0 - (h + UNDER + 10.0) * r.foot.at, w, h }
    }

    /// The leaflet at a place in the window.
    fn hit(&self, x: f32, y: f32, r: &Reader) -> Option<usize> {
        let p = self.place(r);
        if r.foot.at < 0.6 || !(p.x..p.x + p.w).contains(&x) || !(p.y..p.y + p.h).contains(&y) {
            return None;
        }
        let x = x - p.x + self.roll.at;
        self.leaflets.iter().position(|l| (l.x - SPACE / 2.0..l.x + l.w + SPACE / 2.0).contains(&x))
    }

    /// The first page at a place in the window.
    pub fn page_at(&self, x: f32, y: f32, r: &Reader) -> Option<usize> {
        self.hit(x, y, r).and_then(|i| self.leaflets[i].pages.iter().min().copied())
    }

    /// The pages below the pointer.
    pub fn hot(&self, r: &Reader) -> Option<&[usize]> {
        let (x, y) = self.pointer?;
        self.hit(x, y, r).map(|i| &self.leaflets[i].pages[..])
    }

    fn leaflet_of(&self, page: usize) -> Option<usize> {
        self.leaflets.iter().position(|l| l.pages.contains(&page))
    }

    /// Moves the strip for `dt` seconds. True while something moves.
    pub fn step(&mut self, dt: f32, r: &Reader, scrub: Option<Scrub>) -> bool {
        let mut moves = false;
        if !self.near && self.away < STAYS && r.foot.goal > 0.0 {
            self.away += dt;
            moves = true;
        }
        let still = r.still;
        let mut go = |s: &mut Spring, goal: f32, k: f32| {
            if still {
                *s = Spring::rest(goal);
            }
            moves |= s.go(goal, k, 0.004, dt);
        };
        if scrub.is_some() {
            self.last = scrub;
        }
        go(&mut self.bubble, if scrub.is_some() { 1.0 } else { 0.0 }, if scrub.is_some() { 24.0 } else { 18.0 });
        if r.known {
            self.fill(r);
        }
        let shows = r.foot.at > 0.0 || r.foot.goal > 0.0;
        if !shows && self.bubble.at == 0.0 {
            return moves;
        }
        self.fill(r);
        let p = self.place(r);
        self.roll.fit(self.wide - p.w, p.w);
        let page = if r.has_start() { r.start } else { r.page() };
        let at = self.leaflet_of(page);
        if at != self.at || !shows {
            let comes = self.at.is_none() || r.foot.at == 0.0;
            self.at = at;
            if let Some(l) = at.map(|i| &self.leaflets[i]) {
                let to = l.x + l.w / 2.0 - p.w / 2.0;
                if comes {
                    self.roll.jump(to);
                } else if l.x < self.roll.at + PAD || l.x + l.w > self.roll.at + p.w - PAD {
                    self.roll.go(to);
                }
            }
        }
        let hot = self.pointer.filter(|_| !self.roll.is_moving()).and_then(|(x, y)| self.hit(x, y, r));
        for i in hot.into_iter().chain(at) {
            self.lifts.entry(i).or_default();
        }
        for (&i, (lift, ring)) in &mut self.lifts {
            go(lift, if hot == Some(i) { 1.0 } else { 0.0 }, 20.0);
            go(ring, if at == Some(i) { 1.0 } else { 0.0 }, 20.0);
        }
        self.lifts.retain(|&i, (l, r)| l.at != 0.0 || r.at != 0.0 || hot == Some(i) || at == Some(i));
        for (p, m) in &mut self.mixes {
            go(m, if matches!(self.thumbs.get(p), Some(Some(_))) { 1.0 } else { 0.0 }, 16.0);
        }
        moves | self.roll.step(dt)
    }

    /// The pages whose pictures must be made next: first the ones that show.
    pub fn wants(&mut self, r: &Reader, most: usize) -> Vec<usize> {
        if self.asked.len() >= most || r.count == 0 {
            return Vec::new();
        }
        let mut all: Vec<(i64, usize)> = Vec::new();
        if let Some(s) = self.last.filter(|_| self.bubble.at > 0.0) {
            let near = |p: usize| p.abs_diff(s.page) as i64;
            all.extend((s.page.saturating_sub(4)..(s.page + 6).min(r.count)).map(|p| (near(p) - 100_000, p)));
        }
        if r.foot.goal > 0.0 {
            let w = self.place(r).w;
            let mid = self.roll.end() + w / 2.0;
            for l in &self.leaflets {
                let far = (l.x + l.w / 2.0 - mid).abs();
                if far < w * (0.5 + AHEAD) {
                    all.extend(l.pages.iter().map(|&p| (far as i64, p)));
                }
            }
        }
        // The other ones come while nothing else is to do, so a hand on the track always sees pages.
        if r.known && r.fly.at >= 1.0 && r.book.leaves.is_empty() && r.is_quiet() {
            let here = r.page();
            all.extend((here.saturating_sub(EARLY)..(here + EARLY).min(r.count)).map(|p| (100_000 + here.abs_diff(p) as i64, p)));
        }
        all.retain(|(_, p)| !self.thumbs.contains_key(p) && !self.asked.contains(p));
        all.sort();
        let mut seen = HashSet::new();
        all.retain(|a| seen.insert(a.1));
        let room = most - self.asked.len();
        let out: Vec<usize> = all.into_iter().take(room).map(|a| a.1).collect();
        self.asked.extend(&out);
        out
    }

    pub fn take(&mut self, id: u64, page: usize, thumb: Option<Texture>) {
        if self.made.is_none_or(|m| m.0 != id) {
            return;
        }
        self.asked.remove(&page);
        self.thumbs.insert(page, thumb);
        self.mixes.entry(page).or_default();
        if self.thumbs.len() > KEEP {
            // The ones far from the present page can be made again.
            let here = self.at.and_then(|i| self.leaflets.get(i)).and_then(|l| l.pages.first().copied()).unwrap_or(page);
            self.thumbs.retain(|p, _| p.abs_diff(here) < KEEP / 3 || p.abs_diff(page) < 8);
            self.mixes.retain(|p, _| self.thumbs.contains_key(p));
        }
    }

    pub fn is_busy(&self) -> bool {
        !self.asked.is_empty()
    }

    fn page_card(&self, page: usize, at: [f32; 4], px: f32) -> Card {
        Card {
            at: at.map(|v| v * px),
            flat: true,
            radius: 1.0 * px,
            shadow: 0.0,
            paper: 0x8f9196,
            mix: self.mixes.get(&page).map_or(0.0, |m| m.at.clamp(0.0, 1.0)),
            picture: self.thumbs.get(&page).cloned().flatten(),
            ..Card::default()
        }
    }

    /// Some pages side by side, with one shadow and one ring. `at` is their upper left corner and their
    /// height.
    fn sheet(&self, out: &mut Vec<Card>, pages: &[usize], wide: &[f32], [x, y, h]: [f32; 3], ring: f32, px: f32) {
        let w: f32 = wide.iter().sum();
        out.push(Card { at: [x, y, w, h].map(|v| v * px), flat: true, radius: 1.0 * px, ring, paper: 0x3a3d42, mix: 0.0, shadow: 0.9, ..Card::default() });
        let mut x = x;
        for (&p, &w) in pages.iter().zip(wide) {
            out.push(self.page_card(p, [x, y, w, h], px));
            x += w;
        }
    }

    /// The plates for the card: the strip, and the bubble.
    pub fn plates(&self, r: &Reader) -> Vec<Plate> {
        let px = r.scale;
        let mut out = Vec::new();
        if r.foot.at > 0.0 && !self.leaflets.is_empty() {
            let p = self.place(r);
            let (mut cards, mut marks) = (Vec::new(), Vec::new());
            for (i, l) in self.leaflets.iter().enumerate() {
                let x = l.x - self.roll.at;
                if x > p.w + 20.0 || x + l.w < -20.0 {
                    continue;
                }
                let (lift, ring) = self.lifts.get(&i).map_or((0.0, 0.0), |(l, r)| (l.at, r.at));
                // The page under the pointer comes up a little.
                let k = 1.0 + 0.07 * lift;
                let wide: Vec<f32> = l.wide.iter().map(|w| w * k).collect();
                let (w, h) = (l.w * k, PAGE * k);
                let (x, y) = (p.x + x - (w - l.w) / 2.0, p.y + PAD + PAGE - h - 2.0 * lift);
                self.sheet(&mut cards, &l.pages, &wide, [x, y, h], ring.clamp(0.0, 1.0), px);
                if l.pages.iter().any(|m| r.marks.contains(m)) {
                    marks.push(Mark { at: [x + w - 20.0, y - 3.0, 14.0, 26.0].map(|v| v * px), ribbon: true, on: 1.0, light: 1.0 });
                }
            }
            // How much of the pages is beyond each side.
            let more = [self.roll.at, self.roll.most - self.roll.at].map(|v| (v / 24.0).clamp(0.0, 1.0));
            out.push(Plate { at: [p.x, p.y, p.w, p.h].map(|v| v * px), radius: 11.0 * px, opacity: 1.0, arrow: -1.0, more, cards, marks });
        }
        if let Some(s) = self.last.filter(|_| self.bubble.at > 0.0) {
            let on = self.bubble.at.clamp(0.0, 1.0);
            let mut pages = r.pages_of(r.spread_of(s.page));
            if r.backwards {
                pages.reverse();
            }
            let wide: Vec<f32> = pages.iter().map(|&p| (r.width_of(p) * LARGE).round()).collect();
            let w = wide.iter().sum::<f32>() + 20.0;
            let x = (s.x - w / 2.0).clamp(12.0, (r.w - w - 12.0).max(12.0)).round();
            let y = TOOLBAR + 13.0 - 10.0 * (1.0 - on);
            let mut cards = Vec::new();
            self.sheet(&mut cards, &pages, &wide, [x + 10.0, y + 10.0, LARGE], 0.0, px);
            cards.iter_mut().for_each(|c| (c.opacity, c.shadow) = (on, c.shadow * on));
            out.push(Plate { at: [x, y, w, LARGE + 20.0].map(|v| v * px), radius: 9.0 * px, opacity: on, arrow: s.x * px, more: [0.0; 2], cards, marks: Vec::new() });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leaves::Size;
    use crate::reader::{Pic, Ways};

    fn reader(sizes: &[Size], backwards: bool) -> Reader {
        let mut r = Reader::new(1180.0, 760.0, 62.0, 1.0);
        r.touch(std::path::Path::new("/c/a.cbz"), Ways { single: false, backwards, panels: false, strip: true }, 0, [2].into(), None);
        r.open(None, 1.0);
        r.opened(r.id, sizes.len());
        for (n, &size) in sizes.iter().enumerate() {
            r.paged(r.id, n, Some(Pic { size, ..Pic::default() }));
        }
        r.sized(r.id, sizes.to_vec());
        (0..200).for_each(|i| _ = r.step(0.01, i as f64 * 0.01, true));
        r.foot.send(1.0, 0.001, 1.0);
        r.step(0.01, 3.0, true);
        r
    }

    #[test]
    fn the_leaflets_of_a_comic_are_its_spreads() {
        let (tall, wide) = (Size { w: 200, h: 300 }, Size { w: 400, h: 300 });
        let mut s = Strip::default();
        s.step(0.01, &reader(&[tall, tall, tall, wide, tall], false), None);
        let pages: Vec<_> = s.leaflets.iter().map(|l| l.pages.clone()).collect();
        assert_eq!(pages, [vec![0], vec![1, 2], vec![3], vec![4]]);
        assert_eq!(s.leaflets[2].w, 120.0);
        // The back of a wide cover has no leaflet.
        s.step(0.01, &reader(&[wide, tall, tall], false), None);
        assert_eq!(s.leaflets.len(), 2);
        // From right to left the last pages come first.
        s.step(0.01, &reader(&[tall; 4], true), None);
        assert_eq!(s.leaflets[1].pages, [2, 1]);
    }

    #[test]
    fn the_strip_finds_pages_and_asks_for_their_pictures() {
        let r = reader(&[Size { w: 200, h: 300 }; 60], false);
        let mut s = Strip::default();
        s.step(0.01, &r, None);
        let p = s.place(&r);
        assert!(p.y + p.h == r.h - UNDER && p.w == r.w - 32.0);
        assert_eq!(s.page_at(p.x + s.leaflets[1].x + 70.0, p.y + 40.0, &r), Some(1));
        assert_eq!(s.page_at(p.x + 5.0, 300.0, &r), None);
        let first = s.wants(&r, 3);
        assert_eq!(first.len(), 3);
        assert!(s.wants(&r, 3).is_empty());
        first.iter().for_each(|&n| s.take(r.id, n, None));
        assert!(!s.is_busy() && !s.wants(&r, 3).contains(&first[0]));
        let plate = s.plates(&r).remove(0);
        assert!(plate.cards.len() > 20 && plate.marks.len() == 1);
        // A hand on the track gets a bubble with the pages there.
        s.step(0.1, &r, Some(Scrub { part: 0.5, x: 600.0, page: 30 }));
        let all = s.plates(&r);
        assert!(all.len() == 2 && all[1].arrow == 600.0 && all[1].cards.len() == 3);
        assert!(s.wants(&r, 9).contains(&30));
    }
}
