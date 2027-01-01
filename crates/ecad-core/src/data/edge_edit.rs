//! Changing the board's edges, its outline and its cut-outs alike: which one
//! ([`EdgeId`]), its corners moved, and the one check every change goes
//! through ([`Board::set_edge`]), so no loop crosses itself.

use std::fmt;

use uuid::Uuid;

use crate::board::Board;
use crate::board_edge::{flat, Corner, Cutout};
use crate::board_shape::ring_sides;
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
}

impl fmt::Display for EdgeRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => write!(f, "That part of the edge isn't there any more"),
            Self::TooFew => write!(f, "An edge needs at least three corners"),
            Self::Flat => write!(f, "The edge would go round nothing"),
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
}
