//! Decodes pictures with ImageIO straight into pixels the size they're shown.

use coffee::Pixels;
use std::ffi::c_void;
use std::ptr::null;

type Ref = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[repr(C)]
struct Callbacks([u8; 0]);

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: Ref;
    static kCGImageSourceCreateThumbnailWithTransform: Ref;
    static kCGImageSourceThumbnailMaxPixelSize: Ref;
    static kCGImagePropertyPixelWidth: Ref;
    static kCGImagePropertyPixelHeight: Ref;
    fn CGImageSourceCreateWithData(data: Ref, options: Ref) -> Ref;
    fn CGImageSourceCopyPropertiesAtIndex(src: Ref, i: usize, options: Ref) -> Ref;
    fn CGImageSourceCreateThumbnailAtIndex(src: Ref, i: usize, options: Ref) -> Ref;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: Ref;
    static kCFTypeDictionaryKeyCallBacks: Callbacks;
    static kCFTypeDictionaryValueCallBacks: Callbacks;
    fn CFRelease(r: Ref);
    fn CFDataCreate(alloc: Ref, bytes: *const u8, len: isize) -> Ref;
    fn CFNumberCreate(alloc: Ref, kind: isize, value: *const c_void) -> Ref;
    fn CFNumberGetValue(n: Ref, kind: isize, out: *mut c_void) -> bool;
    fn CFDictionaryGetValue(d: Ref, key: Ref) -> Ref;
    fn CFDictionaryCreate(alloc: Ref, keys: *const Ref, values: *const Ref, n: isize, k: *const Callbacks, v: *const Callbacks) -> Ref;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGImageGetWidth(i: Ref) -> usize;
    fn CGImageGetHeight(i: Ref) -> usize;
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, stride: usize, space: Ref, info: u32) -> Ref;
    fn CGContextDrawImage(c: Ref, r: CGRect, image: Ref);
}

/// A Core Foundation object this owns.
struct Owned(Ref);

impl Owned {
    fn new(r: Ref) -> Option<Owned> {
        (!r.is_null()).then_some(Owned(r))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

const SINT64: isize = 4;
const BGRA_PREMULTIPLIED: u32 = 2 | (2 << 12);

fn source(bytes: &[u8]) -> Option<Owned> {
    unsafe {
        let data = Owned::new(CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize))?;
        Owned::new(CGImageSourceCreateWithData(data.0, null()))
    }
}

/// A picture's size, which its first few kilobytes are enough for.
pub fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let src = source(bytes)?;
    unsafe {
        let props = Owned::new(CGImageSourceCopyPropertiesAtIndex(src.0, 0, null()))?;
        let get = |key: Ref| {
            let n = CFDictionaryGetValue(props.0, key);
            let mut v = 0i64;
            (!n.is_null() && CFNumberGetValue(n, SINT64, (&raw mut v).cast()) && v > 0).then_some(v as u32)
        };
        Some((get(kCGImagePropertyPixelWidth)?, get(kCGImagePropertyPixelHeight)?))
    }
}

/// The picture at most `longest` pixels on its longer side.
pub fn pixels(bytes: &[u8], longest: u32) -> Option<Pixels> {
    let src = source(bytes)?;
    unsafe {
        let longest = longest as i64;
        let max = Owned::new(CFNumberCreate(null(), SINT64, (&raw const longest).cast()))?;
        let keys = [
            kCGImageSourceCreateThumbnailFromImageAlways,
            kCGImageSourceCreateThumbnailWithTransform,
            kCGImageSourceThumbnailMaxPixelSize,
        ];
        let values = [kCFBooleanTrue, kCFBooleanTrue, max.0];
        let options = Owned::new(CFDictionaryCreate(
            null(),
            keys.as_ptr(),
            values.as_ptr(),
            3,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        ))?;
        let image = Owned::new(CGImageSourceCreateThumbnailAtIndex(src.0, 0, options.0))?;
        let (w, h) = (CGImageGetWidth(image.0), CGImageGetHeight(image.0));
        let space = Owned::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
        let mut out = vec![0u8; w * h * 4];
        {
            let cx = Owned::new(CGBitmapContextCreate(out.as_mut_ptr().cast(), w, h, 8, w * 4, space.0, BGRA_PREMULTIPLIED))?;
            CGContextDrawImage(cx.0, CGRect { x: 0.0, y: 0.0, w: w as f64, h: h as f64 }, image.0);
        }
        Some(Pixels::new(w as u32, h as u32, 2.0, out))
    }
}
