//! The starter library that comes with eCad, and bringing the user's library
//! up to date from a newer one without undoing what they've changed.
//!
//! It's a folder in the desktop app ([`read`]) and one file in the web
//! version ([`unpack`]). That file (`web/pack_library.py` writes it) is a line
//! of JSON, a list of each file's path and length, and then the files one
//! after another.
//!
//! What we gave the user is kept as a record: a line for each file, its
//! [`mark`] and its path. A file with two lines was given as the first and
//! saved again as the second by eCad itself (Upgrade Files). Libraries from
//! before there was a record are checked against `past.txt`, in the same
//! form: every version of every file eCad came with until 28 Dec 2026. It
//! never needs adding to, as everyone since has a record.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::path::{Component, Path};

use anyhow::{Context, Result};

use crate::disk;
use crate::fnv::Fnv;
use crate::fsutil;

/// What eCad came with before it kept a record of what it gave.
const PAST: &str = include_str!("past.txt");

/// Who made what in the library, which goes where it goes.
const LICENCES: &str = "LICENSES.md";

/// What a starter library holds, by path.
pub fn unpack(pack: &[u8]) -> Result<Vec<(String, &[u8])>> {
    let line = pack.iter().position(|b| *b == b'\n').context("no list")?;
    let list: Vec<(String, usize)> = serde_json::from_slice(&pack[..line])?;
    let mut rest = &pack[line + 1..];
    let mut files = Vec::with_capacity(list.len());
    for (path, length) in list {
        let bytes = rest.split_at_checked(length).context("cut short")?;
        rest = bytes.1;
        let inside = Path::new(&path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        anyhow::ensure!(inside, "{path} isn't in the library");
        files.push((path, bytes.0));
    }
    Ok(files)
}

/// The starter library in the folder `dir`: its parts, footprints and
/// licences, by path.
pub fn read(dir: &Path) -> io::Result<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    read_into(dir, "", &mut files)?;
    files.sort();
    Ok(files)
}

fn read_into(dir: &Path, inside: &str, files: &mut Vec<(String, Vec<u8>)>) -> io::Result<()> {
    for path in disk::list(dir)? {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let kind = path.extension().and_then(|kind| kind.to_str());
        if disk::is_dir(&path) {
            read_into(&path, &format!("{inside}{name}/"), files)?;
        } else if matches!(kind, Some("ecadpart" | "ecadfoot")) || name == LICENCES {
            files.push((format!("{inside}{name}"), disk::read(&path)?));
        }
    }
    Ok(())
}

/// What [`update`] did, by path.
#[derive(Debug, Default)]
pub struct Updated {
    /// What we've now given, to pass to the next [`update`].
    pub given: String,
    pub added: Vec<String>,
    pub changed: Vec<String>,
    /// Files that couldn't be read or written, and why. Tried again next time.
    pub failed: Vec<(String, io::Error)>,
}

/// Bring the library at `root` up to date with `files`. `given` is the record
/// from last time (empty at first). A file that's new is added; one that's
/// changed takes the place of ours, unless the user has changed it too or
/// taken it away.
pub fn update<B: AsRef<[u8]>>(files: &[(String, B)], root: &Path, given: &str) -> Updated {
    update_from(files, root, given, PAST)
}

fn update_from<B: AsRef<[u8]>>(
    files: &[(String, B)],
    root: &Path,
    given: &str,
    past: &str,
) -> Updated {
    let past = marks(past);
    let mut now = marks(given);
    let mut done = Updated::default();
    for (name, bytes) in files {
        let (path, bytes) = (root.join(name), bytes.as_ref());
        let new = mark(bytes);
        let known = now.get(name);
        if known.is_some_and(|known| known[0] == new) {
            continue;
        }
        let held = match disk::read(&path) {
            Ok(held) => Some(mark(&held)),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => {
                done.failed.push((name.clone(), error));
                continue;
            }
        };
        let ours = match &held {
            None => known.is_none(),
            Some(held) => known
                .or_else(|| past.get(name))
                .is_some_and(|known| known.contains(held)),
        };
        if ours && held.as_ref() != Some(&new) {
            if let Err(error) = put(&path, bytes) {
                done.failed.push((name.clone(), error));
                continue;
            }
            match held {
                None => done.added.push(name.clone()),
                Some(_) => done.changed.push(name.clone()),
            }
        }
        now.insert(name.clone(), vec![new]);
    }
    done.given = record(&now);
    done
}

/// Written whole or not at all: half a file would look like the user's own.
fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        disk::create_dir_all(folder)?;
    }
    fsutil::write_atomic(path, bytes)
}

/// Do `save`, in which eCad saves the library at `root` again in a newer
/// format, and give the record after it: what was still ours stays ours.
pub fn saved_again<T>(root: &Path, given: &str, save: impl FnOnce() -> T) -> (T, String) {
    let mut now = marks(given);
    let held = |name: &str| disk::read(root.join(name)).ok().map(|held| mark(&held));
    let ours: BTreeSet<String> = now
        .iter()
        .filter(|(name, known)| held(name).is_some_and(|held| known.contains(&held)))
        .map(|(name, _)| name.clone())
        .collect();
    let result = save();
    for name in ours {
        if let (Some(known), Some(held)) = (now.get_mut(&name), held(&name)) {
            known.truncate(1);
            if known[0] != held {
                known.push(held);
            }
        }
    }
    (result, record(&now))
}

/// The marks in a record, by path. Every list has at least one.
fn marks(record: &str) -> BTreeMap<String, Vec<String>> {
    let mut marks: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (mark, path) in record.lines().filter_map(|line| line.split_once(' ')) {
        let known = marks.entry(path.to_string()).or_default();
        known.push(mark.to_string());
    }
    marks
}

fn record(marks: &BTreeMap<String, Vec<String>>) -> String {
    let lines = marks
        .iter()
        .flat_map(|(path, known)| known.iter().map(move |mark| format!("{mark} {path}\n")));
    lines.collect()
}

/// What stands for a file's bytes.
fn mark(bytes: &[u8]) -> String {
    let mut hash = Fnv::new();
    hash.eat_bytes(bytes);
    format!("{:016x}", hash.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(files: &[(&str, &str)]) -> Vec<u8> {
        let list: Vec<_> = files.iter().map(|(path, b)| (path, b.len())).collect();
        let mut out = serde_json::to_vec(&list).unwrap();
        out.push(b'\n');
        out.extend(files.iter().flat_map(|(_, bytes)| bytes.bytes()));
        out
    }

    /// An empty folder of the test's own.
    fn scratch(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("ecad_starter_{}_{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn text(root: &Path, name: &str) -> Option<String> {
        std::fs::read_to_string(root.join(name)).ok()
    }

    fn files(files: &[(&str, &'static str)]) -> Vec<(String, &'static [u8])> {
        let files = files.iter();
        files
            .map(|(path, held)| (path.to_string(), held.as_bytes()))
            .collect()
    }

    #[test]
    fn a_newer_one_never_undoes_the_users_changes() {
        let root = scratch("newer");
        let first = pack(&[("a/kept", "1"), ("a/edited", "1"), ("a/deleted", "1")]);
        let done = update(&unpack(&first).unwrap(), &root, "");
        assert_eq!((done.added.len(), done.changed.len()), (3, 0));
        assert_eq!(text(&root, "a/kept").as_deref(), Some("1"));

        std::fs::write(root.join("a/edited"), "mine").unwrap();
        std::fs::write(root.join("a/new"), "mine first").unwrap();
        std::fs::remove_file(root.join("a/deleted")).unwrap();
        let second = pack(&[
            ("a/kept", "2"),
            ("a/edited", "2"),
            ("a/deleted", "2"),
            ("a/new", "2"),
            ("b/added", "2"),
        ]);
        let mut given = done.given;
        // Twice, as what's left alone once must be left alone again.
        for time in 0..2 {
            let done = update(&unpack(&second).unwrap(), &root, &given);
            given = done.given;
            if time == 0 {
                assert_eq!(done.added, ["b/added"]);
                assert_eq!(done.changed, ["a/kept"]);
            } else {
                assert!(done.added.is_empty() && done.changed.is_empty());
            }
            assert_eq!(text(&root, "a/kept").as_deref(), Some("2"));
            assert_eq!(text(&root, "a/edited").as_deref(), Some("mine"));
            assert_eq!(text(&root, "a/deleted"), None);
            assert_eq!(text(&root, "a/new").as_deref(), Some("mine first"));
            assert_eq!(text(&root, "b/added").as_deref(), Some("2"));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_library_with_no_record_is_known_by_what_ecad_came_with() {
        let root = scratch("past");
        for (name, held) in [("old", "1"), ("older", "0"), ("edited", "mine")] {
            std::fs::write(root.join(name), held).unwrap();
        }
        let past: String = ["old", "older", "edited"]
            .iter()
            .flat_map(|name| ["0", "1"].map(|v| format!("{} {name}\n", mark(v.as_bytes()))))
            .collect();
        let new = files(&[("old", "2"), ("older", "2"), ("edited", "2"), ("gone", "2")]);
        let done = update_from(&new, &root, "", &past);
        assert_eq!(done.changed, ["old", "older"]);
        assert_eq!(done.added, ["gone"]);
        assert_eq!(text(&root, "older").as_deref(), Some("2"));
        assert_eq!(text(&root, "edited").as_deref(), Some("mine"));
        // Now there's a record, an old version put back is the user's choice.
        std::fs::write(root.join("old"), "1").unwrap();
        let newer = files(&[("old", "3")]);
        update_from(&newer, &root, &done.given, &past);
        assert_eq!(text(&root, "old").as_deref(), Some("1"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn what_ecad_saved_again_is_still_ours() {
        let root = scratch("again");
        let first = files(&[("ours", "1"), ("edited", "1")]);
        let given = update(&first, &root, "").given;
        std::fs::write(root.join("edited"), "mine").unwrap();
        let ((), given) = saved_again(&root, &given, || {
            std::fs::write(root.join("ours"), "1, newer format").unwrap();
            std::fs::write(root.join("edited"), "mine, newer format").unwrap();
        });
        // The same library again has nothing to say or do.
        let done = update(&first, &root, &given);
        assert!(done.changed.is_empty() && done.given == given);
        assert_eq!(text(&root, "ours").as_deref(), Some("1, newer format"));

        let done = update(&files(&[("ours", "2"), ("edited", "2")]), &root, &given);
        assert_eq!(done.changed, ["ours"]);
        assert_eq!(text(&root, "edited").as_deref(), Some("mine, newer format"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_file_that_cant_be_written_is_tried_again() {
        let root = scratch("failed");
        // A file where its folder should go.
        std::fs::write(root.join("a"), "in the way").unwrap();
        let new = files(&[("a/part", "1"), ("b/part", "1")]);
        let done = update(&new, &root, "");
        assert_eq!(done.added, ["b/part"]);
        assert_eq!(done.failed.len(), 1);
        std::fs::remove_file(root.join("a")).unwrap();
        let done = update(&new, &root, &done.given);
        assert_eq!((done.added, done.failed.len()), (vec!["a/part".into()], 0));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_folder_gives_its_parts_footprints_and_licences() {
        let root = scratch("read");
        std::fs::create_dir_all(root.join("R/Small")).unwrap();
        for name in [
            "R/Small/1kΩ.ecadpart",
            "0603.ecadfoot",
            "LICENSES.md",
            ".DS_Store",
        ] {
            std::fs::write(root.join(name), "held").unwrap();
        }
        let names: Vec<String> = read(&root).unwrap().into_iter().map(|f| f.0).collect();
        assert_eq!(
            names,
            ["0603.ecadfoot", "LICENSES.md", "R/Small/1kΩ.ecadpart"]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_past_is_a_record() {
        let past = marks(PAST);
        assert!(past.len() > 80 && past.contains_key("Resistors/0603/100kΩ.0603.ecadpart"));
        assert!(past.values().flatten().all(|mark| mark.len() == 16));
    }

    #[test]
    fn a_bad_file_is_refused() {
        assert!(unpack(b"").is_err());
        assert!(unpack(b"[[\"a\",5]]\nabc").is_err());
        assert!(unpack(b"[[\"../a\",1]]\na").is_err());
        assert!(unpack(b"[[\"/a\",1]]\na").is_err());
    }
}
