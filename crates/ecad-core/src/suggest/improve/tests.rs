//! What the whole-board score counts as broken, and which routes are taken
//! up for it. (Whole runs are tried in `tests/swaps.rs`.)

use std::collections::HashMap;

use super::{beats, moves, Try, Whole};
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::kicad::import_board;
use crate::model::Drawing;
use crate::suggest::{put, suggest};
use crate::trim::clear_tracks_and_vias;

/// A board whose two connections cross, with no tracks.
fn crossed() -> (Drawing, HashMap<String, Footprint>) {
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

fn look(whole: &Whole, drawing: Drawing) -> Try {
    Try::new(whole, drawing, Vec::new(), Vec::new())
}

/// `crossed` with each connection routed as though the other weren't
/// there, so the two tracks cross.
fn clashing() -> (Drawing, HashMap<String, Footprint>) {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let mut both = bare.clone();
    for wanted in look(&whole, bare.clone()).open {
        for s in suggest(&bare, &footprints, &[wanted]) {
            put(&mut both, &s.result.expect("a way"));
        }
    }
    (both, footprints)
}

#[test]
fn of_two_routes_that_clash_the_last_laid_is_taken_up() {
    let (both, footprints) = clashing();
    let whole = Whole::new(&both, &footprints).unwrap();
    let now = look(&whole, both);
    assert_eq!(now.score.open, 0);
    assert!(now.score.broken > 0, "{}", now.score.summary());

    let routes = |d: &Drawing| {
        let page = d.board_page_index().unwrap();
        d.pages[page].board.as_ref().unwrap().routes.clone()
    };
    let last = routes(&now.drawing).pop().unwrap();
    let up = moves::at_fault(&now);
    assert!(last.tracks.iter().all(|id| up.contains(id)));
    assert_eq!(up.len(), last.tracks.len() + last.vias.len());

    // One connection left to route again, and better than the clash.
    let mut drawing = now.drawing.clone();
    moves::remove(&mut drawing, &up);
    let next = look(&whole, drawing);
    assert_eq!((next.score.broken, next.score.open), (0, 1));
    assert!(beats(&next.score, &now.score));
}

#[test]
fn copper_off_the_board_or_near_its_edge_is_broken() {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let wanted = look(&whole, bare.clone()).open;
    let mut routed = bare;
    let laying = suggest(&routed, &footprints, &wanted[..1])
        .remove(0)
        .result
        .expect("a way");
    put(&mut routed, &laying);
    assert_eq!(look(&whole, routed.clone()).score.broken, 0);

    // The board's left edge moved in: to the track's middle, so it runs
    // off, then to just short of the track.
    let points = || laying.tracks.iter().flat_map(|t| t.points.iter());
    let left = points().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let right = points().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    assert!(right - left > 1.0);
    for edge in [(left + right) / 2.0, left - 0.13] {
        let mut cut = routed.clone();
        let page = cut.board_page_index().unwrap();
        let board = cut.pages[page].board.as_mut().unwrap();
        let bounds = board.outline_bounds();
        board.outline = vec![
            Pt::new(edge, bounds.min_y()),
            Pt::new(bounds.max_x(), bounds.min_y()),
            Pt::new(bounds.max_x(), bounds.max_y()),
            Pt::new(edge, bounds.max_y()),
        ];
        let now = look(&whole, cut);
        let track = laying.tracks[0].id;
        assert!(
            now.breaks.iter().any(|ids| ids.contains(&track)),
            "edge at {edge}: {:?}",
            now.breaks
        );
        assert!(moves::at_fault(&now).contains(&track));
    }
}
