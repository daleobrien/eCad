//! A path of straight pieces and true arcs: what a track with rounded
//! corners is ([`crate::corners`]), and what the Gerbers draw silkscreen
//! circles, arcs and round-cornered pads from. Code that works on straight
//! pieces takes it as [`ArcPath::flat`].

use std::f64::consts::PI;

use crate::geometry::{Geometry, Pt};
use crate::primitive::Arc;

/// Most a flattened arc strays from the true one, millimetres.
pub const FLATNESS: f64 = 0.001;

/// Where a path goes next.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Piece {
    Line(Pt),
    /// Round `center` to `end`, at most half a turn.
    Arc {
        end: Pt,
        center: Pt,
        anticlockwise: bool,
    },
}

impl Piece {
    pub fn end(&self) -> Pt {
        match *self {
            Piece::Line(end) | Piece::Arc { end, .. } => end,
        }
    }
}

/// A start and the pieces drawn on from it.
#[derive(Clone, Debug, PartialEq)]
pub struct ArcPath {
    pub start: Pt,
    pub pieces: Vec<Piece>,
}

impl ArcPath {
    /// The straight lines through `points`; `None` for fewer than two.
    pub fn lines(points: &[Pt]) -> Option<Self> {
        let (start, rest) = points.split_first()?;
        (!rest.is_empty()).then(|| Self {
            start: *start,
            pieces: rest.iter().map(|p| Piece::Line(*p)).collect(),
        })
    }

    /// `arc` on its own. One of more than half a turn is cut in two, so no
    /// piece ends where it starts, which some Gerber readers take as
    /// nothing and others as a whole circle.
    pub fn arc(arc: &Arc) -> Self {
        let cuts = if arc.sweep > PI + 1e-9 { 2 } else { 1 };
        let at = |k: usize| {
            // A circle ends exactly where it starts.
            if k == cuts && arc.is_full_circle() {
                return arc.center + Pt::polar(arc.radius, arc.start);
            }
            let turned = arc.sweep * k as f64 / cuts as f64;
            arc.center + Pt::polar(arc.radius, arc.start + turned)
        };
        Self {
            start: at(0),
            pieces: (1..=cuts)
                .map(|k| Piece::Arc {
                    end: at(k),
                    center: arc.center,
                    anticlockwise: true,
                })
                .collect(),
        }
    }

    /// The path moved by `place`, which may move, turn and mirror but not
    /// stretch. Mirroring turns its arcs the other way.
    pub fn placed(&self, place: impl Fn(Pt) -> Pt) -> Self {
        let origin = place(Pt::ORIGIN);
        let x = place(Pt::new(1.0, 0.0)) - origin;
        let y = place(Pt::new(0.0, 1.0)) - origin;
        let mirrored = x.x * y.y - x.y * y.x < 0.0;
        Self {
            start: place(self.start),
            pieces: self
                .pieces
                .iter()
                .map(|piece| match *piece {
                    Piece::Line(end) => Piece::Line(place(end)),
                    Piece::Arc {
                        end,
                        center,
                        anticlockwise,
                    } => Piece::Arc {
                        end: place(end),
                        center: place(center),
                        anticlockwise: anticlockwise != mirrored,
                    },
                })
                .collect(),
        }
    }

    /// Its points, each arc cut into lines within [`FLATNESS`] of it.
    pub fn flat(&self) -> Vec<Pt> {
        let mut out = vec![self.start];
        let mut at = self.start;
        for piece in &self.pieces {
            if let Piece::Arc {
                end,
                center,
                anticlockwise,
            } = *piece
            {
                let radius = at.distance(center);
                let from = (at - center).angle();
                let to = (end - center).angle();
                let sweep = if anticlockwise {
                    Geometry::normalize(to - from)
                } else {
                    -Geometry::normalize(from - to)
                };
                let step = if radius > FLATNESS {
                    2.0 * (1.0 - FLATNESS / radius).acos()
                } else {
                    PI / 2.0
                };
                let steps = (sweep.abs() / step).ceil().max(1.0) as usize;
                out.extend(
                    (1..steps).map(|k| {
                        center + Pt::polar(radius, from + sweep * k as f64 / steps as f64)
                    }),
                );
            }
            at = piece.end();
            out.push(at);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_arc_keeps_its_ends_and_stays_on_the_curve() {
        for anticlockwise in [true, false] {
            let end = Pt::new(0.0, if anticlockwise { 1.0 } else { -1.0 });
            let path = ArcPath {
                start: Pt::new(1.0, 0.0),
                pieces: vec![Piece::Arc {
                    end,
                    center: Pt::ORIGIN,
                    anticlockwise,
                }],
            };
            let flat = path.flat();
            assert_eq!((flat[0], *flat.last().unwrap()), (path.start, end));
            assert!(flat.len() > 8);
            for pair in flat.windows(2) {
                assert!((pair[1].length() - 1.0).abs() < 1e-9);
                let middle = (pair[0] + pair[1]) * 0.5;
                assert!(1.0 - middle.length() <= FLATNESS + 1e-9);
                // A quarter turn, not the three quarters the other way.
                assert!(middle.x > -1e-9);
            }
        }
    }

    #[test]
    fn a_circle_closes_exactly() {
        let circle = ArcPath::arc(&Arc {
            center: Pt::new(3.3, 4.7),
            radius: 1.7,
            start: 0.7,
            sweep: std::f64::consts::TAU,
        });
        assert_eq!(circle.pieces.len(), 2);
        assert_eq!(circle.pieces[1].end(), circle.start);
    }
}
