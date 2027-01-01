//! What a silkscreen drawing is drawn along: paths with true arcs for the
//! Gerbers ([`silk_paths`], [`silk_fill`]), and runs of straight lines
//! ([`styled_polylines`]).

use crate::arc_path::ArcPath;
use crate::geometry::Pt;
use crate::model::{Primitive, PrimitiveKind};
use crate::primitive::Arc;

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

/// The runs [`primitive_polylines`] gives, split into dashes or dots for a
/// dashed, dotted or dash-dotted line or shape.
pub fn styled_polylines(p: &Primitive, steps: usize) -> Vec<Vec<Pt>> {
    let runs = primitive_polylines(p, steps);
    if !p.can_style() || p.line_style.is_solid() {
        return runs;
    }
    let pattern = p.line_style.pattern(p.line_width);
    runs.iter()
        .flat_map(|run| crate::line_style::dash(run, false, &pattern))
        .collect()
}

/// A primitive as runs of straight lines (arcs/curves flattened).
fn primitive_polylines(p: &Primitive, steps: usize) -> Vec<Vec<Pt>> {
    match p.kind {
        PrimitiveKind::Line | PrimitiveKind::Wire => {
            if p.points.len() >= 2 {
                vec![p.points.clone()]
            } else {
                Vec::new()
            }
        }
        PrimitiveKind::Rectangle => {
            if p.points.len() >= 2 {
                let mut run = p.points.clone();
                run.push(p.points[0]);
                vec![run]
            } else {
                Vec::new()
            }
        }
        PrimitiveKind::Circle2pt
        | PrimitiveKind::Circle3pt
        | PrimitiveKind::Arc2pt
        | PrimitiveKind::Arc3pt => match p.arc() {
            Some(a) => vec![sample_arc(&a, 48)],
            None => {
                if p.points.len() >= 2 {
                    vec![p.points.clone()]
                } else {
                    Vec::new()
                }
            }
        },
        PrimitiveKind::Bezier => {
            if p.points.len() >= 4 {
                vec![sample_cubic(
                    p.points[0],
                    p.points[1],
                    p.points[2],
                    p.points[3],
                    steps.max(8),
                )]
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

fn sample_arc(a: &Arc, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|k| {
            let ang = a.start + a.sweep * (k as f64 / steps as f64);
            a.center + Pt::polar(a.radius, ang)
        })
        .collect()
}

fn sample_cubic(p0: Pt, p1: Pt, p2: Pt, p3: Pt, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|k| {
            let t = k as f64 / steps as f64;
            let u = 1.0 - t;
            Pt::new(
                u * u * u * p0.x
                    + 3.0 * u * u * t * p1.x
                    + 3.0 * u * t * t * p2.x
                    + t * t * t * p3.x,
                u * u * u * p0.y
                    + 3.0 * u * u * t * p1.y
                    + 3.0 * u * t * t * p2.y
                    + t * t * t * p3.y,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashed_silk_is_split_into_dashes() {
        let mut line = Primitive::new(
            PrimitiveKind::Line,
            vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)],
        );
        line.line_width = 0.5;
        assert_eq!(styled_polylines(&line, 24).len(), 1);
        line.line_style = crate::LineStyle::Dashed;
        // 3 mm dashes with 1.5 mm gaps: 0-3, 4.5-7.5, 9-10.
        assert_eq!(styled_polylines(&line, 24).len(), 3);
    }
}
