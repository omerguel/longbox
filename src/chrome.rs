//! The toolbar: a plate of brushed metal with its keys, the display in its middle and the search
//! field.

use crate::app::App;
use crate::motion::{Spring as Pull, lerp, smoothstep};
use crate::press::Pill;
use coffee::*;

pub const TOOLBAR: f32 = 62.0;
const FONT: &str = "Lucida Grande";
const LCD_INK: u32 = 0x2f3325;
/// The height of a key, and of the display.
const KEY: f32 = 26.0;
const LCD: f32 = 44.0;
/// The height of the part of the display that takes a hand, and the room for the handle at its two ends.
const GROOVE: f32 = 25.0;
const END: f32 = 14.0;

/// The keys of the toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Add,
    Library,
    Farther,
    Whole,
    Nearer,
    One,
    Two,
    Panels,
    Mark,
}

#[derive(Clone, Copy)]
enum Glyph {
    Plus,
    Books,
    /// A magnifier with a minus, an equals sign or a plus.
    Lens(Key),
    One,
    Two,
    Panels,
    /// The ribbon, and how red it is.
    Ribbon(f32),
}

fn mix(a: u32, b: u32, t: f32) -> Color {
    let at = |s: u32| lerp((a >> s & 0xff) as f32, (b >> s & 0xff) as f32, t.clamp(0.0, 1.0)) / 255.0;
    Color { r: at(16), g: at(8), b: at(0), a: 1.0 }
}

fn light(a: f32) -> Color {
    Color::WHITE.alpha(a.max(0.0))
}

fn shade(a: f32) -> Color {
    Color::BLACK.alpha(a.max(0.0))
}

fn down(stops: &[(f32, Color)]) -> Gradient {
    Gradient::linear(180.0, stops)
}

fn inset(r: Rect, by: f32) -> Rect {
    Rect::new(r.x + by, r.y + by, (r.w - by * 2.0).max(0.0), (r.h - by * 2.0).max(0.0))
}

/// A rectangle whose corners can differ: upper left, upper right, lower right, lower left.
fn plate(r: Rect, [tl, tr, br, bl]: [f32; 4]) -> Path {
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    // The part of a corner that makes a cubic a quarter of a circle.
    let k = 0.4477;
    let mut p = Path::new();
    p.move_to(pt(x0 + tl, y0)).line_to(pt(x1 - tr, y0));
    p.cubic_to(pt(x1 - tr * k, y0), pt(x1, y0 + tr * k), pt(x1, y0 + tr)).line_to(pt(x1, y1 - br));
    p.cubic_to(pt(x1, y1 - br * k), pt(x1 - br * k, y1), pt(x1 - br, y1)).line_to(pt(x0 + bl, y1));
    p.cubic_to(pt(x0 + bl * k, y1), pt(x0, y1 - bl * k), pt(x0, y1 - bl)).line_to(pt(x0, y0 + tl));
    p.cubic_to(pt(x0, y0 + tl * k), pt(x0 + tl * k, y0), pt(x0 + tl, y0)).close();
    p
}

/// How a key looks now.
#[derive(Clone, Copy)]
struct Look {
    /// How far it is pressed in, how much the pointer lights it, and how awake the window is.
    down: f32,
    lit: f32,
    awake: f32,
    /// How much it can do something now.
    able: f32,
}

/// The bed of a key: metal that comes out of the plate, or goes into it.
fn paint_key(c: &mut Canvas, r: Rect, corners: [f32; 4], l: Look) {
    let d = l.down;
    let less = corners.map(|r| (r - 1.0f32).max(0.0));
    let face = inset(r, 1.0);
    // The plate catches the light below the key.
    c.fill(&plate(Rect::new(r.x, r.y + 1.0, r.w, r.h), corners), light(0.55));
    c.fill_gradient(&plate(r, corners), &down(&[(0.0, mix(0x86898e, 0x53565b, d)), (1.0, mix(0x5d6065, 0x7a7d82, d))]));
    // A line of light at its upper edge, that goes when it is pressed.
    c.fill(&plate(face, less), mix(0xffffff, 0x7d8085, d));
    let body = Rect::new(face.x, face.y + 1.0, face.w, face.h - 1.0);
    let lift = 0.5 * l.lit * (1.0 - d);
    let top = mix(0xf7f8f9, 0x8f9297, d);
    let mid = mix(if lift > 0.0 { 0xf0f1f3 } else { 0xebecee }, 0xa3a6ab, d);
    let low = mix(0xd3d5d8, 0xbbbec2, d);
    c.fill_gradient(&plate(body, less), &down(&[(0.0, top), (0.5, mid), (1.0, low)]));
    if lift > 0.0 {
        c.fill(&plate(body, less), light(lift));
    }
    if d > 0.0 {
        let dark = Rect::new(face.x, face.y, face.w, 7.0);
        c.fill_gradient(&plate(dark, [less[0], less[1], 0.0, 0.0]), &down(&[(0.0, shade(0.38 * d)), (1.0, shade(0.0))]));
    }
    if l.awake < 1.0 {
        c.fill(&plate(face, less), rgb(0xe9eaec).alpha(0.45 * (1.0 - l.awake)));
    }
}

fn paint_glyph(c: &mut Canvas, b: Rect, g: Glyph, l: Look) {
    let (w, h) = match g {
        Glyph::Plus => (11.0, 11.0),
        Glyph::Books => (15.0, 13.0),
        Glyph::Lens(_) => (15.0, 15.0),
        Glyph::One => (10.0, 13.0),
        Glyph::Two => (17.0, 12.0),
        Glyph::Panels => (13.0, 13.0),
        Glyph::Ribbon(_) => (9.0, 14.0),
    };
    let (x, y) = ((b.x + (b.w - w) / 2.0).round(), (b.y + (b.h - h) / 2.0).round());
    let ink = mix(0x3b3f45, 0x16181b, l.down).alpha(lerp(0.5, 1.0, l.awake) * lerp(0.34, 1.0, l.able));
    // First the light below its lines, then the lines.
    for (dy, color) in [(1.0, light(0.75 * (1.0 - l.down))), (0.0, ink)] {
        let y = y + dy;
        let mut bar = |dx: f32, dy: f32, w: f32, h: f32| c.rect(Rect::new(x + dx, y + dy, w, h), color);
        match g {
            Glyph::Plus => {
                bar(0.0, 4.5, 11.0, 2.0);
                bar(4.5, 0.0, 2.0, 4.5);
                bar(4.5, 6.5, 2.0, 4.5);
            }
            Glyph::Books => {
                for (dx, dy, w) in [(1.0, 0.0, 3.0), (5.0, 2.0, 3.0), (9.0, 1.0, 4.0)] {
                    bar(dx, dy, w, 11.0 - dy);
                }
                bar(0.0, 12.0, 15.0, 1.0);
            }
            Glyph::Lens(what) => {
                bar(4.0, 6.0, 5.0, 1.0);
                match what {
                    Key::Nearer => {
                        bar(6.0, 4.0, 1.0, 2.0);
                        bar(6.0, 7.0, 1.0, 2.0);
                    }
                    Key::Whole => bar(4.0, 8.0, 5.0, 1.0),
                    _ => {}
                }
                c.stroke_rect_curve(Rect::new(x, y, 13.0, 13.0), 6.5, Curve::Circular, 1.5, color);
                c.line(pt(x + 10.9, y + 10.9), pt(x + 14.4, y + 14.4), 2.4, color);
            }
            Glyph::One => c.stroke_rect(Rect::new(x, y, 10.0, 13.0), 0.0, 1.0, color),
            Glyph::Two => {
                c.stroke_rect(Rect::new(x, y, 9.0, 12.0), 0.0, 1.0, color);
                c.stroke_rect(Rect::new(x + 8.0, y, 9.0, 12.0), 0.0, 1.0, color);
            }
            Glyph::Panels => {
                for (dx, dy, w, h) in [(0.0, 0.0, 13.0, 5.0), (0.0, 6.0, 5.0, 7.0), (6.0, 6.0, 7.0, 7.0)] {
                    bar(dx, dy, w, h);
                }
            }
            Glyph::Ribbon(red) => {
                let color = if dy > 0.0 { color } else { mix(0x3b3f45, 0xb0201c, red) };
                let (x1, y1) = (x + 9.0, y + 14.0);
                c.polygon(&[pt(x, y), pt(x1, y), pt(x1, y1), pt(x + 4.5, y1 - 4.0), pt(x, y1)], color);
            }
        }
    }
}

/// Lines of words that take the place of each other: the new one comes from below, and the old one
/// goes up.
#[derive(Default)]
pub struct Ticker {
    lines: Vec<(String, Pull)>,
}

impl Ticker {
    /// Shows a line. True while something moves.
    pub fn say(&mut self, s: &str, dt: f32, still: bool) -> bool {
        if self.lines.last().is_none_or(|l| l.0 != s) {
            // A line that comes back is already on its way.
            let old = self.lines.iter().position(|l| l.0 == s).map(|i| self.lines.remove(i).1);
            let first = self.lines.is_empty();
            self.lines.push((s.to_string(), old.unwrap_or(Pull::rest(if first { 1.0 } else { 0.0 }))));
        }
        let last = self.lines.len() - 1;
        let mut moves = false;
        for (i, (_, at)) in self.lines.iter_mut().enumerate() {
            let goal = if i == last { 1.0 } else { 0.0 };
            if still {
                *at = Pull::rest(goal);
            }
            moves |= at.go(goal, if i == last { 20.0 } else { 34.0 }, 0.004, dt);
        }
        self.lines.retain(|l| l.1.at > 0.0);
        moves
    }

    fn nodes(&self, size: f32) -> Node {
        let last = self.lines.len().saturating_sub(1);
        stack().w_full().h(16).children(self.lines.iter().enumerate().map(|(i, (s, at))| {
            let t = at.at.clamp(0.0, 1.0);
            let way = if i == last { 9.0 } else { -9.0 };
            row()
                .absolute()
                .inset(0)
                .items_center()
                .justify_center()
                .child(label(s, size).color(rgb(LCD_INK)).truncate())
                .opacity(t)
                .offset(0.0, way * (1.0 - t))
                .when(i != last, |n| n.ax_hidden())
        }))
    }
}

pub fn label(s: impl std::fmt::Display, size: f32) -> Node {
    text(s).font(Font::family(FONT)).size(size).color(rgb(0x2b2d31))
}

/// Brushed metal: thin scratches, white or black at low strength, to lay over a gradient. One texel is
/// one pixel of the display.
pub fn brushed(scale: f32) -> Pixels {
    let (w, h) = (1024usize, (TOOLBAR * 1.6 * scale) as usize);
    let hash = |x: usize, y: usize, s: u32| {
        let mut v = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ s.wrapping_mul(0xC2B2_AE3D);
        v = (v ^ (v >> 15)).wrapping_mul(0x2C1B_3C6D);
        v = (v ^ (v >> 12)).wrapping_mul(0x297A_2D39);
        ((v ^ (v >> 15)) & 0xffff) as f32 / 65535.0
    };
    // Scratches of two lengths in each row.
    let run = |x: usize, y: usize, len: usize, s: u32| {
        let (i, t) = (x / len, (x % len) as f32 / len as f32);
        let n = w / len;
        lerp(hash(i % n, y, s), hash((i + 1) % n, y, s), smoothstep(0.0, 1.0, t))
    };
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let v = 0.55 * run(x, y, 128, 1) + 0.30 * run(x, y, 32, 2) + 0.15 * hash(x, y, 3) - 0.5;
            let a = (v.abs() * 34.0) as u8;
            let c = if v > 0.0 { a } else { 0 };
            out.extend([c, c, c, a]);
        }
    }
    Pixels::new(w as u32, h as u32, scale, out)
}

fn scratches(c: &mut Canvas, tex: &Pixels, r: Rect) {
    let (w, h) = (tex.width() as f32, tex.height() as f32);
    let k = tex.scale();
    let mut x = 0.0;
    while x < r.w {
        let part = (r.w - x).min(w / k);
        c.image(tex, Rect::new(0.0, 0.0, part * k, (r.h * k).min(h)), Rect::new(r.x + x, r.y, part, r.h));
        x += part;
    }
}

/// The gel button.
fn paint_aqua(c: &mut Canvas, b: Rect, l: Look) {
    let r = b.h / 2.0;
    let d = l.down;
    c.rect_gradient_curve(b, r, Curve::Circular, &down(&[(0.0, rgb(0x1d3f78)), (1.0, rgb(0x3b6cb0))]));
    let f = inset(b, 1.0);
    let glow = l.lit * 0.5 * (1.0 - d);
    c.rect_gradient_curve(
        f,
        r - 1.0,
        Curve::Circular,
        &down(&[(0.0, mix(0x5b9ee6, 0x2f6fbe, d)), (0.45, mix(0x3f8be0, 0x2a68b8, d)), (0.55, mix(0x4b9bee, 0x3377c6, d)), (1.0, mix(0xa9e0ff, 0x86c4f2, d))]),
    );
    if glow > 0.0 {
        c.rounded_curve(f, r - 1.0, Curve::Circular, light(glow * 0.35));
    }
    // The light on its upper half.
    let top = Rect::new(f.x + 5.0, f.y + 1.0, f.w - 10.0, f.h * 0.46);
    c.rect_gradient_curve(top, top.h / 2.0, Curve::Circular, &down(&[(0.0, light(0.88 - 0.35 * d)), (1.0, light(0.20))]));
}

/// The handle on the groove: a small block of metal with three ridges for the finger. `near` is how much the
/// pointer is there, and `held` how much a hand has it.
fn paint_handle(c: &mut Canvas, at: Point, size: f32, near: f32, held: f32, awake: f32) {
    let k = size * (1.0 + 0.10 * held);
    let (w, h) = (21.0 * k, 15.0 * k);
    let b = Rect::new(at.x - w / 2.0, at.y - h / 2.0, w, h);
    let r = 4.5 * k;
    c.rect_gradient(b, r, &down(&[(0.0, mix(0x96989c, 0x6e7176, awake)), (1.0, mix(0x7d8085, 0x3a3d42, awake))]));
    let f = inset(b, 1.0);
    let lit = 0.5 * near;
    c.rect_gradient(f, r - 1.0, &down(&[(0.0, rgb(0xffffff)), (0.12, mix(0xf2f3f5, 0xffffff, lit)), (0.5, mix(0xdcdee1, 0xf0f1f3, lit)), (0.52, mix(0xc9ccd0, 0xdfe1e4, lit)), (1.0, mix(0xe6e8ea, 0xf6f7f8, lit))]));
    // The ridges: a dark cut and a line of light beside it.
    let dark = lerp(0.34, 0.62, near.max(held));
    for i in [-1.0, 0.0, 1.0] {
        let x = at.x + i * 3.0 * k - 0.5;
        c.rect(Rect::new(x, at.y - 3.0 * k, 1.0, 6.0 * k), shade(dark * size));
        c.rect(Rect::new(x + 1.0, at.y - 3.0 * k, 1.0, 6.0 * k), light(0.9 * size));
    }
}

impl App {
    /// How a control looks now. It answers a press at once.
    fn look(&mut self, id: impl std::hash::Hash + Copy, is_down: bool, is_over: bool, on: bool) -> Look {
        let push = self.motions.touch(("push", id), is_down);
        let set = self.motions.to(("set", id), if on { 1.0 } else { 0.0 }, 30.0);
        Look { down: push.max(set).max(0.0), lit: self.motions.touch(("lit", id), is_over && !is_down), awake: self.awake, able: 1.0 }
    }

    fn key(&mut self, id: Key, name: &str, w: f32, corners: [f32; 4], on: bool) -> Node {
        let can = self.can(id);
        let l = self.look(id, can && self.pushed == Some(id) && self.over == Some(id), can && self.over == Some(id), on);
        let l = Look { able: self.motions.to(("able", id), if can { 1.0 } else { 0.0 }, 20.0).clamp(0.0, 1.0), ..l };
        let glyph = match id {
            Key::Add => Glyph::Plus,
            Key::Library => Glyph::Books,
            Key::Farther | Key::Whole | Key::Nearer => Glyph::Lens(id),
            Key::One => Glyph::One,
            Key::Two => Glyph::Two,
            Key::Panels => Glyph::Panels,
            Key::Mark => Glyph::Ribbon(self.motions.to("red", if on { 1.0 } else { 0.0 }, 20.0)),
        };
        // The key of the bookmark tells its state with its colour.
        let l = if id == Key::Mark { Look { down: self.motions.touch(("push", id), self.pushed == Some(id) && self.over == Some(id)), ..l } } else { l };
        canvas(move |c, b| {
            let r = Rect::new(b.x, b.y, b.w, b.h - 1.0);
            paint_key(c, r, corners, l);
            paint_glyph(c, r, glyph, l);
        })
        .key(format!("key-{id:?}"))
        .w(w)
        .h(KEY)
        .label(name)
        .tooltip(name)
        .ax_selected(on)
        .on_hover(move |this: &mut App, e, _| {
            if e.value > 0.5 {
                this.over = Some(id);
            } else if this.over == Some(id) {
                this.over = None;
            }
        })
        .on_drag(move |this: &mut App, e, cx| match e.phase {
            Phase::Began => (this.pushed, this.over) = (Some(id), Some(id)),
            Phase::Ended => {
                if this.pushed.take() == Some(id) && this.over == Some(id) {
                    this.acted = this.now;
                    this.act(id, cx);
                }
            }
            _ => this.over = ((0.0..w).contains(&e.pos.x) && (-4.0..KEY + 4.0).contains(&e.pos.y)).then_some(id),
        })
        // A press from VoiceOver has no pointer.
        .on_click(move |this: &mut App, _, cx| {
            if this.now - this.acted > 0.1 {
                this.act(id, cx);
            }
        })
    }

    /// The toolbar. `at` is how much of the reader is there: 0 is the library.
    pub fn toolbar(&mut self, at: f32) -> Node {
        let full = self.full;
        // In full screen it comes over an open book with the pointer, below the menu bar.
        let hides = full && self.reader.is_open();
        let shows = self.motions.to("bar", if !hides || self.wants_bar { 1.0 } else { 0.0 }, 16.0);
        let plate = if full { self.motions.to("plate", if hides { 30.0 } else { 0.0 }, 16.0) } else { 0.0 };
        let high = TOOLBAR + plate;
        let up = high * (1.0 - shows);
        self.bar = (high - up).max(0.0);
        if shows <= 0.001 {
            return stack().absolute().w(0).h(0);
        }
        let (awake, tex) = (self.awake, self.brushed.clone());
        let metal = canvas(move |c, b| {
            let top = mix(0xeeeff0, 0xdcdee0, awake);
            let low = mix(0xdfe0e2, 0xacafb4, awake);
            c.rect_gradient(b, 0.0, &down(&[(0.0, top), (0.55, mix(0xe7e8ea, 0xc6c9cc, awake)), (1.0, low)]));
            if let Some(tex) = &tex {
                scratches(c, tex, b);
            }
            c.rect(Rect::new(b.x, b.y, b.w, 1.0), light(0.75));
            c.rect(Rect::new(b.x, b.y + b.h - 2.0, b.w, 1.0), light(0.28));
            c.rect(Rect::new(b.x, b.y + b.h - 1.0, b.w, 1.0), mix(0x9a9ca0, 0x494c51, awake));
        });
        let left = if full { 18.0 } else { 96.0 };
        let wide = self.size.w;
        // The two sets of keys lie at the same place. One goes while the other comes.
        let (gone, come) = (smoothstep(0.55, 0.0, at), smoothstep(0.45, 1.0, at));
        let group = |n: Node, a: f32, dx: f32| n.opacity(a).offset(dx * (1.0 - a), 0.0).when(a < 0.6, |n| n.passthrough());
        let round = [5.0; 4];
        let (start, end) = ([5.0, 0.0, 0.0, 5.0], [0.0, 5.0, 5.0, 0.0]);
        let mut all = stack().absolute().left(0).right(0).top(0).h(TOOLBAR).when(plate > 0.0, |n| n.top(plate));
        let y = (TOOLBAR - KEY) / 2.0;
        // An open pile and an open book have the same way back.
        let piled = self.motions.to("piled", if self.pile.is_some() { 1.0 } else { 0.0 }, 18.0).clamp(0.0, 1.0);
        let (adds, backs) = (gone * smoothstep(0.55, 0.0, piled), come.max(gone * smoothstep(0.45, 1.0, piled)));
        if adds > 0.0 {
            let add = self.key(Key::Add, "Add Comics", 40.0, round, false);
            all = all.child(group(add, adds, -10.0).absolute().left(left).top(y));
        }
        if backs > 0.0 {
            let back = self.key(Key::Library, "Library", 40.0, round, false);
            all = all.child(group(back, backs, -10.0).absolute().left(left).top(y));
        }
        if gone > 0.0 {
            all = all.child(group(self.search(), gone, 10.0).absolute().right(18).top(y));
        }
        if come > 0.0 {
            let (one, panels) = (self.reader.single, self.reader.view.on);
            let ways = row()
                .child(self.key(Key::One, "Single Page", 36.0, start, one && !panels))
                .child(self.key(Key::Two, "Two Pages", 40.0, [0.0; 4], !one && !panels).ml(-1))
                .child(self.key(Key::Panels, "Panel by Panel", 36.0, end, panels).ml(-1));
            let marked = self.reader.has_mark();
            let mark = self.key(Key::Mark, "Bookmark", 36.0, round, marked);
            all = all.child(group(row().gap(12).child(ways).child(mark), come, 10.0).absolute().right(18).top(y));
        }
        // The zoom is for the covers and for the pages, so its keys stay.
        let zoom = row()
            .child(self.key(Key::Farther, "Zoom Out", 34.0, start, false))
            .child(self.key(Key::Whole, "Actual Size", 34.0, [0.0; 4], false).ml(-1))
            .child(self.key(Key::Nearer, "Zoom In", 34.0, end, false).ml(-1));
        let zoom_at = left + 52.0;
        all = all.child(zoom.absolute().left(zoom_at).top(y));
        // The display lies in the middle, or where the keys leave room for it.
        let (from, to) = (zoom_at + 100.0 + 18.0, wide - lerp(238.0, 194.0, smoothstep(0.0, 1.0, at)));
        // An open book has a longer one, so a hand finds the pages of a long comic.
        let w = (wide * 0.38).clamp(250.0, lerp(470.0, 860.0, smoothstep(0.0, 1.0, at))).min(to - from).round();
        all = all.child(self.lcd(w).absolute().left(((wide - w) / 2.0).max(from).round()).top((TOOLBAR - LCD) / 2.0 - 1.0));
        stack()
            .absolute()
            .left(0)
            .right(0)
            .top(0)
            .h(high)
            .titlebar_drag()
            .opaque()
            .on_hover(|this: &mut App, e, _| this.on_bar = e.value > 0.5)
            .child(metal.absolute().inset(0))
            .child(all)
            .offset(0.0, -up)
    }

    fn search(&mut self) -> Node {
        let focus = self.motions.to("search", if self.searches { 1.0 } else { 0.0 }, 22.0);
        let has = self.motions.to("clear", if self.query.is_empty() { 0.0 } else { 1.0 }, 24.0);
        let w = 184.0 + 34.0 * focus;
        let awake = self.awake;
        // The drawing has room around the field for the ring.
        let room = 5.0;
        let field = canvas(move |c, b| {
            let b = inset(b, room);
            let b = Rect::new(b.x, b.y, b.w, b.h - 1.0);
            let r = b.h / 2.0;
            let curve = Curve::Circular;
            if focus > 0.0 {
                for (by, a) in [(3.5, 0.20), (2.5, 0.36), (1.5, 0.60)] {
                    c.rounded_curve(inset(b, -by * focus), r + by * focus, curve, rgb(0x4f9df0).alpha(a * focus));
                }
            }
            c.rounded_curve(Rect::new(b.x, b.y + 1.0, b.w, b.h), r, curve, light(0.6));
            c.rect_gradient_curve(b, r, curve, &down(&[(0.0, mix(0x63666b, 0x2f6fc4, focus)), (1.0, mix(0xa2a5a9, 0x5d9be4, focus))]));
            let f = inset(b, 1.0);
            c.rounded_curve(f, r - 1.0, curve, mix(0xf3f4f5, 0xffffff, awake));
            // The shadow has the shape of the whole field, so it does not come out at the round ends.
            c.rect_gradient_curve(f, r - 1.0, curve, &down(&[(0.0, shade(0.17)), (8.0 / f.h, shade(0.0)), (1.0, shade(0.0))]));
        });
        let clear = button(symbol("xmark.circle.fill").size(12).color(rgb(0x93969b)))
            .hover(|n| n)
            .label("Clear")
            .opacity(has)
            .when(self.query.is_empty(), |n| n.passthrough().ax_hidden())
            .on_click(|this: &mut App, _, _| this.set_query(String::new()));
        stack().w(w).h(KEY).child(field.absolute().left(-room).right(-room).top(-room).bottom(-room).passthrough()).child(
            row()
                .absolute()
                .left(9)
                .right(7)
                .top(0)
                .h(KEY - 1.0)
                .gap(5)
                .items_center()
                .child(symbol("magnifyingglass").size(11).weight(600).color(rgb(0x6d7075)))
                .child(
                    input(&self.query)
                        .key("search")
                        .grow()
                        .font(Font::family(FONT))
                        .size(12)
                        .color(rgb(0x1a1b1d))
                        .label("Search")
                        .on_change(|this: &mut App, e, _| this.set_query(e.text.to_string()))
                        .on_focus(|this: &mut App, _, _| this.searches = true)
                        .on_blur(|this: &mut App, _, _| this.searches = false)
                        .on_key("enter", |this: &mut App, _, cx| this.open_chosen(cx))
                        .on_key("down", |this: &mut App, _, cx| {
                            cx.blur();
                            this.shelves.choose(1);
                        })
                        .on_key("escape", |this: &mut App, _, cx| {
                            this.set_query(String::new());
                            cx.blur();
                        }),
                )
                .child(clear),
        )
    }

    /// The display in the middle: what is on the shelf, or where the reader is in the comic.
    fn lcd(&mut self, w: f32) -> Node {
        let show = self.display();
        let track = self.motions.to("track", if show.track.is_some() { 1.0 } else { 0.0 }, 18.0);
        let map = self.motions.to("map", if show.panels { 1.0 } else { 0.0 }, 18.0);
        let awake = self.awake;
        let glass = canvas(move |c, b| {
            let b = Rect::new(b.x, b.y, b.w, b.h - 1.0);
            let r = 6.0;
            c.rounded(Rect::new(b.x, b.y + 1.0, b.w, b.h), r, light(0.62));
            c.rect_gradient(b, r, &down(&[(0.0, mix(0x8b8d84, 0x4d5046, awake)), (1.0, mix(0xabada5, 0x8a8d81, awake))]));
            let f = inset(b, 1.0);
            c.rect_gradient(f, r - 1.0, &down(&[(0.0, rgb(0xe2e6cd)), (0.499, rgb(0xeef1df)), (0.5, rgb(0xe3e8cf)), (1.0, rgb(0xeff2e2))]));
            // The glass lies below the plate, so its edges are dark.
            c.rect_gradient(f, r - 1.0, &down(&[(0.0, shade(0.30)), (3.0 / f.h, shade(0.10)), (9.0 / f.h, shade(0.0)), (1.0, shade(0.0))]));
            for (x, a) in [(f.x, 90.0), (f.x + f.w - 4.0, 270.0)] {
                c.rect_gradient(Rect::new(x, f.y + 3.0, 4.0, f.h - 6.0), 0.0, &Gradient::linear(a, &[(0.0, shade(0.10)), (1.0, shade(0.0))]));
            }
            if awake < 1.0 {
                c.rounded(f, r - 1.0, rgb(0xeeeeec).alpha(0.4 * (1.0 - awake)));
            }
        });
        let moves = self.ticker.say(&show.title, self.dt, self.still);
        self.moves |= moves;
        // Beside a track the title goes up.
        let title = self.ticker.nodes(12.0).absolute().left(14.0 + 24.0 * map).right(14.0 + 24.0 * map).top(lerp(13.5, 4.0, track));
        let numbers = |s: String| label(s, 10.0).color(rgb(LCD_INK)).font(Font::family(FONT).tabular());
        let live = show.live;
        let bar = self.track(&show, track).key("track").grow().h(GROOVE);
        let bottom = row()
            .absolute()
            .left(6)
            .right(6.0 + 28.0 * map)
            .bottom(1)
            .h(GROOVE)
            .items_center()
            .opacity(track)
            .offset(0.0, 5.0 * (1.0 - track))
            .when(track < 0.5 || !live, |n| n.passthrough())
            .child(row().w(44).shrink(0.0).justify_end().child(numbers(show.ends[0].clone())))
            .child(bar)
            .child(row().w(44).shrink(0.0).child(numbers(show.ends[1].clone())));
        let page = self.page_map(map);
        stack().key("lcd").w(w).h(LCD + 1.0).opaque().child(glass.absolute().inset(0)).child(title).child((track > 0.0).then_some(bottom)).child(page)
    }

    /// The groove with the handle that a hand can move, or only how far a comic has been read.
    fn track(&mut self, show: &Display, there: f32) -> Node {
        let hand = self.scrub.is_some();
        if let Some(goal) = show.track {
            if hand {
                // It is in the hand. When the hand took it from farther away, it still comes there.
                self.moves |= self.slide.go(0.0, 34.0, 0.0005, self.dt);
                self.handle = Pull::rest((goal + self.slide.at).clamp(0.0, 1.0));
            } else if self.still || there <= 0.02 {
                self.handle = Pull::rest(goal);
            } else {
                self.moves |= self.handle.go(goal, 19.0, 0.0005, self.dt);
            }
        }
        let live = show.live;
        let over = live && self.over_track.is_some();
        // The groove opens a little for the pointer, and the handle comes up into the hand.
        let near = self.motions.touch("track near", over || hand).clamp(0.0, 1.0);
        let held = self.motions.to("track held", if hand { 1.0 } else { 0.0 }, if hand { 45.0 } else { 20.0 });
        let grip = self.motions.to("track live", if live { 1.0 } else { 0.0 }, 22.0).clamp(0.0, 1.0);
        let still = self.handle.v == 0.0 && !hand;
        let (part, awake, back) = (self.handle.at, self.awake, show.back);
        // A line where a click goes to.
        let line = self.over_track.filter(|_| !hand && live).map(|t| t.0);
        let marks = show.marks.clone();
        canvas(move |c, b| {
            let y = (b.y + b.h / 2.0).round();
            let g = Rect::new(b.x + END, y - 3.0 - near, b.w - END * 2.0, 6.0 + 2.0 * near);
            let r = g.h / 2.0;
            let at = |part: f32| g.x + g.w * part;
            // The groove is cut into the glass: dark at its upper side, with light below it.
            c.rounded(Rect::new(g.x - r, g.y + 1.0, g.w + r * 2.0, g.h), r, light(0.85));
            let all = Rect::new(g.x - r, g.y, g.w + r * 2.0, g.h);
            c.rect_gradient(all, r, &down(&[(0.0, rgb(0x4a4e3e)), (1.0, rgb(0x868b74))]));
            let bed = inset(all, 1.0);
            c.rect_gradient(bed, r - 1.0, &down(&[(0.0, rgb(0x9aa086)), (0.45, rgb(0xbfc5a9)), (1.0, rgb(0xcdd3b8))]));
            // The pages that have been read.
            let x = if still { at(part).round() } else { at(part) };
            let read = if back { Rect::new(x, bed.y, bed.x + bed.w - x, bed.h) } else { Rect::new(bed.x, bed.y, x - bed.x, bed.h) };
            if read.w > r {
                c.rect_gradient(read, r - 1.0, &down(&[(0.0, rgb(0x474c3b)), (0.5, rgb(0x646a54)), (1.0, rgb(0x787e66))]));
            }
            if let Some(t) = line {
                c.rect(Rect::new(at(t).round() - 0.5, bed.y, 1.0, bed.h), rgb(LCD_INK).alpha(0.75 * near));
            }
            for m in &marks {
                // A small ribbon that hangs over the groove.
                let (x, y) = (at(*m).round() - 2.0, g.y - 3.0);
                c.polygon(&[pt(x, y), pt(x + 5.0, y), pt(x + 5.0, y + 9.0), pt(x + 2.5, y + 6.5), pt(x, y + 9.0)], rgb(0xb0201c));
            }
            if grip > 0.0 {
                paint_handle(c, pt(x, y), grip, near, held, awake);
            }
        })
        .cursor(if hand {
            Cursor::Grabbing
        } else if live {
            Cursor::Grab
        } else {
            Cursor::Arrow
        })
        .ax(Role::Slider)
        .label("Page")
        .ax_value(self.reader.numbers())
        .on_adjust(|this: &mut App, e, cx| this.turn(e.value > 0.0, cx))
        .on_move(|this: &mut App, e, cx| {
            if let Some(b) = cx.anchor("track") {
                this.over_track = Some((((e.pos.x - END) / (b.w - END * 2.0).max(1.0)).clamp(0.0, 1.0), e.window_pos.x));
            }
        })
        .on_hover(|this: &mut App, e, _| {
            if e.value < 0.5 {
                this.over_track = None;
            }
        })
        .on_drag(|this: &mut App, e, cx| {
            if let Some(b) = cx.anchor("track") {
                this.scrubs(e.pos.x - END, b.x + END, (b.w - END * 2.0).max(1.0), e.phase, cx);
            }
        })
    }

    /// A small picture of the page and its panels, with the present one filled.
    fn page_map(&mut self, on: f32) -> Option<Node> {
        if on <= 0.0 {
            return None;
        }
        let all: Vec<_> = self.reader.panels_here().to_vec();
        let now = self.reader.panel();
        let form = self.reader.width_of(self.reader.view.page).clamp(0.4, 1.6);
        let back = self.reader.backwards;
        // The filled part glides from panel to panel.
        let q = all.get(now).copied().unwrap_or_default();
        let q = [q.x, q.y, q.x + q.w, q.y + q.h];
        let mut at = [0.0; 4];
        for (i, (a, q)) in at.iter_mut().zip(q).enumerate() {
            *a = self.motions.to(("map", i), q, 16.0);
        }
        Some(
            canvas(move |c, b| {
                let ink = rgb(LCD_INK);
                let h = b.h;
                let w = (h * form).min(b.w).round();
                let r = Rect::new((b.x + b.w - w).round(), b.y, w, h);
                c.rounded(inset(r, -1.0), 1.0, ink.alpha(0.55));
                c.rect(r, rgb(0xe9edd8));
                let area = |x0: f32, y0: f32, x1: f32, y1: f32| {
                    let (x0, x1) = if back { (1.0 - x1, 1.0 - x0) } else { (x0, x1) };
                    Rect::new(r.x + x0 * w, r.y + y0 * h, (x1 - x0) * w, (y1 - y0) * h)
                };
                for p in &all {
                    let a = area(p.x, p.y, p.x + p.w, p.y + p.h);
                    c.rect(inset(a, 0.75), ink.alpha(0.20));
                }
                c.rect(inset(area(at[0], at[1], at[2], at[3]), 0.5), ink.alpha(0.85));
            })
            .absolute()
            .right(10)
            .top(7)
            .w(24)
            .h(30)
            .opacity(on)
            .offset(8.0 * (1.0 - on), 0.0)
            .passthrough(),
        )
    }

    /// The button in an empty library. The shelf has a hole for it.
    pub fn invitation(&mut self) -> Option<Node> {
        let empty = self.scanned && self.comics.is_empty();
        let on = self.motions.from("invite", 0.0, if empty { 1.0 } else { 0.0 }, 14.0);
        if on <= 0.001 {
            return None;
        }
        let l = self.look("aqua", self.press_invite, self.over_invite, false);
        let title = "Add Comics…";
        let (w, h) = (152.0, 34.0);
        let (x, y) = (((self.size.w - w) / 2.0).round(), ((TOOLBAR + self.size.h - h) / 2.0).round());
        // The wood gets its shadow, and then the hole.
        let px = self.scale;
        let pill = |x: f32, y: f32, a: f32, soft: f32| Pill { at: [x, y, w, h].map(|v| v * px), colour: [0.0, 0.0, 0.0, a * on], soft: soft * px, hole: soft == 0.0 };
        self.pills.extend([pill(x, y + 4.0, 0.55, 6.0), pill(x, y + 1.0, 0.45, 1.5), pill(x, y, 1.0, 0.0)]);
        let words = |c: Color| row().absolute().inset(0).items_center().justify_center().child(label(title, 13.0).color(c));
        Some(
            stack()
                .absolute()
                .left(x)
                .top(y)
                .w(w)
                .h(h)
                .label(title)
                .on_hover(|this: &mut App, e, _| this.over_invite = e.value > 0.5)
                .on_drag(|this: &mut App, e, _| this.press_invite = e.phase != Phase::Ended)
                .on_click(|this: &mut App, _, cx| this.pick(cx))
                .child(canvas(move |c, b| paint_aqua(c, b, l)).absolute().inset(0))
                .child(words(light(0.45)).offset(0.0, 1.0).ax_hidden())
                .child(words(rgb(0x0b2347))),
        )
    }
}

/// What the display shows.
#[derive(Default)]
pub struct Display {
    pub title: String,
    /// How far the comic has been read, from 0 to 1.
    pub track: Option<f32>,
    pub marks: Vec<f32>,
    /// The words at the two ends of the track: the present pages, and how many there are.
    pub ends: [String; 2],
    /// Whether the picture of the page and its panels shows.
    pub panels: bool,
    /// Whether a hand can move the handle, and whether the track goes from right to left.
    pub live: bool,
    pub back: bool,
}
