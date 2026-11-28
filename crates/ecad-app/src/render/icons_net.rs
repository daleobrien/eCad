//! Icons for the net-label symbols in the Details panel. They are drawn from
//! the same geometry as the symbols on the sheet, so the two always match.

use ecad_core::NetStyle;

use super::*;

/// Gap kept clear around a symbol icon, in pixels.
const MARGIN: f32 = 3.0;

/// Draw `style` as it would look on a label turned to `angle`, centred in
/// `bounds`. A plain label is drawn as the net-label tool icon.
pub(crate) fn paint_net_style_icon(
    style: NetStyle,
    angle: f64,
    bounds: Bounds<Pixels>,
    color: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::ORIGIN]);
    label.angle = angle;
    label.net_style = Some(style);
    let Some(symbol) = label.net_symbol() else {
        paint_icon(Icon::NetLabel, bounds, color, window, cx);
        return;
    };

    let mut lo = Pt::new(f64::MAX, f64::MAX);
    let mut hi = Pt::new(f64::MIN, f64::MIN);
    for p in symbol.segments.iter().flat_map(|&(a, b)| [a, b]) {
        lo = Pt::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Pt::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    let span_x = (hi.x - lo.x).max(1.0) as f32;
    let span_y = (hi.y - lo.y).max(1.0) as f32;
    let w: f32 = bounds.size.width.into();
    let h: f32 = bounds.size.height.into();
    let zoom = ((w - 2.0 * MARGIN) / span_x).min((h - 2.0 * MARGIN) / span_y);
    let centre = Pt::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let ox: f32 = bounds.origin.x.into();
    let oy: f32 = bounds.origin.y.into();
    let view = View {
        zoom,
        ox: ox + w / 2.0 - centre.x as f32 * zoom,
        oy: oy + h / 2.0 + centre.y as f32 * zoom,
        sheet_h: 0.0,
    };
    let stroke = 1.6_f32.max(zoom * 0.35);
    for (a, b) in &symbol.segments {
        stroke_poly(&[*a, *b], false, stroke, color, &view, window);
    }
    for shape in &symbol.solid {
        fill_poly(shape, color, &view, window);
    }
}
