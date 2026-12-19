//! The board's shape from `Edge.Cuts`: every line, arc, circle, rectangle,
//! polygon and curve on it (on the board or in a footprint), joined end to end
//! into loops. The largest loop is the outline; loops inside it are cut-outs.

use super::{arc_line, circle_line, is_footprint, open_polygon, pts_of, Frame, Notes};
use crate::board_copper::polygon_contains;
use crate::geometry::Pt;
use crate::kicad::footprint::xy;
use crate::kicad::footprint_graphics::arc_points;
use crate::kicad::SExpr;

/// How near two ends must be to join, millimetres.
const JOIN: f64 = 0.01;

pub(crate) struct Outline {
    /// Anticlockwise, the first corner not repeated.
    pub outline: Vec<Pt>,
    pub cutouts: Vec<Vec<Pt>>,
}

/// The outline and cut-outs; `None` when `Edge.Cuts` closes no loop.
pub(crate) fn read(root: &SExpr, notes: &mut Notes) -> Option<Outline> {
    let mut open: Vec<Vec<Pt>> = Vec::new();
    let mut closed: Vec<Vec<Pt>> = Vec::new();
    for item in root.items() {
        if is_footprint(item) {
            let frame = Frame::of(item);
            for child in item.items() {
                shape(child, frame, &mut open, &mut closed);
            }
        } else {
            shape(item, Frame::BOARD, &mut open, &mut closed);
        }
    }
    let loose = join(open, &mut closed);
    if loose > 0 {
        notes.line(format!(
            "{loose} pieces of Edge.Cuts don't close a loop; they were left out."
        ));
    }
    let largest = (0..closed.len())
        .max_by(|&a, &b| area(&closed[a]).abs().total_cmp(&area(&closed[b]).abs()))?;
    let mut outline = closed.swap_remove(largest);
    if area(&outline) < 0.0 {
        outline.reverse();
    }
    let mut cutouts = Vec::new();
    let mut outside = 0;
    for c in closed {
        if c.iter().all(|p| polygon_contains(&outline, *p)) {
            cutouts.push(c);
        } else {
            outside += 1;
        }
    }
    if outside > 0 {
        notes.line(format!(
            "{outside} loops of Edge.Cuts outside the board's outline were left out."
        ));
    }
    Some(Outline { outline, cutouts })
}

/// One `Edge.Cuts` drawing, placed by `frame`: as an open run of points, or
/// a closed loop.
fn shape(item: &SExpr, frame: Frame, open: &mut Vec<Vec<Pt>>, closed: &mut Vec<Vec<Pt>>) {
    if item.child("layer").and_then(|l| l.atom(1)) != Some("Edge.Cuts") {
        return;
    }
    match shape_points(item, frame) {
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
/// as points placed by `frame`; `None` for anything else.
pub(crate) fn shape_points(item: &SExpr, frame: Frame) -> Option<Shape> {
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
        "arc" => Some(Shape::Open(place(arc_line(arc_points(item)?)))),
        "circle" => {
            let c = xy(item.child("center"))?;
            Some(Shape::Closed(place(circle_line(c, c.distance(end?)))))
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
            let points = open_polygon(pts_of(item.child("pts")?));
            (points.len() >= 3).then(|| Shape::Closed(place(points)))
        }
        "curve" => {
            let pts: Vec<Pt> = item.child("pts").map(pts_of).unwrap_or_default();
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

/// Join open runs end to end, putting each loop they close into `closed`.
/// Returns how many runs were left that close nothing.
fn join(mut open: Vec<Vec<Pt>>, closed: &mut Vec<Vec<Pt>>) -> usize {
    let mut loose = 0;
    while let Some(mut chain) = open.pop() {
        let mut turned = false;
        loop {
            let (start, end) = (chain[0], chain[chain.len() - 1]);
            if chain.len() > 2 && start.distance(end) < JOIN {
                chain.pop();
                closed.push(chain);
                break;
            }
            let next = open.iter().position(|run| {
                run[0].distance(end) < JOIN || run[run.len() - 1].distance(end) < JOIN
            });
            match next {
                Some(i) => {
                    let mut run = open.swap_remove(i);
                    if run[0].distance(end) >= JOIN {
                        run.reverse();
                    }
                    chain.extend(run.into_iter().skip(1));
                }
                None if !turned => {
                    chain.reverse();
                    turned = true;
                }
                None => {
                    loose += 1;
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
        assert_eq!(join(open, &mut closed), 1);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].len(), 4);
        assert!((area(&closed[0]).abs() - 50.0).abs() < 1e-9);
    }
}
