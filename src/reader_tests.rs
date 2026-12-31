//! Plays with a book without a window: opens it, turns its pages, zooms and goes from panel to panel.

use crate::hands::{Hands, Phase};
use crate::leaves::Size;
use crate::panels::Panel;
use crate::reader::{FOOT, Pic, Place, Read, Reader, Stand, Ways};
use std::path::Path;

const TALL: Size = Size { w: 200, h: 300 };
const WIDE: Size = Size { w: 400, h: 300 };
const HOME: Place = Place { x: 300.0, y: 100.0, w: 100.0, h: 150.0 };
const WAYS: Ways = Ways { single: false, backwards: false, panels: false, strip: false };

fn pic(size: Size) -> Pic {
    Pic { size, ..Pic::default() }
}

/// A reader that opens a comic at `page`. Its pages are not there yet.
fn opening(page: usize) -> Reader {
    let mut r = Reader::new(1180.0, 760.0, 52.0, 1.0);
    r.touch(Path::new("/c/a.cbz"), WAYS, page, Default::default(), None);
    r.open(Some(HOME), 1.0);
    r
}

/// The same with all of its pages, open and still.
fn ready(page: usize) -> Reader {
    let mut r = opening(page);
    r.pages(&[TALL; 20]);
    r.run(1.0, 2.0);
    r
}

impl Reader {
    /// Gives it pages of the size `z`, as the threads do.
    fn pages(&mut self, z: &[Size]) {
        assert!(self.opened(self.id, z.len()));
        for (n, &size) in z.iter().enumerate() {
            self.paged(self.id, n, Some(pic(size)));
        }
        self.sized(self.id, z.to_vec());
    }

    fn list(&mut self, n: usize) {
        self.opened(self.id, n);
        self.sized(self.id, vec![TALL; n]);
        self.paged(self.id, 0, Some(pic(TALL)));
    }

    fn run(&mut self, from: f64, time: f64) {
        for i in 0..(time * 100.0) as usize {
            self.step(0.01, from + i as f64 / 100.0, true);
        }
    }

    fn click(&mut self, x: f32, y: f32) {
        self.hands(Hands::Down { x, y, time: 0.0 });
        self.hands(Hands::Up { time: 0.000001 });
    }

    fn turns(&mut self, on: bool) {
        self.hands(Hands::Turn { on, time: 0.0 });
    }

    fn goes(&mut self, page: usize) {
        self.hands(Hands::Go { page, time: 0.0 });
    }

    /// Moves two fingers to the side: `n` movements of `dx`, from the time `from` in seconds.
    fn swipes(&mut self, from: f64, n: usize, dx: f32, dy: f32, end: Phase) {
        let mut one = |i: usize, dx, dy, phase| self.hands(Hands::Swipe { dx, dy, phase, time: from + i as f64 * 0.008, momentum: false });
        one(0, 0.0, 0.0, Phase::Start);
        for i in 1..=n {
            self.hands(Hands::Swipe { dx, dy, phase: Phase::Move, time: from + i as f64 * 0.008, momentum: false });
            self.step(0.008, from + i as f64 * 0.008, true);
        }
        self.hands(Hands::Swipe { dx: 0.0, dy: 0.0, phase: end, time: from + (n + 1) as f64 * 0.008, momentum: false });
    }

    fn asks(&mut self) -> Vec<usize> {
        self.need();
        self.reads.iter().filter_map(|r| if let Read::Page { n, .. } = r { Some(*n) } else { None }).collect()
    }
}

#[test]
fn a_click_on_a_cover_opens_the_comic_and_clicks_turn_its_pages() {
    let mut r = Reader::new(1180.0, 760.0, 52.0, 1.0);
    // A press that leaves the cover opens nothing.
    r.touch(Path::new("/c/b.cbz"), WAYS, 0, Default::default(), None);
    assert_eq!(r.show, Stand::Wait);
    r.untouch();
    assert_eq!(r.show, Stand::Off);
    r.touch(Path::new("/c/b.cbz"), WAYS, 0, Default::default(), None);
    r.open(Some(HOME), 1.0);
    r.run(1.0, 0.1);
    assert_eq!(r.show, Stand::Wait);
    r.pages(&[TALL, TALL, TALL, WIDE, TALL]);
    r.run(2.0, 0.1);
    assert!(r.show == Stand::On && r.fly.at < 1.0);
    r.run(3.0, 2.0);
    assert!(r.fly.at == 1.0 && r.numbers() == "1");
    // The closed book has its cover in the middle.
    let f = r.book_place();
    assert!((f.x + f.w * 0.5 - r.w * 0.5).abs() < 1.0);
    for (at, want) in [(0.9, "2–3"), (0.9, "4"), (0.1, "2–3")] {
        r.click(r.w * at, 400.0);
        r.run(10.0, 2.0);
        assert_eq!(r.numbers(), want);
    }
    r.turns(true);
    r.hands(Hands::End { last: true, time: 0.0 });
    r.run(20.0, 2.0);
    assert!(r.numbers() == "5" && r.at_end());
    r.turns(false);
    // The place is there before the page has turned.
    assert_eq!(r.page(), 3);
    r.run(30.0, 2.0);
    r.close(Some(HOME));
    r.run(40.0, 0.2);
    assert!(r.show == Stand::On && !r.is_open());
    r.run(41.0, 2.0);
    assert_eq!(r.show, Stand::Off);
}

#[test]
fn a_cover_from_the_shelf_flies_at_once() {
    let mut r = Reader::new(1180.0, 760.0, 52.0, 1.0);
    r.touch(Path::new("/c/b.cbz"), WAYS, 4, Default::default(), Some(Pic { rough: true, ..pic(TALL) }));
    r.open(Some(HOME), 1.0);
    let at = r.book_place();
    assert_eq!((at.x, at.y, at.w, at.h), (HOME.x, HOME.y, HOME.w, HOME.h));
    r.run(1.0, 0.1);
    assert!(r.show == Stand::On && r.fly.at > 0.0);
    // The good picture of the page comes later, and the book goes on.
    let was = r.fly.at;
    r.opened(r.id, 20);
    assert!(r.asks().contains(&0));
    r.paged(r.id, 0, Some(pic(TALL)));
    r.step(0.01, 1.1, true);
    assert!(r.fly.at > was && r.fly.at < was + 0.1);
    // The user changes their mind: the book turns around in the air, and once more.
    r.close(Some(HOME));
    let was = r.fly.at;
    r.step(0.001, 1.2, true);
    assert!((r.fly.at - was).abs() < 0.02 && !r.is_open());
    r.run(1.2, 0.05);
    assert!(r.back_open() && r.is_open());
    r.run(1.3, 2.0);
    assert_eq!(r.fly.at, 1.0);
}

#[test]
fn the_comic_opens_where_the_user_stopped() {
    let mut r = opening(3);
    r.pages(&[TALL; 6]);
    r.run(1.0, 2.0);
    assert_eq!(r.numbers(), "4–5");
    r.turns(true);
    r.run(5.0, 2.0);
    assert!(r.numbers() == "6" && r.at_end());
}

#[test]
fn late_sizes_do_not_move_the_pages_that_show() {
    let mut r = opening(0);
    let mut sizes = vec![TALL; 8];
    sizes[4] = WIDE;
    r.opened(r.id, 8);
    for (n, &z) in sizes.iter().enumerate() {
        r.paged(r.id, n, Some(pic(z)));
    }
    r.run(1.0, 2.0);
    r.turns(true);
    r.run(4.0, 0.3);
    r.sized(r.id, sizes);
    r.run(4.3, 0.2);
    // The page is still in the air.
    assert_eq!(r.book.leaves.len(), 1);
    for (at, want) in [(5.0, "2–3"), (8.0, "4"), (11.0, "5"), (14.0, "6–7")] {
        r.run(at, 2.0);
        assert_eq!(r.numbers(), want);
        r.turns(true);
    }
}

#[test]
fn a_page_follows_the_pointer() {
    let mut r = ready(1);
    let f = r.book_place();
    r.hands(Hands::Down { x: f.x + f.w * 0.6, y: 500.0, time: 0.0 });
    r.run(4.0, 0.5);
    // The page comes up, and the number does not change.
    assert!(r.book.is_held() && r.numbers() == "2–3");
    r.hands(Hands::Move { x: r.w * 0.5, y: 480.0, time: 0.1 });
    r.run(5.0, 1.0);
    assert!((r.book.leaves[0].t() - 0.5).abs() < 0.01);
    r.hands(Hands::Move { x: f.x - f.w * 0.5, y: 480.0, time: 0.2 });
    r.run(6.0, 1.0);
    assert_eq!(r.numbers(), "4–5");
    r.hands(Hands::Move { x: f.x + f.w * 0.8, y: 480.0, time: 1.2 });
    r.run(7.0, 0.5);
    r.hands(Hands::Up { time: 1.5 });
    r.run(9.0, 2.0);
    assert!(r.numbers() == "2–3" && r.book.leaves.is_empty());
}

#[test]
fn with_one_page_the_direction_of_the_hand_tells_which_page_it_takes() {
    let mut r = ready(9);
    r.hands(Hands::Single);
    r.run(3.5, 0.5);
    let f = r.book_place();
    for (from, to, want) in [(0.7, 0.0, "11"), (0.3, 0.9, "10"), (0.3, 0.4, "10")] {
        r.hands(Hands::Down { x: f.x + f.w * from, y: 400.0, time: 0.0 });
        r.run(4.0, 0.2);
        assert!(!r.book.is_held());
        r.hands(Hands::Move { x: f.x + f.w * to, y: 400.0, time: 0.9 });
        r.run(5.0, 0.5);
        assert!(r.book.is_held());
        r.hands(Hands::Up { time: 2.0 });
        r.run(6.0, 1.5);
        assert_eq!(r.numbers(), want);
    }
}

#[test]
fn a_page_follows_the_fingers_and_turns_when_they_leave() {
    let mut r = ready(1);
    // A fast one, also twice.
    r.swipes(5.0, 10, -30.0, 2.0, Phase::End);
    assert!(!r.book.is_held() && r.book.spread() == 2);
    r.swipes(5.2, 10, -30.0, 2.0, Phase::End);
    r.run(6.0, 2.0);
    assert_eq!(r.numbers(), "6–7");
    // To the other side.
    r.swipes(9.0, 10, 30.0, 0.0, Phase::End);
    r.run(9.1, 2.0);
    assert_eq!(r.numbers(), "4–5");
    // A short and slow one lets the page fall back, and so does one that macOS stops.
    r.swipes(12.0, 20, -2.0, 0.0, Phase::End);
    r.run(12.2, 2.0);
    assert_eq!(r.numbers(), "4–5");
    r.swipes(15.0, 10, -30.0, 0.0, Phase::Stop);
    r.run(15.2, 2.0);
    assert_eq!(r.numbers(), "4–5");
    // One that goes down is not for the pages, also when it turns to the side later.
    r.swipes(18.0, 5, -1.0, 20.0, Phase::Move);
    r.hands(Hands::Swipe { dx: -300.0, dy: 0.0, phase: Phase::Move, time: 18.1, momentum: false });
    assert!(r.book.leaves.is_empty());
    r.hands(Hands::Swipe { dx: 0.0, dy: 0.0, phase: Phase::End, time: 18.2, momentum: false });
    // Without movement a swipe turns the page too, one time.
    r.book.still = true;
    r.swipes(20.0, 20, -30.0, 0.0, Phase::End);
    assert_eq!(r.numbers(), "6–7");
}

#[test]
fn a_press_ends_a_swipe_that_has_no_end() {
    let mut r = ready(1);
    r.swipes(5.0, 5, -4.0, 0.0, Phase::Move);
    assert!(r.book.is_held());
    r.click(900.0, 400.0);
    r.hands(Hands::Swipe { dx: 0.0, dy: 0.0, phase: Phase::End, time: 5.2, momentum: false });
    assert!(!r.book.is_held());
    r.run(6.0, 2.0);
    assert!(r.book.leaves.is_empty());
}

#[test]
fn a_step_of_a_wheel_turns_one_page() {
    let mut r = ready(1);
    for i in 0..5 {
        r.hands(Hands::Wheel { dx: 0.0, dy: -1.0, time: 5.0 + i as f64 * 0.02 });
    }
    r.run(6.0, 2.0);
    assert_eq!(r.numbers(), "4–5");
    r.hands(Hands::Wheel { dx: 0.0, dy: 1.0, time: 9.0 });
    r.run(9.0, 2.0);
    assert_eq!(r.numbers(), "2–3");
}

#[test]
fn the_page_stays_when_the_reader_changes_between_one_page_and_two() {
    let mut r = ready(9);
    assert_eq!(r.numbers(), "10–11");
    r.hands(Hands::Single);
    assert!(r.numbers() == "10" && r.single);
    for i in 0..3 {
        r.turns(true);
        r.run(5.0 + i as f64 * 2.0, 2.0);
    }
    assert_eq!(r.numbers(), "13");
    r.hands(Hands::Single);
    assert_eq!(r.numbers(), "12–13");
}

#[test]
fn the_second_click_of_a_double_click_does_not_lose_the_page() {
    let mut r = opening(9);
    r.pages(&[TALL; 20]);
    r.run(1.0, 0.1);
    r.click(900.0, 400.0);
    r.turns(true);
    r.run(1.1, 2.0);
    assert_eq!(r.numbers(), "10–11");
    // Without movement too.
    let mut r = opening(9);
    r.still = true;
    r.pages(&[TALL; 20]);
    r.run(1.0, 0.1);
    r.click(900.0, 400.0);
    r.run(1.1, 1.0);
    assert_eq!(r.numbers(), "10–11");
    r.click(900.0, 400.0);
    assert_eq!(r.numbers(), "12–13");
}

#[test]
fn the_book_draws_also_after_its_last_movement() {
    let mut r = ready(0);
    r.turns(true);
    let mut moves = true;
    for i in 0..200 {
        r.fresh = false;
        moves = r.step(0.016, 5.0 + i as f64 * 0.016, true);
        if !moves {
            break;
        }
    }
    assert!(!moves && r.fresh && r.book.leaves.is_empty());
}

#[test]
fn a_hand_that_rests_has_a_page_that_rests() {
    let mut r = ready(0);
    // All of the cover opens the comic. The hand holds the next page while the book still moves.
    let c = r.book_place();
    r.click(c.x + c.w * 0.1, 400.0);
    r.run(4.0, 0.1);
    r.hands(Hands::Down { x: r.w * 0.75, y: 500.0, time: 0.0 });
    let mut most = 0.0f32;
    for i in 0..100 {
        r.run(5.0 + i as f64 * 0.01, 0.01);
        most = r.book.leaves.iter().filter(|l| l.lo == 1).map(|l| l.p.at).fold(most, f32::max);
    }
    assert!(most > 0.03 && most < 0.05, "{most}");
    r.hands(Hands::Stop);
    r.run(7.0, 2.0);
    // A page in the air does not jump when the hand catches it.
    r.turns(true);
    r.run(10.0, 0.3);
    let f = r.book_place();
    let mut was = r.book.leaves[0].p.at;
    r.hands(Hands::Down { x: f.x - f.w * 0.95, y: 500.0, time: 0.0 });
    r.hands(Hands::Move { x: f.x - f.w * 0.95 - 9.0, y: 500.0, time: 0.01 });
    assert!(r.book.is_held());
    for i in 0..60 {
        r.run(10.3 + i as f64 * 0.01, 0.01);
        let now = r.book.leaves[0].p.at;
        assert!(now - was > -0.002 && now - was < 0.06);
        was = now;
    }
}

#[test]
fn a_press_that_slips_is_a_click() {
    let mut r = ready(9);
    r.hands(Hands::Single);
    r.run(4.0, 0.5);
    for (slip, want) in [(12.0, "11"), (300.0, "11")] {
        r.hands(Hands::Down { x: 700.0, y: 400.0, time: 0.0 });
        r.hands(Hands::Move { x: 703.0, y: 400.0 + slip, time: 0.1 });
        assert!(!r.book.is_held());
        r.hands(Hands::Up { time: 0.2 });
        r.run(5.0, 2.0);
        assert_eq!(r.numbers(), want);
    }
}

#[test]
fn a_press_without_an_end_does_not_stop_the_book() {
    let mut r = ready(9);
    r.hands(Hands::Down { x: 900.0, y: 400.0, time: 0.0 });
    r.run(4.0, 0.3);
    assert!(r.book.is_held());
    r.click(900.0, 400.0);
    r.run(5.0, 2.0);
    assert!(r.numbers() == "12–13" && r.book.leaves.is_empty());
}

#[test]
fn the_size_of_the_book_does_not_jump_when_a_page_comes_back() {
    let mut r = opening(0);
    r.pages(&[WIDE, TALL, TALL]);
    r.run(1.0, 2.0);
    r.hands(Hands::Single);
    r.hands(Hands::End { last: true, time: 0.0 });
    r.run(4.0, 2.0);
    r.turns(false);
    r.run(7.0, 2.0);
    assert_eq!(r.numbers(), "2");
    let f = r.book_place();
    r.hands(Hands::Down { x: f.x + f.w * 0.3, y: 400.0, time: 0.0 });
    for i in 0..60 {
        let w = r.book_place().w;
        r.hands(Hands::Move { x: f.x + f.w * (0.3 + (i + 1) as f32 * 0.01), y: 400.0, time: (i + 1) as f64 * 0.01 });
        r.run(10.0 + i as f64 * 0.01, 0.01);
        assert!((r.book_place().w - w).abs() < f.w * 0.03);
    }
    assert!(r.book.is_held() && r.book_place().w > f.w * 1.1);
}

#[test]
fn one_page_of_another_form_does_not_shake_in_the_hand() {
    for z in [TALL, WIDE] {
        let mut r = opening(0);
        r.pages(&[Size { w: 200, h: 1000 }, z, TALL]);
        r.run(1.0, 2.0);
        r.hands(Hands::Single);
        r.run(4.0, 0.5);
        let f = r.book_place();
        for x in [0.6, 0.2, -0.2, -0.6] {
            r.hands(Hands::Down { x: f.x + f.w * 0.9, y: 400.0, time: 0.0 });
            r.hands(Hands::Move { x: f.x + f.w * x, y: 400.0, time: 0.9 });
            r.run(5.0, 1.5);
            for i in 0..20 {
                let was = r.book.leaves[0].p.at;
                r.run(6.5 + i as f64 * 0.01, 0.01);
                assert!((r.book.leaves[0].p.at - was).abs() < 0.002);
            }
            r.hands(Hands::Stop);
            r.run(8.0, 2.0);
        }
    }
}

// The panels

/// The panels of a page: one above, and two below it.
fn three() -> Vec<Panel> {
    vec![Panel { x: 0.1, y: 0.1, w: 0.8, h: 0.3 }, Panel { x: 0.1, y: 0.5, w: 0.3, h: 0.4 }, Panel { x: 0.5, y: 0.5, w: 0.4, h: 0.4 }]
}

impl Reader {
    fn cut(&mut self, pages: std::ops::Range<usize>) {
        for n in pages {
            self.paneled(self.id, n, three(), self.backwards);
        }
    }
}

#[test]
fn the_window_goes_from_panel_to_panel_and_on_to_the_next_pages() {
    for single in [true, false] {
        let mut r = opening(9);
        r.pages(&[TALL; 20]);
        r.cut(9..13);
        r.run(1.0, 2.0);
        if single {
            r.hands(Hands::Single);
        }
        r.run(4.0, 0.5);
        let f = r.book_place();
        r.hands(Hands::Panels);
        assert!(r.view.on && r.numbers() == "10");
        let mut seen = Vec::new();
        for i in 0..7 {
            r.run(5.0 + i as f64 * 3.0, 2.0);
            seen.push((r.view.page, r.panel()));
            // The panel is in the middle, and all of it shows.
            let b = r.book_place();
            let p = three()[r.panel()];
            let left = b.x + (if single || r.view.page % 2 == 0 { p.x } else { p.x - 1.0 }) * b.w;
            let room = r.room();
            assert!(b.w > f.w && (left + p.w * b.w * 0.5 - r.w * 0.5).abs() < 1.0);
            assert!((b.y + (p.y + p.h * 0.5) * b.h - room.y - room.h * 0.5).abs() < 1.0);
            assert!(p.w * b.w < room.w + 1.0 && p.h * b.h < room.h + 1.0);
            r.turns(true);
        }
        assert_eq!(seen, [(9, 0), (9, 1), (9, 2), (10, 0), (10, 1), (10, 2), (11, 0)]);
        // Back over the start of a page to the last panel of the one before.
        r.run(40.0, 2.0);
        for i in 0..2 {
            r.turns(false);
            r.run(43.0 + i as f64 * 3.0, 2.0);
        }
        assert!(r.view.page == 10 && r.panel() == 2);
        // The same panel stays when the pages change their order, and the place in the comic too.
        r.hands(Hands::Single);
        let at = r.book_place();
        r.run(50.0, 1.0);
        assert!(r.view.page == 10 && r.panel() == 2 && (r.book_place().x - at.x).abs() < 1.0);
        r.hands(Hands::Single);
        r.hands(Hands::Panels);
        r.run(52.0, 2.0);
        assert!(!r.view.away && (r.book_place().w - f.w).abs() < 1.0);
        assert!(r.pages_of(r.book.spread()).contains(&10));
    }
}

#[test]
fn the_hand_goes_one_panel_on_and_it_does_not_take_a_page() {
    let mut r = opening(9);
    r.pages(&[TALL; 20]);
    r.cut(9..12);
    r.run(1.0, 2.0);
    r.hands(Hands::Panels);
    r.run(4.0, 1.0);
    r.swipes(6.0, 30, -30.0, 2.0, Phase::End);
    assert!(r.panel() == 1 && !r.book.is_held());
    r.click(r.w * 0.9, 400.0);
    assert_eq!(r.panel(), 2);
    r.click(r.w * 0.1, 400.0);
    assert_eq!(r.panel(), 1);
    r.hands(Hands::Down { x: 600.0, y: 400.0, time: 0.0 });
    r.hands(Hands::Move { x: 700.0, y: 400.0, time: 0.01 });
    assert!(!r.book.is_held());
    r.hands(Hands::Up { time: 0.02 });
    assert_eq!(r.panel(), 0);
    r.close(Some(HOME));
    r.run(9.0, 2.0);
    assert_eq!(r.show, Stand::Off);
}

/// The left and the right side of the page of the view in the window.
fn page_sides(r: &Reader) -> (f32, f32) {
    let f = r.book_place();
    if r.single || r.view.page % 2 == 0 { (f.x, f.x + f.w) } else { (f.x - f.w, f.x) }
}

#[test]
fn the_way_to_the_next_pages_is_as_smooth_as_the_way_to_the_next_page() {
    for single in [true, false] {
        for on in [true, false] {
            let mut r = opening(9);
            r.pages(&[TALL; 20]);
            r.cut(0..20);
            r.run(1.0, 2.0);
            if single {
                r.hands(Hands::Single);
            }
            r.hands(Hands::Panels);
            r.run(4.0, 2.0);
            // The last panel of these pages, or the first one.
            let steps = if !on { 0 } else if single { 2 } else { 5 };
            for i in 0..steps {
                r.turns(on);
                r.run(7.0 + i as f64 * 2.0, 1.5);
            }
            let page = r.view.page;
            let (left, right) = page_sides(&r);
            assert!(r.stages_beside().is_empty() && r.stage().right.unwrap().crease < 0.01);
            r.turns(on);
            assert_eq!(r.view.page, if on { page + 1 } else { page - 1 });
            // The new page is directly at the side of the old one, which did not move. No page turns.
            assert!(r.book.leaves.is_empty() && r.stages_beside().len() == 1);
            let (a, b) = page_sides(&r);
            assert!((if on { a - right } else { b - left }).abs() < 1.0);
            let old = r.stages_beside().remove(0);
            assert!((old.spine + if single || page % 2 == 0 { 0.0 } else { -old.page_w } - left).abs() < 1.0);
            let mut was = a;
            let mut quick = 0.0f32;
            for i in 0..200 {
                r.run(20.0 + i as f64 * 0.01, 0.01);
                let (x, _) = page_sides(&r);
                assert!(if on { x <= was + 0.01 } else { x >= was - 0.01 });
                quick = quick.max((x - was).abs());
                assert!(r.book.leaves.is_empty() && r.view.away);
                was = x;
            }
            // It starts and ends softly, and then only the present pages are there.
            assert!(quick < (was - a).abs() * 0.08 && r.stages_beside().is_empty());
        }
    }
}

#[test]
fn quick_steps_go_over_many_pages_and_the_ends_are_near_too() {
    let mut r = opening(10);
    r.pages(&[TALL; 20]);
    r.cut(0..20);
    r.run(1.0, 2.0);
    r.hands(Hands::Panels);
    r.run(4.0, 2.0);
    let page = r.view.page;
    assert!(page == 9 || page == 10);
    for i in 0..12 {
        r.turns(true);
        r.run(7.0 + i as f64 * 0.05, 0.05);
        assert!(r.book.leaves.is_empty());
    }
    assert_eq!(r.view.page, page + 4);
    // Back at once: the same pages come back from their side.
    (0..12).for_each(|_| r.turns(false));
    assert!(r.view.page == page && r.panel() == 0);
    r.run(9.0, 2.0);
    assert!(r.stages_beside().is_empty());
    r.hands(Hands::End { last: true, time: 0.0 });
    assert!(r.book.leaves.is_empty() && r.stages_beside().len() == 1);
    r.run(12.0, 2.0);
    assert!(r.view.page == 19 && r.panel() == 0);
    // There is nothing after the last panel.
    (0..5).for_each(|_| r.turns(true));
    assert!(r.view.page == 19 && r.panel() == 2 && !r.wants_next);
    // After a rest, one more turn asks for the next comic.
    r.hands(Hands::Turn { on: true, time: 9.0 });
    assert!(r.wants_next);
    r.hands(Hands::End { last: false, time: 0.0 });
    r.run(15.0, 2.0);
    assert!(r.view.page == 0 && r.panel() == 0);
    r.turns(false);
    assert!(r.view.page == 0 && r.book.spread() == 0);
}

#[test]
fn the_way_back_goes_from_the_panels_to_the_whole_pages_first() {
    let mut r = opening(9);
    r.pages(&[TALL; 20]);
    r.cut(9..12);
    r.run(1.0, 2.0);
    let f = r.book_place();
    assert!(!r.leave_panels());
    r.hands(Hands::Panels);
    r.run(4.0, 1.0);
    assert!(r.view.away && r.leave_panels());
    r.run(6.0, 2.0);
    assert!(r.show == Stand::On && !r.view.away && !r.view.on);
    assert!((r.book_place().w - f.w).abs() < 1.0 && r.page() == 9);
    // The panels start again where they ended, but not after a turn.
    r.hands(Hands::Panels);
    (0..4).for_each(|_| r.turns(true));
    assert!(r.view.page == 10 && r.panel() == 1);
    r.hands(Hands::Panels);
    r.run(9.0, 2.0);
    r.hands(Hands::Panels);
    r.run(12.0, 2.0);
    assert!(r.view.page == 10 && r.panel() == 1 && r.numbers() == "11");
    r.hands(Hands::Panels);
    r.run(15.0, 2.0);
    r.turns(true);
    r.run(18.0, 2.0);
    r.hands(Hands::Panels);
    assert!(r.view.page == 11 && r.panel() == 0);
}

#[test]
fn the_view_of_a_cover_starts_at_the_sides_of_the_cover() {
    let mut r = opening(0);
    r.pages(&[TALL; 20]);
    r.cut(0..1);
    r.run(1.0, 2.0);
    r.hands(Hands::Panels);
    for i in 0..30 {
        r.run(4.0 + i as f64 * 0.01, 0.01);
        let s = r.stage();
        assert!(r.view.away && s.open[0] > s.spine - 1.0);
    }
}

#[test]
fn a_page_without_known_panels_shows_as_a_whole() {
    let mut r = ready(9);
    r.hands(Hands::Panels);
    r.run(4.0, 1.0);
    let whole = r.book_place().h;
    assert!(r.view.away && (whole - r.room().h).abs() < 1.0);
    // They come late, after a step back.
    r.turns(false);
    r.run(5.0, 2.0);
    assert!(r.view.page == 8 && (r.book_place().h - whole).abs() < 1.0);
    r.cut(8..9);
    r.run(8.0, 2.0);
    assert!(r.book_place().h > whole * 1.2 && r.panel() == 2);
}

// Going to a page

#[test]
fn a_page_far_away_comes_when_all_of_its_spread_is_there() {
    let mut r = opening(0);
    r.list(20);
    r.run(1.0, 2.0);
    assert_eq!(r.numbers(), "1");
    r.goes(15);
    assert!(r.has_start() && r.start == 15);
    r.run(3.0, 0.5);
    assert!(r.numbers() == "1" && r.has_start());
    // The work asks for the spread of the target.
    let asked = r.asks();
    assert!(asked.contains(&15) && asked.contains(&16), "{asked:?}");
    r.paged(r.id, 1, Some(pic(TALL)));
    r.run(4.0, 0.2);
    r.paged(r.id, 15, Some(pic(TALL)));
    r.run(4.5, 0.2);
    assert!(r.numbers() == "1" && r.has_start());
    r.paged(r.id, 16, Some(pic(TALL)));
    r.run(5.0, 2.0);
    assert!(r.numbers() == "16–17" && !r.has_start());
}

#[test]
fn a_new_way_replaces_the_one_that_waits_and_a_hand_stops_it() {
    let mut r = ready(9);
    r.goes(15);
    r.goes(5);
    assert_eq!(r.start, 5);
    r.run(3.0, 2.0);
    assert_eq!(r.numbers(), "6–7");
    r.goes(15);
    r.turns(true);
    assert!(!r.has_start());
    r.run(5.0, 2.0);
    assert_eq!(r.numbers(), "8–9");
    r.goes(15);
    r.hands(Hands::Down { x: r.w * 0.9, y: 400.0, time: 0.0 });
    assert!(!r.has_start());
    r.hands(Hands::Stop);
    r.run(7.0, 2.0);
    r.goes(19);
    r.run(9.0, 2.0);
    assert_eq!(r.numbers(), "20");
    r.goes(0);
    r.run(12.0, 2.0);
    assert_eq!(r.numbers(), "1");
    // Another page of the same spread changes nothing.
    r.goes(1);
    r.run(15.0, 2.0);
    r.goes(2);
    assert!(!r.has_start() && r.book.leaves.is_empty() && r.numbers() == "2–3");
}

#[test]
fn a_far_page_starts_at_its_first_panel() {
    let mut r = opening(9);
    r.pages(&[TALL; 20]);
    r.cut(9..13);
    r.run(1.0, 2.0);
    r.hands(Hands::Panels);
    r.run(4.0, 1.0);
    r.turns(true);
    r.goes(10);
    assert!(r.view.page == 10 && r.view.panel == 0 && r.numbers() == "11");
    r.run(7.0, 1.0);
    r.goes(16);
    r.run(10.0, 2.0);
    assert!(r.view.page == 16 && r.panel() == 0 && r.numbers() == "17");
}

#[test]
fn the_book_makes_room_for_the_strip_and_never_lies_below_it() {
    let mut r = ready(9);
    let whole = r.book_place();
    r.make_room(true);
    r.run(3.0, 0.1);
    let half = r.book_place();
    assert!(half.h < whole.h);
    r.run(3.1, 1.0);
    let small = r.book_place();
    assert!(small.h < half.h && small.y + small.h <= r.h - FOOT + 0.5);
    // The clock rests after it.
    assert!(!r.step(0.01, 5.0, true));
    r.make_room(false);
    r.run(6.0, 1.0);
    assert_eq!(r.book_place(), whole);
}

#[test]
fn a_ribbon_comes_and_goes_with_its_page() {
    let mut r = ready(9);
    r.flip_mark();
    assert!(r.has_mark() && r.marks.contains(&10));
    r.run(3.0, 1.0);
    let s = r.stage();
    assert!(s.right.unwrap().ribbon == 1.0 && s.left.unwrap().ribbon == 0.0);
    // It rolls with the page.
    r.turns(true);
    r.run(5.0, 0.2);
    assert_eq!(r.stage().leaves[0].on_right.ribbon, 1.0);
    r.run(5.2, 1.0);
    assert!(!r.has_mark());
    r.turns(false);
    r.run(7.0, 2.0);
    r.flip_mark();
    r.run(9.0, 0.05);
    let going = r.stage().right.unwrap().ribbon;
    assert!(!r.has_mark() && going > 0.1 && going < 1.0);
}

// From right to left

#[test]
fn a_book_from_right_to_left_is_a_mirror() {
    let mut r = ready(9);
    let f = r.book_place();
    r.cut(0..20);
    r.flip_direction();
    r.run(3.0, 0.5);
    assert!(r.stage().back && r.numbers() == "10–11" && r.panels_here().is_empty());
    assert_eq!(r.book_place(), f);
    // The left side goes on now.
    r.click(r.w * 0.1, 400.0);
    r.run(4.0, 2.0);
    assert_eq!(r.numbers(), "12–13");
    r.swipes(7.0, 10, 30.0, 0.0, Phase::End);
    r.run(7.1, 2.0);
    assert_eq!(r.numbers(), "14–15");
    // Panels for the other direction are of no use.
    r.paneled(r.id, 13, three(), false);
    assert!(!r.panels.contains_key(&13));
    r.paneled(r.id, 13, three(), true);
    assert!(r.panels.contains_key(&13));
}

// The lens

impl Reader {
    /// Where the point `u` of the book is in the window.
    fn at(&self, u: (f32, f32)) -> (f32, f32) {
        let f = self.book_place();
        (f.x + u.0 * f.w, f.y + u.1 * f.h)
    }

    fn twice(&mut self) {
        self.hands(Hands::ZoomAt { x: self.w * 0.5, y: self.h * 0.5, by: 0.0 });
        self.run(4.0, 2.0);
    }
}

#[test]
fn without_zoom_the_place_is_the_one_of_before_and_the_lens_rests() {
    let mut r = ready(9);
    let before = r.book_place();
    assert!(!r.step(0.01, 9.0, true));
    r.hands(Hands::Near(true));
    r.run(10.0, 2.0);
    assert!((r.lens.at - 1.4).abs() < 0.01 && r.lens.zoomed());
    assert!(r.book_place().w > before.w * 1.3 && (r.book_place().x - r.w * 0.5).abs() < 1.0);
    r.hands(Hands::Whole);
    r.run(20.0, 2.0);
    assert!(r.lens.is_whole() && r.book_place() == before);
    assert!(!r.step(0.01, 30.0, true));
}

#[test]
fn the_point_below_the_pointer_stays_below_it() {
    let mut r = ready(9);
    let f = r.book_place();
    let u = (0.6, 0.3);
    let (px, py) = (f.x + f.w * u.0, f.y + f.h * u.1);
    r.hands(Hands::ZoomAt { x: px, y: py, by: 0.0 });
    assert_eq!(r.lens.goal, 2.0);
    for i in 0..80 {
        r.run(3.0 + i as f64 * 0.02, 0.02);
        let (x, y) = r.at(u);
        assert!((x - px).abs() < 1.0 && (y - py).abs() < 1.0);
    }
    assert_eq!(r.lens.at, 2.0);
}

#[test]
fn the_fingers_pinch_the_page_about_the_pointer_and_give_way_outside() {
    let mut r = ready(9);
    let f = r.book_place();
    let u = (0.6, 0.4);
    let (x, y) = (f.x + f.w * u.0, f.y + f.h * u.1);
    for (by, phase) in [(0.4, Phase::Start), (0.2, Phase::Move)] {
        r.hands(Hands::Pinch { x, y, by, phase });
        let (qx, qy) = r.at(u);
        assert!((qx - x).abs() < 1.0 && (qy - y).abs() < 1.0);
    }
    r.hands(Hands::Pinch { x, y, by: 0.0, phase: Phase::End });
    r.run(4.0, 2.0);
    assert!(r.lens.at > 1.5 && !r.lens.closes);
    // Above the most it goes only a little, and comes back to the most.
    let most = r.max_near();
    for i in 0..6 {
        r.hands(Hands::Pinch { x: 500.0, y: 400.0, by: 0.5, phase: if i == 0 { Phase::Start } else { Phase::Move } });
    }
    assert!(r.lens.at > most && r.lens.at < most * 2.5);
    r.hands(Hands::Pinch { x: 500.0, y: 400.0, by: 0.0, phase: Phase::End });
    r.run(13.0, 2.0);
    assert_eq!(r.lens.at, most);
    // Fingers that come all the way from there stop at the whole book.
    for i in 0..14 {
        r.hands(Hands::Pinch { x, y, by: -0.3, phase: if i == 0 { Phase::Start } else { Phase::Move } });
    }
    assert!(r.lens.at < 0.86);
    r.hands(Hands::Pinch { x, y, by: 0.0, phase: Phase::End });
    assert!(!r.lens.closes);
    r.run(7.0, 2.0);
    // Below the whole book it goes only a little, and comes back.
    r.hands(Hands::Pinch { x, y, by: -0.3, phase: Phase::Start });
    assert!(r.lens.at < 1.0 && r.lens.at > 0.86);
    r.hands(Hands::Pinch { x, y, by: 0.0, phase: Phase::End });
    r.run(10.0, 2.0);
    assert!(r.lens.is_whole() && !r.lens.closes && r.book_place() == f);
    // Fingers that go on put the book away.
    for i in 0..6 {
        r.hands(Hands::Pinch { x, y, by: -0.3, phase: if i == 0 { Phase::Start } else { Phase::Move } });
    }
    r.hands(Hands::Pinch { x, y, by: 0.0, phase: Phase::End });
    assert!(r.lens.closes);
}

#[test]
fn the_zoomed_page_never_leaves_its_limits() {
    let mut r = ready(9);
    let inside = |r: &Reader| {
        let f = r.book_place();
        assert!(f.x - f.w <= 0.01 && f.x + f.w >= r.w - 0.01);
        assert!(f.y <= r.top + 0.01 && f.y + f.h >= r.h - 0.01);
    };
    r.hands(Hands::ZoomAt { x: 100.0, y: 700.0, by: 0.0 });
    r.run(4.0, 2.0);
    inside(&r);
    // A drag far over the side stays at the limit.
    r.hands(Hands::Down { x: 600.0, y: 400.0, time: 0.0 });
    r.hands(Hands::Move { x: 2000.0, y: -1000.0, time: 0.1 });
    r.run(6.5, 0.3);
    r.hands(Hands::Up { time: 0.1 });
    // It does not swing over the limit at any time.
    for i in 0..60 {
        r.run(7.0 + i as f64 * 0.01, 0.01);
        inside(&r);
    }
    // One page is smaller than the window in width at 2x, and lies in the middle there.
    r.hands(Hands::Whole);
    r.run(9.0, 1.0);
    r.hands(Hands::Single);
    r.run(11.0, 1.0);
    r.hands(Hands::ZoomAt { x: r.w * 0.2, y: r.h * 0.5, by: 0.0 });
    r.run(12.0, 2.0);
    let q = r.book_place();
    assert!(q.w < r.w && (q.x + q.w * 0.5 - r.w * 0.5).abs() < 1.0);
    assert!(q.y <= r.top + 0.01 && q.y + q.h >= r.h - 0.01);
}

#[test]
fn a_drag_and_two_fingers_move_the_zoomed_page_and_take_no_page() {
    let mut r = ready(9);
    r.twice();
    let a = r.book_place();
    r.hands(Hands::Down { x: 700.0, y: 400.0, time: 0.0 });
    r.hands(Hands::Move { x: 650.0, y: 430.0, time: 0.05 });
    let b = r.book_place();
    r.hands(Hands::Up { time: 0.06 });
    r.run(7.0, 1.0);
    // The page goes with the hand and stays where it lets it go, also after a fast drag.
    assert!(!r.book.is_held() && r.book_place() == b);
    assert!((b.x - a.x + 50.0).abs() < 0.01 && (b.y - a.y - 30.0).abs() < 0.01);
    // Two fingers go in both directions and macOS keeps them going.
    r.swipes(9.0, 10, -12.0, 9.0, Phase::End);
    let c = r.book_place();
    assert!(c.x < b.x && c.y > b.y);
    r.hands(Hands::Swipe { dx: -20.0, dy: 0.0, phase: Phase::Move, time: 9.12, momentum: true });
    assert!(r.book_place().x < c.x);
    r.hands(Hands::Swipe { dx: 0.0, dy: 0.0, phase: Phase::End, time: 9.14, momentum: true });
    r.run(11.0, 1.0);
    assert!(r.numbers() == "10–11" && r.book.leaves.is_empty());
    // Without zoom, what macOS adds turns no page.
    r.hands(Hands::Whole);
    r.run(12.0, 1.0);
    for i in 0..10 {
        r.hands(Hands::Swipe { dx: -40.0, dy: 0.0, phase: Phase::Move, time: 13.0 + i as f64 * 0.008, momentum: true });
    }
    r.run(13.2, 1.0);
    assert_eq!(r.numbers(), "10–11");
}

#[test]
fn a_double_click_goes_back_and_clicks_turn_the_pages_again() {
    let mut r = ready(9);
    r.twice();
    // A click that does not move does nothing, and does not turn the page.
    r.hands(Hands::Down { x: 800.0, y: 400.0, time: 3.0 });
    r.hands(Hands::Up { time: 3.05 });
    r.run(6.5, 0.5);
    assert!(r.numbers() == "10–11" && r.lens.zoomed());
    // The second press near the first goes back to the whole book.
    r.hands(Hands::Down { x: 802.0, y: 401.0, time: 3.1 });
    r.hands(Hands::Up { time: 3.15 });
    r.run(7.0, 2.0);
    assert!(r.lens.is_whole() && r.numbers() == "10–11");
    r.hands(Hands::Down { x: r.w * 0.8, y: 400.0, time: 5.0 });
    r.hands(Hands::Up { time: 5.05 });
    r.run(10.0, 2.0);
    assert_eq!(r.numbers(), "12–13");
}

#[test]
fn next_goes_down_the_page_first_and_then_to_the_next_one() {
    let mut r = ready(9);
    r.twice();
    let spread = r.book.spread();
    let a = r.book_place();
    r.turns(true);
    r.run(6.0, 1.0);
    let b = r.book_place();
    assert!(r.book.spread() == spread && b.y < a.y);
    // Then to the top of the right side, and down there.
    r.turns(true);
    r.run(7.0, 1.0);
    let c = r.book_place();
    assert!(r.book.spread() == spread && c.x < b.x && c.y > b.y);
    // At the end of the page the next turn goes to the next pages, at the upper reading corner, with
    // the same zoom.
    let mut steps = 0;
    while r.book.spread() == spread && steps < 6 {
        r.turns(true);
        r.run(8.0 + steps as f64 * 2.0, 2.0);
        steps += 1;
    }
    assert!((steps == 2 || steps == 3) && r.book.spread() == spread + 1 && r.lens.at == 2.0);
    let d = r.book_place();
    assert!((d.y - r.top).abs() < 1.0 && (d.x - d.w).abs() < 1.0);
    // Previous goes to the page before at its lower corner, and then up it.
    r.turns(false);
    r.run(21.0, 2.0);
    let e = r.book_place();
    assert!(r.book.spread() == spread && (e.y + e.h - r.h).abs() < 1.0);
    r.turns(false);
    r.run(24.0, 1.0);
    assert!(r.book.spread() == spread && r.book_place().y > e.y);
}

#[test]
fn other_ways_go_back_to_the_whole_book_first() {
    let mut r = ready(9);
    r.twice();
    r.hands(Hands::Panels);
    assert!(!r.lens.is_whole() && !r.view.on);
    r.run(6.0, 2.0);
    assert!(r.lens.is_whole() && r.view.on);
    r.hands(Hands::Panels);
    r.run(8.0, 2.0);
    r.twice();
    r.goes(15);
    assert!(!r.lens.is_whole() && r.numbers() == "10–11");
    r.run(10.0, 2.0);
    assert!(r.lens.is_whole() && r.numbers() == "16–17");
    r.twice();
    r.hands(Hands::End { last: true, time: 0.0 });
    r.run(12.0, 2.0);
    assert!(r.lens.is_whole() && r.numbers() == "20");
    r.twice();
    r.hands(Hands::Single);
    r.run(14.0, 2.0);
    assert!(r.lens.is_whole() && r.single);
    r.twice();
    assert!(r.back_to_whole());
    r.run(16.0, 2.0);
    assert!(r.lens.is_whole());
    // A close from a zoomed book goes back and home in one movement.
    r.twice();
    r.close(Some(HOME));
    r.run(18.0, 0.54);
    let f = r.book_place();
    assert!(r.show == Stand::On && (f.x - HOME.x).abs() < 6.0 && (f.w - HOME.w).abs() < 6.0, "{f:?}");
    r.run(19.0, 1.0);
    assert_eq!(r.show, Stand::Off);
}

#[test]
fn a_pinch_lets_the_held_page_go() {
    let mut r = ready(9);
    r.hands(Hands::Swipe { dx: -4.0, dy: 0.0, phase: Phase::Start, time: 4.0, momentum: false });
    r.hands(Hands::Swipe { dx: -60.0, dy: 0.0, phase: Phase::Move, time: 4.01, momentum: false });
    assert!(r.book.is_held());
    r.hands(Hands::Pinch { x: 500.0, y: 400.0, by: 0.0, phase: Phase::Start });
    assert!(!r.book.is_held());
    r.hands(Hands::Pinch { x: 500.0, y: 400.0, by: 0.05, phase: Phase::Move });
    r.hands(Hands::Pinch { x: 500.0, y: 400.0, by: 0.0, phase: Phase::End });
    r.run(5.0, 2.0);
    assert!(r.lens.is_whole());
}

#[test]
fn a_new_window_size_keeps_the_zoomed_pages_inside() {
    let mut r = ready(9);
    r.hands(Hands::ZoomAt { x: r.w, y: r.h, by: 0.0 });
    r.run(4.0, 2.0);
    (r.w, r.h) = (700.0, 500.0);
    r.fit_lens();
    let f = r.book_place();
    assert!(r.lens.is_still() && f.x + f.w >= r.w - 1.0 && f.y + f.h >= r.h - 1.0);
}
