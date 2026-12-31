//! The covers of the shelf. Their small pictures stay on the disk, so the shelf is full at once when
//! the app starts.

use crate::archive::Archive;
use crate::leaves::Size;
use crate::picture::{Kind, Picture, pack, put};
use crate::press::{Gpu, Texture, paper_of};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The height of a cover on the disk, in pixels.
const HIGH: u32 = 1080;
/// How many covers stay on the disk.
const MOST: usize = 1500;
const MAGIC: &[u8; 4] = b"LBX2";

/// A cover, ready to show.
#[derive(Clone, Debug, Default)]
pub struct Cover {
    pub texture: Option<Texture>,
    /// The size of the whole page.
    pub size: Size,
    pub paper: u32,
    /// How many pages the comic has.
    pub pages: usize,
}

pub fn dir() -> PathBuf {
    match std::env::var_os("LONGBOX_DIR") {
        Some(d) => PathBuf::from(d).join("covers"),
        None => PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into())).join("Library/Caches/Longbox/covers"),
    }
}

/// The name of a comic on the disk. Another file in its place has another name.
fn name_of(path: &Path) -> Option<String> {
    let about = std::fs::metadata(path).ok()?;
    let time = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let mut h = DefaultHasher::new();
    (path, about.len(), time.as_nanos()).hash(&mut h);
    Some(format!("{:016x}.cover", h.finish()))
}

/// The small picture of a comic: the numbers of its page, and the bytes of a JPEG.
struct Kept {
    pages: u32,
    size: Size,
    paper: u32,
    bytes: Vec<u8>,
}

impl Kept {
    fn read(file: &Path) -> Option<Kept> {
        let mut b = std::fs::read(file).ok()?;
        if b.len() < 20 || !b.starts_with(MAGIC) {
            return None;
        }
        let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let (pages, w, h, paper) = (n(4), n(8), n(12), n(16));
        Some(Kept { pages, size: Size { w, h }, paper, bytes: b.split_off(20) })
    }

    fn write(&self, file: &Path) -> std::io::Result<()> {
        let mut out = MAGIC.to_vec();
        for n in [self.pages, self.size.w, self.size.h, self.paper] {
            out.extend(n.to_le_bytes());
        }
        out.extend(&self.bytes);
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new("/")))?;
        put(file, &out)
    }

    /// Reads the cover from the comic itself.
    fn make(path: &Path) -> Option<Kept> {
        let a = Archive::open(path)?;
        let (bytes, size) = a.cover()?;
        let longest = if size.is_wide() { (HIGH as f32 * size.w as f32 / size.h as f32) as u32 } else { HIGH };
        let small = Picture::read(&bytes, longest)?;
        let px = small.pixels()?;
        let paper = paper_of(&px, small.size.w as usize, small.size.h as usize);
        Some(Kept { pages: a.count() as u32, size, paper, bytes: pack(&px, small.size, Kind::Jpeg)? })
    }

    fn cover(self, gpu: Option<&Gpu>, high: f32) -> Cover {
        let texture = gpu.and_then(|g| {
            let form = self.size.w as f32 / self.size.h.max(1) as f32;
            let longest = (high * form.max(1.0)).ceil() as u32;
            let p = Picture::read(&self.bytes, longest)?;
            g.keep(&p.pixels()?, p.size.w, p.size.h)
        });
        Cover { texture, size: self.size, paper: self.paper, pages: self.pages as usize }
    }
}

/// The cover of a comic, when its small picture is on the disk already.
pub fn kept(path: &Path, dir: &Path, gpu: Option<&Gpu>, high: f32) -> Option<Cover> {
    Some(Kept::read(&dir.join(name_of(path)?))?.cover(gpu, high))
}

/// The cover of a comic, about `high` pixels high. None when the comic has none.
pub fn load(path: &Path, dir: &Path, gpu: Option<&Gpu>, high: f32) -> Option<Cover> {
    let file = dir.join(name_of(path)?);
    let kept = Kept::read(&file).or_else(|| {
        let k = Kept::make(path)?;
        if let Err(e) = k.write(&file) {
            eprintln!("the cover is not kept: {e}");
        }
        Some(k)
    })?;
    Some(kept.cover(gpu, high))
}

/// Takes the oldest covers from the disk when there are too many.
pub fn trim(dir: &Path) {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<(SystemTime, PathBuf)> = all.filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).filter(|(_, p)| p.extension().is_some_and(|e| e == "cover")).collect();
    if all.len() > MOST {
        all.sort();
        for (_, p) in &all[..all.len() - MOST] {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_stays_on_the_disk() {
        let dir = std::env::temp_dir().join(format!("longbox-covers-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        let size = Size { w: 90, h: 130 };
        for i in 1..=3 {
            let bytes = pack(&[40u8, 90, 200, 255].repeat(90 * 130), size, Kind::Png).unwrap();
            std::fs::write(dir.join(format!("in/{i}.png")), bytes).unwrap();
        }
        let zip = |to: &str| assert!(std::process::Command::new("/usr/bin/zip").args(["-qr", to, "in"]).current_dir(&dir).status().unwrap().success());
        zip("a.cbz");
        let comic = dir.join("a.cbz");
        let c = load(&comic, &dir, None, 200.0).unwrap();
        assert_eq!((c.size, c.pages), (size, 3));
        assert!((c.paper >> 16).abs_diff(200) < 4 && (c.paper & 0xff).abs_diff(40) < 4);
        // Now it comes from the disk: the bytes there tell it.
        let file = dir.join(name_of(&comic).unwrap());
        let mut kept = Kept::read(&file).unwrap();
        kept.pages = 7;
        kept.write(&file).unwrap();
        assert_eq!(load(&comic, &dir, None, 200.0).unwrap().pages, 7);
        // Another file in its place is another comic, and damaged bytes are made again.
        std::fs::remove_file(dir.join("in/3.png")).unwrap();
        std::fs::remove_file(&comic).unwrap();
        zip("a.cbz");
        assert_eq!(load(&comic, &dir, None, 200.0).unwrap().pages, 2);
        std::fs::write(dir.join(name_of(&comic).unwrap()), b"LBX1").unwrap();
        assert_eq!(load(&comic, &dir, None, 200.0).unwrap().pages, 2);
        assert!(load(&dir.join("none.cbz"), &dir, None, 200.0).is_none());
        trim(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
