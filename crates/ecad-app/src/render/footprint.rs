//! A footprint's drawing and text on the board. Each face's drawing goes on
//! the board face it lands on: solid on the face being looked at, faint on
//! the far one, like far-side copper, and only where the Layers panel shows
//! that face's layer ([`LayerView`]).

use super::*;
use ecad_core::{FootprintText, FootprintTextKind};

/// `color`, drawn `alpha` as strongly (a dimmed layer's).
pub(crate) fn faded(color: Rgba, alpha: f32) -> Rgba {
    Rgba {
        a: color.a * alpha,
        ..color
    }
}

/// The layer that drawing on `layer`, on a footprint's `back` (or front)
/// placed by `placement`, lands on.
fn landing_layer(placement: &BoardPlacement, layer: FootprintLayer, back: bool) -> BoardLayer {
    BoardLayer::of_drawing(layer, placement.is_bottom() != back)
}

/// The part's reference and value, by part id, for the footprints' text.
pub(crate) type PartLabels = HashMap<Uuid, (String, String)>;

/// How far-face drawing is faded.
const FAR: f32 = 0.3;

/// The colour of `layer`'s drawing, on the near face or the far one.
pub(crate) fn graphic_color(layer: FootprintLayer, near: bool) -> Rgba {
    let (r, g, b) = match layer {
        FootprintLayer::Silk => (0.95, 0.96, 0.97),
        FootprintLayer::Fab => (0.70, 0.78, 0.88),
        FootprintLayer::Courtyard => (0.96, 0.58, 0.86),
        FootprintLayer::User => (0.96, 0.86, 0.45),
    };
    Rgba {
        r,
        g,
        b,
        a: if near { 1.0 } else { FAR },
    }
}

/// Whether drawing on a footprint's `back` (or front), placed by
/// `placement`, is on the face being looked at.
fn on_near_face(placement: &BoardPlacement, back: bool, from_below: bool) -> bool {
    (placement.is_bottom() != back) == from_below
}

/// Draw `footprint`'s drawing on the layers `shown`.
pub(crate) fn draw_footprint_graphics(
    footprint: &Footprint,
    placement: &BoardPlacement,
    bs: BoardToSheet<'_>,
    shown: &LayerView,
    view: &View,
    window: &mut Window,
) {
    for graphic in &footprint.graphics {
        let landed = landing_layer(placement, graphic.layer, graphic.back);
        let Some(alpha) = shown.alpha(landed) else {
            continue;
        };
        let near = on_near_face(placement, graphic.back, bs.seen_from_below());
        let color = faded(graphic_color(graphic.layer, near), alpha);
        draw_graphic(&graphic.item, color, placement, bs, view, window);
    }
}

/// Draw `footprint`'s text with the part's reference and value. Returns
/// whether the reference was drawn on the silkscreen anywhere; if not, the
/// caller puts it in the middle.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_footprint_texts(
    footprint: &Footprint,
    placement: &BoardPlacement,
    labels: Option<&(String, String)>,
    bs: BoardToSheet<'_>,
    shown: &LayerView,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let mut reference_drawn = false;
    for text in &footprint.texts {
        let landed = landing_layer(placement, text.layer, text.back);
        let Some(alpha) = shown.alpha(landed).filter(|_| !text.hidden) else {
            continue;
        };
        let Some(words) = shown_text(text, labels) else {
            continue;
        };
        if text.layer == FootprintLayer::Silk && labels.is_some_and(|l| l.0 == words) {
            reference_drawn = true;
        }
        let near = on_near_face(placement, text.back, bs.seen_from_below());
        let size = view.len(text.size * bs.scale()).max(5.0);
        let at = view.sp(bs.pt(placement.world(text.at)));
        draw_text_centered(
            &words,
            at,
            size,
            faded(graphic_color(text.layer, near), alpha),
            window,
            cx,
        );
    }
    reference_drawn
}

/// A placement whose footprint isn't in the library: an amber box with its
/// reference and a question mark, so it can still be found and moved.
pub(crate) fn draw_missing_footprint(
    view: &View,
    placement: &BoardPlacement,
    labels: Option<&(String, String)>,
    bs: BoardToSheet<'_>,
    picked: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let local = Footprint::MISSING;
    let corners: Vec<Pt> = [
        Pt::new(local.x, local.y),
        Pt::new(local.max_x(), local.y),
        Pt::new(local.max_x(), local.max_y()),
        Pt::new(local.x, local.max_y()),
    ]
    .into_iter()
    .map(|p| bs.pt(placement.world(p)))
    .collect();
    if picked {
        fill_poly(
            &corners,
            Rgba {
                r: 0.0,
                g: 0.48,
                b: 1.0,
                a: 0.22,
            },
            view,
            window,
        );
    }
    let amber = Rgba {
        r: 0.98,
        g: 0.72,
        b: 0.2,
        a: 1.0,
    };
    stroke_poly(&corners, true, 1.5, amber, view, window);
    let reference = labels.map(|l| l.0.as_str()).unwrap_or("");
    let size = view.len(1.0 * bs.scale()).max(6.0);
    draw_text_centered(
        &format!("{reference}?"),
        view.sp(bs.pt(placement.offset)),
        size,
        amber,
        window,
        cx,
    );
}

/// What a footprint text shows: the part's reference or value, for the
/// reference and value texts and for KiCad's `%R`, `${REFERENCE}`, `%V` and
/// `${VALUE}`; any other text as written. `None` when it's the reference or
/// value and there's no part to take them from.
pub(crate) fn shown_text(
    text: &FootprintText,
    labels: Option<&(String, String)>,
) -> Option<String> {
    let words = text.text.trim();
    let reference =
        text.kind == FootprintTextKind::Reference || matches!(words, "%R" | "${REFERENCE}");
    let value = text.kind == FootprintTextKind::Value || matches!(words, "%V" | "${VALUE}");
    if reference {
        labels.map(|l| l.0.clone())
    } else if value {
        labels.map(|l| l.1.clone())
    } else if words.is_empty() {
        None
    } else {
        Some(words.to_string())
    }
}

/// One line, shape or curve of a footprint, in `color`.
pub(crate) fn draw_graphic(
    item: &Primitive,
    color: Rgba,
    placement: &BoardPlacement,
    bs: BoardToSheet<'_>,
    view: &View,
    window: &mut Window,
) {
    let width = view.len(item.line_width * bs.scale()).max(0.6);
    let tf = |p: Pt| bs.pt(placement.world(p));
    match item.kind {
        PrimitiveKind::Line | PrimitiveKind::Wire => {
            if item.points.len() >= 2 {
                let pts: Vec<Pt> = item.points.iter().map(|p| tf(*p)).collect();
                stroke_poly(&pts, false, width, color, view, window);
            }
        }
        PrimitiveKind::Rectangle => {
            if item.points.len() >= 2 {
                let pts: Vec<Pt> = item.points.iter().map(|p| tf(*p)).collect();
                if item.filled {
                    fill_poly(&pts, color, view, window);
                }
                stroke_poly(&pts, true, width, color, view, window);
            }
        }
        PrimitiveKind::Circle2pt
        | PrimitiveKind::Circle3pt
        | PrimitiveKind::Arc2pt
        | PrimitiveKind::Arc3pt => {
            if let Some(arc) = item.arc() {
                let steps = circle_steps(view.len(arc.radius * bs.scale()));
                let pts: Vec<Pt> = sample_arc(&arc, steps).into_iter().map(tf).collect();
                if item.filled && arc.is_full_circle() {
                    fill_poly(&pts, color, view, window);
                }
                stroke_poly(&pts, arc.is_full_circle(), width, color, view, window);
            }
        }
        PrimitiveKind::Bezier if item.points.len() >= 4 => {
            let pts: Vec<Pt> = item.points.iter().take(4).map(|p| tf(*p)).collect();
            stroke_bezier(&pts, width, color, view, window);
        }
        _ => {}
    }
}

/// `footprint` drawn on its own to fill `bounds`, as on the board seen from
/// above: its pads, holes and both faces' silkscreen on solder mask.
pub(crate) fn paint_footprint_preview(
    footprint: &Footprint,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    window.paint_quad(fill(bounds, SOLDER_MASK));
    let area = footprint.bounds().union(footprint.keep_out()).inset(0.5);
    let w: f32 = bounds.size.width.into();
    let h: f32 = bounds.size.height.into();
    if area.w <= 0.0 || area.h <= 0.0 {
        return;
    }
    let zoom = (w / area.w as f32).min(h / area.h as f32) * 0.9;
    let left: f32 = bounds.origin.x.into();
    let top: f32 = bounds.origin.y.into();
    let c = area.center();
    let view = View {
        zoom,
        ox: left + w / 2.0 - c.x as f32 * zoom,
        oy: top + h / 2.0 + c.y as f32 * zoom,
        sheet_h: 0.0,
    };
    let board = Board {
        scale: 1.0,
        origin: Pt::new(0.0, 0.0),
        ..Board::default()
    };
    let bs = BoardToSheet::new(&board, false);
    draw_footprint_alone(footprint, &in_place(), bs, &view, 1.0, window);
}

/// `footprint` placed by `placement`, on its own: its drawing and pads as on
/// a board with the usual layers showing, `alpha` as strongly. Holes show the
/// paper behind, so they're left out of a faded one.
pub(crate) fn draw_footprint_alone(
    footprint: &Footprint,
    placement: &BoardPlacement,
    bs: BoardToSheet<'_>,
    view: &View,
    alpha: f32,
    window: &mut Window,
) {
    let shown = LayerView::default();
    for graphic in &footprint.graphics {
        let landed = landing_layer(placement, graphic.layer, graphic.back);
        let Some(seen) = shown.alpha(landed) else {
            continue;
        };
        let near = on_near_face(placement, graphic.back, bs.seen_from_below());
        let color = faded(graphic_color(graphic.layer, near), seen * alpha);
        draw_graphic(&graphic.item, color, placement, bs, view, window);
    }
    let solid = alpha >= 1.0;
    let scale = bs.scale();
    let on_board = |p: Pt| bs.pt(placement.world(p));
    for pad in &footprint.pads {
        if pad.unplated {
            if let Some(drill) = pad.drill.filter(|_| solid) {
                let center = view.sp(on_board(pad.hole_center()));
                draw_hole(center, view.len(drill * scale / 2.0), window);
            }
            continue;
        }
        let bottom = pad.on_bottom(placement);
        let color = pad_color(bottom, pad.drill.is_some(), bs.seen_from_below());
        let color = faded(color, alpha);
        if pad.shape == PadShape::Circle {
            let r = pad.size.0.min(pad.size.1) / 2.0;
            fill_circle(
                view.sp(on_board(pad.center)),
                view.len(r * scale),
                color,
                window,
            );
        } else {
            let steps = circle_steps(view.len(pad.size.0.max(pad.size.1) * scale / 2.0));
            let pts: Vec<Pt> = pad.outline(steps).into_iter().map(&on_board).collect();
            fill_poly(&pts, color, view, window);
        }
        if solid {
            draw_pad_hole(pad, placement, bs, view, window);
        }
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::{graphic_color, on_near_face, shown_text};
    use ecad_core::{
        BoardPlacement, CopperLayer, FootprintLayer, FootprintText, FootprintTextKind, Pt,
    };
    use uuid::Uuid;

    fn placement(bottom: bool) -> BoardPlacement {
        BoardPlacement {
            id: Uuid::nil(),
            part: Uuid::nil(),
            footprint: String::new(),
            offset: Pt::new(0.0, 0.0),
            rotation: 0.0,
            side: bottom.then_some(CopperLayer::Bottom),
        }
    }

    #[test]
    fn each_face_is_near_when_looked_at() {
        // A footprint on the top: its front is near from above, its back
        // from below.
        assert!(on_near_face(&placement(false), false, false));
        assert!(!on_near_face(&placement(false), true, false));
        assert!(on_near_face(&placement(false), true, true));
        // On the bottom, the other way round.
        assert!(on_near_face(&placement(true), false, true));
        assert!(on_near_face(&placement(true), true, false));
        assert!(graphic_color(FootprintLayer::Silk, false).a < 1.0);
        assert_eq!(graphic_color(FootprintLayer::Silk, true).a, 1.0);
    }

    #[test]
    fn texts_show_the_parts_reference_and_value() {
        let labels = ("R12".to_string(), "100k".to_string());
        let text = |kind, words: &str| FootprintText {
            kind,
            text: words.to_string(),
            at: Pt::new(0.0, 0.0),
            rotation: 0.0,
            size: 1.0,
            layer: FootprintLayer::Silk,
            back: false,
            hidden: false,
        };
        let shown = |t: FootprintText| shown_text(&t, Some(&labels));
        assert_eq!(
            shown(text(FootprintTextKind::Reference, "REF**")).as_deref(),
            Some("R12")
        );
        assert_eq!(
            shown(text(FootprintTextKind::Value, "X")).as_deref(),
            Some("100k")
        );
        assert_eq!(
            shown(text(FootprintTextKind::User, "%R")).as_deref(),
            Some("R12")
        );
        assert_eq!(
            shown(text(FootprintTextKind::User, "${VALUE}")).as_deref(),
            Some("100k")
        );
        assert_eq!(
            shown(text(FootprintTextKind::User, "Pin 1")).as_deref(),
            Some("Pin 1")
        );
        assert_eq!(
            shown_text(&text(FootprintTextKind::Reference, "REF**"), None),
            None
        );
    }
}
