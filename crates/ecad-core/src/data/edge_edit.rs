//! Changing the board's edges, its outline and its cut-outs alike: which one
//! ([`EdgeId`]), its corners moved, added and taken away, its numbers typed
//! ([`EdgeField`]), and the one check every change goes through
//! ([`Board::set_edge`]), so no loop crosses itself. Its curves are in
//! `edge_curve`.

use std::fmt;

use uuid::Uuid;

use crate::board::Board;
use crate::board_edge::{flat, flat_side, Corner, Cutout};
use crate::board_shape::{ring_sides, BoardShape};
use crate::copper_edit::{mm, parse_mm};
use crate::edge_curve;
use crate::geometry::{segment_distance, Pt, Rect};

/// Nearer than this, millimetres, two sides touch.
const TOUCH: f64 = 1e-6;
/// The least an edge can go round, square millimetres.
const LEAST_AREA: f64 = 0.01;

/// One of the board's edges.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum EdgeId {
    /// The board's own outline.
    Outline,
    /// A hole cut in it.
    Cutout(Uuid),
}

/// A part of an edge: corner `n`, or the side on from it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum EdgePart {
    Corner(usize),
    Side(usize),
}

/// Why an edge can't be changed so.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum EdgeRefused {
    /// There's no such edge, corner or side.
    Missing,
    /// Too few corners to go round anything.
    TooFew,
    /// It goes round next to nothing.
    Flat,
    /// It would cross or touch itself, here.
    Crosses(Pt),
    /// The sides are too short: the largest radius there's room for.
    NoRoom(f64),
    /// No arc between these corners is as small: the smallest radius.
    TooTight(f64),
    /// Only a corner between two straight sides can be rounded.
    NotBetweenLines,
}

impl fmt::Display for EdgeRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => write!(f, "That part of the edge isn't there any more"),
            Self::TooFew => write!(f, "An edge needs at least three corners"),
            Self::Flat => write!(f, "The edge would go round nothing"),
            Self::NoRoom(most) => {
                let most = (most * 100.0).floor() / 100.0;
                write!(f, "There's only room for a radius of {most:.2} mm")
            }
            Self::TooTight(least) => {
                let least = (least * 100.0).ceil() / 100.0;
                write!(
                    f,
                    "An arc between these corners has a radius of {least:.2} mm or more"
                )
            }
            Self::NotBetweenLines => {
                write!(f, "Only a corner between two straight sides can be rounded")
            }
            Self::Crosses(at) => {
                write!(
                    f,
                    "The edge would cross itself near {:.2}, {:.2}",
                    at.x, at.y
                )
            }
        }
    }
}

impl std::error::Error for EdgeRefused {}

impl Board {
    /// The corners of `edge`, with its curves.
    pub fn edge(&self, edge: EdgeId) -> Option<Vec<Corner>> {
        match edge {
            EdgeId::Outline => Some(self.corners()),
            EdgeId::Cutout(id) => self.cutout(id).map(Cutout::corners),
        }
    }

    /// The straight sides' corners of `edge`.
    pub fn edge_ring(&self, edge: EdgeId) -> Option<&[Pt]> {
        match edge {
            EdgeId::Outline => Some(&self.outline),
            EdgeId::Cutout(id) => self.cutout(id).map(|c| c.outline.as_slice()),
        }
    }

    pub fn cutout(&self, id: Uuid) -> Option<&Cutout> {
        self.cutouts.iter().find(|c| c.id == id)
    }

    /// Change `edge`'s corners, unless they'd make it cross itself. Whether
    /// that's a change. One that crosses itself already may be changed
    /// however it must be to put it right.
    pub fn set_edge(&mut self, edge: EdgeId, corners: Vec<Corner>) -> Result<bool, EdgeRefused> {
        let before = self.edge(edge).ok_or(EdgeRefused::Missing)?;
        if before == corners {
            return Ok(false);
        }
        match check(&corners) {
            Err(EdgeRefused::Crosses(_)) if check(&before).is_err() => {}
            checked => checked?,
        }
        match edge {
            EdgeId::Outline => self.set_corners(corners),
            EdgeId::Cutout(id) => {
                let cutout = self.cutouts.iter_mut().find(|c| c.id == id);
                cutout.ok_or(EdgeRefused::Missing)?.set_corners(corners);
            }
        }
        Ok(true)
    }
}

/// Whether `corners` can be an edge: round something, and not crossing or
/// touching itself.
pub fn check(corners: &[Corner]) -> Result<(), EdgeRefused> {
    let ring = flat(corners);
    if ring.len() < 3 {
        return Err(EdgeRefused::TooFew);
    }
    let sides: Vec<(Pt, Pt, Rect)> = ring_sides(&ring)
        .map(|(a, b)| (a, b, Rect::from_corners(a, b).inset(TOUCH)))
        .collect();
    let n = sides.len();
    for (i, (a, b, room)) in sides.iter().enumerate() {
        if a.distance(*b) < TOUCH {
            return Err(EdgeRefused::Crosses(*a));
        }
        for (j, (c, d, other)) in sides.iter().enumerate().skip(i + 1) {
            if !room.intersects(other) {
                continue;
            }
            // Sides next to each other share a corner: they touch elsewhere
            // only by one doubling back along the other.
            let doubles = |corner: Pt, from: Pt, to: Pt| {
                let (u, v) = (from - corner, to - corner);
                let across = (u.x * v.y - u.y * v.x).abs();
                u.dot(v) > 0.0 && across <= TOUCH * u.length().max(v.length())
            };
            let touch = if j == i + 1 {
                doubles(*b, *a, *d)
            } else if i == 0 && j == n - 1 {
                doubles(*a, *b, *c)
            } else {
                segment_distance(*a, *b, *c, *d) < TOUCH
            };
            if touch {
                return Err(EdgeRefused::Crosses((*c + *d) * 0.5));
            }
        }
    }
    let twice: f64 = ring_sides(&ring).map(|(a, b)| a.x * b.y - b.x * a.y).sum();
    if twice.abs() / 2.0 < LEAST_AREA {
        return Err(EdgeRefused::Flat);
    }
    Ok(())
}

/// The circle round `centre`, as two halves.
pub fn circle(centre: Pt, radius: f64) -> Vec<Corner> {
    [-radius, radius]
        .map(|x| Corner {
            at: centre + Pt::new(x, 0.0),
            bend: 1.0,
        })
        .to_vec()
}

/// The slot a cutter `width` across makes from `a` to `b`, its ends round:
/// half its width past each.
pub fn slot(a: Pt, b: Pt, width: f64) -> Vec<Corner> {
    let Some(along) = (b - a).unit() else {
        return circle(a, width / 2.0);
    };
    let side = Pt::new(along.y, -along.x) * (width / 2.0);
    let corner = |at, bend| Corner { at, bend };
    vec![
        corner(a + side, 0.0),
        corner(b + side, 1.0),
        corner(b - side, 0.0),
        corner(a - side, 1.0),
    ]
}

/// What a change of edge left off `board`, whose area it `was`: "Now off the
/// board: 1 part, 3 tracks." What was off it already isn't counted.
pub fn off_board(was: &BoardShape, board: &Board) -> Option<String> {
    let now = board.area();
    // With no outline before, nothing was on it or off it.
    let at = |p: Pt| (was.contains(p) || !was.is_area()) && !now.contains(p);
    let on = |points: &[Pt]| was.leaves(points).is_none() || !was.is_area();
    let way = |points: &[Pt]| on(points) && now.leaves(points).is_some();
    let parts = board.placements.iter().filter(|p| at(p.offset)).count();
    let tracks = board.tracks.iter().filter(|t| way(&t.points)).count();
    let vias = board.vias.iter().filter(|v| at(v.at)).count();
    let named: Vec<String> = [(parts, "part"), (tracks, "track"), (vias, "via")]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, one)| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {one}s"),
        })
        .collect();
    (!named.is_empty()).then(|| format!("Now off the board: {}.", named.join(", ")))
}

/// `corners` with corner `index` at `to`, its sides as bent as they were.
pub fn with_corner_at(
    corners: &[Corner],
    index: usize,
    to: Pt,
) -> Result<Vec<Corner>, EdgeRefused> {
    let mut out = corners.to_vec();
    out.get_mut(index).ok_or(EdgeRefused::Missing)?.at = to;
    Ok(out)
}

/// `corners` with one more at `at`, in side `side` (the one on from corner
/// `side`). The two sides it makes each bend half as much as that did.
pub fn with_corner_added(
    corners: &[Corner],
    side: usize,
    at: Pt,
) -> Result<Vec<Corner>, EdgeRefused> {
    let mut out = corners.to_vec();
    let from = out.get_mut(side).ok_or(EdgeRefused::Missing)?;
    from.bend = (from.bend.atan() / 2.0).tan();
    let bend = from.bend;
    out.insert(side + 1, Corner { at, bend });
    Ok(out)
}

/// `corners` without corner `index`: a straight side joins those next to it.
pub fn without_corner(corners: &[Corner], index: usize) -> Result<Vec<Corner>, EdgeRefused> {
    let n = corners.len();
    if index >= n {
        return Err(EdgeRefused::Missing);
    }
    let mut out = corners.to_vec();
    out[(index + n - 1) % n].bend = 0.0;
    out.remove(index);
    Ok(out)
}

/// The middle of side `side`, along its curve.
pub fn middle(corners: &[Corner], side: usize) -> Option<Pt> {
    let from = *corners.get(side)?;
    let to = corners[(side + 1) % corners.len()].at;
    Some(match edge_curve::bow(corners, side) {
        Some(arc) => arc.at(0.5),
        None => (from.at + to) * 0.5,
    })
}

/// Side `side` in straight lines, both its ends too.
pub fn side_line(corners: &[Corner], side: usize) -> Vec<Pt> {
    let Some(&from) = corners.get(side) else {
        return Vec::new();
    };
    let to = corners[(side + 1) % corners.len()].at;
    let mut line = flat_side(from, to);
    line.push(to);
    line
}

/// The side `at` is nearest.
pub fn side_at(corners: &[Corner], at: Pt) -> Option<usize> {
    let gap = |side: usize| {
        let line = side_line(corners, side);
        let gaps = line
            .windows(2)
            .map(|w| segment_distance(at, at, w[0], w[1]));
        gaps.fold(f64::INFINITY, f64::min)
    };
    let gaps = (0..corners.len()).map(|side| (side, gap(side)));
    gaps.min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(side, _)| side)
}

/// Where the handles in the middles of its sides go, each with its side: those
/// with `room` between their ends, or that bend out as far.
pub fn middles(corners: &[Corner], room: f64) -> impl Iterator<Item = (usize, Pt)> + '_ {
    let next = |side: usize| corners[(side + 1) % corners.len()].at;
    (0..corners.len())
        .filter_map(|side| Some((side, middle(corners, side)?)))
        .filter(move |&(side, at)| {
            let from = corners[side].at;
            from.distance(next(side)).max(from.distance(at)) >= room
        })
}

/// A number of an edge's that can be typed, in board millimetres.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EdgeField {
    /// One coordinate of corner `n`.
    CornerX(usize),
    CornerY(usize),
    /// The radius corner `n` is rounded by: 0, as it's a corner.
    Round(usize),
    /// The radius every corner is rounded by.
    RoundAll,
    /// The radius of side `n`, the one on from corner `n`, an arc.
    Radius(usize),
    /// How wide the circle is.
    Diameter,
}

impl EdgeField {
    pub fn label(self) -> String {
        match self {
            Self::CornerX(n) => format!("Corner {} X", n + 1),
            Self::CornerY(n) => format!("Corner {} Y", n + 1),
            Self::Round(n) => format!("Round corner {}", n + 1),
            Self::RoundAll => "Round every corner".to_string(),
            Self::Radius(n) => format!("Radius of side {}", n + 1),
            Self::Diameter => "Diameter".to_string(),
        }
    }

    /// Its value for the edge through `corners`, as shown: `None` when it has
    /// no such number, and empty when its corners are rounded unalike.
    pub fn value(self, corners: &[Corner]) -> Option<String> {
        match self {
            Self::CornerX(n) => Some(mm(corners.get(n)?.at.x)),
            Self::CornerY(n) => Some(mm(corners.get(n)?.at.y)),
            Self::Round(n) => {
                let sharp = n < corners.len() && edge_curve::can_round(corners, n);
                sharp.then(|| mm(0.0))
            }
            Self::RoundAll => {
                let radius = edge_curve::common_radius(corners).ok()?;
                Some(radius.map(mm).unwrap_or_default())
            }
            Self::Radius(n) => edge_curve::radius(corners, n).map(mm),
            Self::Diameter => edge_curve::as_circle(corners).map(|(_, r)| mm(r * 2.0)),
        }
    }

    /// Set it for `edge` from `text` (a number, with or without "mm").
    /// Whether anything changed.
    pub fn apply(self, board: &mut Board, edge: EdgeId, text: &str) -> Result<bool, EdgeRefused> {
        let Some(v) = parse_mm(text) else {
            return Ok(false);
        };
        let corners = board.edge(edge).ok_or(EdgeRefused::Missing)?;
        // Typed as it's shown, to three places, it's the same.
        if self.value(&corners) == Some(mm(v)) {
            return Ok(false);
        }
        let at = |n: usize| corners.get(n).map(|c| c.at).ok_or(EdgeRefused::Missing);
        let after = match self {
            Self::CornerX(n) => with_corner_at(&corners, n, Pt::new(v, at(n)?.y))?,
            Self::CornerY(n) => with_corner_at(&corners, n, Pt::new(at(n)?.x, v))?,
            // No arc turns inside out.
            _ if v < 0.0 => return Ok(false),
            Self::Round(n) => edge_curve::with_corner_rounded(&corners, n, v)?,
            Self::RoundAll => edge_curve::with_all_rounded(&corners, v)?,
            Self::Radius(n) => edge_curve::with_radius(&corners, n, v)?,
            Self::Diameter => {
                let (centre, _) = edge_curve::as_circle(&corners).ok_or(EdgeRefused::Missing)?;
                circle(centre, v / 2.0)
            }
        };
        board.set_edge(edge, after)
    }
}

/// `corners` moved by `by`.
pub fn moved(corners: &[Corner], by: Pt) -> Vec<Corner> {
    let shift = |c: &Corner| Corner {
        at: c.at + by,
        ..*c
    };
    corners.iter().map(shift).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(points: &[(f64, f64)]) -> Vec<Corner> {
        let corner = |&(x, y): &(f64, f64)| Corner::sharp(Pt::new(x, y));
        points.iter().map(corner).collect()
    }

    #[test]
    fn a_loop_that_crosses_or_touches_itself_is_refused() {
        let square = [(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)];
        assert_eq!(check(&ring(&square)), Ok(()));
        assert_eq!(check(&circle(Pt::ORIGIN, 2.0)), Ok(()));
        let crosses =
            |points: &[(f64, f64)]| matches!(check(&ring(points)), Err(EdgeRefused::Crosses(_)));
        // A bow tie, two corners in one place, a spike, and a corner on
        // another side.
        assert!(crosses(&[(0.0, 0.0), (9.0, 9.0), (9.0, 0.0), (0.0, 9.0)]));
        assert!(crosses(&[(0.0, 0.0), (9.0, 0.0), (9.0, 0.0), (0.0, 9.0)]));
        assert!(crosses(&[(0.0, 0.0), (9.0, 0.0), (5.0, 0.0), (5.0, 5.0)]));
        assert!(crosses(&[
            (0.0, 0.0),
            (9.0, 0.0),
            (9.0, 9.0),
            (5.0, 0.0),
            (0.0, 9.0)
        ]));
        assert_eq!(
            check(&ring(&[(0.0, 0.0), (9.0, 0.0)])),
            Err(EdgeRefused::TooFew)
        );
    }

    #[test]
    fn corners_are_added_and_taken_away() {
        let square = ring(&[(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)]);
        // In the last side, which goes back to the first corner.
        let at = Pt::new(-2.0, 4.0);
        let five = with_corner_added(&square, 3, at).unwrap();
        assert_eq!((five.len(), five[4].at), (5, at));
        assert_eq!(without_corner(&five, 4).unwrap(), square);
        assert!(without_corner(&square, 4).is_err());
        // Down to three, and no further.
        let three = without_corner(&square, 0).unwrap();
        assert_eq!(check(&three), Ok(()));
        let two = without_corner(&three, 0).unwrap();
        assert_eq!(check(&two), Err(EdgeRefused::TooFew));
        // Two are enough with a curve: half a circle.
        let mut half = two;
        half[0].bend = 1.0;
        assert_eq!(check(&half), Ok(()));
        // A corner in the middle of an arc leaves it as it was.
        let round = circle(Pt::ORIGIN, 3.0);
        let more = with_corner_added(&round, 1, middle(&round, 1).unwrap()).unwrap();
        let strays = flat(&more).iter().all(|p| (p.length() - 3.0).abs() < 1e-9);
        assert!(more.len() == 3 && strays);
    }

    #[test]
    fn a_corners_place_is_typed() {
        let mut board = Board::default();
        let x = EdgeField::CornerX(1);
        let was = x.value(&board.corners()).unwrap();
        assert_eq!(x.apply(&mut board, EdgeId::Outline, &was), Ok(false));
        assert_eq!(x.apply(&mut board, EdgeId::Outline, "far"), Ok(false));
        assert_eq!(x.apply(&mut board, EdgeId::Outline, "41.25 mm"), Ok(true));
        assert_eq!(x.value(&board.corners()).unwrap(), "41.25");
        let none = EdgeField::CornerY(9);
        let refused = Err(EdgeRefused::Missing);
        assert_eq!(none.apply(&mut board, EdgeId::Outline, "1"), refused);
    }

    #[test]
    fn a_change_is_made_whole_or_not_at_all() {
        let mut board = Board::default();
        let before = board.corners();
        let side = (before[1].at + before[2].at) * 0.5;
        let past = side + (side - before[0].at) * 0.1;
        let across = with_corner_at(&before, 0, past).unwrap();
        assert!(board.set_edge(EdgeId::Outline, across).is_err());
        assert_eq!(board.corners(), before);
        let out = with_corner_at(&before, 0, before[0].at - Pt::new(2.0, 2.0)).unwrap();
        assert_eq!(board.set_edge(EdgeId::Outline, out.clone()), Ok(true));
        assert_eq!(board.set_edge(EdgeId::Outline, out), Ok(false));
        let gone = EdgeId::Cutout(Uuid::new_v4());
        assert_eq!(board.set_edge(gone, before), Err(EdgeRefused::Missing));
    }

    #[test]
    fn a_slot_is_as_wide_as_its_cutter_and_round_at_its_ends() {
        let slot = slot(Pt::new(2.0, 5.0), Pt::new(8.0, 5.0), 2.0);
        assert_eq!(check(&slot), Ok(()));
        let box_round = edge_curve::bounds(&slot);
        assert!((box_round.w - 8.0).abs() < 0.02 && (box_round.h - 2.0).abs() < 0.02);
        let area = edge_curve::area(&slot).abs();
        assert!((area - 12.0 - std::f64::consts::PI).abs() < 0.05, "{area}");
        // From a point to itself, it's the hole the cutter drills.
        let drilled = super::slot(Pt::ORIGIN, Pt::ORIGIN, 2.0);
        assert_eq!(drilled, circle(Pt::ORIGIN, 1.0));
    }

    #[test]
    fn only_what_a_change_leaves_off_the_board_is_said() {
        let rect = |w: f64| ring(&[(0.0, 0.0), (w, 0.0), (w, 9.0), (0.0, 9.0)]);
        let track = |a: f64, b: f64| {
            let way = vec![Pt::new(a, 2.0), Pt::new(b, 2.0)];
            crate::board::Track::new(crate::CopperLayer::Top, 0.2, way)
        };
        let mut board = Board::default();
        board.set_corners(rect(20.0));
        // On it, cut off by the change, and off it all along.
        board.tracks = vec![track(1.0, 5.0), track(5.0, 15.0), track(30.0, 35.0)];
        let was = board.area();
        assert_eq!(off_board(&was, &board), None);
        board.set_corners(rect(10.0));
        let said = off_board(&was, &board);
        assert_eq!(said.as_deref(), Some("Now off the board: 1 track."));
        let none = Board::default().area();
        let said = off_board(&none, &board);
        assert_eq!(said.as_deref(), Some("Now off the board: 2 tracks."));
    }
}
