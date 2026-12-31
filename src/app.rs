//! The app's state, its menus, and the window they're in.

use crate::chrome::TOOLBAR;
use crate::reader::{Flight, Reader};
use crate::shelf;
use crate::store::{self, Comic, Store};
use crate::texture::Textures;
use coffee::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub struct App {
    pub dir: PathBuf,
    pub store: Store,
    pub comics: Vec<Comic>,
    /// The comics that match the search, as places in `comics`.
    pub shown: Vec<usize>,
    pub query: String,
    pub selected: Option<usize>,
    pub hover: Option<PathBuf>,
    pub covers: HashMap<PathBuf, Option<Pixels>>,
    pub loading: HashSet<PathBuf>,
    pub scanned: bool,
    pub reader: Option<Reader>,
    pub flight: Option<Flight>,
    pub serial: u64,
    pub size: Size,
    pub tex: Textures,
    /// The user has asked the system for less motion.
    pub still: bool,
    pub save: Option<Timer>,
    /// A file to open once it's on the shelf.
    pending: Option<PathBuf>,
}

impl App {
    pub fn new(dir: PathBuf) -> App {
        App {
            store: Store::load(&dir),
            dir,
            comics: Vec::new(),
            shown: Vec::new(),
            query: String::new(),
            selected: None,
            hover: None,
            covers: HashMap::new(),
            loading: HashSet::new(),
            scanned: false,
            reader: None,
            flight: None,
            serial: 0,
            size: size(1100.0, 760.0),
            tex: Textures::new(shelf::ROW),
            still: reduce_motion(),
            save: None,
            pending: None,
        }
    }

    pub fn scan(&mut self, cx: &mut Cx) {
        let (sources, hidden) = (self.store.sources.clone(), self.store.hidden.clone());
        cx.spawn(&cx.entity(), move || store::scan(&sources, &hidden), |this: &mut App, comics, cx| {
            this.scanned = true;
            if this.comics != comics {
                this.comics = comics;
                this.filter();
            }
            if let Some(path) = this.pending.take() {
                this.close(cx);
                this.flight = None;
                this.open(path, cx);
            }
        });
    }

    fn filter(&mut self) {
        let words: Vec<String> = self.query.to_lowercase().split_whitespace().map(String::from).collect();
        let fits = |c: &Comic| {
            let title = c.title.to_lowercase();
            words.iter().all(|w| title.contains(w.as_str()))
        };
        self.shown = (0..self.comics.len()).filter(|&i| fits(&self.comics[i])).collect();
        self.selected = None;
        self.hover = None;
    }

    pub fn set_query(&mut self, query: String, cx: &mut Cx) {
        self.query = query;
        self.filter();
        cx.scroll_to("shelf", pt(0.0, 0.0), false);
    }

    pub fn add(&mut self, paths: Vec<PathBuf>, cx: &mut Cx) {
        self.store.add(paths.into_iter().filter(|p| p.is_dir() || store::is_comic(p)));
        self.changed(cx);
        self.scan(cx);
    }

    pub fn pick(&mut self, cx: &mut Cx) {
        let panel = OpenPanel::any().multiple().prompt("Add").types(&["cbz", "cbr", "cb7", "cbt"]);
        cx.open_panel(panel, &cx.entity(), |this: &mut App, e, cx| this.add(e.paths.iter().cloned().collect(), cx));
    }

    pub fn open_selected(&mut self, cx: &mut Cx) {
        if let Some(&i) = self.shown.get(self.selected.unwrap_or(0)) {
            let path = self.comics[i].path.clone();
            self.open(path, cx);
        }
    }

    pub fn slot_rect(&self, n: usize, cx: &mut Cx) -> Option<Rect> {
        // The shelf isn't on screen while reading, so this is worked out rather than looked up.
        let top = cx.scroll_offset("shelf").y;
        self.slot_frame(n).map(|r| Rect::new(r.x, r.y - top, r.w, r.h)).filter(|r| r.y + r.h > 0.0 && r.y < self.size.h - TOOLBAR)
    }

    pub fn comic_menu(&mut self, path: PathBuf, cx: &mut Cx) {
        let read = self.store.records.get(&path).is_some_and(|r| r.read);
        let (a, b, c, d) = (path.clone(), path.clone(), path.clone(), path);
        cx.context_menu(
            Menu::new("")
                .action("Open", move |this: &mut App, _, cx| this.open(a.clone(), cx))
                .action(if read { "Mark as Unread" } else { "Mark as Read" }, move |this: &mut App, _, cx| {
                    let record = this.store.records.entry(b.clone()).or_default();
                    record.read = !read;
                    record.page = 0;
                    this.changed(cx);
                })
                .separator()
                .action("Show in Finder", move |_: &mut App, _, _| {
                    let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(&c).spawn();
                })
                .action("Remove from Library", move |this: &mut App, _, cx| {
                    this.store.remove(&d);
                    this.changed(cx);
                    this.scan(cx);
                }),
        );
    }
}

impl View for App {
    fn render(&mut self, cx: &mut Cx) -> Node {
        self.size = cx.window_size();
        self.load_covers(cx);
        self.load_pages(cx);
        let body = self.body(cx);
        let toolbar = self.toolbar(cx);
        let reading = self.reader.is_some();
        let across = |by: i64| {
            move |this: &mut App, e: &Event, cx: &mut Cx| {
                if this.reader.is_some() { this.turn_key(by as i32, e.repeat, cx) } else { this.move_selection(by, cx) }
            }
        };
        let down = |by: i64| {
            move |this: &mut App, e: &Event, cx: &mut Cx| match this.reader.is_some() {
                true => this.turn_key(by as i32, e.repeat, cx),
                false => this.move_selection(by * this.columns() as i64, cx),
            }
        };
        stack()
            .size_full()
            .bg(rgb(0x2b2c2e))
            .on_drop(|this: &mut App, e, cx| this.add(e.paths.iter().cloned().collect(), cx))
            .on_key("left", across(-1))
            .on_key("right", across(1))
            .on_key("up", down(-1))
            .on_key("down", down(1))
            .on_key("enter", |this: &mut App, _, cx| {
                if this.reader.is_none() && this.selected.is_some() {
                    this.open_selected(cx);
                }
            })
            .when(reading, |n| {
                n.on_key("space", |this: &mut App, e, cx| this.turn_key(1, e.repeat, cx))
                    .on_key("shift-space", |this: &mut App, e, cx| this.turn_key(-1, e.repeat, cx))
                    .on_key("pagedown", |this: &mut App, e, cx| this.turn_key(1, e.repeat, cx))
                    .on_key("pageup", |this: &mut App, e, cx| this.turn_key(-1, e.repeat, cx))
                    .on_key("home", |this: &mut App, _, cx| this.go_to(0, cx))
                    .on_key("end", |this: &mut App, _, cx| this.scrub(1.0, cx))
                    .on_key("escape", |this: &mut App, _, cx| {
                        if this.reader.as_ref().is_some_and(|r| r.zoom > 1.0) { this.zoom_to(1.0) } else { this.close(cx) }
                    })
            })
            .child(body)
            .child(toolbar)
    }
}

fn menus(app: &Entity<App>, _cx: &mut Cx) -> Vec<Menu> {
    let reading = |a: &App| a.reader.is_some();
    let library = |a: &App| a.reader.is_none();
    vec![
        Menu::app(),
        Menu::new("File")
            .item("Add Comics…", "cmd-o", app, |this: &mut App, _, cx| this.pick(cx))
            .separator()
            .item("Library", "cmd-l", app, |this: &mut App, _, cx| this.close(cx))
            .enabled(app, reading),
        Menu::edit()
            .separator()
            .item("Find", "cmd-f", app, |_: &mut App, _, cx| cx.focus("search"))
            .enabled(app, library),
        Menu::new("View")
            .item("Single Page", "cmd-1", app, |this: &mut App, _, cx| this.set_single(true, cx))
            .checked(app, |a: &App| a.store.single)
            .item("Two Pages", "cmd-2", app, |this: &mut App, _, cx| this.set_single(false, cx))
            .checked(app, |a: &App| !a.store.single)
            .separator()
            .item("Actual Size", "cmd-0", app, |this: &mut App, _, _| this.zoom_to(1.0))
            .enabled(app, reading)
            .item("Zoom In", "cmd-=", app, |this: &mut App, _, _| this.zoom_by(1.25))
            .enabled(app, reading)
            .item("Zoom Out", "cmd--", app, |this: &mut App, _, _| this.zoom_by(0.8))
            .enabled(app, reading)
            .separator()
            .item("Enter Full Screen", "ctrl-cmd-f", app, |_: &mut App, _, cx| {
                let window = cx.this_window();
                cx.toggle_full_screen(window);
            }),
        Menu::new("Go")
            .item("Next Page", "", app, |this: &mut App, _, cx| this.turn(1, cx))
            .enabled(app, reading)
            .item("Previous Page", "", app, |this: &mut App, _, cx| this.turn(-1, cx))
            .enabled(app, reading)
            .separator()
            .item("Bookmark", "cmd-d", app, |this: &mut App, _, cx| this.toggle_mark(cx))
            .checked(app, App::marked)
            .enabled(app, reading),
        Menu::window(),
    ]
}

pub fn setup(cx: &mut Cx) -> Entity<App> {
    let app = cx.new(App::new(store::dir()));
    cx.menus_from(&app, menus);
    let window = Window::new("Longbox")
        .size(1100, 760)
        .min_size(720, 480)
        .transparent_titlebar()
        .traffic_lights(16.0, (TOOLBAR - 14.0) / 2.0);
    cx.window(window, app);
    app.update(cx, |this, cx| this.scan(cx));
    // Folders may have changed while another app was in front.
    cx.on_activate(&app, |this: &mut App, cx| {
        this.still = reduce_motion();
        this.scan(cx);
    });
    cx.on_open_urls(&app, |this: &mut App, urls, cx| {
        let paths: Vec<PathBuf> = urls.iter().filter_map(|u| file_path(u)).collect();
        this.pending = paths.iter().find(|p| store::is_comic(p)).cloned();
        this.add(paths, cx);
    });
    cx.on_quit(&app, |this: &mut App, _| {
        if this.save.is_some()
            && let Err(e) = this.store.save(&this.dir)
        {
            eprintln!("library not saved: {e}");
        }
    });
    app
}

fn file_path(url: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let rest = url.strip_prefix("file://")?;
    let bytes = rest[rest.find('/')?..].as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()))
            .flatten();
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    Some(std::ffi::OsString::from_vec(out).into())
}

/// System Settings > Accessibility > Motion > Reduce motion.
fn reduce_motion() -> bool {
    use std::ffi::{CStr, c_char, c_void};
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }
    let sel = |s: &CStr| unsafe { sel_registerName(s.as_ptr()) };
    unsafe {
        let object: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let flag: extern "C" fn(*mut c_void, *mut c_void) -> bool = std::mem::transmute(objc_msgSend as *const ());
        let workspace = object(objc_getClass(c"NSWorkspace".as_ptr()), sel(c"sharedWorkspace"));
        flag(workspace, sel(c"accessibilityDisplayShouldReduceMotion"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_become_paths() {
        assert_eq!(file_path("file:///a/B%20%281%29.cbz"), Some("/a/B (1).cbz".into()));
        assert_eq!(file_path("file:///a/100%.cbz"), Some("/a/100%.cbz".into()));
        assert_eq!(file_path("https://a/b"), None);
    }
}
