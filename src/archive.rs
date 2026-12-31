//! Reads the pages of a comic file. Of a CBZ file only the list at its end and the wanted page are
//! read, so the size of the file does not matter. The system's libarchive reads the other kinds.

use crate::leaves::Size;
use crate::picture;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fs::File;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[link(name = "archive")]
unsafe extern "C" {
    fn archive_read_new() -> *mut c_void;
    fn archive_read_free(a: *mut c_void) -> c_int;
    fn archive_read_support_filter_all(a: *mut c_void) -> c_int;
    fn archive_read_support_format_rar(a: *mut c_void) -> c_int;
    fn archive_read_support_format_rar5(a: *mut c_void) -> c_int;
    fn archive_read_support_format_7zip(a: *mut c_void) -> c_int;
    fn archive_read_support_format_tar(a: *mut c_void) -> c_int;
    fn archive_read_support_format_zip(a: *mut c_void) -> c_int;
    fn archive_read_open_filename(a: *mut c_void, path: *const c_char, block: usize) -> c_int;
    fn archive_read_next_header(a: *mut c_void, entry: *mut *mut c_void) -> c_int;
    fn archive_read_data(a: *mut c_void, buf: *mut c_void, len: usize) -> isize;
    fn archive_entry_pathname(e: *mut c_void) -> *const c_char;
    fn archive_entry_pathname_utf8(e: *mut c_void) -> *const c_char;
}
#[link(name = "compression")]
unsafe extern "C" {
    fn compression_decode_buffer(to: *mut u8, room: usize, from: *const u8, len: usize, scratch: *mut c_void, how: c_int) -> usize;
}

const DEFLATE: c_int = 0x205;
const EOF: c_int = 1;
const WARN: c_int = -20;
/// The start of a page that usually tells its size, and the most bytes of a page and of a list.
const HEAD: usize = 32 << 10;
const PAGE_MAX: usize = 256 << 20;
const LIST_MAX: u64 = 64 << 20;
/// The end record and its longest comment.
const TAIL: u64 = 22 + 65535;
/// How many bytes of pages of an archive without a list stay in the memory.
const KEEP: usize = 400 << 20;
/// How many of the first pages can be damaged before a comic has no cover.
const TRIES: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    at: u64,
    packed: u64,
    size: u64,
    method: u16,
    locked: bool,
}

/// Where the bytes of a page are.
#[derive(Clone, Copy, Debug)]
enum Place {
    Zip(Entry),
    /// The number of the entry in an archive for libarchive.
    Nth(usize),
}

/// An open comic file. Threads can share it.
pub struct Archive {
    path: PathBuf,
    file: File,
    pages: Vec<Place>,
    /// The pages that one pass over the archive has found, and whether that pass must stop.
    found: Mutex<HashMap<usize, Arc<Vec<u8>>>>,
    stops: AtomicBool,
}

impl Archive {
    /// Reads the list of the pages. None when the file is no comic, or when it has no pages.
    pub fn open(path: &Path) -> Option<Archive> {
        let file = File::open(path).ok()?;
        let size = file.metadata().ok()?.len();
        let mut names = zip_list(&file, size).unwrap_or_default();
        if names.is_empty() {
            names = other_list(path);
        }
        names.retain(|(name, _)| is_page(name));
        names.sort_by(|a, b| natural(&a.0, &b.0));
        let pages: Vec<Place> = names.into_iter().map(|n| n.1).collect();
        (!pages.is_empty()).then(|| Archive { path: path.to_path_buf(), file, pages, found: Mutex::default(), stops: AtomicBool::new(false) })
    }

    pub fn count(&self) -> usize {
        self.pages.len()
    }

    /// Ends the work for a comic that nobody reads any more.
    pub fn stop(&self) {
        self.stops.store(true, Ordering::Relaxed);
    }

    fn is_stopped(&self) -> bool {
        self.stops.load(Ordering::Relaxed)
    }

    /// The bytes of a page.
    pub fn read(&self, page: usize) -> Option<Arc<Vec<u8>>> {
        match *self.pages.get(page)? {
            Place::Zip(e) => zip_read(&self.file, e, PAGE_MAX).map(Arc::new),
            Place::Nth(n) => {
                if let Some(b) = self.found.lock().unwrap().get(&n) {
                    return Some(b.clone());
                }
                let mut a = Other::open(&self.path)?;
                while a.next() {
                    if a.at == n {
                        return Some(Arc::new(a.data(PAGE_MAX)));
                    }
                }
                None
            }
        }
    }

    /// The sizes of all pages. A page that cannot be read has the size 0.
    pub fn sizes(&self) -> Vec<Size> {
        let n = self.pages.len();
        if matches!(self.pages[0], Place::Nth(_)) {
            return self.pass();
        }
        let next = AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(6).min(n);
        let mut out = vec![Size::default(); n];
        let parts: Vec<Vec<(usize, Size)>> = std::thread::scope(|s| {
            let work = || {
                let mut own = Vec::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n || self.is_stopped() {
                        return own;
                    }
                    let Place::Zip(e) = self.pages[i] else { continue };
                    let start = zip_read(&self.file, e, HEAD).and_then(|b| picture::size(&b));
                    let size = start.or_else(|| zip_read(&self.file, e, PAGE_MAX).and_then(|b| picture::size(&b)));
                    own.push((i, size.unwrap_or_default()));
                }
            };
            let all: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        for (i, s) in parts.into_iter().flatten() {
            out[i] = s;
        }
        out
    }

    /// One pass over an archive without a list. It keeps the pages, so that none of them needs a pass of
    /// its own later.
    fn pass(&self) -> Vec<Size> {
        let mut out = vec![Size::default(); self.pages.len()];
        let at: HashMap<usize, usize> = self.pages.iter().enumerate().filter_map(|(i, p)| if let Place::Nth(n) = p { Some((*n, i)) } else { None }).collect();
        let Some(mut a) = Other::open(&self.path) else { return out };
        let mut kept = 0;
        while !self.is_stopped() && a.next() {
            let Some(&page) = at.get(&a.at) else { continue };
            let bytes = a.data(PAGE_MAX);
            out[page] = picture::size(&bytes).unwrap_or_default();
            kept += bytes.len();
            if kept < KEEP {
                self.found.lock().unwrap().insert(a.at, Arc::new(bytes));
            }
        }
        out
    }

    /// The first page that is a picture.
    pub fn cover(&self) -> Option<(Arc<Vec<u8>>, Size)> {
        (0..self.pages.len().min(TRIES)).find_map(|i| self.read(i).and_then(|b| picture::size(&b).map(|s| (b, s))))
    }
}

/// Whether the entry is a picture, and not a folder or a hidden file of a system.
fn is_page(name: &str) -> bool {
    let file = name.rsplit('/').next().unwrap_or(name);
    let ext = file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    !file.starts_with('.')
        && !name.contains("__MACOSX")
        && matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "heic" | "bmp" | "tif" | "tiff" | "jxl")
}

// ZIP

fn le(b: &[u8], at: usize, n: usize) -> u64 {
    b[at..at + n].iter().rev().fold(0, |v, &x| v << 8 | x as u64)
}

fn range(f: &File, at: u64, n: usize) -> Option<Vec<u8>> {
    let mut b = vec![0u8; n];
    f.read_exact_at(&mut b, at).ok()?;
    Some(b)
}

/// The entries of a ZIP file. None when it has no list, or when that is damaged.
fn zip_list(f: &File, size: u64) -> Option<Vec<(String, Place)>> {
    let n = size.min(TAIL) as usize;
    let from = size - n as u64;
    let d = range(f, from, n)?;
    let e = (0..=n.checked_sub(22)?).rev().find(|&i| d[i..].starts_with(b"PK\x05\x06") && i + 22 + le(&d, i + 20, 2) as usize <= n)?;
    let (mut count, mut len, mut at) = (le(&d, e + 10, 2), le(&d, e + 12, 4), le(&d, e + 16, 4));
    if (count == 0xffff || len == 0xffff_ffff || at == 0xffff_ffff) && from + e as u64 >= 20 {
        // ZIP64: a locator stands before the end record and points to the larger record.
        let loc = range(f, from + e as u64 - 20, 20)?;
        if loc.starts_with(b"PK\x06\x07") {
            let r = range(f, le(&loc, 8, 8), 56)?;
            if !r.starts_with(b"PK\x06\x06") {
                return None;
            }
            (count, len, at) = (le(&r, 32, 8), le(&r, 40, 8), le(&r, 48, 8));
        }
    }
    if len > LIST_MAX || at > size || len > size - at {
        return None;
    }
    let d = range(f, at, len as usize)?;
    let mut out = Vec::new();
    let mut i = 0;
    for _ in 0..count {
        if i + 46 > d.len() || !d[i..].starts_with(b"PK\x01\x02") {
            // The entries before the damage are good.
            break;
        }
        let name_end = i + 46 + le(&d, i + 28, 2) as usize;
        let extra_end = name_end + le(&d, i + 30, 2) as usize;
        let next = extra_end + le(&d, i + 32, 2) as usize;
        if next > d.len() {
            break;
        }
        let mut p = Entry { at: le(&d, i + 42, 4), packed: le(&d, i + 20, 4), size: le(&d, i + 24, 4), method: le(&d, i + 10, 2) as u16, locked: d[i + 8] & 1 != 0 };
        widen(&mut p, &d[name_end..extra_end]);
        out.push((String::from_utf8_lossy(&d[i + 46..name_end]).into_owned(), Place::Zip(p)));
        i = next;
    }
    Some(out)
}

/// Puts the ZIP64 numbers of the extra field into `p`.
fn widen(p: &mut Entry, d: &[u8]) {
    let mut i = 0;
    while i + 4 <= d.len() {
        let stop = i + 4 + le(d, i + 2, 2) as usize;
        if stop > d.len() {
            return;
        }
        if le(d, i, 2) == 1 {
            let mut q = i + 4;
            for v in [&mut p.size, &mut p.packed, &mut p.at] {
                if *v == 0xffff_ffff && q + 8 <= stop {
                    *v = le(d, q, 8);
                    q += 8;
                }
            }
            return;
        }
        i = stop;
    }
}

/// The first `most` bytes of an entry, or all of it.
fn zip_read(f: &File, e: Entry, most: usize) -> Option<Vec<u8>> {
    if e.locked || e.size as usize > PAGE_MAX || e.packed as usize > PAGE_MAX {
        return None;
    }
    let head = range(f, e.at, 30).filter(|h| h.starts_with(b"PK\x03\x04"))?;
    let from = e.at + 30 + le(&head, 26, 2) + le(&head, 28, 2);
    match e.method {
        0 => range(f, from, (e.size as usize).min(most)),
        8 => {
            let whole = most >= e.size as usize;
            let packed = range(f, from, if whole { e.packed as usize } else { (e.packed as usize).min(most) })?;
            let mut out = vec![0u8; (e.size as usize).min(most)];
            let n = unsafe { compression_decode_buffer(out.as_mut_ptr(), out.len(), packed.as_ptr(), packed.len(), std::ptr::null_mut(), DEFLATE) };
            out.truncate(n);
            (n > 0).then_some(out)
        }
        _ => None,
    }
}

// The other kinds

struct Other {
    raw: *mut c_void,
    entry: *mut c_void,
    at: usize,
}

impl Drop for Other {
    fn drop(&mut self) {
        unsafe { archive_read_free(self.raw) };
    }
}

impl Other {
    fn open(path: &Path) -> Option<Other> {
        let name = CString::new(path.as_os_str().as_bytes()).ok()?;
        unsafe {
            let raw = archive_read_new();
            if raw.is_null() {
                return None;
            }
            let a = Other { raw, entry: std::ptr::null_mut(), at: usize::MAX };
            // A format that this copy of the library does not have is not a fault of the file.
            archive_read_support_filter_all(raw);
            archive_read_support_format_rar(raw);
            archive_read_support_format_rar5(raw);
            archive_read_support_format_7zip(raw);
            archive_read_support_format_tar(raw);
            archive_read_support_format_zip(raw);
            (archive_read_open_filename(raw, name.as_ptr(), 256 << 10) >= WARN).then_some(a)
        }
    }

    /// Goes to the next entry. False at the end, or where the archive is damaged.
    fn next(&mut self) -> bool {
        let r = unsafe { archive_read_next_header(self.raw, &mut self.entry) };
        self.at = self.at.wrapping_add(1);
        r != EOF && r >= WARN
    }

    fn name(&self) -> String {
        unsafe {
            let mut p = archive_entry_pathname_utf8(self.entry);
            if p.is_null() {
                p = archive_entry_pathname(self.entry);
            }
            if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
        }
    }

    fn data(&mut self, most: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut part = vec![0u8; 256 << 10];
        while out.len() < most {
            let n = unsafe { archive_read_data(self.raw, part.as_mut_ptr().cast(), part.len()) };
            if n <= 0 {
                break;
            }
            out.extend_from_slice(&part[..n as usize]);
        }
        out
    }
}

fn other_list(path: &Path) -> Vec<(String, Place)> {
    let mut out = Vec::new();
    if let Some(mut a) = Other::open(path) {
        while a.next() {
            out.push((a.name(), Place::Nth(a.at)));
        }
    }
    out
}

/// Orders names as Finder does: case aside, runs of digits by value.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::Equal;
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    let digits = |it: &mut std::iter::Peekable<std::str::Chars>| {
        let mut s = String::new();
        while let Some(c) = it.next_if(char::is_ascii_digit) {
            s.push(c);
        }
        s.trim_start_matches('0').to_string()
    };
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let (m, n) = (digits(&mut x), digits(&mut y));
                let o = m.len().cmp(&n.len()).then(m.cmp(&n));
                if o != Equal {
                    return o;
                }
            }
            (Some(p), Some(q)) => {
                let o = p.to_lowercase().cmp(q.to_lowercase());
                if o != Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn names_sort_as_people_count() {
        let mut v = vec!["p10.jpg", "P2.jpg", "p001.jpg", "p1b.jpg"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["p001.jpg", "p1b.jpg", "P2.jpg", "p10.jpg"]);
    }

    #[test]
    fn only_pictures_are_pages() {
        assert!(is_page("a/001.JPG"));
        assert!(!is_page("__MACOSX/a/001.jpg"));
        assert!(!is_page("a/._001.jpg"));
        assert!(!is_page("ComicInfo.xml") && !is_page("a.jpg/"));
    }

    #[test]
    fn a_missing_or_damaged_file_has_no_pages() {
        assert!(Archive::open(Path::new("/nope.cbz")).is_none());
        let p = std::env::temp_dir().join(format!("longbox-bad-{}.cbz", std::process::id()));
        for bytes in [&b"PK\x03\x04 not really"[..], b"", b"PK\x05\x06\0\0\0\0\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\0\0"] {
            std::fs::write(&p, bytes).unwrap();
            assert!(Archive::open(&p).is_none());
        }
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn all_kinds_give_the_same_pages() {
        let dir = std::env::temp_dir().join(format!("longbox-kinds-{}", std::process::id()));
        let pages = dir.join("Comic");
        std::fs::create_dir_all(&pages).unwrap();
        for i in [1u32, 2, 10] {
            // The size of the picture tells which page it is. It has much of one colour, so it packs well.
            let size = Size { w: 40 + i, h: 60 };
            let px = [i as u8 * 20, 90, 200, 255].repeat((size.w * size.h) as usize);
            std::fs::write(pages.join(format!("page {i}.png")), picture::pack(&px, size, picture::Kind::Png).unwrap()).unwrap();
        }
        std::fs::write(pages.join("ComicInfo.xml"), "<ComicInfo/>").unwrap();
        let run = |tool: &str, args: &[&str]| assert!(Command::new(tool).args(args).current_dir(&dir).status().unwrap().success());
        run("/usr/bin/zip", &["-qr", "deflated.cbz", "Comic"]);
        run("/usr/bin/zip", &["-qr0", "stored.cbz", "Comic"]);
        run("/usr/bin/bsdtar", &["-cf", "a.cbt", "Comic"]);
        run("/usr/bin/bsdtar", &["--format", "7zip", "-cf", "a.cb7", "Comic"]);
        for name in ["deflated.cbz", "stored.cbz", "a.cbt", "a.cb7"] {
            let a = Archive::open(&dir.join(name)).unwrap();
            assert_eq!(a.sizes().iter().map(|s| s.w).collect::<Vec<_>>(), [41, 42, 50], "{name}");
            for (page, w) in [(2, 50), (0, 41)] {
                assert_eq!(picture::size(&a.read(page).unwrap()).unwrap().w, w, "{name}");
            }
            assert_eq!((a.count(), a.cover().unwrap().1.w, a.read(3).is_none()), (3, 41, true));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
