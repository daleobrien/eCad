//! Which cells of a grid are near a piece of copper, a row at a time. Copper
//! that's convex is near one run of cells in each row, whose ends are worked
//! out, so its distance from a cell is only asked for close to them: most of
//! the box round a long slanting track isn't near it.

use crate::geometry::Pt;

/// How far either side of where a run ends the cells are asked, millimetres:
/// far more than the rounding in where that is.
const UNSURE: f64 = 1e-7;

/// The points within `reach` of a convex shape's sides, or in it.
pub(crate) struct Near<'a> {
    /// The ends of each side; the same twice for a round shape's middle.
    pub sides: &'a [(Pt, Pt)],
    pub reach: f64,
}

/// In a row: from and to where it may be near, and between where it's sure
/// to be.
pub(crate) type Run = ((f64, f64), Option<(f64, f64)>);

impl Near<'_> {
    /// The run of the row at `y`; `None` when nothing in it is near.
    pub fn run(&self, y: f64) -> Option<Run> {
        let may = self.crossed(y, self.reach + UNSURE)?;
        Some((may, self.crossed(y, self.reach - UNSURE)))
    }

    /// Where the row at `y` goes in and out of what's within `reach`.
    fn crossed(&self, y: f64, reach: f64) -> Option<(f64, f64)> {
        if reach <= 0.0 {
            return None;
        }
        let mut run: Option<(f64, f64)> = None;
        let mut take = |from: f64, to: f64| {
            let (least, most) = run.unwrap_or((from, to));
            run = Some((least.min(from), most.max(to)));
        };
        for &(a, b) in self.sides {
            // Round each end, and along the two lines beside it.
            for c in [a, b] {
                let up = y - c.y;
                if up.abs() <= reach {
                    let half = (reach * reach - up * up).sqrt();
                    take(c.x - half, c.x + half);
                }
            }
            let along = b - a;
            let long = along.dot(along).sqrt();
            if long <= 0.0 || along.y == 0.0 {
                continue;
            }
            let out = Pt::new(along.y, -along.x) * (reach / long);
            for line in [a + out, a - out] {
                let t = (y - line.y) / along.y;
                if (0.0..=1.0).contains(&t) {
                    let x = line.x + along.x * t;
                    take(x, x);
                }
            }
        }
        run
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{polygon_contains, Geometry};
    use crate::random::Random;

    #[test]
    fn a_row_is_near_just_where_its_points_are() {
        let mut random = Random(11);
        let mut place = |by: f64| Pt::new(random.unit() * by, random.unit() * by);
        let (mut near, mut unsure) = (0, 0);
        for n in 0..600 {
            let (a, b) = (place(6.0) + Pt::new(3.0, 3.0), place(4.0));
            // A turned rectangle, a piece of track (level and upright ones
            // too) or a point.
            let corners = {
                let (u, v) = (b * 0.5, Pt::new(-b.y, b.x) * 0.3);
                [a, a + u, a + u + v, a + v]
            };
            let sides: Vec<(Pt, Pt)> = match n % 5 {
                0 => vec![(a, a)],
                1 => vec![(a, a + b)],
                2 => vec![(a, a + Pt::new(b.x, 0.0))],
                3 => vec![(a, a + Pt::new(0.0, b.y))],
                _ => (0..4).map(|i| (corners[i], corners[(i + 1) % 4])).collect(),
            };
            let reach = 0.05 + place(1.5).x;
            let shape = Near {
                sides: &sides,
                reach,
            };
            for j in 0..60 {
                let y = f64::from(j) * 0.2 + 0.013;
                let run = shape.run(y);
                for i in 0..75 {
                    let p = Pt::new(f64::from(i) * 0.2, y);
                    let inside = sides.len() == 4 && polygon_contains(&corners, p);
                    let to = |(a, b): &(Pt, Pt)| Geometry::distance_to_segment(p, *a, *b);
                    let far = sides.iter().map(to).fold(f64::MAX, f64::min);
                    let is = inside || far < reach;
                    let within = |(from, to): (f64, f64)| from <= p.x && p.x <= to;
                    match run {
                        Some((_, Some(sure))) if within(sure) => assert!(is, "{n}: {p:?}"),
                        Some((may, _)) if within(may) => unsure += 1,
                        _ => assert!(!is, "{n}: {p:?}"),
                    }
                    near += usize::from(is);
                }
            }
        }
        assert!(near > 10_000 && unsure < 20, "{near} near, {unsure} unsure");
    }
}
