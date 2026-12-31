//! Reads comic archives through the system's libarchive. Entries are named by their position in the
//! archive, so odd file names can't confuse a lookup.

use crate::decode;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[link(name = "archive")]
unsafe extern "C" {
    fn archive_read_new() -> *mut c_void;
    fn archive_read_free(a: *mut c_void) -> c_int;
    fn archive_read_support_filter_all(a: *mut c_void) -> c_int;
    fn archive_read_support_format_zip(a: *mut c_void) -> c_int;
    fn archive_read_support_format_rar(a: *mut c_void) -> c_int;
    fn archive_read_support_format_rar5(a: *mut c_void) -> c_int;
    fn archive_read_support_format_7zip(a: *mut c_void) -> c_int;
    fn archive_read_support_format_tar(a: *mut c_void) -> c_int;
    fn archive_read_open_filename(a: *mut c_void, path: *const c_char, block: usize) -> c_int;
    fn archive_read_next_header(a: *mut c_void, entry: *mut *mut c_void) -> c_int;
    fn archive_read_data(a: *mut c_void, buf: *mut c_void, len: usize) -> isize;
    fn archive_entry_pathname(e: *mut c_void) -> *const c_char;
    fn archive_entry_pathname_utf8(e: *mut c_void) -> *const c_char;
}

const EOF: c_int = 1;
const WARN: c_int = -20;
const HEAD: usize = 256 << 10;
const LIMIT: usize = 256 << 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    entry: usize,
    pub w: u32,
    pub h: u32,
}

impl Page {
    #[cfg(test)]
    pub fn sized(w: u32, h: u32) -> Page {
        Page { entry: 0, w, h }
    }
    pub fn aspect(&self) -> f32 {
        self.w as f32 / self.h.max(1) as f32
    }
    pub fn wide(&self) -> bool {
        self.w > self.h
    }
}

struct Archive {
    raw: *mut c_void,
    entry: *mut c_void,
    at: usize,
}

impl Drop for Archive {
    fn drop(&mut self) {
        unsafe { archive_read_free(self.raw) };
    }
}

impl Archive {
    fn open(path: &Path) -> Option<Archive> {
        let name = CString::new(path.as_os_str().as_bytes()).ok()?;
        unsafe {
            let raw = archive_read_new();
            if raw.is_null() {
                return None;
            }
            let a = Archive { raw, entry: std::ptr::null_mut(), at: usize::MAX };
            archive_read_support_filter_all(raw);
            archive_read_support_format_zip(raw);
            archive_read_support_format_rar(raw);
            archive_read_support_format_rar5(raw);
            archive_read_support_format_7zip(raw);
            archive_read_support_format_tar(raw);
            (archive_read_open_filename(raw, name.as_ptr(), 64 << 10) >= WARN).then_some(a)
        }
    }

    /// Steps to the next entry; false at the end or where the archive is damaged.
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

    /// Appends up to `max` more bytes of this entry.
    fn data(&mut self, out: &mut Vec<u8>, max: usize) {
        let end = out.len() + max;
        let mut buf = vec![0u8; (64 << 10).min(max)];
        while out.len() < end {
            let want = buf.len().min(end - out.len());
            let n = unsafe { archive_read_data(self.raw, buf.as_mut_ptr().cast(), want) };
            if n <= 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
        }
    }
}

fn is_page(name: &str) -> bool {
    let file = name.rsplit('/').next().unwrap_or(name);
    let ext = file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    !file.starts_with('.')
        && !name.contains("__MACOSX")
        && matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "heic" | "bmp" | "tif" | "tiff" | "jxl")
}

/// Every page in reading order, with its size.
pub fn index(path: &Path) -> Vec<Page> {
    let Some(mut a) = Archive::open(path) else { return Vec::new() };
    let mut pages: Vec<(String, Page)> = Vec::new();
    while a.next() {
        let name = a.name();
        if !is_page(&name) {
            continue;
        }
        let mut bytes = Vec::new();
        a.data(&mut bytes, HEAD);
        let mut dims = decode::dimensions(&bytes);
        if dims.is_none() && bytes.len() == HEAD {
            a.data(&mut bytes, LIMIT);
            dims = decode::dimensions(&bytes);
        }
        if let Some((w, h)) = dims {
            pages.push((name, Page { entry: a.at, w, h }));
        }
    }
    pages.sort_by(|x, y| natural(&x.0, &y.0));
    pages.into_iter().map(|p| p.1).collect()
}

/// The bytes of some pages, in archive order, as `(position in wanted, bytes)`.
pub fn read(path: &Path, wanted: &[Page]) -> Vec<(usize, Vec<u8>)> {
    let mut out = Vec::new();
    let Some(mut a) = Archive::open(path) else { return out };
    while out.len() < wanted.len() && a.next() {
        if let Some(i) = wanted.iter().position(|p| p.entry == a.at) {
            let mut bytes = Vec::new();
            a.data(&mut bytes, LIMIT);
            out.push((i, bytes));
        }
    }
    out
}

/// The bytes of the first page.
pub fn cover(path: &Path) -> Option<Vec<u8>> {
    let mut a = Archive::open(path)?;
    let mut first: Option<(String, usize)> = None;
    while a.next() {
        let name = a.name();
        if is_page(&name) && first.as_ref().is_none_or(|f| natural(&name, &f.0).is_lt()) {
            first = Some((name, a.at));
        }
    }
    let entry = first?.1;
    read(path, &[Page { entry, w: 0, h: 0 }]).pop().map(|p| p.1)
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
        assert!(!is_page("ComicInfo.xml"));
    }

    #[test]
    fn a_missing_or_damaged_file_has_no_pages() {
        assert!(index(Path::new("/nope.cbz")).is_empty());
        let p = std::env::temp_dir().join(format!("longbox-bad-{}.cbz", std::process::id()));
        std::fs::write(&p, b"PK\x03\x04 not really").unwrap();
        assert!(index(&p).is_empty() && cover(&p).is_none());
        std::fs::remove_file(&p).unwrap();
    }
}
