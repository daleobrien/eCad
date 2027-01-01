//! Pieces of a drawn edge, lines and arcs in any order and either way round,
//! joined end to end into loops. What a board brought in from KiCad or a DXF
//! has for an outline.

use crate::board_edge::{flat, Corner};
use crate::edge_curve::area;
use crate::geometry::{polygon_contains, Pt};

/// How near two ends are that were drawn as one point, millimetres: these
/// join first, so lines shorter than [`JOIN`] aren't taken for each other.
const SAME: f64 = 1e-4;
/// How near two ends must be to join, millimetres.
pub(crate) const JOIN: f64 = 0.01;
/// How near, once nothing else joins: a gap this small in a board's edge
/// is a slip in drawing it, not an opening, millimetres.
pub(crate) const SLIP: f64 = 0.1;

/// A piece of an edge.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    /// From its first corner to its last, whose bend means nothing.
    Open(Vec<Corner>),
    Closed(Vec<Corner>),
}

/// The loops pieces make, and what was left.
#[derive(Debug, Default)]
pub(crate) struct Joined {
    pub loops: Vec<Vec<Corner>>,
    /// How many of them had a gap to close.
    pub slips: usize,
    /// How many runs close nothing.
    pub loose: usize,
}

/// Join `pieces` into loops: first the ends that meet, then those nearly.
pub(crate) fn join_all(pieces: Vec<Piece>) -> Joined {
    join_in_turn(pieces, &[JOIN])
}

/// [`join_all`], for a drawing that may have lines shorter than [`JOIN`]:
/// the ends that are the same go first.
pub(crate) fn join_fine(pieces: Vec<Piece>) -> Joined {
    join_in_turn(pieces, &[SAME, JOIN])
}

/// Join `pieces` at each of `reaches` in turn, and what's left at [`SLIP`].
fn join_in_turn(pieces: Vec<Piece>, reaches: &[f64]) -> Joined {
    let (mut open, mut loops) = (Vec::new(), Vec::new());
    for piece in pieces {
        match piece {
            Piece::Open(run) if run.len() >= 2 => open.push(run),
            Piece::Open(_) => {}
            Piece::Closed(ring) => loops.push(ring),
        }
    }
    for reach in reaches {
        open = join(open, *reach, &mut loops);
    }
    let exact = loops.len();
    let loose = join(open, SLIP, &mut loops).len();
    Joined {
        slips: loops.len() - exact,
        loops,
        loose,
    }
}

/// A board's outline and the holes in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    /// Anticlockwise.
    pub outline: Vec<Corner>,
    pub cutouts: Vec<Vec<Corner>>,
}

impl Edge {
    /// The largest of `loops` with those inside it as cut-outs, and how many
    /// were outside it and left out. `None` if there are no loops.
    pub(crate) fn of(mut loops: Vec<Vec<Corner>>) -> Option<(Self, usize)> {
        let sizes: Vec<f64> = loops.iter().map(|ring| area(ring).abs()).collect();
        let largest = (0..loops.len()).max_by(|&a, &b| sizes[a].total_cmp(&sizes[b]))?;
        let mut outline = loops.swap_remove(largest);
        if area(&outline) < 0.0 {
            outline = ring_reversed(&outline);
        }
        let ring = flat(&outline);
        let all = loops.len();
        loops.retain(|hole| flat(hole).iter().all(|p| polygon_contains(&ring, *p)));
        let outside = all - loops.len();
        Some((
            Self {
                outline,
                cutouts: loops,
            },
            outside,
        ))
    }
}

/// The run `run` from its end to its start.
pub(crate) fn reversed(run: &[Corner]) -> Vec<Corner> {
    let n = run.len();
    (0..n)
        .rev()
        // The side on from it is the one that came to it, the other way.
        .map(|i| Corner {
            at: run[i].at,
            bend: if i > 0 { -run[i - 1].bend } else { 0.0 },
        })
        .collect()
}

/// The loop `ring` the other way round.
pub(crate) fn ring_reversed(ring: &[Corner]) -> Vec<Corner> {
    let mut out = reversed(ring);
    if let (Some(last), Some(closing)) = (out.last_mut(), ring.last()) {
        last.bend = -closing.bend;
    }
    out
}

/// Join open runs end to end where they're nearer than `reach`, the
/// nearest first, putting each loop they close into `closed`. Returns the
/// runs left that close nothing, joined as far as they go.
fn join(mut open: Vec<Vec<Corner>>, reach: f64, closed: &mut Vec<Vec<Corner>>) -> Vec<Vec<Corner>> {
    let first = |run: &[Corner]| run[0].at;
    let last = |run: &[Corner]| run[run.len() - 1].at;
    let mut loose = Vec::new();
    while let Some(mut chain) = open.pop() {
        let mut turned = false;
        loop {
            let end: Pt = last(&chain);
            if chain.len() > 2 && first(&chain).distance(end) < reach {
                chain.pop();
                closed.push(chain);
                break;
            }
            let gap = |run: &[Corner]| first(run).distance(end).min(last(run).distance(end));
            let next = (0..open.len())
                .filter(|&i| gap(&open[i]) < reach)
                .min_by(|&a, &b| gap(&open[a]).total_cmp(&gap(&open[b])));
            match next {
                Some(i) => {
                    let mut run = open.swap_remove(i);
                    if last(&run).distance(end) < first(&run).distance(end) {
                        run = reversed(&run);
                    }
                    let tail = chain.len() - 1;
                    chain[tail].bend = 0.0;
                    if first(&run).distance(end) < JOIN {
                        chain[tail].bend = run[0].bend;
                        run.remove(0);
                    }
                    chain.extend(run);
                }
                None if !turned => {
                    chain = reversed(&chain);
                    turned = true;
                }
                None => {
                    loose.push(chain);
                    break;
                }
            }
        }
    }
    loose
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edge_curve::as_circle;

    fn run(points: &[(f64, f64, f64)]) -> Vec<Corner> {
        let corner = |&(x, y, bend): &(f64, f64, f64)| Corner {
            at: Pt::new(x, y),
            bend,
        };
        points.iter().map(corner).collect()
    }

    #[test]
    fn runs_in_any_order_and_direction_join_into_a_loop() {
        let line =
            |a: (f64, f64), b: (f64, f64)| Piece::Open(run(&[(a.0, a.1, 0.0), (b.0, b.1, 0.0)]));
        let joined = join_all(vec![
            line((0.0, 0.0), (10.0, 0.0)),
            line((10.0, 5.0), (0.0, 5.0)),
            line((0.0, 0.0), (0.0, 5.0)),
            line((10.0, 0.0), (10.0, 5.0)),
            line((20.0, 0.0), (30.0, 0.0)),
        ]);
        assert_eq!((joined.loops.len(), joined.loose, joined.slips), (1, 1, 0));
        assert_eq!(joined.loops[0].len(), 4);
        assert!((area(&joined.loops[0]).abs() - 50.0).abs() < 1e-9);
    }

    #[test]
    fn arcs_keep_their_bend_whichever_way_they_are_joined() {
        // A slot, 10 long between its ends' centres and 4 wide, with every
        // mix of pieces drawn backwards.
        let pieces = [
            run(&[(0.0, 0.0, 0.0), (10.0, 0.0, 0.0)]),
            run(&[(10.0, 0.0, 1.0), (10.0, 4.0, 0.0)]),
            run(&[(10.0, 4.0, 0.0), (0.0, 4.0, 0.0)]),
            run(&[(0.0, 4.0, 1.0), (0.0, 0.0, 0.0)]),
        ];
        let whole = 40.0 + std::f64::consts::PI * 4.0;
        for mix in 0..16 {
            let drawn = pieces.iter().enumerate().map(|(i, piece)| {
                Piece::Open(match mix >> i & 1 {
                    1 => reversed(piece),
                    _ => piece.clone(),
                })
            });
            let joined = join_all(drawn.collect());
            assert_eq!(joined.loops.len(), 1);
            let ring = &joined.loops[0];
            assert_eq!(ring.len(), 4);
            assert!((area(ring).abs() - whole).abs() < 0.1, "{ring:?}");
            let back = ring_reversed(ring);
            assert!((area(ring) + area(&back)).abs() < 1e-9);
        }
    }

    #[test]
    fn two_halves_are_a_circle() {
        let joined = join_all(vec![
            Piece::Open(run(&[(-3.0, 0.0, 1.0), (3.0, 0.0, 0.0)])),
            Piece::Open(run(&[(-3.0, 0.0, -1.0), (3.0, 0.0, 0.0)])),
        ]);
        let (centre, radius) = as_circle(&joined.loops[0]).unwrap();
        assert!(centre.length() < 1e-9 && (radius - 3.0).abs() < 1e-9);
    }
}
