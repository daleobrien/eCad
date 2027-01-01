//! The path of straight pieces and true arcs ([`ArcPath`]) the Gerbers draw
//! round-cornered pads with. Silkscreen's are in [`crate::silk`].

use super::*;
use crate::arc_path::{ArcPath, Piece};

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
