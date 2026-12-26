//! The paths of straight pieces and true arcs ([`ArcPath`]) the Gerbers
//! draw: a footprint's silkscreen, filled or not, and round-cornered pads.

use super::*;
use crate::arc_path::{ArcPath, Piece};

/// Arcs wider than this, in millimetres, are written as short lines: their
/// centres could be further off than the file's numbers can say.
const WIDEST: f64 = 1000.0;

/// What a footprint's drawing is drawn along: a solid circle or arc as
/// itself, anything else (dashes and curves among them) as lines.
pub(crate) fn silk_paths(p: &Primitive) -> Vec<ArcPath> {
    if !p.can_style() || p.line_style.is_solid() {
        if let Some(arc) = p.arc().filter(|arc| arc.radius <= WIDEST) {
            return vec![ArcPath::arc(&arc)];
        }
    }
    styled_polylines(p, 24)
        .iter()
        .filter_map(|run| ArcPath::lines(run))
        .collect()
}

/// The edge of a filled drawing, closed, as the board view fills it: a
/// polygon or a whole circle.
pub(crate) fn silk_fill(p: &Primitive) -> Option<ArcPath> {
    if !p.filled {
        return None;
    }
    if p.kind == PrimitiveKind::Rectangle {
        let mut points = p.points.clone();
        points.push(*p.points.first()?);
        return ArcPath::lines(&points).filter(|_| p.points.len() > 2);
    }
    p.arc()
        .filter(|arc| arc.is_full_circle() && arc.radius <= WIDEST)
        .map(|arc| ArcPath::arc(&arc))
}

/// A rectangle with corners of `radius`, turned by `rotation`: closed, its
/// corners true quarter turns.
pub(crate) fn rounded_path(
    center: Pt,
    width: f64,
    height: f64,
    radius: f64,
    rotation: f64,
) -> ArcPath {
    let r = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    let (hx, hy) = (width / 2.0 - r, height / 2.0 - r);
    let mut path = ArcPath {
        start: Pt::new(hx + r, hy),
        pieces: Vec::new(),
    };
    for (i, corner) in [(hx, hy), (-hx, hy), (-hx, -hy), (hx, -hy)]
        .into_iter()
        .enumerate()
    {
        let corner = Pt::new(corner.0, corner.1);
        let from = i as f64 * PI / 2.0;
        path.pieces.push(Piece::Line(corner + Pt::polar(r, from)));
        path.pieces.push(Piece::Arc {
            end: corner + Pt::polar(r, from + PI / 2.0),
            center: corner,
            anticlockwise: true,
        });
    }
    path.pieces.push(Piece::Line(path.start));
    let (sin, cos) = rotation.sin_cos();
    path.placed(|p| {
        Pt::new(
            center.x + p.x * cos - p.y * sin,
            center.y + p.x * sin + p.y * cos,
        )
    })
}
