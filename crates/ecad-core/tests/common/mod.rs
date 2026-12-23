//! Boards shared by the routing tests: R11's walled boards (a pocket in a
//! corner, walled off by rows of pads on no net, whose only way out is a
//! gap that fits one track), a clear board, a board with a pour, and one
//! with a keep-out across it.

#![allow(dead_code)]

use std::collections::HashMap;

use ecad_core::band::Style;
use ecad_core::connections::{Connections, End};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::laid::{fingerprint, lay_points, Ends, LaidLeg, LaidRoute, PadRef};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::route::Router;
use ecad_core::rules::NetLimits;
use ecad_core::suggest::{put, suggest_steered, Suggestion};
use ecad_core::topo::Steer;
use ecad_core::{
    Board, BoardCopper, BoardPlacement, CopperLayer, Keepout, Netlist, Pt, Track, Via, Zone,
};
use uuid::Uuid;

/// The pocket's walls: a row along the top from the board's left edge,
/// and a row down its right side to the board's bottom edge, leaving a
/// gap at the corner between their ends.
pub const TOP_ROW: (Pt, usize) = (Pt { x: 0.5, y: 30.0 }, 29);
pub const SIDE_ROW: (Pt, usize) = (Pt { x: 30.0, y: 31.7 }, 19);
/// The middle of the gap.
pub const GAP: Pt = Pt { x: 29.25, y: 30.85 };

pub fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

pub fn part(prefix: &str, index: i32, footprint: &str, at: Pt) -> Part {
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(index),
        footprint: footprint.into(),
        ..PartInfo::default()
    };
    Part::new(vec![pin(1, at)], Some(info))
}

pub fn placement(part: &Part, footprint: &str, at: Pt) -> BoardPlacement {
    BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: footprint.into(),
        offset: at,
        ..BoardPlacement::default()
    }
}

pub fn pad(number: i32, center: Pt, size: f64) -> Pad {
    Pad {
        number,
        center,
        size: Size::new(size, size),
        ..Pad::default()
    }
}

/// A row of `n` pads 1 mm apart, 0.9 mm across, numbered past any pin so
/// they're on no net.
pub fn row(name: &str, step: Pt, n: usize) -> (String, Footprint) {
    let pads = (0..n)
        .map(|i| {
            pad(
                100 + i as i32,
                Pt::new(step.x * i as f64, step.y * i as f64),
                0.9,
            )
        })
        .collect();
    (
        name.to_string(),
        Footprint {
            name: name.into(),
            pads,
            ..Footprint::default()
        },
    )
}

/// The walled board with two connections: `short` (its ends) and `long`.
pub fn walled(short: (Pt, Pt), long: (Pt, Pt)) -> (Drawing, HashMap<String, Footprint>) {
    walled_with(&[short, long])
}

/// The walled board with a connection between each pair of ends given:
/// connection `k` is R`2k + 1` to R`2k + 2`, its wire at y = 20k.
pub fn walled_with(ends: &[(Pt, Pt)]) -> (Drawing, HashMap<String, Footprint>) {
    let mut parts = Vec::new();
    let mut placements = Vec::new();
    for (k, &(a, b)) in ends.iter().enumerate() {
        let y = 20.0 * k as f64;
        let from = part("R", 2 * k as i32 + 1, "PAD", Pt::new(0.0, y));
        let to = part("R", 2 * k as i32 + 2, "PAD", Pt::new(50.0, y));
        placements.push(placement(&from, "PAD", a));
        placements.push(placement(&to, "PAD", b));
        parts.push(from);
        parts.push(to);
        parts.push(Part::new(
            vec![Primitive::new(
                PrimitiveKind::Wire,
                vec![Pt::new(0.0, y), Pt::new(50.0, y)],
            )],
            None,
        ));
    }
    for (k, (name, (at, _))) in [("TOP", TOP_ROW), ("SIDE", SIDE_ROW)]
        .into_iter()
        .enumerate()
    {
        let wall = part(
            "W",
            k as i32 + 1,
            name,
            Pt::new(0.0, 100.0 + 20.0 * k as f64),
        );
        placements.push(placement(&wall, name, at));
        parts.push(wall);
    }
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            layer_count: 1,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let footprints = HashMap::from([
        (
            "PAD".to_string(),
            Footprint {
                name: "PAD".into(),
                pads: vec![pad(1, Pt::ORIGIN, 1.0)],
                ..Footprint::default()
            },
        ),
        row("TOP", Pt::new(1.0, 0.0), TOP_ROW.1),
        row("SIDE", Pt::new(0.0, 1.0), SIDE_ROW.1),
    ]);
    (drawing, footprints)
}

/// The first fixture: a short connection straight across the gap, outside
/// the pocket (it could go round the walls' ends), and a long one from
/// inside the pocket, which can only leave by the gap.
pub fn crowded() -> (Drawing, HashMap<String, Footprint>) {
    walled(
        (
            Pt::new(GAP.x - 4.0, GAP.y - 4.0),
            Pt::new(GAP.x + 4.0, GAP.y + 4.0),
        ),
        (Pt::new(15.0, 40.0), Pt::new(45.0, 18.0)),
    )
}

/// `crowded()`'s two connections and a third from (5, 5) to (12, 5), far
/// from the walls, so Shortest first lays it first and it is nowhere near
/// the gap.
pub fn crowded_and_far() -> (Drawing, HashMap<String, Footprint>) {
    walled_with(&[
        (
            Pt::new(GAP.x - 4.0, GAP.y - 4.0),
            Pt::new(GAP.x + 4.0, GAP.y + 4.0),
        ),
        (Pt::new(15.0, 40.0), Pt::new(45.0, 18.0)),
        (Pt::new(5.0, 5.0), Pt::new(12.0, 5.0)),
    ])
}

/// Both connections leave the pocket by the gap: there's room for one.
pub fn both_inside() -> (Drawing, HashMap<String, Footprint>) {
    walled(
        (
            Pt::new(GAP.x - 3.0, GAP.y + 3.0),
            Pt::new(GAP.x + 3.0, GAP.y - 3.0),
        ),
        (Pt::new(15.0, 40.0), Pt::new(45.0, 18.0)),
    )
}

/// The connections still to route, shortest first.
pub fn wanted(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<(End, End)> {
    let mut wanted: Vec<(End, End)> = Connections::new(&BoardCopper::new(drawing, footprints))
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    wanted.sort_by(|a, b| a.0.at.distance(a.1.at).total_cmp(&b.0.at.distance(b.1.at)));
    wanted
}

pub fn plain(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    steer: Steer<'_>,
) -> Vec<Suggestion> {
    let mut found = Vec::new();
    suggest_steered(drawing, footprints, wanted, steer, &mut |s| {
        found.push(s);
        true
    });
    found
}

pub fn routed(found: &[Suggestion]) -> usize {
    found.iter().filter(|s| s.result.is_ok()).count()
}

pub fn board_of(drawing: &Drawing) -> &Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_ref().unwrap()
}

/// Design Check's errors on the board in `drawing`.
pub fn errors(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<String> {
    let board = board_of(drawing);
    let netlist = Netlist::new(drawing);
    let limits = NetLimits::new(drawing, &netlist, board);
    BoardCopper::new(drawing, footprints)
        .problems(board, &limits, |n| netlist.nets[n].name.clone())
        .into_iter()
        .filter(|p| p.error)
        .map(|p| p.message)
        .collect()
}

/// The copper laid, rounded to a micron, sorted: to compare two results.
pub fn copper(found: &[Suggestion]) -> Vec<String> {
    let mut out: Vec<String> = found
        .iter()
        .filter_map(|s| s.result.as_ref().ok())
        .flat_map(|l| {
            l.tracks.iter().map(|t| {
                let points: Vec<(i64, i64)> = t
                    .points
                    .iter()
                    .map(|p| ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64))
                    .collect();
                format!("{:?}{points:?}", t.layer)
            })
        })
        .collect();
    out.sort();
    out
}

/// R1 pin 1 wired to R2 pin 1, 20 mm apart on a clear two-layer board
/// (as `engine_choice.rs` has it).
pub fn clear() -> (Drawing, HashMap<String, Footprint>) {
    let r1 = part("R", 1, "PAD", Pt::new(0.0, 0.0));
    let r2 = part("R", 2, "PAD", Pt::new(50.0, 0.0));
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)],
        )],
        None,
    );
    let placements = vec![
        placement(&r1, "PAD", Pt::new(10.0, 25.0)),
        placement(&r2, "PAD", Pt::new(30.0, 25.0)),
    ];
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![r1, r2, wire];
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let pad = Footprint {
        name: "PAD".into(),
        pads: vec![pad(1, Pt::ORIGIN, 1.5)],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("PAD".to_string(), pad)]))
}

/// An SMD pad's footprint on the pour board, on the top.
pub const SMD: &str = "SMD";
/// A through-hole pad's footprint on the pour board.
pub const THT: &str = "THT";

/// The pour board's footprints (as `pour_link.rs` has them).
pub fn pour_footprints() -> HashMap<String, Footprint> {
    let smd = Footprint {
        name: SMD.into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.5, 1.5),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    let tht = Footprint {
        name: THT.into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.7, 1.7),
            drill: Some(1.0),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    HashMap::from([(SMD.to_string(), smd), (THT.to_string(), tht)])
}

/// A 60 × 40 mm two-layer board with one pad of each footprint given at
/// each point, all wired to one net, and a pour of that net on the
/// bottom (when `pour`). Also the tracks given, on the top, of no net (as
/// `pour_link.rs` has it).
pub fn pour_board(pads: &[(&str, Pt)], pour: bool, tracks: Vec<Track>) -> Drawing {
    let parts: Vec<Part> = pads
        .iter()
        .enumerate()
        .map(|(i, (footprint, _))| {
            part("R", i as i32 + 1, footprint, Pt::new(i as f64 * 50.0, 0.0))
        })
        .collect();
    let placements = parts
        .iter()
        .zip(pads)
        .map(|(part, (footprint, at))| placement(part, footprint, *at))
        .collect();
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::ORIGIN, Pt::new((pads.len() - 1) as f64 * 50.0, 0.0)],
        )],
        None,
    );
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages[0].parts.push(wire);
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(60.0, 0.0),
                Pt::new(60.0, 40.0),
                Pt::new(0.0, 40.0),
            ],
            placements,
            tracks,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    if pour {
        let net = Netlist::new(&drawing).nets[0].name.clone();
        let page = drawing.board_page_index().unwrap();
        let board = drawing.pages[page].board.as_mut().unwrap();
        board.zones.push(Zone::new(&net, CopperLayer::Bottom));
    }
    drawing
}

/// R1 pin 1 wired to R2 pin 1, their pads 20 mm apart, on the board
/// `maze_engine.rs` routes on (30 mm tall), with a keep-out across its
/// whole height between them.
pub fn walled_off() -> (Drawing, HashMap<String, Footprint>) {
    let r1 = part("R", 1, "PAD", Pt::new(0.0, 0.0));
    let r2 = part("R", 2, "PAD", Pt::new(50.0, 0.0));
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)],
        )],
        None,
    );
    let (lo, hi) = (Pt::new(19.0, 10.0), Pt::new(21.0, 40.0));
    let keepout = Keepout::new(vec![
        Pt::new(lo.x, lo.y),
        Pt::new(hi.x, lo.y),
        Pt::new(hi.x, hi.y),
        Pt::new(lo.x, hi.y),
    ]);
    let placements = vec![
        placement(&r1, "PAD", Pt::new(10.0, 25.0)),
        placement(&r2, "PAD", Pt::new(30.0, 25.0)),
    ];
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![r1, r2, wire];
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 10.0),
                Pt::new(40.0, 10.0),
                Pt::new(40.0, 40.0),
                Pt::new(0.0, 40.0),
            ],
            placements,
            keepouts: vec![keepout],
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let pad = Footprint {
        name: "PAD".into(),
        pads: vec![pad(1, Pt::ORIGIN, 1.5)],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("PAD".to_string(), pad)]))
}

/// R14's bus boards: a two-layer board of the default size and rules
/// (tracks 0.25 mm, gaps 0.2 mm, so a pitch of 0.45 mm), headers J1 and
/// J2 with `far.len()` pins each, SMD pads 1.0 mm square in a column
/// 2.54 mm apart (pin `k` at (0, 2.54 × (k - 1))), J1 at (10, 10) and
/// J2 at (35, 10). J1 pin `k` is wired to J2 pin `far[k - 1]`. With
/// `wall`, a column of no-net pads at (22.5, 8), from y 8 to 15, across
/// the first three pins' straight lines.
pub fn headers(far: &[i32], wall: bool) -> (Drawing, HashMap<String, Footprint>) {
    let n = far.len();
    let pins = |x: f64| -> Vec<Primitive> {
        (0..n)
            .map(|k| pin(k as i32 + 1, Pt::new(x, 20.0 * k as f64)))
            .collect()
    };
    let header = |prefix: &str, index: i32, x: f64| {
        let info = PartInfo {
            prefix: prefix.into(),
            index: Some(index),
            footprint: "HDR".into(),
            ..PartInfo::default()
        };
        Part::new(pins(x), Some(info))
    };
    let (j1, j2) = (header("J", 1, 0.0), header("J", 2, 100.0));
    let mut placements = vec![
        placement(&j1, "HDR", Pt::new(10.0, 10.0)),
        placement(&j2, "HDR", Pt::new(35.0, 10.0)),
    ];
    let mut parts = vec![j1, j2];
    // Each net is a short named stub at each of its two pins, so wires
    // never cross.
    let stub = |name: &str, a: Pt, b: Pt| {
        let wire = Primitive::new(PrimitiveKind::Wire, vec![a, b]);
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![a]);
        label.text = name.into();
        [Part::new(vec![wire], None), Part::new(vec![label], None)]
    };
    for (k, &to) in far.iter().enumerate() {
        let name = format!("N{}", k + 1);
        let y = 20.0 * k as f64;
        parts.extend(stub(&name, Pt::new(0.0, y), Pt::new(-5.0, y)));
        let y = 20.0 * (to - 1) as f64;
        parts.extend(stub(&name, Pt::new(100.0, y), Pt::new(105.0, y)));
    }
    let hdr = Footprint {
        name: "HDR".into(),
        pads: (0..n)
            .map(|k| pad(k as i32 + 1, Pt::new(0.0, 2.54 * k as f64), 1.0))
            .collect(),
        ..Footprint::default()
    };
    let mut footprints = HashMap::from([("HDR".to_string(), hdr)]);
    if wall {
        let part = part("W", 1, "WALL", Pt::new(0.0, 500.0));
        placements.push(placement(&part, "WALL", Pt::new(22.5, 8.0)));
        parts.push(part);
        let (name, footprint) = row("WALL", Pt::new(0.0, 1.0), 8);
        footprints.insert(name, footprint);
    }
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    (drawing, footprints)
}

/// A net of two pads: its name, and each pad's footprint and place.
pub type PadNet<'a> = (&'a str, (&'a str, Pt), (&'a str, Pt));

/// R16's boards: the default 80 × 50 mm two-layer board, a net for each
/// of `nets` (its name, and a footprint and place for each of its two
/// pads: `PAD`, an SMD pad 1.5 mm square, or `THT`, 1.7 mm with a 1 mm
/// hole), wired and labelled on the schematic. Net `k` is R`2k + 1` to
/// R`2k + 2`.
pub fn pad_nets(nets: &[PadNet]) -> (Drawing, HashMap<String, Footprint>) {
    let mut parts = Vec::new();
    let mut placements = Vec::new();
    for (k, &(name, (fa, a), (fb, b))) in nets.iter().enumerate() {
        let y = 20.0 * k as f64;
        let from = part("R", 2 * k as i32 + 1, fa, Pt::new(0.0, y));
        let to = part("R", 2 * k as i32 + 2, fb, Pt::new(50.0, y));
        placements.push(placement(&from, fa, a));
        placements.push(placement(&to, fb, b));
        parts.push(from);
        parts.push(to);
        let wire = Primitive::new(PrimitiveKind::Wire, vec![Pt::new(0.0, y), Pt::new(50.0, y)]);
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(0.0, y)]);
        label.text = name.into();
        parts.push(Part::new(vec![wire], None));
        parts.push(Part::new(vec![label], None));
    }
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let mut footprints = pour_footprints();
    let pad = Footprint {
        name: "PAD".into(),
        pads: vec![pad(1, Pt::ORIGIN, 1.5)],
        ..Footprint::default()
    };
    footprints.insert("PAD".to_string(), pad);
    (drawing, footprints)
}

/// The pad placed at `at`, as a reference that moves with it.
pub fn pad_at(drawing: &Drawing, at: Pt) -> Option<PadRef> {
    board_of(drawing)
        .placements
        .iter()
        .find(|p| p.offset.distance(at) < 1e-9)
        .map(|p| PadRef {
            placement: p.id,
            pad: 0,
        })
}

/// `points` laid on the top as the router lays copper it's given, with
/// its record ([`lay_points`] from the pad at the first point), and put
/// on the board.
pub fn lay_track(drawing: &mut Drawing, footprints: &HashMap<String, Footprint>, points: Vec<Pt>) {
    let router = Router::new(drawing, footprints).unwrap();
    let (from, to) = (points[0], points[points.len() - 1]);
    let start = router.start_at(from, CopperLayer::Top);
    let ends = Ends {
        from,
        from_pad: pad_at(drawing, from),
        to,
        to_pad: pad_at(drawing, to),
    };
    let laying = lay_points(
        &router,
        start,
        (CopperLayer::Top, Style::Diagonal, 0.25),
        ends,
        points,
    );
    put(drawing, &laying);
}

/// The board in `drawing`, to change.
pub fn board_mut(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

/// Net B's new track on [`beside`]: from R3 (10, 15) 45° down to (19.8,
/// 24.8), level to (40, 24.8), 45° up to (49.8, 15) and on to R4 (50,
/// 15); its level run 0.2 mm from A's track, where they need 0.45.
pub fn new_track() -> Track {
    new_track_at(24.8)
}

/// [`new_track`] with its level run at `y`.
pub fn new_track_at(y: f64) -> Track {
    let d = y - 15.0;
    let points = vec![
        Pt::new(10.0, 15.0),
        Pt::new(10.0 + d, y),
        Pt::new(49.8 - d, y),
        Pt::new(49.8, 15.0),
        Pt::new(50.0, 15.0),
    ];
    Track::new(CopperLayer::Top, 0.25, points)
}

/// Net A, R1 (10, 25) to R2 (50, 25); net B's R3 (10, 15) and R4 (50,
/// 15), unrouted.
pub fn beside_pads() -> (Drawing, HashMap<String, Footprint>) {
    pad_nets(&[
        (
            "A",
            ("PAD", Pt::new(10.0, 25.0)),
            ("PAD", Pt::new(50.0, 25.0)),
        ),
        (
            "B",
            ("PAD", Pt::new(10.0, 15.0)),
            ("PAD", Pt::new(50.0, 15.0)),
        ),
    ])
}

/// [`beside_pads`] with A laid as one straight top track.
pub fn beside() -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, footprints) = beside_pads();
    lay_track(
        &mut drawing,
        &footprints,
        vec![Pt::new(10.0, 25.0), Pt::new(50.0, 25.0)],
    );
    (drawing, footprints)
}

/// Net A between through-hole pads R1 (10, 25) and R2 (50, 25): on the top
/// to a via at (30, 25), on the bottom from it, one record with two legs.
/// B's R3 (20, 20) and R4 (40, 20), unrouted.
pub fn beside_a_via() -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, footprints) = pad_nets(&[
        ("A", (THT, Pt::new(10.0, 25.0)), (THT, Pt::new(50.0, 25.0))),
        (
            "B",
            ("PAD", Pt::new(20.0, 20.0)),
            ("PAD", Pt::new(40.0, 20.0)),
        ),
    ]);
    let (from, via, to) = (
        Pt::new(10.0, 25.0),
        Pt::new(30.0, 25.0),
        Pt::new(50.0, 25.0),
    );
    let top = Track::new(CopperLayer::Top, 0.25, vec![from, via]);
    let bottom = Track::new(CopperLayer::Bottom, 0.25, vec![via, to]);
    let via = Via {
        id: Uuid::new_v4(),
        at: via,
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    };
    let route = LaidRoute {
        id: Uuid::new_v4(),
        style: Style::Diagonal,
        width: 0.25,
        from,
        from_pad: pad_at(&drawing, from),
        to,
        to_pad: pad_at(&drawing, to),
        legs: vec![
            LaidLeg {
                layer: CopperLayer::Top,
                wraps: Vec::new(),
            },
            LaidLeg {
                layer: CopperLayer::Bottom,
                wraps: Vec::new(),
            },
        ],
        tracks: vec![top.id, bottom.id],
        vias: vec![via.id],
        fingerprint: fingerprint([&top, &bottom], [&via]),
        extra: Default::default(),
    };
    let board = board_mut(&mut drawing);
    board.tracks = vec![top, bottom];
    board.vias = vec![via];
    board.routes = vec![route];
    (drawing, footprints)
}

/// B's new track on [`beside_a_via`]: (20, 20) 45° down to (24.5, 24.5),
/// level to (35.5, 24.5), 45° up to (40, 20): 0.5 mm from A's top track
/// (clear) but 0.5 mm from the via's centre.
pub fn over_the_via() -> Track {
    let points = vec![
        Pt::new(20.0, 20.0),
        Pt::new(24.5, 24.5),
        Pt::new(35.5, 24.5),
        Pt::new(40.0, 20.0),
    ];
    Track::new(CopperLayer::Top, 0.25, points)
}

/// `n` nets' tracks laid as the router lays them, fanning from pads 2.54
/// mm apart at x = 5 and x = 75 to run level 0.5 mm apart from y = 25
/// down, the first 0.2 mm from [`new_track`]'s level run, so each pushes
/// the next; and net B's R3 and R4 as on [`beside`].
pub fn stacked(n: usize) -> (Drawing, HashMap<String, Footprint>) {
    let names: Vec<String> = (0..n).map(|k| format!("S{k}")).collect();
    let mut nets: Vec<PadNet> = vec![(
        "B",
        ("PAD", Pt::new(10.0, 15.0)),
        ("PAD", Pt::new(50.0, 15.0)),
    )];
    let pad_y = |k: usize| 25.0 + 2.54 * k as f64;
    for (k, name) in names.iter().enumerate() {
        nets.push((
            name,
            ("PAD", Pt::new(5.0, pad_y(k))),
            ("PAD", Pt::new(75.0, pad_y(k))),
        ));
    }
    let (mut drawing, footprints) = pad_nets(&nets);
    for k in 0..n {
        let (y, run) = (pad_y(k), 25.0 + 0.5 * k as f64);
        let fan = 2.04 * k as f64;
        let points = if k == 0 {
            vec![Pt::new(5.0, y), Pt::new(75.0, y)]
        } else {
            vec![
                Pt::new(5.0, y),
                Pt::new(5.0 + fan, run),
                Pt::new(75.0 - fan, run),
                Pt::new(75.0, y),
            ]
        };
        lay_track(&mut drawing, &footprints, points);
    }
    (drawing, footprints)
}

/// R16b's board: the 80 × 50 board with one layer and a wall of pads on no
/// net down x = 40 the board's full height (`row`, 0.9 mm across, 1 mm
/// apart) but for one gap `gap` mm wide between pad edges about y = 25.
/// Net A laid straight through the middle of the gap from R1 (30, 25) to
/// R2 (50, 25); net B's R3 (30, 30) and R4 (50, 30), unrouted, whose only
/// way is the gap.
pub fn squeezed(gap: f64) -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, mut footprints) = pad_nets(&[
        (
            "A",
            ("PAD", Pt::new(30.0, 25.0)),
            ("PAD", Pt::new(50.0, 25.0)),
        ),
        (
            "B",
            ("PAD", Pt::new(30.0, 30.0)),
            ("PAD", Pt::new(50.0, 30.0)),
        ),
    ]);
    let off = gap / 2.0 + 0.45;
    for (k, (name, step, y)) in [
        ("UP", Pt::new(0.0, -1.0), 25.0 - off),
        ("DOWN", Pt::new(0.0, 1.0), 25.0 + off),
    ]
    .into_iter()
    .enumerate()
    {
        let (name, footprint) = row(name, step, 27);
        let wall = part(
            "W",
            k as i32 + 1,
            &name,
            Pt::new(0.0, 300.0 + 20.0 * k as f64),
        );
        board_mut(&mut drawing)
            .placements
            .push(placement(&wall, &name, Pt::new(40.0, y)));
        drawing.pages[0].parts.push(wall);
        footprints.insert(name, footprint);
    }
    board_mut(&mut drawing).layer_count = 1;
    lay_track(
        &mut drawing,
        &footprints,
        vec![Pt::new(30.0, 25.0), Pt::new(50.0, 25.0)],
    );
    (drawing, footprints)
}

/// [`squeezed`] with a gap of 1.3 mm: with A in the middle each side has
/// 0.53 mm and B needs 0.65; pushed to the top of the gap, A leaves B the
/// room.
pub fn squeeze() -> (Drawing, HashMap<String, Footprint>) {
    squeezed(1.3)
}

/// [`squeezed`] with a gap of 0.8 mm: room for one track only, so pushing
/// can't help.
pub fn shut() -> (Drawing, HashMap<String, Footprint>) {
    squeezed(0.8)
}

/// `drawing` with no narrow ends at tight pads, for its signal nets.
pub fn full_width(mut drawing: Drawing) -> Drawing {
    use ecad_core::net_props::{BaseClass, ClassPick};
    drawing.set_class_narrow_ends(ClassPick::Base(BaseClass::Signal), Some(false));
    drawing
}
