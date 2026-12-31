//! What the library remembers: where comics are, and how far each one has been read.

use crate::archive::natural;
use coffee::json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Comic {
    pub path: PathBuf,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub page: usize,
    pub read: bool,
    pub marks: BTreeSet<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Store {
    pub sources: Vec<PathBuf>,
    pub hidden: BTreeSet<PathBuf>,
    pub records: BTreeMap<PathBuf, Record>,
    pub single: bool,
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
        let part = dir.join("library.json.part");
        std::fs::write(&part, self.to_json().to_string())?;
        std::fs::rename(part, dir.join("library.json"))
    }

    fn from_json(v: &Value) -> Store {
        let list = |v: Option<&Value>| v.and_then(Value::as_array).unwrap_or_default().to_vec();
        let paths = |v: Option<&Value>| list(v).iter().filter_map(|p| p.as_str().map(PathBuf::from)).collect::<Vec<_>>();
        let records = list(v.get("comics")).into_iter().filter_map(|r| {
            let record = Record {
                page: r.get("page").and_then(Value::as_f64).unwrap_or(0.0) as usize,
                read: r.get("read").and_then(Value::as_bool).unwrap_or(false),
                marks: list(r.get("marks")).iter().filter_map(|m| m.as_f64().map(|m| m as usize)).collect(),
            };
            Some((PathBuf::from(r.get("path")?.as_str()?), record))
        });
        Store {
            sources: paths(v.get("sources")),
            hidden: paths(v.get("hidden")).into_iter().collect(),
            records: records.collect(),
            single: v.get("single").and_then(Value::as_bool).unwrap_or(false),
        }
    }

    fn to_json(&self) -> Value {
        let path = |p: &PathBuf| Value::String(p.to_string_lossy().into_owned());
        let comics = self.records.iter().map(|(p, r)| {
            Value::Object(vec![
                ("path".into(), path(p)),
                ("page".into(), Value::Number(r.page as f64)),
                ("read".into(), Value::Bool(r.read)),
                ("marks".into(), Value::Array(r.marks.iter().map(|&m| Value::Number(m as f64)).collect())),
            ])
        });
        Value::Object(vec![
            ("sources".into(), Value::Array(self.sources.iter().map(path).collect())),
            ("hidden".into(), Value::Array(self.hidden.iter().map(path).collect())),
            ("comics".into(), Value::Array(comics.collect())),
            ("single".into(), Value::Bool(self.single)),
        ])
    }

    /// Adds files and folders, bringing back any of them that were removed before.
    pub fn add(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        for p in paths {
            self.hidden.retain(|h| !h.starts_with(&p));
            if !self.sources.contains(&p) {
                self.sources.push(p);
            }
        }
    }

    pub fn remove(&mut self, path: &Path) {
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
    let mut comics: Vec<Comic> =
        found.into_iter().filter(|p| !hidden.contains(p)).map(|path| Comic { title: title(&path), path }).collect();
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
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("longbox-store-{}", std::process::id()));
        let mut s = Store { single: true, ..Store::default() };
        s.add(["/a/Böse \"1\".cbz".into(), "/b".into()]);
        s.remove(Path::new("/b/x.cbz"));
        s.records.insert("/b/y.cbz".into(), Record { page: 4, read: true, marks: [2, 9].into() });
        s.save(&dir).unwrap();
        assert_eq!(Store::load(&dir), s);
        s.add(["/b".into()]);
        assert!(s.hidden.is_empty());
        std::fs::write(dir.join("library.json"), "{oops").unwrap();
        assert_eq!(Store::load(&dir), Store::default());
        assert!(dir.join("library.damaged.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
