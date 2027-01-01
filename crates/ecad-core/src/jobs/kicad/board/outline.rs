//! The board's shape from `Edge.Cuts`: every line, arc, circle, rectangle,
//! polygon and curve on it (on the board or in a footprint), joined end to end
//! into loops. The largest loop is the outline; loops inside it are cut-outs.

use super::{
    arc_line, circle_line, is_footprint, open_polygon, pts_of, Frame, Notes, ARC_TOLERANCE,
};
use crate::board_edge::{flat, Corner};
use crate::edge_curve::bend_through;
use crate::edge_edit::circle;
use crate::edge_join::{join_all, Edge, Piece, SLIP};
use crate::geometry::Pt;
use crate::kicad::footprint::xy;
use crate::kicad::footprint_graphics::arc_points;
use crate::kicad::SExpr;

pub(crate) struct Outline {
    /// Anticlockwise, with its arcs.
    pub outline: Vec<Corner>,
    pub cutouts: Vec<Vec<Corner>>,
}

/// The outline and cut-outs; `None` when `Edge.Cuts` closes no loop.
pub(crate) fn read(root: &SExpr, notes: &mut Notes) -> Option<Outline> {
    let mut pieces = Vec::new();
    for item in root.items() {
        if is_footprint(item) {
            let frame = Frame::of(item);
            pieces.extend(item.items().iter().filter_map(|child| piece(child, frame)));
        } else {
            pieces.extend(piece(item, Frame::BOARD));
        }
    }
    let joined = join_all(pieces);
    if joined.slips > 0 {
        notes.line(format!(
            "{} loops of Edge.Cuts had a gap of up to {SLIP} mm; they were closed.",
            joined.slips
        ));
    }
    if joined.loose > 0 {
        notes.line(format!(
            "{} pieces of Edge.Cuts don't close a loop; they were left out.",
            joined.loose
        ));
    }
    let (edge, outside) = Edge::of(joined.loops)?;
    if outside > 0 {
        notes.line(format!(
            "{outside} loops of Edge.Cuts outside the board's outline were left out."
        ));
    }
    Some(Outline {
        outline: edge.outline,
        cutouts: edge.cutouts,
    })
}

/// One `Edge.Cuts` drawing, placed by `frame`, its arcs as arcs.
fn piece(item: &SExpr, frame: Frame) -> Option<Piece> {
    if item.child("layer").and_then(|l| l.atom(1)) != Some("Edge.Cuts") {
        return None;
    }
    let sharp = |points: Vec<Pt>| points.into_iter().map(Corner::sharp).collect::<Vec<_>>();
    let placed = |mut corners: Vec<Corner>| {
        corners.iter_mut().for_each(|c| c.at = frame.place(c.at));
        corners
    };
    let kind = item.head()?.split_once('_').map(|(_, kind)| kind)?;
    match kind {
        "arc" => Some(arc_piece(arc_points(item)?)).map(|piece| match piece {
            Piece::Open(run) => Piece::Open(placed(run)),
            Piece::Closed(ring) => Piece::Closed(placed(ring)),
        }),
        "circle" => {
            let centre = xy(item.child("center"))?;
            let radius = centre.distance(xy(item.child("end"))?);
            (radius > 0.0).then(|| Piece::Closed(placed(circle(centre, radius))))
        }
        "poly" => {
            let ring = corners_in(item.child("pts")?);
            (!ring.is_empty()).then(|| Piece::Closed(placed(ring)))
        }
        _ => Some(match shape_points(item, frame, ARC_TOLERANCE)? {
            Shape::Open(points) => Piece::Open(sharp(points)),
            Shape::Closed(points) => Piece::Closed(sharp(points)),
        }),
    }
}

/// The arc through three points, or a circle when it ends where it starts.
fn arc_piece([a, m, b]: [Pt; 3]) -> Piece {
    if a.distance(b) < 1e-6 {
        return Piece::Closed(circle((a + m) * 0.5, a.distance(m) / 2.0));
    }
    let bend = bend_through(a, m, b);
    Piece::Open(vec![Corner { at: a, bend }, Corner::sharp(b)])
}

/// The ring of a `(pts …)` list: its `xy` corners, and `arc`s along the way.
fn corners_in(pts: &SExpr) -> Vec<Corner> {
    let mut out: Vec<Corner> = Vec::new();
    for item in pts.items().iter().skip(1) {
        let run = match item.head() {
            Some("xy") => xy(Some(item)).map(|p| vec![Corner::sharp(p)]),
            Some("arc") => arc_points(item).map(|[a, m, b]| {
                let bend = bend_through(a, m, b);
                vec![Corner { at: a, bend }, Corner::sharp(b)]
            }),
            _ => None,
        };
        for corner in run.into_iter().flatten() {
            match out.last_mut() {
                Some(last) if last.at.distance(corner.at) < 1e-9 => last.bend = corner.bend,
                _ => out.push(corner),
            }
        }
    }
    if out.len() > 1 && out[0].at.distance(out[out.len() - 1].at) < 1e-9 {
        out.pop();
    }
    if flat(&out).len() < 3 {
        out.clear();
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edge_curve::{area, as_circle};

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
        // The circle's still one.
        let (centre, radius) = as_circle(&slip.cutouts[0]).unwrap();
        assert!(centre.length() > 1.0 && (radius - 1.0).abs() < 1e-9);
        // With no way to tell what's missing, the slot is all there is.
        assert!(area(&edge(1.0).outline) < 4.0);
    }
}
