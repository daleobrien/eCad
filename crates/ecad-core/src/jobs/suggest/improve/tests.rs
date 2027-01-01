//! What the whole-board score counts as broken, and which routes are taken
//! up for it (whole runs are tried in `tests/it/swaps.rs`); and routes made to
//! go the long way round, shortened; two boards crossed; and the thorough search, stopped and carried on.

use std::collections::{HashMap, HashSet};

use super::population::breed_on;
use super::thorough::thorough_on;
use super::whole::board_of;
use super::{
    beats, breed, free_play, improve, improve_on, moves, shorten_steps, slid_at_random, Bred,
    Breed, Doing, Effort, Improve, Improved, Population, Progress, Scope, Shorten, Start, Thorough,
    Try, Whole,
};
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
fn a_board_with_no_tracks_has_a_plain_zero_length() {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let length = look(&whole, bare).score.length;
    assert_eq!(format!("{length:.0}"), "0");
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
        clear: false,
        scope: None,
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
fn a_route_no_longer_than_need_be_loses_its_needless_turns() {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let wanted = look(&whole, bare.clone()).open;
    let mut drawing = bare.clone();
    let way = suggest(&bare, &footprints, &wanted[..1]).remove(0);
    put(&mut drawing, &way.result.expect("a way"));
    // Its 45° piece in two halves, with a level piece between.
    let board = board(&mut drawing);
    let points = &mut board.tracks[0].points;
    let (a, b) = (points[0], points[points.len() - 1]);
    let half = Pt::new(
        (b.y - a.y).abs() / 2.0 * (b.x - a.x).signum(),
        (b.y - a.y) / 2.0,
    );
    let on = Pt::new((b.x - a.x) * 0.3, 0.0);
    *points = vec![a, a + on, a + on + half, b - on - half, b - on, b];
    let route = &mut board.routes[0];
    route.fingerprint = fingerprint(&board.tracks, &board.vias);

    // Shorten finds nothing shorter; the last pass takes the turns out.
    let all = Shorten::default();
    let found = shortened(&drawing, &footprints, &all);
    // Of its 4, one at each end is there to leave its pad square.
    assert_eq!(found.after.bends, 2);
    let mut tidy = found.tidy(&drawing, &footprints, None, Some(&all));
    assert!(tidy.better());
    assert!((found.after.length - tidy.after.length).abs() < 1e-6);
    assert_eq!((tidy.after.bends, tidy.after.open), (1, found.after.open));
    let after = self::board(&mut tidy.drawing);
    assert!(after.routes[0].intact(after), "it still follows its parts");

    // One not asked for stays as it is.
    let other = Shorten {
        only: Some(HashSet::from([uuid::Uuid::new_v4()])),
    };
    let same = found.tidy(&drawing, &footprints, None, Some(&other));
    assert_eq!(same.after, found.after);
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

/// `bare` with only the connection of `found` at `i` laid.
fn with_only(bare: &Drawing, found: &[crate::suggest::Suggestion], i: usize) -> Drawing {
    let mut drawing = bare.clone();
    put(&mut drawing, found[i].result.as_ref().expect("a way"));
    drawing
}

/// The net of each connection of `found`.
fn nets_of(on: &Try, found: &[crate::suggest::Suggestion]) -> Vec<usize> {
    let pads = &on.copper.pads;
    let at = |s: &crate::suggest::Suggestion| {
        pads.iter()
            .find(|p| p.placement == s.from.placement && p.index == s.from.pad)
            .and_then(|p| p.net)
            .expect("a net")
    };
    found.iter().map(at).collect()
}

#[test]
fn a_child_has_what_each_parent_lacks() {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let wanted = look(&whole, bare.clone()).open;
    let found = suggest(&bare, &footprints, &wanted);
    let a = look(&whole, with_only(&bare, &found, 0));
    let b = look(&whole, with_only(&bare, &found, 1));
    assert_eq!((a.score.open, b.score.open), (1, 1));

    let nets = nets_of(&a, &found);
    let (drawing, freed) = breed::crossed(&whole, &a, &b, &nets[1..]);
    let child = look(&whole, drawing);
    assert_eq!((child.score.broken, child.score.open), (0, 0));
    assert!(freed.is_empty());
    // Both routes can still be taken up.
    assert_eq!(child.loose.len(), a.loose.len() + b.loose.len());
}

#[test]
fn a_stub_and_the_via_it_ends_at_go_together() {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let wanted = look(&whole, bare.clone()).open;
    let found = suggest(&bare, &footprints, &wanted);
    // The second connection made two ways: a track from its first pad, cut
    // short at a via its route's record doesn't have, as a stub's into a pour.
    let stubbed = |on: usize, short: f64| {
        let mut drawing = with_only(&bare, &found, on);
        let page = drawing.board_page_index().unwrap();
        let board = drawing.pages[page].board.as_mut().unwrap();
        let route = &mut board.routes[0];
        route.tracks.truncate(1);
        route.vias.clear();
        route.legs.truncate(1);
        let id = route.tracks[0];
        board.tracks.retain(|t| t.id == id);
        board.vias.clear();
        let track = &mut board.tracks[0];
        let (a, b) = (track.points[0], track.points[1]);
        let end = a + (b - a) * short;
        track.points = vec![a, end];
        if route.from.distance(a) > 1e-6 {
            std::mem::swap(&mut route.from_pad, &mut route.to_pad);
        }
        (route.from, route.to, route.to_pad) = (a, end, None);
        route.fingerprint = crate::laid::fingerprint(&board.tracks, &[]);
        board.vias.push(crate::board::Via {
            id: uuid::Uuid::new_v4(),
            at: end,
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        });
        look(&whole, drawing)
    };
    let (a, b) = (stubbed(1, 0.5), stubbed(1, 0.6));
    let via = |on: &Drawing| board_of(on).unwrap().vias[0].id;
    assert!(a.loose.contains(&via(&a.drawing)));
    // Crossed, the child has the second's stub and the second's via.
    let nets = nets_of(&a, &found);
    let (child, _) = breed::crossed(&whole, &a, &b, &nets[1..]);
    let board = board_of(&child).unwrap();
    assert_eq!((board.tracks.len(), board.vias.len()), (1, 1));
    assert_eq!(board.vias[0].id, via(&b.drawing));
    // Taking the track up takes its via, but not one put there to stay.
    let track = HashSet::from([board_of(&a.drawing).unwrap().tracks[0].id]);
    let mut gone = a.drawing.clone();
    moves::remove(&mut gone, &track);
    assert!(board_of(&gone).unwrap().vias.is_empty());
    let mut kept = a.drawing.clone();
    let page = kept.board_page_index().unwrap();
    kept.pages[page].board.as_mut().unwrap().vias[0].net = Some("GND".into());
    moves::remove(&mut kept, &track);
    assert_eq!(board_of(&kept).unwrap().vias.len(), 1);
}

#[test]
fn where_two_parents_clash_the_first_ones_route_goes() {
    // Each routed as though the other weren't there: they cross.
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let wanted = look(&whole, bare.clone()).open;
    let found: Vec<_> = wanted
        .iter()
        .flat_map(|w| suggest(&bare, &footprints, std::slice::from_ref(w)))
        .collect();
    let a = look(&whole, with_only(&bare, &found, 0));
    let b = look(&whole, with_only(&bare, &found, 1));
    let nets = nets_of(&a, &found);
    let (drawing, freed) = breed::crossed(&whole, &a, &b, &nets[1..]);
    let child = look(&whole, drawing);
    assert_eq!((child.score.broken, child.score.open), (0, 1));
    assert_eq!(child.loose, b.loose);
    assert!(!freed.is_empty());
}

#[test]
fn copper_drawn_by_hand_is_neither_crossed_nor_taken_up() {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let wanted = look(&whole, bare.clone()).open;
    let found: Vec<_> = wanted
        .iter()
        .flat_map(|w| suggest(&bare, &footprints, std::slice::from_ref(w)))
        .collect();
    // A's track is one drawn by hand: no record of a route.
    let mut held = with_only(&bare, &found, 0);
    board(&mut held).routes.clear();
    let tracks = board(&mut held).tracks.clone();
    let a = look(&whole, held);
    assert!(a.loose.is_empty());
    let b = look(&whole, with_only(&bare, &found, 1));
    let nets = nets_of(&a, &found);
    let (mut drawing, _) = breed::crossed(&whole, &a, &b, &nets);
    for track in tracks {
        assert!(board(&mut drawing).tracks.contains(&track));
    }
}

#[test]
fn a_connection_room_is_cleared_for_is_routed_first() {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let wanted = look(&whole, bare.clone()).open;
    let found = suggest(&bare, &footprints, &wanted);
    // Whichever is open, and so not opened by the move.
    for (laid, open) in [(0, 1), (1, 0)] {
        let a = look(&whole, with_only(&bare, &found, laid));
        let (from, to) = &wanted[open];
        let pad = |end: &crate::connections::End| crate::laid::PadRef {
            placement: end.placement,
            pad: end.pad,
        };
        let m = moves::Move::rerouting(a.loose.clone(), Some((pad(from), pad(to))));
        let mut drawing = a.drawing.clone();
        let freed = moves::take_up(&mut drawing, &m, &whole, &a).unwrap();
        let order = moves::wanted(&drawing, &m, &whole, &a.open, &freed);
        assert_eq!(order.len(), 2);
        let first = [&order[0].0, &order[0].1];
        assert!(first.contains(&from) && first.contains(&to));
    }
}

/// The board of [`crossed`] bred from two ways, each with a connection the
/// other lacks; `most` asks to go on answered yes.
fn bred(threads: usize, cross: bool, most: usize, from: Option<&Population>) -> Bred {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let wanted = look(&whole, bare.clone()).open;
    let found = suggest(&bare, &footprints, &wanted);
    let ways = [&found[..1], &found[1..]].map(|way| Start::way(&bare, way));
    let ask = Breed {
        drawing: &bare,
        footprints: &footprints,
        engines: engines(),
        starts: &ways,
        budget: 60,
        cross,
        from,
        scope: None,
    };
    let mut left = most;
    let mut go_on = || {
        left = left.saturating_sub(1);
        left > 0
    };
    let mut last = None;
    let mut heard = |better: &Improved| {
        assert!(last.is_none_or(|was| beats(&better.after, &was)));
        last = Some(better.after);
    };
    breed_on(threads, ask, &mut go_on, &mut heard, &mut |_| {}).expect("a board")
}

/// What must be the same of two runs.
fn figures(of: &Bred) -> (super::BoardScore, usize, usize, Vec<String>, f64) {
    let i = &of.improved;
    let variety = of.population.variety();
    (i.after, i.routings, i.tries, i.steps.clone(), variety)
}

#[test]
fn a_population_joins_what_no_way_did_whatever_the_threads() {
    for cross in [true, false] {
        let out = bred(1, cross, usize::MAX, None);
        assert_eq!((out.improved.before.open, out.improved.after.open), (1, 0));
        assert_eq!(out.improved.after.broken, 0);
        for threads in [1, 3, 12] {
            let again = bred(threads, cross, usize::MAX, None);
            assert_eq!(figures(&out), figures(&again), "{threads} threads");
        }
    }
}

#[test]
fn a_population_stopped_and_carried_on_ends_as_if_it_had_not_been() {
    let whole = bred(3, true, usize::MAX, None);
    for most in [1, 2, 5, 17, 40] {
        let part = bred(3, true, most, None);
        assert!(part.improved.stopped);
        if most == 1 {
            assert_eq!(part.improved.after, part.improved.before);
        }
        let rest = bred(3, true, usize::MAX, Some(&part.population));
        assert_eq!(figures(&whole), figures(&rest), "stopped at {most}");
    }
}

/// `drawing` improved thoroughly on `threads`, `most` asks to go on answered
/// yes; and where it got to.
fn thoroughly(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    (threads, most): (usize, usize),
    from: Option<&Progress>,
) -> (Improved, Progress) {
    let how = (Effort::Thorough, None);
    scoped(drawing, footprints, (threads, most), from, how)
}

/// [`thoroughly`], with an effort and held to a scope.
fn scoped(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    (threads, most): (usize, usize),
    from: Option<&Progress>,
    (effort, scope): (Effort, Option<&Scope>),
) -> (Improved, Progress) {
    let ask = Thorough {
        drawing,
        footprints,
        engines: engines(),
        effort,
        budget: 200,
        from,
        scope,
    };
    let mut left = most;
    let mut go_on = || {
        left = left.saturating_sub(1);
        left > 0
    };
    let mut kept = None;
    let mut last = None;
    let mut heard = |better: &Improved| {
        assert!(better.better(), "told only of better boards");
        assert!(last.is_none_or(|was| beats(&better.after, &was)));
        last = Some(better.after);
    };
    let out = thorough_on(threads, ask, &mut go_on, &mut heard, &mut |progress| {
        kept = Some(progress.clone());
    });
    let out = out.expect("a board");
    (out, kept.expect("told at the start"))
}

#[test]
fn a_thorough_run_stopped_anywhere_carries_on() {
    let (bare, footprints) = crossed();
    let (whole, end) = thoroughly(&bare, &footprints, (3, usize::MAX), None);
    assert_eq!((whole.before.open, whole.after.open), (2, 0));
    assert_eq!(whole.after.broken, 0);
    assert_eq!(end.doing(), Doing::Breeding);
    let same = |of: &Improved| (of.after, of.routings, of.tries, of.steps.clone());
    let (one, _) = thoroughly(&bare, &footprints, (1, usize::MAX), None);
    assert_eq!(same(&whole), same(&one));

    let mut seen = HashSet::new();
    for most in (1..whole.routings).step_by(2) {
        let (part, kept) = thoroughly(&bare, &footprints, (3, most), None);
        assert!(part.stopped);
        assert!(kept.routings() <= part.routings);
        let (rest, _) = thoroughly(&bare, &footprints, (3, usize::MAX), Some(&kept));
        assert!(!beats(&part.after, &rest.after), "stopped at {most}");
        assert_eq!(rest.before, whole.before);
        // As if it hadn't been stopped.
        assert_eq!(same(&whole), same(&rest), "stopped at {most}");
        seen.insert(format!("{:?}", kept.doing()));
    }
    assert_eq!(seen.len(), 2, "stopped in both stages: {seen:?}");
}

#[test]
fn improve_after_route_stopped_anywhere_carries_on() {
    let (bare, footprints) = crossed();
    let run = |most, from: Option<&Progress>| {
        let how = (Effort::Routed, None);
        scoped(&bare, &footprints, (3, most), from, how)
    };
    let (whole, _) = run(usize::MAX, None);
    let mut improving = false;
    for most in 1..whole.routings {
        let (part, kept) = run(most, None);
        assert!(part.stopped);
        improving |= kept.doing() == Doing::Improving;
        // Improving, it begins again from its best board.
        let (rest, _) = run(usize::MAX, Some(&kept));
        assert!(!beats(&part.after, &rest.after), "stopped at {most}");
        assert_eq!(rest.before, whole.before);
    }
    assert!(improving, "never stopped while improving");
}

#[test]
fn a_board_improved_first_goes_on_to_breed() {
    let (bare, footprints) = crossed();
    // As Combine does when Route leaves many connections open: this board
    // has too few, so it's begun as Improve and gone on with.
    let kept = (1..).find_map(|most| {
        let how = (Effort::Routed, None);
        let (_, kept) = scoped(&bare, &footprints, (3, most), None, how);
        (kept.doing() == Doing::Improving).then_some(kept)
    });
    let kept = kept.expect("stopped while improving");
    let (out, end) = thoroughly(&bare, &footprints, (3, usize::MAX), Some(&kept));
    assert_eq!(end.doing(), Doing::Breeding);
    assert_eq!((out.after.broken, out.after.open), (0, 0));
}

#[test]
fn a_board_with_nothing_the_router_may_take_up_comes_back_as_it_was() {
    let (bare, footprints) = crossed();
    let (mut done, _) = thoroughly(&bare, &footprints, (3, usize::MAX), None);
    // Drawn by hand, as far as anyone knows.
    board(&mut done.drawing).routes.clear();
    let (again, _) = thoroughly(&done.drawing, &footprints, (3, usize::MAX), None);
    assert!(!again.better(), "{:?}", again.steps);
    assert_eq!(again.drawing, done.drawing);
}

#[test]
fn routed_ends_after_improve_no_better_than_going_on_to_breed() {
    let (bare, footprints) = crossed();
    let how = (Effort::Routed, None);
    let (out, end) = scoped(&bare, &footprints, (1, usize::MAX), None, how);
    assert_eq!(end.doing(), Doing::Improving);
    assert_eq!((out.after.broken, out.after.open), (0, 0));
    let (all, _) = thoroughly(&bare, &footprints, (1, usize::MAX), None);
    assert!(!beats(&out.after, &all.after));

    // Route alone ends sooner still, and what it lays isn't lost.
    let how = (Effort::Route, None);
    let (out, end) = scoped(&bare, &footprints, (1, usize::MAX), None, how);
    assert_eq!(end.doing(), Doing::Routing);
    assert!(out.better() && !beats(&out.after, &all.after));
}

#[test]
fn a_scopes_steps_count_only_what_it_may_route() {
    let (bare, footprints) = crossed();
    let steps = |drawing: &Drawing, scope: &Scope| {
        super::scope_steps(drawing, &footprints, engines(), scope)
    };
    let all = Scope::default();
    let whole = steps(&bare, &all);
    assert!(whole > 0);
    let open = Whole::new(&bare, &footprints).unwrap().look(&bare).open;
    let one = Scope {
        wanted: Some(vec![open[0].clone()]),
        ..Scope::default()
    };
    assert_eq!(steps(&bare, &one) * 2, whole);
    // All laid: as many again to take up, or nothing if that isn't allowed.
    let (done, _) = thoroughly(&bare, &footprints, (1, usize::MAX), None);
    assert_eq!(steps(&done.drawing, &all), whole);
    let stay = Scope {
        routes: Some(HashSet::new()),
        ..Scope::default()
    };
    assert_eq!(steps(&done.drawing, &stay), 0);
}

#[test]
fn only_the_connections_and_routes_picked_are_touched() {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let open = whole.look(&bare).open;
    assert_eq!(open.len(), 2);
    // One connection picked: the other stays open.
    let one = Scope {
        wanted: Some(vec![open[0].clone()]),
        routes: Some(HashSet::new()),
        ..Scope::default()
    };
    let how = (Effort::Thorough, Some(&one));
    let (part, _) = scoped(&bare, &footprints, (1, usize::MAX), None, how);
    assert_eq!((part.after.broken, part.after.open), (0, 1));
    let left = whole.look(&part.drawing).open;
    assert_eq!((&left[0].0, &left[0].1), (&open[1].0, &open[1].1));

    // The rest, with none of what's laid to be taken up: it's all there
    // still, whatever that leaves open.
    let rest = Scope {
        wanted: None,
        ..one
    };
    let how = (Effort::Thorough, Some(&rest));
    let (all, _) = scoped(&part.drawing, &footprints, (1, usize::MAX), None, how);
    assert!(!beats(&all.before, &all.after));
    let (was, is) = (part.drawing, all.drawing);
    let (was, is) = (board_of(&was).unwrap(), board_of(&is).unwrap());
    assert!(was.routes.iter().all(|r| r.intact(is)));
}

#[test]
fn a_level_slope_level_track_has_play_and_sliding_it_costs_nothing() {
    let (bare, footprints) = crossed();
    let whole = Whole::new(&bare, &footprints).unwrap();
    let wanted = look(&whole, bare.clone()).open;
    let mut drawing = bare.clone();
    let way = suggest(&bare, &footprints, &wanted[..1]).remove(0);
    put(&mut drawing, &way.result.expect("a way"));
    // With one bend, only that can go the other way round.
    let play = free_play(&drawing, &footprints);
    assert_eq!((play.routes, play.free, play.flips), (1, 1, 1));
    assert_eq!(play.slide, 0.0);

    // Level, 45° and level again: the 45° piece can go along.
    let laid = board(&mut drawing);
    let points = &mut laid.tracks[0].points;
    let (a, b) = (points[0], points[points.len() - 1]);
    let rise = Pt::new((b.y - a.y).abs() * (b.x - a.x).signum(), b.y - a.y);
    let on = Pt::new((b.x - a.x - rise.x) / 2.0, 0.0);
    *points = vec![a, a + on, a + on + rise, b];
    laid.routes[0].fingerprint = fingerprint(&laid.tracks, &laid.vias);
    let play = free_play(&drawing, &footprints);
    assert_eq!(play.free, 1);
    assert!(play.slide > 2.0, "{play:?}");

    // Slid by chance, it lies elsewhere and scores the same.
    let mut slid = slid_at_random(&drawing, &footprints, 7);
    let (was, now) = (whole.look(&drawing).score, whole.look(&slid).score);
    assert_eq!((was.open, was.broken), (now.open, now.broken));
    assert_eq!(
        (was.vias, was.bends, was.sharp),
        (now.vias, now.bends, now.sharp)
    );
    assert!((was.length - now.length).abs() < 1e-6);
    let after = board(&mut slid);
    assert_ne!(after.tracks[0].points, board(&mut drawing).tracks[0].points);
    assert!(after.routes[0].intact(after), "it still follows its parts");
    // The same chance, the same board.
    let mut again = slid_at_random(&drawing, &footprints, 7);
    assert_eq!(board(&mut again).tracks[0].points, after.tracks[0].points);
}

/// The bare board of [`crossed`] and the badly routed one of [`wandering`],
/// improved on `threads`, stopped after `most` steps: what must be the same
/// whatever the threads.
fn improved_on(
    threads: usize,
    most: usize,
) -> Vec<(super::BoardScore, String, usize, usize, bool)> {
    [crossed(), wandering(2)]
        .into_iter()
        .map(|(drawing, footprints)| {
            let ask = Improve {
                drawing: &drawing,
                footprints: &footprints,
                engines: engines(),
                budget: 60,
                finish: false,
                from: None,
                shorten: None,
                clear: true,
                scope: None,
            };
            let mut left = most;
            let mut go_on = || {
                left = left.saturating_sub(1);
                left > 0
            };
            let mut told = String::new();
            let mut heard = |better: &Improved| told += &better.after.summary();
            let out = improve_on(threads, ask, &mut go_on, &mut heard).expect("a board");
            told += &out.steps.join(", ");
            (out.after, told, out.routings, out.tries, out.stopped)
        })
        .collect()
}

#[test]
fn improve_ends_the_same_whatever_the_threads() {
    for most in [1, 2, 3, 5, 9, 17, usize::MAX] {
        let alone = improved_on(1, most);
        for threads in [2, 3, 12] {
            let together = improved_on(threads, most);
            assert_eq!(alone, together, "{threads} threads, stopped at {most}");
        }
    }
}

/// Halves are tried on their own, but not one already known to be to blame.
#[test]
fn a_half_known_to_be_worse_is_not_looked_at_again() {
    let ids: Vec<uuid::Uuid> = (0..4).map(|_| uuid::Uuid::new_v4()).collect();
    let tried = |bad: usize| {
        let on = std::cell::RefCell::new(Vec::new());
        let (mut kept, mut looks) = (Vec::new(), 0);
        let made = super::turns::by_halves(
            &Drawing::default(),
            ids.clone(),
            &mut |now, some| {
                *on.borrow_mut() = some.to_vec();
                Some(now.clone())
            },
            &mut |_| {
                looks += 1;
                let on = on.borrow();
                let ok = !on.contains(&ids[bad]);
                if ok {
                    kept.extend(on.iter().copied());
                }
                ok
            },
        );
        assert!(made.is_some());
        kept.sort();
        let mut others = ids.clone();
        others.remove(bad);
        others.sort();
        assert_eq!(kept, others);
        looks
    };
    // All, the first two (fine, so it's in the others), the third.
    assert_eq!(tried(3), 3);
    // All, the first two, the first, the second, the last two.
    assert_eq!(tried(0), 5);
}
