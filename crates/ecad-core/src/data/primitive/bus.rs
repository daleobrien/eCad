//! How a bus is drawn: its thickness, and where its name is written. What it
//! carries is in `bus`, at the top of the crate.

use super::{approx_text_size, NET_LABEL_FONT_SIZE};
use crate::geometry::{Pt, Rect};

/// How thick a bus is drawn, millimetres.
pub const WIDTH: f64 = 1.5;

/// Where a bus's name is written: the middle of its text, beside the start
/// of its first piece (above a level one, right of an upright one).
pub fn name_centre(points: &[Pt], name: &str) -> Pt {
    let start = points.first().copied().unwrap_or(Pt::ORIGIN);
    let next = points.get(1).copied().unwrap_or(start + Pt::new(1.0, 0.0));
    let size = approx_text_size(name, NET_LABEL_FONT_SIZE);
    let gap = WIDTH / 2.0 + 1.0;
    let upright = (next.x - start.x).abs() < (next.y - start.y).abs();
    let along = if upright {
        let down = if next.y < start.y { -1.0 } else { 1.0 };
        Pt::new(gap + size.0 / 2.0, down * (size.1 / 2.0 + gap))
    } else {
        let right = if next.x < start.x { -1.0 } else { 1.0 };
        Pt::new(right * (size.0 / 2.0 + gap), gap + size.1 / 2.0)
    };
    start + along
}

/// The box bus `name` is written in.
pub fn name_box(points: &[Pt], name: &str) -> Rect {
    let c = name_centre(points, name);
    let size = approx_text_size(name, NET_LABEL_FONT_SIZE);
    Rect::from_corners(
        c - Pt::new(size.0 / 2.0, size.1 / 2.0),
        c + Pt::new(size.0 / 2.0, size.1 / 2.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_sits_beside_the_start() {
        let level = [Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)];
        let c = name_centre(&level, "D[0..7]");
        assert!(c.x > 0.0 && c.y > 0.0, "{c:?}");
        let upright = [Pt::new(0.0, 0.0), Pt::new(0.0, -50.0)];
        let c = name_centre(&upright, "D[0..7]");
        assert!(c.x > 0.0 && c.y < 0.0, "{c:?}");
        assert!(!name_box(&level, "D[0..7]").contains(Pt::new(25.0, 0.0)));
    }
}
