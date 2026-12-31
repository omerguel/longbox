//! The library: covers standing on walnut shelves.

use crate::app::App;
use crate::book;
use crate::chrome;
use crate::texture;
use crate::{archive, decode};
use coffee::*;
use std::path::PathBuf;

pub const ROW: f32 = 246.0;
const COVER: f32 = 186.0;
const SIDE: f32 = 34.0;
const SLOT: f32 = 152.0;
/// The front of the shelf, and how much of its top shows.
const LIP: f32 = 17.0;
const TOP: f32 = 13.0;
const PAPERBACK: f32 = 0.652;

impl App {
    pub fn columns(&self) -> usize {
        (((self.size.w - SIDE * 2.0) / SLOT) as usize).max(1)
    }

    fn rows(&self) -> usize {
        let filled = self.shown.len().div_ceil(self.columns());
        // Bare shelves down to the bottom of the window.
        filled.max(((self.size.h - chrome::TOOLBAR) / ROW).ceil() as usize)
    }

    pub fn shelves(&self) -> Node {
        let empty = (self.scanned && self.comics.is_empty()).then(|| {
            col()
                .absolute()
                .inset(0)
                .items_center()
                .justify_center()
                .child(chrome::aqua("Add Comics…").on_click(|this: &mut App, _, cx| this.pick(cx)))
        });
        stack()
            .size_full()
            .bg(rgb(0x3a2517))
            .child(
                list(self.rows())
                    .key("shelf")
                    .size_full()
                    .indicators()
                    .item_height(ROW)
                    .on_scroll(|_: &mut App, _, _| {})
                    .item(|this: &App, i| this.shelf(i)),
            )
            .child(empty)
    }

    fn shelf(&self, i: usize) -> Node {
        let (wall, plank) = (self.tex.wall.clone(), self.tex.plank.clone());
        let columns = self.columns();
        let slot = (self.size.w - SIDE * 2.0) / columns as f32;
        stack()
            .w_full()
            .h(ROW)
            .child(canvas(move |c, b| paint_shelf(c, b, &wall, &plank, i)).absolute().inset(0))
            .child(row().absolute().inset(0).px(SIDE).children((0..columns).map(|k| match i * columns + k {
                n if n < self.shown.len() => self.slot(n, slot),
                _ => col().w(slot),
            })))
    }

    fn cover_size(&self, n: usize, slot: f32) -> (f32, f32) {
        let cover = self.covers.get(&self.comics[self.shown[n]].path).and_then(Option::as_ref);
        let aspect = cover.map_or(PAPERBACK, |p| p.width() as f32 / p.height() as f32);
        let w = (COVER * aspect).min(slot - 18.0);
        (w, w / aspect)
    }

    /// Where a cover stands on the shelves, before they scroll.
    pub fn slot_frame(&self, n: usize) -> Option<Rect> {
        self.shown.get(n)?;
        let columns = self.columns();
        let slot = (self.size.w - SIDE * 2.0) / columns as f32;
        let (w, h) = self.cover_size(n, slot);
        let x = SIDE + (n % columns) as f32 * slot + (slot - w) / 2.0;
        Some(Rect::new(x, (n / columns + 1) as f32 * ROW - LIP - 4.0 - h, w, h))
    }

    fn slot(&self, n: usize, width: f32) -> Node {
        let comic = &self.comics[self.shown[n]];
        let cover = self.covers.get(&comic.path).cloned().flatten();
        let (w, h) = self.cover_size(n, width);
        let selected = self.selected == Some(n);
        let record = self.store.records.get(&comic.path);
        let (path, menu_path, hover_path) = (comic.path.clone(), comic.path.clone(), comic.path.clone());
        let state = match record {
            Some(r) if r.read => 0.0,
            Some(r) if r.page > 0 => 0.5,
            _ => 1.0,
        };
        col()
            .w(width)
            .h(ROW)
            .items_center()
            .justify_end()
            .pb(LIP + 4.0)
            .child(
                canvas(move |c, b| {
                    match &cover {
                        Some(p) => c.image(p, Rect::new(0.0, 0.0, p.width() as f32, p.height() as f32), b),
                        None => c.rect(b, rgb(0xb9b4aa)),
                    }
                    book::spine(c, b);
                    c.rect(Rect::new(b.x, b.y, b.w, 1.0), rgba(0xffffff4d));
                    c.rect(Rect::new(b.x + b.w - 1.0, b.y, 1.0, b.h), rgba(0x00000040));
                })
                .key(cover_key(&comic.path))
                .w(w)
                .h(h)
                .label(&comic.title)
                .ax_selected(selected)
                .shadow(if selected {
                    Shadow { x: 0.0, y: 0.0, blur: 7.0, spread: 3.0, color: rgb(0x6db4ff) }
                } else {
                    Shadow { x: 0.0, y: 3.0, blur: 9.0, spread: 0.0, color: rgba(0x000000b3) }
                })
                .active(|n| n.opacity(0.86))
                .on_hover(move |this: &mut App, e, _| {
                    if e.value > 0.5 {
                        this.hover = Some(hover_path.clone());
                    } else if this.hover.as_ref() == Some(&hover_path) {
                        this.hover = None;
                    }
                })
                .on_click(move |this: &mut App, _, cx| this.open(path.clone(), cx))
                .on_right_click(move |this: &mut App, _, cx| this.comic_menu(menu_path.clone(), cx)),
            )
            .child((state > 0.0).then(|| {
                canvas(move |c, b| gem(c, b, state)).absolute().bottom((LIP - 8.0) / 2.0).left((width - 8.0) / 2.0).w(8).h(8).passthrough()
            }))
    }

    /// Reads the covers on screen and a few shelves round it, nearest the top first.
    pub fn load_covers(&mut self, cx: &mut Cx) {
        const AT_ONCE: usize = 4;
        const KEEP: usize = 360;
        let columns = self.columns();
        let top = (cx.scroll_offset("shelf").y / ROW).max(0.0) as usize;
        let shelves = (self.size.h / ROW).ceil() as usize + 1;
        let near = top.saturating_sub(2) * columns..((top + shelves + 2) * columns).min(self.shown.len());
        if self.covers.len() > KEEP {
            let keep: std::collections::HashSet<PathBuf> = near.clone().map(|n| self.comics[self.shown[n]].path.clone()).collect();
            self.covers.retain(|p, _| keep.contains(p));
        }
        let seen = (top * columns).min(near.end)..near.end;
        for n in seen.chain(near) {
            if self.loading.len() >= AT_ONCE {
                return;
            }
            let path = &self.comics[self.shown[n]].path;
            if self.covers.contains_key(path) || self.loading.contains(path) {
                continue;
            }
            let path = path.clone();
            self.loading.insert(path.clone());
            let from = path.clone();
            cx.spawn(
                &cx.entity(),
                move || archive::cover(&from).and_then(|b| decode::pixels(&b, (COVER * 2.0 * 1.25) as u32)),
                move |this: &mut App, cover, _| {
                    this.loading.remove(&path);
                    this.covers.insert(path.clone(), cover);
                },
            );
        }
    }

    pub fn select(&mut self, n: usize, cx: &mut Cx) {
        if self.shown.is_empty() {
            self.selected = None;
            return;
        }
        let n = n.min(self.shown.len() - 1);
        self.selected = Some(n);
        let y = (n / self.columns()) as f32 * ROW;
        let (top, height) = (cx.scroll_offset("shelf").y, self.size.h - chrome::TOOLBAR);
        if y < top {
            cx.scroll_to("shelf", pt(0.0, y), true);
        } else if y + ROW > top + height {
            cx.scroll_to("shelf", pt(0.0, y + ROW - height), true);
        }
    }

    pub fn move_selection(&mut self, by: i64, cx: &mut Cx) {
        let n = match self.selected {
            Some(n) => n as i64 + by,
            None => 0,
        };
        if (0..self.shown.len() as i64).contains(&n) {
            self.select(n as usize, cx);
        }
    }
}

pub fn cover_key(path: &std::path::Path) -> String {
    format!("cover-{}", path.display())
}

fn paint_shelf(c: &mut Canvas, b: Rect, wall: &Pixels, plank: &Pixels, i: usize) {
    let shade = |a: f32| Color::BLACK.alpha(a);
    let light = |a: f32| Color::WHITE.alpha(a);
    let down = |stops: &[(f32, Color)]| Gradient::linear(180.0, stops);
    // Each shelf starts elsewhere in the grain, so the repeat doesn't line up.
    let shift = (i * 211) as f32;
    texture::fill(c, wall, b, shift, 0.0);
    // The shelf above keeps the light off the wall.
    c.rect_gradient(Rect::new(b.x, b.y, b.w, 74.0), 0.0, &down(&[(0.0, shade(0.62)), (0.25, shade(0.36)), (1.0, shade(0.0))]));
    let side = b.w.min(420.0) * 0.24;
    c.rect_gradient(Rect::new(b.x, b.y, side, b.h), 0.0, &Gradient::linear(90.0, &[(0.0, shade(0.38)), (1.0, shade(0.0))]));
    c.rect_gradient(Rect::new(b.x + b.w - side, b.y, side, b.h), 0.0, &Gradient::linear(270.0, &[(0.0, shade(0.38)), (1.0, shade(0.0))]));

    let y = b.y + b.h - LIP - TOP;
    c.rect_gradient(Rect::new(b.x, y - 26.0, b.w, 26.0), 0.0, &down(&[(0.0, shade(0.0)), (1.0, shade(0.26))]));
    texture::fill(c, plank, Rect::new(b.x, y, b.w, TOP), shift + 90.0, 0.0);
    c.rect_gradient(Rect::new(b.x, y, b.w, TOP), 0.0, &down(&[(0.0, shade(0.52)), (1.0, shade(0.10))]));
    let lip = Rect::new(b.x, y + TOP, b.w, LIP);
    texture::fill(c, plank, lip, shift, 13.0);
    c.rect_gradient(lip, 0.0, &down(&[(0.0, light(0.16)), (0.4, light(0.0)), (1.0, shade(0.34))]));
    c.rect(Rect::new(b.x, lip.y, b.w, 1.0), light(0.34));
    c.rect(Rect::new(b.x, lip.y + LIP - 1.0, b.w, 1.0), shade(0.55));
}

/// A small blue light: whole for a comic not begun, half for one not finished.
fn gem(c: &mut Canvas, b: Rect, full: f32) {
    let o = pt(b.x + b.w / 2.0, b.y + b.h / 2.0);
    let r = b.w / 2.0;
    c.circle(pt(o.x, o.y + 0.75), r + 0.5, rgba(0xffffff40));
    c.circle(o, r + 0.5, rgba(0x1a0e06d9));
    let blue = Gradient::linear(180.0, &[(0.0, rgb(0x2f7fe0)), (1.0, rgb(0x8fd4ff))]);
    let mut p = Path::new();
    if full >= 1.0 {
        p.arc(o, r - 0.5, 0.0, std::f32::consts::TAU).close();
    } else {
        p.arc(o, r - 0.5, 0.0, std::f32::consts::PI).close();
    }
    c.fill_gradient(&p, &blue);
    c.circle(pt(o.x, o.y - r * 0.42), r * 0.38, rgba(0xffffff80));
}
