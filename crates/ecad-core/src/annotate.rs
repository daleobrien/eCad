//! Numbering parts on demand ("annotation"), shown as a plan of changes
//! before anything changes, so references never change behind your back.
//!
//! Two ways: **fill gaps** gives the parts with no number (R?) the lowest
//! numbers free for their prefix, leaving every other part as it is;
//! **renumber** numbers every part of each prefix afresh, 1, 2, 3…, sheet by
//! sheet and, on a sheet, by position: in rows from the top, then left to
//! right along each row.

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

use crate::geometry::Pt;
use crate::model::{Drawing, Part};
use crate::primitive::Extent;

/// How parts are numbered.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AnnotateMode {
    /// Only parts with no number get one.
    FillGaps,
    /// Every part is numbered afresh, by sheet and position.
    Renumber,
}

/// Parts whose middles are within this many millimetres up or down count as
/// one row when renumbering.
const ROW: f64 = 10.0;

/// One part's reference changing.
#[derive(Clone, Debug, PartialEq)]
pub struct Renaming {
    pub page: usize,
    pub part: Uuid,
    /// The reference before and after: "R?" → "R3", "R7" → "R2".
    pub from: String,
    pub to: String,
    /// The new number.
    pub index: i32,
    /// The middle of the part, to show it.
    pub at: Pt,
}

/// Where a part comes when renumbering: its sheet, its row from the top,
/// then how far along the row.
fn reading_order(page: usize, part: &Part) -> (usize, i64, i64) {
    let middle = part.bounds().center();
    // y is up, so the top row has the largest y.
    let row = (-middle.y / ROW).round() as i64;
    (page, row, (middle.x * 1000.0).round() as i64)
}

/// The renamings that numbering `drawing` in `mode` would make, in order of
/// prefix and new number. Empty when nothing would change.
pub fn plan(drawing: &Drawing, mode: AnnotateMode) -> Vec<Renaming> {
    // Every numbered part, grouped by prefix (case ignored).
    let mut by_prefix: BTreeMap<String, Vec<(usize, &Part)>> = BTreeMap::new();
    for (page, sheet) in drawing.pages.iter().enumerate() {
        for part in &sheet.parts {
            if let Some(info) = part.info.as_ref().filter(|i| !i.prefix.trim().is_empty()) {
                by_prefix
                    .entry(info.prefix.to_uppercase())
                    .or_default()
                    .push((page, part));
            }
        }
    }
    let mut renamings = Vec::new();
    for parts in by_prefix.into_values() {
        let numbers: Vec<(usize, &Part, i32)> = match mode {
            AnnotateMode::Renumber => {
                let mut ordered = parts;
                ordered.sort_by_key(|(page, part)| reading_order(*page, part));
                ordered
                    .into_iter()
                    .zip(1..)
                    .map(|((page, part), n)| (page, part, n))
                    .collect()
            }
            AnnotateMode::FillGaps => fill_gaps(parts),
        };
        for (page, part, index) in numbers {
            let Some(info) = part.info.as_ref() else {
                continue;
            };
            if info.index == Some(index) {
                continue;
            }
            let mut after = info.clone();
            after.index = Some(index);
            renamings.push(Renaming {
                page,
                part: part.id,
                from: info.reference(),
                to: after.reference(),
                index,
                at: part.bounds().center(),
            });
        }
    }
    renamings
}

/// The parts among `parts` (all of one prefix) with no number, each with the
/// lowest number not yet taken, in the order they're drawn.
fn fill_gaps(parts: Vec<(usize, &Part)>) -> Vec<(usize, &Part, i32)> {
    let mut taken: HashSet<i32> = parts
        .iter()
        .filter_map(|(_, part)| part.info.as_ref()?.index)
        .collect();
    let mut next = 1;
    let mut out = Vec::new();
    for (page, part) in parts {
        if part.info.as_ref().is_none_or(|i| i.index.is_some()) {
            continue;
        }
        while taken.contains(&next) {
            next += 1;
        }
        taken.insert(next);
        out.push((page, part, next));
    }
    out
}

/// Make `renamings` (from [`plan`]) in `drawing`, labels and all.
pub fn apply(drawing: &mut Drawing, renamings: &[Renaming]) {
    let new: HashMap<Uuid, i32> = renamings.iter().map(|r| (r.part, r.index)).collect();
    for page in &mut drawing.pages {
        for part in &mut page.parts {
            let Some(&index) = new.get(&part.id) else {
                continue;
            };
            if let Some(info) = part.info.as_mut() {
                info.index = Some(index);
                part.sync_labels();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, PartInfo, Primitive, PrimitiveKind};

    /// A part `prefix``index` with a little square at `x`, `y`.
    fn part(prefix: &str, index: Option<i32>, x: f64, y: f64) -> Part {
        let square = Primitive::new(
            PrimitiveKind::Rectangle,
            vec![
                Pt::new(x, y),
                Pt::new(x + 2.0, y),
                Pt::new(x + 2.0, y + 2.0),
                Pt::new(x, y + 2.0),
            ],
        );
        let info = PartInfo {
            prefix: prefix.into(),
            index,
            ..PartInfo::default()
        };
        Part::new(vec![square], Some(info))
    }

    fn drawing(pages: Vec<Vec<Part>>) -> Drawing {
        Drawing {
            pages: pages
                .into_iter()
                .enumerate()
                .map(|(i, parts)| Page {
                    name: (i + 1).to_string(),
                    parts,
                    board: None,
                })
                .collect(),
            ..Drawing::default()
        }
    }

    fn references(drawing: &Drawing) -> Vec<String> {
        drawing
            .pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .filter_map(|part| part.info.as_ref().map(|i| i.reference()))
            .collect()
    }

    #[test]
    fn filling_gaps_leaves_numbered_parts_alone() {
        let mut d = drawing(vec![vec![
            part("R", Some(2), 0.0, 0.0),
            part("R", None, 10.0, 0.0),
            part("R", None, 20.0, 0.0),
            part("C", None, 30.0, 0.0),
        ]]);
        let plan = plan(&d, AnnotateMode::FillGaps);
        let changes: Vec<(&str, &str)> = plan
            .iter()
            .map(|r| (r.from.as_str(), r.to.as_str()))
            .collect();
        assert_eq!(changes, vec![("C?", "C1"), ("R?", "R1"), ("R?", "R3")]);
        apply(&mut d, &plan);
        assert_eq!(references(&d), vec!["R2", "R1", "R3", "C1"]);
        assert!(super::plan(&d, AnnotateMode::FillGaps).is_empty());
    }

    #[test]
    fn renumbering_goes_by_sheet_then_rows_from_the_top() {
        let mut d = drawing(vec![
            vec![
                // Bottom row, then a top row whose parts sit a little apart
                // vertically, right to left as stored.
                part("R", Some(1), 0.0, 0.0),
                part("R", Some(2), 50.0, 103.0),
                part("R", Some(3), 10.0, 100.0),
            ],
            vec![part("r", Some(9), 0.0, 200.0)],
        ]);
        let plan = plan(&d, AnnotateMode::Renumber);
        apply(&mut d, &plan);
        assert_eq!(references(&d), vec!["R3", "R2", "R1", "r4"]);
        // Already in order: nothing to do.
        assert!(super::plan(&d, AnnotateMode::Renumber).is_empty());
    }
}
