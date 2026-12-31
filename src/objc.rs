//! Just enough of the Objective-C runtime to talk to Metal and AppKit.

use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicPtr, Ordering};

pub type Id = *mut c_void;
pub const NIL: Id = std::ptr::null_mut();

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_msgSend();
    fn objc_retain(o: Id) -> Id;
    fn objc_release(o: Id);
    fn objc_autoreleasePoolPush() -> Id;
    fn objc_autoreleasePoolPop(pool: Id);
    fn objc_allocateClassPair(parent: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn class_addMethod(class: Id, sel: Id, imp: *const c_void, types: *const c_char) -> bool;
}

/// The selector behind a `sel!`, looked up one time.
pub fn selector(slot: &AtomicPtr<c_void>, name: &'static str) -> Id {
    let known = slot.load(Ordering::Relaxed);
    if !known.is_null() {
        return known;
    }
    // SAFETY: `sel!` ends the name with a zero.
    let made = unsafe { sel_registerName(name.as_ptr().cast()) };
    slot.store(made, Ordering::Relaxed);
    made
}

#[macro_export]
macro_rules! sel {
    ($name:literal) => {{
        static SLOT: std::sync::atomic::AtomicPtr<std::ffi::c_void> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
        $crate::objc::selector(&SLOT, concat!($name, "\0"))
    }};
}

pub fn class(name: &CStr) -> Id {
    unsafe { objc_getClass(name.as_ptr()) }
}

/// The arguments of a message.
pub trait Args<R> {
    /// # Safety
    /// The object must have a method with this selector and exactly these types, or be nil.
    unsafe fn send(self, to: Id, sel: Id) -> R;
}

macro_rules! args {
    ($($t:ident),*) => {
        impl<R, $($t),*> Args<R> for ($($t,)*) {
            #[inline(always)]
            #[allow(non_snake_case)]
            unsafe fn send(self, to: Id, sel: Id) -> R {
                let ($($t,)*) = self;
                unsafe {
                    let f: unsafe extern "C" fn(Id, Id $(, $t)*) -> R = std::mem::transmute(objc_msgSend as *const ());
                    f(to, sel $(, $t)*)
                }
            }
        }
    };
}
args!();
args!(A);
args!(A, B);
args!(A, B, C);
args!(A, B, C, D);
args!(A, B, C, D, E);
args!(A, B, C, D, E, F);
args!(A, B, C, D, E, F, G);
args!(A, B, C, D, E, F, G, H);
args!(A, B, C, D, E, F, G, H, I);

/// Sends a message.
///
/// # Safety
/// As for `Args::send`.
#[inline(always)]
pub unsafe fn send<R, A: Args<R>>(to: Id, sel: Id, args: A) -> R {
    unsafe { args.send(to, sel) }
}

/// An object that this keeps alive. Metal's objects can go from thread to thread.
#[derive(Debug, PartialEq, Eq)]
pub struct Obj(Id);

// SAFETY: retain and release are atomic, and the objects in here are the ones that Metal shares
// between threads.
unsafe impl Send for Obj {}
unsafe impl Sync for Obj {}

impl Obj {
    /// Takes an object from a `new`, `alloc` or `copy` method.
    ///
    /// # Safety
    /// `o` is an object that the caller owns, or nil.
    pub unsafe fn own(o: Id) -> Option<Obj> {
        (!o.is_null()).then(|| Obj(o))
    }

    /// Keeps an object that somebody else owns.
    ///
    /// # Safety
    /// `o` is a live object or nil.
    pub unsafe fn keep(o: Id) -> Option<Obj> {
        (!o.is_null()).then(|| Obj(unsafe { objc_retain(o) }))
    }

    #[inline(always)]
    pub fn id(&self) -> Id {
        self.0
    }
}

impl Clone for Obj {
    fn clone(&self) -> Obj {
        Obj(unsafe { objc_retain(self.0) })
    }
}

impl Drop for Obj {
    fn drop(&mut self) {
        unsafe { objc_release(self.0) }
    }
}

/// Runs `f` and then lets the objects go that nobody has kept.
pub fn pool<R>(f: impl FnOnce() -> R) -> R {
    struct Pool(Id);
    impl Drop for Pool {
        fn drop(&mut self) {
            unsafe { objc_autoreleasePoolPop(self.0) }
        }
    }
    let _pool = Pool(unsafe { objc_autoreleasePoolPush() });
    f()
}

/// Makes a class with some methods of its own.
///
/// # Safety
/// Each function has the types that its method needs.
pub unsafe fn make_class(name: &CStr, parent: &CStr, methods: &[(&CStr, *const c_void, &CStr)]) -> Id {
    unsafe {
        let made = objc_allocateClassPair(class(parent), name.as_ptr(), 0);
        if made.is_null() {
            return class(name);
        }
        for (sel, f, types) in methods {
            class_addMethod(made, sel_registerName(sel.as_ptr()), *f, types.as_ptr());
        }
        objc_registerClassPair(made);
        made
    }
}

/// A string of Foundation. It lives as long as the pool.
pub fn text(s: &str) -> Id {
    let s = std::ffi::CString::new(s.replace('\0', "")).unwrap_or_default();
    unsafe { send(class(c"NSString"), sel!("stringWithUTF8String:"), (s.as_ptr(),)) }
}

/// The words of a string of Foundation.
///
/// # Safety
/// `s` is a string or nil.
pub unsafe fn words(s: Id) -> String {
    unsafe {
        let p: *const c_char = send(s, sel!("UTF8String"), ());
        if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
    }
}
