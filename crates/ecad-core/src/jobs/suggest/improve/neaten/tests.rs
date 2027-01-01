use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::{nearest, neatened, put_on, Neaten};
use crate::board::{Board, CopperLayer};
use crate::board_copper::BoardCopper;
use crate::connections::Connections;
use crate::copper_index::CopperIndex;
use crate::exits::{dips, leave_square};
use crate::footprint::Footprint;
use crate::geometry::{path_length, Pt};
use crate::kicad::import_board;
use crate::laid::settle;
use crate::model::Drawing;
use crate::neat::{marks, neatness};
use crate::route::Router;
use crate::suggest::cost::bends;
use crate::suggest::improve::{laid_neatly, slid_at_random, whole::Whole};
use crate::suggest::{lay, suggest};
use crate::trim::clear_tracks_and_vias;

/// Fixture `name` routed, its free pieces then slid by chance, so there's
/// something to put right.
pub(super) fn routed(name: &str) -> (Drawing, HashMap<String, Footprint>) {
    let path = format!(
        "{}/tests/fixtures/kicad/{name}.kicad_pcb",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).expect("the fixture");
    let import = import_board(&text, name).expect("it imports");
    let (mut drawing, footprints) = (import.drawing, import.footprints);
    clear_tracks_and_vias(&mut drawing);
    let open = Connections::new(&BoardCopper::new(&drawing, &footprints));
    let wanted: Vec<_> = open
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    let found = suggest(&drawing, &footprints, &wanted);
    assert!(lay(&mut drawing, &found) > 0);
    (slid_at_random(&drawing, &footprints, 3), footprints)
}

pub(super) fn board(drawing: &Drawing) -> &Board {
    super::board_of(drawing).unwrap()
}

fn all_routes(drawing: &Drawing) -> Vec<Vec<Uuid>> {
    board(drawing)
        .routes
        .iter()
        .map(|r| r.tracks.clone())
        .collect()
}

fn made(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Option<Drawing> {
    let may: HashSet<Uuid> = all_routes(drawing).into_iter().flatten().collect();
    neatened(drawing, footprints, &may, &mut |_| true)
}

/// Each track's smallest gap to another net, by id.
pub(super) fn gaps(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
) -> HashMap<Uuid, f64> {
    let router = Router::new(drawing, footprints).unwrap();
    let copper = router.copper();
    let index = CopperIndex::new(copper, 0.0);
    let of = |(t, track): (usize, &crate::board::Track)| {
        let start = router.start_of(copper.track_base() + t);
        (track.id, nearest(&index, start, track, &track.points))
    };
    copper.tracks.iter().enumerate().map(of).collect()
}

#[test]
fn the_marks_kept_as_it_goes_are_those_of_the_whole_board() {
    let mut moved = 0;
    for name in ["crossed", "ladder", "bga"] {
        let (drawing, footprints) = routed(name);
        let mut neaten = Neaten::new(&drawing, &footprints, all_routes(&drawing)).unwrap();
        neaten.run(None);
        moved += neaten.moved.len();
        let (kept, whole) = (neaten.marks.neatness(), marks(neaten.router.copper(), None));
        let whole = whole.neatness();
        assert!(
            (kept.sum() - whole.sum()).abs() < 1e-6,
            "{name}: {kept:?} {whole:?}"
        );
        assert!((kept.length - whole.length).abs() < 1e-6, "{name}");
    }
    assert!(moved > 0, "nothing was tried");
}

#[test]
fn a_neater_board_is_as_good_in_every_other_way() {
    let mut changed = 0;
    for name in ["crossed", "ladder", "bga"] {
        let (was, footprints) = routed(name);
        let Some(now) = made(&was, &footprints) else {
            continue;
        };
        changed += 1;
        let neat = |d: &Drawing| neatness(&BoardCopper::new(d, &footprints)).sum();
        assert!(neat(&now) < neat(&was), "{name}");
        let whole = Whole::new(&was, &footprints).unwrap();
        let (a, b) = (whole.look(&was).score, whole.look(&now).score);
        assert!(b.open <= a.open && b.broken <= a.broken, "{name}");
        assert_eq!(a.vias, b.vias, "{name}");
        let (before, after) = (gaps(&was, &footprints), gaps(&now, &footprints));
        let copper = BoardCopper::new(&was, &footprints);
        let t_of = |id: Uuid| copper.tracks.iter().position(|t| t.id == id).unwrap();
        for (a, b) in board(&was).tracks.iter().zip(&board(&now).tracks) {
            // A corner more at each end, at most, to leave a pad square.
            let more = b.points.len() - a.points.len();
            assert!(a.id == b.id && more <= 2, "{name}");
            assert_eq!(
                (a.points[0], a.points.last()),
                (b.points[0], b.points.last())
            );
            assert!(
                path_length(&b.points) <= path_length(&a.points) + 1e-6,
                "{name}"
            );
            assert!(
                after[&b.id] >= before[&a.id] - 1e-5,
                "{name}: a tighter gap"
            );
            let (t, points) = (t_of(a.id), &b.points);
            let ends = leave_square(&copper, t, &a.points);
            let ends = ends.into_iter().zip(leave_square(&copper, t, points));
            for (was, is) in ends {
                assert!(was != Some(true) || is == Some(true), "{name}: a slant");
            }
            assert!(dips(points) <= dips(&a.points), "{name}: a dip");
            let (a, b) = (
                bends(std::slice::from_ref(a)),
                bends(std::slice::from_ref(b)),
            );
            assert!(b.0 <= a.0 + more && b.1 <= a.1, "{name}");
        }
        assert!(
            board(&now).routes.iter().all(|r| r.intact(board(&now))),
            "{name}"
        );
    }
    assert!(changed > 0, "nothing changed");
}

/// A track from a pad to clear board, its slant at the pad: made to leave it
/// square, no longer, and its board scores the same.
#[test]
fn a_track_that_leaves_its_pad_on_a_slant_is_laid_square_to_it() {
    let (mut drawing, footprints) = routed("crossed");
    let page = drawing.board_page_index().unwrap();
    let pad = BoardCopper::new(&drawing, &footprints).pads[0].clone();
    // Out to the side with no other pad, off the board or not.
    let out = Pt::new(-1.0, 0.0);
    let corner = pad.center + Pt::new(-1.5, 1.5);
    let points = vec![pad.center, corner, corner + out * 35.0];
    let laid = drawing.pages[page].board.as_mut().unwrap();
    laid.vias.clear();
    laid.tracks.truncate(1);
    laid.routes.truncate(1);
    laid.outline = [(-40.0, -40.0), (40.0, -40.0), (40.0, 40.0), (-40.0, 40.0)]
        .map(|(x, y)| pad.center + Pt::new(x, y))
        .to_vec();
    let track = &mut laid.tracks[0];
    (track.layer, track.width) = (CopperLayer::Top, 0.2);
    for reversed in [false, true] {
        let laid = drawing.pages[page].board.as_mut().unwrap();
        let track = &mut laid.tracks[0];
        track.points.clone_from(&points);
        if reversed {
            track.points.reverse();
        }
        let id = track.id;
        laid.routes[0].tracks = vec![id];
        laid.routes[0].vias.clear();
        let routes = vec![vec![id]];
        let mut neaten = Neaten::new(&drawing, &footprints, routes.clone()).unwrap();
        assert_eq!(neaten.square_exits(&mut 0.0).len(), 1);
        let room = neaten.rooms();
        let moved = &neaten.moved;
        let now = put_on(&drawing, &footprints, moved, &room, &mut |_| true).unwrap();
        let mut made = board(&now).tracks[0].points.clone();
        if reversed {
            made.reverse();
        }
        assert_eq!(made.len(), 4, "{made:?}");
        assert!((made[1].y - pad.center.y).abs() < 1e-9 && !pad.contains(made[1]));
        assert!((path_length(&made) - path_length(&points)).abs() < 1e-9);
        let whole = Whole::new(&drawing, &footprints).unwrap();
        let (a, b) = (whole.look(&drawing).score, whole.look(&now).score);
        assert_eq!((a.bends, b.bends), (1, 1));
        let exits = |d: &Drawing| neatness(&BoardCopper::new(d, &footprints)).exits;
        assert!(exits(&drawing) > 0.1 && exits(&now) < 1e-9);
        // Done once, there's nothing more to do.
        let mut neaten = Neaten::new(&now, &footprints, routes).unwrap();
        assert!(neaten.square_exits(&mut 0.0).is_empty());
    }
}

/// Going straight out the way it goes on, a track would go into the pad beside
/// its own. With length to spend it goes across instead, and no further than it
/// may.
#[test]
fn with_length_to_spend_a_track_goes_straight_out_across_a_row_of_pads() {
    let (mut drawing, footprints) = routed("crossed");
    let page = drawing.board_page_index().unwrap();
    let pads = BoardCopper::new(&drawing, &footprints).pads;
    let pad = pads[0].clone();
    // The nearest pad of another net, and the way to it.
    let next = pads[1..]
        .iter()
        .filter(|p| p.net != pad.net)
        .min_by(|a, b| {
            let far = |p: &&crate::board_copper::PadSite| p.center.distance(pad.center);
            far(a).total_cmp(&far(b))
        })
        .unwrap();
    let on = (next.center - pad.center).unit().unwrap();
    assert!(on.x.abs() < 1e-6 || on.y.abs() < 1e-6, "they're in a row");
    let across = Pt::new(-on.y, on.x);
    let corner = pad.center + (on + across) * 2.5;
    let points = vec![pad.center, corner, corner + on * 35.0];
    let laid = drawing.pages[page].board.as_mut().unwrap();
    laid.vias.clear();
    laid.tracks.truncate(1);
    laid.routes.truncate(1);
    laid.outline = [(-60.0, -60.0), (60.0, -60.0), (60.0, 60.0), (-60.0, 60.0)]
        .map(|(x, y)| pad.center + Pt::new(x, y))
        .to_vec();
    (laid.tracks[0].layer, laid.tracks[0].width) = (CopperLayer::Top, 0.2);
    laid.tracks[0].points.clone_from(&points);
    let id = laid.tracks[0].id;
    laid.routes[0].tracks = vec![id];
    laid.routes[0].vias.clear();

    let mut neaten = Neaten::new(&drawing, &footprints, vec![vec![id]]).unwrap();
    assert!(neaten.square_exits(&mut 0.0).is_empty());
    let mut spare = 2.0;
    assert_eq!(neaten.square_exits(&mut spare).len(), 1);
    let made = &neaten.moved[&id];
    let out = (made[1] - made[0]).unit().unwrap();
    assert!(out.dot(across) > 1.0 - 1e-9 && !pad.contains(made[1]));
    let longer = path_length(made) - path_length(&points);
    assert!(longer > 0.0 && (2.0 - longer - spare).abs() < 1e-9);
    assert_eq!(made.last(), points.last());
}

#[test]
fn a_board_said_to_be_worse_is_left_as_it_was() {
    let (drawing, footprints) = routed("bga");
    let may: HashSet<Uuid> = all_routes(&drawing).into_iter().flatten().collect();
    assert!(neatened(&drawing, &footprints, &may, &mut |_| false).is_none());
    assert!(neatened(&drawing, &footprints, &HashSet::new(), &mut |_| true).is_none());
}

#[test]
fn a_board_already_routed_can_be_laid_neatly() {
    let mut neater = 0;
    for name in ["crossed", "ladder", "bga"] {
        let (was, footprints) = routed(name);
        let now = laid_neatly(&was, &footprints);
        let neat = |d: &Drawing| neatness(&BoardCopper::new(d, &footprints)).sum();
        assert!(neat(&now) <= neat(&was), "{name}");
        neater += usize::from(neat(&now) < neat(&was));
        let whole = Whole::new(&was, &footprints).unwrap();
        let (a, b) = (whole.look(&was).score, whole.look(&now).score);
        assert!(b.open <= a.open && b.broken <= a.broken, "{name}");
        assert!(b.bends <= a.bends && b.vias <= a.vias, "{name}");
        println!("{name}: {} to {}", neat(&was), neat(&now));
    }
    assert!(neater > 0, "none was laid more neatly");
}

/// Two level tracks side by side, both moved the same way: each needs the
/// other to have gone first.
#[test]
fn a_move_that_leaves_a_track_tighter_without_another_is_refused() {
    let (mut drawing, footprints) = routed("crossed");
    let page = drawing.board_page_index().unwrap();
    let laid = drawing.pages[page].board.as_mut().unwrap();
    laid.vias.clear();
    laid.tracks.truncate(2);
    laid.routes.truncate(2);
    let at = |y: f64| vec![Pt::new(100.0, y), Pt::new(110.0, y)];
    for (n, track) in laid.tracks.iter_mut().enumerate() {
        (track.layer, track.width) = (CopperLayer::Top, 0.2);
        track.points = at(100.0 + 0.5 * n as f64);
        laid.routes[n].tracks = vec![track.id];
        laid.routes[n].vias.clear();
    }
    let ids = [laid.tracks[0].id, laid.tracks[1].id];
    let room = gaps(&drawing, &footprints);
    assert!((room[&ids[0]] - 0.3).abs() < 1e-6, "{room:?}");
    let moved = HashMap::from([(ids[0], at(100.2)), (ids[1], at(100.7))]);
    let put = |refused: &[bool]| {
        let mut looked = 0;
        let next = put_on(&drawing, &footprints, &moved, &room, &mut |next| {
            looked += 1;
            let is = |n: usize| board(next).tracks[n].points == moved[&ids[n]];
            [is(0), is(1)] != refused
        });
        let is = |next: Drawing| [0, 1].map(|n| board(&next).tracks[n].points == moved[&ids[n]]);
        (next.map(is), looked)
    };
    assert_eq!(put(&[]), (Some([true, true]), 1));
    // Not both: the first by itself comes too near the second, which goes alone.
    // The first was never looked at.
    assert_eq!(put(&[true, true]), (Some([false, true]), 2));
}

// Not `ladder`: `settle` breaks rules there however its tracks lie.
#[test]
fn a_part_moved_and_put_back_breaks_no_rule() {
    for name in ["crossed", "bga"] {
        let (was, footprints) = routed(name);
        let mut now = made(&was, &footprints).unwrap_or(was);
        let mut laid = 0;
        for part in board(&now).placements.clone() {
            let ids = HashSet::from([part.id]);
            for by in [0.5, -0.5] {
                let page = now.board_page_index().unwrap();
                let board = now.pages[page].board.as_mut().unwrap();
                assert!(board.move_items(&ids, Pt::new(by, 0.0)));
                laid += settle(&mut now, &footprints, &ids).laid.len();
            }
        }
        assert!(laid > 0, "{name}: no route followed its part");
        let after = Whole::new(&now, &footprints).unwrap().look(&now).score;
        assert_eq!(after.broken, 0, "{name}");
    }
}
