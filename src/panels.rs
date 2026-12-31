//! Finds the panels of a page. It looks for the straight strips of paper between them, cuts the page
//! there, and does the same with each part. The order of the cuts is the order to read the panels.

/// A part of a page. The page goes from 0 to 1 in both directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for Panel {
    /// The whole page.
    fn default() -> Panel {
        Panel { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }
    }
}

/// A small picture of a page: red, green, blue and a byte without a meaning for each pixel.
#[derive(Clone, Debug, PartialEq)]
pub struct Small {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// The height of the small picture that this works with. A strip of paper still has some pixels there.
pub const HIGH: usize = 960;
/// The least side of a panel and the most width of a strip, as parts of the height of the page.
const SIDE: f32 = 0.05;
const STRIP: f32 = 0.045;
/// The least part of the page that a panel has.
const AREA: f32 = 0.012;
/// The steepest strip, and the step between two angles.
const STEEP: f32 = 0.27;
const TURN_STEP: f32 = 0.006;
/// How good a place of a line is: paper in a strip, and paper in a large empty part.
const GOOD: u8 = 10;
const PALE: u8 = 6;
/// Ink that is not a thin line.
const DARK: u8 = 5;
/// How sure a strip must be.
const SURE: f32 = 0.7;
/// The least height of a part with panels side by side when there is no paper between them, the least
/// width of such a panel, and how sure the line must be.
const LOW: f32 = 0.23;
const NARROW: f32 = 0.125;
const CLEAR: f32 = 0.88;
/// How far the rows of two columns can be from each other, as a part of the height of the page.
const LEVEL: f32 = 0.02;
/// The side of a square of the small picture, and how much of a page of letters has text in it.
const SQUARE: usize = 24;
const TEXT: f32 = 0.2;
/// How far the frame can be from the side of a panel, as a part of the height of the page.
const FRAME: f32 = 0.07;
/// How much paper a line without a picture has.
const EMPTY: f32 = 0.965;
/// How far a balloon goes over the edge of its panel, as a part of the height of the page.
const OVER: f32 = 0.03;
/// The height of a piece that can be a part of a balloon, and how much paper such a piece has.
const PIECE: f32 = 0.13;
const WORDS: f32 = 0.36;
/// The most panels of a page. With more of them the page is something else.
const MANY: usize = 30;

/// A straight line: `y = a + b * x`. For the lines that go down, x and y change their places.
#[derive(Clone, Copy)]
struct Line {
    a: f32,
    b: f32,
}

fn flat(a: f32) -> Line {
    Line { a, b: 0.0 }
}

impl Line {
    fn at(self, x: f32) -> f32 {
        self.a + self.b * x
    }
    fn up(self, by: f32) -> Line {
        Line { a: self.a + by, b: self.b }
    }
}

/// A part of the page between four lines.
#[derive(Clone, Copy)]
struct Zone {
    top: Line,
    bottom: Line,
    left: Line,
    right: Line,
}

impl Zone {
    /// The same part with x and y in the other order.
    fn flip(self) -> Zone {
        Zone { top: self.left, bottom: self.right, left: self.top, right: self.bottom }
    }

    /// The rectangle around a part of the page.
    fn panel(self, w: f32, h: f32) -> Panel {
        let (mx, my) = (self.left.at(h * 0.5), self.top.at(w * 0.5));
        let (nx, ny) = (self.right.at(h * 0.5), self.bottom.at(w * 0.5));
        let x0 = self.left.at(my).min(self.left.at(ny)).clamp(0.0, w);
        let x1 = (self.right.at(my).max(self.right.at(ny)) + 1.0).clamp(0.0, w);
        let y0 = self.top.at(mx).min(self.top.at(nx)).clamp(0.0, h);
        let y1 = (self.bottom.at(mx).max(self.bottom.at(nx)) + 1.0).clamp(0.0, h);
        Panel { x: x0 / w, y: y0 / h, w: (x1 - x0).max(1.0) / w, h: (y1 - y0).max(1.0) / h }
    }

    /// The two ends of a line in a part.
    fn ends(self, l: Line) -> (f32, f32) {
        (self.left.at(l.at(self.left.a)), self.right.at(l.at(self.right.a)))
    }
}

/// How good each place is for a line from the left to the right.
struct Plane {
    w: usize,
    h: usize,
    q: Vec<u8>,
}

/// The places with one colour of paper.
struct Paper {
    across: Plane,
    down: Plane,
    /// How good a line must be.
    least: f32,
    light: bool,
}

/// A strip of paper: its two sides and how good it is.
#[derive(Clone, Copy)]
struct Strip {
    from: Line,
    to: Line,
    good: f32,
}

fn better(a: Option<Strip>, b: Option<Strip>) -> Option<Strip> {
    match (a, b) {
        (None, b) => b,
        (a, None) => a,
        (Some(x), Some(y)) => if y.good > x.good { b } else { a },
    }
}

/// The panels of a page in reading order. With `back`, the page is mirrored first, so the order and
/// the places are for the model of a book from right to left. A page without strips is one panel.
pub fn panels(page: &Small, back: bool) -> Vec<Panel> {
    let whole = vec![Panel::default()];
    if page.w < 64 || page.h < 64 {
        return whole;
    }
    let mirror;
    let small = if back {
        mirror = flipped(page);
        &mirror
    } else {
        page
    };
    let papers = papers_of(small);
    let seams = seams_of(small);
    let (w, h) = (small.w as f32, small.h as f32);
    let all = Zone { top: flat(0.0), bottom: flat(h - 1.0), left: flat(0.0), right: flat(w - 1.0) };
    let mut zones = Vec::new();
    split(&mut zones, &papers, &seams, all, None, 0);
    let out: Vec<Panel> = zones.iter().map(|z| z.panel(w, h)).collect();
    let sum: f32 = out.iter().map(|p| p.w * p.h).sum();
    if out.len() < 2 || out.len() > MANY || sum < 0.4 || is_text(small) {
        return whole;
    }
    (0..out.len()).map(|i| snug(&papers, &seams, grow(&papers, &out, i))).collect()
}

/// The same picture with its left and right sides changed.
fn flipped(p: &Small) -> Small {
    let mut px = p.px.clone();
    for row in px.chunks_exact_mut(p.w * 4) {
        let (cells, _) = row.as_chunks_mut::<4>();
        cells.reverse();
    }
    Small { w: p.w, h: p.h, px }
}

/// Cuts a part of the page at its best strip, or keeps it as a panel. The paper of a page is light
/// or dark, and `light` is that of the first cut. After it, a dark wall is not a strip on a white
/// page.
fn split(out: &mut Vec<Zone>, papers: &[Paper], seams: &[Paper], zone: Zone, light: Option<bool>, deep: usize) {
    let z = trim(papers, zone);
    let (w, h) = (papers[0].across.w as f32, papers[0].across.h as f32);
    let p = z.panel(w, h);
    let least = SIDE * h;
    if p.w * w < least || p.h * h < least || p.w * p.h < AREA {
        return;
    }
    let (mut row, mut column): (Option<Strip>, Option<Strip>) = (None, None);
    let mut used = light;
    let mut seam = false;
    if deep < 12 {
        let mut best = 0.0;
        for q in papers {
            if light.is_some_and(|one| one != q.light) {
                continue;
            }
            row = better(row, q.across.strip(z, q.least, least));
            column = better(column, q.down.strip(z.flip(), q.least, least));
            for t in [row, column].into_iter().flatten() {
                if t.good > best {
                    best = t.good;
                    used = Some(q.light);
                }
            }
        }
        // Panels without paper between them have only a thin line there, or their pictures touch.
        if row.is_none() && column.is_none() {
            for q in seams {
                row = better(row, q.across.strip(z, q.least, least * 1.6));
                // In a low part, a line that goes down is usually a wall or a door.
                if p.h >= LOW {
                    column = better(column, q.down.strip(z.flip(), q.least, NARROW * h));
                }
            }
            if column.is_some_and(|s| s.good < CLEAR) {
                column = None;
            }
            seam = true;
        }
    }
    // The rows come first, unless the columns are clearly better.
    if let (Some(r), Some(c)) = (row, column) {
        if r.good >= c.good - 0.18 { column = None } else { row = None }
    }
    let (mut a, mut b) = (z, z);
    if let Some(s) = row {
        (a.bottom, b.top) = (s.from, s.to);
    } else if let Some(s) = column {
        (a.right, b.left) = (s.from, s.to);
    } else {
        return out.push(z);
    }
    // Without paper, a line that leaves only a small piece is a part of the picture.
    if seam && (is_piece(papers, a, column.is_some()) || is_piece(papers, b, column.is_some())) {
        return out.push(z);
    }
    let start = out.len();
    split(out, papers, seams, a, used, deep + 1);
    let mid = out.len();
    split(out, papers, seams, b, used, deep + 1);
    // A cut that leaves only one panel has cut a word or a balloon off.
    if out.len() < start + 2 && (mid == start || out.len() == mid) {
        out.truncate(start);
        out.push(z);
    } else if column.is_some() {
        let right = out.split_off(mid);
        let left = out.split_off(start);
        weave(out, &left, &right, w, h);
    }
}

/// Whether a part has only a small piece of picture in it.
fn is_piece(papers: &[Paper], zone: Zone, across: bool) -> bool {
    let (w, h) = (papers[0].across.w as f32, papers[0].across.h as f32);
    let p = trim(papers, zone).panel(w, h);
    if across { p.w * w < NARROW * h * 0.9 } else { p.h < SIDE * 1.5 }
}

/// Puts two columns together. When their rows are at the same height, the eye goes along the rows. A
/// balloon that goes over the strip between two rows can hide this from `split`.
fn weave(out: &mut Vec<Zone>, left: &[Zone], right: &[Zone], w: f32, h: f32) {
    for z in left {
        let y = z.panel(w, h).end();
        if let (Some((a1, a2)), Some((b1, b2))) = (level(left, y, w, h), level(right, y, w, h)) {
            weave(out, &a1, &b1, w, h);
            weave(out, &a2, &b2, w, h);
            return;
        }
    }
    out.extend_from_slice(left);
    out.extend_from_slice(right);
}

/// The panels above and below a height. None when one goes over it, or when all are on one side.
fn level(all: &[Zone], y: f32, w: f32, h: f32) -> Option<(Vec<Zone>, Vec<Zone>)> {
    let (mut above, mut below) = (Vec::new(), Vec::new());
    for &z in all {
        let p = z.panel(w, h);
        if p.end() < y + LEVEL {
            above.push(z);
        } else if p.y > y - LEVEL {
            below.push(z);
        } else {
            return None;
        }
    }
    (!above.is_empty() && !below.is_empty()).then_some((above, below))
}

/// Whether the page has letters and no story. In a square with text there is much paper, and it
/// changes often from paper to ink.
fn is_text(p: &Small) -> bool {
    let (mut n, mut all) = (0, 0);
    for r in 0..p.h / SQUARE {
        for c in 0..p.w / SQUARE {
            let (mut paper, mut turns) = (0, 0);
            for y in r * SQUARE..(r + 1) * SQUARE {
                let mut was = false;
                for x in c * SQUARE..(c + 1) * SQUARE {
                    let i = (y * p.w + x) * 4;
                    let on = p.px[i..i + 3].iter().all(|&v| v > 220);
                    paper += on as usize;
                    turns += (on != was && x > c * SQUARE) as usize;
                    was = on;
                }
            }
            let size = SQUARE * SQUARE;
            all += 1;
            n += (paper * 100 > size * 40 && paper * 100 < size * 93 && turns * 100 > size * 9) as usize;
        }
    }
    n as f32 > TEXT * all as f32
}

/// Makes a panel larger where a balloon goes over its edge, but not into the other panels.
fn grow(papers: &[Paper], all: &[Panel], i: usize) -> Panel {
    let (w, h) = (papers[0].across.w as f32, papers[0].across.h as f32);
    let mut p = all[i];
    for side in 0..4 {
        for _ in 0..(OVER * h) as usize {
            let mut q = p;
            // The next line outside of the panel.
            let edge = match side {
                0 => {
                    q.y -= 1.0 / h;
                    q.h += 1.0 / h;
                    flat(q.y * h)
                }
                1 => {
                    q.h += 1.0 / h;
                    flat((q.y + q.h) * h - 1.0)
                }
                2 => {
                    q.x -= 1.0 / w;
                    q.w += 1.0 / w;
                    flat(q.x * w)
                }
                _ => {
                    q.w += 1.0 / w;
                    flat((q.x + q.w) * w - 1.0)
                }
            };
            if q.x < 0.0 || q.y < 0.0 || q.x + q.w > 1.0 || q.y + q.h > 1.0 {
                break;
            }
            let into = all.iter().enumerate().any(|(k, o)| k != i && q.shared(*o) > p.shared(*o) + 0.0000001);
            let empty = papers.iter().any(|c| {
                let part = if side < 2 { c.across.paper(p.x * w, (p.x + p.w) * w - 1.0, edge) } else { c.down.paper(p.y * h, (p.y + p.h) * h - 1.0, edge) };
                part > EMPTY
            });
            if into || empty {
                break;
            }
            p = q;
        }
    }
    p
}

/// Moves the sides of a panel to its frame. The picture behind it can go down beside it, and then
/// there is a corner with paper outside of the frame.
fn snug(papers: &[Paper], seams: &[Paper], p: Panel) -> Panel {
    let (w, h) = (papers[0].across.w as f32, papers[0].across.h as f32);
    let (top, bottom) = (p.y * h, (p.y + p.h) * h - 1.0);
    let (left, right) = (p.x * w, (p.x + p.w) * w - 1.0);
    let x0 = frame(papers, seams, true, top, bottom, left, 1.0);
    let x1 = frame(papers, seams, true, top, bottom, right, -1.0);
    let y0 = frame(papers, seams, false, left, right, top, 1.0);
    let y1 = frame(papers, seams, false, left, right, bottom, -1.0);
    Panel { x: x0 / w, y: y0 / h, w: (x1 - x0 + 1.0) / w, h: (y1 - y0 + 1.0) / h }
}

/// The place of the frame near one side of a panel, or the side itself. `on` is the way into the
/// panel.
fn frame(papers: &[Paper], seams: &[Paper], down: bool, from: f32, to: f32, side: f32, on: f32) -> f32 {
    for c in papers {
        let plane = if down { &c.down } else { &c.across };
        // With more paper there, it is a balloon that goes over the frame.
        // Beside an edge with an angle, the paper gets less on the way to it. Beside a frame it does not.
        let out = plane.paper(from, to, flat(side + on * 2.0));
        if !c.light || !(0.2..=0.88).contains(&out) {
            continue;
        }
        let (mut best, mut most) = (side, 0.0f32);
        for k in 3..(FRAME * HIGH as f32) as usize {
            let at = side + on * k as f32;
            for s in seams {
                let q = if down { &s.down } else { &s.across };
                let good = q.good(from, to, flat(at), 1, most.max(0.7));
                if good > most && plane.paper(from, to, flat(at + on * 4.0)) < out * 0.5 && plane.paper(from, to, flat(at - on * 4.0)) > out * 0.9 {
                    most = good;
                    best = at;
                }
            }
        }
        return best;
    }
    side
}

impl Panel {
    fn end(self) -> f32 {
        self.y + self.h
    }

    /// How much of the page two panels have together. The rectangles of panels with an angle go over
    /// each other.
    fn shared(self, b: Panel) -> f32 {
        let w = (self.x + self.w).min(b.x + b.w) - self.x.max(b.x);
        let h = (self.y + self.h).min(b.y + b.h) - self.y.max(b.y);
        if w <= 0.0 || h <= 0.0 { 0.0 } else { w * h }
    }
}

/// Takes the empty paper around a part away.
fn trim(papers: &[Paper], mut z: Zone) -> Zone {
    for p in papers {
        (z.top, z.bottom) = p.across.inner(z);
        (z.left, z.right) = p.down.inner(z.flip());
    }
    z
}

impl Plane {
    /// The top and the bottom line of a part without the empty paper there.
    fn inner(&self, z: Zone) -> (Line, Line) {
        let (mut top, mut bottom) = (z.top, z.bottom);
        let mid = self.w as f32 * 0.5;
        while top.at(mid) < bottom.at(mid) && self.empty(z, top) {
            top.a += 1.0;
        }
        while bottom.at(mid) > top.at(mid) && self.empty(z, bottom) {
            bottom.a -= 1.0;
        }
        (top, bottom)
    }

    fn empty(&self, z: Zone, l: Line) -> bool {
        let (x0, x1) = z.ends(l);
        self.paper(x0, x1, l) > EMPTY
    }

    /// How much of a line is paper of any kind.
    fn paper(&self, x0: f32, x1: f32, l: Line) -> f32 {
        let (mut n, mut sum) = (0, 0);
        let mut x = x0.max(0.0);
        let end = x1.min(self.w as f32 - 1.0);
        while x <= end {
            let y = l.at(x);
            n += 1;
            if y >= 0.0 && y < self.h as f32 && self.q[y as usize * self.w + x as usize] >= PALE {
                sum += 1;
            }
            x += 2.0;
        }
        if n == 0 { 0.0 } else { sum as f32 / n as f32 }
    }

    /// How good a line is, from 0 to 1. It is 0 when it cannot be `least` any more.
    fn good(&self, x0: f32, x1: f32, l: Line, step: usize, least: f32) -> f32 {
        let from = x0.max(0.0) as usize;
        let to = x1.clamp(0.0, self.w as f32 - 1.0) as usize;
        if to <= from {
            return 0.0;
        }
        let n = (to - from) / step + 1;
        let most = ((1.0 - least) * n as f32 * GOOD as f32) as u64;
        let mut y = ((l.at(from as f32) + 0.5) * 65536.0) as i64;
        let dy = (l.b * step as f32 * 65536.0) as i64;
        let end = (self.h as i64) << 16;
        let last = y + dy * (n as i64 - 1);
        let mut lost = 0u64;
        let (mut x, mut i) = (from, 0);
        // A line with both ends on the page is on it everywhere.
        let whole = y.min(last) >= 0 && y.max(last) < end;
        while i < n {
            let stop = (i + 16).min(n);
            while i < stop {
                let q = if whole || (y >= 0 && y < end) { self.q[(y >> 16) as usize * self.w + x] } else { 0 };
                lost += (GOOD - q) as u64;
                x += step;
                y += dy;
                i += 1;
            }
            if lost > most {
                return 0.0;
            }
        }
        1.0 - lost as f32 / (n as f32 * GOOD as f32)
    }

    /// The best strip from the left to the right side of a part.
    fn strip(&self, z: Zone, least: f32, side: f32) -> Option<Strip> {
        let half = self.h as f32 * 0.5;
        let mid = (z.left.at(half) + z.right.at(half)) * 0.5;
        let mut best: Option<Strip> = None;
        let steps = (STEEP / TURN_STEP) as i64;
        for k in -steps..=steps {
            let b = k as f32 * TURN_STEP;
            let mut c = z.top.at(mid) + side;
            let end = z.bottom.at(mid) - side;
            while c < end {
                let l = Line { a: c - b * mid, b };
                c += 2.0;
                let (x0, x1) = z.ends(l);
                // The strip stays inside of the part.
                if l.at(x0) < z.top.at(x0) + 4.0 || l.at(x1) < z.top.at(x1) + 4.0 || l.at(x0) > z.bottom.at(x0) - 4.0 || l.at(x1) > z.bottom.at(x1) - 4.0 {
                    continue;
                }
                if self.good(x0, x1, l, 4, least) <= 0.0 {
                    continue;
                }
                let Some(s) = self.widen(x0, x1, l, least) else { continue };
                c = c.max(s.to.at(mid) + 1.0);
                if !self.is_words(z, z.top, s.from, mid) && !self.is_words(z, s.to, z.bottom, mid) {
                    best = better(best, Some(s));
                }
            }
        }
        let first = best?;
        // The angle can be a little better than the steps above.
        for k in -2..3 {
            let b = first.from.b + k as f32 * 0.002;
            let l = Line { a: (first.from.at(mid) + first.to.at(mid)) * 0.5 - b * mid, b };
            let (x0, x1) = z.ends(l);
            if self.good(x0, x1, l, 1, least) > 0.0 {
                best = better(best, self.widen(x0, x1, l, least));
            }
        }
        best
    }

    /// Whether the thin piece between two lines is a part of a balloon: it has much paper in it.
    fn is_words(&self, z: Zone, from: Line, to: Line, mid: f32) -> bool {
        if to.at(mid) - from.at(mid) > PIECE * HIGH as f32 {
            return false;
        }
        let mut sum = 0.0;
        for k in 0..16 {
            let part = (k as f32 + 0.5) / 16.0;
            let l = Line { a: from.a + (to.a - from.a) * part, b: from.b + (to.b - from.b) * part };
            let (x0, x1) = z.ends(l);
            sum += self.paper(x0, x1, l);
        }
        sum > WORDS * 16.0
    }

    /// The strip around a line, when it is one. A strip between panels has their edges on both sides.
    /// In a balloon there is more paper beside the space between two lines of text.
    fn widen(&self, x0: f32, x1: f32, l: Line, least: f32) -> Option<Strip> {
        let good = self.good(x0, x1, l, 1, least - 0.04);
        if good <= 0.0 {
            return None;
        }
        let (mut from, mut to) = (l, l);
        let most = STRIP * HIGH as f32;
        while to.a - from.a < most && self.good(x0, x1, from.up(-1.0), 2, least - 0.06) > 0.0 {
            from.a -= 1.0;
        }
        while to.a - from.a < most && self.good(x0, x1, to.up(1.0), 2, least - 0.06) > 0.0 {
            to.a += 1.0;
        }
        let beside = (self.paper(x0, x1, from.up(-3.0)) + self.paper(x0, x1, to.up(3.0))) * 0.5;
        let all = (good + 1.0 - beside) * 0.5;
        if all < SURE {
            return None;
        }
        // A wide strip and one without an angle are more probable.
        Some(Strip { from, to, good: all + (to.a - from.a).min(10.0) * 0.004 - l.b.abs() * 0.1 })
    }
}

/// The kinds of paper that the page can have: white, black and the colour of its edge.
fn papers_of(p: &Small) -> Vec<Paper> {
    let edge = edge_of(p);
    std::thread::scope(|s| {
        let white = s.spawn(|| paper(p, [255; 3], 34, 0.8));
        let black = s.spawn(|| paper(p, [0; 3], 22, 0.93));
        let own = edge.map(|c| s.spawn(move || paper(p, c, 26, 0.84)));
        [Some(white), Some(black), own].into_iter().flatten().map(|t| t.join().unwrap()).collect()
    })
}

/// The colour that most of the edge of the page has, when it is not white or black.
fn edge_of(p: &Small) -> Option<[i32; 3]> {
    let mut count = vec![0u32; 4096];
    let mut sum = vec![[0i64; 3]; 4096];
    let mut n = 0;
    for y in 0..p.h {
        for x in 0..p.w {
            if x >= 6 && x + 6 < p.w && y >= 6 && y + 6 < p.h {
                continue;
            }
            let c: [u8; 3] = p.px[(y * p.w + x) * 4..][..3].try_into().unwrap();
            let k = (c[0] as usize >> 4 << 8) | (c[1] as usize >> 4 << 4) | c[2] as usize >> 4;
            count[k] += 1;
            for (s, v) in sum[k].iter_mut().zip(c) {
                *s += v as i64;
            }
            n += 1;
        }
    }
    let mut k = 0;
    for i in 0..4096 {
        if count[i] > count[k] {
            k = i;
        }
    }
    if count[k] * 4 < n {
        return None;
    }
    let c = sum[k].map(|s| (s / count[k] as i64) as i32);
    if *c.iter().min()? > 232 || *c.iter().max()? < 18 { None } else { Some(c) }
}

/// Finds the thin lines of ink, the thin lines of paper and the places where two pictures touch.
fn seams_of(p: &Small) -> Vec<Paper> {
    let (w, h) = (p.w, p.h);
    let light: Vec<u8> = p.px.as_chunks::<4>().0.iter().map(|c| ((c[0] as u32 * 3 + c[1] as u32 * 6 + c[2] as u32) / 10) as u8).collect();
    let light = &light;
    std::thread::scope(|s| {
        let kinds: Vec<_> = (0..3)
            .map(|kind| {
                s.spawn(move || {
                    let (mut across, mut down) = (vec![0u8; w * h], vec![0u8; w * h]);
                    for y in 0..h {
                        for x in 0..w {
                            if y >= 3 && y + 3 < h {
                                across[y * w + x] = seam(p, light, y * w + x, w, kind);
                            }
                            if x >= 3 && x + 3 < w {
                                down[x * h + y] = seam(p, light, y * w + x, 1, kind);
                            }
                        }
                    }
                    Paper { across: Plane { w, h, q: across }, down: Plane { w: h, h: w, q: down }, least: if kind == 2 { 0.86 } else { 0.8 }, light: kind == 1 }
                })
            })
            .collect();
        kinds.into_iter().map(|t| t.join().unwrap()).collect()
    })
}

/// How good a place is for a line without paper. `light` is how light each pixel is, and `far` is the
/// way to the next pixel over the line.
#[inline(always)]
fn seam(p: &Small, light: &[u8], i: usize, far: usize, kind: u8) -> u8 {
    let c = light[i] as i32;
    if kind == 2 {
        let (a, b) = (&p.px[(i - 2 * far) * 4..][..3], &p.px[(i + far) * 4..][..3]);
        let d = (0..3).map(|k| (a[k] as i32 - b[k] as i32).abs()).max().unwrap_or(0);
        return if d >= 42 {
            GOOD
        } else if d >= 26 {
            PALE
        } else if c < 24 {
            DARK
        } else {
            0
        };
    }
    let at = |k: usize| light[k] as i32;
    let (a1, a2) = (at(i - 2 * far), at(i - 3 * far));
    let (b1, b2) = (at(i + 2 * far), at(i + 3 * far));
    if kind == 0 {
        let (a, b) = (a1.max(a2), b1.max(b2));
        return if c < 120 && a.min(b) - c >= 28 {
            GOOD
        } else if c < 64 && a.max(b) - c >= 40 {
            8
        } else if c < 40 {
            DARK
        } else {
            0
        };
    }
    let (a, b) = (a1.min(a2), b1.min(b2));
    if c > 130 && c - a.max(b) >= 28 {
        GOOD
    } else if c > 200 && c - a.min(b) >= 40 {
        8
    } else if c > 235 {
        DARK
    } else {
        0
    }
}

/// Finds one colour of paper. Its places are good when there are not many of them side by side, and
/// pale when there are.
fn paper(p: &Small, colour: [i32; 3], near: i32, least: f32) -> Paper {
    let (w, h) = (p.w, p.h);
    let most = (STRIP * HIGH as f32) as usize;
    let on: Vec<bool> = p.px.as_chunks::<4>().0.iter().map(|c| (0..3).all(|k| (c[k] as i32 - colour[k]).abs() <= near)).collect();
    let (mut across, mut down) = (vec![0u8; w * h], vec![0u8; w * h]);
    for x in 0..w {
        let mut y = 0;
        while y < h {
            let from = y;
            while y < h && on[y * w + x] {
                y += 1;
            }
            let q = if y - from <= most { GOOD } else { PALE };
            for k in from..y {
                across[k * w + x] = q;
            }
            y += 1;
        }
    }
    for y in 0..h {
        let mut x = 0;
        while x < w {
            let from = x;
            while x < w && on[y * w + x] {
                x += 1;
            }
            let q = if x - from <= most { GOOD } else { PALE };
            for k in from..x {
                down[k * h + y] = q;
            }
            x += 1;
        }
    }
    Paper { across: Plane { w, h, q: across }, down: Plane { w: h, h: w, q: down }, least, light: colour.iter().sum::<i32>() > 380 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of 400 by 600 pixels with one colour.
    fn blank(c: u8) -> Small {
        Small { w: 400, h: 600, px: [c, c, c, 255].repeat(400 * 600) }
    }

    impl Small {
        fn put(&mut self, x: usize, y: usize, c: [usize; 3]) {
            for (k, v) in c.into_iter().enumerate() {
                self.px[(y * self.w + x) * 4 + k] = v as u8;
            }
        }

        /// Draws a panel with many colours, none of them that of the paper. Its lower edge goes up by
        /// `slope` for each pixel, and its upper one by `top`.
        fn draw(&mut self, [x0, y0, x1, y1]: [usize; 4], slope: f32, top: f32) {
            for x in x0..x1 {
                let a = y0 as f32 - top * (x - x0) as f32;
                let b = y1 as f32 - slope * (x - x0) as f32;
                for y in a as usize..b as usize {
                    self.put(x, y, [60 + (x * 7 + y * 3) % 120, 70 + (x * 3 + y * 11) % 110, 60 + (x * 5 + y * 5) % 130]);
                }
            }
        }

        /// Draws a panel with a dark or a light picture.
        fn wash(&mut self, [x0, y0, x1, y1]: [usize; 4], c: usize) {
            for y in y0..y1 {
                for x in x0..x1 {
                    self.put(x, y, [0, 1, 2].map(|k| c + k * 9 + (x + y * 2) % 13));
                }
            }
        }
    }

    /// The corners of the panels in pixels, to the nearest 10. The small pictures of these tests are
    /// 600 pixels high, as the page.
    fn found(p: &Small) -> Vec<[u32; 4]> {
        let near = |x: f32, n: f32| (x * n / 10.0).round() as u32 * 10;
        panels(p, false).iter().map(|q| [near(q.x, 400.0), near(q.y, 600.0), near(q.x + q.w, 400.0), near(q.y + q.h, 600.0)]).collect()
    }

    #[test]
    fn the_panels_come_row_by_row() {
        for c in [255, 0] {
            let all = [[20, 20, 380, 180], [20, 190, 190, 380], [200, 190, 380, 380], [20, 390, 380, 580]];
            let mut p = blank(c);
            all.iter().for_each(|&r| p.draw(r, 0.0, 0.0));
            assert_eq!(found(&p), all.map(|r| r.map(|v| v as u32)));
        }
    }

    #[test]
    fn a_high_panel_comes_before_the_ones_beside_it() {
        let all = [[20, 20, 190, 580], [200, 20, 380, 290], [200, 300, 380, 580]];
        let mut p = blank(255);
        all.iter().for_each(|&r| p.draw(r, 0.0, 0.0));
        assert_eq!(found(&p), all.map(|r| r.map(|v| v as u32)));
        // From right to left, the page is mirrored first.
        let back = panels(&p, true);
        assert!(back.len() == 3 && back[0].h < 0.5 && back[2].h > 0.9, "{back:?}");
    }

    #[test]
    fn a_strip_can_have_an_angle() {
        let mut p = blank(255);
        p.draw([20, 20, 380, 330], 0.12, 0.0);
        p.draw([20, 342, 380, 580], 0.0, 0.12);
        let all = panels(&p, false);
        // The rectangles have all of their panels.
        assert!(all.len() == 2 && all[0].y + all[0].h > 0.53 && all[1].y < 0.51);
    }

    #[test]
    fn panels_can_touch() {
        let mut p = blank(255);
        p.wash([0, 0, 400, 240], 60);
        p.wash([0, 240, 220, 600], 190);
        p.wash([220, 240, 400, 600], 125);
        assert_eq!(found(&p), [[0, 0, 400, 240], [0, 240, 220, 600], [220, 240, 400, 600]]);
        // In a low panel, such a line is a wall.
        let mut q = blank(255);
        q.draw([0, 0, 400, 460], 0.0, 0.0);
        q.wash([0, 480, 220, 600], 190);
        q.wash([220, 480, 400, 600], 125);
        assert_eq!(panels(&q, false).len(), 2);
    }

    #[test]
    fn a_panel_ends_at_its_frame_when_the_picture_behind_it_goes_down_beside_it() {
        let mut p = blank(255);
        p.wash([0, 0, 400, 460], 120);
        // The strip above the panel, its frame of ink, and its picture.
        for y in 390..580 {
            for x in 20..380 {
                p.put(x, y, [if y < 400 { 255 } else { 0 }; 3]);
            }
        }
        p.draw([23, 403, 377, 577], 0.0, 0.0);
        for y in 390..400 {
            for x in 0..400 {
                p.put(x, y, [255; 3]);
            }
        }
        assert_eq!(found(&p), [[0, 0, 400, 390], [20, 400, 380, 580]]);
    }

    #[test]
    fn the_eye_goes_along_the_rows_when_they_are_almost_at_the_same_height() {
        let mut p = blank(255);
        for r in [[20, 20, 190, 283], [20, 289, 190, 580], [210, 20, 380, 293], [210, 299, 380, 580]] {
            p.draw(r, 0.0, 0.0);
        }
        assert_eq!(found(&p), [[20, 20, 190, 280], [210, 20, 380, 290], [20, 290, 190, 580], [210, 300, 380, 580]]);
    }

    #[test]
    fn a_page_of_letters_is_one_panel() {
        let mut p = blank(255);
        for (x0, x1) in [(20, 190), (210, 380)] {
            for y in 20..580 {
                for x in x0..x1 {
                    if y % 8 < 5 && x % 5 < 2 && !(y > 290 && y < 310) {
                        p.put(x, y, [0; 3]);
                    }
                }
            }
        }
        assert_eq!(panels(&p, false), [Panel::default()]);
    }

    #[test]
    fn a_page_with_one_picture_is_one_panel() {
        let mut p = blank(255);
        assert_eq!(panels(&p, false), [Panel::default()]);
        p.draw([0, 0, 400, 600], 0.0, 0.0);
        assert_eq!(panels(&p, false), [Panel::default()]);
        assert_eq!(panels(&Small { w: 1, h: 1, px: vec![0, 0, 0, 255] }, false), [Panel::default()]);
    }
}
