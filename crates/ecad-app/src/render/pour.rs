//! Copper pours as filled: each piece an outline with its holes, on its
//! layer's colour at the strength the Pours card's Show setting gives
//! (fainter while a refill is under way), with a thin edge so a faint pour
//! still reads.

use super::*;
use ecad_core::pour::Fill;

/// How strong a pour's edge is, against its layer's colour.
const EDGE: f32 = 0.7;

/// The fills on `layer`, at layer strength `alpha`, filled at `strength`.
pub(crate) fn paint_fills(
    view: &View,
    bs: BoardToSheet<'_>,
    fills: &[Fill],
    (layer, alpha): (CopperLayer, f32),
    strength: f32,
    window: &mut Window,
) {
    let mut fill_colour = layer_color(layer);
    fill_colour.a = alpha * strength;
    let mut edge_colour = layer_color(layer);
    edge_colour.a = alpha * EDGE;
    for fill in fills.iter().filter(|fill| fill.layer == layer) {
        for shape in &fill.shapes {
            let contours: Vec<Vec<Pt>> = shape
                .iter()
                .filter(|c| c.len() >= 3)
                .map(|c| c.iter().map(|p| bs.pt(*p)).collect())
                .collect();
            let mut path = PathBuilder::fill();
            for contour in &contours {
                path.move_to(view.sp(contour[0]));
                for p in &contour[1..] {
                    path.line_to(view.sp(*p));
                }
                path.close();
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, fill_colour);
            }
            for contour in &contours {
                stroke_poly(contour, true, 1.0, edge_colour, view, window);
            }
        }
    }
}

/// A pour's outline drawn over the board: one being drawn with the Pour
/// tool (open, to the cursor), or the picked pour's (closed, with handles
/// on its corners when they can be dragged).
pub struct PourOutline<'a> {
    /// Its corners, board millimetres.
    pub points: &'a [Pt],
    /// Whether it's a finished outline (else the cursor ends it).
    pub closed: bool,
    pub handles: bool,
    pub cursor: Option<Pt>,
}

pub(crate) fn paint_pour_outline(
    view: &View,
    bs: BoardToSheet<'_>,
    outline: &PourOutline,
    window: &mut Window,
) {
    let ink = rgb(palette::ACCENT);
    let mut points: Vec<Pt> = outline.points.iter().map(|p| bs.pt(*p)).collect();
    if let Some(cursor) = outline.cursor {
        points.push(bs.pt(cursor));
    }
    if points.len() >= 2 {
        stroke_poly(&points, outline.closed, 1.5, ink, view, window);
    }
    if outline.handles {
        for corner in &points {
            let c = view.sp(*corner);
            fill_circle(c, 3.0, canvas::WHITE, window);
            stroke_circle(c, 3.0, 1.0, ink, window);
        }
    }
}

/// Suggested vias: rings where they'd go, `diameter` across.
pub(crate) fn paint_suggested_vias(
    view: &View,
    bs: BoardToSheet<'_>,
    (points, diameter): (&[Pt], f64),
    window: &mut Window,
) {
    let ink = rgb(palette::ACCENT);
    let radius = view.len(diameter / 2.0 * bs.scale()).max(2.0);
    for p in points {
        stroke_circle(view.sp(bs.pt(*p)), radius, 1.5, ink, window);
    }
}
