//! Finding a footprint file in a library.
//!
//! Footprints live in `<library>/Footprints` and the folders in it, as
//! `<Name>.ecadfoot`. The folders are only for finding one's way ([`list`]):
//! a part refers to a footprint by its name alone, so a file can move from one
//! folder to another. Its Footprint field may be KiCad-style `Library:Name`;
//! only the last segment is matched, case-insensitively, like the Swift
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
use crate::disk;
use crate::document;
use crate::model::Drawing;

pub const EXTENSION: &str = "ecadfoot";

/// The folder in a library its footprints are in.
pub const FOLDER: &str = "Footprints";

/// A footprint file in a library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    /// The folders it's in and its name, below `Footprints`: `Connectors/USB-C`.
    pub rel: String,
    pub path: PathBuf,
}

/// The footprints in `<library_root>/Footprints` and its folders, in the
/// order they're shown: each folder's own folders first, then its footprints,
/// both by name ignoring case. Of two with the same name only the one parts
/// would get is listed: the one in the fewest folders, or else the first.
pub fn list(library_root: &Path) -> Vec<Listed> {
    let mut all = Vec::new();
    list_into(&library_root.join(FOLDER), "", &mut all);
    let depth = |listed: &Listed| listed.rel.matches('/').count();
    let mut first: HashMap<String, (usize, usize)> = HashMap::new();
    for (i, listed) in all.iter().enumerate() {
        let this = (depth(listed), i);
        let best = first.entry(listed.name.to_lowercase()).or_insert(this);
        *best = this.min(*best);
    }
    let mut at = 0..;
    all.retain(|listed| Some(first[&listed.name.to_lowercase()].1) == at.next());
    all
}

fn list_into(dir: &Path, inside: &str, out: &mut Vec<Listed>) {
    let Ok(mut paths) = disk::list(dir) else {
        return;
    };
    let key = |path: &PathBuf| {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        (name.to_lowercase(), path.clone())
    };
    paths.sort_by_cached_key(key);
    let (folders, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|path| disk::is_dir(path));
    for folder in folders {
        if let Some(name) = folder.file_name().and_then(|n| n.to_str()) {
            list_into(&folder, &format!("{inside}{name}/"), out);
        }
    }
    for path in files {
        let is_footprint = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
        let name = path.file_stem().and_then(|stem| stem.to_str());
        if let Some(name) = name.filter(|_| is_footprint) {
            out.push(Listed {
                name: name.to_string(),
                rel: format!("{inside}{name}"),
                path: path.clone(),
            });
        }
    }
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
/// names ([`list`]), matched as [`path_of`] matches a file.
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

/// Look up a footprint by name in `<library_root>/Footprints` and its folders.
pub fn find(library_root: &Path, name: &str) -> Option<Footprint> {
    document::load_footprint(&path_of(library_root, name)?).ok()
}

/// The file in `<library_root>/Footprints`, or a folder in it, for the
/// footprint called `name`: a KiCad-style `Library:Name` looks up `Name`, and
/// case is ignored. One that's in no folder comes first.
pub fn path_of(library_root: &Path, name: &str) -> Option<PathBuf> {
    let trimmed = name.trim();
    let base = trimmed.rsplit([':', '/']).next().unwrap_or(trimmed).trim();
    if base.is_empty() {
        return None;
    }
    let exact = library_root
        .join(FOLDER)
        .join(format!("{base}.{EXTENSION}"));
    if disk::is_file(&exact) {
        return Some(exact);
    }
    let base = base.to_lowercase();
    let mut listed = list(library_root).into_iter();
    listed
        .find(|listed| listed.name.to_lowercase() == base)
        .map(|listed| listed.path)
}

/// Where to save a new footprint called `name`: over the one there is, in
/// whichever folder that's in, or else in `folder`, below `Footprints`.
pub fn path_for(library_root: &Path, folder: &str, name: &str) -> PathBuf {
    path_of(library_root, name).unwrap_or_else(|| {
        let folder = library_root.join(FOLDER).join(folder);
        folder.join(format!("{name}.{EXTENSION}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library with `files` in its `Footprints`, each holding nothing.
    fn library(tag: &str, files: &[&str]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ecad-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        for file in files {
            let path = root.join(FOLDER).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        root
    }

    fn rels(root: &Path) -> Vec<String> {
        list(root).into_iter().map(|listed| listed.rel).collect()
    }

    #[test]
    fn footprints_are_listed_folders_first_ignoring_case() {
        let root = library(
            "footprints-listed",
            &[
                "sot-23.ecadfoot",
                "0805.ECADFOOT",
                "QFN-16.ecadfoot",
                "notes.txt",
                "chips/DIP-8.ecadfoot",
                "Boards/XIAO/XIAO-DIP.ecadfoot",
                "Boards/Nano.ecadfoot",
            ],
        );
        let shown = [
            "Boards/XIAO/XIAO-DIP",
            "Boards/Nano",
            "chips/DIP-8",
            "0805",
            "QFN-16",
            "sot-23",
        ];
        assert_eq!(rels(&root), shown);
        assert!(list(&root.join("missing")).is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_footprint_is_found_in_any_folder() {
        let files = ["a/SMA.ecadfoot", "a/b/0603.ecadfoot", "z/0603.ecadfoot"];
        let root = library("footprints-found", &files);
        let at = |rel: &str| root.join(FOLDER).join(format!("{rel}.ecadfoot"));
        assert_eq!(path_of(&root, "Diodes:sma"), Some(at("a/SMA")));
        // Two by one name: parts get the one in the fewest folders.
        assert_eq!(path_of(&root, "0603"), Some(at("z/0603")));
        assert_eq!(rels(&root), ["a/SMA", "z/0603"]);
        std::fs::write(at("0603"), b"").unwrap();
        assert_eq!(path_of(&root, "0603"), Some(at("0603")));
        assert_eq!(rels(&root), ["a/SMA", "0603"]);
        // A new one goes where it's asked to; one there is stays put.
        assert_eq!(path_for(&root, "Imported", "SMA"), at("a/SMA"));
        assert_eq!(path_for(&root, "Imported", "SMB"), at("Imported/SMB"));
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
