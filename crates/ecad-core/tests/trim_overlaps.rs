//! Trim Dead Copper keeps copper the board counts as joined though no
//! corner of a track is there: a via on the middle of a track, a track
//! over a pad's edge, two tracks crossing. It once took the inner track
//! between two switches' pads on a real board, its via 0.1 mm off its line.

mod common;

use common::{board_of, pour_board, pour_footprints, SMD};
use ecad_core::trim::{trim_dead_copper, Trimmed};
use ecad_core::{BoardCopper, CopperLayer, Pt, Track, Via};
use uuid::Uuid;

/// Two top pads on one net, level with each other.
const A: Pt = Pt { x: 10.0, y: 20.0 };
const B: Pt = Pt { x: 40.0, y: 20.0 };

fn track(layer: CopperLayer, points: &[(f64, f64)]) -> Track {
    let points = points.iter().map(|&(x, y)| Pt::new(x, y)).collect();
    Track::new(layer, 0.25, points)
}

fn via(x: f64, y: f64) -> Via {
    Via {
        id: Uuid::new_v4(),
        at: Pt::new(x, y),
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    }
}

/// What trimming takes off a board whose `tracks` and `vias` join A and B,
/// and its tracks after; they're joined still, and there's no more to trim.
fn trimmed(tracks: Vec<Track>, vias: Vec<Via>) -> (Trimmed, Vec<Track>) {
    let mut drawing = pour_board(&[(SMD, A), (SMD, B)], false, tracks);
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap().vias = vias;
    let footprints = pour_footprints();
    let open = |drawing: &_| BoardCopper::new(drawing, &footprints).unrouted().len();
    assert_eq!(open(&drawing), 0, "joined to begin with");
    let took = trim_dead_copper(&mut drawing, &footprints);
    assert_eq!(open(&drawing), 0, "{took:?}");
    assert!(trim_dead_copper(&mut drawing, &footprints).is_empty());
    (took, board_of(&drawing).tracks.clone())
}

#[test]
fn a_track_whose_middle_a_via_sits_on_stays() {
    // Along the bottom from a via in A, over a second via a little off its
    // line, and on past it; from that via a top track to B.
    let along = track(CopperLayer::Bottom, &[(10.0, 20.0), (35.0, 20.0)]);
    let up = track(CopperLayer::Top, &[(30.0, 20.1), (40.0, 20.0)]);
    let (took, tracks) = trimmed(vec![along, up], vec![via(10.0, 20.0), via(30.0, 20.1)]);
    assert_eq!((took.tracks_removed, took.vias_removed), (0, 0));
    // Only the end past the via goes.
    assert_eq!(took.tracks_shortened, 1);
    let end = tracks[0].points.last().unwrap();
    assert!(end.distance(Pt::new(30.0, 20.0)) < 1e-3, "{end:?}");
}

#[test]
fn a_track_over_a_pads_edge_stays() {
    // From A, over B's edge with no corner in it, and on past.
    let footprints = pour_footprints();
    let edge = footprints[SMD].pads[0].size.1 / 2.0 + 0.05;
    let over = [(10.0, 20.0), (10.0, 20.0 + edge), (50.0, 20.0 + edge)];
    let (took, tracks) = trimmed(vec![track(CopperLayer::Top, &over)], Vec::new());
    assert_eq!((took.tracks_removed, took.tracks_shortened), (0, 1));
    assert!(tracks[0].points.last().unwrap().x < 42.0);
}

#[test]
fn tracks_crossing_between_corners_stay() {
    let a = track(CopperLayer::Top, &[(10.0, 20.0), (27.0, 37.0)]);
    let b = track(CopperLayer::Top, &[(40.0, 20.0), (23.0, 37.0)]);
    let (took, _) = trimmed(vec![a, b], Vec::new());
    assert_eq!((took.tracks_removed, took.tracks_shortened), (0, 2));
}

#[test]
fn a_via_between_a_track_and_anothers_middle_stays() {
    // The via's ring is on both tracks' middles, and on no corner.
    let down = track(CopperLayer::Bottom, &[(10.0, 20.0), (35.0, 20.0)]);
    let up = track(CopperLayer::Top, &[(25.0, 20.1), (40.0, 20.1)]);
    let (took, _) = trimmed(vec![down, up], vec![via(10.0, 20.0), via(30.0, 20.0)]);
    assert_eq!((took.tracks_removed, took.vias_removed), (0, 0));
}

#[test]
fn merging_vias_leaves_no_track_loose_from_ones_ring() {
    // Two vias too close, the second off A's middle: only its ring is on
    // the bottom track, which has no corner there.
    let y = 20.8;
    let along = track(CopperLayer::Bottom, &[(5.0, y), (30.0, y)]);
    let on = track(CopperLayer::Top, &[(30.0, y), (40.0, 20.0)]);
    let vias = vec![via(10.0, 20.0), via(10.0, 20.45), via(30.0, y)];
    trimmed(vec![along, on], vias);
}
