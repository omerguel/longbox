//! Draws all the pictures of the app with Metal: the shelf, the table, the book and the strip.

use crate::objc::{Id, NIL, Obj, class, make_class, pool, send, text, words};
use crate::panels::{HIGH, Small};
use crate::picture::{Picture, shrink};
use crate::sel;
use crate::turn::{Fold, LEAVES};
use std::ffi::{CStr, c_void};
use std::sync::OnceLock;

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> Id;
}
#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: *const c_void;
    fn CGColorSpaceCreateWithName(name: *const c_void) -> *const c_void;
    fn CGColorSpaceRelease(space: *const c_void);
}
unsafe extern "C" {
    fn dispatch_data_create(bytes: *const c_void, len: usize, queue: Id, free: Id) -> Id;
}

#[repr(C)]
struct Clear {
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}
#[repr(C)]
struct Extent {
    w: usize,
    h: usize,
    d: usize,
}
#[repr(C)]
struct Region {
    at: Extent,
    size: Extent,
}
#[repr(C)]
struct Scissor {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct Wide {
    w: f64,
    h: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Frame4 {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// `MTLPixelFormatBGRA8Unorm_sRGB` and `Depth32Float`.
const BGRA: usize = 81;
const DEPTH: usize = 252;
const SAMPLES: usize = 4;
/// `MTLStorageModePrivate` and `MTLStorageModeMemoryless`.
const OWN_MEMORY: usize = 2;
const NO_MEMORY: usize = 3;
/// The lines of the net of a leaf across its roll, and the parts along each one.
const LINES: usize = 124;
const ALONG: usize = 64;
/// How far the eye is from the book, in heights of a page.
pub const EYE: f32 = 2.8;
/// The colour of empty paper.
pub const PAPER: u32 = 0xf4f2ee;
/// The largest page in the memory of the card. A screen does not show more.
const WIDE_MAX: f32 = 8192.0;
const HIGH_MAX: f32 = 4096.0;

const SHADERS: &str = include_str!("scene.metal");
static LIBRARY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/scene.metallib"));

/// A picture in the memory of the graphics card, with its smaller sizes.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    obj: Obj,
    pub w: u32,
    pub h: u32,
}

/// The graphics card and the line of its work. All threads can use them.
#[derive(Clone)]
pub struct Gpu {
    device: Obj,
    line: Obj,
    /// Whether the card can keep pictures in half of the memory.
    packs: bool,
}

/// A page of a comic, ready to show.
pub struct Printed {
    pub texture: Texture,
    /// The colour of its edge.
    pub paper: u32,
    /// The small picture for the panel finder.
    pub small: Option<Small>,
}

fn set<A>(obj: Id, sel: Id, to: A)
where
    (A,): crate::objc::Args<()>,
{
    // SAFETY: the callers send setters of Metal with their types.
    unsafe { send(obj, sel, (to,)) }
}

impl Gpu {
    pub fn new() -> Option<Gpu> {
        pool(|| unsafe {
            let device = Obj::own(MTLCreateSystemDefaultDevice())?;
            let line = Obj::own(send(device.id(), sel!("newCommandQueue"), ()))?;
            // `MTLGPUFamilyApple8`, from the M2 on.
            let packs: bool = send(device.id(), sel!("supportsFamily:"), (1008isize,));
            Some(Gpu { device, line, packs })
        })
    }

    fn describe(&self, format: usize, w: usize, h: usize, mips: bool) -> Id {
        unsafe { send(class(c"MTLTextureDescriptor"), sel!("texture2DDescriptorWithPixelFormat:width:height:mipmapped:"), (format, w, h, mips)) }
    }

    /// Room in the memory that the processor and the card share.
    fn buffer(&self, len: usize) -> Option<(Obj, *mut u8)> {
        unsafe {
            let b = Obj::own(send(self.device.id(), sel!("newBufferWithLength:options:"), (len, 0usize)))?;
            let at: *mut u8 = send(b.id(), sel!("contents"), ());
            (!at.is_null()).then_some((b, at))
        }
    }

    /// Copies pixels from a buffer into a texture and makes its smaller sizes.
    fn upload(&self, from: &Obj, w: usize, h: usize) -> Option<Texture> {
        unsafe {
            let how = self.describe(BGRA, w, h, true);
            // The card reads its own memory faster.
            set(how, sel!("setStorageMode:"), OWN_MEMORY);
            if self.packs {
                set(how, sel!("setCompressionType:"), 1isize);
            }
            let out = Obj::own(send(self.device.id(), sel!("newTextureWithDescriptor:"), (how,)))?;
            let work: Id = send(self.line.id(), sel!("commandBuffer"), ());
            let pen: Id = send(work, sel!("blitCommandEncoder"), ());
            let _: () = send(
                pen,
                sel!("copyFromBuffer:sourceOffset:sourceBytesPerRow:sourceBytesPerImage:sourceSize:toTexture:destinationSlice:destinationLevel:destinationOrigin:"),
                (from.id(), 0usize, w * 4, w * h * 4, Extent { w, h, d: 1 }, out.id(), 0usize, 0usize, Extent { w: 0, h: 0, d: 0 }),
            );
            let _: () = send(pen, sel!("generateMipmapsForTexture:"), (out.id(),));
            let _: () = send(pen, sel!("endEncoding"), ());
            let _: () = send(work, sel!("commit"), ());
            Some(Texture { obj: out, w: w as u32, h: h as u32 })
        }
    }

    /// Puts a small picture into the memory of the card: blue, green, red and one more byte for each
    /// pixel.
    pub fn keep(&self, px: &[u8], w: u32, h: u32) -> Option<Texture> {
        let (w, h) = (w as usize, h as usize);
        if w == 0 || h == 0 || px.len() < w * h * 4 {
            return None;
        }
        pool(|| {
            let (b, at) = self.buffer(w * h * 4)?;
            unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), at, w * h * 4) };
            self.upload(&b, w, h)
        })
    }

    /// Puts a page into the memory of the card. It can run in any thread. With `finds`, it also gives
    /// the small picture for the panel finder.
    pub fn print(&self, page: &Picture, finds: bool) -> Option<Printed> {
        let k = (WIDE_MAX / page.size.w as f32).min(HIGH_MAX / page.size.h as f32).min(1.0);
        let (w, h) = (((page.size.w as f32 * k) as usize).max(1), ((page.size.h as f32 * k) as usize).max(1));
        pool(|| {
            let (b, at) = self.buffer(w * h * 4)?;
            // SAFETY: the buffer has room for all rows, and the card does not read it yet.
            let px = unsafe {
                if !page.draw(at, w, h, w * 4) {
                    return None;
                }
                std::slice::from_raw_parts(at, w * h * 4)
            };
            let texture = self.upload(&b, w, h)?;
            let small = finds.then(|| shrink(px, w, h, w * 4, HIGH));
            Some(Printed { texture, paper: paper_of(px, w, h), small })
        })
    }
}

/// The colour of the corners of a picture.
pub fn paper_of(px: &[u8], w: usize, h: usize) -> u32 {
    let mut sum = [0u32; 3];
    for at in [0, w - 1, (h - 1) * w, h * w - 1] {
        for (s, v) in sum.iter_mut().zip(&px[at * 4..]) {
            *s += *v as u32;
        }
    }
    (sum[2] / 4) << 16 | (sum[1] / 4) << 8 | sum[0] / 4
}

// What there is to draw. All lengths are pixels.

/// One side of a page as it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// The picture, or none for empty paper.
    pub picture: Option<Texture>,
    /// Where the picture starts, and its scale.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// The part of the picture from its left to its right side.
    pub lo: f32,
    pub hi: f32,
    pub paper: u32,
    /// How much the picture shows.
    pub mix: f32,
    pub crease: f32,
    pub right: bool,
    /// How far the ribbon of a bookmark hangs down.
    pub ribbon: f32,
}

impl Default for Shown {
    fn default() -> Shown {
        Shown { picture: None, x: 0.0, y: 0.0, w: 1.0, h: 1.0, lo: 0.0, hi: 1.0, paper: PAPER, mix: 1.0, crease: 1.0, right: true, ribbon: 0.0 }
    }
}

/// A leaf that moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Roll {
    pub fold: Fold,
    /// Whether it started on the right side.
    pub right: bool,
    pub on_right: Shown,
    pub on_left: Shown,
}

/// All that a picture of the book has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stage {
    pub spine: f32,
    pub top: f32,
    pub page_w: f32,
    pub page_h: f32,
    /// The turn of the whole book about its middle, in radians.
    pub tilt: f32,
    pub axis: f32,
    pub radius: f32,
    /// How far the pages that lie still go to the left and to the right, in pages.
    pub to_left: f32,
    pub to_right: f32,
    /// The thickness of the pages on the left and on the right.
    pub thick_left: f32,
    pub thick_right: f32,
    /// The strength of the shadow, and the height above the ground.
    pub shadow: f32,
    pub height: f32,
    /// How far a page goes over the left side of the book, for each radius of its roll. There it goes
    /// around that side and below the book. 0 for a book that has pages on the left.
    pub brim: f32,
    /// The part that shows, as its left, top, right and bottom side, and how much the rest is hidden.
    pub open: [f32; 4],
    pub dim: f32,
    /// The strength of the shadow around that part.
    pub rim: f32,
    /// Whether the pages go from right to left. Then the picture is the mirror of the model.
    pub back: bool,
    /// How much of the light of the shelf is on the cover.
    pub gloss: f32,
    pub left: Option<Shown>,
    pub right: Option<Shown>,
    pub leaves: Vec<Roll>,
}

/// A cover on the shelf, or a small page of the strip.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub at: [f32; 4],
    /// How far its upper side leans out and how far it turns to a side, in radians, and how far it
    /// comes out.
    pub lean: f32,
    pub turn: f32,
    pub out: f32,
    pub opacity: f32,
    pub radius: f32,
    /// The strength of the fold at its left side, and the thickness of its pages.
    pub fold: f32,
    pub thick: f32,
    pub shadow: f32,
    /// The pointer on it, how much its gloss follows that, and the blue ring around it.
    pub pointer: [f32; 2],
    pub follow: f32,
    pub ring: f32,
    pub uv: [f32; 4],
    pub paper: u32,
    pub mix: f32,
    pub light: f32,
    /// Whether it is only a small page.
    pub flat: bool,
    /// Whether its fold is at the right side.
    pub back: bool,
    pub picture: Option<Texture>,
}

impl Default for Card {
    fn default() -> Card {
        Card {
            at: [0.0; 4],
            lean: 0.0,
            turn: 0.0,
            out: 0.0,
            opacity: 1.0,
            radius: 1.5,
            fold: 0.3,
            thick: 0.0,
            shadow: 1.0,
            pointer: [0.5; 2],
            follow: 0.0,
            ring: 0.0,
            uv: [0.0, 0.0, 1.0, 1.0],
            paper: 0xb9b2a6,
            mix: 1.0,
            light: 1.0,
            flat: false,
            back: false,
            picture: None,
        }
    }
}

/// The mark below a cover: a blue light, or a ribbon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub at: [f32; 4],
    pub ribbon: bool,
    pub on: f32,
    pub light: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelf {
    /// The height of a row, of the upper side of its board and of the front, and the top of row 0.
    pub row: f32,
    pub board: f32,
    pub front: f32,
    pub first: f32,
    /// How much something from outside is over it, and how much light it has.
    pub glow: f32,
    pub light: f32,
    pub cards: Vec<Card>,
    pub marks: Vec<Mark>,
}

/// A dark plate above all, with small pages on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub at: [f32; 4],
    pub radius: f32,
    pub opacity: f32,
    /// The middle of the arrow at its upper side, or a negative number.
    pub arrow: f32,
    /// How much the pages go on at its left and at its right side.
    pub more: [f32; 2],
    pub cards: Vec<Card>,
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    /// The pixels of a point, and the lower edge of the toolbar.
    pub scale: f32,
    pub top: f32,
    pub shelf: Option<Shelf>,
    /// How much the table hides the shelf.
    pub table: f32,
    pub book: Option<Stage>,
    /// The pages beside the present ones.
    pub beside: Vec<Stage>,
    pub plates: Vec<Plate>,
}

fn rgb(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (c >> s & 0xff) as f32 / 255.0)
}

impl Shown {
    fn push(&self, to: &mut Vec<f32>) {
        to.extend([self.x, self.y, self.w, self.h]);
        to.extend(rgb(self.paper));
        to.push(if self.picture.is_some() { self.mix } else { 0.0 });
        to.extend([if self.right { 1.0 } else { -1.0 }, self.crease, self.lo, self.hi]);
        to.extend([self.ribbon, 0.0, 0.0, 0.0]);
    }
}

impl Stage {
    /// The numbers of the scene as the program of the card reads them.
    fn numbers(&self, f: &Frame) -> Vec<f32> {
        let (sin, cos) = self.tilt.sin_cos();
        let n = self.leaves.len().min(LEAVES);
        let mut out = vec![
            f.w as f32, f.h as f32, self.page_h * EYE, n as f32,
            self.spine, self.top, self.page_w, self.page_h,
            cos, sin, self.axis, self.radius,
            self.to_left, self.to_right, self.thick_left, self.thick_right,
            self.shadow, self.height, f.scale, self.brim,
            self.open[0], self.open[1], self.open[2], self.open[3],
            self.dim, self.rim, if self.back { 1.0 } else { 0.0 }, self.gloss,
        ];
        for i in 0..LEAVES {
            match self.leaves.get(i) {
                Some(l) => out.extend([l.fold.x, l.fold.y, l.fold.c, l.fold.r, if l.right { 1.0 } else { -1.0 }, i as f32, 0.0, 0.0]),
                None => out.extend([0.0; 8]),
            }
        }
        out
    }
}

impl Card {
    fn numbers(&self, scale: f32) -> Vec<f32> {
        let mut out = self.at.to_vec();
        out.extend([self.lean, self.turn, self.out, self.opacity]);
        out.extend([self.radius, self.fold, self.thick, self.shadow]);
        out.extend([self.pointer[0], self.pointer[1], self.follow, self.ring]);
        out.extend(self.uv);
        out.extend(rgb(self.paper));
        out.push(if self.picture.is_some() { self.mix } else { 0.0 });
        out.extend([scale, self.light, if self.flat { 1.0 } else { 0.0 }, if self.back { 1.0 } else { 0.0 }]);
        out
    }
}

/// Where the lines of the net of a leaf are, along the direction of its roll. The roll has many of
/// them, and each corner of the page has one, so its edges are smooth at each angle.
fn lines(f: Fold, w: f32, h: f32) -> Vec<f32> {
    let (a, b) = (w * f.x, h * f.y);
    let least = b.min(0.0);
    let most = a + b.max(0.0);
    let mut out = vec![0.0, a, b, a + b];
    let turn = std::f32::consts::PI * f.r;
    let end = f.c + turn;
    out.extend((0..33).map(|k| f.c + turn * k as f32 / 32.0));
    out.extend((1..8).map(|k| least + (f.c - least) * k as f32 / 8.0));
    out.extend((1..81).map(|k| end + (most - end) * k as f32 / 80.0));
    out.iter_mut().for_each(|x| *x = x.clamp(least, most));
    out.sort_by(f32::total_cmp);
    out
}

/// The kinds of drawing, and the memory for them.
pub struct Press {
    pub gpu: Gpu,
    shelf: Obj,
    shade: Obj,
    card: Obj,
    mark: Obj,
    table: Obj,
    veil: Obj,
    plate: Obj,
    ground: Obj,
    page: Obj,
    leaf: Obj,
    /// The depth of the leaves alone.
    mask: Obj,
    any_depth: Obj,
    depth: Obj,
    /// The nearest point wins, but the drawing leaves no depth.
    behind: Obj,
    /// The triangles of the net of a leaf.
    net: Obj,
    wood: Texture,
    linen: Texture,
    /// The textures with more samples to draw into, for one size of the window.
    targets: Option<(u32, u32, Obj, Obj)>,
}

// SAFETY: Metal's objects can go from thread to thread, and this is used by one at a time.
unsafe impl Send for Press {}

impl Press {
    /// Makes the programs and the materials. This takes some time, so do it in a thread. None when the
    /// card refuses.
    pub fn new(gpu: Gpu) -> Option<Press> {
        let made = pool(|| unsafe {
            let mut fault = NIL;
            let device = gpu.device.id();
            let all = if LIBRARY.is_empty() {
                Obj::own(send(device, sel!("newLibraryWithSource:options:error:"), (text(SHADERS), NIL, &raw mut fault)))
            } else {
                let data = Obj::own(dispatch_data_create(LIBRARY.as_ptr().cast(), LIBRARY.len(), NIL, NIL)).ok_or("no memory")?;
                Obj::own(send(device, sel!("newLibraryWithData:error:"), (data.id(), &raw mut fault)))
            };
            let Some(all) = all else { return Err(words(send(fault, sel!("localizedDescription"), ()))) };
            let kinds = [
                ("plane_v", "shelf_f", true),
                ("shade_v", "shade_f", true),
                ("card_v", "card_f", true),
                ("mark_v", "mark_f", true),
                ("plane_v", "table_f", true),
                ("plane_v", "veil_f", true),
                ("plate_v", "plate_f", true),
                ("ground_v", "ground_f", true),
                ("page_v", "page_f", true),
                ("leaf_v", "leaf_f", true),
                ("mask_v", "mask_f", false),
            ];
            // Each program is work for one thread.
            let (all, gpu_ref) = (&all, &gpu);
            let programs: Vec<Result<Obj, String>> = std::thread::scope(|s| {
                let work: Vec<_> = kinds.iter().map(|&(v, f, shows)| s.spawn(move || pool(|| gpu_ref.program(all, v, f, shows, SAMPLES)))).collect();
                work.into_iter().map(|w| w.join().unwrap()).collect()
            });
            let mut programs = programs.into_iter().collect::<Result<Vec<_>, _>>()?.into_iter();
            let mut next = || programs.next().unwrap();
            let mut make = || {
                Some(Press {
                    shelf: next(),
                    shade: next(),
                    card: next(),
                    mark: next(),
                    table: next(),
                    veil: next(),
                    plate: next(),
                    ground: next(),
                    page: next(),
                    leaf: next(),
                    mask: next(),
                    any_depth: gpu.depth(false, false)?,
                    depth: gpu.depth(true, true)?,
                    behind: gpu.depth(true, false)?,
                    net: gpu.net()?,
                    wood: gpu.bake(all, "wood_f", 2048, 1024)?,
                    linen: gpu.bake(all, "linen_f", 1024, 1024)?,
                    targets: None,
                    gpu: gpu.clone(),
                })
            };
            make().ok_or_else(|| String::from("no memory"))
        });
        made.inspect_err(|why| eprintln!("the graphics card cannot draw: {why}")).ok()
    }

    /// Frees the memory for the drawing. The next one takes it again.
    pub fn rest(&mut self) {
        self.targets = None;
    }
}

impl Gpu {
    /// With `shows` it draws colours, and else only the depth.
    fn program(&self, all: &Obj, v: &str, f: &str, shows: bool, samples: usize) -> Result<Obj, String> {
        unsafe {
            let find = |name: &str| Obj::own(send(all.id(), sel!("newFunctionWithName:"), (text(name),))).ok_or(format!("{name} is not there"));
            let (vertex, fragment) = (find(v)?, find(f)?);
            let how = Obj::own(send(class(c"MTLRenderPipelineDescriptor"), sel!("new"), ())).ok_or("no memory")?;
            set(how.id(), sel!("setVertexFunction:"), vertex.id());
            set(how.id(), sel!("setFragmentFunction:"), fragment.id());
            set(how.id(), sel!("setRasterSampleCount:"), samples);
            if samples > 1 {
                set(how.id(), sel!("setDepthAttachmentPixelFormat:"), DEPTH);
            }
            let colours: Id = send(how.id(), sel!("colorAttachments"), ());
            let colour: Id = send(colours, sel!("objectAtIndexedSubscript:"), (0usize,));
            set(colour, sel!("setPixelFormat:"), BGRA);
            if !shows {
                set(colour, sel!("setWriteMask:"), 0usize);
            }
            set(colour, sel!("setBlendingEnabled:"), samples > 1);
            // The colours have their opacity in them already.
            set(colour, sel!("setSourceRGBBlendFactor:"), 1usize);
            set(colour, sel!("setSourceAlphaBlendFactor:"), 1usize);
            set(colour, sel!("setDestinationRGBBlendFactor:"), 5usize);
            set(colour, sel!("setDestinationAlphaBlendFactor:"), 5usize);
            let mut fault = NIL;
            let made = Obj::own(send(self.device.id(), sel!("newRenderPipelineStateWithDescriptor:error:"), (how.id(), &raw mut fault)));
            made.ok_or_else(|| format!("{f}: {}", words(send(fault, sel!("localizedDescription"), ()))))
        }
    }

    /// How a drawing uses the depth: not at all, or the nearest point wins. With `keeps` it leaves its
    /// own.
    fn depth(&self, near: bool, keeps: bool) -> Option<Obj> {
        unsafe {
            let how = Obj::own(send(class(c"MTLDepthStencilDescriptor"), sel!("new"), ()))?;
            set(how.id(), sel!("setDepthCompareFunction:"), if near { 3usize } else { 7 });
            set(how.id(), sel!("setDepthWriteEnabled:"), keeps);
            Obj::own(send(self.device.id(), sel!("newDepthStencilStateWithDescriptor:"), (how.id(),)))
        }
    }

    /// The triangles between the lines of the net, as the numbers of its points. The part that still
    /// lies comes first, so it shows below the round corners of the part that is folded back.
    fn net(&self) -> Option<Obj> {
        let mut out: Vec<u32> = Vec::with_capacity((LINES - 1) * ALONG * 6);
        for x in 0..LINES - 1 {
            for y in 0..ALONG {
                let a = (y * LINES + x) as u32;
                let b = a + LINES as u32;
                out.extend([a, a + 1, b + 1, a, b + 1, b]);
            }
        }
        unsafe { Obj::own(send(self.device.id(), sel!("newBufferWithBytes:length:options:"), (out.as_ptr(), out.len() * 4, 0usize))) }
    }

    /// Draws a material one time into a texture.
    fn bake(&self, all: &Obj, what: &str, w: usize, h: usize) -> Option<Texture> {
        let program = self.program(all, "bake_v", what, true, 1).inspect_err(|e| eprintln!("{e}")).ok()?;
        unsafe {
            let how = self.describe(BGRA, w, h, true);
            set(how, sel!("setStorageMode:"), OWN_MEMORY);
            // It is read, and drawn into.
            set(how, sel!("setUsage:"), 1usize | 4);
            let out = Obj::own(send(self.device.id(), sel!("newTextureWithDescriptor:"), (how,)))?;
            let pass: Id = send(class(c"MTLRenderPassDescriptor"), sel!("renderPassDescriptor"), ());
            let colours: Id = send(pass, sel!("colorAttachments"), ());
            let colour: Id = send(colours, sel!("objectAtIndexedSubscript:"), (0usize,));
            set(colour, sel!("setTexture:"), out.id());
            set(colour, sel!("setLoadAction:"), 0usize);
            set(colour, sel!("setStoreAction:"), 1usize);
            let work: Id = send(self.line.id(), sel!("commandBuffer"), ());
            let pen: Id = send(work, sel!("renderCommandEncoderWithDescriptor:"), (pass,));
            set(pen, sel!("setRenderPipelineState:"), program.id());
            let _: () = send(pen, sel!("drawPrimitives:vertexStart:vertexCount:"), (4usize, 0usize, 4usize));
            let _: () = send(pen, sel!("endEncoding"), ());
            let blit: Id = send(work, sel!("blitCommandEncoder"), ());
            let _: () = send(blit, sel!("generateMipmapsForTexture:"), (out.id(),));
            let _: () = send(blit, sel!("endEncoding"), ());
            let _: () = send(work, sel!("commit"), ());
            Some(Texture { obj: out, w: w as u32, h: h as u32 })
        }
    }

    /// A texture with more samples to draw into. Nobody reads it later.
    fn target(&self, format: usize, w: u32, h: u32) -> Option<Obj> {
        unsafe {
            let how = self.describe(format, w as usize, h as usize, false);
            set(how, sel!("setUsage:"), 4usize);
            set(how, sel!("setStorageMode:"), NO_MEMORY);
            set(how, sel!("setTextureType:"), 4usize);
            set(how, sel!("setSampleCount:"), SAMPLES);
            Obj::own(send(self.device.id(), sel!("newTextureWithDescriptor:"), (how,)))
        }
    }
}

/// The orders for one picture.
struct Pen(Id);

impl Pen {
    fn program(&self, p: &Obj) {
        set(self.0, sel!("setRenderPipelineState:"), p.id());
    }
    fn depth(&self, d: &Obj) {
        set(self.0, sel!("setDepthStencilState:"), d.id());
    }
    /// Gives numbers to the program of the points and to the one of the pixels.
    fn numbers(&self, d: &[f32], at: usize) {
        self.points(d, at);
        unsafe { send::<(), _>(self.0, sel!("setFragmentBytes:length:atIndex:"), (d.as_ptr(), size_of_val(d), at)) }
    }
    fn points(&self, d: &[f32], at: usize) {
        unsafe { send::<(), _>(self.0, sel!("setVertexBytes:length:atIndex:"), (d.as_ptr(), size_of_val(d), at)) }
    }
    fn picture(&self, t: Option<&Texture>, at: usize) {
        unsafe { send::<(), _>(self.0, sel!("setFragmentTexture:atIndex:"), (t.map_or(NIL, |t| t.obj.id()), at)) }
    }
    /// A plane of four points.
    fn plane(&self) {
        unsafe { send::<(), _>(self.0, sel!("drawPrimitives:vertexStart:vertexCount:"), (4usize, 0usize, 4usize)) }
    }
    fn within(&self, f: &Frame, top: f32) {
        let y = (top.max(0.0) as usize).min(f.h as usize - 1);
        set(self.0, sel!("setScissorRect:"), Scissor { x: 0, y, w: f.w as usize, h: f.h as usize - y });
    }
}

impl Press {
    fn pages(&self, pen: &Pen, s: &Stage) {
        for l in [&s.left, &s.right].into_iter().flatten() {
            let mut d = Vec::with_capacity(16);
            l.push(&mut d);
            pen.numbers(&d, 1);
            pen.picture(l.picture.as_ref(), 0);
            pen.plane();
        }
    }

    /// Draws the leaf `i`: its depth, or all of it.
    fn leaf(&self, pen: &Pen, s: &Stage, i: usize, whole: bool) {
        let l = &s.leaves[i];
        if whole {
            let mut d = Vec::with_capacity(32);
            l.on_right.push(&mut d);
            l.on_left.push(&mut d);
            pen.numbers(&d, 1);
            pen.picture(l.on_right.picture.as_ref(), 0);
            pen.picture(l.on_left.picture.as_ref(), 1);
        }
        let at = [i as u32];
        let lines = lines(l.fold, s.page_w, s.page_h);
        debug_assert_eq!(lines.len(), LINES);
        unsafe {
            for sel in [sel!("setVertexBytes:length:atIndex:"), sel!("setFragmentBytes:length:atIndex:")] {
                let _: () = send(pen.0, sel, (at.as_ptr(), 4usize, 2usize));
            }
            pen.points(&lines, 3);
            // 3 is a triangle, and 1 is a number with 32 bits.
            let sel = sel!("drawIndexedPrimitives:indexCount:indexType:indexBuffer:indexBufferOffset:");
            let _: () = send(pen.0, sel, (3usize, (LINES - 1) * ALONG * 6, 1usize, self.net.id(), 0usize));
        }
    }

    fn cards(&self, pen: &Pen, f: &Frame, cards: &[Card], view: &[f32; 4]) {
        for c in cards {
            let d = c.numbers(f.scale);
            pen.points(view, 0);
            pen.numbers(&d, 1);
            if c.shadow > 0.0 || c.ring > 0.0 {
                pen.program(&self.shade);
                pen.plane();
            }
            if c.opacity > 0.0 {
                pen.program(&self.card);
                pen.picture(c.picture.as_ref(), 0);
                pen.plane();
            }
        }
    }

    fn marks(&self, pen: &Pen, f: &Frame, marks: &[Mark], view: &[f32; 4]) {
        pen.points(view, 0);
        pen.program(&self.mark);
        for m in marks {
            let mut d = m.at.to_vec();
            d.extend([if m.ribbon { 1.0 } else { 0.0 }, m.on, f.scale, m.light]);
            pen.numbers(&d, 1);
            pen.plane();
        }
    }

    fn encode(&self, pen: &Pen, f: &Frame) {
        let view = [f.w as f32, f.h as f32, f.scale, f.top];
        let empty = Stage::default();
        let s = f.book.as_ref().unwrap_or(&empty);
        let scene = s.numbers(f);
        let n = s.leaves.len().min(LEAVES);
        // The depth of the leaves comes first, so the card does no work for what they hide. Leaves
        // that let the ground come through hide nothing.
        let hides = n > 0 && s.dim <= 0.0;
        if hides {
            pen.numbers(&scene, 0);
            pen.depth(&self.depth);
            pen.program(&self.mask);
            (0..n).for_each(|i| self.leaf(pen, s, i, false));
        }
        pen.depth(if hides { &self.behind } else { &self.any_depth });
        pen.within(f, f.top);
        if let Some(b) = f.shelf.as_ref().filter(|_| f.table < 1.0) {
            let mut d = view.to_vec();
            d.extend([b.row, b.board, b.front, b.first, b.glow, b.light, 0.0, 0.0]);
            pen.numbers(&d, 0);
            pen.program(&self.shelf);
            pen.picture(Some(&self.wood), 0);
            pen.plane();
            self.marks(pen, f, &b.marks, &view);
            self.cards(pen, f, &b.cards, &view);
        }
        let mut table = view.to_vec();
        table.extend([f.table, 0.0, 0.0, 0.0]);
        if f.table > 0.0 {
            pen.numbers(&table, 0);
            pen.program(&self.table);
            pen.picture(Some(&self.linen), 0);
            pen.plane();
        }
        if f.book.is_some() {
            // The ground of all books is below all pages.
            let all: Vec<(&Stage, Vec<f32>)> = f.beside.iter().map(|b| (b, b.numbers(f))).chain([(s, scene.clone())]).collect();
            pen.program(&self.ground);
            for (_, d) in &all {
                pen.numbers(d, 0);
                pen.plane();
            }
            pen.program(&self.page);
            for (b, d) in &all {
                pen.numbers(d, 0);
                self.pages(pen, b);
            }
        }
        if f.top > 0.0 {
            pen.numbers(&table, 0);
            pen.program(&self.veil);
            pen.plane();
        }
        // A page that turns is above the toolbar, but not when the book already goes below that.
        if s.top >= f.top {
            pen.within(f, 0.0);
        }
        if n > 0 {
            pen.numbers(&scene, 0);
            pen.depth(&self.depth);
            pen.program(&self.leaf);
            (0..n).for_each(|i| self.leaf(pen, s, i, true));
        }
        pen.within(f, 0.0);
        pen.depth(&self.any_depth);
        for p in &f.plates {
            if p.opacity <= 0.0 {
                continue;
            }
            let mut d = p.at.to_vec();
            d.extend([p.radius, p.opacity, f.scale, p.arrow, p.more[0], p.more[1], 0.0, 0.0]);
            pen.points(&view, 0);
            pen.numbers(&d, 1);
            pen.program(&self.plate);
            pen.plane();
            // The pages do not go over the sides of their plate.
            let x = p.at[0].clamp(0.0, f.w as f32);
            let end = (p.at[0] + p.at[2]).clamp(x, f.w as f32);
            if end - x >= 1.0 {
                set(pen.0, sel!("setScissorRect:"), Scissor { x: x as usize, y: 0, w: (end - x) as usize, h: f.h as usize });
                self.cards(pen, f, &p.cards, &view);
                self.marks(pen, f, &p.marks, &view);
                pen.within(f, 0.0);
                if p.more != [0.0; 2] {
                    d[10] = 1.0;
                    pen.numbers(&d, 1);
                    pen.program(&self.plate);
                    pen.plane();
                }
            }
        }
    }

    /// Draws into the texture `to`. The orders are ready to go.
    fn work(&mut self, f: &Frame, to: Id) -> Option<Id> {
        if self.targets.as_ref().is_none_or(|t| (t.0, t.1) != (f.w, f.h)) {
            self.targets = None;
            self.targets = Some((f.w, f.h, self.gpu.target(BGRA, f.w, f.h)?, self.gpu.target(DEPTH, f.w, f.h)?));
        }
        let (_, _, colour, deep) = self.targets.as_ref()?;
        unsafe {
            let pass: Id = send(class(c"MTLRenderPassDescriptor"), sel!("renderPassDescriptor"), ());
            let colours: Id = send(pass, sel!("colorAttachments"), ());
            let c: Id = send(colours, sel!("objectAtIndexedSubscript:"), (0usize,));
            set(c, sel!("setTexture:"), colour.id());
            set(c, sel!("setResolveTexture:"), to);
            set(c, sel!("setLoadAction:"), 2usize);
            set(c, sel!("setStoreAction:"), 2usize);
            set(c, sel!("setClearColor:"), Clear { r: 0.0, g: 0.0, b: 0.0, a: 0.0 });
            let d: Id = send(pass, sel!("depthAttachment"), ());
            set(d, sel!("setTexture:"), deep.id());
            set(d, sel!("setLoadAction:"), 2usize);
            set(d, sel!("setStoreAction:"), 0usize);
            let work: Id = send(self.gpu.line.id(), sel!("commandBuffer"), ());
            let pen: Id = send(work, sel!("renderCommandEncoderWithDescriptor:"), (pass,));
            self.encode(&Pen(pen), f);
            let _: () = send(pen, sel!("endEncoding"), ());
            Some(work)
        }
    }

    /// Draws into the layer of `sheet`. With `along`, the picture comes in the same moment as the other
    /// changes of the window. False when there is no picture to draw into.
    pub fn draw(&mut self, f: &Frame, sheet: &Sheet, along: bool) -> bool {
        if f.w == 0 || f.h == 0 || f.w > 16384 || f.h > 16384 {
            return false;
        }
        pool(|| unsafe {
            let layer = sheet.layer();
            let size = Wide { w: f.w as f64, h: f.h as f64 };
            if send::<Wide, _>(layer, sel!("drawableSize"), ()) != size {
                set(layer, sel!("setDrawableSize:"), size);
            }
            if send::<f64, _>(layer, sel!("contentsScale"), ()) != f.scale as f64 {
                set(layer, sel!("setContentsScale:"), f.scale as f64);
            }
            set(layer, sel!("setPresentsWithTransaction:"), along);
            let shows: Id = send(layer, sel!("nextDrawable"), ());
            if shows.is_null() {
                return false;
            }
            let Some(work) = self.work(f, send(shows, sel!("texture"), ())) else { return false };
            if along {
                let _: () = send(work, sel!("commit"), ());
                let _: () = send(work, sel!("waitUntilScheduled"), ());
                let _: () = send(shows, sel!("present"), ());
            } else {
                let _: () = send(work, sel!("presentDrawable:"), (shows,));
                let _: () = send(work, sel!("commit"), ());
            }
            true
        })
    }

    /// The time of the card for a frame, in milliseconds: the median of `n` in a row.
    pub fn cost(&mut self, f: &Frame, n: usize) -> f64 {
        pool(|| unsafe {
            let how = self.gpu.describe(BGRA, f.w as usize, f.h as usize, false);
            set(how, sel!("setUsage:"), 1usize | 4);
            set(how, sel!("setStorageMode:"), 2usize);
            let to = Obj::own(send(self.gpu.device.id(), sel!("newTextureWithDescriptor:"), (how,))).unwrap();
            let all: Vec<Id> = (0..n).map(|_| { let w = self.work(f, to.id()).unwrap(); let _: () = send(w, sel!("commit"), ()); w }).collect();
            let _: () = send(all[n - 1], sel!("waitUntilCompleted"), ());
            (send::<f64, _>(all[n - 1], sel!("GPUEndTime"), ()) - send::<f64, _>(all[n / 4], sel!("GPUEndTime"), ())) * 1e3 / (n - 1 - n / 4) as f64
        })
    }

    /// Draws without a window: blue, green, red and the opacity of each pixel. Also the time that the
    /// card needed, in milliseconds.
    pub fn shot(&mut self, f: &Frame) -> Option<(Vec<u8>, f64)> {
        pool(|| unsafe {
            let (w, h) = (f.w as usize, f.h as usize);
            let how = self.gpu.describe(BGRA, w, h, false);
            set(how, sel!("setUsage:"), 1usize | 4);
            set(how, sel!("setStorageMode:"), 0usize);
            let to = Obj::own(send(self.gpu.device.id(), sel!("newTextureWithDescriptor:"), (how,)))?;
            let work = self.work(f, to.id())?;
            let _: () = send(work, sel!("commit"), ());
            let _: () = send(work, sel!("waitUntilCompleted"), ());
            let (from, end): (f64, f64) = (send(work, sel!("GPUStartTime"), ()), send(work, sel!("GPUEndTime"), ()));
            let mut out = vec![0u8; w * h * 4];
            let all = Region { at: Extent { w: 0, h: 0, d: 0 }, size: Extent { w, h, d: 1 } };
            let _: () = send(to.id(), sel!("getBytes:bytesPerRow:fromRegion:mipmapLevel:"), (out.as_mut_ptr(), w * 4, all, 0usize));
            Some((out, (end - from) * 1e3))
        })
    }
}

/// The view in the window that shows the pictures. It lets all input go through.
pub struct Sheet(Obj);

impl Sheet {
    /// Call it in the main thread.
    pub fn new(gpu: &Gpu) -> Option<Sheet> {
        static KIND: OnceLock<usize> = OnceLock::new();
        extern "C" fn yes(_: Id, _: Id) -> bool {
            true
        }
        extern "C" fn no(_: Id, _: Id) -> bool {
            false
        }
        extern "C" fn no_hit(_: Id, _: Id, _: Wide) -> Id {
            NIL
        }
        extern "C" fn make_layer(_: Id, _: Id) -> Id {
            unsafe { send(class(c"CAMetalLayer"), sel!("layer"), ()) }
        }
        let bools = c"B@:";
        let kind = *KIND.get_or_init(|| unsafe {
            let methods: [(&CStr, *const c_void, &CStr); 6] = [
                (c"isFlipped", yes as *const c_void, bools),
                (c"wantsUpdateLayer", yes as *const c_void, bools),
                (c"isAccessibilityElement", no as *const c_void, bools),
                (c"acceptsFirstResponder", no as *const c_void, bools),
                (c"hitTest:", no_hit as *const c_void, c"@@:{CGPoint=dd}"),
                (c"makeBackingLayer", make_layer as *const c_void, c"@@:"),
            ];
            make_class(c"LongboxSheet", c"NSView", &methods) as usize
        }) as Id;
        pool(|| unsafe {
            let view: Id = send(kind, sel!("alloc"), ());
            let view = Obj::own(send(view, sel!("initWithFrame:"), (Frame4 { x: 0.0, y: 0.0, w: 100.0, h: 100.0 },)))?;
            set(view.id(), sel!("setWantsLayer:"), true);
            // AppKit never draws into it, and it keeps its picture at the upper left while the size
            // changes.
            set(view.id(), sel!("setLayerContentsRedrawPolicy:"), 0isize);
            set(view.id(), sel!("setLayerContentsPlacement:"), 11isize);
            let layer: Id = send(view.id(), sel!("layer"), ());
            set(layer, sel!("setDevice:"), gpu.device.id());
            set(layer, sel!("setPixelFormat:"), BGRA);
            set(layer, sel!("setOpaque:"), false);
            let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            set(layer, sel!("setColorspace:"), space);
            CGColorSpaceRelease(space);
            Some(Sheet(view))
        })
    }

    pub fn view(&self) -> Id {
        self.0.id()
    }

    fn layer(&self) -> Id {
        unsafe { send(self.0.id(), sel!("layer"), ()) }
    }
}
