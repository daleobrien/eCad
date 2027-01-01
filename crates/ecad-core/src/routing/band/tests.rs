use super::*;
use crate::board_copper::layer_bit;
use crate::geometry::Geometry;
use crate::rules::{FabLimits, NetLimits};
use crate::test_copper::{copper, pad};
use crate::topo::{Leg, Map};

const TOP: CopperLayer = CopperLayer::Top;
/// Half a 0.2 mm track.
const HALF: f64 = 0.1;

/// A side crossed: its left and right ends.
type Side = ((f64, f64), (f64, f64));

fn leg(portals: &[Side], to: (f64, f64)) -> Leg {
    let p = |(x, y): (f64, f64)| Pt::new(x, y);
    Leg {
        layer: TOP,
        from: Pt::ORIGIN,
        to: p(to),
        portals: portals.iter().map(|(l, r)| (p(*l), p(*r))).collect(),
    }
}

#[test]
fn a_wide_corridor_is_one_straight_piece() {
    let leg = leg(&[((5.0, 3.0), (5.0, -3.0))], (10.0, 0.0));
    assert_eq!(pull(&leg), vec![Pt::ORIGIN, Pt::new(10.0, 0.0)]);
}

#[test]
fn a_narrowing_bends_at_its_corner() {
    // The corridor at x = 5 is between y = 1 and y = 3: the path bends at
    // its right-hand (lower) corner, and at the upper one going back.
    let up = leg(&[((5.0, 3.0), (5.0, 1.0))], (10.0, 0.0));
    assert_eq!(
        pull(&up),
        vec![Pt::ORIGIN, Pt::new(5.0, 1.0), Pt::new(10.0, 0.0)]
    );
    let down = leg(&[((5.0, -1.0), (5.0, -3.0))], (10.0, 0.0));
    assert_eq!(
        pull(&down),
        vec![Pt::ORIGIN, Pt::new(5.0, -1.0), Pt::new(10.0, 0.0)]
    );
}

#[test]
fn a_zigzag_corridor_bends_at_each_corner_in_turn() {
    let zig = leg(
        &[((3.0, 4.0), (3.0, 2.0)), ((6.0, -2.0), (6.0, -4.0))],
        (9.0, 0.0),
    );
    assert_eq!(
        pull(&zig),
        vec![
            Pt::ORIGIN,
            Pt::new(3.0, 2.0),
            Pt::new(6.0, -2.0),
            Pt::new(9.0, 0.0)
        ]
    );
}

/// GND pads at (0, 0) and (20, 0), a +3V3 pad at (10, 0) between them,
/// on a board round them.
fn board() -> (Router, Map) {
    let c = copper(
        vec![
            pad("R1", 0.0, 0.0, 0),
            pad("R3", 20.0, 0.0, 0),
            pad("U1", 10.0, 0.0, 1),
        ],
        Vec::new(),
        Vec::new(),
    );
    let r = Router::from_parts(
        c,
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let outline = [
        Pt::new(-5.0, -5.0),
        Pt::new(25.0, -5.0),
        Pt::new(25.0, 5.0),
        Pt::new(-5.0, 5.0),
    ];
    let start = r.start_at(Pt::ORIGIN, TOP);
    let m = Map::new(&r, start, HALF, 0.6, &outline.to_vec().into(), &[TOP]);
    (r, m)
}

fn banded(style: Style) -> Banded {
    let (r, m) = board();
    let top = layer_bit(TOP);
    let plan = m
        .search(&r, Pt::ORIGIN, top, Pt::new(20.0, 0.0), top)
        .unwrap();
    band(&r, m.start(), HALF, &plan, style)
}

#[test]
fn the_band_hugs_the_pad_in_the_way_at_its_gap() {
    let b = banded(Style::AnyAngle);
    assert!(b.problems.is_empty(), "{:?}", b.problems);
    assert_eq!(b.pieces.len(), 1);
    let points = &b.pieces[0].points;
    assert_eq!(points.first(), Some(&Pt::ORIGIN));
    assert_eq!(points.last(), Some(&Pt::new(20.0, 0.0)));
    // Round U1, no further than it must: U1 is 0.5 mm across its radius,
    // and needs 0.2 mm, plus half the track.
    let nearest = points
        .windows(2)
        .map(|w| Geometry::distance_to_segment(Pt::new(10.0, 0.0), w[0], w[1]))
        .fold(f64::MAX, f64::min);
    assert!(nearest >= 0.8 - 1e-3, "{nearest}");
    assert!(nearest < 0.85, "{nearest}");
    // Only a little longer than straight through.
    assert!(b.length > 20.0 && b.length < 20.2, "{}", b.length);
}

/// How many arcs a track of net 0 through `points` is made with, and its
/// points as made.
fn made_with_arcs(r: &Router, points: &[Pt]) -> (usize, Vec<Pt>) {
    use crate::arc_path::Piece;
    let mut c = r.copper().clone();
    c.tracks
        .push(crate::board::Track::new(TOP, HALF * 2.0, points.to_vec()));
    c.group.push(0);
    c.group[1] = 0;
    let mut limits = r.limits().clone();
    limits.set_arcs(0);
    let board = crate::board::Board {
        outline: Vec::new(),
        ..Default::default()
    };
    let done = crate::corners::for_board(&board, &c, &limits).unwrap();
    let arc = |p: &&Piece| matches!(p, Piece::Arc { .. });
    let arcs = done
        .paths
        .get(&0)
        .map_or(0, |path| path.pieces.iter().filter(arc).count());
    (arcs, done.copper.tracks[0].points.clone())
}

fn nearest(points: &[Pt], to: Pt) -> f64 {
    points
        .windows(2)
        .map(|w| Geometry::distance_to_segment(to, w[0], w[1]))
        .fold(f64::MAX, f64::min)
}

#[test]
fn arcs_go_round_the_pad_in_the_way() {
    let (any, b) = (banded(Style::AnyAngle), banded(Style::Arcs));
    assert!(b.problems.is_empty(), "{:?}", b.problems);
    let points = &b.pieces[0].points;
    assert_eq!(points.first(), Some(&Pt::ORIGIN));
    assert_eq!(points.last(), Some(&Pt::new(20.0, 0.0)));
    assert!(b.length < any.length + 0.3, "{} {}", b.length, any.length);
    // As it's made: each bend an arc, but not nearer the pad for it.
    let (arcs, made) = made_with_arcs(&board().0, points);
    assert_eq!(arcs, points.len() - 2, "{points:?}");
    let gap = nearest(&made, Pt::new(10.0, 0.0));
    assert!(gap >= 0.8 - 2e-3, "{gap}");
}

#[test]
fn a_bend_hard_by_copper_is_moved_out_for_its_arc() {
    // A square bend round a pad 0.2 mm across: it needs 0.4 from its
    // middle, so the corner is 0.4 past it both ways.
    let mut small = pad("U1", 10.0, 0.0, 1);
    (small.radius, small.size) = (0.1, crate::model::Size::new(0.2, 0.2));
    let pads = vec![pad("R1", 0.0, -0.4, 0), pad("R3", 10.4, 8.0, 0), small];
    let limits = NetLimits::uniform(0.2, FabLimits::default());
    let names = vec!["GND".into(), "+3V3".into()];
    let r = Router::from_parts(copper(pads, Vec::new(), Vec::new()), limits, names);
    let tight = vec![
        Pt::new(0.0, -0.401),
        Pt::new(10.401, -0.401),
        Pt::new(10.401, 8.0),
    ];
    let start = r.start_at(tight[0], TOP);
    let (points, all) = finish(&r, start, (TOP, HALF), tight.clone(), Style::Arcs);
    assert!(all && points.len() == 3);
    assert_eq!((points[0], points[2]), (tight[0], tight[2]));
    let out = points[1].distance(tight[1]);
    assert!(out > 0.2 && out <= HALF * 4.0 + 1e-9, "{out}");
    // Made, it curves far wider than it could have, and keeps its gap.
    let long = crate::geometry::path_length;
    let cut = |points: &[Pt]| {
        let (arcs, made) = made_with_arcs(&r, points);
        assert_eq!(arcs, 1);
        assert!(nearest(&made, Pt::new(10.0, 0.0)) >= 0.4 - 2e-3);
        long(points) - long(&made)
    };
    let (wide, was) = (cut(&points), cut(&tight));
    assert!(wide > 1.5 * was, "{wide} {was}");
}

#[test]
fn a_bend_isnt_moved_out_over_the_boards_edge() {
    // As above, but with the edge just the fab's room past the corner.
    let mut small = pad("U1", 10.0, 0.0, 1);
    (small.radius, small.size) = (0.1, crate::model::Size::new(0.2, 0.2));
    let pads = vec![pad("R1", 0.0, 0.3, 0), pad("R3", 9.7, 8.0, 0), small];
    let limits = NetLimits::uniform(0.2, FabLimits::default());
    let room = HALF + limits.fab.edge;
    let tight = vec![
        Pt::new(0.0, -0.401),
        Pt::new(10.401, -0.401),
        Pt::new(10.401, 8.0),
    ];
    let (right, low) = (10.401 + room + 0.01, -0.401 - room - 0.01);
    let outline = [
        Pt::new(-5.0, low),
        Pt::new(right, low),
        Pt::new(right, 12.0),
        Pt::new(-5.0, 12.0),
    ];
    let names = vec!["GND".into(), "+3V3".into()];
    let r = Router::from_parts(copper(pads, Vec::new(), Vec::new()), limits, names)
        .on_board(&outline.to_vec().into());
    let start = r.start_at(tight[0], TOP);
    let points = finish(&r, start, (TOP, HALF), tight, Style::Arcs).0;
    assert!(
        crate::corners::clear_of_edge(&outline.to_vec().into(), &points, room),
        "{points:?}"
    );
}

#[test]
fn a_path_with_room_for_its_arcs_is_left_as_it_is() {
    let (r, m) = board();
    let on = (TOP, HALF);
    let open = vec![Pt::ORIGIN, Pt::new(6.0, 3.0), Pt::new(20.0, 0.0)];
    let again = |points: Vec<Pt>| finish(&r, m.start(), on, points, Style::Arcs).0;
    assert_eq!(again(open.clone()), open);
    // So is one that was given the room, when it's done over.
    let once = banded(Style::Arcs).pieces[0].points.clone();
    let twice = again(once.clone());
    let moved = once.iter().zip(&twice).map(|(a, b)| a.distance(*b));
    assert!(moved.fold(0.0, f64::max) < 0.05, "{once:?} {twice:?}");
}

#[test]
fn the_diagonal_style_is_level_upright_and_45_and_clear() {
    let b = banded(Style::Diagonal);
    assert!(b.problems.is_empty(), "{:?}", b.problems);
    let points = &b.pieces[0].points;
    assert_eq!(points.last(), Some(&Pt::new(20.0, 0.0)));
    for w in points.windows(2) {
        let (dx, dy) = ((w[1].x - w[0].x).abs(), (w[1].y - w[0].y).abs());
        assert!(
            dx < 1e-3 || dy < 1e-3 || (dx - dy).abs() < 1e-3,
            "{points:?}"
        );
    }
    // It doesn't wander: a 45° detour round U1 adds well under 2 mm.
    assert!(b.length < 22.0, "{}", b.length);
}

#[test]
fn a_piece_no_bend_reaches_is_stepped_along_at_45() {
    // GND from (0, 0) to (10, 4), with +3V3 pads at both corners of the
    // two 45° bends between them: the straight line is clear, but neither
    // bend is. It's still drawn at 45°, in shorter steps.
    let c = copper(
        vec![
            pad("R1", 0.0, 0.0, 0),
            pad("R2", 10.0, 4.0, 0),
            pad("U1", 6.0, 0.0, 1),
            pad("U2", 4.0, 4.0, 1),
        ],
        Vec::new(),
        Vec::new(),
    );
    let r = Router::from_parts(
        c,
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let start = r.start_at(Pt::ORIGIN, TOP);
    let end = Pt::new(10.0, 4.0);
    let (points, all) = finish(
        &r,
        start,
        (TOP, HALF),
        vec![Pt::ORIGIN, end],
        Style::Diagonal,
    );
    assert!(all, "{points:?}");
    assert_eq!(points.first(), Some(&Pt::ORIGIN));
    assert_eq!(points.last(), Some(&end));
    for w in points.windows(2) {
        let (dx, dy) = ((w[1].x - w[0].x).abs(), (w[1].y - w[0].y).abs());
        assert!(
            dx < 1e-3 || dy < 1e-3 || (dx - dy).abs() < 1e-3,
            "{points:?}"
        );
    }
    let rest = &points[1..];
    assert!(r
        .in_the_way(start, TOP, HALF, Pt::ORIGIN, rest, end)
        .is_none());
}

#[test]
fn a_path_round_a_notch_isnt_straightened_across_it() {
    // A notch 4 mm wide from the top edge down to y = 4: no copper there
    // to keep a straight track out.
    let outline = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (12.0, 10.0),
        (12.0, 4.0),
        (8.0, 4.0),
        (8.0, 10.0),
        (0.0, 10.0),
    ]
    .map(|(x, y)| Pt::new(x, y));
    let r = Router::from_parts(
        copper(
            vec![pad("R1", 4.0, 7.0, 0), pad("R2", 16.0, 7.0, 0)],
            Vec::new(),
            Vec::new(),
        ),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into()],
    )
    .on_board(&outline.to_vec().into());
    let round = [(4.0, 7.0), (7.0, 3.0), (13.0, 3.0), (16.0, 7.0)].map(|(x, y)| Pt::new(x, y));
    let start = r.start_at(round[0], TOP);
    let tight = tighten(&r, start, (TOP, HALF), &round);
    assert_eq!(tight, round);
    let (points, all) = finish(&r, start, (TOP, HALF), tight, Style::Diagonal);
    assert!(all, "{points:?}");
    assert_eq!((points[0], points[points.len() - 1]), (round[0], round[3]));
    assert!(r.clear_of_edge(HALF, points[0], &points[1..]), "{points:?}");
}

/// A router knowing GND pads at the ends of a path to (12, 4) and +3V3 pads
/// at `others`, and the start of a route from the first.
fn past(others: &[(f64, f64)]) -> (Router, Start) {
    let mut pads = vec![pad("R1", 0.0, 0.0, 0), pad("R2", 12.0, 4.0, 0)];
    pads.extend(others.iter().map(|&(x, y)| pad("U1", x, y, 1)));
    let r = Router::from_parts(
        copper(pads, Vec::new(), Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let start = r.start_at(Pt::ORIGIN, TOP);
    (r, start)
}

/// Level, up, level, up: three turns, no longer than one would be.
const JOGGED: [(f64, f64); 5] = [(0.0, 0.0), (3.0, 0.0), (5.0, 2.0), (10.0, 2.0), (12.0, 4.0)];

fn jogged() -> Vec<Pt> {
    JOGGED.map(|(x, y)| Pt::new(x, y)).to_vec()
}

/// [`jogged`] past pads at `others`, with the turns it can do without gone.
fn unjogged(others: &[(f64, f64)]) -> Vec<Pt> {
    let (r, start) = past(others);
    let end = Pt::new(12.0, 4.0);
    let clear = |from: Pt, way: &[Pt]| r.in_the_way(start, TOP, HALF, from, way, end).is_none();
    fewer_turns(jogged(), Style::Diagonal, clear)
}

#[test]
fn a_jog_one_bend_can_do_without_goes() {
    // Up last where a pad is in the way of up first, and up first where
    // one is in the way of up last.
    let points = |list: [(f64, f64); 3]| list.map(|(x, y)| Pt::new(x, y));
    let last = points([(0.0, 0.0), (8.0, 0.0), (12.0, 4.0)]);
    assert_eq!(unjogged(&[(4.0, 4.0)]), last);
    let first = points([(0.0, 0.0), (4.0, 4.0), (12.0, 4.0)]);
    assert_eq!(unjogged(&[(8.0, 0.0)]), first);
}

#[test]
fn a_jog_round_copper_stays() {
    // Pads where both single bends would run: up, level, up still goes
    // between, with a turn fewer.
    let two = [(0.0, 0.0), (2.0, 2.0), (10.0, 2.0), (12.0, 4.0)].map(|(x, y)| Pt::new(x, y));
    assert_eq!(unjogged(&[(8.0, 0.0), (4.0, 4.0)]), two);
    // And with every way of two turns blocked too.
    let all = [(8.0, 0.0), (4.0, 4.0), (2.0, 2.0), (8.0, 4.0)];
    assert_eq!(unjogged(&all), jogged());
}

#[test]
fn a_turn_that_saves_length_stays() {
    // Two turns round a corner cut at 45°: one would be longer.
    let cut = [(0.0, 0.0), (5.0, 0.0), (7.0, 2.0), (7.0, 8.0)].map(|(x, y)| Pt::new(x, y));
    let clear = |_: Pt, way: &[Pt]| way.len() == 1;
    assert_eq!(fewer_turns(cut.to_vec(), Style::Diagonal, clear), cut);
}
