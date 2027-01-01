//! The board's shape from `Edge.Cuts`: every line, arc, circle, rectangle,
//! polygon and curve on it (on the board or in a footprint), joined end to end
//! into loops. The largest loop is the outline; loops inside it are cut-outs.

use super::{
    arc_line, circle_line, is_footprint, open_polygon, pts_of, Frame, Notes, ARC_TOLERANCE,
};
use crate::board_edge::WITHIN;
use crate::geometry::polygon_contains;
use crate::geometry::Pt;
use crate::kicad::footprint::xy;
use crate::kicad::footprint_graphics::arc_points;
use crate::kicad::SExpr;

/// How near two ends must be to join, millimetres.
const JOIN: f64 = 0.01;
/// How near, once nothing else joins: a gap this small in a board's edge
/// is a slip in drawing it, not an opening, millimetres.
const SLIP: f64 = 0.1;

pub(crate) struct Outline {
    /// Anticlockwise, the first corner not repeated.
    pub outline: Vec<Pt>,
    pub cutouts: Vec<Vec<Pt>>,
}

/// The outline and cut-outs; `None` when `Edge.Cuts` closes no loop.
///
/// A curve's straight sides cut inside it, so a round hole's copper would be
/// let as much too near: the cut-outs are read again, as near as eCad's own.
pub(crate) fn read(root: &SExpr, notes: &mut Notes) -> Option<Outline> {
    let mut loops = loops(root, ARC_TOLERANCE, notes);
    let largest = largest(&loops)?;
    let mut outline = loops.swap_remove(largest);
    if area(&outline) < 0.0 {
        outline.reverse();
    }
    let mut finer = self::loops(root, WITHIN, &mut Notes::default());
    if let Some(largest) = self::largest(&finer) {
        finer.swap_remove(largest);
    }
    let all = finer.len();
    finer.retain(|hole| hole.iter().all(|p| polygon_contains(&outline, *p)));
    let outside = all - finer.len();
    if outside > 0 {
        notes.line(format!(
            "{outside} loops of Edge.Cuts outside the board's outline were left out."
        ));
    }
    Some(Outline {
        outline,
        cutouts: finer,
    })
}

/// Which of `loops` covers the most.
fn largest(loops: &[Vec<Pt>]) -> Option<usize> {
    (0..loops.len()).max_by(|&a, &b| area(&loops[a]).abs().total_cmp(&area(&loops[b]).abs()))
}

/// The loops `Edge.Cuts` closes, its curves in straight sides `within` of them.
fn loops(root: &SExpr, within: f64, notes: &mut Notes) -> Vec<Vec<Pt>> {
    let mut open: Vec<Vec<Pt>> = Vec::new();
    let mut closed: Vec<Vec<Pt>> = Vec::new();
    for item in root.items() {
        if is_footprint(item) {
            let frame = Frame::of(item);
            for child in item.items() {
                shape(child, frame, within, &mut open, &mut closed);
            }
        } else {
            shape(item, Frame::BOARD, within, &mut open, &mut closed);
        }
    }
    let open = join(open, JOIN, &mut closed);
    let exact = closed.len();
    let loose = join(open, SLIP, &mut closed).len();
    if closed.len() > exact {
        notes.line(format!(
            "{} loops of Edge.Cuts had a gap of up to {SLIP} mm; they were closed.",
            closed.len() - exact
        ));
    }
    if loose > 0 {
        notes.line(format!(
            "{loose} pieces of Edge.Cuts don't close a loop; they were left out."
        ));
    }
    closed
}

/// One `Edge.Cuts` drawing, placed by `frame`: as an open run of points, or
/// a closed loop.
fn shape(
    item: &SExpr,
    frame: Frame,
    within: f64,
    open: &mut Vec<Vec<Pt>>,
    closed: &mut Vec<Vec<Pt>>,
) {
    if item.child("layer").and_then(|l| l.atom(1)) != Some("Edge.Cuts") {
        return;
    }
    match shape_points(item, frame, within) {
        Some(Shape::Open(points)) => open.push(points),
        Some(Shape::Closed(points)) => closed.push(points),
        None => {}
    }
}

/// A drawing's points: a line, arc or curve is open, a circle, rectangle
/// or polygon closed.
pub(crate) enum Shape {
    Open(Vec<Pt>),
    Closed(Vec<Pt>),
}

/// A `gr_` or `fp_` drawing (line, arc, circle, rectangle, polygon, curve)
/// as points placed by `frame`, its curves `within` of them; `None` for anything else.
pub(crate) fn shape_points(item: &SExpr, frame: Frame, within: f64) -> Option<Shape> {
    let head = item.head()?;
    let kind = head
        .strip_prefix("gr_")
        .or_else(|| head.strip_prefix("fp_"))?;
    let place =
        |points: Vec<Pt>| -> Vec<Pt> { points.into_iter().map(|p| frame.place(p)).collect() };
    let start = xy(item.child("start"));
    let end = xy(item.child("end"));
    match kind {
        "line" => {
            let (a, b) = (start?, end?);
            Some(Shape::Open(place(vec![a, b])))
        }
        "arc" => Some(Shape::Open(place(arc_line(arc_points(item)?, within)))),
        "circle" => {
            let c = xy(item.child("center"))?;
            Some(Shape::Closed(place(circle_line(
                c,
                c.distance(end?),
                within,
            ))))
        }
        "rect" => {
            let (a, b) = (start?, end?);
            Some(Shape::Closed(place(vec![
                a,
                Pt::new(b.x, a.y),
                b,
                Pt::new(a.x, b.y),
            ])))
        }
        "poly" => {
            let points = open_polygon(pts_of(item.child("pts")?, within));
            (points.len() >= 3).then(|| Shape::Closed(place(points)))
        }
        "curve" => {
            let pts: Vec<Pt> = item
                .child("pts")
                .map(|p| pts_of(p, within))
                .unwrap_or_default();
            let [a, b, c, d] = pts[..] else {
                return None;
            };
            let at = |t: f64| {
                let u = 1.0 - t;
                a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t)
            };
            Some(Shape::Open(place(
                (0..=16).map(|i| at(i as f64 / 16.0)).collect(),
            )))
        }
        _ => None,
    }
}

/// Join open runs end to end where they're nearer than `reach`, the
/// nearest first, putting each loop they close into `closed`. Returns the
/// runs left that close nothing, joined as far as they go.
fn join(mut open: Vec<Vec<Pt>>, reach: f64, closed: &mut Vec<Vec<Pt>>) -> Vec<Vec<Pt>> {
    let mut loose = Vec::new();
    while let Some(mut chain) = open.pop() {
        let mut turned = false;
        loop {
            let (start, end) = (chain[0], chain[chain.len() - 1]);
            if chain.len() > 2 && start.distance(end) < reach {
                chain.pop();
                closed.push(chain);
                break;
            }
            let gap = |run: &[Pt]| {
                let far = run[run.len() - 1].distance(end);
                run[0].distance(end).min(far)
            };
            let next = (0..open.len())
                .filter(|&i| gap(&open[i]) < reach)
                .min_by(|&a, &b| gap(&open[a]).total_cmp(&gap(&open[b])));
            match next {
                Some(i) => {
                    let mut run = open.swap_remove(i);
                    if run[run.len() - 1].distance(end) < run[0].distance(end) {
                        run.reverse();
                    }
                    let same = usize::from(run[0].distance(end) < JOIN);
                    chain.extend(run.into_iter().skip(same));
                }
                None if !turned => {
                    chain.reverse();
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

/// The signed area, anticlockwise positive.
fn area(points: &[Pt]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f64>()
        / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_in_any_order_and_direction_join_into_a_loop() {
        let p = |x, y| Pt::new(x, y);
        let open = vec![
            vec![p(0.0, 0.0), p(10.0, 0.0)],
            vec![p(10.0, 5.0), p(0.0, 5.0)],
            vec![p(0.0, 0.0), p(0.0, 5.0)],
            vec![p(10.0, 0.0), p(10.0, 5.0)],
            vec![p(20.0, 0.0), p(30.0, 0.0)],
        ];
        let mut closed = Vec::new();
        assert_eq!(join(open, JOIN, &mut closed).len(), 1);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].len(), 4);
        assert!((area(&closed[0]).abs() - 50.0).abs() < 1e-9);
    }

    #[test]
    fn a_slip_in_the_edge_is_closed_and_an_opening_isnt() {
        let edge = |gap: f64| {
            let line = |a: (f64, f64), b: (f64, f64)| {
                format!(
                    "(gr_line (start {} {}) (end {} {}) (layer \"Edge.Cuts\"))",
                    a.0, a.1, b.0, b.1
                )
            };
            let text = [
                line((0.0, 0.0), (50.0, 0.0)),
                line((50.0, 0.0), (50.0, 40.0)),
                line((50.0, 40.0), (0.0, 40.0)),
                line((0.0, 40.0), (0.0, gap)),
            ];
            let slot = "(gr_circle (center 9 9) (end 10 9) (layer \"Edge.Cuts\"))";
            let text = format!("(kicad_pcb {} {slot})", text.join(" "));
            let root = crate::kicad::parse(&text).unwrap();
            read(&root, &mut Notes::default()).unwrap()
        };
        let slip = edge(0.02);
        assert!((area(&slip.outline) - 2000.0).abs() < 1.0);
        assert_eq!(slip.cutouts.len(), 1);
        // Its sides cut no further inside the circle than eCad's own curves.
        let hole = &slip.cutouts[0];
        let middle = hole.iter().fold(Pt::ORIGIN, |sum, p| sum + *p) * (1.0 / hole.len() as f64);
        for i in 0..hole.len() {
            let side = (hole[i] + hole[(i + 1) % hole.len()]) * 0.5;
            assert!(1.0 - side.distance(middle) <= WITHIN + 1e-9);
        }
        // With no way to tell what's missing, the slot is all there is.
        assert!(area(&edge(1.0).outline) < 4.0);
    }
}
