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
