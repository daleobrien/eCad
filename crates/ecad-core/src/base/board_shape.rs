//! The area a board covers, in straight sides: its outline, less the holes cut
//! in it. Routing, pours, finishes and checks go by it, so a hole's edge is the
//! board's edge like any other. What's saved, curves and all, is in
//! [`crate::board_edge`].

use crate::geometry::{polygon_contains, Geometry, Pt};

/// An outline and the holes in it, each a ring of corners in order, the first
/// not repeated.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardShape {
    pub outline: Vec<Pt>,
    pub holes: Vec<Vec<Pt>>,
}

impl From<Vec<Pt>> for BoardShape {
    /// A board with no holes.
    fn from(outline: Vec<Pt>) -> Self {
        Self {
            outline,
            holes: Vec::new(),
        }
    }
}

impl BoardShape {
    /// Whether it has an outline to be inside of.
    pub fn is_area(&self) -> bool {
        self.outline.len() >= 3
    }

    /// Its rings: the outline, then each hole.
    pub fn rings(&self) -> impl Iterator<Item = &[Pt]> + Clone {
        std::iter::once(&self.outline)
            .chain(&self.holes)
            .map(Vec::as_slice)
    }

    /// Every side, of the outline and then of each hole.
    pub fn sides(&self) -> impl Iterator<Item = (Pt, Pt)> + Clone + '_ {
        self.rings().flat_map(ring_sides)
    }

    /// Whether `p` is on the board: in the outline and in no hole.
    pub fn contains(&self, p: Pt) -> bool {
        polygon_contains(&self.outline, p) && !self.holes.iter().any(|h| polygon_contains(h, p))
    }

    /// Whether `p` is in a hole.
    pub fn in_hole(&self, p: Pt) -> bool {
        self.holes.iter().any(|hole| polygon_contains(hole, p))
    }

    /// Where the way through `points` is off the board or crosses an edge.
    pub fn leaves(&self, points: &[Pt]) -> Option<Pt> {
        let off = points.iter().copied().find(|p| !self.contains(*p));
        off.or_else(|| {
            points.windows(2).find_map(|way| {
                let crossed = self.sides().find(|side| cross((way[0], way[1]), *side));
                crossed.map(|(a, b)| (a + b) * 0.5)
            })
        })
    }

    /// How far `p` is from the nearest edge, on the board or off it; infinite
    /// with no edge.
    pub fn distance_to_edge(&self, p: Pt) -> f64 {
        self.sides()
            .map(|(a, b)| Geometry::distance_to_segment(p, a, b))
            .fold(f64::INFINITY, f64::min)
    }
}

/// Whether two segments cross, each with an end either side of the other.
fn cross((a, b): (Pt, Pt), (c, d): (Pt, Pt)) -> bool {
    let side = |p: Pt, q: Pt, r: Pt| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// The sides of the closed ring through `points`.
pub fn ring_sides(points: &[Pt]) -> impl Iterator<Item = (Pt, Pt)> + Clone + '_ {
    let n = points.len();
    (0..n).map(move |i| (points[i], points[(i + 1) % n]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(at: f64, size: f64) -> Vec<Pt> {
        [(0.0, 0.0), (size, 0.0), (size, size), (0.0, size)]
            .map(|(x, y)| Pt::new(at + x, at + y))
            .to_vec()
    }

    #[test]
    fn a_hole_is_off_the_board_and_its_sides_are_edges() {
        let board = BoardShape {
            outline: square(0.0, 10.0),
            holes: vec![square(4.0, 2.0)],
        };
        assert!(board.contains(Pt::new(2.0, 2.0)));
        assert!(!board.contains(Pt::new(5.0, 5.0)));
        assert!(!board.contains(Pt::new(11.0, 5.0)));
        assert_eq!(board.sides().count(), 8);
        assert!((board.distance_to_edge(Pt::new(3.5, 5.0)) - 0.5).abs() < 1e-9);
        assert!(!BoardShape::default().is_area());
        // Both ends on the board, and the hole between them.
        let way = |y: f64| [Pt::new(2.0, y), Pt::new(8.0, y)];
        assert!(board.leaves(&way(5.0)).is_some());
        assert_eq!(board.leaves(&way(2.0)), None);
    }
}
