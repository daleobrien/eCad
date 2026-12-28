//! Keeping the user's own library up to date with the starter library that
//! comes with eCad (`ecad_core::starter_library`): when eCad starts, and what
//! it then says; and saving the library again in a newer format without its
//! files then passing for the user's own work. What we've given is kept in
//! `starter_library.txt`, in the state folder.
//!
//! Only the library in eCad's data folder is brought up to date, never a
//! folder the user picked or a source checkout.

use std::io;
use std::path::{Path, PathBuf};

use ecad_core::disk;
use ecad_core::document::{upgrade_library, UpgradeReport};
use ecad_core::starter_library::{self, Updated};

use crate::{paths, problems};

/// The record of what we've given, in the state folder.
const GIVEN: &str = "starter_library.txt";

/// The user's own library, there or not.
pub(crate) fn own_library() -> Option<PathBuf> {
    Some(paths::data_dir()?.join("Library"))
}

/// Bring the user's own library, at `root`, up to date with `files`, and say
/// what that did.
pub(crate) fn bring_up_to_date<B: AsRef<[u8]>>(files: &[(String, B)], root: &Path) {
    let Some(state) = paths::state_dir() else {
        return;
    };
    let (note, problem) = match update_in(files, root, &state) {
        Ok(said) => said,
        Err(error) => (None, Some(format!("Could not update the library: {error}"))),
    };
    if let Some(note) = note {
        problems::note(note);
    }
    if let Some(problem) = problem {
        problems::tell(problem);
    }
}

/// [`bring_up_to_date`], with the record in the folder `state`: what to say,
/// and what went wrong.
fn update_in<B: AsRef<[u8]>>(
    files: &[(String, B)],
    root: &Path,
    state: &Path,
) -> io::Result<(Option<String>, Option<String>)> {
    // Without a library yet, or with it thrown away to start again, there's
    // everything to give and nothing to remark on.
    let first = !disk::is_dir(root);
    let record = state.join(GIVEN);
    let before = if first {
        String::new()
    } else {
        disk::read_to_string(&record).unwrap_or_default()
    };
    disk::create_dir_all(root)?;
    let done = starter_library::update(files, root, &before);
    if done.given != before {
        disk::create_dir_all(state)?;
        disk::write(&record, &done.given)?;
    }
    let note = (!first).then(|| said(&done)).flatten();
    Ok((note, went_wrong(&done)))
}

/// Save the library at `root` again in today's format.
pub(crate) fn upgrade(root: &Path) -> anyhow::Result<UpgradeReport> {
    let record = paths::state_dir().map(|state| state.join(GIVEN));
    match record {
        Some(record) if own_library().as_deref() == Some(root) => upgrade_in(root, &record),
        _ => upgrade_library(root),
    }
}

fn upgrade_in(root: &Path, record: &Path) -> anyhow::Result<UpgradeReport> {
    let Ok(before) = disk::read_to_string(record) else {
        return upgrade_library(root);
    };
    let (report, now) = starter_library::saved_again(root, &before, || upgrade_library(root));
    if now != before {
        disk::write(record, now)?;
    }
    report
}

/// "Library updated: 3 new parts, 1 new footprint and 2 changed…".
fn said(done: &Updated) -> Option<String> {
    let new = |kind: &str, thing: &str| {
        let count = done
            .added
            .iter()
            .filter(|name| name.ends_with(kind))
            .count();
        (count > 0).then(|| format!("{count} new {thing}{}", if count == 1 { "" } else { "s" }))
    };
    let changed = done.changed.iter().filter(|name| !name.ends_with(".md"));
    let changed = changed.count();
    let mut news: Vec<String> = [new(".ecadpart", "part"), new(".ecadfoot", "footprint")]
        .into_iter()
        .flatten()
        .collect();
    if changed > 0 {
        news.push(format!("{changed} changed"));
    }
    match done.moved.len() {
        0 => {}
        1 => news.push("1 footprint put in a folder".into()),
        n => news.push(format!("{n} footprints put in folders")),
    }
    let last = news.pop()?;
    let list = if news.is_empty() {
        last
    } else {
        format!("{} and {last}", news.join(", "))
    };
    // What a drawing has of its own stays until it's asked to change.
    let drawings = if changed > 0 {
        ". Drawings keep what they have until you choose Update in the Library"
    } else {
        ""
    };
    Some(format!("Library updated: {list}{drawings}."))
}

fn went_wrong(done: &Updated) -> Option<String> {
    let (name, error) = done.failed.first()?;
    let more = match done.failed.len() - 1 {
        0 => String::new(),
        n => format!(", and {n} more"),
    };
    Some(format!(
        "Could not update the library's {name}: {error}{more}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ecad_update_{}_{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn files(files: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
        let files = files.iter();
        files
            .map(|(path, held)| (path.to_string(), held.as_bytes().to_vec()))
            .collect()
    }

    #[test]
    fn a_library_is_filled_quietly_then_updated_aloud() {
        let dir = scratch("aloud");
        let (root, state) = (dir.join("data/Library"), dir.join("state"));
        let first = files(&[("R.ecadpart", "1"), ("Footprints/0603.ecadfoot", "1")]);
        assert_eq!(update_in(&first, &root, &state).unwrap(), (None, None));
        assert_eq!(std::fs::read(root.join("R.ecadpart")).unwrap(), b"1");
        // Nothing new: nothing said.
        assert_eq!(update_in(&first, &root, &state).unwrap(), (None, None));

        let second = files(&[
            ("R.ecadpart", "2"),
            ("Footprints/0603.ecadfoot", "1"),
            ("C.ecadpart", "2"),
            ("L.ecadpart", "2"),
            ("Footprints/0805.ecadfoot", "2"),
        ]);
        let (note, problem) = update_in(&second, &root, &state).unwrap();
        let note = note.unwrap();
        assert!(
            note.starts_with("Library updated: 2 new parts, 1 new footprint and 1 changed. "),
            "{note}"
        );
        assert_eq!(problem, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn footprints_put_in_folders_are_told_of() {
        let dir = scratch("folders");
        let (root, state) = (dir.join("Library"), dir.join("state"));
        let loose = files(&[("Footprints/0603.ecadfoot", "1")]);
        update_in(&loose, &root, &state).unwrap();
        let sorted = files(&[("Footprints/Passives/0603.ecadfoot", "1")]);
        let (note, problem) = update_in(&sorted, &root, &state).unwrap();
        let note = note.unwrap();
        assert!(note.contains("1 footprint put in"), "{note}");
        assert_eq!(problem, None);
        assert!(root.join("Footprints/Passives/0603.ecadfoot").is_file());
        assert!(!root.join("Footprints/0603.ecadfoot").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_library_thrown_away_is_filled_again() {
        let dir = scratch("again");
        let (root, state) = (dir.join("Library"), dir.join("state"));
        let all = files(&[("R.ecadpart", "1")]);
        update_in(&all, &root, &state).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(update_in(&all, &root, &state).unwrap(), (None, None));
        assert!(root.join("R.ecadpart").is_file());
        // One part taken away stays away.
        std::fs::remove_file(root.join("R.ecadpart")).unwrap();
        update_in(&all, &root, &state).unwrap();
        assert!(!root.join("R.ecadpart").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn upgrading_files_leaves_them_ours() {
        let dir = scratch("upgrade");
        let (root, state) = (dir.join("Library"), dir.join("state"));
        // An uncompressed footprint, as an old version wrote it.
        let old = r#"{"name": "0603", "pads": []}"#;
        update_in(&files(&[("0603.ecadfoot", old)]), &root, &state).unwrap();
        let report = upgrade_in(&root, &state.join(GIVEN)).unwrap();
        assert_eq!((report.changed, report.failed.len()), (1, 0));
        let new = files(&[("0603.ecadfoot", "new")]);
        assert!(update_in(&new, &root, &state).unwrap().0.is_some());
        assert_eq!(std::fs::read(root.join("0603.ecadfoot")).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failure_names_the_file() {
        let mut done = Updated::default();
        assert_eq!((said(&done), went_wrong(&done)), (None, None));
        for name in ["R.ecadpart", "C.ecadpart"] {
            let error = io::Error::other("no room");
            done.failed.push((name.into(), error));
        }
        assert_eq!(
            went_wrong(&done).unwrap(),
            "Could not update the library's R.ecadpart: no room, and 1 more"
        );
    }
}
