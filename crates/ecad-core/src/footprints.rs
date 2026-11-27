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

/// Look up a footprint by name in `<library_root>/Footprints`.
pub fn find(library_root: &Path, name: &str) -> Option<Footprint> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let base = trimmed
        .rsplit(|c: char| c == ':' || c == '/')
        .next()
        .unwrap_or(trimmed)
        .trim();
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
