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
        ..BoardPlacement::default()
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
    let copper = board.layers();
    let holes = overlay.shown.shows(BoardLayer::Holes);
    for draft in &board.drafts {
        if overlay.selection.contains(&draft.id) {
            let b = draft.bounds();
            let halo = Rect::from_corners(
                bs.pt(Pt::new(b.x, b.y)),
                bs.pt(Pt::new(b.max_x(), b.max_y())),
            )
            .inset(0.3);
            fill_rect_model(view, halo, pick_color(0.12), window);
        }
        match &draft.item {
            DraftItem::Pad(pad) if pad.unplated => {
                if let Some(drill) = pad.drill.filter(|_| holes) {
                    draw_hole(
                        view.sp(bs.pt(pad.hole_center())),
                        view.len(drill * board.scale / 2.0),
                        window,
                    );
                }
            }
            DraftItem::Pad(pad) => {
                let Some(alpha) = pad_alpha(pad, pad.back, &copper, overlay.shown) else {
                    continue;
                };
                let color = faded(
                    bs.layer_pad(pad.back, pad.drill.is_some(), overlay.shown),
                    alpha,
                );
                let on_board = |p: Pt| bs.pt(p);
                fill_pad(pad, &on_board, board.scale, color, view, window);
                if holes {
                    draw_pad_hole(pad, &here, bs, view, window);
                }
            }
            DraftItem::Graphic(graphic) => {
                let layer = BoardLayer::of_drawing(graphic.layer, graphic.back);
                let Some(alpha) = overlay.shown.alpha(layer) else {
                    continue;
                };
                let near = graphic.back == from_below;
                let color = faded(bs.layer_drawing(graphic.layer, near, overlay.shown), alpha);
                let mut lines = RoundStrokes::default();
                draw_graphic(&graphic.item, color, &here, bs, view, &mut lines, window);
                lines.paint(window);
            }
        }
    }
    if let Some(preview) = overlay.draft_preview {
        let mut color = bs.drawing(overlay.draft_layer, true);
        color.a = 0.6;
        let mut lines = RoundStrokes::default();
        draw_graphic(preview, color, &here, bs, view, &mut lines, window);
        lines.paint(window);
    }
}
