use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::super::tests::{board, gaps, routed};
use super::again::clipped;
use super::*;
use crate::board_copper::BoardCopper;
use crate::neat::neatness;
use crate::suggest::improve::Scope;

const BOARDS: [&str; 3] = ["crossed", "ladder", "bga"];

fn neat(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> f64 {
    neatness(&BoardCopper::new(drawing, footprints)).sum()
}

fn made(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Option<Drawing> {
    let whole = Whole::new(drawing, footprints)?;
    bundled(drawing, footprints, &whole, &mut |_| true).map(|found| found.0)
}

/// A board's tracks and vias, however they're named.
fn copper(drawing: &Drawing) -> Vec<String> {
    let tracks = board(drawing).tracks.iter();
    let tracks = tracks.map(|t| format!("{:?} {} {:?}", t.layer, t.width, t.points));
    let vias = board(drawing).vias.iter().map(|v| format!("{:?}", v.at));
    let mut all: Vec<String> = tracks.chain(vias).collect();
    all.sort();
    all
}

#[test]
fn a_board_in_bundles_is_neater_and_worse_only_by_a_little_length_and_bends() {
    let mut laid_again = 0;
    for name in BOARDS {
        let (was, footprints) = routed(name);
        let whole = Whole::new(&was, &footprints).unwrap();
        let mut parts = Vec::new();
        let found = bundled(&was, &footprints, &whole, &mut |part| {
            parts.push(part);
            true
        });
        assert!(parts.iter().all(|p| (0.0..=1.0).contains(p)), "{name}");
        assert!(parts.windows(2).all(|p| p[0] <= p[1]), "{name}: {parts:?}");
        let Some((now, score)) = found else {
            continue;
        };
        assert!(neat(&now, &footprints) < neat(&was, &footprints), "{name}");
        let (a, b) = (whole.look(&was).score, whole.look(&now).score);
        assert_eq!(b, score, "{name}: the score it gives is the board's");
        assert!(b.open <= a.open && b.broken <= a.broken, "{name}");
        assert!(b.vias <= a.vias && b.sharp <= a.sharp, "{name}");
        assert!(b.shared <= a.shared, "{name}");
        assert!(b.length <= a.length * 1.01 + 1e-3, "{name}");
        let intact = |r: &crate::laid::LaidRoute| r.intact(board(&now));
        assert!(board(&now).routes.iter().all(intact), "{name}");
        assert_eq!(board(&now).routes.len(), board(&was).routes.len());
        // No track that stayed is tighter, and none new is tighter than any was.
        let (before, after) = (gaps(&was, &footprints), gaps(&now, &footprints));
        let least = before.values().copied().fold(f64::INFINITY, f64::min);
        for (id, gap) in &after {
            let had = before.get(id).copied().unwrap_or(least);
            assert!(*gap >= had - 2e-4, "{name}: {gap} from {had}");
        }
        laid_again += after.keys().filter(|id| !before.contains_key(id)).count();
        // The same again.
        let again = made(&was, &footprints).unwrap();
        assert_eq!(copper(&again), copper(&now), "{name}");
    }
    assert!(laid_again > 0, "no route was laid again");
}

#[test]
fn told_to_stop_it_gives_nothing() {
    let (drawing, footprints) = routed("bga");
    let whole = Whole::new(&drawing, &footprints).unwrap();
    let mut all = 0;
    let found = bundled(&drawing, &footprints, &whole, &mut |_| {
        all += 1;
        true
    });
    assert!(found.is_some());
    for at in [1, all / 2, all] {
        let mut asked = 0;
        let found = bundled(&drawing, &footprints, &whole, &mut |_| {
            asked += 1;
            asked < at
        });
        assert!(found.is_none(), "{at} of {all}");
        assert_eq!(asked, at, "it ends at once");
    }
}

#[test]
fn only_the_routes_a_run_may_take_up_change() {
    let mut changed = 0;
    for name in BOARDS {
        let (was, footprints) = routed(name);
        let half = board(&was).routes.len() / 2;
        let mine: HashSet<Uuid> = board(&was).routes[..half]
            .iter()
            .flat_map(|r| r.tracks.iter().chain(&r.vias).copied())
            .collect();
        let scope = Scope {
            routes: Some(mine.clone()),
            ..Scope::default()
        };
        let whole = Whole::scoped(&was, &footprints, Some(&scope)).unwrap();
        let Some((now, _)) = bundled(&was, &footprints, &whole, &mut |_| true) else {
            continue;
        };
        changed += 1;
        for track in board(&was).tracks.iter().filter(|t| !mine.contains(&t.id)) {
            assert!(board(&now).tracks.contains(track), "{name}");
        }
        for via in board(&was).vias.iter().filter(|v| !mine.contains(&v.id)) {
            assert!(board(&now).vias.contains(via), "{name}");
        }
    }
    assert!(changed > 0, "nothing changed");
}

#[test]
fn a_track_drawn_by_hand_stays() {
    let (mut was, footprints) = routed("bga");
    let page = was.board_page_index().unwrap();
    let laid = was.pages[page].board.as_mut().unwrap();
    // With no record of a route, it's as if drawn.
    let drawn = laid.routes.split_off(laid.routes.len() / 2);
    let now = made(&was, &footprints).unwrap();
    let ids: HashSet<Uuid> = drawn
        .iter()
        .flat_map(|r| r.tracks.iter().copied())
        .collect();
    for track in board(&was).tracks.iter().filter(|t| ids.contains(&t.id)) {
        assert!(board(&now).tracks.contains(track));
    }
}

#[test]
fn an_outline_is_cut_off_at_a_box() {
    let at = |x, y| Pt::new(x, y);
    let outline = [at(0.0, 0.0), at(10.0, 0.0), at(10.0, 10.0), at(0.0, 10.0)];
    let inside = Rect::from_corners(at(-5.0, 2.0), at(4.0, 20.0));
    let cut = clipped(&outline, inside);
    assert_eq!(cut.len(), 4);
    for corner in [at(0.0, 2.0), at(4.0, 2.0), at(4.0, 10.0), at(0.0, 10.0)] {
        assert!(cut.iter().any(|p| p.distance(corner) < 1e-9), "{cut:?}");
    }
    let round = Rect::from_corners(at(-1.0, -1.0), at(11.0, 11.0));
    assert_eq!(clipped(&outline, round), outline);
}
