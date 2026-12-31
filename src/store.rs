//! What the library remembers: where comics are, and how far each one has been read.

use crate::archive::natural;
use crate::picture::put;
use coffee::json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq)]
pub struct Comic {
    pub path: PathBuf,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub page: usize,
    /// How far that is, from 0 to 1.
    pub part: f32,
    pub read: bool,
    pub marks: BTreeSet<usize>,
    /// Whether its pages go from right to left.
    pub back: bool,
}

impl Record {
    pub fn is_started(&self) -> bool {
        self.page > 0 && !self.read
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Store {
    pub sources: Vec<PathBuf>,
    pub hidden: BTreeSet<PathBuf>,
    pub records: BTreeMap<PathBuf, Record>,
    /// The comics that the last scan has found, so that they show at once the next time.
    pub shelf: Vec<PathBuf>,
    pub single: bool,
    /// Whether the reader goes from panel to panel.
    pub panels: bool,
    /// Whether the strip of pages stays.
    pub strip: bool,
    /// Whether each comic stands on its own, and not in the pile of its series.
    pub loose: bool,
    /// When each comic came to the shelf, in seconds since 1970.
    pub added: BTreeMap<PathBuf, u64>,
    /// The height of a cover on the shelf, when the user has chosen one.
    pub high: Option<f32>,
    /// The place and the size of the window.
    pub window: Option<[f32; 4]>,
}

/// The usual height of a cover, and the least and the most.
pub const HIGH: f32 = 214.0;
pub const LOW_MOST: (f32, f32) = (130.0, 560.0);
/// How long a comic that nobody has opened is new, in seconds.
const NEW: u64 = 21 * 24 * 3600;

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs())
}

/// Where the library is kept. `LONGBOX_DIR` moves it, for tests.
pub fn dir() -> PathBuf {
    std::env::var_os("LONGBOX_DIR").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into())).join("Library/Application Support/Longbox")
    })
}

impl Store {
    pub fn load(dir: &Path) -> Store {
        let file = dir.join("library.json");
        let Ok(text) = std::fs::read_to_string(&file) else { return Store::default() };
        match Value::parse(&text) {
            Ok(v) => Store::from_json(&v),
            Err(e) => {
                eprintln!("library.json: {e}");
                // Keep the damaged file rather than writing over it.
                let _ = std::fs::rename(&file, dir.join("library.damaged.json"));
                Store::default()
            }
        }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        put(&dir.join("library.json"), self.to_json().to_string().as_bytes())
    }

    fn from_json(v: &Value) -> Store {
        let list = |v: Option<&Value>| v.and_then(Value::as_array).unwrap_or_default().to_vec();
        let paths = |v: Option<&Value>| list(v).iter().filter_map(|p| p.as_str().map(PathBuf::from)).collect::<Vec<_>>();
        let yes = |v: &Value, key: &str| v.get(key).and_then(Value::as_bool).unwrap_or(false);
        let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64);
        let records = list(v.get("comics")).into_iter().filter_map(|r| {
            let record = Record {
                page: number(&r, "page").unwrap_or(0.0) as usize,
                part: number(&r, "part").unwrap_or(0.0).clamp(0.0, 1.0) as f32,
                read: yes(&r, "read"),
                marks: list(r.get("marks")).iter().filter_map(|m| m.as_f64().map(|m| m as usize)).collect(),
                back: yes(&r, "back"),
            };
            Some((PathBuf::from(r.get("path")?.as_str()?), record))
        });
        let window: Vec<f32> = list(v.get("window")).iter().filter_map(|n| n.as_f64().map(|n| n as f32)).collect();
        Store {
            sources: paths(v.get("sources")),
            hidden: paths(v.get("hidden")).into_iter().collect(),
            records: records.collect(),
            shelf: paths(v.get("shelf")),
            single: yes(v, "single"),
            panels: yes(v, "panels"),
            strip: yes(v, "strip"),
            loose: yes(v, "loose"),
            added: list(v.get("added")).iter().filter_map(|a| Some((PathBuf::from(a.get("path")?.as_str()?), a.get("at")?.as_f64()? as u64))).collect(),
            // The first versions always wrote the usual height.
            high: number(v, "high").map(|h| h as f32).filter(|&h| h != HIGH).map(|h| h.clamp(LOW_MOST.0, LOW_MOST.1)),
            window: window.try_into().ok(),
        }
    }

    fn to_json(&self) -> Value {
        let path = |p: &PathBuf| Value::String(p.to_string_lossy().into_owned());
        let paths = |all: &mut dyn Iterator<Item = &PathBuf>| Value::Array(all.map(path).collect());
        let number = |n: f32| Value::Number(((n as f64) * 1e4).round() / 1e4);
        let comics = self.records.iter().map(|(p, r)| {
            Value::Object(vec![
                ("path".into(), path(p)),
                ("page".into(), Value::Number(r.page as f64)),
                ("part".into(), number(r.part)),
                ("read".into(), Value::Bool(r.read)),
                ("marks".into(), Value::Array(r.marks.iter().map(|&m| Value::Number(m as f64)).collect())),
                ("back".into(), Value::Bool(r.back)),
            ])
        });
        let mut all = vec![
            ("sources".into(), paths(&mut self.sources.iter())),
            ("hidden".into(), paths(&mut self.hidden.iter())),
            ("comics".into(), Value::Array(comics.collect())),
            ("shelf".into(), paths(&mut self.shelf.iter())),
            ("single".into(), Value::Bool(self.single)),
            ("panels".into(), Value::Bool(self.panels)),
            ("strip".into(), Value::Bool(self.strip)),
            ("loose".into(), Value::Bool(self.loose)),
            ("added".into(), Value::Array(self.added.iter().map(|(p, &at)| Value::Object(vec![("path".into(), path(p)), ("at".into(), Value::Number(at as f64))])).collect())),
        ];
        if let Some(h) = self.high {
            all.push(("high".into(), number(h)));
        }
        if let Some(w) = self.window {
            all.push(("window".into(), Value::Array(w.map(number).to_vec())));
        }
        Value::Object(all)
    }

    /// Adds files and folders, bringing back any of them that were removed before.
    pub fn add(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        for p in paths {
            self.hidden.retain(|h| !h.starts_with(&p));
            // What lies in a folder of the library is there already.
            if !self.sources.iter().any(|s| p.starts_with(s)) {
                self.sources.retain(|s| !s.starts_with(&p));
                self.sources.push(p);
            }
        }
    }

    /// Notes the time for the comics that have just come. True when there are some.
    pub fn note(&mut self, comics: &[Comic], now: u64) -> bool {
        let before = self.added.len();
        for c in comics {
            self.added.entry(c.path.clone()).or_insert(now);
        }
        self.added.len() > before
    }

    /// Whether a comic came a short time ago and nobody has opened it.
    pub fn is_new(&self, path: &Path, now: u64) -> bool {
        !self.records.contains_key(path) && self.added.get(path).is_some_and(|&at| now.saturating_sub(at) < NEW)
    }

    pub fn remove(&mut self, path: &Path) {
        self.added.remove(path);
        self.sources.retain(|s| s != path);
        self.hidden.insert(path.to_path_buf());
    }
}

/// Every comic in the sources, in the order they go on the shelf.
pub fn scan(sources: &[PathBuf], hidden: &BTreeSet<PathBuf>) -> Vec<Comic> {
    fn walk(p: &Path, depth: usize, out: &mut BTreeSet<PathBuf>) {
        if p.is_dir() {
            if depth < 8 {
                for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                    if !e.file_name().to_string_lossy().starts_with('.') && !e.file_type().is_ok_and(|t| t.is_symlink()) {
                        walk(&e.path(), depth + 1, out);
                    }
                }
            }
        } else if is_comic(p) && p.is_file() {
            out.insert(p.to_path_buf());
        }
    }
    let mut found = BTreeSet::new();
    sources.iter().for_each(|s| walk(s, 0, &mut found));
    sorted(found.into_iter().filter(|p| !hidden.contains(p)))
}

/// The comics in the order of the shelf.
pub fn sorted(paths: impl IntoIterator<Item = PathBuf>) -> Vec<Comic> {
    let mut comics: Vec<Comic> = paths.into_iter().map(|path| Comic { title: title(&path), path }).collect();
    comics.sort_by(|a, b| natural(&a.title, &b.title).then_with(|| a.path.cmp(&b.path)));
    comics
}

pub fn is_comic(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["cbz", "cbr", "cb7", "cbt"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// `Absolute Batman 009 (2025) (Digital).cbz` is `Absolute Batman #9`.
pub fn title(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().replace('_', " ");
    let name = match stem.find(" (") {
        Some(i) if i > 0 => stem[..i].trim(),
        _ => stem.trim(),
    };
    if let Some((series, n)) = name.rsplit_once(' ') {
        let digits = n.trim_start_matches('#');
        // Four digits are more likely a year than an issue.
        if digits.len() < 4 && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return format!("{series} #{}", digits.parse::<u32>().unwrap_or(0));
        }
    }
    name.to_string()
}

/// The series of a title: `Absolute Batman #9` is one of `Absolute Batman`.
pub fn series(title: &str) -> &str {
    title.rsplit_once(" #").map_or(title, |s| s.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        let t = |s: &str| title(Path::new(s));
        assert_eq!(t("Absolute Batman 009 (2025) (Digital) (Shan-Empire).cbz"), "Absolute Batman #9");
        assert_eq!(t("Secret Wars Omnibus (2025).cbz"), "Secret Wars Omnibus");
        assert_eq!(t("Watchmen 1986.cbr"), "Watchmen 1986");
        assert_eq!(t("Saga_000.cbz"), "Saga #0");
        assert_eq!(t("(untitled).cbz"), "(untitled)");
        assert_eq!((series("Absolute Batman #9"), series("Watchmen 1986")), ("Absolute Batman", "Watchmen 1986"));
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("longbox-store-{}", std::process::id()));
        let mut s = Store { single: true, panels: true, loose: true, high: Some(180.0), window: Some([10.0, 20.5, 900.0, 700.0]), ..Store::default() };
        s.add(["/a/Böse \"1\".cbz".into(), "/b".into()]);
        s.remove(Path::new("/b/x.cbz"));
        s.shelf.push("/b/y.cbz".into());
        s.added.insert("/b/y.cbz".into(), 1_800_000_000);
        s.records.insert("/b/y.cbz".into(), Record { page: 4, part: 0.25, read: true, marks: [2, 9].into(), back: true });
        s.save(&dir).unwrap();
        assert_eq!(Store::load(&dir), s);
        s.add(["/b/x.cbz".into()]);
        assert!(s.hidden.is_empty() && s.sources.len() == 2);
        s.add(["/".into()]);
        assert_eq!(s.sources, [Path::new("/")]);
        std::fs::write(dir.join("library.json"), "{oops").unwrap();
        assert_eq!(Store::load(&dir), Store::default());
        assert!(dir.join("library.damaged.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_library_from_the_first_version_opens() {
        let old = r#"{"sources":["/v/X-Men 043.cbz"],"hidden":[],"comics":[{"path":"/v/X-Men 043.cbz","page":6,"read":false,"marks":[3]}],"single":true}"#;
        let s = Store::from_json(&Value::parse(old).unwrap());
        let r = &s.records[Path::new("/v/X-Men 043.cbz")];
        assert!(r.page == 6 && r.is_started() && r.marks.contains(&3) && !r.back);
        assert!(s.single && !s.panels && s.high.is_none() && s.window.is_none() && s.sources.len() == 1);
    }

    #[test]
    fn a_comic_is_new_until_somebody_opens_it() {
        let mut s = Store::default();
        let c = Comic { path: "/a/1.cbz".into(), title: "1".into() };
        assert!(s.note(std::slice::from_ref(&c), 100) && !s.note(std::slice::from_ref(&c), 900));
        assert!(s.is_new(&c.path, 1000) && !s.is_new(&c.path, 100 + NEW) && !s.is_new(Path::new("/a/2.cbz"), 1000));
        s.records.insert(c.path.clone(), Record::default());
        assert!(!s.is_new(&c.path, 1000));
    }
}
