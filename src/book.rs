//! The open book: which pages face each other, where they lie, and how a leaf turns.

use crate::archive::Page;
use coffee::*;
use std::collections::HashMap;
use std::rc::Rc;

/// One side of an open book: a page, or half of a picture that runs across both sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Half {
    pub page: usize,
    from: f32,
    to: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread {
    pub left: Option<Half>,
    pub right: Option<Half>,
}

impl Spread {
    pub fn first(&self) -> usize {
        self.left.or(self.right).map_or(0, |h| h.page)
    }
    pub fn last(&self) -> usize {
        self.right.or(self.left).map_or(0, |h| h.page)
    }
    pub fn has(&self, page: usize) -> bool {
        (self.first()..=self.last()).contains(&page)
    }
}

pub fn spreads(pages: &[Page], single: bool) -> Vec<Spread> {
    let whole = |page| Some(Half { page, from: 0.0, to: 1.0 });
    let mut out = Vec::new();
    let mut i = 0;
    while i < pages.len() {
        let s = if pages[i].wide() {
            Spread { left: Some(Half { page: i, from: 0.0, to: 0.5 }), right: Some(Half { page: i, from: 0.5, to: 1.0 }) }
        } else if single || i == 0 {
            Spread { left: None, right: whole(i) }
        } else if pages.get(i + 1).is_some_and(|p| !p.wide()) {
            Spread { left: whole(i), right: whole(i + 1) }
        } else {
            Spread { left: whole(i), right: None }
        };
        i = s.last() + 1;
        out.push(s);
    }
    out
}

/// Where a spread lies: its spine, its middle line, and the size of each side.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub spine: f32,
    pub cy: f32,
    pub h: f32,
    pub left: f32,
    pub right: f32,
}

impl Layout {
    pub fn new(pages: &[Page], s: &Spread, area: Rect, zoom: f32, pan: Point) -> Layout {
        let aspect = |h: Option<Half>| h.map_or(0.0, |h| pages[h.page].aspect() * (h.to - h.from));
        let (al, ar) = (aspect(s.left), aspect(s.right));
        let total = (al + ar).max(0.01);
        let h = area.h.min(area.w / total) * zoom;
        let x = area.x + area.w / 2.0 + pan.x - total * h / 2.0;
        Layout { spine: x + al * h, cy: area.y + area.h / 2.0 + pan.y, h, left: al * h, right: ar * h }
    }

    pub fn rect(&self) -> Rect {
        Rect::new(self.spine - self.left, self.top(), self.left + self.right, self.h)
    }

    fn top(&self) -> f32 {
        self.cy - self.h / 2.0
    }

    fn mix(&self, o: &Layout, t: f32) -> Layout {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Layout {
            spine: m(self.spine, o.spine),
            cy: m(self.cy, o.cy),
            h: m(self.h, o.h),
            left: m(self.left, o.left),
            right: m(self.right, o.right),
        }
    }
}

/// Everything one painted frame of the book needs.
pub struct Scene {
    pub pages: Rc<Vec<Page>>,
    pub pictures: HashMap<usize, Pixels>,
    pub from: Spread,
    pub to: Spread,
    /// 0 is `from` lying open, 1 is `to`.
    pub t: f32,
    pub zoom: f32,
    pub pan: Point,
}

const PAPER: u32 = 0xe4e2dc;

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn shade(a: f32) -> Color {
    Color::BLACK.alpha(a)
}

impl Scene {
    pub fn paint(&self, c: &mut Canvas, area: Rect) {
        let e = ease(self.t);
        let a = Layout::new(&self.pages, &self.from, area, self.zoom, self.pan);
        let b = Layout::new(&self.pages, &self.to, area, self.zoom, self.pan);
        let l = a.mix(&b, e);
        let forward = self.to.first() >= self.from.first();
        let turning = e > 0.0 && e < 1.0;
        let rest = if e >= 1.0 { self.to } else { self.from };

        // What lies flat while the leaf is in the air.
        let (left, right) = match (turning, forward) {
            (false, _) => (rest.left, rest.right),
            (true, true) => (self.from.left, self.to.right),
            (true, false) => (self.to.left, self.from.right),
        };
        let (lw, rw) = match (turning, forward) {
            (false, _) => (l.left, l.right),
            (true, true) => (a.left, b.right),
            (true, false) => (b.left, a.right),
        };

        let flat = Rect::new(l.spine - lw, l.top(), lw + rw, l.h);
        drop_shadow(c, flat);
        self.edges(c, &l, left.map(|_| lw), right.map(|_| rw), e);
        if let Some(half) = left {
            self.side(c, half, Rect::new(l.spine - lw, l.top(), lw, l.h));
        }
        if let Some(half) = right {
            self.side(c, half, Rect::new(l.spine, l.top(), rw, l.h));
        }
        if left.is_some() && right.is_some() {
            gutter(c, Rect::new(l.spine - lw, l.top(), lw, l.h), true);
            gutter(c, Rect::new(l.spine, l.top(), rw, l.h), false);
        } else if right.is_some() {
            spine(c, Rect::new(l.spine, l.top(), rw, l.h));
        }
        if turning {
            let (front, back) = if forward { (self.from.right, self.to.left) } else { (self.from.left, self.to.right) };
            let (fw, bw) = if forward { (a.right, b.left) } else { (a.left, b.right) };
            self.leaf(c, &l, front, back, fw, bw, e, if forward { 1.0 } else { -1.0 }, (lw, rw));
        }
    }

    fn picture(&self, c: &mut Canvas, half: Half, u0: f32, u1: f32, dst: Rect) {
        match self.pictures.get(&half.page) {
            Some(p) => {
                let (w, h) = (p.width() as f32, p.height() as f32);
                let at = |u: f32| (half.from + (half.to - half.from) * u) * w;
                c.image(p, Rect::new(at(u0), 0.0, at(u1) - at(u0), h), dst);
            }
            None => c.rect(dst, rgb(PAPER)),
        }
    }

    fn side(&self, c: &mut Canvas, half: Half, r: Rect) {
        self.picture(c, half, 0.0, 1.0, r);
    }

    /// The block of pages under each side, thick or thin by how far in the book is open.
    fn edges(&self, c: &mut Canvas, l: &Layout, left: Option<f32>, right: Option<f32>, e: f32) {
        let n = self.pages.len().max(1) as f32;
        let at = self.from.first() as f32 + (self.to.first() as f32 - self.from.first() as f32) * e;
        let most = (n / 9.0).clamp(2.0, 7.0);
        let mut pile = |x: f32, dir: f32, count: f32| {
            for i in (0..count.round() as i32).rev() {
                let d = i as f32 + 1.0;
                let tone = if i % 2 == 0 { rgb(0xc9c6be) } else { rgb(0x8f8c85) };
                let edge = if dir > 0.0 { x + d - 1.0 } else { x - d };
                c.rect(Rect::new(edge, l.top() + d * 0.5, 1.0, l.h - d), tone);
            }
        };
        if let Some(w) = right {
            pile(l.spine + w, 1.0, most * (1.0 - at / n));
        }
        if let Some(w) = left {
            pile(l.spine - w, -1.0, most * at / n);
        }
    }

    /// The turning page, drawn as thin upright slices of a sheet that bends behind its own lift.
    #[allow(clippy::too_many_arguments)]
    fn leaf(&self, c: &mut Canvas, l: &Layout, front: Option<Half>, back: Option<Half>, fw: f32, bw: f32, e: f32, dir: f32, under: (f32, f32)) {
        const N: usize = 140;
        let w = match (front, back) {
            (Some(_), Some(_)) => fw + (bw - fw) * e,
            (Some(_), None) => fw,
            _ => bw,
        };
        if w <= 0.0 {
            return;
        }
        let lift = (std::f32::consts::PI * e).sin();
        let depth = 9.0 * w;
        let (mut x, mut z) = (0.0f32, 0.0f32);
        let mut points = Vec::with_capacity(N + 1);
        for i in 0..=N {
            let s = i as f32 / N as f32;
            let angle = std::f32::consts::PI * e + 0.75 * lift * (0.5 - s);
            let k = depth / (depth - z);
            points.push((x * k, k, angle));
            x += angle.cos() * w / N as f32;
            z += angle.sin().max(0.0) * w / N as f32;
        }

        // The shadow it throws on the page ahead of it.
        let tip = points[N].0;
        let reach = w * 0.22 * lift;
        let limit = if tip * dir > 0.0 { under.1 } else { under.0 };
        let (x0, x1) = if tip > 0.0 { (tip.min(limit), (tip + reach).min(limit)) } else { (tip.max(-limit), (tip - reach).max(-limit)) };
        if (x1 - x0).abs() > 1.0 {
            let (p, q) = (l.spine + x0 * dir, l.spine + x1 * dir);
            let stops = [(0.0, shade(0.42 * lift)), (1.0, shade(0.0))];
            let g = Gradient::linear(if q > p { 90.0 } else { 270.0 }, &stops);
            c.rect_gradient(Rect::new(p.min(q), l.top(), (q - p).abs(), l.h), 0.0, &g);
        }

        for i in 0..N {
            let ((x0, k0, angle), (x1, k1, _)) = (points[i], points[i + 1]);
            let (p, q) = (l.spine + x0 * dir, l.spine + x1 * dir);
            let strip = Rect::new(p.min(q), l.cy - l.h / 2.0 * (k0 + k1) / 2.0, (q - p).abs(), l.h * (k0 + k1) / 2.0);
            if strip.w < 0.05 {
                continue;
            }
            let (s0, s1) = (i as f32 / N as f32, (i + 1) as f32 / N as f32);
            let up = angle.cos() > 0.0;
            // Seen from the front, a right-hand page starts at the spine; every other face ends there.
            let (u0, u1) = if up == (dir > 0.0) { (s0, s1) } else { (1.0 - s1, 1.0 - s0) };
            match if up { front } else { back } {
                Some(half) => self.picture(c, half, u0, u1, strip),
                None => c.rect(strip, rgb(PAPER)),
            }
            let dark = if up { 0.34 * angle.sin().max(0.0) } else { 0.20 * angle.sin().max(0.0) };
            let crease = 0.30 * (1.0 - s0 / 0.09).max(0.0);
            c.rect(strip, shade((dark + crease).min(0.6)));
        }
    }
}

/// A soft shadow under a flat sheet.
pub fn drop_shadow(c: &mut Canvas, r: Rect) {
    for i in (1..=12).rev() {
        let d = i as f32 * 2.0;
        c.rounded(Rect::new(r.x - d, r.y - d + 9.0, r.w + d * 2.0, r.h + d * 2.0), d + 2.0, shade(0.042));
    }
}

/// Where a page dips into the binding.
fn gutter(c: &mut Canvas, r: Rect, left: bool) {
    let w = r.w * 0.13;
    let x = if left { r.x + r.w - w } else { r.x };
    let g = Gradient::linear(if left { 270.0 } else { 90.0 }, &[(0.0, shade(0.42)), (0.18, shade(0.20)), (0.5, shade(0.07)), (1.0, shade(0.0))]);
    c.rect_gradient(Rect::new(x, r.y, w, r.h), 0.0, &g);
}

/// The fold down the edge of a closed cover.
pub fn spine(c: &mut Canvas, r: Rect) {
    let w = (r.w * 0.045).max(4.0);
    let light = |a: f32| Color::WHITE.alpha(a);
    let g = Gradient::linear(90.0, &[(0.0, light(0.30)), (0.30, light(0.10)), (0.55, light(0.0))]);
    c.rect_gradient(Rect::new(r.x, r.y, w, r.h), 0.0, &g);
    let g = Gradient::linear(90.0, &[(0.0, shade(0.0)), (0.55, shade(0.26)), (1.0, shade(0.0))]);
    c.rect_gradient(Rect::new(r.x + w * 0.45, r.y, w, r.h), 0.0, &g);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(shape: &str) -> Vec<Page> {
        shape.chars().map(|c| if c == 'w' { Page::sized(200, 150) } else { Page::sized(100, 150) }).collect()
    }
    fn faces(shape: &str, single: bool) -> Vec<(usize, usize)> {
        spreads(&pages(shape), single).iter().map(|s| (s.first(), s.last())).collect()
    }

    #[test]
    fn pages_face_each_other() {
        assert_eq!(faces("ppppp", false), [(0, 0), (1, 2), (3, 4)]);
        assert_eq!(faces("pppwpp", false), [(0, 0), (1, 2), (3, 3), (4, 5)]);
        assert_eq!(faces("ppwpp", false), [(0, 0), (1, 1), (2, 2), (3, 4)]);
        assert_eq!(faces("ppp", true), [(0, 0), (1, 1), (2, 2)]);
        assert_eq!(faces("", false), []);
    }

    #[test]
    fn a_book_fits_its_area_centred() {
        let area = Rect::new(10.0, 20.0, 400.0, 300.0);
        for s in spreads(&pages("pppwp"), false) {
            let r = Layout::new(&pages("pppwp"), &s, area, 1.0, pt(0.0, 0.0)).rect();
            assert!(r.w <= 400.1 && r.h <= 300.1);
            assert!((r.x + r.w / 2.0 - 210.0).abs() < 0.1 && (r.y + r.h / 2.0 - 170.0).abs() < 0.1);
        }
    }
}
