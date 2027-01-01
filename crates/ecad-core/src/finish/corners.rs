//! Rounded corners: each bend in a track drawn as an arc. A finish, worked
//! out from the copper when the board's `round_corners` is on, or for the
//! nets drawn with arcs ([`crate::band::Style::Arcs`]), like the teardrops: exported to Gerber, drawn on the board, and what pours, Design
//! Check and the nets' lengths go by. The tracks keep their sharp corners,
//! which is what's saved, dragged and routed round.
//!
//! An arc's radius is [`RADIUS`] times the track's width, or up to
//! [`SWEEP`] times for a net drawn with arcs, less where the pieces either side are short. It cuts inside the bend, so one that would
//! come too near another net's copper or the board's edge is made tighter,
//! and a corner is left sharp where even [`TIGHTEST`] doesn't fit, or where
//! its own net's copper joins it. Two tracks that meet end to end share
//! the arc, half each.
//!
//! With `round_corners` on, the bends at pads' and vias' edges are first
//! moved out, so tracks meet them square ([`crate::square_entry`]). Tracks
//! with arcs on a board without it go straight for the middle, as any-angle
//! ones do.

use std::collections::HashMap;

use uuid::Uuid;

use crate::arc_path::{ArcPath, Piece};
use crate::board::Board;
use crate::board_copper::{layer_bit, BoardCopper};
use crate::board_shape::BoardShape;
use crate::clearance::{Router, Start};
use crate::copper_index::{CopperIndex, Item};
use crate::geometry::{segment_distance, Pt, Rect};
use crate::rules::NetLimits;
use crate::teardrop::landing;

/// An arc's radius along the middle of the track, in track widths.
pub(crate) const RADIUS: f64 = 3.0;
/// The same for a net drawn with arcs: as wide as there's room for, up to
/// this.
pub(crate) const SWEEP: f64 = 20.0;
/// The tightest arc worth having, in track widths: the inside of the bend
/// is then still a point.
pub(crate) const TIGHTEST: f64 = 0.5;
/// What a wide arc that doesn't fit is made next, of its radius.
const FIT: f64 = 0.8;
/// Turns gentler or sharper than these are left alone, radians.
pub(crate) const TURNS: (f64, f64) = (0.02, 2.4);

/// A board's copper as it's made, its tracks' corners rounded.
pub struct Finished {
    /// The copper, rounded tracks as short straight pieces.
    pub copper: BoardCopper,
    /// The tracks that changed as they are, by index into the copper's tracks.
    pub paths: HashMap<usize, ArcPath>,
}

impl Finished {
    /// The changed tracks' points as short straight pieces, by track.
    pub fn points(&self) -> HashMap<Uuid, Vec<Pt>> {
        self.paths
            .keys()
            .map(|&t| &self.copper.tracks[t])
            .map(|track| (track.id, track.points.clone()))
            .collect()
    }
}

/// `copper`, `board`'s, with its corners rounded; `None` when the board has
/// them sharp and no net is drawn with arcs.
pub fn for_board(board: &Board, copper: &BoardCopper, limits: &NetLimits) -> Option<Finished> {
    let (outline, teardrops) = (&board.area(), board.teardrops);
    if board.round_corners {
        Some(round(copper, limits, outline, teardrops))
    } else {
        limits
            .any_arcs()
            .then(|| rounded(copper, &[], limits, outline, teardrops, false))
    }
}

/// `copper`'s tracks square to their pads and their corners rounded, inside
/// `outline`, with room left at pads and vias for `teardrops`.
fn round(
    copper: &BoardCopper,
    limits: &NetLimits,
    outline: &BoardShape,
    teardrops: bool,
) -> Finished {
    let (copper, squared) = crate::square_entry::squared(copper, limits, outline);
    rounded(&copper, &squared, limits, outline, teardrops, true)
}

/// `copper` with its corners rounded: `all` of them, or those of nets drawn
/// with arcs. Its tracks `squared` were changed already.
fn rounded(
    copper: &BoardCopper,
    squared: &[usize],
    limits: &NetLimits,
    outline: &BoardShape,
    teardrops: bool,
    all: bool,
) -> Finished {
    let mut corners = corners(copper, limits, teardrops, all);
    // A wide arc is first made to fit what's there, in small steps: each
    // time round below is slow, and halves it. It's widened from the corner,
    // so it can't pass the far side of what its track goes round.
    if corners.iter().any(|c| c.sweeps) {
        let router = Router::from_parts(copper.clone(), limits.clone(), Vec::new());
        for corner in corners.iter_mut().filter(|c| c.sweeps) {
            let mut radii = Vec::new();
            while corner.radius > 0.0 {
                radii.push(corner.radius);
                corner.tighten(FIT);
            }
            for radius in radii.into_iter().rev() {
                let was = std::mem::replace(&mut corner.radius, radius);
                if !corner.clear(&router, copper, outline) {
                    corner.radius = was;
                    break;
                }
            }
        }
    }
    // Two arcs can come nearer each other than either does to the other's
    // corner, or keep clear only while both are round: so all are tried at
    // once, and those in the way made tighter until none is.
    loop {
        let mut finished = with_corners(copper, &corners);
        // Those changed with no bend left to round.
        for &t in squared {
            if let Some(path) = ArcPath::lines(&copper.tracks[t].points) {
                finished.paths.entry(t).or_insert(path);
            }
        }
        let router = Router::from_parts(finished.copper.clone(), limits.clone(), Vec::new());
        let mut settled = true;
        for corner in corners.iter_mut().filter(|c| c.radius > 0.0) {
            if !corner.clear(&router, copper, outline) {
                corner.tighten(0.5);
                settled = false;
            }
        }
        if settled {
            return finished;
        }
    }
}

/// Whether `points` stay `least` from the board's edge.
pub(crate) fn clear_of_edge(outline: &BoardShape, points: &[Pt], least: f64) -> bool {
    outline.sides().all(|(p, q)| {
        points
            .windows(2)
            .all(|w| segment_distance(w[0], w[1], p, q) >= least - 1e-6)
    })
}

/// One of the two pieces that meet at a corner.
#[derive(Copy, Clone)]
struct Arm {
    /// The track it's of, and the corner's place in the track's points.
    track: usize,
    vertex: usize,
    /// The way it leaves the corner.
    away: Pt,
    /// How much of it the arc may take.
    room: f64,
}

/// A bend: inside one track, or where two meet end to end.
struct Corner {
    at: Pt,
    arms: [Arm; 2],
    /// Half its track's width.
    half: f64,
    /// How far it turns, 0 for straight on.
    turn: f64,
    start: Start,
    /// Its arc's radius; 0 when it stays sharp.
    radius: f64,
    /// Its net is drawn with arcs, so it may be wide.
    sweeps: bool,
}

impl Corner {
    /// How far along each arm its arc starts.
    fn reach(&self) -> f64 {
        self.radius * (self.turn / 2.0).tan()
    }

    /// Where its arc leaves arm `i`.
    fn on_arm(&self, i: usize) -> Pt {
        self.at + self.arms[i].away * self.reach()
    }

    fn center(&self) -> Pt {
        self.at + self.inside() * (self.radius / (self.turn / 2.0).cos())
    }

    /// The way into the bend.
    fn inside(&self) -> Pt {
        (self.arms[0].away + self.arms[1].away)
            .unit()
            .unwrap_or(Pt::ORIGIN)
    }

    /// The middle of its arc, where two tracks sharing it meet.
    fn middle(&self) -> Pt {
        self.center() - self.inside() * self.radius
    }

    /// Whether it turns anticlockwise, coming in along arm `from`.
    fn anticlockwise(&self, from: usize) -> bool {
        let (a, b) = (self.arms[from].away, self.arms[1 - from].away);
        a.x * b.y - a.y * b.x < 0.0
    }

    /// Its arc, from the first arm to the second.
    fn arc(&self) -> ArcPath {
        ArcPath {
            start: self.on_arm(0),
            pieces: vec![Piece::Arc {
                end: self.on_arm(1),
                center: self.center(),
                anticlockwise: self.anticlockwise(0),
            }],
        }
    }

    /// Whether its arc is clear of what `router` knows and of the board's
    /// edge, `outline`.
    fn clear(&self, router: &Router, copper: &BoardCopper, outline: &BoardShape) -> bool {
        let points = self.arc().flat();
        let last = points[points.len() - 1];
        let layer = copper.tracks[self.arms[0].track].layer;
        router
            .in_the_way(self.start, layer, self.half, points[0], &points[1..], last)
            .is_none()
            && clear_of_edge(outline, &points, self.half + router.limits().fab.edge)
    }

    /// `by` times the radius, or sharp when that's too tight.
    fn tighten(&mut self, by: f64) {
        self.radius *= by;
        if self.radius < 2.0 * self.half * TIGHTEST - 1e-9 {
            self.radius = 0.0;
        }
    }
}

/// A place, to a millionth of a millimetre.
fn spot(p: Pt) -> (i64, i64) {
    ((p.x * 1e6).round() as i64, (p.y * 1e6).round() as i64)
}

/// The corners that can be rounded, each as wide as its arms and its own
/// net's copper let it.
/// `all` of them, or those of nets drawn with arcs.
fn corners(copper: &BoardCopper, limits: &NetLimits, teardrops: bool, all: bool) -> Vec<Corner> {
    let router = Router::from_parts(copper.clone(), limits.clone(), Vec::new());
    let index = CopperIndex::new(copper, 0.0);
    let nets = copper.net_of_group();
    let start_of = |t: usize| {
        let group = copper.group[copper.track_base() + t];
        Start {
            group: Some(group),
            net: nets.get(&group).copied(),
        }
    };
    // Where two tracks meet end to end and could share an arc.
    let mut ends: HashMap<_, Vec<(usize, usize)>> = HashMap::new();
    for (t, track) in copper.tracks.iter().enumerate() {
        if track.points.len() < 2 {
            continue;
        }
        for v in [0, track.points.len() - 1] {
            ends.entry((layer_bit(track.layer), spot(track.points[v])))
                .or_default()
                .push((t, v));
        }
    }
    let mut joints: Vec<[(usize, usize); 2]> = ends
        .into_values()
        .filter_map(|met| match met[..] {
            [a, b]
                if a.0 != b.0
                    && (copper.tracks[a.0].width - copper.tracks[b.0].width).abs() < 1e-9 =>
            {
                Some([a, b])
            }
            _ => None,
        })
        .collect();
    joints.sort_unstable();
    let joined: std::collections::HashSet<(usize, usize)> =
        joints.iter().flatten().copied().collect();

    // The arm of track `t` from its point `v` to the one at `to`.
    let arm = |t: usize, v: usize, to: usize| -> Option<Arm> {
        let track = &copper.tracks[t];
        let (at, next) = (track.points[v], track.points[to]);
        let length = at.distance(next);
        let bends_there = (to > 0 && to + 1 < track.points.len()) || joined.contains(&(t, to));
        let room = if bends_there {
            length / 2.0
        } else {
            // Straight where it lands, and past that for a teardrop.
            let kept =
                landing(&router, track.layer, next, start_of(t).net).map_or(0.0, |(_, radius)| {
                    if teardrops {
                        return radius * 2.0;
                    }
                    crate::square_entry::under(copper, t, next, at).unwrap_or(radius)
                });
            length - kept
        };
        Some(Arm {
            track: t,
            vertex: v,
            away: (next - at).unit()?,
            room,
        })
    };
    let inside = copper.tracks.iter().enumerate().flat_map(|(t, track)| {
        (1..track.points.len().saturating_sub(1)).map(move |v| ((t, v, v - 1), (t, v, v + 1)))
    });
    let shared = joints.iter().map(|&[a, b]| {
        let next = |(t, v): (usize, usize)| (t, v, if v == 0 { 1 } else { v - 1 });
        (next(a), next(b))
    });

    let mut out = Vec::new();
    for (a, b) in inside.chain(shared) {
        let start = start_of(a.0);
        let sweeps = limits.arcs(start.net);
        if !(all || sweeps) {
            continue;
        }
        let (Some(a), Some(b)) = (arm(a.0, a.1, a.2), arm(b.0, b.1, b.2)) else {
            continue;
        };
        let track = &copper.tracks[a.track];
        let turn = (-a.away.dot(b.away)).clamp(-1.0, 1.0).acos();
        if !(TURNS.0..=TURNS.1).contains(&turn) {
            continue;
        }
        let half = track.width / 2.0;
        let room = a.room.min(b.room).max(0.0);
        let mut corner = Corner {
            at: track.points[a.vertex],
            arms: [a, b],
            half,
            turn,
            start,
            sweeps,
            radius: (track.width * if sweeps { SWEEP } else { RADIUS })
                .min(room / (turn / 2.0).tan()),
        };
        if corner.radius < track.width * TIGHTEST {
            continue;
        }
        let layers = layer_bit(track.layer);
        // Its own net's other copper on the stretch the arc would leave.
        let joined_on = |corner: &Corner| {
            [0, 1].into_iter().any(|i| {
                let (p, q) = (corner.at, corner.on_arm(i));
                index
                    .near(layers, Rect::from_corners(p, q).inset(half))
                    .into_iter()
                    .map(|s| &index.shapes[s])
                    .filter(|shape| corner.start.owns(shape))
                    .filter(|shape| {
                        !matches!(shape.item, Item::Track { track, .. }
                            if track == a.track || track == b.track)
                    })
                    .any(|shape| shape.distance_to_segment(p, q) <= half)
            })
        };
        while corner.radius > 0.0 && joined_on(&corner) {
            corner.tighten(if sweeps { FIT } else { 0.5 });
        }
        if corner.radius > 0.0 {
            out.push(corner);
        }
    }
    out
}

/// `copper` with `corners`' arcs in its tracks.
fn with_corners(copper: &BoardCopper, corners: &[Corner]) -> Finished {
    // Each track's rounded points: the corner, and which of its arms the
    // track comes in along (from its start).
    let mut bends: HashMap<usize, HashMap<usize, (&Corner, usize)>> = HashMap::new();
    for corner in corners.iter().filter(|c| c.radius > 0.0) {
        for (i, arm) in corner.arms.iter().enumerate() {
            bends
                .entry(arm.track)
                .or_default()
                .entry(arm.vertex)
                .or_insert((corner, i));
        }
    }
    let mut finished = Finished {
        copper: copper.clone(),
        paths: HashMap::new(),
    };
    for (t, bends) in bends {
        let track = &mut finished.copper.tracks[t];
        let last = track.points.len() - 1;
        let mut path = ArcPath {
            start: track.points[0],
            pieces: Vec::new(),
        };
        let mut at = path.start;
        for (v, &p) in track.points.iter().enumerate() {
            let line_to = |path: &mut ArcPath, at: Pt, end: Pt| {
                if at.distance(end) > 1e-7 {
                    path.pieces.push(Piece::Line(end));
                }
            };
            match bends.get(&v) {
                None if v == 0 => {}
                None => line_to(&mut path, at, p),
                // Its first point: half an arc, from the middle out.
                Some(&(corner, i)) if v == 0 => {
                    path.start = corner.middle();
                    path.pieces.push(Piece::Arc {
                        end: corner.on_arm(i),
                        center: corner.center(),
                        anticlockwise: !corner.anticlockwise(i),
                    });
                }
                Some(&(corner, i)) => {
                    line_to(&mut path, at, corner.on_arm(i));
                    path.pieces.push(Piece::Arc {
                        end: if v == last {
                            corner.middle()
                        } else {
                            corner.on_arm(1 - i)
                        },
                        center: corner.center(),
                        anticlockwise: corner.anticlockwise(i),
                    });
                }
            }
            at = path.pieces.last().map_or(path.start, Piece::end);
        }
        track.points = path.flat();
        finished.paths.insert(t, path);
    }
    finished
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::FabLimits;
    use crate::test_copper::{copper, pad, track};

    fn limits() -> NetLimits {
        NetLimits::uniform(0.2, FabLimits::default())
    }

    /// A 0.2 mm track of net 0 from A, along and then up to B, with other
    /// nets' `pads`.
    fn ell(pads: &[(f64, f64)]) -> BoardCopper {
        let mut all = vec![pad("A", 0.0, 0.0, 0), pad("B", 10.0, 10.0, 0)];
        for (i, (x, y)) in pads.iter().enumerate() {
            all.push(pad(&format!("X{i}"), *x, *y, 1));
        }
        let points = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
        let mut c = copper(all, vec![(track(&points), Some(0))], Vec::new());
        c.group[1] = 0;
        c
    }

    fn arcs(path: &ArcPath) -> Vec<Piece> {
        let round = |p: &&Piece| matches!(p, Piece::Arc { .. });
        path.pieces.iter().filter(round).copied().collect()
    }

    #[test]
    fn a_bend_is_an_arc_three_widths_round() {
        let done = round(&ell(&[]), &limits(), &BoardShape::default(), false);
        let path = &done.paths[&0];
        let near = |a: Pt, b: Pt| a.distance(b) < 1e-9;
        assert_eq!(path.pieces.len(), 3);
        assert!(near(path.pieces[0].end(), Pt::new(9.4, 0.0)));
        let Piece::Arc {
            end,
            center,
            anticlockwise,
        } = path.pieces[1]
        else {
            panic!("{path:?}")
        };
        assert!(near(end, Pt::new(10.0, 0.6)) && near(center, Pt::new(9.4, 0.6)));
        assert!(anticlockwise);
        // Its ends where they were, and shorter for cutting the corner.
        let points = &done.copper.tracks[0].points;
        assert_eq!((points[0], points[points.len() - 1]), {
            (Pt::ORIGIN, Pt::new(10.0, 10.0))
        });
        let length = crate::geometry::path_length(points);
        let exact = 20.0 - 1.2 + 0.6 * std::f64::consts::FRAC_PI_2;
        assert!((length - exact).abs() < 0.002, "{length} {exact}");
    }

    #[test]
    fn a_net_drawn_with_arcs_has_wide_ones_on_a_board_with_sharp_corners() {
        let board = Board {
            outline: Vec::new(),
            round_corners: false,
            ..Board::default()
        };
        // A second track, of net 1, that stays sharp.
        let mut c = ell(&[]);
        c.pads.push(pad("C", 0.0, 20.0, 1));
        c.tracks
            .push(track(&[(0.0, 20.0), (20.0, 20.0), (20.0, 0.0)]));
        c.group = vec![0, 0, 1, 0, 1];
        assert!(for_board(&board, &c, &limits()).is_none());
        let mut with_arcs = limits();
        with_arcs.set_arcs(0);
        let done = for_board(&board, &c, &with_arcs).unwrap();
        assert_eq!(done.paths.keys().collect::<Vec<_>>(), [&0]);
        let Piece::Arc { end, center, .. } = arcs(&done.paths[&0])[0] else {
            unreachable!()
        };
        assert!((end.distance(center) - 0.2 * SWEEP).abs() < 1e-9);
    }

    #[test]
    fn it_tightens_for_another_nets_copper_and_then_stays_sharp() {
        // The sharp corner clears both pads; the arc comes 0.25 nearer.
        let radius = |x: f64, y: f64| {
            let c = ell(&[(x, y)]);
            let done = round(&c, &limits(), &BoardShape::default(), false);
            let router = Router::from_parts(done.copper.clone(), limits(), Vec::new());
            let start = Start {
                group: Some(0),
                net: Some(0),
            };
            let points = &done.copper.tracks[0].points;
            let end = points[points.len() - 1];
            let hit = router.in_the_way(start, c.tracks[0].layer, 0.1, points[0], points, end);
            assert_eq!(hit, None);
            done.paths.get(&0).map_or(0.0, |path| {
                let Piece::Arc { end, center, .. } = arcs(path)[0] else {
                    unreachable!()
                };
                end.distance(center)
            })
        };
        assert!((radius(5.0, 5.0) - 0.6).abs() < 1e-9);
        let snug = radius(9.19, 0.81);
        assert!(snug > 0.0 && snug < 0.6, "{snug}");
    }

    #[test]
    fn a_corner_its_own_copper_joins_stays_sharp() {
        let mut c = ell(&[]);
        c.tracks.push(track(&[(10.0, 0.0), (14.0, 0.0)]));
        c.group.push(0);
        assert!(round(&c, &limits(), &BoardShape::default(), false)
            .paths
            .is_empty());
        let mut c = ell(&[]);
        let via = crate::board::Via {
            at: Pt::new(10.0, 0.0),
            id: Uuid::nil(),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        };
        c.vias.push(via);
        c.via_nets.push(None);
        c.group.push(0);
        assert!(round(&c, &limits(), &BoardShape::default(), false)
            .paths
            .is_empty());
    }

    #[test]
    fn two_tracks_that_meet_share_the_arc() {
        for flip in [false, true] {
            let mut c = ell(&[]);
            let mut up = [(10.0, 0.0), (10.0, 10.0)];
            if flip {
                up.reverse();
            }
            c.tracks = vec![track(&[(0.0, 0.0), (10.0, 0.0)]), track(&up)];
            c.group.push(0);
            let done = round(&c, &limits(), &BoardShape::default(), false);
            assert_eq!(done.paths.len(), 2);
            let a = done.copper.tracks[0].points.clone();
            let mut b = done.copper.tracks[1].points.clone();
            if flip {
                b.reverse();
            }
            // They still meet, on the arc one track would have.
            assert_eq!(a[a.len() - 1], b[0]);
            let whole = round(&ell(&[]), &limits(), &BoardShape::default(), false);
            let long = |points: &[Pt]| crate::geometry::path_length(points);
            let one = long(&whole.copper.tracks[0].points);
            assert!((long(&a) + long(&b) - one).abs() < 0.002);
        }
    }

    #[test]
    fn short_pieces_and_teardrops_get_their_room() {
        // Bends 0.6 apart: each arc takes half of the piece between.
        let points = [(0.0, 0.0), (5.0, 0.0), (5.0, 0.6), (10.0, 0.6)];
        let c = copper(Vec::new(), vec![(track(&points), None)], Vec::new());
        let done = round(&c, &limits(), &BoardShape::default(), false);
        assert_eq!(arcs(&done.paths[&0]).len(), 2);
        assert!(done.copper.tracks[0].points.contains(&Pt::new(5.0, 0.3)));
        // A corner 1.2 from the middle of a 1 mm pad: straight as far as
        // the teardrop goes.
        let mut c = ell(&[]);
        c.tracks[0].points = vec![Pt::ORIGIN, Pt::new(1.2, 0.0), Pt::new(1.2, 8.0)];
        let first = |teardrops| {
            let done = round(&c, &limits(), &BoardShape::default(), teardrops);
            done.paths[&0].pieces[0].end().x
        };
        assert!((first(true) - 1.0).abs() < 1e-9);
        // Without one it may be rounder, but keeps off the pad's copper.
        assert!((first(false) - 0.9).abs() < 1e-9);
    }

    #[test]
    fn an_arc_keeps_off_the_boards_edge() {
        // A notch in the board reaching in towards the inside of the bend.
        let tip = Pt::new(9.65, 0.35);
        let outline = [
            Pt::new(-5.0, -5.0),
            Pt::new(15.0, -5.0),
            Pt::new(15.0, 15.0),
            Pt::new(5.0, 15.0),
            tip,
            Pt::new(-5.0, 5.0),
        ];
        let open = round(&ell(&[]), &limits(), &BoardShape::default(), false);
        let held = round(&ell(&[]), &limits(), &outline.to_vec().into(), false);
        let gap = |done: &Finished| {
            done.copper.tracks[0]
                .points
                .windows(2)
                .map(|w| segment_distance(w[0], w[1], tip, tip))
                .fold(f64::MAX, f64::min)
        };
        assert!(gap(&held) > gap(&open));
    }
}
