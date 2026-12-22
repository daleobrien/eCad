//! The rules a fab would fail that routed copper breaks, as Design Check
//! finds them: what Route's ways ([`super::Candidate::clashes`]) and
//! Improve's boards ([`super::improve::BoardScore`]) are ranked by first.

use std::collections::{HashMap, HashSet};

use crate::board::Board;
use crate::board_copper::{BoardCopper, Problem};
use crate::checks::Rule;
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::rules::NetLimits;

/// The rules counted: what a fab would fail that a route can break.
const FAILS: [Rule; 5] = [
    Rule::TooClose,
    Rule::NarrowForFab,
    Rule::TrackOffBoard,
    Rule::NearEdge,
    Rule::InKeepout,
];

/// The [`FAILS`] broken on `board`, whose copper is `copper`.
pub(super) fn breaks(
    board: &Board,
    copper: &BoardCopper,
    limits: &NetLimits,
    footprints: &HashMap<String, Footprint>,
) -> Vec<Problem> {
    let mut problems = copper.problems(board, limits, |_| String::new());
    problems.extend(crate::dfm::near_edge(board, copper, limits.fab.edge));
    problems.extend(crate::keepout::problems(board, copper, footprints));
    problems.retain(|p| FAILS.contains(&p.rule));
    problems
}

/// The keys of the [`breaks`] on `drawing`'s board, its pours not looked at.
pub(super) fn keys(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> HashSet<String> {
    let board = drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref());
    let Some(board) = board else {
        return HashSet::new();
    };
    let limits = NetLimits::new(drawing, &Netlist::new(drawing), board);
    let copper = BoardCopper::new(drawing, footprints);
    breaks(board, &copper, &limits, footprints)
        .into_iter()
        .map(|p| p.key)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{CopperLayer, Track, Via};
    use crate::connections::Connections;
    use crate::geometry::Pt;
    use crate::kicad::import_board;
    use crate::suggest::candidates::score;
    use crate::suggest::suggest;
    use crate::trim::clear_tracks_and_vias;

    /// A board with two connections to route and no tracks.
    fn bare() -> (Drawing, HashMap<String, Footprint>) {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/kicad/crossed.kicad_pcb"
        );
        let text = std::fs::read_to_string(path).expect("the fixture");
        let import = import_board(&text, "crossed").expect("it imports");
        let mut drawing = import.drawing;
        clear_tracks_and_vias(&mut drawing);
        (drawing, import.footprints)
    }

    fn board(drawing: &mut Drawing) -> &mut Board {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.as_mut().unwrap()
    }

    #[test]
    fn a_gap_short_by_less_than_design_check_minds_isnt_counted() {
        // Two tracks alone on a big board, `short` nearer than they may be.
        let short = |short: f64| {
            let (mut drawing, _) = bare();
            let limits = NetLimits::new(
                &drawing,
                &Netlist::new(&drawing),
                board(&mut drawing.clone()),
            );
            let apart = limits.gap_between(None, None) + 0.2 - short;
            let on = board(&mut drawing);
            on.placements.clear();
            on.outline = [(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (0.0, 50.0)]
                .map(|(x, y)| Pt::new(x, y))
                .to_vec();
            for y in [20.0, 20.0 + apart] {
                let points = vec![Pt::new(10.0, y), Pt::new(30.0, y)];
                on.tracks.push(Track::new(CopperLayer::Top, 0.2, points));
            }
            keys(&drawing, &HashMap::new()).len()
        };
        assert_eq!(short(0.0), 0);
        assert_eq!(short(0.0009), 0);
        assert_eq!(short(0.002), 1);
    }

    #[test]
    fn a_way_is_charged_for_via_holes_too_close_but_not_for_what_was_there() {
        let (mut drawing, footprints) = bare();
        let wanted: Vec<_> =
            Connections::pairs(&Connections::new(&BoardCopper::new(&drawing, &footprints)).list);
        let mut found = suggest(&drawing, &footprints, &wanted);
        let had = keys(&drawing, &footprints);
        let clean = score(&drawing, &footprints, &had, "", found.clone());
        assert_eq!(clean.clashes, 0);

        // Two vias on a route's track, one's hole in the other's.
        let laying = found[0].result.as_mut().expect("a way");
        let (a, b) = (laying.tracks[0].points[0], laying.tracks[0].points[1]);
        let via = |at: Pt| Via {
            id: uuid::Uuid::new_v4(),
            at,
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        };
        let middle = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        laying.vias = vec![via(middle), via(Pt::new(middle.x + 0.1, middle.y))];
        let doubled = score(&drawing, &footprints, &had, "", found.clone());
        assert!(doubled.clashes > 0);

        // Two such on the board to begin with aren't the way's doing.
        let on = board(&mut drawing);
        let far = on.outline_bounds();
        for step in [0.0, 0.1] {
            on.vias
                .push(via(Pt::new(far.max_x() - 1.5 - step, far.max_y() - 1.5)));
        }
        let had = keys(&drawing, &footprints);
        assert!(!had.is_empty());
        let way = score(&drawing, &footprints, &had, "", clean.suggestions);
        assert_eq!(way.clashes, 0);
    }
}
