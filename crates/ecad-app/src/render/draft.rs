//! A footprint being drawn on the board: its loose pads and drawing (see
//! [`ecad_core::draft`]), drawn like a placed footprint's, and the shape
//! following the pointer while a drawing tool is in hand.

use super::*;
use ecad_core::draft::DraftItem;

/// A placement that leaves points where they are, so drafts (already in
/// board millimetres) draw with the footprint drawing code.
pub(crate) fn in_place() -> BoardPlacement {
    BoardPlacement {
        id: Uuid::nil(),
        part: Uuid::nil(),
        footprint: String::new(),
        offset: Pt::new(0.0, 0.0),
        rotation: 0.0,
        side: None,
    }
}

/// Draw the board's drafts, the selected ones haloed, and the shape being
/// drawn.
pub(crate) fn draw_drafts(
    view: &View,
    board: &Board,
    bs: BoardToSheet<'_>,
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    let here = in_place();
    let from_below = bs.seen_from_below();
    for draft in &board.drafts {
        if overlay.selection.contains(&draft.id) {
            let b = draft.bounds();
            let halo = Rect::from_corners(
                bs.pt(Pt::new(b.x, b.y)),
                bs.pt(Pt::new(b.max_x(), b.max_y())),
            )
            .inset(0.3);
            fill_rect_model(
                view,
                halo,
                Rgba {
                    r: 0.0,
                    g: 0.48,
                    b: 1.0,
                    a: 0.22,
                },
                window,
            );
        }
        match &draft.item {
            DraftItem::Pad(pad) if pad.unplated => {
                if let Some(drill) = pad.drill {
                    draw_hole(
                        view.sp(bs.pt(pad.hole_center())),
                        view.len(drill * board.scale / 2.0),
                        window,
                    );
                }
            }
            DraftItem::Pad(pad) => {
                let color = pad_color(pad.back, pad.drill.is_some(), from_below);
                if pad.shape == PadShape::Circle {
                    let r = pad.size.0.min(pad.size.1) / 2.0;
                    fill_circle(
                        view.sp(bs.pt(pad.center)),
                        view.len(r * board.scale),
                        color,
                        window,
                    );
                } else {
                    let steps =
                        circle_steps(view.len(pad.size.0.max(pad.size.1) * board.scale / 2.0));
                    let pts: Vec<Pt> = pad.outline(steps).into_iter().map(|p| bs.pt(p)).collect();
                    fill_poly(&pts, color, view, window);
                }
                draw_pad_hole(pad, &here, bs, view, window);
            }
            DraftItem::Graphic(graphic) => {
                let near = graphic.back == from_below;
                let color = graphic_color(graphic.layer, near);
                draw_graphic(&graphic.item, color, &here, bs, view, window);
            }
        }
    }
    if let Some(preview) = overlay.draft_preview {
        let mut color = graphic_color(overlay.draft_layer, true);
        color.a = 0.6;
        draw_graphic(preview, color, &here, bs, view, window);
    }
}
