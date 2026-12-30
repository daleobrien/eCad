//! KiCad's custom-shaped pads: the anchor and the shapes drawn round it
//! (`primitives`), added up into the pad's own polygon.

use super::board::{arc_line, circle_line, open_polygon, pts_of};
use super::footprint::xy;
use super::footprint_graphics::arc_points;
use super::*;
use crate::pad_polygon;
use crate::pour::outlines::capsule;

/// Most a curve in a pad's outline strays from the true one, millimetres
/// (as KiCad's own): finer than a track's, as gaps are measured to it.
const WITHIN: f64 = 0.005;
/// How many straight pieces a curve is cut into.
const CURVE_PIECES: usize = 16;

/// `anchor`, the pad as its anchor alone, with the shape `item` draws it
/// with: one pad with a polygon, its centre where KiCad has it. Shapes that
/// don't touch each other are a pad each, of the same number (on a
/// through-hole pad, the rectangle round them all).
pub(crate) fn shaped(mut anchor: Pad, item: &SExpr) -> Vec<Pad> {
    let anchored = item
        .child("options")
        .and_then(|o| o.child("anchor"))
        .and_then(|a| a.atom(1));
    if anchored == Some("circle") {
        anchor.shape = PadShape::Circle;
    }
    let drawn: Vec<Vec<Pt>> = item
        .child("primitives")
        .map(|p| p.items().iter().skip(1).flat_map(primitive).collect())
        .unwrap_or_default();
    if drawn.is_empty() {
        return vec![anchor];
    }
    let (w, h) = (anchor.size.0 / 2.0, anchor.size.1 / 2.0);
    let mut outlines = drawn;
    outlines.push(match anchor.shape {
        PadShape::Circle => circle_line(Pt::ORIGIN, w.min(h), WITHIN),
        _ => rectangle(Rect::new(-w, -h, 2.0 * w, 2.0 * h)),
    });
    let mut pieces = pad_polygon::union(&outlines);
    for p in pieces.iter_mut().flatten() {
        *p = round(*p);
    }
    if pieces.is_empty() {
        return vec![anchor];
    }
    if anchor.drill.is_some() && pieces.len() > 1 {
        let round = pieces.iter().map(|p| pad_polygon::bounds(p));
        pieces = round
            .reduce(|a, b| a.union(b))
            .map(rectangle)
            .into_iter()
            .collect();
    }
    pieces.iter().map(|p| with_outline(&anchor, p)).collect()
}

/// `anchor` with `outline` (from its centre, along its own axes) as its
/// copper. The centre stays where it is when that's on the copper.
pub(super) fn with_outline(anchor: &Pad, outline: &[Pt]) -> Pad {
    let area = pad_polygon::bounds(outline);
    let plain = anchor.drill.is_none() && is_box(outline, area);
    let middle = if plain {
        area.center()
    } else if anchor.drill.is_some() || crate::geometry::polygon_contains(outline, Pt::ORIGIN) {
        Pt::ORIGIN
    } else {
        pad_polygon::middle(outline)
    };
    Pad {
        shape: PadShape::Rect,
        center: anchor.center + middle.rotated(anchor.rotation, Pt::ORIGIN),
        size: Size::new(area.w, area.h),
        // A shape that's only a rectangle needs no polygon to say so.
        polygon: if plain {
            Vec::new()
        } else {
            outline.iter().map(|p| *p - middle).collect()
        },
        ..anchor.clone()
    }
}

/// Whether `outline` is the box `area` round it.
fn is_box(outline: &[Pt], area: Rect) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    outline.len() == 4
        && outline.iter().all(|p| {
            (near(p.x, area.x) || near(p.x, area.x + area.w))
                && (near(p.y, area.y) || near(p.y, area.y + area.h))
        })
}

pub(super) fn rectangle(r: Rect) -> Vec<Pt> {
    vec![
        Pt::new(r.x, r.y),
        Pt::new(r.x + r.w, r.y),
        Pt::new(r.x + r.w, r.y + r.h),
        Pt::new(r.x, r.y + r.h),
    ]
}

/// The outlines of the copper one of a pad's shapes draws: its line as wide
/// as it says, and its inside when it's filled.
pub(super) fn primitive(shape: &SExpr) -> Vec<Vec<Pt>> {
    let width = shape
        .child("width")
        .or_else(|| shape.child("stroke").and_then(|s| s.child("width")))
        .and_then(|w| w.number(1))
        .unwrap_or(0.0);
    let start = xy(shape.child("start"));
    let end = xy(shape.child("end"));
    let open = |line: Vec<Pt>| -> Vec<Vec<Pt>> {
        let bar = |w: &[Pt]| capsule(w[0], w[1], width.max(1e-3) / 2.0);
        line.windows(2)
            .map(|w| bar(w).into_iter().map(|[x, y]| Pt::new(x, y)).collect())
            .collect()
    };
    // KiCad 5 has no `fill`: its polygons are filled, and its circles when
    // their line has no width.
    let fill = shape.child("fill").and_then(|f| f.atom(1));
    let closed = |line: Vec<Pt>, filled: bool| -> Vec<Vec<Pt>> {
        if line.len() < 3 {
            return Vec::new();
        }
        let filled = fill.map_or(filled, |f| !matches!(f, "none" | "no"));
        let mut out = if width > 0.0 {
            pad_polygon::band(&line, width)
        } else {
            Vec::new()
        };
        if filled {
            out.push(line);
        }
        out
    };
    // A footprint's own drawing has the same shapes under other names.
    let kind = shape
        .head()
        .and_then(|h| h.strip_prefix("gr_").or(h.strip_prefix("fp_")));
    let made = match kind {
        Some("line") => start.zip(end).map(|(a, b)| open(vec![a, b])),
        Some("arc") => arc_points(shape).map(|arc| open(arc_line(arc, WITHIN))),
        Some("curve") => shape.child("pts").map(|p| pts_of(p, WITHIN)).and_then(|p| {
            let [a, b, c, d] = p[..] else { return None };
            let at = |i: usize| {
                let t = i as f64 / CURVE_PIECES as f64;
                let s = 1.0 - t;
                a * (s * s * s) + b * (3.0 * s * s * t) + c * (3.0 * s * t * t) + d * (t * t * t)
            };
            Some(open((0..=CURVE_PIECES).map(at).collect()))
        }),
        Some("circle") => xy(shape.child("center"))
            .zip(end)
            .map(|(c, e)| closed(circle_line(c, c.distance(e), WITHIN), width == 0.0)),
        Some("rect") => start
            .zip(end)
            .map(|(a, b)| closed(rectangle(Rect::from_corners(a, b)), width == 0.0)),
        Some("poly") => shape
            .child("pts")
            .map(|pts| closed(open_polygon(pts_of(pts, WITHIN)), true)),
        // `gr_bbox` and the like say where the pad's number goes.
        _ => None,
    };
    made.unwrap_or_default()
}
