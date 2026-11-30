//! The dot grid on the board area's background: a dot every 0.1 inch of the
//! board, lined up with the board's origin.

use super::*;

/// The grid pitch, in board millimetres (0.1 inch).
const PITCH: f64 = 2.54;
/// Dots closer than this on screen are left out, rather than drawn as a haze.
const CLOSEST_PX: f32 = 6.0;
/// The most dots drawn at once.
const MOST_DOTS: usize = 40_000;

/// Dots on the warm paper around a board.
pub(crate) const PAPER_DOT: Rgba = Rgba {
    r: 0.62,
    g: 0.59,
    b: 0.54,
    a: 1.0,
};

/// Dots on solder mask, where a footprint is edited on an endless board.
pub(crate) const MASK_DOT: Rgba = Rgba {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.22,
};

/// Dot the area `frame` (sheet millimetres) every [`PITCH`] board
/// millimetres from the board's origin in `color`, as one path.
pub(crate) fn paint_board_dots(
    view: &View,
    board: &Board,
    frame: Rect,
    color: Rgba,
    window: &mut Window,
) {
    let step = PITCH * board.scale;
    if view.len(step) < CLOSEST_PX {
        return;
    }
    let xs = grid_positions(frame.x, frame.max_x(), board.origin.x, step);
    let ys = grid_positions(frame.y, frame.max_y(), board.origin.y, step);
    if xs.len() * ys.len() > MOST_DOTS {
        return;
    }
    let r = (view.len(step) * 0.06).clamp(0.6, 1.2);
    let mut pb = PathBuilder::fill();
    for &x in &xs {
        for &y in &ys {
            let c = view.sp(Pt::new(x, y));
            let (cx, cy): (f32, f32) = (c.x.into(), c.y.into());
            pb.move_to(point(px(cx - r), px(cy)));
            pb.line_to(point(px(cx), px(cy - r)));
            pb.line_to(point(px(cx + r), px(cy)));
            pb.line_to(point(px(cx), px(cy + r)));
            pb.close();
        }
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

/// The multiples of `step` from `origin` that lie strictly inside
/// `min`..`max`.
fn grid_positions(min: f64, max: f64, origin: f64, step: f64) -> Vec<f64> {
    if step <= 0.0 || max <= min {
        return Vec::new();
    }
    let first = ((min - origin) / step).floor() as i64 + 1;
    (first..)
        .map(|k| origin + k as f64 * step)
        .take_while(|&v| v < max)
        .collect()
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::grid_positions;

    #[test]
    fn dots_line_up_with_the_origin_and_stay_inside() {
        let xs = grid_positions(1.0, 10.0, 0.0, 2.5);
        assert_eq!(xs, vec![2.5, 5.0, 7.5]);
        // An origin outside the area still sets the phase.
        let ys = grid_positions(0.0, 6.0, 100.5, 2.0);
        assert_eq!(ys, vec![0.5, 2.5, 4.5]);
        // A dot on the edge is left out.
        assert_eq!(grid_positions(0.0, 5.0, 0.0, 2.5), vec![2.5]);
        assert!(grid_positions(5.0, 1.0, 0.0, 1.0).is_empty());
    }
}
