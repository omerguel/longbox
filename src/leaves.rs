//! The sides of the leaves of a book, and which page of the comic each one shows.

/// The part of a page that a side shows. A picture over two pages goes on two sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    Whole,
    Left,
    Right,
}

/// One side of a leaf. A side without a page is empty paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Face {
    pub page: Option<usize>,
    pub part: Part,
}

impl Face {
    fn of(page: usize, part: Part) -> Face {
        Face { page: Some(page), part }
    }
}

/// The size of a picture in pixels. It is 0 when the picture cannot be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub w: u32,
    pub h: u32,
}

impl Size {
    pub fn is_wide(self) -> bool {
        self.w > self.h
    }
}

/// The sides of a book in reading order. Side 0 is the front cover. After it, a side with an odd
/// number is on the left and the next one is on the right of the same spread. An empty side does not
/// move the first `keep` sides.
pub fn faces(pages: &[Size], keep: usize) -> Vec<Face> {
    let mut out: Vec<Face> = Vec::new();
    let mut split = false;
    for (i, page) in pages.iter().enumerate() {
        if !page.is_wide() {
            out.push(Face::of(i, Part::Whole));
            continue;
        }
        if i == 0 {
            // The picture goes around the book: its left half is the back cover.
            out.push(Face::of(0, Part::Right));
            continue;
        }
        // The left half must be on the left. An empty side corrects this, first inside the front cover.
        if out.len() % 2 == 0 {
            if split || keep > 1 { out.push(Face::default()) } else { out.insert(1, Face::default()) }
        }
        split = true;
        out.push(Face::of(i, Part::Left));
        out.push(Face::of(i, Part::Right));
    }
    if pages.first().is_some_and(|p| p.is_wide()) {
        if out.len() % 2 == 0 {
            out.push(Face::default());
        }
        out.push(Face::of(0, Part::Left));
    }
    out
}

/// Each page as one side, for a display of one page.
pub fn single_faces(pages: &[Size]) -> Vec<Face> {
    (0..pages.len()).map(|i| Face::of(i, Part::Whole)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TALL: Size = Size { w: 2, h: 3 };
    const WIDE: Size = Size { w: 4, h: 3 };

    /// The sides as text: `-` is an empty one.
    fn shown(pages: &[Size], keep: usize) -> String {
        let one = |f: &Face| {
            let n = f.page.map_or("-".into(), |p| p.to_string());
            n + match f.part {
                Part::Whole => "",
                Part::Left => "l",
                Part::Right => "r",
            }
        };
        faces(pages, keep).iter().map(one).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_wide_picture_is_on_the_two_sides_of_one_spread() {
        assert_eq!(shown(&[TALL, TALL, TALL, TALL], 1), "0 1 2 3");
        assert_eq!(shown(&[TALL, WIDE, TALL], 1), "0 1l 1r 2");
        assert_eq!(shown(&[TALL, TALL, TALL, WIDE, TALL], 1), "0 1 2 3l 3r 4");
        // The first empty side is inside the cover, a later one stands before the picture.
        assert_eq!(shown(&[TALL, TALL, WIDE, TALL, WIDE], 1), "0 - 1 2l 2r 3 - 4l 4r");
    }

    #[test]
    fn a_wide_cover_goes_around_the_book() {
        assert_eq!(shown(&[WIDE, TALL, TALL], 1), "0r 1 2 0l");
        assert_eq!(shown(&[WIDE, TALL], 1), "0r 1 - 0l");
        assert_eq!(shown(&[], 1), "");
    }

    #[test]
    fn the_sides_that_show_stay_where_they_are() {
        assert_eq!(shown(&[TALL, TALL, WIDE, TALL], 1), "0 - 1 2l 2r 3");
        assert_eq!(shown(&[TALL, TALL, TALL, TALL, WIDE, TALL], 3), "0 1 2 3 - 4l 4r 5");
    }
}
