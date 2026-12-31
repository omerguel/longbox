//! Draws the icon of the app with the same wood, paper and light as the app itself:
//! `cargo run --example icon -- out.png`.

use longbox::leaves::Size;
use longbox::picture::{Kind, pack};
use longbox::press::{Frame, Gpu, Press, Roll, Shelf, Shown, Stage};
use longbox::turn::{Book, Fold, Grip, spot};
use std::f32::consts::TAU;

/// The size of the picture, and of the plate in it.
const ALL: usize = 1024;
const ART: usize = 824;
const K: f32 = 4.0;
/// The comic on its shelf.
const W: f32 = 424.0;
const H: f32 = 600.0;

type Rgb = [f32; 3];
const INK: Rgb = [0.09, 0.09, 0.11];
const RED: Rgb = [0.86, 0.23, 0.15];
const YELLOW: Rgb = [0.97, 0.78, 0.17];
const BLUE: Rgb = [0.16, 0.44, 0.74];
const WHITE: Rgb = [0.985, 0.98, 0.965];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
}

/// Dots in rows. `r` is their size for the distance 1.
fn dots(x: f32, y: f32, step: f32, r: f32) -> bool {
    let row = (y / step).floor();
    let shift = if row as i64 % 2 == 0 { 0.0 } else { 0.5 };
    let (u, v) = ((x / step + shift).fract() - 0.5, (y / step).fract() - 0.5);
    u.hypot(v) < r
}

fn burst(x: f32, y: f32, at: (f32, f32), size: f32, grow: f32) -> bool {
    let n = 26;
    let point = |i: usize| {
        let a = i as f32 / n as f32 * TAU - 0.3;
        let d = if i % 2 == 0 { size * (1.0 + 0.08 * (i as f32 * 1.7).sin()) } else { size * 0.62 } + grow;
        (at.0 + a.cos() * d, at.1 + a.sin() * d * 0.92)
    };
    let mut inside = false;
    for i in 0..n {
        let ((x0, y0), (x1, y1)) = (point(i), point((i + 1) % n));
        if (y0 > y) != (y1 > y) && x < (x1 - x0) * (y - y0) / (y1 - y0) + x0 {
            inside = !inside;
        }
    }
    inside
}

fn cover(x: f32, y: f32) -> Rgb {
    let at = (W * 0.52, H * 0.44);
    let bar = |y0: f32, y1: f32, w: f32| (x - at.0).abs() < w && (y0..y1).contains(&(y - at.1));
    let mut c = if burst(x, y, at, 172.0, 0.0) {
        if bar(-76.0, 18.0, 17.0) || bar(36.0, 70.0, 17.0) { INK } else { WHITE }
    } else if burst(x, y, at, 172.0, 15.0) {
        INK
    } else if dots(x, y, 27.0, 0.06 + 0.50 * y / H) {
        RED
    } else {
        YELLOW
    };
    // The bend at the fold, and the gloss.
    let light = 0.17 * (-((x - 21.0) / 7.0).powi(2)).exp() + 0.34 * (-((x - 2.0) / 3.0).powi(2)).exp() + 0.12 * (-y / 3.0).exp();
    let g = (x / W - 0.20) * 0.52 + (y / H + 0.02) * 0.85;
    c = mix(c, [1.0; 3], light + 0.20 * (-(g / 0.24).powi(2)).exp());
    let dark = 0.30 * (-x / 7.0).exp() + 0.10 * (-(H - y) / 40.0).exp();
    mix(c, [0.0; 3], dark)
}

/// A page with panels.
fn page(x: f32, y: f32) -> Rgb {
    let panel = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let d = (x - x0).min(x1 - x).min(y - y0).min(y1 - y);
        (d > 0.0).then_some(d < 4.0)
    };
    let (a, b) = (24.0, W - 24.0);
    if let Some(line) = panel(a, 24.0, b, 196.0) {
        let sun = (x - 300.0).hypot(y - 150.0);
        return if line { INK } else if sun < 62.0 { YELLOW } else if dots(x, y, 15.0, 0.12 + 0.36 * y / 196.0) { [0.40, 0.68, 0.90] } else { BLUE };
    }
    if let Some(line) = panel(a, 210.0, 196.0, 384.0) {
        return if line { INK } else if dots(x, y, 15.0, 0.30) { [0.62, 0.12, 0.10] } else { RED };
    }
    if let Some(line) = panel(210.0, 210.0, b, 384.0) {
        let talk = ((x - 305.0) / 66.0).hypot((y - 278.0) / 40.0);
        return if line || (0.92..1.0).contains(&talk) { INK } else if talk < 1.0 { WHITE } else { YELLOW };
    }
    if let Some(line) = panel(a, 398.0, b, H - 24.0) {
        let at = (W * 0.74, 512.0);
        let boom = burst(x, y, at, 74.0, 0.0);
        return if line { INK } else if boom { YELLOW } else if burst(x, y, at, 74.0, 12.0) { RED } else if dots(x, y, 15.0, 0.06 + 0.36 * (y - 398.0) / 178.0) { [0.40, 0.68, 0.90] } else { BLUE };
    }
    WHITE
}

/// A picture with two pixels for each unit, and sixteen samples for each pixel.
fn paint(f: fn(f32, f32) -> Rgb) -> (Vec<u8>, u32, u32) {
    let (w, h) = ((W * 2.0) as usize, (H * 2.0) as usize);
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0f32; 3];
            for k in 0..16 {
                let c = f((x as f32 + (k % 4) as f32 / 4.0 + 0.125) / 2.0, (y as f32 + (k / 4) as f32 / 4.0 + 0.125) / 2.0);
                (0..3).for_each(|i| sum[i] += c[i].powf(2.2) / 16.0);
            }
            let [r, g, b] = sum.map(|v| (v.powf(1.0 / 2.2) * 255.0).round() as u8);
            out.extend([b, g, r, 255]);
        }
    }
    (out, w as u32, h as u32)
}

/// How far a place is from the side of the plate. Its corners are a little softer than a circle.
fn plate(x: f32, y: f32) -> f32 {
    let (half, r) = (ART as f32 / 2.0, 205.0);
    let q = [x, y].map(|v| (v - ALL as f32 / 2.0).abs() - half + r);
    let far = q.map(|v| v.max(0.0).powf(2.45));
    (far[0] + far[1]).powf(1.0 / 2.45) + q[0].max(q[1]).min(0.0) - r
}

fn main() {
    let out = std::env::args().nth(1).expect("a path for the PNG");
    let gpu = Gpu::new().expect("a graphics card");
    let mut press = Press::new(gpu.clone()).expect("the programs of the card");
    let keep = |f| {
        let (px, w, h) = paint(f);
        gpu.keep(&px, w, h)
    };
    let (front, inner) = (keep(cover), keep(page));
    let shown = |picture: &Option<_>, right: bool| Shown { picture: picture.clone(), right, crease: 0.3, ..Shown::default() };

    // A hand has the lower corner.
    let form = H / W;
    let mut b = Book::default();
    (b.spreads, b.at, b.h) = (9, 0, form);
    b.take(true, spot(0.97, form * 0.97), Grip::Press);
    b.pull();
    for i in 0..120 {
        let t = i as f32 / 119.0;
        b.drag(spot(0.97 - 0.36 * t, form * (0.97 - 0.21 * t)), 0.0);
        b.step(1.0 / 120.0);
    }
    (0..200).for_each(|_| _ = b.step(1.0 / 120.0));
    let k = b.leaves[0].fold(form);

    let side = ART as f32;
    let shelf = Shelf { row: 1240.0, board: 17.0 * K, front: 21.0 * K, first: side - 1240.0, glow: 0.0, light: 1.0, cards: Vec::new(), marks: Vec::new() };
    let foot = side - (21.0 + 5.0) * K;
    let spine = ((side - W) / 2.0 - 4.0).round();
    let book = Stage {
        spine,
        top: foot - H,
        page_w: W,
        page_h: H,
        axis: spine,
        radius: 1.6 * K,
        to_right: 1.0,
        thick_right: 2.6 * K,
        shadow: 1.0,
        height: 0.22,
        right: Some(shown(&inner, true)),
        leaves: vec![Roll { fold: Fold { x: k.x, y: k.y, c: k.c * W, r: k.r * W }, right: true, on_right: shown(&front, true), on_left: shown(&inner, false) }],
        ..Stage::default()
    };
    let frame = Frame { w: ART as u32, h: ART as u32, scale: K, top: 0.0, shelf: Some(shelf), book: Some(book), ..Frame::default() };
    let (art, _) = press.shot(&frame).expect("a picture");

    let edge = (ALL - ART) / 2;
    let mut px = vec![0u8; ALL * ALL * 4];
    for y in 0..ALL {
        for x in 0..ALL {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = plate(fx, fy);
            let on = (0.5 - d).clamp(0.0, 1.0);
            let shadow = 0.34 * (1.0 / (1.0 + ((plate(fx, fy - 11.0) + 2.0) / 7.5).exp()));
            let mut c = [0.0f32; 3];
            if on > 0.0 {
                let near = |v: usize| v.saturating_sub(edge).min(ART - 1);
                let i = (near(y) * ART + near(x)) * 4;
                c = std::array::from_fn(|k| art[i + k] as f32 / 255.0);
                // Light on its upper side, and shade on its lower one.
                let up = 1.0 - (fy - edge as f32) / side;
                let rim = (1.0 + d / 5.0).clamp(0.0, 1.0);
                c = if up > 0.5 { mix(c, [1.0; 3], rim * 0.42 * (up - 0.5) * 2.0) } else { mix(c, [0.0; 3], rim * 0.45 * (0.5 - up) * 2.0) };
            }
            let a = on + shadow * (1.0 - on);
            let i = (y * ALL + x) * 4;
            (0..3).for_each(|k| px[i + k] = (c[k] * on * 255.0).round() as u8);
            px[i + 3] = (a * 255.0).round() as u8;
        }
    }
    let bytes = pack(&px, Size { w: ALL as u32, h: ALL as u32 }, Kind::Png).expect("a PNG");
    std::fs::write(&out, bytes).expect("a place for the file");
}
