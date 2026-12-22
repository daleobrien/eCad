//! What the whole-board score counts as broken, and which routes are taken
//! up for it (whole runs are tried in `tests/swaps.rs`); and routes made to
//! go the long way round, shortened.

use std::collections::{HashMap, HashSet};

use super::{beats, improve, moves, shorten_steps, Improve, Improved, Shorten, Try, Whole};
use crate::board::Board;
use crate::engine::engines;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::kicad::import_board;
use crate::laid::fingerprint;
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

fn board(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

/// `crossed` routed, the first `routed` of its connections, each then made
/// to go out and back on its way, as the router might have laid it round
/// something since gone.
fn wandering(routed: usize) -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, footprints) = crossed();
    for _ in 0..routed {
        let whole = Whole::new(&drawing, &footprints).unwrap();
        let wanted = look(&whole, drawing.clone()).open;
        let way = suggest(&drawing, &footprints, &wanted[..1]).remove(0);
        put(&mut drawing, &way.result.expect("a way"));
    }
    let board = board(&mut drawing);
    assert_eq!(board.routes.len(), routed);
    for route in &mut board.routes {
        let track = board.tracks.iter_mut().find(|t| t.id == route.tracks[0]);
        let points = &mut track.unwrap().points;
        let (a, b) = (points[0], points[1]);
        let middle = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let out = (b - a).unit().unwrap();
        // A little to the side: clear of everything.
        let side = Pt::new(middle.x - out.y * 0.6, middle.y + out.x * 0.6);
        points.splice(1..1, [middle, side, middle]);
        let tracks = board.tracks.iter().filter(|t| route.tracks.contains(&t.id));
        let vias = board.vias.iter().filter(|v| route.vias.contains(&v.id));
        route.fingerprint = fingerprint(tracks, vias);
    }
    (drawing, footprints)
}

fn shortened(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    shorten: &Shorten,
) -> Improved {
    let ask = Improve {
        drawing,
        footprints,
        engines: engines(),
        budget: shorten_steps(drawing, shorten, engines()),
        finish: false,
        from: None,
        shorten: Some(shorten),
    };
    improve(ask, &mut || true, &mut |_| {}).expect("a board")
}

#[test]
fn routes_that_wander_are_laid_again_shorter() {
    let (drawing, footprints) = wandering(2);
    let found = shortened(&drawing, &footprints, &Shorten::default());
    assert!(found.better());
    assert!(found.after.length < found.before.length - 2.0, "{found:?}");
    assert_eq!((found.after.broken, found.after.open), (0, 0));
    assert!(found.swaps.is_empty());
    // Again, there's nothing more to save.
    let again = shortened(&found.drawing, &footprints, &Shorten::default());
    assert!(!again.better(), "{:?}", again.steps);
}

#[test]
fn only_the_routes_asked_for_are_shortened() {
    let (mut drawing, footprints) = wandering(2);
    let [picked, other] = &board(&mut drawing).routes.clone()[..] else {
        panic!("two routes");
    };
    let shorten = Shorten {
        only: Some(HashSet::from([picked.tracks[0]])),
    };
    assert_eq!(shorten.routes(&drawing), 1);
    let mut found = shortened(&drawing, &footprints, &shorten);
    assert!(found.better());
    let after = board(&mut found.drawing);
    assert!(after.tracks.iter().all(|t| t.id != picked.tracks[0]));
    assert!(after.routes.contains(other) && other.intact(after));
}

#[test]
fn a_track_changed_by_hand_is_not_shortened_nor_an_open_connection_routed() {
    let (mut drawing, footprints) = wandering(1);
    let found = shortened(&drawing, &footprints, &Shorten::default());
    assert!(found.better());
    assert_eq!((found.before.open, found.after.open), (1, 1));

    board(&mut drawing).tracks[0].width += 0.05;
    assert_eq!(Shorten::default().routes(&drawing), 0);
    let mut found = shortened(&drawing, &footprints, &Shorten::default());
    assert!(!found.better());
    let tracks = board(&mut drawing).tracks.clone();
    assert_eq!(board(&mut found.drawing).tracks, tracks);
}
