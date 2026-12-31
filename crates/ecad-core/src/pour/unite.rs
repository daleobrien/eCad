//! Pieces of a pour that meet made one. Few of them do, and where they do
//! only some of their contours cross, so only those are added up: a pour of
//! thousands of corners costs what a few of them do.

use i_overlay::core::overlay_rule::OverlayRule;

use super::cutout::{bounds, in_shapes, Cutter, Grid};
use super::outlines::Contour;
use super::rounding::wider;
use crate::geometry::{segment_distance, Pt};

/// Nearer than this they meet, millimetres: a few steps of the grid.
const MEET: f64 = 1e-6;

/// How far outside what's added up the box stands that's put for the outline
/// round it, millimetres.
pub(super) const ROUND: f64 = 1e-3;

/// A contour, and which piece it's of.
struct Part<'a> {
    contour: &'a Contour,
    piece: usize,
    outline: bool,
    bounds: [f64; 4],
    /// The box round each [`RUN`] sides of it, in order.
    runs: Vec<[f64; 4]>,
}

/// How many sides of a contour have a box round them.
const RUN: usize = 16;

impl Part<'_> {
    /// Its sides that may meet the box `of`.
    fn sides(&self, of: [f64; 4]) -> Vec<(Pt, Pt)> {
        let c = self.contour;
        let at = |i: usize| Pt::new(c[i % c.len()][0], c[i % c.len()][1]);
        let meets = |b: &[f64; 4]| b[0] <= of[2] && b[2] >= of[0] && b[1] <= of[3] && b[3] >= of[1];
        let runs = self.runs.iter().enumerate().filter(|(_, b)| meets(b));
        runs.flat_map(|(r, _)| r * RUN..((r + 1) * RUN).min(c.len()))
            .map(|i| (at(i), at(i + 1)))
            .filter(|(p, q)| meets(&[p.x.min(q.x), p.y.min(q.y), p.x.max(q.x), p.y.max(q.y)]))
            .collect()
    }
}

/// The box round each [`RUN`] sides of `contour`.
fn runs(contour: &Contour) -> Vec<[f64; 4]> {
    let n = contour.len();
    (0..n)
        .step_by(RUN)
        .map(|from| {
            let ends = (from..=(from + RUN).min(n)).map(|i| contour[i % n]);
            bounds(&ends.collect())
        })
        .collect()
}

/// `pieces` (outlines anticlockwise, each followed by its holes, clockwise),
/// with those that overlap as one. None is wholly inside another's copper.
pub(super) fn united(grid: Grid, pieces: Vec<Vec<Contour>>) -> Vec<Vec<Contour>> {
    if pieces.len() < 2 {
        return pieces;
    }
    let parts: Vec<Part> = pieces
        .iter()
        .enumerate()
        .flat_map(|(piece, contours)| {
            contours.iter().enumerate().map(move |(i, contour)| Part {
                contour,
                piece,
                outline: i == 0,
                bounds: bounds(contour),
                runs: runs(contour),
            })
        })
        .collect();
    let mut up: Vec<usize> = (0..parts.len()).collect();
    fn first(up: &[usize], mut i: usize) -> usize {
        while up[i] != i {
            i = up[i];
        }
        i
    }
    let mut across: Vec<usize> = (0..parts.len()).collect();
    across.sort_by(|a, b| parts[*a].bounds[0].total_cmp(&parts[*b].bounds[0]));
    let mut crossed = false;
    for (n, &i) in across.iter().enumerate() {
        let near = across[n + 1..]
            .iter()
            .take_while(|&&j| parts[j].bounds[0] <= parts[i].bounds[2] + MEET);
        for &j in near {
            let (a, b) = (first(&up, i), first(&up, j));
            if parts[i].piece != parts[j].piece && a != b && cross(&parts[i], &parts[j]) {
                up[a.max(b)] = a.min(b);
                crossed = true;
            }
        }
    }
    if !crossed {
        return pieces;
    }
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); parts.len()];
    for i in 0..parts.len() {
        groups[first(&up, i)].push(i);
    }
    let cutter = Cutter::new(grid, &[]);
    let mut out: Vec<Contour> = Vec::new();
    for group in groups {
        match group[..] {
            [] => {}
            [one] => out.push(parts[one].contour.clone()),
            _ => out.extend(added_up(
                &cutter,
                group.iter().map(|&i| &parts[i]).collect(),
            )),
        }
    }
    in_shapes(out)
}

/// The contours of `parts`, which cross one another, added up.
fn added_up(cutter: &Cutter, parts: Vec<&Part>) -> Vec<Contour> {
    // A hole whose outline isn't here is in the piece round all the rest: a
    // box stands for that.
    let outlined = |piece: usize| parts.iter().any(|p| p.outline && p.piece == piece);
    let boxed = parts.iter().any(|p| !p.outline && !outlined(p.piece));
    let around = parts.iter().map(|p| p.bounds).reduce(|a, b| {
        let (least, most) = (f64::min, f64::max);
        [
            least(a[0], b[0]),
            least(a[1], b[1]),
            most(a[2], b[2]),
            most(a[3], b[3]),
        ]
    });
    let [x0, y0, x1, y1] = wider(around.unwrap_or_default(), ROUND);
    let round = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let subject = boxed.then_some(&round).into_iter();
    let subject = subject.chain(parts.iter().map(|p| p.contour));
    let mut out = cutter.overlay(subject, std::iter::empty(), OverlayRule::Union);
    if boxed {
        out.drain(..1.min(out.len()));
    }
    out
}

/// Whether two contours cross or touch.
fn cross(a: &Part, b: &Part) -> bool {
    let both = [
        a.bounds[0].max(b.bounds[0]) - MEET,
        a.bounds[1].max(b.bounds[1]) - MEET,
        a.bounds[2].min(b.bounds[2]) + MEET,
        a.bounds[3].min(b.bounds[3]) + MEET,
    ];
    if both[0] > both[2] || both[1] > both[3] {
        return false;
    }
    let (ours, theirs) = (a.sides(both), b.sides(both));
    ours.iter().any(|&(p, q)| {
        theirs.iter().any(|&(r, s)| {
            p.x.min(q.x) <= r.x.max(s.x) + MEET
                && r.x.min(s.x) <= p.x.max(q.x) + MEET
                && p.y.min(q.y) <= r.y.max(s.y) + MEET
                && r.y.min(s.y) <= p.y.max(q.y) + MEET
                && segment_distance(p, q, r, s) < MEET
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::cutout::steady_grid;
    use super::super::outlines::{overlay, shape_area};
    use super::*;
    use crate::random::Random;

    fn square(x: f64, y: f64, side: f64) -> Contour {
        vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]]
    }

    #[test]
    fn it_adds_up_as_all_at_once_does() {
        // A square with holes, and small squares in the holes or across them.
        let mut random = Random(7);
        for _ in 0..40 {
            let mut main = vec![square(0.0, 0.0, 30.0)];
            let mut pieces = Vec::new();
            for (i, j) in (0..9).map(|k| (k % 3, k / 3)) {
                let (x, y) = (2.0 + 9.0 * f64::from(i), 2.0 + 9.0 * f64::from(j));
                let mut hole = square(x, y, 6.0);
                hole.reverse();
                main.push(hole);
                let mut off = || random.unit() * 4.0 - 0.7;
                let (dx, dy) = (off(), off());
                let mut within = square(x + dx + 0.5, y + dy + 0.5, 1.0);
                within.reverse();
                pieces.push(vec![square(x + dx, y + dy, 2.0), within]);
            }
            pieces.insert(4, main);
            let grid = steady_grid(pieces.iter().flatten().map(bounds).map(|b| wider(b, 1.0)));
            let none: Vec<Contour> = Vec::new();
            let whole = overlay(&pieces, &none, OverlayRule::Union);
            let out = united(grid, pieces);
            let sizes = |shapes: &[Vec<Contour>]| {
                let mut sizes: Vec<i64> = shapes
                    .iter()
                    .map(|s| (shape_area(s) * 1e4).round() as i64)
                    .collect();
                sizes.sort_unstable();
                sizes
            };
            assert_eq!(sizes(&out), sizes(&whole));
        }
    }
}
