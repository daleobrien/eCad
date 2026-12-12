//! Placements whose footprint can't be found: the part has a footprint name
//! the library has no file for (a typo, or a KiCad library name for a
//! footprint never imported). They still sit on the board, as a marked box,
//! so they can be moved and given another footprint.

use std::collections::HashMap;

use uuid::Uuid;

use crate::board::Board;
use crate::board_copper::Problem;
use crate::checks::Rule;
use crate::footprint::Footprint;

/// A warning for each placement whose footprint isn't in `footprints`.
/// `reference` names a placement's part (R12).
pub fn missing_footprints(
    board: &Board,
    footprints: &HashMap<String, Footprint>,
    reference: impl Fn(Uuid) -> String,
) -> Vec<Problem> {
    board
        .placements
        .iter()
        .filter(|p| !footprints.contains_key(&p.footprint))
        .map(|p| Problem {
            tracks: Vec::new(),
            error: false,
            message: format!(
                "{}'s footprint \"{}\" isn't in the library",
                reference(p.part),
                p.footprint
            ),
            at: p.offset,
            rule: Rule::MissingFootprint,
            fix: None,
            key: Rule::MissingFootprint.key(p.id),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::BoardPlacement;
    use crate::geometry::Pt;

    #[test]
    fn a_placement_without_its_footprint_is_reported() {
        let placement = |name: &str| BoardPlacement {
            id: Uuid::new_v4(),
            part: Uuid::new_v4(),
            footprint: name.into(),
            offset: Pt::new(3.0, 4.0),
            rotation: 0.0,
            side: None,
            ..BoardPlacement::default()
        };
        let board = Board {
            placements: vec![placement("0603"), placement("Lib:Gone")],
            ..Board::default()
        };
        let footprints = HashMap::from([("0603".to_string(), Footprint::default())]);
        let problems = missing_footprints(&board, &footprints, |_| "U1".into());
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].at, Pt::new(3.0, 4.0));
        assert!(
            problems[0].message.contains("Lib:Gone"),
            "{}",
            problems[0].message
        );
    }
}
