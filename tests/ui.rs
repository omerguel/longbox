//! Drives the whole app without a window on the screen, over comics that it makes itself.

use coffee::*;
use longbox::reader::Stand;
use longbox::{App, store::Store};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn bmp(w: u32, h: u32, c: [u8; 3]) -> Vec<u8> {
    let stride = (w * 3).div_ceil(4) * 4;
    let mut b = b"BM".to_vec();
    b.extend((54 + stride * h).to_le_bytes());
    b.extend([0; 4]);
    b.extend(54u32.to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend(w.to_le_bytes());
    b.extend(h.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(24u16.to_le_bytes());
    b.extend([0; 24]);
    for _ in 0..h {
        let row: Vec<u8> = c.iter().copied().cycle().take(w as usize * 3).chain(std::iter::repeat(0)).take(stride as usize).collect();
        b.extend(row);
    }
    b
}

/// Seven pages. The fourth one is a picture across both sides.
fn comic(dir: &Path, name: &str) {
    let pages = dir.join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    for i in 1..=7u32 {
        let w = if i == 4 { 260 } else { 130 };
        std::fs::write(pages.join(format!("p{i}.bmp")), bmp(w, 200, [40, 30 * i as u8, 200])).unwrap();
    }
    let ok = std::process::Command::new("/usr/bin/tar").arg("-cf").arg(dir.join(name)).arg("-C").arg(&pages).arg(".").status().unwrap();
    assert!(ok.success());
    std::fs::remove_dir_all(&pages).unwrap();
}

struct Hand<'a, 'b> {
    d: &'a mut Driver<'b>,
    app: Entity<App>,
}

impl Hand<'_, '_> {
    fn app(&mut self) -> &App {
        self.app.read(self.d.cx())
    }

    /// Lets the time go on until something is true.
    fn until(&mut self, what: &str, f: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !f(self.app()) {
            assert!(start.elapsed() < Duration::from_secs(15), "too late: {what}");
            std::thread::sleep(Duration::from_millis(2));
            self.d.settle();
        }
    }

    /// Waits until all is still and all pages are there.
    fn rest(&mut self) {
        self.until("rest", |a| !a.moves && a.loading.is_empty() && a.reader.is_quiet());
        self.d.settle();
    }

    fn key(&mut self, k: &str) {
        self.d.keyboard().key(k);
        self.rest();
    }

    /// The first page that shows, and the count of the spreads.
    fn at(&mut self) -> (usize, usize) {
        let r = &self.app().reader;
        (r.page(), r.book.spreads)
    }

    fn open(&mut self, path: PathBuf) {
        let app = self.app;
        app.update(self.d.cx(), |a, cx| a.open(path, cx));
        self.until("open", |a| a.reader.show == Stand::On && a.reader.fly.at == 1.0 && a.reader.is_ready());
        self.rest();
    }
}

fn main() {
    let root: PathBuf = std::env::temp_dir().join(format!("longbox-ui-{}", std::process::id()));
    let shelf = root.join("comics");
    std::fs::create_dir_all(&shelf).unwrap();
    for n in ["Saga 002 (2012).cbt", "Saga 010 (2013).cbt", "Akira 001.cbt"] {
        comic(&shelf, n);
    }
    std::fs::write(shelf.join("Broken.cbz"), b"nope").unwrap();
    let mut store = Store { window: Some([50.0, 50.0, 1100.0, 760.0]), loose: true, ..Store::default() };
    store.add([shelf.clone()]);
    store.save(&root).unwrap();
    unsafe { std::env::set_var("LONGBOX_DIR", &root) };

    let app = std::rc::Rc::new(std::cell::Cell::new(None));
    let made = app.clone();
    coffee::run_test(
        move |cx| {
            let app = longbox::setup(cx);
            app.update(cx, |a, _| a.clock.fixed = Some(1.0 / 60.0));
            made.set(Some(app));
        },
        move |cx| {
            let window = cx.windows()[0];
            let app = app.get().unwrap();
            let mut d = cx.driver(window);
            d.cx().activate_window(window);
            let mut t = Hand { d: &mut d, app };
            t.until("scan", |a| a.scanned && a.shelves.covers.len() == 4);
            t.rest();
            let titles: Vec<_> = t.app().comics.iter().map(|c| c.title.clone()).collect();
            assert_eq!(titles, ["Akira #1", "Broken", "Saga #2", "Saga #10"]);

            // Letters search, and the first comic opens with the return key.
            for k in ["s", "a", "g", "a"] {
                t.key(k);
            }
            let a = t.app();
            assert_eq!((a.query.as_str(), a.shelves.order().len()), ("saga", 2));
            t.key("enter");
            t.until("open", |a| a.reader.show == Stand::On && a.reader.fly.at == 1.0 && a.reader.is_ready());
            t.rest();
            assert_eq!(t.at(), (0, 5));

            // The keys, the corners of the pages and a drag turn them.
            t.key("right");
            assert_eq!(t.at(), (1, 5));
            t.key("cmd-d");
            assert!(t.app().reader.has_mark());
            t.key("left");
            assert!(!t.app().reader.has_mark());
            t.d.click(900.0, 400.0);
            t.rest();
            t.d.click(900.0, 400.0);
            t.rest();
            assert_eq!(t.at(), (3, 5), "a wide picture has both sides");
            t.d.click(200.0, 400.0);
            t.rest();
            assert_eq!(t.at(), (1, 5));
            t.d.drag(pt(980.0, 600.0), pt(250.0, 560.0), 20);
            t.rest();
            assert_eq!(t.at(), (3, 5), "a page goes with the hand");
            t.d.drag(pt(980.0, 600.0), pt(900.0, 600.0), 20);
            t.rest();
            assert_eq!(t.at(), (3, 5), "a page that is let go near its place falls back");

            // One page, two pages, and the zoom.
            t.key("cmd-1");
            assert_eq!(t.at(), (3, 7));
            t.key("cmd-1");
            assert_eq!(t.at(), (3, 5));
            t.key("cmd-2");
            assert!(t.app().reader.view.on);
            t.key("cmd-2");
            assert!(!t.app().reader.view.on);
            t.key("b");
            assert!(t.app().reader.has_mark());
            t.key("b");
            t.key("cmd-left");
            assert_eq!(t.at(), (1, 5));
            t.key("cmd-4");
            t.key("cmd-left");
            assert_eq!(t.at(), (3, 5), "from right to left, the left arrow goes on");
            t.key("cmd-4");
            t.d.pinch(pt(550.0, 400.0), 2.0);
            t.rest();
            assert!(t.app().reader.lens.at > 1.5);
            t.key("escape");
            assert!(t.app().reader.is_open() && t.app().reader.lens.is_whole());

            // The strip comes with the pointer, and a click there goes to a page.
            t.d.move_to(550.0, 750.0);
            t.rest();
            assert_eq!(t.app().reader.foot.at, 1.0);
            let a = t.app();
            let first = a.strip.place(&a.reader);
            t.d.click(first.x + 30.0, first.y + 50.0);
            t.rest();
            assert_eq!(t.at(), (0, 5));
            t.d.move_to(550.0, 300.0);
            t.rest();
            assert_eq!(t.app().reader.foot.at, 0.0);

            // A hand on the track of the display.
            let track = t.d.anchor("track").unwrap();
            t.d.drag(pt(track.x + 6.0, track.y + 8.0), pt(track.x + track.w - 6.0, track.y + 8.0), 10);
            t.rest();
            assert_eq!(t.at(), (6, 5));

            // The hand keeps the place where it took the handle, and the pointer shows a page before a click.
            let w = track.w - 28.0;
            let x = |t: &mut Hand| track.x + 14.0 + w * t.app().handle.at;
            let from = x(&mut t);
            t.d.mouse_down(pt(from - 5.0, track.y + 12.0));
            t.d.perf(3, Drive::Render);
            assert!((x(&mut t) - from).abs() < 0.01);
            t.d.mouse_move(pt(from - 5.0 - w * 0.5, track.y + 40.0));
            t.d.perf(3, Drive::Render);
            assert!((x(&mut t) - (from - w * 0.5)).abs() < 0.5);
            t.d.mouse_up(pt(from - 5.0 - w * 0.5, track.y + 40.0));
            t.rest();
            assert_eq!(t.at(), (3, 5));
            assert!((x(&mut t) - (from - w * 0.5)).abs() < 0.5, "the handle stays where the hand lets it go");
            t.d.move_to(track.x + 14.0, track.y + 12.0);
            t.rest();
            assert_eq!(t.app().display().ends[0], "1");
            t.d.move_to(550.0, 300.0);
            t.rest();
            assert_eq!(t.app().display().ends[0], "4");

            // The zoom, with the keys of all keyboards and with the toolbar.
            for (more, less) in [("cmd-+", "cmd--"), ("cmd-=", "cmd-0")] {
                t.key(more);
                assert!(t.app().reader.lens.at > 1.2, "{more}");
                t.key(less);
                assert!(t.app().reader.lens.is_whole(), "{less}");
            }
            let key = |t: &mut Hand, k: &str| {
                let b = t.d.anchor(k).unwrap();
                t.d.click(b.x + b.w / 2.0, b.y + b.h / 2.0);
                t.rest();
            };
            key(&mut t, "key-Nearer");
            key(&mut t, "key-Nearer");
            let near = t.app().reader.lens.at;
            key(&mut t, "key-Farther");
            assert!(t.app().reader.lens.at < near && t.app().reader.lens.at > 1.0);
            // A jump from a zoomed page goes to the whole book first. The handle does not wait for that.
            app.update(t.d.cx(), |a, cx| a.go(0, cx));
            t.d.perf(1, Drive::Render);
            let a = t.app();
            assert!(!a.reader.lens.is_whole() && a.display().ends[0] == "1" && a.display().track == Some(0.0));
            t.rest();
            assert_eq!(t.at(), (0, 5));
            key(&mut t, "key-Nearer");
            key(&mut t, "key-Whole");
            assert!(t.app().reader.lens.is_whole() && !t.app().can(longbox::chrome::Key::Whole));
            t.key("end");

            // The comic after this one comes after the last page.
            t.key("home");
            t.key("right");
            t.key("escape");
            t.until("close", |a| a.reader.show == Stand::Off);
            let saga = shelf.join("Saga 002 (2012).cbt");
            let record = t.app().store.records[&saga].clone();
            assert_eq!((record.page, record.read, record.marks.len()), (1, false, 1));
            t.open(saga.clone());
            assert_eq!(t.at(), (1, 5), "a comic opens where the user stopped");
            t.key("end");
            assert!(t.app().store.records[&saga].read);
            t.key("right");
            t.until("next", |a| a.reader.path.ends_with("Saga 010 (2013).cbt") && a.reader.fly.at == 1.0 && a.reader.is_ready());
            t.rest();
            assert_eq!(t.at(), (0, 5));
            t.key("escape");
            t.until("close at the end", |a| a.reader.show == Stand::Off);

            // A closing book comes back when somebody presses its cover.
            t.key("escape");
            assert_eq!(t.app().shelves.order().len(), 4);
            t.open(saga.clone());
            app.update(t.d.cx(), |a, cx| a.close(cx));
            t.d.perf(6, Drive::Render);
            let part = t.app().reader.fly.at;
            assert!(part < 1.0 && part > 0.2);
            app.update(t.d.cx(), |a, cx| a.open(saga.clone(), cx));
            t.rest();
            assert!(t.app().reader.is_open() && t.app().reader.fly.at == 1.0);
            t.key("escape");

            // Another comic opens while the last one still flies back.
            t.open(saga.clone());
            app.update(t.d.cx(), |a, cx| a.close(cx));
            t.d.perf(6, Drive::Render);
            let akira = shelf.join("Akira 001.cbt");
            t.open(akira.clone());
            let a = t.app();
            assert!(a.reader.path == akira && a.reader.is_open() && a.shelves.gone.len() == 1);
            t.key("escape");
            assert!(t.app().shelves.gone.is_empty());

            // The comics of a series lie on a pile. A press takes it apart, and the way back closes it again.
            t.key("cmd-5");
            let two = shelf.join("Saga 010 (2013).cbt");
            let a = t.app();
            let front = a.shelves.order()[2].clone();
            assert!(a.shelves.order().len() == 3 && a.shelves.pile(&front).is_some_and(|p| p.name == "Saga" && p.all.len() == 2));
            // One that somebody has read is not on top.
            assert_eq!(front, two);
            let p = t.app().shelves.home(&front).unwrap();
            t.d.move_to(p.x + p.w / 2.0, p.y + p.h / 2.0);
            t.rest();
            assert_eq!(t.app().display().title, "Saga, 2 comics");
            t.d.click(p.x + p.w / 2.0, p.y + p.h / 2.0);
            t.rest();
            let a = t.app();
            assert!(!a.reader.is_open() && a.pile.as_deref() == Some("Saga") && a.shelves.order() == [saga.clone(), two.clone()]);
            t.open(saga.clone());
            t.key("escape");
            t.until("back in the pile", |a| a.reader.show == Stand::Off);
            assert!(t.app().pile.is_some());
            // The search is for all comics, and then the pile is still open.
            t.key("a");
            assert_eq!(t.app().shelves.order().len(), 3);
            t.key("escape");
            assert!(t.app().pile.is_some() && t.app().shelves.order().len() == 2);
            key(&mut t, "key-Library");
            assert!(t.app().pile.is_none() && t.app().shelves.order().len() == 3);
            for k in ["left", "right", "right", "enter"] {
                t.key(k);
            }
            assert!(t.app().pile.is_some());
            t.key("escape");
            assert!(t.app().pile.is_none());
            // A comic that opens from a pile flies back there.
            t.open(saga.clone());
            t.key("escape");
            t.until("back on the pile", |a| a.reader.show == Stand::Off);
            t.key("cmd-5");
            assert_eq!(t.app().shelves.order().len(), 4);

            app.update(t.d.cx(), |a, cx| a.open(shelf.join("Broken.cbz"), cx));
            t.until("a broken file", |a| a.reader.show == Stand::Off);

            // With less motion, a comic is open and closed again after some pictures.
            app.update(t.d.cx(), |a, _| a.still = true);
            t.open(saga.clone());
            app.update(t.d.cx(), |a, cx| a.turn(true, cx));
            t.d.perf(3, Drive::Render);
            assert!(t.app().reader.book.leaves.is_empty());
            app.update(t.d.cx(), |a, cx| a.close(cx));
            t.d.perf(3, Drive::Render);
            assert!(t.app().reader.show == Stand::Off);
            app.update(t.d.cx(), |a, _| a.still = false);

            // Nothing moves, so nothing draws.
            t.rest();
            let frames = t.d.frames_drawn();
            std::thread::sleep(Duration::from_millis(60));
            t.d.settle();
            assert_eq!(t.d.frames_drawn(), frames, "a still window draws nothing");
            std::fs::remove_dir_all(&root).unwrap();
            println!("ui ok");
        },
    )
}
