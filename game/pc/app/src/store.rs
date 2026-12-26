//! Files of the PC app: JSON written whole or not at all, the append-only journal of changes, and a log that
//! keeps two files.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::types::{Change, Millis};

pub fn now_ms() -> Millis {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// A crash in the middle leaves the old file, never half a new one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut file = File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(value).map_err(io::Error::other)?)
}

/// The default when there is no file. A file that cannot be read is set aside, so that it can be looked at.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = fs::read(path) else { return T::default() };
    serde_json::from_slice(&text).unwrap_or_else(|e| {
        log(&format!("{} cannot be read ({e}); it is set aside", path.display()));
        let _ = fs::rename(path, path.with_extension("bad"));
        T::default()
    })
}

const ROTATE_AT: u64 = 1 << 20;

fn old(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".1");
    PathBuf::from(name)
}

/// Appends a line; past 1 MB the file becomes `.1` and a new one starts, so two files at most stay.
fn append_line(path: &Path, line: &str) -> io::Result<()> {
    if fs::metadata(path).is_ok_and(|m| m.len() >= ROTATE_AT) {
        fs::rename(path, old(path))?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(format!("{line}\n").as_bytes())
}

static LOG: OnceLock<Mutex<PathBuf>> = OnceLock::new();

#[cfg(windows)]
pub fn log_to(path: PathBuf) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = LOG.set(Mutex::new(path));
}

/// Callers never pass a token, a code or a cookie.
pub fn log(line: &str) {
    let line = format!("{} {}", now_ms(), line.replace(['\n', '\r'], " "));
    match LOG.get() {
        Some(path) => {
            if let Ok(path) = path.lock() {
                let _ = append_line(&path, &line);
            }
        }
        None => eprintln!("{line}"),
    }
}

/// How a change is taken back.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "do", rename_all = "kebab-case")]
pub enum Undo {
    ShaderStore { on: bool },
    Frames { on: bool },
    DarkDesk { on: bool },
    /// The helper puts the version before back.
    Update { part: String },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    #[serde(flatten)]
    pub change: Change,
    /// A way back this program does not know any more costs only that: the change stays in the list.
    #[serde(deserialize_with = "known")]
    pub back: Option<Undo>,
}

fn known<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Undo>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(from)?).ok())
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Line {
    Undone { undone: String },
    Made(Box<Entry>),
}

/// Lines are only ever added: a change, or that one was undone.
pub struct Journal {
    path: PathBuf,
    entries: Vec<Entry>,
    next: u64,
}

impl Journal {
    pub fn open(path: PathBuf) -> Journal {
        let mut journal = Journal { path, entries: Vec::new(), next: 1 };
        for file in [old(&journal.path), journal.path.clone()] {
            let Ok(text) = fs::read_to_string(file) else { continue };
            for line in text.lines() {
                match serde_json::from_str(line) {
                    Ok(Line::Made(entry)) => journal.keep(*entry),
                    Ok(Line::Undone { undone }) => journal.mark_undone(&undone),
                    // Half a line after a power cut.
                    Err(_) => {}
                }
            }
        }
        journal
    }

    fn keep(&mut self, mut entry: Entry) {
        entry.change.undo = entry.back.is_some();
        let n = entry.change.id.strip_prefix('c').and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
        self.next = self.next.max(n + 1);
        self.entries.push(entry);
    }

    fn mark_undone(&mut self, id: &str) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.change.id == id) {
            entry.back = None;
            entry.change.undo = false;
        }
    }

    /// Returns the change with the id it was given.
    pub fn add(&mut self, mut change: Change, back: Option<Undo>) -> io::Result<Change> {
        change.id = format!("c{}", self.next);
        let entry = Entry { change: change.clone(), back };
        append_line(&self.path, &serde_json::to_string(&entry).map_err(io::Error::other)?)?;
        change.undo = entry.back.is_some();
        self.keep(entry);
        Ok(change)
    }

    /// What undoing `id` takes, when it can still be undone.
    pub fn back(&self, id: &str) -> Option<(Change, Undo)> {
        let entry = self.entries.iter().find(|e| e.change.id == id)?;
        Some((entry.change.clone(), entry.back.clone()?))
    }

    pub fn undone(&mut self, id: &str) -> io::Result<()> {
        append_line(&self.path, &serde_json::json!({ "undone": id }).to_string())?;
        self.mark_undone(id);
        Ok(())
    }

    /// Every change that would be taken back this way no longer can be.
    pub fn retire(&mut self, back: &Undo) -> io::Result<()> {
        let ids: Vec<String> = self.entries.iter().filter(|e| e.back.as_ref() == Some(back)).map(|e| e.change.id.clone()).collect();
        ids.iter().try_for_each(|id| self.undone(id))
    }

    /// Newest first.
    pub fn list(&self) -> Vec<Change> {
        self.entries.iter().rev().take(200).map(|e| e.change.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(what: &str) -> Change {
        Change { id: String::new(), at: 1, what: what.into(), detail: None, by: "Owner".into(), from: "a".into(), to: "b".into(), brought: None, undo: false }
    }

    #[test]
    fn an_undone_change_stays_in_the_journal_and_cannot_be_undone_twice_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("changes.jsonl");
        let mut journal = Journal::open(path.clone());
        let first = journal.add(change("one"), Some(Undo::Frames { on: true })).unwrap();
        let second = journal.add(change("two"), Some(Undo::ShaderStore { on: false })).unwrap();
        journal.add(change("three"), None).unwrap();
        journal.undone(&first.id).unwrap();

        let journal = Journal::open(path);
        let list = journal.list();
        assert_eq!(list.iter().map(|c| (c.what.as_str(), c.undo)).collect::<Vec<_>>(), [("three", false), ("two", true), ("one", false)]);
        assert!(journal.back(&first.id).is_none());
        assert_eq!(journal.back(&second.id).map(|(_, u)| u), Some(Undo::ShaderStore { on: false }));
    }

    #[test]
    fn ids_go_on_after_a_restart_and_half_a_line_is_passed_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("changes.jsonl");
        Journal::open(path.clone()).add(change("one"), None).unwrap();
        fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"{\"id\":\"c9\"").unwrap();
        fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"\n").unwrap();
        let next = Journal::open(path).add(change("two"), None).unwrap();
        assert_eq!(next.id, "c2");
    }

    #[test]
    fn a_line_file_past_the_limit_keeps_one_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log.txt");
        for _ in 0..5 {
            append_line(&path, &"x".repeat(ROTATE_AT as usize / 2)).unwrap();
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
        assert!(fs::metadata(&path).unwrap().len() < ROTATE_AT * 2);
    }
}
