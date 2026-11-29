//! Finding a footprint file in a library.
//!
//! Footprints live in `<library>/Footprints/<Name>.ecadfoot`. A part refers to
//! one by its Footprint field, which may be KiCad-style `Library:Name`; only the
//! last segment is matched, case-insensitively, like the Swift
//! `FootprintLibrary`.

use std::path::Path;

use crate::board::Footprint;
use crate::document;

pub const EXTENSION: &str = "ecadfoot";

/// The names of the footprints in `<library_root>/Footprints`, sorted
/// ignoring case: the choices offered for a part's footprint.
pub fn names(library_root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(library_root.join("Footprints")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
        })
        .filter_map(|path| path.file_stem()?.to_str().map(str::to_string))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// The `names` that match a search: every word typed appears somewhere in
/// the name, ignoring case ("sot 23" finds "SOT-23-5"). An empty search
/// matches them all.
pub fn matching<'a>(names: &'a [String], search: &str) -> Vec<&'a String> {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    names
        .iter()
        .filter(|name| {
            let name = name.to_lowercase();
            words.iter().all(|word| name.contains(word.as_str()))
        })
        .collect()
}

/// Look up a footprint by name in `<library_root>/Footprints`.
pub fn find(library_root: &Path, name: &str) -> Option<Footprint> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let base = trimmed.rsplit([':', '/']).next().unwrap_or(trimmed).trim();
    if base.is_empty() {
        return None;
    }
    let dir = library_root.join("Footprints");

    let exact = dir.join(format!("{base}.{EXTENSION}"));
    if exact.is_file() {
        if let Ok(footprint) = document::load_footprint(&exact) {
            return Some(footprint);
        }
    }

    for entry in std::fs::read_dir(&dir).ok()?.flatten() {
        let path = entry.path();
        let is_footprint = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
        if !is_footprint {
            continue;
        }
        let matches = path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|stem| stem.eq_ignore_ascii_case(base));
        if matches {
            if let Ok(footprint) = document::load_footprint(&path) {
                return Some(footprint);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footprint_names_are_the_files_sorted_ignoring_case() {
        let root = std::env::temp_dir().join(format!("ecad-footprints-{}", std::process::id()));
        let dir = root.join("Footprints");
        std::fs::create_dir_all(&dir).unwrap();
        for file in [
            "sot-23.ecadfoot",
            "0805.ECADFOOT",
            "QFN-16.ecadfoot",
            "notes.txt",
        ] {
            std::fs::write(dir.join(file), b"").unwrap();
        }
        assert_eq!(names(&root), ["0805", "QFN-16", "sot-23"]);
        assert!(names(&root.join("missing")).is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_search_finds_names_with_every_word_typed() {
        let names: Vec<String> = ["0805", "SOT-23", "SOT-23-5", "QFN-16"]
            .map(String::from)
            .to_vec();
        assert_eq!(matching(&names, "").len(), 4);
        assert_eq!(matching(&names, "sot 23"), ["SOT-23", "SOT-23-5"]);
        assert_eq!(matching(&names, " 5 sot"), ["SOT-23-5"]);
        assert!(matching(&names, "bga").is_empty());
    }
}
