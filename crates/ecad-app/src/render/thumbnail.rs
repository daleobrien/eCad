//! Small drawings of library parts for the rows of the library sidebar.

use super::*;
use ecad_core::{Extent, Part};

/// Ink for shapes too pale to see on the white thumbnail (white fills, say).
const INK: Rgba = canvas::THUMBNAIL_INK;

/// How much of the thumbnail the drawing fills, leaving a margin.
const FILL: f32 = canvas::THUMBNAIL_FILL;

/// `part`'s symbol drawn to fit `bounds`. Text is left out: at this size it
/// would only be a smudge.
pub(crate) fn paint_part_thumbnail(
    part: &Part,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let shapes: Vec<&Primitive> = part
        .unit_items(1)
        .iter()
        .filter(|item| !item.is_hidden() && item.kind != PrimitiveKind::Text)
        .collect();
    let Some(area) = shapes
        .iter()
        .map(|item| item.bounds())
        .reduce(|a, b| a.union(b))
    else {
        return;
    };
    let Some(view) = fit_view(area, bounds) else {
        return;
    };
    for item in shapes {
        let color = if item.color.luminance() > 0.7 {
            INK
        } else {
            to_gpui(item.color)
        };
        draw_primitive(item, color, &view, window, cx);
    }
}

/// The view that shows `area` centred in `bounds`, as large as fits. A
/// zero-sized area (a single point) is shown at a sensible scale instead.
pub(crate) fn fit_view(area: Rect, bounds: Bounds<Pixels>) -> Option<View> {
    let w: f32 = bounds.size.width.into();
    let h: f32 = bounds.size.height.into();
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let zoom = if area.w > 0.0 && area.h > 0.0 {
        (w / area.w as f32).min(h / area.h as f32) * FILL
    } else if area.w > 0.0 {
        w / area.w as f32 * FILL
    } else if area.h > 0.0 {
        h / area.h as f32 * FILL
    } else {
        1.0
    };
    let left: f32 = bounds.origin.x.into();
    let top: f32 = bounds.origin.y.into();
    let c = area.center();
    Some(View {
        zoom,
        ox: left + w / 2.0 - c.x as f32 * zoom,
        oy: top + h / 2.0 + c.y as f32 * zoom,
        sheet_h: 0.0,
    })
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::fit_view;
    use ecad_core::{Pt, Rect};
    use gpui::{point, px, size, Bounds};

    fn screen(bounds: Bounds<gpui::Pixels>) -> (f32, f32) {
        (bounds.origin.x.into(), bounds.origin.y.into())
    }

    #[test]
    fn the_area_is_centred_and_fills_the_short_side() {
        let bounds = Bounds::new(point(px(10.0), px(20.0)), size(px(30.0), px(20.0)));
        let view = fit_view(Rect::new(0.0, 0.0, 10.0, 10.0), bounds).unwrap();
        // 10 mm square in a 30 × 20 box: the height decides, less a margin.
        assert!((view.zoom - 20.0 / 10.0 * 0.85).abs() < 1e-4);
        let centre = view.sp(Pt::new(5.0, 5.0));
        let (x, y): (f32, f32) = (centre.x.into(), centre.y.into());
        let (left, top) = screen(bounds);
        assert!((x - (left + 15.0)).abs() < 1e-3);
        assert!((y - (top + 10.0)).abs() < 1e-3);
    }

    #[test]
    fn a_flat_area_still_fits_and_an_empty_box_shows_nothing() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(30.0), px(20.0)));
        let line = fit_view(Rect::new(0.0, 0.0, 6.0, 0.0), bounds).unwrap();
        assert!((line.zoom - 30.0 / 6.0 * 0.85).abs() < 1e-4);
        let empty = Bounds::new(point(px(0.0), px(0.0)), size(px(0.0), px(20.0)));
        assert!(fit_view(Rect::new(0.0, 0.0, 6.0, 6.0), empty).is_none());
    }
}
