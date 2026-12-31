//! Re-route to match: after a routing option changes, the routes laid
//! before that go against it are laid again, and with an option loosened
//! those it can make shorter; hand-drawn copper stays, and nothing more is
//! left to route.

mod common;

use std::collections::HashMap;

use common::{board_of, errors, pour_board, pour_footprints, SMD};
use ecad_core::band::Style;
use ecad_core::footprint::Footprint;
use ecad_core::laid::fingerprint;
use ecad_core::model::Drawing;
use ecad_core::pour::fill_board;
use ecad_core::rules::set_board_style;
use ecad_core::suggest::{
    plan_route, put, reroute, Loosened, Rematch, Rematched, Request, Reroute,
};
use ecad_core::tuning::Tuning;
use ecad_core::{Board, BoardCopper, CopperLayer, Netlist, Pt, Via};
use uuid::Uuid;

/// A top pad, and one on the bottom each side of it, all on one net. The
/// sides are off 45° from it.
const TOP: Pt = Pt { x: 20.0, y: 20.0 };
const RIGHT: Pt = Pt { x: 40.0, y: 23.0 };
const BELOW: Pt = Pt { x: 23.0, y: 38.0 };

const VIAS: Loosened = Loosened {
    vias: true,
    angles: false,
};
const ANGLES: Loosened = Loosened {
    vias: false,
    angles: true,
};

type Fps = HashMap<String, Footprint>;

fn board_mut(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

/// The board with a route from each of `sides` to the top pad, laid with
/// vias in pads or not and in `style`.
fn laid(sides: &[Pt], in_pads: bool, style: Style) -> (Drawing, Fps) {
    let pads: Vec<_> = [TOP].iter().chain(sides).map(|p| (SMD, *p)).collect();
    let mut drawing = pour_board(&pads, false, Vec::new());
    let footprints = pour_footprints();
    set_board_style(&mut drawing, style);
    let board = board_mut(&mut drawing);
    board.vias_in_pads = in_pads;
    for placement in &mut board.placements[1..] {
        placement.side = Some(CopperLayer::Bottom);
    }
    let netlist = Netlist::new(&drawing);
    for &from in sides {
        let request = Request {
            from,
            from_layers: None,
            to: TOP,
            to_layers: None,
            width: None,
        };
        let way = plan_route(&drawing, &footprints, &netlist, request).expect("routed");
        put(&mut drawing, &way);
    }
    assert_eq!(open(&drawing, &footprints), 0);
    (drawing, footprints)
}

fn open(drawing: &Drawing, footprints: &Fps) -> usize {
    BoardCopper::new(drawing, footprints).unrouted().len()
}

/// How many vias touch a pad.
fn in_pads(drawing: &Drawing, footprints: &Fps) -> usize {
    let copper = BoardCopper::new(drawing, footprints);
    let vias = copper.vias.iter();
    vias.filter(|v| copper.via_in_pad(v.at, v.diameter / 2.0))
        .count()
}

/// How many routes go against the options, how many might be shorter, and
/// how many vias in pads stay.
fn counts(drawing: &Drawing, footprints: &Fps, loosened: Loosened) -> (usize, usize, usize) {
    let list = found(drawing, footprints, loosened);
    (list.against(), list.shorter(), list.held)
}

fn found(drawing: &Drawing, footprints: &Fps, loosened: Loosened) -> Rematch {
    let copper = BoardCopper::new(drawing, footprints);
    Rematch::of(drawing, &Netlist::new(drawing), &copper, loosened)
}

/// `found` laid again: nothing left open, and no rule broken.
fn run(drawing: &Drawing, footprints: &Fps, found: &Rematch) -> Rematched {
    let done = found
        .run(drawing, footprints, None, &mut |_| true)
        .expect("not stopped");
    assert_eq!(open(&done.drawing, footprints), 0);
    assert!(errors(&done.drawing, footprints).is_empty());
    done
}

#[test]
fn a_via_in_a_pad_moves_out_once_theyre_kept_out() {
    let (mut drawing, footprints) = laid(&[RIGHT], true, Style::Diagonal);
    assert!(in_pads(&drawing, &footprints) > 0);
    assert_eq!(found(&drawing, &footprints, VIAS).against(), 0);
    board_mut(&mut drawing).vias_in_pads = false;
    let list = found(&drawing, &footprints, Loosened::default());
    assert_eq!((list.against(), list.shorter(), list.held), (1, 0, 0));
    let done = run(&drawing, &footprints, &list);
    assert_eq!((done.relaid, done.stuck), (1, 0));
    assert_eq!(in_pads(&done.drawing, &footprints), 0);
    let after = counts(&done.drawing, &footprints, Loosened::default());
    assert_eq!(after, (0, 0, 0));
}

#[test]
fn routes_sharing_a_via_in_a_pad_move_together() {
    let (mut drawing, footprints) = laid(&[RIGHT, BELOW], true, Style::Diagonal);
    board_mut(&mut drawing).vias_in_pads = false;
    let list = found(&drawing, &footprints, Loosened::default());
    assert_eq!(list.against(), 2);
    let done = run(&drawing, &footprints, &list);
    assert_eq!(done.relaid, 2);
    assert_eq!(in_pads(&done.drawing, &footprints), 0);
}

#[test]
fn a_via_beside_a_pad_goes_in_only_once_that_is_newly_allowed() {
    let (mut drawing, footprints) = laid(&[RIGHT], false, Style::Diagonal);
    assert_eq!(in_pads(&drawing, &footprints), 0);
    assert_eq!(counts(&drawing, &footprints, VIAS), (0, 0, 0));
    board_mut(&mut drawing).vias_in_pads = true;
    assert_eq!(
        counts(&drawing, &footprints, Loosened::default()),
        (0, 0, 0),
        "nothing goes against the options"
    );
    let list = found(&drawing, &footprints, VIAS);
    assert_eq!((list.against(), list.shorter()), (0, 1));
    let done = run(&drawing, &footprints, &list);
    assert_eq!(done.relaid, 1);
    assert!(in_pads(&done.drawing, &footprints) > 0);
}

/// The least gap between a via and a pad of `drawing`, all one net.
fn least_gap(drawing: &Drawing, footprints: &Fps) -> f64 {
    let copper = BoardCopper::new(drawing, footprints);
    let gaps = copper.vias.iter().flat_map(|v| {
        let pads = copper.pads.iter();
        pads.map(|p| p.distance_to_segment(v.at, v.at) - v.diameter / 2.0)
    });
    gaps.fold(f64::INFINITY, f64::min)
}

#[test]
fn a_via_kept_out_of_pads_stands_off_them_and_a_track_joins_it() {
    let gap = Tuning::default().topo.pad_gap;
    let (drawing, footprints) = laid(&[RIGHT, BELOW], false, Style::Diagonal);
    assert!(least_gap(&drawing, &footprints) >= gap - 1e-6);
    // Without its tracks each pad is on its own: no via joins one by touch.
    let mut bare = drawing.clone();
    board_mut(&mut bare).tracks.clear();
    assert_eq!(open(&bare, &footprints), 2);
}

#[test]
fn a_route_whose_via_only_touches_its_pad_is_laid_again_with_a_gap() {
    let gap = Tuning::default().topo.pad_gap;
    for in_pads in [false, true] {
        let (mut drawing, footprints) = laid(&[RIGHT], false, Style::AnyAngle);
        let board = board_mut(&mut drawing);
        board.vias_in_pads = in_pads;
        // The via and the ends of the tracks on it, up against the pad.
        let was = board.vias[0].at;
        let pad = [TOP, RIGHT]
            .into_iter()
            .min_by(|a, b| a.distance(was).total_cmp(&b.distance(was)))
            .unwrap();
        let off = least_gap(&drawing, &footprints);
        let to = was + (pad - was).unit().unwrap() * off;
        let board = board_mut(&mut drawing);
        board.vias[0].at = to;
        for p in board.tracks.iter_mut().flat_map(|t| &mut t.points) {
            if p.distance(was) < 1e-6 {
                *p = to;
            }
        }
        let route = &mut board.routes[0];
        route.fingerprint = fingerprint(&board.tracks, &board.vias);
        let list = found(&drawing, &footprints, Loosened::default());
        assert_eq!(list.against(), 1, "vias in pads {in_pads}");
        let done = run(&drawing, &footprints, &list);
        assert_eq!(done.relaid, 1);
        let least = least_gap(&done.drawing, &footprints);
        // Or in the pad, where it may be.
        assert!(least >= gap - 1e-6 || (in_pads && least < -0.2), "{least}");
    }
}

#[test]
fn copper_put_there_by_hand_stays() {
    let (mut drawing, footprints) = laid(&[RIGHT], true, Style::Diagonal);
    let board = board_mut(&mut drawing);
    board.vias_in_pads = false;
    board.routes.clear();
    let list = found(&drawing, &footprints, Loosened::default());
    assert_eq!((list.against(), list.held), (0, 1));
    let done = run(&drawing, &footprints, &list);
    assert_eq!(board_of(&done.drawing), board_of(&drawing));
}

#[test]
fn a_change_of_angles_lays_routes_again_both_ways() {
    let (mut drawing, footprints) = laid(&[RIGHT], true, Style::AnyAngle);
    assert_eq!(counts(&drawing, &footprints, ANGLES), (0, 0, 0));
    set_board_style(&mut drawing, Style::Diagonal);
    let list = found(&drawing, &footprints, Loosened::default());
    assert_eq!(list.against(), 1);
    let mut square = run(&drawing, &footprints, &list).drawing;
    assert_eq!(counts(&square, &footprints, Loosened::default()), (0, 0, 0));
    set_board_style(&mut square, Style::AnyAngle);
    let list = found(&square, &footprints, ANGLES);
    assert_eq!((list.against(), list.shorter()), (0, 1));
    let done = run(&square, &footprints, &list);
    assert_eq!(done.relaid, 1);
}

#[test]
fn a_board_changed_to_90_lays_its_slanting_routes_square() {
    let slants = |drawing: &Drawing| {
        let tracks = &board_of(drawing).tracks;
        tracks.iter().any(|t| !Style::Square.allows(&t.points))
    };
    for was in [Style::Diagonal, Style::AnyAngle] {
        let (mut drawing, footprints) = laid(&[RIGHT], true, was);
        assert!(slants(&drawing));
        set_board_style(&mut drawing, Style::Square);
        let list = found(&drawing, &footprints, Loosened::default());
        assert_eq!(list.against(), 1);
        let mut square = run(&drawing, &footprints, &list).drawing;
        assert!(!slants(&square));
        assert_eq!(counts(&square, &footprints, Loosened::default()), (0, 0, 0));
        // And 45° allowed again cuts its corner.
        set_board_style(&mut square, Style::Diagonal);
        let list = found(&square, &footprints, ANGLES);
        assert_eq!((list.against(), list.shorter()), (0, 1));
        assert!(slants(&run(&square, &footprints, &list).drawing));
    }
}

#[test]
fn pads_joined_through_a_pour_stay_joined() {
    // Top pads, each down to a bottom pour by a via in it: joined with no
    // track, so with no route's record.
    let pads = [(SMD, TOP), (SMD, RIGHT), (SMD, BELOW)];
    let mut drawing = pour_board(&pads, true, Vec::new());
    let footprints = pour_footprints();
    for (_, at) in pads {
        board_mut(&mut drawing).vias.push(Via {
            id: Uuid::new_v4(),
            at,
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        });
    }
    let open = |drawing: &Drawing| {
        let fills = fill_board(drawing, &footprints);
        let copper = BoardCopper::with_fills(drawing, &footprints, Some(&fills));
        copper.unrouted().len()
    };
    assert_eq!(open(&drawing), 0);
    assert_eq!(in_pads(&drawing, &footprints), 3);
    board_mut(&mut drawing).vias_in_pads = false;
    let done = found(&drawing, &footprints, Loosened::default())
        .run(&drawing, &footprints, None, &mut |_| true)
        .expect("not stopped");
    assert_eq!(done.relaid, 3);
    assert_eq!(done.stuck, 0, "{:?}", done.why);
    assert_eq!(in_pads(&done.drawing, &footprints), 0);
    assert_eq!(open(&done.drawing), 0);
}

#[test]
fn stopping_gives_nothing() {
    let (mut drawing, footprints) = laid(&[RIGHT], true, Style::Diagonal);
    board_mut(&mut drawing).vias_in_pads = false;
    let list = found(&drawing, &footprints, Loosened::default());
    assert!(list
        .run(&drawing, &footprints, None, &mut |_| false)
        .is_none());
}

#[test]
fn re_routing_one_track_goes_by_the_options_though_it_costs_more() {
    let (mut drawing, footprints) = laid(&[RIGHT], true, Style::Diagonal);
    let again = |drawing: &Drawing| {
        let board = board_of(drawing);
        let copper = BoardCopper::new(drawing, &footprints);
        let one = Reroute::of(board, &copper, board.tracks[0].id).expect("a route");
        reroute(drawing, &footprints, &[one], &mut || true).expect("laid again")
    };
    assert_eq!(board_of(&again(&drawing)), board_of(&drawing));
    board_mut(&mut drawing).vias_in_pads = false;
    let after = again(&drawing);
    assert_eq!(in_pads(&after, &footprints), 0);
    assert_eq!(open(&after, &footprints), 0);
}
