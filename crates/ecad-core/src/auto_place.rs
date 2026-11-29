//! Keeping the board's footprints in step with the schematic. A part that
//! has a footprint and pins gets a placement on the board as soon as it is on
//! the schematic, put in the first free space on the board (or beside it when
//! the board is full). A part whose footprint changes keeps its place with
//! the new footprint; a part that is deleted, or loses its footprint, leaves
//! the board.

use std::collections::HashMap;

use uuid::Uuid;

use crate::board::{Board, BoardPlacement};
use crate::geometry::{Pt, Rect};
use crate::model::Drawing;

/// Space kept around each footprint, in board millimetres.
pub const GAP: f64 = 1.0;
/// How finely free space is searched for, in board millimetres.
const STEP: f64 = 0.5;
/// How far beside a full board new footprints may go, in board millimetres.
const BESIDE: f64 = 200.0;

/// The board as it should be for `drawing`'s schematic, if that differs from
/// the board as it is. `bounds` gives a footprint's bounds by name (in
/// footprint millimetres), `None` for one not in the library.
pub fn synced(drawing: &Drawing, bounds: impl Fn(&str) -> Option<Rect>) -> Option<Board> {
    let board = drawing
        .board_page_index()
        .and_then(|i| drawing.pages[i].board.as_ref())?;
    if !board.auto_place {
        return None;
    }

    // Each part that wants a footprint, in reference order.
    let mut wanted: Vec<(Uuid, String, (String, i32))> = Vec::new();
    for part in drawing.board_parts() {
        let Some(info) = part.info.as_ref() else {
            continue;
        };
        let footprint = info.footprint.trim();
        if footprint.is_empty() || wanted.iter().any(|(id, ..)| *id == part.id) {
            continue;
        }
        let order = (info.prefix.clone(), info.index.unwrap_or(i32::MAX));
        wanted.push((part.id, footprint.to_string(), order));
    }
    wanted.sort_by(|a, b| a.2.cmp(&b.2));
    let footprint_of: HashMap<Uuid, &str> = wanted
        .iter()
        .map(|(id, name, _)| (*id, name.as_str()))
        .collect();

    let mut next = board.clone();
    next.placements
        .retain(|p| footprint_of.contains_key(&p.part));
    for placement in &mut next.placements {
        if let Some(name) = footprint_of.get(&placement.part) {
            if placement.footprint != *name {
                placement.footprint = name.to_string();
            }
        }
    }
    let size = |name: &str| bounds(name).unwrap_or(Rect::new(-1.0, -1.0, 2.0, 2.0));
    for (part, name, _) in &wanted {
        if next.placements.iter().any(|p| p.part == *part) {
            continue;
        }
        let local = size(name);
        let taken: Vec<Rect> = next
            .placements
            .iter()
            .map(|p| placed(size(&p.footprint), p))
            .collect();
        let offset = free_spot(&next, local, &taken);
        next.placements.push(BoardPlacement {
            id: Uuid::new_v4(),
            part: *part,
            footprint: name.clone(),
            offset,
            rotation: 0.0,
            side: None,
        });
    }
    (next != *board).then_some(next)
}

/// Bring `drawing`'s board in step with its schematic; whether it changed.
pub fn sync(drawing: &mut Drawing, bounds: impl Fn(&str) -> Option<Rect>) -> bool {
    let Some(board) = synced(drawing, bounds) else {
        return false;
    };
    let Some(index) = drawing.board_page_index() else {
        return false;
    };
    drawing.pages[index].board = Some(board);
    true
}

/// `local` (footprint millimetres) where `placement` puts it on the board.
fn placed(local: Rect, placement: &BoardPlacement) -> Rect {
    let corners = [
        Pt::new(local.x, local.y),
        Pt::new(local.max_x(), local.y),
        Pt::new(local.max_x(), local.max_y()),
        Pt::new(local.x, local.max_y()),
    ];
    corners
        .iter()
        .map(|c| placement.world(*c))
        .fold(None, |r: Option<Rect>, p| {
            let point = Rect::new(p.x, p.y, 0.0, 0.0);
            Some(r.map_or(point, |r| r.union(point)))
        })
        .unwrap_or(local)
}

/// Where to put a footprint with bounds `local`, unturned on the top: the
/// first space, row by row from the board's top left, clear of `taken`; else
/// the first such space beside the board, to its right.
fn free_spot(board: &Board, local: Rect, taken: &[Rect]) -> Pt {
    let area = board.outline_bounds();
    let beside = Rect::new(area.max_x() + GAP, area.y, BESIDE, area.h.max(local.h));
    let corner = search(area, local, taken)
        .or_else(|| search(beside, local, taken))
        .unwrap_or(Pt::new(beside.x + GAP, beside.max_y() - GAP - local.h));
    Pt::new(corner.x - local.x, corner.y - local.y)
}

/// The lower left corner of the first `local`-sized space in `area` that
/// keeps [`GAP`] from `area`'s edges and from every rectangle in `taken`.
fn search(area: Rect, local: Rect, taken: &[Rect]) -> Option<Pt> {
    let (w, h) = (local.w, local.h);
    let mut top = area.max_y() - GAP;
    while top - h >= area.y + GAP - 1e-9 {
        let mut x = area.x + GAP;
        while x + w <= area.max_x() - GAP + 1e-9 {
            let spot = Rect::new(x, top - h, w, h);
            let clear = taken.iter().all(|t| !overlaps(spot.inset(GAP), *t));
            if clear {
                return Some(Pt::new(spot.x, spot.y));
            }
            x += STEP;
        }
        top -= STEP;
    }
    None
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.max_x() && b.x < a.max_x() && a.y < b.max_y() && b.y < a.max_y()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, Part, PartInfo, Primitive, PrimitiveKind};

    fn part(prefix: &str, index: i32, footprint: &str) -> Part {
        let pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::ORIGIN]);
        Part::new(
            vec![pin],
            Some(PartInfo {
                prefix: prefix.into(),
                index: Some(index),
                footprint: footprint.into(),
                ..PartInfo::default()
            }),
        )
    }

    fn drawing(parts: Vec<Part>) -> Drawing {
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = parts;
        drawing.pages.push(Page {
            board: Some(Board::default()), // 80 × 50 from the origin
            ..Page::new("Board")
        });
        drawing
    }

    fn board(drawing: &Drawing) -> &Board {
        drawing.pages[1].board.as_ref().unwrap()
    }

    /// Every footprint 4 × 2, centred on its origin.
    fn bounds(_: &str) -> Option<Rect> {
        Some(Rect::new(-2.0, -1.0, 4.0, 2.0))
    }

    #[test]
    fn new_parts_go_in_reference_order_from_the_top_left_without_overlapping() {
        let mut drawing = drawing(vec![part("R", 2, "0805"), part("R", 1, "0805")]);
        assert!(sync(&mut drawing, bounds));
        let placements = &board(&drawing).placements;
        assert_eq!(placements.len(), 2);
        let r1 = drawing.pages[0].parts[1].id;
        assert_eq!(placements[0].part, r1);
        // The first sits a gap in from the top left corner.
        assert_eq!(placements[0].offset, Pt::new(3.0, 48.0));
        // The next is beside it, a gap clear of its gap.
        let b0 = placed(Rect::new(-2.0, -1.0, 4.0, 2.0), &placements[0]);
        let b1 = placed(Rect::new(-2.0, -1.0, 4.0, 2.0), &placements[1]);
        assert!(!overlaps(b0.inset(GAP), b1));
        assert_eq!(placements[1].offset.y, 48.0);
        // In step now, so nothing more to do.
        assert!(!sync(&mut drawing, bounds));
    }

    #[test]
    fn a_moved_footprint_stays_put_when_its_footprint_changes() {
        let mut drawing = drawing(vec![part("U", 1, "SOIC-8")]);
        sync(&mut drawing, bounds);
        let moved = Pt::new(30.0, 20.0);
        drawing.pages[1].board.as_mut().unwrap().placements[0].offset = moved;
        drawing.pages[0].parts[0].info.as_mut().unwrap().footprint = "TSSOP-8".into();
        assert!(sync(&mut drawing, bounds));
        let placement = &board(&drawing).placements[0];
        assert_eq!(
            (placement.offset, placement.footprint.as_str()),
            (moved, "TSSOP-8")
        );
    }

    #[test]
    fn parts_without_footprints_or_gone_from_the_schematic_leave_the_board() {
        let mut drawing = drawing(vec![part("R", 1, "0805"), part("C", 1, "0603")]);
        sync(&mut drawing, bounds);
        drawing.pages[0].parts[0].info.as_mut().unwrap().footprint = " ".into();
        drawing.pages[0].parts.remove(1);
        assert!(sync(&mut drawing, bounds));
        assert!(board(&drawing).placements.is_empty());
    }

    #[test]
    fn a_full_board_puts_new_footprints_beside_it() {
        let mut drawing = drawing(vec![part("U", 1, "QFP")]);
        let huge = |_: &str| Some(Rect::new(0.0, 0.0, 90.0, 10.0));
        sync(&mut drawing, huge);
        assert!(board(&drawing).placements[0].offset.x > 80.0);
    }

    #[test]
    fn nothing_happens_when_automatic_placing_is_off() {
        let mut drawing = drawing(vec![part("R", 1, "0805")]);
        drawing.pages[1].board.as_mut().unwrap().auto_place = false;
        assert!(!sync(&mut drawing, bounds));
    }
}
