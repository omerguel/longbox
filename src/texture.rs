//! The three materials: walnut, linen and brushed metal. Each is a small tile made once at launch,
//! and wraps so it can repeat.

use coffee::{Canvas, Pixels, Rect};

const SCALE: f32 = 2.0;

#[derive(Clone)]
pub struct Textures {
    pub wall: Pixels,
    pub plank: Pixels,
    pub linen: Pixels,
    pub brushed: Pixels,
}

impl Textures {
    pub fn new(shelf_height: f32) -> Textures {
        let h = (shelf_height * SCALE) as u32;
        std::thread::scope(|s| {
            let wall = s.spawn(move || wood(1536, h, 7, [74.0, 47.0, 31.0], [104.0, 69.0, 46.0]));
            let plank = s.spawn(|| wood(1536, 64, 23, [126.0, 84.0, 54.0], [166.0, 118.0, 80.0]));
            let linen = s.spawn(linen);
            let brushed = s.spawn(brushed);
            Textures {
                wall: wall.join().unwrap(),
                plank: plank.join().unwrap(),
                linen: linen.join().unwrap(),
                brushed: brushed.join().unwrap(),
            }
        })
    }
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) & 0xFFFF) as f32 / 65535.0
}

/// Smooth noise from 0 to 1 that repeats every `px` by `py` cells.
fn noise(x: f32, y: f32, px: i32, py: i32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x - xi), ease(y - yi));
    let at = |i: i32, j: i32| hash((xi as i32 + i).rem_euclid(px), (yi as i32 + j).rem_euclid(py), seed);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
    top + (bottom - top) * fy
}

fn tile(w: u32, h: u32, f: impl Fn(f32, f32) -> [f32; 4]) -> Pixels {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let [r, g, b, a] = f(x as f32, y as f32);
            out.extend([b, g, r, a].map(|c| c.clamp(0.0, 255.0) as u8));
        }
    }
    Pixels::new(w, h, SCALE, out)
}

/// Boards of long grain: slow bands bent by a slower warp, with fine pores along them.
fn wood(w: u32, h: u32, seed: u32, dark: [f32; 3], light: [f32; 3]) -> Pixels {
    let (fw, fh) = (w as f32, h as f32);
    // Cells across and down the tile for a feature `cx` by `cy` pixels.
    let grain = move |x: f32, y: f32, cx: f32, cy: f32, s: u32| {
        let (px, py) = ((fw / cx).round().max(1.0), (fh / cy).round().max(1.0));
        noise(x / fw * px, y / fh * py, px as i32, py as i32, seed + s)
    };
    tile(w, h, move |x, y| {
        let warp = grain(x, y, 512.0, 90.0, 1) * 46.0 + grain(x, y, 190.0, 40.0, 2) * 9.0;
        let ring = 0.5 + 0.5 * ((y + warp) * 0.17).sin();
        let band = grain(x, y + warp * 0.5, 768.0, 34.0, 3);
        let fiber = grain(x, y, 150.0, 2.0, 4);
        let pore = grain(x, y, 46.0, 1.5, 5).powi(5);
        let v = 0.30 * ring + 0.42 * band + 0.28 * fiber - 0.30 * pore;
        let mix = |i: usize| dark[i] + (light[i] - dark[i]) * v;
        [mix(0), mix(1), mix(2), 255.0]
    })
}

/// Fine threads crossing at right angles.
fn linen() -> Pixels {
    tile(512, 512, |x, y| {
        let warp = noise(x / 2.0, y / 16.0, 256, 32, 11) - 0.5;
        let weft = noise(x / 16.0, y / 2.0, 32, 256, 12) - 0.5;
        let speck = hash(x as i32, y as i32, 13) - 0.5;
        let v = 50.0 + warp * 11.0 + weft * 11.0 + speck * 6.0;
        [v, v * 1.01, v * 1.05, 255.0]
    })
}

/// Hairline scratches, white or black at low strength, to lay over any gradient.
fn brushed() -> Pixels {
    tile(1024, 128, |x, y| {
        let v = 0.6 * noise(x / 128.0, y, 8, 128, 21) + 0.4 * noise(x / 32.0, y, 32, 128, 22) - 0.5;
        let a = (v.abs() * 46.0).min(255.0);
        let c = if v > 0.0 { a } else { 0.0 };
        [c, c, c, a]
    })
}

/// Repeats a tile over `r`, starting `(dx, dy)` points into it.
pub fn fill(c: &mut Canvas, tex: &Pixels, r: Rect, dx: f32, dy: f32) {
    let (tw, th) = (tex.width() as f32 / SCALE, tex.height() as f32 / SCALE);
    let mut y = r.y;
    let mut oy = dy.rem_euclid(th);
    while y < r.y + r.h {
        let h = (th - oy).min(r.y + r.h - y);
        let (mut x, mut ox) = (r.x, dx.rem_euclid(tw));
        while x < r.x + r.w {
            let w = (tw - ox).min(r.x + r.w - x);
            c.image(tex, Rect::new(ox * SCALE, oy * SCALE, w * SCALE, h * SCALE), Rect::new(x, y, w, h));
            x += w;
            ox = 0.0;
        }
        y += h;
        oy = 0.0;
    }
}
