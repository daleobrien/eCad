//! The starter library that comes with eCad, and bringing the user's library
//! up to date from a newer one without undoing what they've changed.
//!
//! It's a folder in the desktop app ([`read`]) and one file in the web
//! version ([`unpack`]). That file (`ecad-package library` writes it) is a line
//! of JSON, a list of each file's path and length, and then the files one
//! after another.
//!
//! What we gave the user is kept as a record: a line for each file, its
//! [`mark`] and its path. A file with two lines was given as the first and
//! saved again as the second by eCad itself (Upgrade Files). Libraries from
//! before there was a record are checked against `past.txt`, in the same
//! form: every version of every file eCad came with until 28 Dec 2026. It
//! never needs adding to, as everyone since has a record.
//!
//! A footprint is known by its file's name, whichever folder of `Footprints`
//! it's in ([`Places`]), as parts know it. So one we've put in another folder
//! since is moved there, with the user's changes, and one the user has moved
//! is kept up to date where they put it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, ErrorKind};
use std::path::{Component, Path};

use anyhow::{Context, Result};

use crate::disk;
use crate::fnv::Fnv;
use crate::footprints;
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
    /// Footprints put in another folder, by their new paths.
    pub moved: Vec<String>,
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
    let places = Places::of(root);
    let gave: HashMap<String, String> = now
        .keys()
        .filter_map(|path| Some((footprint_name(path)?, path.clone())))
        .collect();
    for (name, bytes) in files {
        let bytes = bytes.as_ref();
        let new = mark(bytes);
        // Where we put it last: a footprint may have changed folder since.
        let last = if now.contains_key(name) {
            Some(name.clone())
        } else {
            footprint_name(name).and_then(|footprint| gave.get(&footprint).cloned())
        };
        let known = last.as_ref().and_then(|last| now.get(last));
        // Before there was a record, footprints were in no folder.
        let first = footprint_name(name).map(|_| {
            let file = name.rsplit('/').next().unwrap_or(name);
            format!("{}/{file}", footprints::FOLDER)
        });
        let first = first.unwrap_or_else(|| name.clone());
        let known = known.or_else(|| past.get(&first));
        let recorded = last.is_some();
        let last = last.unwrap_or(first);
        // Where it is now, and where it's to be: the user may have moved it.
        let at = places.find(name);
        let moves = known.is_some() && at == last && last != *name;
        let to = if moves { name.clone() } else { at.clone() };
        if recorded && !moves && known.is_some_and(|known| known[0] == new) {
            if last != *name {
                if let Some(known) = now.remove(&last) {
                    now.insert(name.clone(), known);
                }
            }
            continue;
        }
        let held = match disk::read(root.join(&at)) {
            Ok(held) => Some(held),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => {
                done.failed.push((name.clone(), error));
                continue;
            }
        };
        let was = held.as_ref().map(|held| mark(held));
        let ours = match &was {
            None => !recorded,
            Some(was) => known.is_some_and(|known| known.contains(was)),
        };
        // One saved again in a newer format is ours, and has nothing new.
        let same = recorded && known.is_some_and(|known| known[0] == new);
        let changes = ours && !same && was.as_ref() != Some(&new);
        let moves = moves && held.is_some();
        if changes || moves {
            let bytes = if changes {
                Some(bytes)
            } else {
                held.as_deref()
            };
            let mut put = put(&root.join(&to), bytes.unwrap_or_default());
            if moves && put.is_ok() {
                put = disk::remove_file(root.join(&at));
            }
            if let Err(error) = put {
                done.failed.push((name.clone(), error));
                continue;
            }
            if moves {
                done.moved.push(name.clone());
            }
            if changes {
                let news = if held.is_none() {
                    &mut done.added
                } else {
                    &mut done.changed
                };
                news.push(name.clone());
            }
        }
        let marks = match known {
            Some(known) if same => known.clone(),
            _ => vec![new],
        };
        now.remove(&last);
        now.insert(name.clone(), marks);
    }
    done.given = record(&now);
    done
}

/// The name of the footprint in the file at `path` in a library, in small
/// letters, if that's what it is.
fn footprint_name(path: &str) -> Option<String> {
    let inside = path.strip_prefix(footprints::FOLDER)?.strip_prefix('/')?;
    let file = inside.rsplit('/').next()?;
    let (name, kind) = file.rsplit_once('.')?;
    (kind == footprints::EXTENSION).then(|| name.to_lowercase())
}

/// Where a library's footprints are, by name.
struct Places(HashMap<String, String>);

impl Places {
    fn of(root: &Path) -> Self {
        let listed = footprints::list(root).into_iter();
        let places = listed.filter_map(|listed| {
            let path = listed.path.strip_prefix(root).ok()?;
            let parts = path.iter().map(|part| part.to_str());
            let path = parts.collect::<Option<Vec<_>>>()?.join("/");
            Some((listed.name.to_lowercase(), path))
        });
        Self(places.collect())
    }

    /// Where the file we call `path` is: there, unless it's a footprint
    /// that's in another folder.
    fn find(&self, path: &str) -> String {
        let place = footprint_name(path).and_then(|name| self.0.get(&name));
        place.cloned().unwrap_or_else(|| path.to_string())
    }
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
    let places = Places::of(root);
    let held = |name: &str| {
        let held = disk::read(root.join(places.find(name))).ok()?;
        Some(mark(&held))
    };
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
    fn footprints_follow_us_to_a_folder_and_stay_where_the_user_puts_them() {
        let names = ["ours", "edited", "deleted", "sorted", "loose"];
        for recorded in [true, false] {
            let root = scratch(if recorded { "moved" } else { "moved_past" });
            let at = |folder: &str, name: &str| format!("Footprints/{folder}{name}.ecadfoot");
            let give = |folder: &str, names: &[&str], held: &'static str| {
                let give = names.iter().map(|n| (at(folder, n), held.as_bytes()));
                give.collect::<Vec<_>>()
            };
            let first = give("", &names, "1");
            let given = update(&first, &root, "").given;
            // Without a record, it's known by what eCad came with.
            let (given, past) = match recorded {
                true => (given, String::new()),
                false => (String::new(), given),
            };
            let write = |path: String, held: &str| {
                let path = root.join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, held).unwrap();
            };
            let remove = |path: String| std::fs::remove_file(root.join(path)).unwrap();
            write(at("", "edited"), "mine");
            remove(at("", "deleted"));
            remove(at("", "sorted"));
            write(at("My own/", "sorted"), "1");
            // The user's own, by the name of one that's new.
            write(at("", "new"), "mine first");

            let mut second = give("A/", &names[..4], "2");
            second.extend(give("A/", &["loose"], "1"));
            second.extend(give("A/", &["new"], "2"));
            let done = update_from(&second, &root, &given, &past);
            assert!(done.failed.is_empty());
            let moved = ["ours", "edited", "loose"].map(|n| at("A/", n));
            assert_eq!(done.moved, moved);
            let changed = ["ours", "sorted"].map(|n| at("A/", n));
            assert_eq!(done.changed, changed);
            let holds = |path: String| text(&root, &path);
            assert_eq!(holds(at("A/", "ours")).as_deref(), Some("2"));
            assert_eq!(holds(at("A/", "loose")).as_deref(), Some("1"));
            assert_eq!(holds(at("A/", "edited")).as_deref(), Some("mine"));
            assert_eq!(holds(at("My own/", "sorted")).as_deref(), Some("2"));
            assert_eq!(holds(at("", "new")).as_deref(), Some("mine first"));
            for gone in ["ours", "loose", "edited"] {
                assert_eq!(holds(at("", gone)), None);
            }
            assert_eq!(holds(at("A/", "sorted")), None);
            assert_eq!(holds(at("A/", "new")), None);
            // Deleted stays so, but without a record can't be told from new.
            let back = holds(at("A/", "deleted")).is_some();
            assert_eq!(back, !recorded);

            // Again, there's nothing to do; and a change still arrives.
            let again = update_from(&second, &root, &done.given, &past);
            let news = again.added.len() + again.changed.len() + again.moved.len();
            assert_eq!((news, &again.given), (0, &done.given));
            assert!(!done.given.contains("Footprints/ours"));
            let third = give("A/", &names, "3");
            let done = update_from(&third, &root, &done.given, &past);
            assert!(done.moved.is_empty());
            assert_eq!(holds(at("My own/", "sorted")).as_deref(), Some("3"));
            assert_eq!(holds(at("A/", "loose")).as_deref(), Some("3"));
            assert_eq!(holds(at("A/", "edited")).as_deref(), Some("mine"));
            std::fs::remove_dir_all(&root).unwrap();
        }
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
