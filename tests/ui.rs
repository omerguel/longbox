//! Drives the whole app, hidden, over comics it makes itself.

use coffee::*;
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

/// Seven pages, the fourth of them a picture across both sides.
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

fn until(d: &mut Driver, app: Entity<App>, what: &str, f: impl Fn(&App) -> bool) {
    let start = Instant::now();
    while !f(app.read(d.cx())) {
        assert!(start.elapsed() < Duration::from_secs(15), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(5));
        d.settle();
    }
    d.settle();
}

fn main() {
    let root: PathBuf = std::env::temp_dir().join(format!("longbox-ui-{}", std::process::id()));
    let shelf = root.join("comics");
    std::fs::create_dir_all(&shelf).unwrap();
    for n in ["Saga 002 (2012).cbt", "Saga 010 (2013).cbt", "Akira 001.cbt"] {
        comic(&shelf, n);
    }
    std::fs::write(shelf.join("Broken.cbz"), b"nope").unwrap();
    let mut store = Store::default();
    store.add([shelf.clone()]);
    store.save(&root).unwrap();
    unsafe { std::env::set_var("LONGBOX_DIR", &root) };

    let app = std::rc::Rc::new(std::cell::Cell::new(None));
    let made = app.clone();
    coffee::run_test(move |cx| made.set(Some(longbox::setup(cx))), move |cx| {
        let window = cx.windows()[0];
        let app = app.get().unwrap();
        let mut d = cx.driver(window);
        d.cx().activate_window(window);
        until(&mut d, app, "scan", |a| a.scanned && a.covers.len() == 4);
        let titles: Vec<_> = app.read(d.cx()).comics.iter().map(|c| c.title.clone()).collect();
        assert_eq!(titles, ["Akira #1", "Broken", "Saga #2", "Saga #10"]);

        d.type_into("search", "saga");
        assert_eq!(app.read(d.cx()).shown.len(), 2);
        d.keyboard().key("enter");
        until(&mut d, app, "open", |a| a.reader.as_ref().is_some_and(|r| r.settled()) && a.flight.is_none());
        let at = |d: &mut Driver| app.read(d.cx()).reader.as_ref().map(|r| (r.page(), r.spreads.len()));
        assert_eq!(at(&mut d), Some((0, 5)));

        d.keyboard().key("right");
        assert_eq!(at(&mut d), Some((1, 5)));
        d.keyboard().key("cmd-d");
        assert!(app.read(d.cx()).marked());
        d.keyboard().key("left");
        assert!(!app.read(d.cx()).marked());
        d.click(900.0, 400.0);
        d.click(900.0, 400.0);
        assert_eq!(at(&mut d), Some((3, 5)), "a wide picture has the spread to itself");
        d.click(100.0, 400.0);
        assert_eq!(at(&mut d), Some((1, 5)));

        d.keyboard().key("cmd-1");
        assert_eq!(at(&mut d), Some((1, 7)));
        d.keyboard().key("cmd-2");
        d.pinch(Point { x: 550.0, y: 400.0 }, 2.0);
        assert!(app.read(d.cx()).reader.as_ref().unwrap().zoom > 1.5);
        d.keyboard().key("escape");
        assert_eq!(app.read(d.cx()).reader.as_ref().unwrap().zoom, 1.0);

        d.keyboard().key("escape");
        until(&mut d, app, "close", |a| a.reader.is_none() && a.flight.is_none());
        let saga = shelf.join("Saga 002 (2012).cbt");
        let record = app.read(d.cx()).store.records[&saga].clone();
        assert_eq!((record.page, record.read, record.marks.len()), (1, false, 1));

        app.update(d.cx(), |a, cx| a.open(saga.clone(), cx));
        until(&mut d, app, "reopen", |a| a.reader.as_ref().is_some_and(|r| r.settled()) && a.flight.is_none());
        assert_eq!(at(&mut d), Some((1, 5)), "opens where it was left");
        d.keyboard().key("end");
        d.keyboard().key("escape");
        until(&mut d, app, "close at the end", |a| a.reader.is_none() && a.flight.is_none());
        assert!(app.read(d.cx()).store.records[&saga].read);

        app.update(d.cx(), |a, cx| a.open(shelf.join("Broken.cbz"), cx));
        until(&mut d, app, "give up on a broken file", |a| a.reader.is_none());

        let frames = d.frames_drawn();
        std::thread::sleep(Duration::from_millis(50));
        d.settle();
        assert_eq!(d.frames_drawn(), frames, "an idle window draws nothing");
        std::fs::remove_dir_all(&root).unwrap();
        println!("ui ok");
    })
}
