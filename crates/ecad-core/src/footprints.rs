//! Finding a footprint file in a library.
//!
//! Footprints live in `<library>/Footprints/<Name>.ecadfoot`. A part refers to
//! one by its Footprint field, which may be KiCad-style `Library:Name`; only the
//! last segment is matched, case-insensitively, like the Swift
//! `FootprintLibrary`.
//!
//! A drawing also keeps its own copy of each footprint its board uses
//! (`Drawing::footprints`), so it opens whole without the library. Its copy
//! comes first ([`look_up`], [`for_board`]); [`kept`] works out the copies
//! to save, and [`behind`] and [`only_in_drawing`] say where the library
//! has moved on from it.
//!
//! A [`Cache`] holds what has been looked up while editing, found or not:
//! [`refresh`] looks up names not yet in it, [`found`] gives the ones
//! found, and [`keep`] the copies to save from it. The app and the server
//! both keep one.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::board::Footprint;
use crate::document;
use crate::model::Drawing;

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

/// The footprint names the drawing's board uses: its placements' and its
/// board parts' Footprint fields.
pub fn used_names(drawing: &Drawing) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = drawing
        .board_parts()
        .into_iter()
        .filter_map(|part| part.info.as_ref())
        .map(|info| info.footprint.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect();
    if let Some(board) = drawing
        .board_page_index()
        .and_then(|i| drawing.pages[i].board.as_ref())
    {
        names.extend(board.placements.iter().map(|p| p.footprint.clone()));
    }
    names
}

/// Footprint `name` for `drawing`: the drawing's own copy, else the
/// library's.
pub fn look_up(drawing: &Drawing, library_root: Option<&Path>, name: &str) -> Option<Footprint> {
    drawing
        .footprints
        .get(name)
        .cloned()
        .or_else(|| find(library_root?, name))
}

/// Every footprint the drawing's board uses, by name, each from
/// [`look_up`]: what the copper, checks and Gerbers are worked out from.
pub fn for_board(drawing: &Drawing, library_root: Option<&Path>) -> HashMap<String, Footprint> {
    used_names(drawing)
        .into_iter()
        .filter_map(|name| Some((name.clone(), look_up(drawing, library_root, &name)?)))
        .collect()
}

/// The footprints `drawing` should save: one for each name its board uses,
/// from `found` (what has been loaded while editing, which may be newer)
/// or else the drawing's own copy. Names no longer used are left out.
pub fn kept(
    drawing: &Drawing,
    found: impl Fn(&str) -> Option<Footprint>,
) -> BTreeMap<String, Footprint> {
    used_names(drawing)
        .into_iter()
        .filter_map(|name| {
            let footprint = found(&name).or_else(|| drawing.footprints.get(&name).cloned())?;
            Some((name, footprint))
        })
        .collect()
}

/// What has been looked up for a drawing, by name: the footprint, or
/// `None` when neither the drawing nor the library has it.
pub type Cache = HashMap<String, Option<Footprint>>;

/// Look up, with [`look_up`], each name the drawing uses
/// ([`used_names`]) that `cache` doesn't hold yet. Returns whether any
/// was looked up.
pub fn refresh(cache: &mut Cache, drawing: &Drawing, library_root: Option<&Path>) -> bool {
    let mut names = used_names(drawing);
    names.retain(|name| !cache.contains_key(name));
    for name in &names {
        let found = look_up(drawing, library_root, name);
        cache.insert(name.clone(), found);
    }
    !names.is_empty()
}

/// The footprints in `cache` that were found, by name: what the copper,
/// checks and Gerbers are worked out from.
pub fn found(cache: &Cache) -> HashMap<String, Footprint> {
    cache
        .iter()
        .filter_map(|(name, f)| Some((name.clone(), f.clone()?)))
        .collect()
}

/// The copies `drawing` should save ([`kept`]), from `cache` first, when
/// they differ from the ones it holds; `None` when they are the same.
pub fn keep(drawing: &Drawing, cache: &Cache) -> Option<BTreeMap<String, Footprint>> {
    let kept = kept(drawing, |name| cache.get(name).cloned().flatten());
    (kept != drawing.footprints).then_some(kept)
}

/// Put `footprint`, just saved to the library, in place of the drawing's
/// copy of it (under whichever names the drawing keeps it). Returns
/// whether the drawing had one.
pub fn replace(drawing: &mut Drawing, footprint: &Footprint) -> bool {
    let names = kept_as(drawing, &footprint.name);
    for name in &names {
        drawing.footprints.insert(name.clone(), footprint.clone());
    }
    !names.is_empty()
}

/// The drawing's own copy of footprint `name`, kept under its own name or
/// a KiCad-style one ending in it.
pub fn kept_copy<'a>(drawing: &'a Drawing, name: &str) -> Option<&'a Footprint> {
    kept_as(drawing, name)
        .first()
        .and_then(|key| drawing.footprints.get(key))
}

/// Whether the drawing keeps its own copy of footprint `name` and the
/// library's (`library`) differs from it: the library has moved on.
pub fn behind(drawing: &Drawing, name: &str, library: &Footprint) -> bool {
    kept_copy(drawing, name).is_some_and(|kept| kept != library)
}

/// The footprints the drawing keeps that the library doesn't have, by the
/// names the drawing keeps them under: `library` is the library's footprint
/// names ([`names`]), matched as [`path_of`] matches a file.
pub fn only_in_drawing(drawing: &Drawing, library: &[String]) -> Vec<String> {
    let last = |key: &str| key.rsplit(':').next().unwrap_or(key).trim().to_lowercase();
    drawing
        .footprints
        .keys()
        .filter(|name| !library.iter().any(|have| have.to_lowercase() == last(name)))
        .cloned()
        .collect()
}

/// Whether the drawing keeps its own copy of footprint `name`.
pub fn keeps(drawing: &Drawing, name: &str) -> bool {
    !kept_as(drawing, name).is_empty()
}

/// The names the drawing keeps footprint `name` under: its own name, or a
/// KiCad-style `Library:Name` ending in it (ignoring case).
fn kept_as(drawing: &Drawing, name: &str) -> Vec<String> {
    let last = |key: &str| key.rsplit(':').next().unwrap_or(key).trim().to_string();
    drawing
        .footprints
        .iter()
        .filter(|(key, kept)| kept.name == name || last(key).eq_ignore_ascii_case(name))
        .map(|(key, _)| key.clone())
        .collect()
}

/// Look up a footprint by name in `<library_root>/Footprints`.
pub fn find(library_root: &Path, name: &str) -> Option<Footprint> {
    document::load_footprint(&path_of(library_root, name)?).ok()
}

/// The file in `<library_root>/Footprints` for the footprint called `name`:
/// a KiCad-style `Library:Name` looks up `Name`, and case is ignored when
/// there's no exact match.
pub fn path_of(library_root: &Path, name: &str) -> Option<PathBuf> {
    let trimmed = name.trim();
    let base = trimmed.rsplit([':', '/']).next().unwrap_or(trimmed).trim();
    if base.is_empty() {
        return None;
    }
    let dir = library_root.join("Footprints");
    let exact = dir.join(format!("{base}.{EXTENSION}"));
    if exact.is_file() {
        return Some(exact);
    }
    std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            let is_footprint = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
            is_footprint
                && path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|stem| stem.eq_ignore_ascii_case(base))
        })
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
