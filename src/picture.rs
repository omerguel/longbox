//! Reads and writes pictures with ImageIO.

use crate::leaves::Size;
use crate::panels::Small;
use std::ffi::{CString, c_void};
use std::path::Path;
use std::ptr::null;

type Ref = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[repr(C)]
struct Callbacks([u8; 0]);

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontAttributeName: Ref;
    static kCTForegroundColorFromContextAttributeName: Ref;
    static kCTKernAttributeName: Ref;
    fn CTFontCreateWithName(name: Ref, size: f64, how: Ref) -> Ref;
    fn CTLineCreateWithAttributedString(text: Ref) -> Ref;
    fn CTLineGetBoundsWithOptions(line: Ref, options: usize) -> Rect;
    fn CTLineDraw(line: Ref, c: Ref);
}

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: Ref;
    static kCGImageSourceCreateThumbnailWithTransform: Ref;
    static kCGImageSourceShouldCacheImmediately: Ref;
    static kCGImageSourceThumbnailMaxPixelSize: Ref;
    static kCGImagePropertyPixelWidth: Ref;
    static kCGImagePropertyPixelHeight: Ref;
    static kCGImagePropertyOrientation: Ref;
    static kCGImageDestinationLossyCompressionQuality: Ref;
    fn CGImageSourceCreateWithData(data: Ref, options: Ref) -> Ref;
    fn CGImageSourceCopyPropertiesAtIndex(src: Ref, i: usize, options: Ref) -> Ref;
    fn CGImageSourceCreateThumbnailAtIndex(src: Ref, i: usize, options: Ref) -> Ref;
    fn CGImageDestinationCreateWithData(to: Ref, kind: Ref, count: usize, options: Ref) -> Ref;
    fn CGImageDestinationAddImage(to: Ref, image: Ref, options: Ref);
    fn CGImageDestinationFinalize(to: Ref) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: Ref;
    static kCFAllocatorNull: Ref;
    static kCFTypeDictionaryKeyCallBacks: Callbacks;
    static kCFTypeDictionaryValueCallBacks: Callbacks;
    fn CFRelease(r: Ref);
    fn CFDataCreateWithBytesNoCopy(alloc: Ref, bytes: *const u8, len: isize, free: Ref) -> Ref;
    fn CFNumberCreate(alloc: Ref, kind: isize, value: *const c_void) -> Ref;
    fn CFNumberGetValue(n: Ref, kind: isize, out: *mut c_void) -> bool;
    fn CFDictionaryGetValue(d: Ref, key: Ref) -> Ref;
    fn CFDictionaryCreate(alloc: Ref, keys: *const Ref, values: *const Ref, n: isize, k: *const Callbacks, v: *const Callbacks) -> Ref;
    fn CFStringCreateWithCString(alloc: Ref, text: *const std::ffi::c_char, encoding: u32) -> Ref;
    fn CFDataCreateMutable(alloc: Ref, most: isize) -> Ref;
    fn CFDataGetLength(d: Ref) -> isize;
    fn CFDataGetBytePtr(d: Ref) -> *const u8;
    fn CFAttributedStringCreate(alloc: Ref, text: Ref, how: Ref) -> Ref;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGImageGetWidth(i: Ref) -> usize;
    fn CGImageGetHeight(i: Ref) -> usize;
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: Ref, info: u32) -> Ref;
    fn CGBitmapContextCreateImage(c: Ref) -> Ref;
    fn CGContextDrawImage(c: Ref, r: Rect, image: Ref);
    fn CGContextSetRGBFillColor(c: Ref, r: f64, g: f64, b: f64, a: f64);
    fn CGContextFillRect(c: Ref, r: Rect);
    fn CGContextSetInterpolationQuality(c: Ref, quality: i32);
    fn CGContextSetTextPosition(c: Ref, x: f64, y: f64);
}

/// A Core Foundation object that this owns.
struct Owned(Ref);

// SAFETY: images and colour spaces do not change, so threads can share them.
unsafe impl Send for Owned {}

impl Owned {
    fn new(r: Ref) -> Option<Owned> {
        (!r.is_null()).then(|| Owned(r))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

const SINT64: isize = 4;
const FLOAT64: isize = 6;
const UTF8: u32 = 0x0800_0100;
/// Blue, green, red and a byte without a meaning.
const BGRX: u32 = 6 | (2 << 12);

/// The picture in some bytes. It must not live longer than they do.
fn source(bytes: &[u8]) -> Option<Owned> {
    unsafe {
        let data = Owned::new(CFDataCreateWithBytesNoCopy(null(), bytes.as_ptr(), bytes.len() as isize, kCFAllocatorNull))?;
        Owned::new(CGImageSourceCreateWithData(data.0, null()))
    }
}

fn dictionary(pairs: &[(Ref, Ref)]) -> Option<Owned> {
    let (keys, values): (Vec<Ref>, Vec<Ref>) = pairs.iter().copied().unzip();
    unsafe {
        Owned::new(CFDictionaryCreate(null(), keys.as_ptr(), values.as_ptr(), keys.len() as isize, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks))
    }
}

/// The size of a picture, which its first kilobytes are enough for.
pub fn size(bytes: &[u8]) -> Option<Size> {
    let src = source(bytes)?;
    unsafe {
        let props = Owned::new(CGImageSourceCopyPropertiesAtIndex(src.0, 0, null()))?;
        let get = |key: Ref| {
            let n = CFDictionaryGetValue(props.0, key);
            let mut v = 0i64;
            (!n.is_null() && CFNumberGetValue(n, SINT64, (&raw mut v).cast()) && v > 0).then_some(v as u32)
        };
        let (w, h) = (get(kCGImagePropertyPixelWidth)?, get(kCGImagePropertyPixelHeight)?);
        // From 5 on, the picture lies on its side.
        let lies = get(kCGImagePropertyOrientation).is_some_and(|o| o >= 5);
        Some(if lies { Size { w: h, h: w } } else { Size { w, h } })
    }
}

/// A decoded picture.
pub struct Picture {
    image: Owned,
    pub size: Size,
}

impl Picture {
    /// Decodes a picture, at most `longest` pixels on its longer side.
    pub fn read(bytes: &[u8], longest: u32) -> Option<Picture> {
        let src = source(bytes)?;
        unsafe {
            let longest = longest as i64;
            let max = Owned::new(CFNumberCreate(null(), SINT64, (&raw const longest).cast()))?;
            let how = dictionary(&[
                (kCGImageSourceCreateThumbnailFromImageAlways, kCFBooleanTrue),
                (kCGImageSourceCreateThumbnailWithTransform, kCFBooleanTrue),
                (kCGImageSourceShouldCacheImmediately, kCFBooleanTrue),
                (kCGImageSourceThumbnailMaxPixelSize, max.0),
            ])?;
            let image = Owned::new(CGImageSourceCreateThumbnailAtIndex(src.0, 0, how.0))?;
            let size = Size { w: CGImageGetWidth(image.0) as u32, h: CGImageGetHeight(image.0) as u32 };
            Some(Picture { image, size })
        }
    }

    /// Draws the picture on white paper: blue, green, red and one more byte for each pixel.
    ///
    /// # Safety
    /// `to` has room for `h` rows of `row` bytes, and a row has room for `w` pixels.
    pub unsafe fn draw(&self, to: *mut u8, w: usize, h: usize, row: usize) -> bool {
        unsafe {
            let Some(space) = Owned::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB)) else { return false };
            let Some(c) = Owned::new(CGBitmapContextCreate(to.cast(), w, h, 8, row, space.0, BGRX)) else { return false };
            let all = Rect { x: 0.0, y: 0.0, w: w as f64, h: h as f64 };
            CGContextSetRGBFillColor(c.0, 1.0, 1.0, 1.0, 1.0);
            CGContextFillRect(c.0, all);
            // 3 is the best one.
            CGContextSetInterpolationQuality(c.0, 3);
            CGContextDrawImage(c.0, all, self.image.0);
            true
        }
    }

    /// The pixels of the picture at its own size.
    pub fn pixels(&self) -> Option<Vec<u8>> {
        let (w, h) = (self.size.w as usize, self.size.h as usize);
        let mut out = vec![0u8; w * h * 4];
        unsafe { self.draw(out.as_mut_ptr(), w, h, w * 4) }.then_some(out)
    }
}

/// A word in white on black, with some room around its letters.
pub fn word(text: &str, font: &str, size: f64, kern: f64) -> Option<(Vec<u8>, Size)> {
    let string = |s: &str| CString::new(s).ok().and_then(|s| unsafe { Owned::new(CFStringCreateWithCString(null(), s.as_ptr(), UTF8)) });
    unsafe {
        let font = Owned::new(CTFontCreateWithName(string(font)?.0, size, null()))?;
        let kern = Owned::new(CFNumberCreate(null(), FLOAT64, (&raw const kern).cast()))?;
        let how = dictionary(&[(kCTFontAttributeName, font.0), (kCTForegroundColorFromContextAttributeName, kCFBooleanTrue), (kCTKernAttributeName, kern.0)])?;
        let text = Owned::new(CFAttributedStringCreate(null(), string(text)?.0, how.0))?;
        let line = Owned::new(CTLineCreateWithAttributedString(text.0))?;
        // The real edges of the letters.
        let b = CTLineGetBoundsWithOptions(line.0, 1 << 3);
        // The smaller sizes of the picture must have black sides too.
        let (edge, side) = (4.0, 28.0);
        let (w, h) = ((b.w + side * 2.0).ceil() as usize, (b.h + edge * 2.0).ceil() as usize);
        let mut px = vec![0u8; w * h * 4];
        let space = Owned::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
        let c = Owned::new(CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, space.0, BGRX))?;
        CGContextSetRGBFillColor(c.0, 1.0, 1.0, 1.0, 1.0);
        CGContextSetTextPosition(c.0, side - b.x, edge - b.y);
        CTLineDraw(line.0, c.0);
        // The card reads the values as light.
        px.iter_mut().for_each(|v| *v = ((*v as f32 / 255.0).powf(1.0 / 2.2) * 255.0).round() as u8);
        Some((px, Size { w: w as u32, h: h as u32 }))
    }
}

/// The kinds of files that this writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Jpeg,
    Png,
}

/// Pixels as the bytes of a file.
pub fn pack(px: &[u8], size: Size, kind: Kind) -> Option<Vec<u8>> {
    let (w, h) = (size.w as usize, size.h as usize);
    if w == 0 || h == 0 || px.len() < w * h * 4 {
        return None;
    }
    unsafe {
        let space = Owned::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
        let c = Owned::new(CGBitmapContextCreate(px.as_ptr().cast_mut().cast(), w, h, 8, w * 4, space.0, BGRX))?;
        let image = Owned::new(CGBitmapContextCreateImage(c.0))?;
        let name = CString::new(if kind == Kind::Png { "public.png" } else { "public.jpeg" }).ok()?;
        let name = Owned::new(CFStringCreateWithCString(null(), name.as_ptr(), UTF8))?;
        let out = Owned::new(CFDataCreateMutable(null(), 0))?;
        let to = Owned::new(CGImageDestinationCreateWithData(out.0, name.0, 1, null()))?;
        let q = 0.88f64;
        let q = Owned::new(CFNumberCreate(null(), FLOAT64, (&raw const q).cast()))?;
        let how = dictionary(&[(kCGImageDestinationLossyCompressionQuality, q.0)])?;
        CGImageDestinationAddImage(to.0, image.0, how.0);
        CGImageDestinationFinalize(to.0).then(|| std::slice::from_raw_parts(CFDataGetBytePtr(out.0), CFDataGetLength(out.0) as usize).to_vec())
    }
}

/// Writes a file so that all of its bytes are there or none.
pub fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(part, path)
}

/// Makes a picture smaller: each new pixel is the mean of the ones below it. The new rows have red
/// first, as the panel finder wants them.
pub fn shrink(px: &[u8], w: usize, h: usize, row: usize, high: usize) -> Small {
    let nh = high.min(h).max(1);
    let nw = (w * nh / h).max(1);
    // Where each new column starts, with eight bits for the part of a pixel.
    let edges = |n: usize, m: usize| -> Vec<usize> { (0..=m).map(|i| i * n * 256 / m).collect() };
    let (xs, ys) = (edges(w, nw), edges(h, nh));
    let mut out = vec![255u8; nw * nh * 4];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(4);
    let band = nh.div_ceil(threads);
    std::thread::scope(|s| {
        for (b, part) in out.chunks_mut(band * nw * 4).enumerate() {
            let (xs, ys) = (&xs, &ys);
            s.spawn(move || {
                let mut sums = vec![[0u32; 3]; w];
                for (i, to) in part.chunks_exact_mut(nw * 4).enumerate() {
                    let (y0, y1) = (ys[b * band + i], ys[b * band + i + 1]);
                    sums.fill([0; 3]);
                    let mut y = y0;
                    let high = (y1 - y0) as u64;
                    while y < y1 {
                        let next = (((y >> 8) + 1) << 8).min(y1);
                        let k = (next - y) as u32;
                        let from = &px[(y >> 8) * row..][..w * 4];
                        for (s, c) in sums.iter_mut().zip(from.as_chunks::<4>().0) {
                            s[0] += c[2] as u32 * k;
                            s[1] += c[1] as u32 * k;
                            s[2] += c[0] as u32 * k;
                        }
                        y = next;
                    }
                    for (j, c) in to.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let (x0, x1) = (xs[j], xs[j + 1]);
                        let mut sum = [0u64; 3];
                        let mut x = x0;
                        while x < x1 {
                            let next = (((x >> 8) + 1) << 8).min(x1);
                            for (s, v) in sum.iter_mut().zip(sums[x >> 8]) {
                                *s += v as u64 * (next - x) as u64;
                            }
                            x = next;
                        }
                        let all = high * (x1 - x0) as u64;
                        for (c, s) in c.iter_mut().zip(sum) {
                            *c = ((s + all / 2) / all) as u8;
                        }
                    }
                }
            });
        }
    });
    Small { w: nw, h: nh, px: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_goes_to_bytes_and_back() {
        let size = Size { w: 6, h: 4 };
        let px: Vec<u8> = (0..24u8).flat_map(|i| [i * 10, 200, 255 - i * 10, 255]).collect();
        let bytes = pack(&px, size, Kind::Png).unwrap();
        assert!(pack(&px, Size { w: 9, h: 9 }, Kind::Jpeg).is_none());
        assert_eq!(super::size(&bytes), Some(size));
        let p = Picture::read(&bytes, 6).unwrap();
        assert_eq!((p.size, p.pixels().unwrap()), (size, px));
        assert!(Picture::read(b"no picture", 10).is_none() && super::size(&[]).is_none());
    }

    #[test]
    fn a_smaller_picture_is_the_mean_of_its_pixels() {
        // Blue goes up to the right, red down.
        let px: Vec<u8> = (0..60 * 90).flat_map(|i| [(i % 60) as u8 * 4, 7, (i / 60) as u8 * 2, 0]).collect();
        let s = shrink(&px, 60, 90, 240, 30);
        assert_eq!((s.w, s.h), (20, 30));
        assert_eq!(s.px[..4], [2, 7, 4, 255]);
        let last = &s.px[s.px.len() - 4..];
        assert_eq!(last, [176, 7, 232, 255]);
        // Sizes that do not divide keep one colour as it is.
        let one = shrink(&[9, 8, 7, 0].repeat(101 * 77), 101, 77, 404, 50);
        assert!(one.px.as_chunks::<4>().0.iter().all(|c| c == &[7, 8, 9, 255]));
        // It never gets larger.
        assert_eq!(shrink(&[1; 16], 2, 2, 8, 960).h, 2);
    }
}
