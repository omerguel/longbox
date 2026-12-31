//! Draws the app's icon: `cargo run --example icon -- out.png`.

use coffee::*;
use longbox::{book, texture};

struct Icon;

impl View for Icon {
    fn render(&mut self, _: &mut Cx) -> Node {
        let tex = texture::Textures::new(246.0);
        // Halftone, heavier toward the bottom.
        let dots = canvas(|c, r| {
            c.rect(r, rgb(0xf2c230));
            for row in 0..24 {
                for col in 0..18 {
                    let x = r.x + (col as f32 + if row % 2 == 0 { 0.0 } else { 0.5 }) * 26.0;
                    c.circle(pt(x, r.y + row as f32 * 26.0 + 6.0), 1.0 + 0.52 * row as f32, rgb(0xd8402a));
                }
            }
        });
        let back = canvas(move |c, b| {
            let black = |a: f32| Color::BLACK.alpha(a);
            let k = 3.4;
            // The tiles are scaled up so the grain reads at Dock size.
            let wood = |c: &mut Canvas, p: &Pixels, r: Rect, y: f32| c.image(p, Rect::new(200.0, y, r.w / k * 2.0, r.h / k * 2.0), r);
            wood(c, &tex.wall, b, 0.0);
            c.rect_gradient(b, 0.0, &Gradient::radial(&[(0.0, Color::WHITE.alpha(0.16)), (0.6, black(0.0)), (1.0, black(0.55))]).center(0.5, 0.4));
            let shelf = Rect::new(b.x, b.y + b.h - 150.0, b.w, 150.0);
            wood(c, &tex.plank, Rect::new(shelf.x, shelf.y - 44.0, shelf.w, 44.0), 0.0);
            c.rect(Rect::new(shelf.x, shelf.y - 44.0, shelf.w, 44.0), black(0.42));
            wood(c, &tex.plank, Rect::new(shelf.x, shelf.y, shelf.w, 108.0), 0.0);
            wood(c, &tex.plank, Rect::new(shelf.x, shelf.y + 108.0, shelf.w, 42.0), 0.0);
            c.rect(Rect::new(shelf.x, shelf.y, shelf.w, 5.0), Color::WHITE.alpha(0.4));
            c.rect_gradient(shelf, 0.0, &Gradient::linear(180.0, &[(0.0, black(0.0)), (1.0, black(0.4))]));

            let r = Rect::new(b.x + 206.0, b.y + 74.0, 412.0, 584.0);
            for i in (1..=14).rev() {
                let d = i as f32 * 4.0;
                c.rounded(Rect::new(r.x - d, r.y - d + 16.0, r.w + d * 2.0, r.h + d * 1.4), d, black(0.05));
            }
        });
        let front = canvas(|c, b| {
            let r = Rect::new(b.x + 206.0, b.y + 74.0, 412.0, 584.0);
            let o = pt(r.x + r.w / 2.0 + 6.0, r.y + r.h * 0.47);
            let burst = |grow: f32| -> Vec<Point> {
                (0..26)
                    .map(|i| {
                        let a = i as f32 / 26.0 * std::f32::consts::TAU - 0.3;
                        let d = if i % 2 == 0 { 178.0 + 14.0 * (i as f32 * 1.7).sin() } else { 112.0 } + grow;
                        pt(o.x + a.cos() * d, o.y + a.sin() * d * 0.92)
                    })
                    .collect()
            };
            c.polygon(&burst(15.0), rgb(0x17181b));
            c.polygon(&burst(0.0), Color::WHITE);
            c.rounded(Rect::new(o.x - 17.0, o.y - 74.0, 34.0, 92.0), 9.0, rgb(0x17181b));
            c.rounded(Rect::new(o.x - 17.0, o.y + 36.0, 34.0, 34.0), 9.0, rgb(0x17181b));
            book::spine(c, r);
            c.rect(Rect::new(r.x, r.y, r.w, 3.0), Color::WHITE.alpha(0.5));
        });
        let cover = stack().absolute().left(206).top(74).w(412).h(584).clip().child(dots.absolute().inset(0));
        let art = stack().absolute().inset(100).rounded(185).clip();
        stack().size_full().child(art.child(back.absolute().inset(0)).child(cover).child(front.absolute().inset(0)))
    }
}

fn main() {
    let out = std::env::args().nth(1).expect("a path for the PNG");
    run_test(
        |cx| {
            let icon = cx.new(Icon);
            cx.window(Window::new("icon").size(1024, 1024).borderless().transparent(), icon);
        },
        move |cx| {
            let w = cx.windows()[0];
            println!("{:?}", cx.driver(w).command(&format!("shot {out}")));
        },
    )
}
