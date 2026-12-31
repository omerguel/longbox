//! The view in the window that shows the pictures of the card.
//!
//! A Metal layer has three pictures, and the display can hold all of them. Then the app must wait for a
//! whole refresh. This view never waits: it draws into surfaces in turn, each one in a layer of its own,
//! and the new one shows with the other changes of the window.

use crate::objc::{Id, NIL, Obj, class, make_class, pool, send};
use crate::press::{BGRA, Gpu, set};
use crate::sel;
use std::ffi::{CStr, c_void};
use std::sync::OnceLock;

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: *const c_void;
    fn CGColorSpaceCreateWithName(name: *const c_void) -> *const c_void;
    fn CGColorSpaceCopyPropertyList(space: *const c_void) -> *const c_void;
}
#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    static kIOSurfaceWidth: Id;
    static kIOSurfaceHeight: Id;
    static kIOSurfaceBytesPerElement: Id;
    static kIOSurfacePixelFormat: Id;
    static kIOSurfaceColorSpace: *const c_void;
    fn IOSurfaceCreate(how: Id) -> Id;
    fn IOSurfaceSetValue(surface: Id, key: *const c_void, value: Id);
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// How many slates there are. The window server reads the last two while the card draws the next one.
const SLATES: usize = 3;
/// The step of their size in pixels. While the size of the window changes, most pictures fit in the
/// slates that are there.
const STEP: usize = 128;

/// One picture in the memory that the card and the window server share.
struct Slate {
    texture: Obj,
    layer: Obj,
}

impl Drop for Slate {
    fn drop(&mut self) {
        unsafe { send::<(), _>(self.layer.id(), sel!("removeFromSuperlayer"), ()) }
    }
}

/// The view. It lets all input go through. Only the main thread can use it.
pub struct Sheet {
    view: Obj,
    slates: Vec<Slate>,
    /// The size of the slates.
    size: (usize, usize),
    shown: Option<usize>,
    /// The picture with an old size. It shows until the next one comes.
    old: Option<Slate>,
    /// The values of the colours of a slate.
    colours: Obj,
}

/// Changes layers without the movement that they make on their own.
fn change(f: impl FnOnce()) {
    unsafe {
        let all = class(c"CATransaction");
        let _: () = send(all, sel!("begin"), ());
        set(all, sel!("setDisableActions:"), true);
        f();
        let _: () = send(all, sel!("commit"), ());
    }
}

impl Sheet {
    pub fn new() -> Option<Sheet> {
        static KIND: OnceLock<usize> = OnceLock::new();
        extern "C" fn yes(_: Id, _: Id) -> bool {
            true
        }
        extern "C" fn no(_: Id, _: Id) -> bool {
            false
        }
        extern "C" fn no_hit(_: Id, _: Id, _: f64, _: f64) -> Id {
            NIL
        }
        let bools = c"B@:";
        let kind = *KIND.get_or_init(|| unsafe {
            let methods: [(&CStr, *const c_void, &CStr); 5] = [
                (c"isFlipped", yes as *const c_void, bools),
                (c"wantsUpdateLayer", yes as *const c_void, bools),
                (c"isAccessibilityElement", no as *const c_void, bools),
                (c"acceptsFirstResponder", no as *const c_void, bools),
                (c"hitTest:", no_hit as *const c_void, c"@@:{CGPoint=dd}"),
            ];
            make_class(c"LongboxSheet", c"NSView", &methods) as usize
        }) as Id;
        pool(|| unsafe {
            let view: Id = send(kind, sel!("alloc"), ());
            let view = Obj::own(send(view, sel!("initWithFrame:"), (Area { x: 0.0, y: 0.0, w: 100.0, h: 100.0 },)))?;
            set(view.id(), sel!("setWantsLayer:"), true);
            // AppKit never draws into it.
            set(view.id(), sel!("setLayerContentsRedrawPolicy:"), 0isize);
            let space = Obj::own(CGColorSpaceCreateWithName(kCGColorSpaceSRGB) as Id)?;
            let colours = Obj::own(CGColorSpaceCopyPropertyList(space.id()) as Id)?;
            Some(Sheet { view, slates: Vec::new(), size: (0, 0), shown: None, old: None, colours })
        })
    }

    /// Puts it over all that Coffee draws in `below`, the view of the window. Coffee does not know of it:
    /// for a view that it knows it draws in a slower way.
    ///
    /// # Safety
    /// `below` is a live view or nil, and the caller is in the main thread.
    pub unsafe fn hang(&self, below: Id) {
        unsafe {
            let at: Id = send(self.view.id(), sel!("superview"), ());
            if at == below || below == NIL {
                return;
            }
            let size: Area = send(below, sel!("bounds"), ());
            set(self.view.id(), sel!("setFrame:"), size);
            // It goes with the size of the window.
            set(self.view.id(), sel!("setAutoresizingMask:"), 2usize | 16);
            let _: () = send(below, sel!("addSubview:"), (self.view.id(),));
            let layer: Id = send(self.view.id(), sel!("layer"), ());
            set(layer, sel!("setZPosition:"), 1.0f64);
        }
    }

    fn slate(&self, gpu: &Gpu) -> Option<Slate> {
        let (w, h) = self.size;
        unsafe {
            let number = |n: i32| -> Id { send(class(c"NSNumber"), sel!("numberWithInt:"), (n,)) };
            let keys = [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat];
            let values = [w as i32, h as i32, 4, i32::from_be_bytes(*b"BGRA")].map(number);
            let how: Id = send(class(c"NSDictionary"), sel!("dictionaryWithObjects:forKeys:count:"), (values.as_ptr(), keys.as_ptr(), 4usize));
            let surface = Obj::own(IOSurfaceCreate(how))?;
            IOSurfaceSetValue(surface.id(), kIOSurfaceColorSpace, self.colours.id());
            let kind = gpu.describe(BGRA, w, h, false);
            // `MTLTextureUsageRenderTarget`, in shared memory.
            set(kind, sel!("setUsage:"), 4usize);
            set(kind, sel!("setStorageMode:"), 0usize);
            let texture = Obj::own(send(gpu.device.id(), sel!("newTextureWithDescriptor:iosurface:plane:"), (kind, surface.id(), 0usize)))?;
            let layer = Obj::own(send(class(c"CALayer"), sel!("new"), ()))?;
            let host: Id = send(self.view.id(), sel!("layer"), ());
            change(|| {
                set(layer.id(), sel!("setHidden:"), true);
                set(layer.id(), sel!("setContents:"), surface.id());
                let _: () = send(host, sel!("addSublayer:"), (layer.id(),));
            });
            Some(Slate { texture, layer })
        }
    }

    /// The next slate, for a picture with this size in pixels: its number, and where the card draws.
    pub(crate) fn next(&mut self, gpu: &Gpu, w: u32, h: u32) -> Option<(usize, Obj)> {
        let size = ((w as usize).next_multiple_of(STEP), (h as usize).next_multiple_of(STEP));
        if self.size != size {
            self.size = size;
            let shown = self.shown.take();
            change(|| {
                if let Some(i) = shown {
                    self.old = Some(self.slates.swap_remove(i));
                }
                self.slates.clear();
            });
        }
        let i = self.shown.map_or(0, |i| (i + 1) % SLATES);
        if i >= self.slates.len() {
            self.slates.push(self.slate(gpu)?);
        }
        Some((i, self.slates[i].texture.clone()))
    }

    /// Shows a slate with a picture of `w` × `h` pixels.
    pub(crate) fn show(&mut self, i: usize, w: u32, h: u32, scale: f32) {
        let all = Area { x: 0.0, y: 0.0, w: w as f64 / scale as f64, h: h as f64 / scale as f64 };
        let part = Area { x: 0.0, y: 0.0, w: w as f64 / self.size.0 as f64, h: h as f64 / self.size.1 as f64 };
        let layer = self.slates[i].layer.id();
        change(|| {
            unsafe {
                if send::<Area, _>(layer, sel!("frame"), ()) != all {
                    set(layer, sel!("setFrame:"), all);
                }
                if send::<Area, _>(layer, sel!("contentsRect"), ()) != part {
                    set(layer, sel!("setContentsRect:"), part);
                }
            }
            if let Some(before) = self.shown.replace(i).filter(|&b| b != i) {
                set(self.slates[before].layer.id(), sel!("setHidden:"), true);
            }
            set(layer, sel!("setHidden:"), false);
            self.old = None;
        });
    }

    /// Gives back the memory of all slates but the one that shows.
    pub fn rest(&mut self) {
        if self.slates.len() > 1
            && let Some(i) = self.shown
        {
            change(|| {
                self.slates.swap(0, i);
                self.slates.truncate(1);
            });
            self.shown = Some(0);
        }
    }
}
