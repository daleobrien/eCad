//! The ways a track can go from one point to another in 45° pieces: a
//! straight run then a diagonal, or the diagonal first.

use crate::geometry::Pt;

/// The paths from `from` to `to` (each without `from`): one when they're
/// level, upright or on a diagonal, else straight-then-diagonal and
/// diagonal-then-straight.
pub(crate) fn bends(from: Pt, to: Pt) -> Vec<Vec<Pt>> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let (ax, ay) = (dx.abs(), dy.abs());
    if from.distance(to) < 1e-9 {
        return Vec::new();
    }
    if ax < 1e-3 || ay < 1e-3 || (ax - ay).abs() < 1e-3 {
        return vec![vec![to]];
    }
    let d = ax.min(ay);
    let straight_first = if ax > ay {
        Pt::new(from.x + dx.signum() * (ax - d), from.y)
    } else {
        Pt::new(from.x, from.y + dy.signum() * (ay - d))
    };
    let diagonal_first = Pt::new(from.x + dx.signum() * d, from.y + dy.signum() * d);
    vec![vec![straight_first, to], vec![diagonal_first, to]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_and_diagonal_runs_are_one_piece() {
        let o = Pt::ORIGIN;
        assert_eq!(bends(o, Pt::new(5.0, 0.0)), vec![vec![Pt::new(5.0, 0.0)]]);
        assert_eq!(bends(o, Pt::new(3.0, 3.0)), vec![vec![Pt::new(3.0, 3.0)]]);
        assert!(bends(o, o).is_empty());
    }

    #[test]
    fn otherwise_two_ways_round() {
        let to = Pt::new(10.0, 4.0);
        let ways = bends(Pt::ORIGIN, to);
        assert_eq!(ways[0], vec![Pt::new(6.0, 0.0), to]);
        assert_eq!(ways[1], vec![Pt::new(4.0, 4.0), to]);
    }
}
