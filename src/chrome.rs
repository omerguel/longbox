//! The toolbar and the controls on it.

use crate::app::App;
use crate::texture;
use coffee::*;

pub const TOOLBAR: f32 = 62.0;
const FONT: &str = "Lucida Grande";
const INK: u32 = 0x2b2d31;
const LCD_INK: u32 = 0x2c301f;

pub fn label(s: impl std::fmt::Display, size: f32) -> Node {
    text(s).font(Font::family(FONT)).size(size).color(rgb(INK))
}

/// Dark text pressed into a light surface.
fn embossed(s: &str, size: f32) -> Node {
    stack()
        .child(label(s, size).color(rgba(0xffffffa6)).offset(0.0, 1.0).ax_hidden())
        .child(label(s, size))
}

fn vertical(stops: &[(f32, Color)]) -> Gradient {
    Gradient::linear(180.0, stops)
}

/// A textured push button. `on` keeps it pressed in.
pub fn control(content: Node, on: bool) -> Node {
    let up = vertical(&[(0.0, rgb(0xfbfbfc)), (0.5, rgb(0xe6e6e8)), (1.0, rgb(0xcdced1))]);
    let down = vertical(&[(0.0, rgb(0x8b8d92)), (0.18, rgb(0xa3a5aa)), (1.0, rgb(0xb6b8bc))]);
    let pressed = down.clone();
    button(content)
        .h(25)
        .items_center()
        .justify_center()
        .rounded(5)
        .border(1.0, rgba(0x00000073))
        .shadow(Shadow { x: 0.0, y: 1.0, blur: 0.0, spread: 0.0, color: rgba(0xffffff73) })
        .bg_gradient(if on { down } else { up })
        .hover(|n| n)
        .active(move |n| n.bg_gradient(pressed.clone()))
}

/// A page, or two side by side.
fn pages_glyph(n: usize) -> Node {
    canvas(move |c, b| {
        let w = 8.0;
        let x = b.x + (b.w - w * n as f32 + (n as f32 - 1.0)) / 2.0;
        for i in 0..n {
            c.stroke_rect(Rect::new(x + i as f32 * (w - 1.0), b.y, w, b.h), 0.0, 1.0, rgb(INK));
        }
    })
    .w(18)
    .h(11)
}

pub fn ribbon(c: &mut Canvas, b: Rect, color: Color) {
    let notch = b.w * 0.42;
    c.polygon(
        &[
            pt(b.x, b.y),
            pt(b.x + b.w, b.y),
            pt(b.x + b.w, b.y + b.h),
            pt(b.x + b.w / 2.0, b.y + b.h - notch),
            pt(b.x, b.y + b.h),
        ],
        color,
    );
}

/// The gel button.
pub fn aqua(title: &str) -> Node {
    button(
        stack().child(label(title, 13.0).color(rgba(0xffffff80)).offset(0.0, 1.0).ax_hidden()).child(label(title, 13.0).color(rgb(0x07182e))),
    )
    .h(30)
    .px(20)
    .items_center()
    .justify_center()
    .rounded_full()
    .border(1.0, rgb(0x2a4f86))
    .shadow(Shadow { x: 0.0, y: 2.0, blur: 5.0, spread: 0.0, color: rgba(0x00000080) })
    .bg_gradient(vertical(&[(0.0, rgb(0xd3e8fb)), (0.48, rgb(0x86bdf0)), (0.5, rgb(0x5ea4e8)), (1.0, rgb(0xb2e2fd))]))
    .hover(|n| n)
    .active(|n| n.bg_gradient(vertical(&[(0.0, rgb(0x9fc4ea)), (0.48, rgb(0x4f8fd6)), (0.5, rgb(0x2f74c4)), (1.0, rgb(0x7fc0f0))])))
}

/// A line of shade under a top edge, as if the surface were set in.
fn inset(h: f32, strength: f32) -> Node {
    col()
        .absolute()
        .top(0)
        .left(0)
        .right(0)
        .h(h)
        .bg_gradient(vertical(&[(0.0, Color::BLACK.alpha(strength)), (1.0, Color::TRANSPARENT)]))
        .passthrough()
}

impl App {
    pub fn toolbar(&self, cx: &mut Cx) -> Node {
        let key = cx.is_key_window() || cx.is_headless();
        let brushed = self.tex.brushed.clone();
        let metal = canvas(move |c, b| {
            let (top, bottom) = if key { (0xdadbdd, 0xa6a8ac) } else { (0xededee, 0xd2d3d5) };
            c.rect_gradient(b, 0.0, &vertical(&[(0.0, rgb(top)), (1.0, rgb(bottom))]));
            texture::fill(c, &brushed, b, 0.0, 0.0);
            c.rect(Rect::new(b.x, b.y, b.w, 1.0), rgba(0xffffffb0));
            c.rect(Rect::new(b.x, b.y + b.h - 1.0, b.w, 1.0), rgb(if key { 0x4b4d51 } else { 0x8d8f93 }));
        });
        let inset_left = if cx.is_full_screen() { 16.0 } else { 88.0 };
        stack()
            .absolute()
            .top(0)
            .left(0)
            .right(0)
            .h(TOOLBAR)
            .titlebar_drag()
            .opaque()
            .child(metal.absolute().inset(0))
            .child(
                row()
                    .size_full()
                    .items_center()
                    .pl(inset_left)
                    .pr(16)
                    .gap(16)
                    // The sides are equally wide, less the traffic lights, so the display sits in the middle.
                    .child(row().w(226.0 - inset_left).shrink(0.0).items_center().child(self.leading()))
                    .child(row().grow().justify_center().child(self.lcd()))
                    .child(row().w(210).shrink(0.0).items_center().justify_end().child(self.trailing())),
            )
    }

    fn leading(&self) -> Node {
        if self.reader.is_some() {
            return control(embossed("Library", 11.5), false).px(12).on_click(|this: &mut App, _, cx| this.close(cx));
        }
        control(symbol("plus").size(12).weight(700).color(rgb(INK)), false)
            .w(34)
            .label("Add Comics")
            .tooltip("Add Comics")
            .on_click(|this: &mut App, _, cx| this.pick(cx))
    }

    fn trailing(&self) -> Node {
        if self.reader.is_none() {
            return self.search();
        }
        let single = self.store.single;
        let marked = self.marked();
        row()
            .gap(12)
            .items_center()
            .child(
                row()
                    .child(
                        control(pages_glyph(1), single)
                            .w(34)
                            .corners(5.0, 0.0, 0.0, 5.0)
                            .label("Single Page")
                            .tooltip("Single Page")
                            .on_click(|this: &mut App, _, cx| this.set_single(true, cx)),
                    )
                    .child(
                        control(pages_glyph(2), !single)
                            .w(34)
                            .ml(-1)
                            .corners(0.0, 5.0, 5.0, 0.0)
                            .label("Two Pages")
                            .tooltip("Two Pages")
                            .on_click(|this: &mut App, _, cx| this.set_single(false, cx)),
                    ),
            )
            .child(
                control(
                    canvas(move |c, b| ribbon(c, b, if marked { rgb(0xb3211d) } else { rgb(INK) })).w(8).h(13),
                    false,
                )
                .w(34)
                .label("Bookmark")
                .tooltip("Bookmark")
                .on_click(|this: &mut App, _, cx| this.toggle_mark(cx)),
            )
    }

    fn search(&self) -> Node {
        let clear = (!self.query.is_empty()).then(|| {
            button(symbol("xmark.circle.fill").size(12).color(rgb(0x8d9095)))
                .hover(|n| n)
                .label("Clear")
                .on_click(|this: &mut App, _, cx| this.set_query(String::new(), cx))
        });
        stack()
            .w(190)
            .h(24)
            .rounded_full()
            .clip()
            .bg(Color::WHITE)
            .border(1.0, rgba(0x0000008c))
            .child(inset(6.0, 0.20))
            .child(
                row()
                    .size_full()
                    .px(8)
                    .gap(5)
                    .items_center()
                    .child(symbol("magnifyingglass").size(11).weight(600).color(rgb(0x6d7075)))
                    .child(
                        input(&self.query)
                            .key("search")
                            .grow()
                            .font(Font::family(FONT))
                            .size(11.5)
                            .color(rgb(0x1a1b1d))
                            .label("Search")
                            .on_change(|this: &mut App, e, cx| this.set_query(e.text.to_string(), cx))
                            .on_key("enter", |this: &mut App, _, cx| this.open_selected(cx))
                            .on_key("down", |this: &mut App, _, cx| {
                                cx.blur();
                                this.select(0, cx);
                            })
                            .on_key("escape", |this: &mut App, _, cx| {
                                this.set_query(String::new(), cx);
                                cx.blur();
                            }),
                    )
                    .child(clear),
            )
    }

    /// The display in the middle: what's on the shelf, or where you are in the book.
    fn lcd(&self) -> Node {
        let content = if self.reader.is_some() { self.lcd_reader() } else { self.lcd_library() };
        stack()
            .key("lcd")
            .w_full()
            .max_w(440)
            .h(44)
            .rounded(6)
            .clip()
            .bg_gradient(vertical(&[(0.0, rgb(0xf0f2df)), (0.5, rgb(0xe4e8cd)), (0.5, rgb(0xdbe0c0)), (1.0, rgb(0xe6eacf))]))
            .border(1.0, rgba(0x00000094))
            .opaque()
            .child(content)
            .child(inset(7.0, 0.26))
    }

    fn lcd_library(&self) -> Node {
        let line = match &self.hover {
            Some(path) => self.comics.iter().find(|c| c.path == *path).map(|c| c.title.clone()),
            None => None,
        };
        let line = line.unwrap_or_else(|| match self.shown.len() {
            _ if !self.scanned => String::new(),
            0 if !self.query.is_empty() => "Not found".into(),
            0 => "Longbox".into(),
            1 => "1 comic".into(),
            n => format!("{n} comics"),
        });
        row().size_full().px(14).items_center().justify_center().child(label(line, 12.5).color(rgb(LCD_INK)).truncate())
    }

    fn lcd_reader(&self) -> Node {
        let Some(r) = &self.reader else { return col() };
        let count = r.pages.len();
        let small = |s: String| label(s, 10.0).color(rgb(LCD_INK)).font(Font::family(FONT).tabular());
        let here = r.spreads.get(r.at).map(|s| match (s.first() + 1, s.last() + 1) {
            (a, b) if a == b => a.to_string(),
            (a, b) => format!("{a}–{b}"),
        });
        let span = count.saturating_sub(1).max(1) as f32;
        let at = if r.at + 1 >= r.spreads.len() && count > 1 { 1.0 } else { r.page() as f32 / span };
        let marks: Vec<f32> =
            self.store.records.get(&r.path).map(|s| s.marks.iter().map(|&m| (m as f32 / span).min(1.0)).collect()).unwrap_or_default();
        let track = canvas(move |c, b| {
            let ink = rgb(LCD_INK);
            let bar = Rect::new(b.x + 4.0, b.y + b.h / 2.0 - 3.0, b.w - 8.0, 6.0);
            c.rounded(Rect::new(bar.x, bar.y, bar.w * at, bar.h), 0.0, ink.alpha(0.30));
            c.stroke_rect(bar, 0.0, 1.0, ink.alpha(0.75));
            for m in &marks {
                c.rect(Rect::new(bar.x + bar.w * m - 1.0, bar.y, 2.0, bar.h), rgb(0xb3211d));
            }
            let (x, y) = (bar.x + bar.w * at, b.y + b.h / 2.0);
            c.polygon(&[pt(x, y - 5.5), pt(x + 5.5, y), pt(x, y + 5.5), pt(x - 5.5, y)], ink);
        })
        .key("track")
        .grow()
        .h(16)
        .ax(Role::Slider)
        .label("Page")
        .ax_value(r.page() + 1)
        .on_adjust(|this: &mut App, e, cx| this.turn(e.value as i32, cx))
        .on_drag(|this: &mut App, e, cx| {
            if let Some(b) = cx.anchor("track") {
                this.scrub((e.pos.x - 4.0) / (b.w - 8.0).max(1.0), cx);
            }
        });
        let bottom = here.map(|here| {
            row()
                .w_full()
                .items_center()
                .gap(6)
                .child(row().w(44).shrink(0.0).justify_end().child(small(here)))
                .child(track)
                .child(row().w(44).shrink(0.0).child(small(count.to_string())))
        });
        col()
            .size_full()
            .px(8)
            .pt(4)
            .gap(1)
            .items_center()
            .justify_center()
            .child(label(&r.title, 11.5).color(rgb(LCD_INK)).truncate())
            .child(bottom)
    }
}
