//! The starter library as one file, for the web version, and bringing the
//! user's library up to date from a newer one without undoing what they've
//! changed.
//!
//! The file (`web/pack_library.py` writes it) is a line of JSON, a list of
//! each file's path and length, and then the files one after another.

use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path};

use anyhow::{Context, Result};

use crate::disk;
use crate::fnv::Fnv;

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

/// Bring the library at `root` up to date with `files`. `given` is what
/// [`update`] returned last time (empty at first): what each file was when we
/// gave it. One that's new is added; one that's changed takes the place of
/// ours, unless the user has changed it too or taken it away.
pub fn update(files: &[(String, &[u8])], root: &Path, given: &str) -> io::Result<String> {
    let given: BTreeMap<&str, &str> = given
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(mark, path)| (path, mark))
        .collect();
    let mut now = given
        .iter()
        .map(|(path, mark)| (path.to_string(), mark.to_string()))
        .collect::<BTreeMap<String, String>>();
    for (name, bytes) in files {
        let (path, new) = (root.join(name), mark(bytes));
        let theirs = disk::read(&path).ok().map(|held| mark(&held));
        let ours = match (given.get(name.as_str()), &theirs) {
            (None, held) => held.is_none(),
            (Some(old), held) => held.as_deref() == Some(*old),
        };
        if ours && theirs.as_ref() != Some(&new) {
            if let Some(folder) = path.parent() {
                disk::create_dir_all(folder)?;
            }
            disk::write(&path, bytes)?;
        }
        now.insert(name.clone(), new);
    }
    let lines = now.iter().map(|(path, mark)| format!("{mark} {path}\n"));
    Ok(lines.collect())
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

    #[test]
    fn a_newer_one_never_undoes_the_users_changes() {
        let root = std::env::temp_dir().join(format!("ecad_starter_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();

        let first = pack(&[("a/kept", "1"), ("a/edited", "1"), ("a/deleted", "1")]);
        let given = update(&unpack(&first).unwrap(), &root, "").unwrap();
        assert_eq!(read("a/kept").as_deref(), Some("1"));

        std::fs::write(root.join("a/edited"), "mine").unwrap();
        std::fs::write(root.join("a/new"), "mine first").unwrap();
        std::fs::remove_file(root.join("a/deleted")).unwrap();
        let files = [
            ("a/kept", "2"),
            ("a/edited", "2"),
            ("a/deleted", "2"),
            ("a/new", "2"),
            ("b/added", "2"),
        ];
        let second = pack(&files);
        let mut given = given;
        // Twice, as what's left alone once must be left alone again.
        for _ in 0..2 {
            given = update(&unpack(&second).unwrap(), &root, &given).unwrap();
            assert_eq!(read("a/kept").as_deref(), Some("2"));
            assert_eq!(read("a/edited").as_deref(), Some("mine"));
            assert_eq!(read("a/deleted"), None);
            assert_eq!(read("a/new").as_deref(), Some("mine first"));
            assert_eq!(read("b/added").as_deref(), Some("2"));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_bad_file_is_refused() {
        assert!(unpack(b"").is_err());
        assert!(unpack(b"[[\"a\",5]]\nabc").is_err());
        assert!(unpack(b"[[\"../a\",1]]\na").is_err());
        assert!(unpack(b"[[\"/a\",1]]\na").is_err());
    }
}
