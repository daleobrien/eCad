//! Keeping the board's footprints in step with the schematic. A part that
//! has a footprint and pins gets a placement on the board as soon as it is on
//! the schematic, put in the first free space on the board (or beside it when
//! the board is full), kept clear of the others' courtyards and
//! of holes cut in the board. A part whose footprint changes keeps its place with
//! the new footprint; a part that is deleted, or loses its footprint, leaves
//! the board.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board::{Board, BoardPlacement};
use crate::geometry::{Pt, Rect};
use crate::keepout::Keepout;
use crate::model::Drawing;
use crate::units::group_id;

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

    // Each physical part that wants a footprint, in reference order. A
    // multi-unit part is one entry however many units are placed.
    struct Wanted {
        group: Uuid,
        part: Uuid,
        footprint: String,
        order: (String, i32),
    }
    let mut wanted: Vec<Wanted> = Vec::new();
    let mut seen: HashSet<Uuid> = HashSet::new();
    let mut part_group: HashMap<Uuid, Uuid> = HashMap::new();
    for part in drawing.board_parts() {
        let group = group_id(part);
        part_group.insert(part.id, group);
        let Some(info) = part.info.as_ref() else {
            continue;
        };
        let footprint = info.footprint.trim();
        if footprint.is_empty() || !seen.insert(group) {
            continue;
        }
        let order = (info.prefix.clone(), info.index.unwrap_or(i32::MAX));
        wanted.push(Wanted {
            group,
            part: part.id,
            footprint: footprint.to_string(),
            order,
        });
    }
    wanted.sort_by(|a, b| a.order.cmp(&b.order));
    let by_group: HashMap<Uuid, &Wanted> = wanted.iter().map(|w| (w.group, w)).collect();

    let mut next = board.clone();
    let mut kept: HashSet<Uuid> = HashSet::new();
    next.placements.retain(|placement| {
        let group = placement
            .group
            .or_else(|| part_group.get(&placement.part).copied());
        let Some(group) = group else {
            return false;
        };
        if !by_group.contains_key(&group) {
            return false;
        }
        kept.insert(group)
    });
    for placement in &mut next.placements {
        let group = placement
            .group
            .or_else(|| part_group.get(&placement.part).copied());
        let Some(wanted) = group.and_then(|group| by_group.get(&group)) else {
            continue;
        };
        placement.part = wanted.part;
        placement.group = Some(wanted.group);
        if placement.footprint != wanted.footprint {
            placement.footprint = wanted.footprint.clone();
        }
    }
    let size = |name: &str| bounds(name).unwrap_or(crate::footprint::Footprint::MISSING);
    let holes: Vec<Rect> = next
        .cutouts
        .iter()
        .map(|hole| hole.keepout())
        .filter(Keepout::is_area)
        .map(|hole| hole.bounds())
        .collect();
    for wanted in &wanted {
        if kept.contains(&wanted.group) {
            continue;
        }
        let local = size(&wanted.footprint);
        let taken: Vec<Rect> = next
            .placements
            .iter()
            .map(|p| p.world_rect(size(&p.footprint)))
            .chain(holes.iter().copied())
            .collect();
        let offset = free_spot(&next, local, &taken);
        next.placements.push(BoardPlacement {
            id: Uuid::new_v4(),
            part: wanted.part,
            group: Some(wanted.group),
            footprint: wanted.footprint.clone(),
            offset,
            rotation: 0.0,
            side: None,
            ..BoardPlacement::default()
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
    use crate::model::{Page, Part, PartInfo, Primitive, PrimitiveKind, Unit};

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
    fn a_mounting_hole_goes_on_the_board_and_a_drawing_does_not() {
        let mut hole = part("H", 1, "Mounting Hole M3");
        hole.items.clear();
        let mut frame = part("", 1, "");
        frame.items.clear();
        let hole_id = hole.id;
        let mut drawing = drawing(vec![hole, frame]);
        assert!(sync(&mut drawing, bounds));
        let on: Vec<_> = board(&drawing).placements.iter().map(|p| p.part).collect();
        assert_eq!(on, [hole_id]);
        // And it's still there the next time.
        assert!(!sync(&mut drawing, bounds));
        assert_eq!(board(&drawing).placements.len(), 1);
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
        let b0 = placements[0].world_rect(Rect::new(-2.0, -1.0, 4.0, 2.0));
        let b1 = placements[1].world_rect(Rect::new(-2.0, -1.0, 4.0, 2.0));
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
    fn units_of_one_part_share_a_footprint_and_keep_it_when_one_goes() {
        let group = Uuid::new_v4();
        let mut a = part("U", 1, "SOIC-8");
        a.unit = Some(Unit {
            group,
            number: 1,
            count: 2,
            name: String::new(),
        });
        let mut b = part("U", 1, "SOIC-8");
        b.unit = Some(Unit {
            group,
            number: 2,
            count: 2,
            name: String::new(),
        });
        let mut drawing = drawing(vec![a.clone(), b.clone()]);
        assert!(sync(&mut drawing, bounds));
        let placements = &board(&drawing).placements;
        assert_eq!(placements.len(), 1);
        assert_eq!(placements[0].part, a.id);
        assert_eq!(placements[0].group, Some(group));

        // Move it, then remove the unit the placement pointed at: the
        // footprint stays where it was, now belonging to the other unit.
        let moved = Pt::new(30.0, 20.0);
        drawing.pages[1].board.as_mut().unwrap().placements[0].offset = moved;
        drawing.pages[0].parts.retain(|part| part.id != a.id);
        assert!(sync(&mut drawing, bounds));
        let placements = &board(&drawing).placements;
        assert_eq!(placements.len(), 1);
        assert_eq!(placements[0].part, b.id);
        assert_eq!(placements[0].offset, moved);
        assert!(!sync(&mut drawing, bounds));
    }

    #[test]
    fn grouped_parts_get_their_footprints_back() {
        let mut drawing = drawing(vec![part("R", 1, "0805"), part("R", 2, "0805")]);
        assert!(sync(&mut drawing, bounds));
        let before: Vec<(Uuid, Pt)> = board(&drawing)
            .placements
            .iter()
            .map(|placement| (placement.part, placement.offset))
            .collect();
        assert_eq!(before.len(), 2);

        let ids: HashSet<Uuid> = drawing.pages[0].parts.iter().map(|part| part.id).collect();
        let grouped = crate::grouping::group(&mut drawing, 0, &ids).unwrap();
        // Grouped parts leave the board, taking their placements with them.
        assert!(board(&drawing).placements.is_empty());

        crate::grouping::explode(&mut drawing, 0, &HashSet::from([grouped]));
        sync(&mut drawing, bounds);
        let after: Vec<(Uuid, Pt)> = board(&drawing)
            .placements
            .iter()
            .map(|placement| (placement.part, placement.offset))
            .collect();
        assert_eq!(after, before);
    }

    #[test]
    fn nothing_happens_when_automatic_placing_is_off() {
        let mut drawing = drawing(vec![part("R", 1, "0805")]);
        drawing.pages[1].board.as_mut().unwrap().auto_place = false;
        assert!(!sync(&mut drawing, bounds));
    }
}
