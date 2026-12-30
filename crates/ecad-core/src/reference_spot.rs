//! Where a part's reference is printed when its footprint places none: in
//! the part's middle if no bare pad or hole there would cut it, or else
//! beside the part. A part whose reference is hidden has none. Worked out for the whole board at once, so the board
//! view, the Gerbers and the examples' pictures agree; never saved.

use std::collections::HashMap;

use uuid::Uuid;

use crate::board::{Board, BoardPlacement, Footprint, FootprintLayer};
use crate::geometry::{polygon_contains, Pt, Rect};
use crate::gerber::silk_strokes;
use crate::model::Drawing;

/// The least height a reference is printed at, and the most, millimetres.
const SIZES: (f64, f64) = (0.8, 1.5);
/// How far a reference keeps from a solder-mask opening.
const FROM_PADS: f64 = 0.1;
/// How far one beside its part keeps from it, and from the board's edge.
const BESIDE: f64 = 0.25;
/// Places tried across a part, each way, for one with no room beside it.
const ACROSS: i32 = 12;

/// A reference's middle, and its height, board millimetres.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ReferenceSpot {
    pub at: Pt,
    pub size: f64,
}

/// How wide the pen is for silkscreen text `size` tall.
pub fn silk_pen(size: f64) -> f64 {
    (size * 0.14).max(0.1)
}

/// The room `words` take up, `size` tall, about their middle.
fn words_room(words: &str, size: f64) -> (f64, f64) {
    let half = silk_strokes(words, size, Pt::ORIGIN, false)
        .iter()
        .flat_map(|run| run.flat())
        .fold(0.0_f64, |x, p| x.max(p.x.abs()));
    let pen = silk_pen(size);
    (2.0 * half + pen, size + pen)
}

fn around(at: Pt, (w, h): (f64, f64)) -> Rect {
    Rect::new(at.x - w / 2.0, at.y - h / 2.0, w, h)
}

/// Boxes round the solder mask's openings, and the bare holes, a part has on
/// one face, with the room a reference keeps from them.
fn openings(placement: &BoardPlacement, footprint: &Footprint, bottom: bool) -> Vec<Rect> {
    let pads = footprint.pads.iter();
    pads.filter(|pad| pad.unplated || pad.drill.is_some() || pad.on_bottom(placement) == bottom)
        .filter_map(|pad| {
            let grow = match pad.mask_grow() {
                Some(grow) => grow,
                None if pad.unplated => 0.0,
                None => return None,
            };
            let points = pad.outline(16).into_iter().map(|p| placement.world(p));
            points
                .map(|p| Rect::new(p.x, p.y, 0.0, 0.0))
                .reduce(|a, b| a.union(b))
                .map(|r| r.inset(grow + FROM_PADS))
        })
        .collect()
}

/// A part whose footprint is in the library, on the board.
struct Placed<'a> {
    placement: &'a BoardPlacement,
    footprint: &'a Footprint,
    bounds: Rect,
}

/// [`reference_spots`] on `drawing`'s `board`, by its parts' own labels.
pub fn drawing_spots(
    drawing: &Drawing,
    board: &Board,
    footprints: &HashMap<String, Footprint>,
) -> HashMap<Uuid, ReferenceSpot> {
    let labels: HashMap<Uuid, (String, String)> = board
        .placements
        .iter()
        .filter_map(|placement| {
            let info = drawing.placement_part(placement)?.info.as_ref()?;
            Some((placement.id, (info.reference(), info.value.clone())))
        })
        .collect();
    reference_spots(board, footprints, |placement| {
        let (reference, value) = labels.get(&placement.id)?;
        Some((reference.as_str(), value.as_str()))
    })
}

/// Where the reference of each part goes whose footprint places none, by
/// placement. `label` gives a part's reference and value.
pub fn reference_spots<'a>(
    board: &Board,
    footprints: &HashMap<String, Footprint>,
    label: impl Fn(&BoardPlacement) -> Option<(&'a str, &'a str)>,
) -> HashMap<Uuid, ReferenceSpot> {
    let placed: Vec<Placed> = board
        .placements
        .iter()
        .filter_map(|placement| {
            let footprint = footprints.get(&placement.footprint)?;
            let bounds = footprint.placed_bounds(placement);
            Some(Placed {
                placement,
                footprint,
                bounds,
            })
        })
        .collect();
    let near = |area: Rect, bottom: bool| -> Vec<Rect> {
        placed
            .iter()
            .filter(|p| p.bounds.inset(1.0).intersects(&area))
            .flat_map(|p| openings(p.placement, p.footprint, bottom))
            .filter(|r| r.intersects(&area))
            .collect()
    };

    let mut spots = HashMap::new();
    // Text already printed, by face, and the references with no room in
    // their part's middle.
    let mut printed: [Vec<Rect>; 2] = [Vec::new(), Vec::new()];
    let mut crowded = Vec::new();
    for (index, part) in placed.iter().enumerate() {
        let labels = label(part.placement);
        let mut named = false;
        for text in &part.footprint.texts {
            if text.layer != FootprintLayer::Silk || text.hidden {
                continue;
            }
            let Some(words) = part.placement.shown_text(text, labels) else {
                continue;
            };
            named |= labels.is_some_and(|l| l.0 == words);
            let bottom = part.placement.is_bottom() != text.back;
            let room = words_room(&words, text.size);
            printed[usize::from(bottom)].push(around(part.placement.world(text.at), room));
        }
        let wanted = !named && !part.placement.hide_reference;
        let Some((reference, _)) = labels.filter(|l| wanted && !l.0.is_empty()) else {
            continue;
        };
        let bottom = part.placement.is_bottom();
        let at = part.bounds.center();
        let full = (part.bounds.w.min(part.bounds.h) * 0.45).clamp(SIZES.0, SIZES.1);
        let pads = near(around(at, words_room(reference, full)), bottom);
        let clear = [full, SIZES.0].into_iter().find(|size| {
            let area = around(at, words_room(reference, *size));
            !pads.iter().any(|pad| pad.intersects(&area))
        });
        let spot = ReferenceSpot {
            at,
            size: clear.unwrap_or(full),
        };
        // Kept there if there's nowhere better.
        spots.insert(part.placement.id, spot);
        if clear.is_some() {
            printed[usize::from(bottom)].push(around(at, words_room(reference, spot.size)));
        } else {
            crowded.push((index, reference, full));
        }
    }

    for (index, reference, full) in crowded {
        let part = &placed[index];
        let bottom = part.placement.is_bottom();
        let face = usize::from(bottom);
        let most = words_room(reference, full);
        let area = part.bounds.inset(BESIDE + most.0.max(most.1));
        let pads = near(area, bottom);
        // What else is on this face: other parts, and text.
        let others: Vec<Rect> = placed
            .iter()
            .enumerate()
            .filter(|(i, p)| *i != index && p.bounds.intersects(&area) && on_face(p, bottom))
            .map(|(_, p)| p.bounds)
            .chain(printed[face].iter().copied())
            .collect();
        let on_board = |area: &Rect| {
            let area = area.inset(BESIDE);
            board.outline.len() < 3
                || [
                    Pt::new(area.min_x(), area.min_y()),
                    Pt::new(area.max_x(), area.min_y()),
                    Pt::new(area.max_x(), area.max_y()),
                    Pt::new(area.min_x(), area.max_y()),
                ]
                .iter()
                .all(|p| polygon_contains(&board.outline, *p))
        };
        let clear = |spot: &ReferenceSpot, alone: bool| {
            let area = around(spot.at, words_room(reference, spot.size));
            !pads.iter().any(|r| r.intersects(&area))
                && !(alone && others.iter().any(|r| r.intersects(&area)))
                && on_board(&area)
        };
        let sizes = [full, SIZES.0];
        let beside: Vec<ReferenceSpot> = sizes
            .iter()
            .flat_map(|size| spots_beside(part.bounds, words_room(reference, *size), *size))
            .collect();
        let over = spots_over(part.bounds);
        // Beside the part with nothing there, over it, or beside it over
        // something else's drawing: anywhere but on a pad.
        let found = beside
            .iter()
            .find(|spot| clear(spot, true))
            .or_else(|| over.iter().find(|spot| clear(spot, false)))
            .or_else(|| beside.iter().find(|spot| clear(spot, false)));
        let id = part.placement.id;
        if let Some(spot) = found {
            spots.insert(id, *spot);
        }
        let spot = spots[&id];
        printed[face].push(around(spot.at, words_room(reference, spot.size)));
    }
    spots
}

/// Whether the part is on this face, or has silkscreen there.
fn on_face(part: &Placed, bottom: bool) -> bool {
    let flipped = part.placement.is_bottom();
    let mut graphics = part.footprint.graphics.iter();
    flipped == bottom
        || graphics.any(|g| g.layer == FootprintLayer::Silk && (flipped != g.back) == bottom)
}

/// Places for words taking `room` outside `part`: above it, below, right
/// and left, first in the middle of that side and then towards its ends.
fn spots_beside(part: Rect, room: (f64, f64), size: f64) -> Vec<ReferenceSpot> {
    let c = part.center();
    let up = part.h / 2.0 + BESIDE + room.1 / 2.0;
    let out = part.w / 2.0 + BESIDE + room.0 / 2.0;
    // As far as lining up with the part's own end.
    let slide = Pt::new(
        ((part.w - room.0) / 2.0).abs(),
        ((part.h - room.1) / 2.0).abs(),
    );
    let mut spots = Vec::new();
    for along in [0.0, -1.0, 1.0] {
        for off in [
            Pt::new(slide.x * along, up),
            Pt::new(slide.x * along, -up),
            Pt::new(out, slide.y * along),
            Pt::new(-out, slide.y * along),
        ] {
            spots.push(ReferenceSpot { at: c + off, size });
        }
    }
    spots
}

/// Places over `part`, the nearest its middle first, for small words.
fn spots_over(part: Rect) -> Vec<ReferenceSpot> {
    let c = part.center();
    let step = |i: i32, length: f64| f64::from(i) / f64::from(ACROSS) * length;
    let mut spots: Vec<ReferenceSpot> = (-ACROSS / 2..=ACROSS / 2)
        .flat_map(|i| (-ACROSS / 2..=ACROSS / 2).map(move |j| (i, j)))
        .map(|(i, j)| ReferenceSpot {
            at: c + Pt::new(step(i, part.w), step(j, part.h)),
            size: SIZES.0,
        })
        .collect();
    spots.sort_by(|a, b| a.at.distance(c).total_cmp(&b.at.distance(c)));
    spots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{CopperLayer, Pad, PadShape};
    use crate::model::Size;

    fn pad(x: f64, y: f64, across: f64) -> Pad {
        Pad {
            center: Pt::new(x, y),
            size: Size::new(across, across),
            ..Pad::default()
        }
    }

    /// Parts at the places given, each with `pads`, on a 40 mm board.
    fn spots(pads: Vec<Pad>, at: &[Pt], bottom: bool) -> Vec<ReferenceSpot> {
        let placements: Vec<BoardPlacement> = at
            .iter()
            .enumerate()
            .map(|(i, at)| BoardPlacement {
                id: Uuid::from_u128(i as u128 + 1),
                footprint: "F".into(),
                offset: *at,
                side: bottom.then_some(CopperLayer::Bottom),
                ..BoardPlacement::default()
            })
            .collect();
        let board = Board {
            outline: vec![
                Pt::ORIGIN,
                Pt::new(40.0, 0.0),
                Pt::new(40.0, 40.0),
                Pt::new(0.0, 40.0),
            ],
            placements,
            ..Board::default()
        };
        let footprint = Footprint {
            pads,
            ..Footprint::default()
        };
        let footprints = HashMap::from([("F".to_string(), footprint)]);
        let found = reference_spots(&board, &footprints, |_| Some(("R12", "")));
        board.placements.iter().map(|p| found[&p.id]).collect()
    }

    fn room(spot: ReferenceSpot) -> Rect {
        around(spot.at, words_room("R12", spot.size))
    }

    #[test]
    fn a_reference_with_room_stays_in_the_middle() {
        let at = Pt::new(20.0, 20.0);
        let wide = vec![pad(-5.0, 0.0, 1.0), pad(5.0, 0.0, 1.0)];
        assert_eq!(spots(wide, &[at], false)[0].at, at);
        // A pad the mask covers is printed on.
        let mut covered = pad(0.0, 0.0, 2.0);
        covered.no_mask = true;
        assert_eq!(spots(vec![covered], &[at], false)[0].at, at);
    }

    #[test]
    fn a_reference_over_a_pad_goes_beside_the_part() {
        for bottom in [false, true] {
            let at = Pt::new(20.0, 20.0);
            let spot = spots(vec![pad(0.0, 0.0, 2.0)], &[at], bottom)[0];
            assert!(spot.at.y > 21.0 && (spot.at.x - 20.0).abs() < 1e-9);
            // No room above, by the board's edge: below.
            let spot = spots(vec![pad(0.0, 0.0, 2.0)], &[Pt::new(20.0, 38.5)], bottom)[0];
            assert!(spot.at.y < 37.5);
        }
    }

    #[test]
    fn a_reference_keeps_off_a_bare_hole_whatever_its_mask() {
        let mut hole = pad(0.0, 0.0, 3.0);
        hole.shape = PadShape::Circle;
        hole.drill = Some(3.0);
        hole.unplated = true;
        hole.no_mask = true;
        let spot = spots(vec![hole], &[Pt::new(20.0, 20.0)], false)[0];
        assert!(spot.at.distance(Pt::new(20.0, 20.0)) > 1.5);
    }

    #[test]
    fn references_keep_off_other_parts_and_each_other() {
        // A column of parts with just enough between them for one line.
        let at: Vec<Pt> = (0..5)
            .map(|i| Pt::new(20.0, 10.0 + 3.6 * f64::from(i)))
            .collect();
        let found = spots(vec![pad(0.0, 0.0, 2.0)], &at, false);
        for (i, spot) in found.iter().enumerate() {
            let words = room(*spot);
            for p in &at {
                assert!(!words.intersects(&around(*p, (2.0, 2.0))), "{found:?}");
            }
            for other in &found[i + 1..] {
                assert!(!words.intersects(&room(*other)), "{found:?}");
            }
        }
    }

    #[test]
    fn with_nowhere_to_go_it_stays_in_the_middle() {
        let at = Pt::new(20.0, 20.0);
        assert_eq!(spots(vec![pad(0.0, 0.0, 39.0)], &[at], false)[0].at, at);
    }
}
