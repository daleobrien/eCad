//! Courtyards: the area each part keeps clear around itself, from its
//! footprint's courtyard layer. Two parts on the same face of the board
//! whose courtyards overlap are too close to assemble.

use std::collections::HashMap;

use uuid::Uuid;

use crate::board::{Board, BoardPlacement};
use crate::board_copper::Problem;
use crate::checks::Rule;
use crate::footprint::Footprint;
use crate::geometry::{Pt, Rect};

/// Each pair of placements whose courtyards overlap on one face of the
/// board, as a warning at the middle of the overlap. `reference` names a
/// placement's part (R12). Footprints without a courtyard aren't checked.
pub fn overlaps(
    board: &Board,
    footprints: &HashMap<String, Footprint>,
    reference: impl Fn(Uuid) -> String,
) -> Vec<Problem> {
    let mut found: Vec<Problem> = Vec::new();
    let mut reported: Vec<(Uuid, Uuid)> = Vec::new();
    for bottom in [false, true] {
        let areas = courtyards_on(board, footprints, bottom);
        for (i, (a, ra)) in areas.iter().enumerate() {
            for (b, rb) in &areas[i + 1..] {
                let Some(overlap) = intersection(*ra, *rb) else {
                    continue;
                };
                let pair = (a.id.min(b.id), a.id.max(b.id));
                if reported.contains(&pair) {
                    continue;
                }
                reported.push(pair);
                found.push(Problem {
                    tracks: Vec::new(),
                    error: false,
                    message: format!(
                        "The courtyards of {} and {} overlap",
                        reference(a.part),
                        reference(b.part)
                    ),
                    at: overlap.center(),
                    rule: Rule::CourtyardOverlap,
                    fix: None,
                    key: Rule::CourtyardOverlap.key(format!("{}:{}", pair.0, pair.1)),
                });
            }
        }
    }
    found
}

/// The courtyard of each placement on the board's `bottom` (or top) face.
fn courtyards_on<'a>(
    board: &'a Board,
    footprints: &HashMap<String, Footprint>,
    bottom: bool,
) -> Vec<(&'a BoardPlacement, Rect)> {
    board
        .placements
        .iter()
        .filter_map(|placement| {
            let footprint = footprints.get(&placement.footprint)?;
            // The footprint's front courtyard is on the face it sits on.
            let local = footprint.courtyard(bottom != placement.is_bottom())?;
            Some((placement, placement.world_rect(local)))
        })
        .collect()
}

/// Where two rectangles overlap, if they do by more than touching.
fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.max_x().min(b.max_x());
    let y1 = a.max_y().min(b.max_y());
    (x1 - x0 > 1e-6 && y1 - y0 > 1e-6).then(|| Rect::from_corners(Pt::new(x0, y0), Pt::new(x1, y1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::CopperLayer;
    use crate::footprint::{FootprintGraphic, FootprintLayer};
    use crate::model::{Primitive, PrimitiveKind};

    /// A footprint with a 4 × 2 courtyard about its origin.
    fn footprint() -> Footprint {
        let outline = Primitive::new(
            PrimitiveKind::Rectangle,
            vec![
                Pt::new(-2.0, -1.0),
                Pt::new(2.0, -1.0),
                Pt::new(2.0, 1.0),
                Pt::new(-2.0, 1.0),
            ],
        );
        Footprint {
            name: "C".into(),
            graphics: vec![FootprintGraphic {
                layer: FootprintLayer::Courtyard,
                back: false,
                item: outline,
            }],
            ..Footprint::default()
        }
    }

    fn placement(x: f64, bottom: bool) -> BoardPlacement {
        BoardPlacement {
            id: Uuid::new_v4(),
            part: Uuid::new_v4(),
            footprint: "C".into(),
            offset: Pt::new(x, 10.0),
            rotation: 0.0,
            side: bottom.then_some(CopperLayer::Bottom),
            ..BoardPlacement::default()
        }
    }

    #[test]
    fn overlapping_courtyards_on_one_face_are_reported_once() {
        let footprints = HashMap::from([("C".to_string(), footprint())]);
        let board = Board {
            placements: vec![
                placement(10.0, false),
                placement(13.0, false), // overlaps the first by 1 mm
                placement(17.0, false), // just touches the second
                placement(10.0, true),  // under the first, on the other face
            ],
            ..Board::default()
        };
        let problems = overlaps(&board, &footprints, |_| "X".into());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].at, Pt::new(11.5, 10.0));
    }

    #[test]
    fn the_keep_out_is_the_courtyard_when_there_is_one() {
        let with = footprint();
        assert_eq!(with.keep_out(), Rect::new(-2.0, -1.0, 4.0, 2.0));
        let without = Footprint::default();
        assert_eq!(without.keep_out(), without.bounds());
    }
}
