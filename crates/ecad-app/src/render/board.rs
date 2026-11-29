use super::*;

/// Board millimetres <-> sheet millimetres (a uniform scale about `origin`),
/// mirrored first when the board is seen from below.
#[derive(Copy, Clone)]
pub(crate) struct BoardToSheet<'a> {
    board: &'a Board,
    from_below: bool,
}

impl BoardToSheet<'_> {
    pub(crate) fn pt(&self, p: Pt) -> Pt {
        board_to_sheet(self.board, self.from_below, p)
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
fn draw_hole(center: Point<Pixels>, r: f32, window: &mut Window) {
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

/// The board's solder mask ("powder dusk").
const SOLDER_MASK: Rgba = Rgba {
    r: 0.34,
    g: 0.44,
    b: 0.54,
    a: 1.0,
};

/// Footprint outlines and references, white as on a dark board.
const SILKSCREEN: Rgba = Rgba {
    r: 0.95,
    g: 0.96,
    b: 0.97,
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
fn pad_color(on_bottom: bool, through_hole: bool, from_below: bool) -> Rgba {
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
    references: &HashMap<Uuid, String>,
    overlay: &BoardOverlay,
    window: &mut Window,
    cx: &mut App,
) {
    let bs = BoardToSheet {
        board,
        from_below: overlay.from_below,
    };

    // The area panel the board sits in: warm paper with a dot grid.
    let frame = board.frame();
    fill_rect_model(view, frame, PAPER, window);
    paint_board_dots(view, board, frame, window);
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

    // The board shape: a dark, milky blue solder mask.
    let outline: Vec<Pt> = board.outline.iter().map(|p| bs.pt(*p)).collect();
    if outline.len() >= 3 {
        fill_poly(&outline, SOLDER_MASK, view, window);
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
        for zone in &board.zones {
            if zone.layer != layer {
                continue;
            }
            let mut color = layer_color(layer);
            color.a = 0.22;
            fill_poly(&outline, color, view, window);
        }
    }

    // The far copper layers first, the face being looked at last: the top
    // from above, the bottom from below.
    let near = if overlay.from_below {
        CopperLayer::Bottom
    } else {
        CopperLayer::Top
    };
    let mut far = board.layers();
    if !overlay.from_below {
        far.reverse();
    }
    for layer in far {
        if layer == near {
            continue;
        }
        draw_board_tracks(view, board, layer, bs, overlay.selection, window);
    }

    // Footprints: silkscreen, pads, and a reference label in the middle.
    for placement in &board.placements {
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        let world = footprint.placed_bounds(placement);
        let corner_a = bs.pt(Pt::new(world.x, world.y));
        let corner_b = bs.pt(Pt::new(world.max_x(), world.max_y()));
        let halo = Rect::from_corners(corner_a, corner_b).inset(0.5);
        if overlay.selection.contains(&placement.id) {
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
        for item in footprint.silk() {
            draw_silk(item, placement, bs, board.scale, view, window);
        }
        for pad in &footprint.pads {
            if pad.unplated {
                if let Some(drill) = pad.drill {
                    draw_hole(
                        view.sp(bs.pt(placement.world(pad.center))),
                        view.len(drill * board.scale / 2.0),
                        window,
                    );
                }
                continue;
            }
            let pts: Vec<Pt> = pad
                .outline(32)
                .into_iter()
                .map(|p| bs.pt(placement.world(p)))
                .collect();
            let color = pad_color(
                pad.on_bottom(placement),
                pad.drill.is_some(),
                overlay.from_below,
            );
            fill_poly(&pts, color, view, window);
            if let Some(drill) = pad.drill {
                let center = bs.pt(placement.world(pad.center));
                let r = view.len(drill * board.scale / 2.0).max(0.5);
                fill_circle(
                    view.sp(center),
                    r,
                    Rgba {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                    window,
                );
            }
        }

        if let Some(reference) = references.get(&placement.part) {
            let center = world.center();
            let size_mm = (world.w.min(world.h) * 0.45).clamp(0.8, 1.5);
            let size_px = view.len(size_mm * board.scale).max(6.0);
            draw_text_centered(
                reference,
                view.sp(bs.pt(center)),
                size_px,
                SILKSCREEN,
                window,
                cx,
            );
        }
    }

    // The near face's copper, then vias on top of everything.
    draw_board_tracks(view, board, near, bs, overlay.selection, window);
    for via in &board.vias {
        let center = bs.pt(via.at);
        let r = view.len(via.diameter * board.scale / 2.0).max(1.0);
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
                a: 1.0,
            },
            window,
        );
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
    for line in overlay.ratsnest {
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
            stroke_poly(&pts, false, width, color, view, window);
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
    selection: &HashSet<Uuid>,
    window: &mut Window,
) {
    for track in &board.tracks {
        if track.layer != layer || track.points.len() < 2 {
            continue;
        }
        let pts: Vec<Pt> = track.points.iter().map(|p| bs.pt(*p)).collect();
        let width = view.len(track.width * board.scale).max(1.0);
        if selection.contains(&track.id) {
            stroke_poly(
                &pts,
                false,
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
        stroke_poly(&pts, false, width, layer_color(layer), view, window);
    }
}

pub(crate) fn draw_silk(
    item: &Primitive,
    placement: &BoardPlacement,
    bs: BoardToSheet<'_>,
    scale: f64,
    view: &View,
    window: &mut Window,
) {
    let width = view.len(item.line_width * scale).max(0.6);
    let color = SILKSCREEN;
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
                stroke_poly(&pts, true, width, color, view, window);
            }
        }
        PrimitiveKind::Circle2pt
        | PrimitiveKind::Circle3pt
        | PrimitiveKind::Arc2pt
        | PrimitiveKind::Arc3pt => {
            if let Some(arc) = item.arc() {
                let pts: Vec<Pt> = sample_arc(&arc, 64).into_iter().map(tf).collect();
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
