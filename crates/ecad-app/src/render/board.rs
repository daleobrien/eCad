use super::*;

/// Board millimetres <-> sheet millimetres (a uniform scale about `origin`),
/// mirrored first when the board is seen from below.
#[derive(Copy, Clone)]
pub(crate) struct BoardToSheet<'a> {
    board: &'a Board,
    from_below: bool,
}

impl<'a> BoardToSheet<'a> {
    pub(crate) fn pt(&self, p: Pt) -> Pt {
        board_to_sheet(self.board, self.from_below, p)
    }

    /// A mapping for `board`, seen from below or above.
    pub(crate) fn new(board: &'a Board, from_below: bool) -> Self {
        Self { board, from_below }
    }

    /// Whether the board is seen from below.
    pub(crate) fn seen_from_below(&self) -> bool {
        self.from_below
    }

    /// Sheet millimetres per board millimetre.
    pub(crate) fn scale(&self) -> f64 {
        self.board.scale
    }
}

/// Where board point `p` is on the sheet, seen from above or below.
pub(crate) fn board_to_sheet(board: &Board, from_below: bool, p: Pt) -> Pt {
    let p = if from_below {
        board.seen_from_below(p)
    } else {
        p
    };
    Pt::new(
        board.origin.x + p.x * board.scale,
        board.origin.y + p.y * board.scale,
    )
}

/// Colours for the inner layers, used in turn from the one under the top.
const INNER_COLORS: [(f32, f32, f32); 6] = [
    (0.20, 0.60, 0.30),
    (0.65, 0.35, 0.75),
    (0.85, 0.55, 0.10),
    (0.10, 0.60, 0.65),
    (0.75, 0.30, 0.50),
    (0.50, 0.50, 0.15),
];

pub(crate) fn layer_color(layer: CopperLayer) -> Rgba {
    match layer {
        CopperLayer::Top => Rgba {
            r: 0.85,
            g: 0.20,
            b: 0.20,
            a: 0.85,
        },
        CopperLayer::Inner(n) => {
            let (r, g, b) = INNER_COLORS[(usize::from(n.max(1)) - 1) % INNER_COLORS.len()];
            Rgba { r, g, b, a: 0.75 }
        }
        CopperLayer::Bottom => Rgba {
            r: 0.30,
            g: 0.52,
            b: 1.0,
            a: 0.8,
        },
    }
}

/// The board area's background, which holes show through.
const PAPER: Rgba = Rgba {
    r: 0.937,
    g: 0.925,
    b: 0.902,
    a: 1.0,
};

/// A bare hole through the board (a mounting hole), `r` pixels across: the
/// paper behind, with a thin rim.
pub(crate) fn draw_hole(center: Point<Pixels>, r: f32, window: &mut Window) {
    let r = r.max(1.0);
    fill_circle(
        center,
        r + 0.75,
        Rgba {
            r: 0.16,
            g: 0.22,
            b: 0.28,
            a: 1.0,
        },
        window,
    );
    fill_circle(center, r, PAPER, window);
}

/// A plated pad's hole, round or slotted, showing the paper behind.
pub(crate) fn draw_pad_hole(
    pad: &Pad,
    placement: &BoardPlacement,
    bs: BoardToSheet<'_>,
    view: &View,
    window: &mut Window,
) {
    let Some(drill) = pad.drill else {
        return;
    };
    let r = view.len(drill * bs.scale() / 2.0).max(0.5);
    let on_board = |p: Pt| bs.pt(placement.world(p));
    match pad.slot_ends() {
        Some((a, b)) => {
            let (a, b) = (on_board(a), on_board(b));
            fill_circle(view.sp(a), r, PAPER, window);
            fill_circle(view.sp(b), r, PAPER, window);
            stroke_poly(&[a, b], false, 2.0 * r, PAPER, view, window);
        }
        None => fill_circle(view.sp(on_board(pad.hole_center())), r, PAPER, window),
    }
}

/// A picked pad's net on the board: bright cyan against the blue mask and
/// gold pads.
const NET_LIT_BOARD: Rgba = Rgba {
    r: 0.30,
    g: 0.95,
    b: 1.0,
    a: 0.9,
};

/// The board's solder mask ("powder dusk").
pub(crate) const SOLDER_MASK: Rgba = Rgba {
    r: 0.34,
    g: 0.44,
    b: 0.54,
    a: 1.0,
};

/// Plated pads, as they look on the face being looked at.
const GOLD: Rgba = Rgba {
    r: 0.85,
    g: 0.68,
    b: 0.22,
    a: 1.0,
};

/// A pad's colour: gold on the face being looked at (the top from above, the
/// bottom from below), else its layer's colour. Through-hole pads are on both
/// faces, so always gold.
pub(crate) fn pad_color(on_bottom: bool, through_hole: bool, from_below: bool) -> Rgba {
    if through_hole || on_bottom == from_below {
        GOLD
    } else if on_bottom {
        layer_color(CopperLayer::Bottom)
    } else {
        layer_color(CopperLayer::Top)
    }
}

// MARK: - Icons

pub fn paint_board(
    view: &View,
    board: &Board,
    footprints: &HashMap<String, Footprint>,
    labels: &PartLabels,
    overlay: &BoardOverlay,
    window: &mut Window,
    cx: &mut App,
) {
    let bs = BoardToSheet {
        board,
        from_below: overlay.from_below,
    };

    // The board's shape on the sheet (also the extent of its copper zones).
    let outline: Vec<Pt> = board.outline.iter().map(|p| bs.pt(*p)).collect();
    if let Some(area) = overlay.endless {
        // A footprint being edited: solder mask without end, and no outline.
        fill_rect_model(view, area, SOLDER_MASK, window);
        paint_board_dots(view, board, area, MASK_DOT, window);
    } else {
        // The area panel the board sits in: warm paper with a dot grid.
        let frame = board.frame();
        fill_rect_model(view, frame, PAPER, window);
        paint_board_dots(view, board, frame, PAPER_DOT, window);
        stroke_rect_model(
            view,
            frame,
            1.0,
            Rgba {
                r: 0.71,
                g: 0.68,
                b: 0.635,
                a: 1.0,
            },
            window,
        );

        // The board shape: a dark, milky blue solder mask, edged when the
        // Edge layer shows.
        if outline.len() >= 3 {
            fill_poly(&outline, SOLDER_MASK, view, window);
        }
        if outline.len() >= 3 && overlay.shown.shows(BoardLayer::Edge) {
            let (edge, width) = if overlay.outline_selected {
                (SELECT, 2.5)
            } else if overlay.outline_hover {
                (HOVER, 1.75)
            } else {
                (
                    Rgba {
                        r: 0.16,
                        g: 0.22,
                        b: 0.28,
                        a: 1.0,
                    },
                    1.0,
                )
            };
            stroke_poly(&outline, true, width, edge, view, window);
        }
    }

    // Corner handles for reshaping the outline, once it is selected.
    let corners: &[Pt] = if overlay.outline_selected {
        &board.outline
    } else {
        &[]
    };
    for corner in corners {
        let c = view.sp(bs.pt(*corner));
        fill_circle(
            c,
            3.0,
            Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            window,
        );
        stroke_circle(
            c,
            3.0,
            1.0,
            Rgba {
                r: 0.0,
                g: 0.48,
                b: 1.0,
                a: 0.9,
            },
            window,
        );
    }

    // Copper zones (fills), faint on their layer.
    for layer in board.layers() {
        let Some(alpha) = overlay.shown.alpha(BoardLayer::Copper(layer)) else {
            continue;
        };
        for zone in &board.zones {
            if zone.layer != layer {
                continue;
            }
            let mut color = layer_color(layer);
            color.a = 0.22 * alpha;
            fill_poly(&outline, color, view, window);
        }
    }

    // The far copper layers first, the face being looked at last (the top
    // from above, the bottom from below), and the active layer over them all.
    let near = if overlay.from_below {
        CopperLayer::Bottom
    } else {
        CopperLayer::Top
    };
    let active = match overlay.shown.active {
        BoardLayer::Copper(layer) => Some(layer),
        _ => None,
    };
    let mut far = board.layers();
    if !overlay.from_below {
        far.reverse();
    }
    for layer in far {
        if layer == near || Some(layer) == active {
            continue;
        }
        draw_board_tracks(view, board, layer, bs, overlay, window);
    }
    let copper = board.layers();
    let holes = overlay.shown.shows(BoardLayer::Holes);

    // Footprints: their drawing, pads, and text (the reference in the
    // middle when the footprint doesn't place it).
    for placement in &board.placements {
        let picked =
            overlay.selection.contains(&placement.id) || overlay.linked.contains(&placement.id);
        let Some(footprint) = footprints.get(&placement.footprint) else {
            draw_missing_footprint(
                view,
                placement,
                labels.get(&placement.part),
                bs,
                picked,
                window,
                cx,
            );
            continue;
        };
        let world = footprint.placed_bounds(placement);
        let corner_a = bs.pt(Pt::new(world.x, world.y));
        let corner_b = bs.pt(Pt::new(world.max_x(), world.max_y()));
        let halo = Rect::from_corners(corner_a, corner_b).inset(0.5);
        if picked {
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
        } else if overlay.hover == Some(placement.id) {
            stroke_rect_model(
                view,
                halo,
                1.0,
                Rgba {
                    r: 0.0,
                    g: 0.48,
                    b: 1.0,
                    a: 0.5,
                },
                window,
            );
        }
        draw_footprint_graphics(footprint, placement, bs, overlay.shown, view, window);
        for pad in &footprint.pads {
            if pad.unplated {
                if let Some(drill) = pad.drill.filter(|_| holes) {
                    draw_hole(
                        view.sp(bs.pt(placement.world(pad.hole_center()))),
                        view.len(drill * board.scale / 2.0),
                        window,
                    );
                }
                continue;
            }
            let Some(alpha) = pad_alpha(pad, pad.on_bottom(placement), &copper, overlay.shown)
            else {
                continue;
            };
            let color = faded(
                pad_color(
                    pad.on_bottom(placement),
                    pad.drill.is_some(),
                    overlay.from_below,
                ),
                alpha,
            );
            if pad.shape == PadShape::Circle {
                // A true circle rather than an outline of straight pieces.
                let r = pad.size.0.min(pad.size.1) / 2.0;
                let center = view.sp(bs.pt(placement.world(pad.center)));
                fill_circle(center, view.len(r * board.scale), color, window);
            } else {
                let pts: Vec<Pt> = pad
                    .outline(circle_steps(
                        view.len(pad.size.0.max(pad.size.1) * board.scale / 2.0),
                    ))
                    .into_iter()
                    .map(|p| bs.pt(placement.world(p)))
                    .collect();
                fill_poly(&pts, color, view, window);
            }
            if holes {
                draw_pad_hole(pad, placement, bs, view, window);
            }
        }
        // The picked pad's net: a ring round each of its pads.
        for (index, pad) in footprint.pads.iter().enumerate() {
            let key = (placement.id, index);
            if !overlay.lit_pads.contains(&key) {
                continue;
            }
            let ring: Vec<Pt> = pad
                .outline(circle_steps(
                    view.len(pad.size.0.max(pad.size.1) * board.scale / 2.0),
                ))
                .into_iter()
                .map(|p| bs.pt(placement.world(p)))
                .collect();
            let width = if overlay.pad == Some(key) { 3.0 } else { 1.75 };
            stroke_poly(&ring, true, width, NET_LIT_BOARD, view, window);
        }

        let part_labels = labels.get(&placement.part);
        let placed = draw_footprint_texts(
            footprint,
            placement,
            part_labels,
            bs,
            overlay.shown,
            view,
            window,
            cx,
        );
        let silk = BoardLayer::of_drawing(FootprintLayer::Silk, placement.is_bottom());
        let silk_alpha = overlay.shown.alpha(silk);
        if let (Some((reference, _)), Some(alpha)) = (part_labels.filter(|_| !placed), silk_alpha) {
            let center = world.center();
            let size_mm = (world.w.min(world.h) * 0.45).clamp(0.8, 1.5);
            let size_px = view.len(size_mm * board.scale).max(6.0);
            let near = placement.is_bottom() == overlay.from_below;
            let ink = faded(graphic_color(FootprintLayer::Silk, near), alpha);
            draw_text_centered(reference, view.sp(bs.pt(center)), size_px, ink, window, cx);
        }
    }

    // A footprint being drawn.
    draw_drafts(view, board, bs, overlay, window);

    // The near face's copper, then vias on top of everything.
    if Some(near) != active {
        draw_board_tracks(view, board, near, bs, overlay, window);
    }
    if let Some(layer) = active {
        draw_board_tracks(view, board, layer, bs, overlay, window);
    }
    // A via shows while any copper layer does.
    let via_alpha = overlay.shown.strongest(&copper);
    for via in board.vias.iter().filter(|_| via_alpha.is_some()) {
        let alpha = via_alpha.unwrap_or(1.0);
        let center = bs.pt(via.at);
        let r = view.len(via.diameter * board.scale / 2.0).max(1.0);
        if overlay.lit_copper.contains(&via.id) {
            fill_circle(view.sp(center), r + 2.5, NET_LIT_BOARD, window);
        }
        if overlay.selection.contains(&via.id) {
            fill_circle(
                view.sp(center),
                r + 4.0,
                Rgba {
                    r: 0.0,
                    g: 0.48,
                    b: 1.0,
                    a: 0.4,
                },
                window,
            );
        }
        fill_circle(
            view.sp(center),
            r,
            Rgba {
                r: 0.55,
                g: 0.55,
                b: 0.55,
                a: alpha,
            },
            window,
        );
        if !holes {
            continue;
        }
        let d = view.len(via.drill * board.scale / 2.0).max(0.5);
        fill_circle(
            view.sp(center),
            d,
            Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            window,
        );
    }

    // The ratsnest: connections still to route.
    let ratsnest: &[RatsnestLine] = if overlay.shown.shows(BoardLayer::Ratsnest) {
        overlay.ratsnest
    } else {
        &[]
    };
    for line in ratsnest {
        let a = bs.pt(line.from);
        let b = bs.pt(line.to);
        stroke_poly(
            &[a, b],
            false,
            1.0,
            Rgba {
                r: 0.80,
                g: 0.92,
                b: 1.0,
                a: 0.85,
            },
            view,
            window,
        );
    }

    // The track being routed, faint on its layer, with a cross at the cursor.
    if let Some(route) = overlay.route {
        if route.len() >= 2 {
            let pts: Vec<Pt> = route.iter().map(|p| bs.pt(*p)).collect();
            let width = view.len(board.track_width * board.scale).max(1.0);
            let mut color = layer_color(overlay.route_layer);
            color.a = 0.5;
            stroke_track(&pts, width, color, view, window);
        }
    }
    if let Some(cursor) = overlay.route_cursor {
        let center = view.sp(bs.pt(cursor));
        let x: f32 = center.x.into();
        let y: f32 = center.y.into();
        let r = 8.0;
        let color = layer_color(overlay.route_layer);
        stroke_screen_line(x - r, y, x + r, y, 1.0, color, window);
        stroke_screen_line(x, y - r, x, y + r, 1.0, color, window);
    }
}

pub(crate) fn draw_board_tracks(
    view: &View,
    board: &Board,
    layer: CopperLayer,
    bs: BoardToSheet<'_>,
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    let Some(alpha) = overlay.shown.alpha(BoardLayer::Copper(layer)) else {
        return;
    };
    let color = faded(layer_color(layer), alpha);
    let selection = overlay.selection;
    for track in &board.tracks {
        if track.layer != layer || track.points.len() < 2 {
            continue;
        }
        let pts: Vec<Pt> = track.points.iter().map(|p| bs.pt(*p)).collect();
        let width = view.len(track.width * board.scale).max(1.0);
        if selection.contains(&track.id) {
            stroke_track(
                &pts,
                width + 6.0,
                Rgba {
                    r: 0.0,
                    g: 0.48,
                    b: 1.0,
                    a: 0.4,
                },
                view,
                window,
            );
        }
        if overlay.lit_copper.contains(&track.id) {
            stroke_track(&pts, width + 4.0, NET_LIT_BOARD, view, window);
        }
        stroke_track(&pts, width, color, view, window);
    }
}

/// A track through `pts` (sheet millimetres), `width` pixels wide with
/// round ends and bends, as a board's copper is. Each piece is drawn on its
/// own with a disc at every point, so a track that doubles back or crosses
/// itself draws cleanly, rather than as one outline whose sharp corners spike
/// out and whose overlaps cancel.
pub(crate) fn stroke_track(pts: &[Pt], width: f32, color: Rgba, view: &View, window: &mut Window) {
    for piece in pts.windows(2) {
        stroke_poly(piece, false, width, color, view, window);
    }
    for p in pts {
        fill_circle(view.sp(*p), width / 2.0, color, window);
    }
}

/// How strongly a plated pad is drawn: by its layer's (the bottom's if it's
/// `on_bottom`, else the top's), or for a through-hole pad the strongest of
/// the board's `copper`. `None` when its copper doesn't show.
pub(crate) fn pad_alpha(
    pad: &Pad,
    on_bottom: bool,
    copper: &[CopperLayer],
    shown: &LayerView,
) -> Option<f32> {
    if pad.drill.is_some() {
        return shown.strongest(copper);
    }
    let layer = if on_bottom {
        CopperLayer::Bottom
    } else {
        CopperLayer::Top
    };
    shown.alpha(BoardLayer::Copper(layer))
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::{layer_color, pad_color, GOLD};
    use ecad_core::CopperLayer;

    #[test]
    fn pads_on_the_face_looked_at_are_gold() {
        // From above: top pads gold, bottom ones the bottom layer's blue.
        assert_eq!(pad_color(false, false, false), GOLD);
        assert_eq!(
            pad_color(true, false, false),
            layer_color(CopperLayer::Bottom)
        );
        // From below: the other way round.
        assert_eq!(pad_color(true, false, true), GOLD);
        assert_eq!(pad_color(false, false, true), layer_color(CopperLayer::Top));
        // Through-hole pads show on both faces.
        assert_eq!(pad_color(true, true, false), GOLD);
        assert_eq!(pad_color(false, true, true), GOLD);
    }
}
