//! The board's shape from `Edge.Cuts`: every line, arc, circle, rectangle,
//! polygon and curve on it (on the board or in a footprint), joined end to end
//! into loops. The largest loop is the outline; loops inside it are cut-outs.

use super::{arc_line, circle_line, open_polygon, pts_of, Frame, Notes};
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
        if item.head() == Some("footprint") {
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
    let Some(head) = item.head() else {
        return;
    };
    let kind = head
        .strip_prefix("gr_")
        .or_else(|| head.strip_prefix("fp_"))
        .unwrap_or("");
    let place =
        |points: Vec<Pt>| -> Vec<Pt> { points.into_iter().map(|p| frame.place(p)).collect() };
    let start = xy(item.child("start"));
    let end = xy(item.child("end"));
    match kind {
        "line" => {
            if let (Some(a), Some(b)) = (start, end) {
                open.push(place(vec![a, b]));
            }
        }
        "arc" => {
            if let Some(arc) = arc_points(item) {
                open.push(place(arc_line(arc)));
            }
        }
        "circle" => {
            if let (Some(c), Some(e)) = (xy(item.child("center")), end) {
                closed.push(place(circle_line(c, c.distance(e))));
            }
        }
        "rect" => {
            if let (Some(a), Some(b)) = (start, end) {
                closed.push(place(vec![a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y)]));
            }
        }
        "poly" => {
            if let Some(pts) = item.child("pts") {
                let points = open_polygon(pts_of(pts));
                if points.len() >= 3 {
                    closed.push(place(points));
                }
            }
        }
        "curve" => {
            let pts: Vec<Pt> = item.child("pts").map(pts_of).unwrap_or_default();
            if let [a, b, c, d] = pts[..] {
                let at = |t: f64| {
                    let u = 1.0 - t;
                    a * (u * u * u)
                        + b * (3.0 * u * u * t)
                        + c * (3.0 * u * t * t)
                        + d * (t * t * t)
                };
                open.push(place((0..=16).map(|i| at(i as f64 / 16.0)).collect()));
            }
        }
        _ => {}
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
