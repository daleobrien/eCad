use super::*;

/// Board millimetres <-> sheet millimetres (a uniform scale about `origin`),
/// mirrored first when the board is seen from below.
#[derive(Copy, Clone)]
pub(crate) struct BoardToSheet<'a> {
    board: &'a Board,
    from_below: bool,
    /// Copper drawn opaque rather than see-through.
    opaque: bool,
}

impl<'a> BoardToSheet<'a> {
    pub(crate) fn pt(&self, p: Pt) -> Pt {
        board_to_sheet(self.board, self.from_below, p)
    }

    /// A mapping for `board`, seen from below or above, its copper
    /// see-through.
    pub(crate) fn new(board: &'a Board, from_below: bool) -> Self {
        Self {
            board,
            from_below,
            opaque: false,
        }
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

/// Colours for the inner layers, used in turn from the one nearest the eye.
const INNER_COLORS: [(f32, f32, f32); 6] = board_colors::INNER_COLORS;

/// `layer`'s colour on a board of `layer_count` copper layers, seen from
/// above or, when `from_below`, from below. Colours go by how deep the
/// layer is from the eye: the near face gold, then the inner colours in
/// turn, the far face blue; so turning the board over turns the order over.
pub(crate) fn layer_color(layer: CopperLayer, from_below: bool, layer_count: u32) -> Rgba {
    let near = |bottom: bool| {
        if bottom == from_below {
            board_colors::NEAR_COPPER
        } else {
            board_colors::FAR_COPPER
        }
    };
    match layer {
        CopperLayer::Top => near(false),
        CopperLayer::Inner(n) => {
            let n = u32::from(n.max(1));
            let depth = if from_below {
                layer_count.saturating_sub(1).saturating_sub(n).max(1)
            } else {
                n
            };
            let (r, g, b) = INNER_COLORS[(depth as usize - 1) % INNER_COLORS.len()];
            Rgba { r, g, b, a: 0.75 }
        }
        CopperLayer::Bottom => near(true),
    }
}

/// `color` with no transparency when `opaque`, else as it is.
pub(crate) fn opaque_if(color: Rgba, opaque: bool) -> Rgba {
    if opaque {
        Rgba { a: 1.0, ..color }
    } else {
        color
    }
}

/// The board area's background, which holes show through.
const PAPER: Rgba = board_colors::PAPER;

/// A bare hole through the board (a mounting hole), `r` pixels across: the
/// paper behind, with a thin rim.
pub(crate) fn draw_hole(center: Point<Pixels>, r: f32, window: &mut Window) {
    let r = r.max(1.0);
    fill_circle(center, r + 0.75, board_colors::HOLE_RIM, window);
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
const NET_LIT_BOARD: Rgba = board_colors::NET_LIT;

/// What's selected on the board, `alpha` strong: white, which stands out on
/// the slate solder mask and every copper colour.
/// A pad's copper filled: a true circle for a round one, else its
/// outline, less any notches. `on_board` takes footprint millimetres to
/// the sheet; `scale` is the board's.
pub(crate) fn fill_pad(
    pad: &ecad_core::Pad,
    on_board: &dyn Fn(Pt) -> Pt,
    scale: f64,
    color: Rgba,
    view: &View,
    window: &mut Window,
) {
    let steps = circle_steps(view.len(pad.size.0.max(pad.size.1) * scale / 2.0));
    if !pad.cuts.is_empty() {
        for shape in pad.copper(steps) {
            let contours: Vec<Vec<Pt>> = shape
                .iter()
                .map(|contour| contour.iter().map(|p| on_board(*p)).collect())
                .collect();
            fill_shape(&contours, color, view, window);
        }
    } else if pad.shape == PadShape::Circle {
        // A true circle rather than an outline of straight pieces.
        let r = pad.size.0.min(pad.size.1) / 2.0;
        fill_circle(
            view.sp(on_board(pad.center)),
            view.len(r * scale),
            color,
            window,
        );
    } else {
        let pts: Vec<Pt> = pad.outline(steps).into_iter().map(on_board).collect();
        fill_poly(&pts, color, view, window);
    }
}

pub(crate) fn pick_color(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

/// The copper `layers` (top first, as `Board::layers` gives them) in the
/// order they're drawn: the face turned away first, the one looked at last.
fn far_to_near(mut layers: Vec<CopperLayer>, from_below: bool) -> Vec<CopperLayer> {
    if !from_below {
        layers.reverse();
    }
    layers
}

/// `placements` in the order they're drawn: those on the far face (the
/// bottom from above, the top from below) first, each face in file order.
fn far_face_first(
    placements: &[BoardPlacement],
    from_below: bool,
) -> impl Iterator<Item = &BoardPlacement> {
    let far = move |p: &&BoardPlacement| p.is_bottom() != from_below;
    placements
        .iter()
        .filter(far)
        .chain(placements.iter().filter(move |p| !far(p)))
}

/// The board's solder mask ("powder dusk").
pub(crate) const SOLDER_MASK: Rgba = board_colors::SOLDER_MASK;

/// A pad's colour: its face's, as its tracks have (gold on the face being
/// looked at). Through-hole pads are on both faces, so always gold.
pub(crate) fn pad_color(on_bottom: bool, through_hole: bool, from_below: bool) -> Rgba {
    let bottom = if through_hole { from_below } else { on_bottom };
    let face = if bottom {
        CopperLayer::Bottom
    } else {
        CopperLayer::Top
    };
    // A face's colour doesn't depend on how many layers there are.
    layer_color(face, from_below, 2)
}

impl BoardToSheet<'_> {
    /// `layer`'s colour as the board is seen.
    pub(crate) fn copper(&self, layer: CopperLayer) -> Rgba {
        self.look(layer_color(layer, self.from_below, self.board.layer_count))
    }

    /// A pad's colour as the board is seen: on the bottom face when
    /// `on_bottom`, through the board when `through_hole`.
    pub(crate) fn pad_copper(&self, on_bottom: bool, through_hole: bool) -> Rgba {
        self.look(pad_color(on_bottom, through_hole, self.from_below))
    }

    /// `color`, solid when the copper is drawn opaque.
    fn look(&self, color: Rgba) -> Rgba {
        opaque_if(color, self.opaque)
    }
}

/// `layer`'s copper: its pours as filled, then its tracks over them.
fn draw_layer_copper(
    view: &View,
    board: &Board,
    layer: CopperLayer,
    bs: BoardToSheet<'_>,
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    if let Some(alpha) = overlay.shown.alpha(BoardLayer::Copper(layer)) {
        paint_fills(
            view,
            bs,
            overlay.pours,
            (layer, alpha),
            (overlay.pour_strength, overlay.pour_hatched),
            window,
        );
    }
    draw_board_tracks(view, board, layer, bs, overlay, window);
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
        opaque: overlay.opaque,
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
        stroke_rect_model(view, frame, 1.0, board_colors::FRAME_EDGE, window);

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
                (board_colors::HOLE_RIM, 1.0)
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
        fill_circle(c, 3.0, canvas::WHITE, window);
        stroke_circle(c, 3.0, 1.0, rgb(palette::ACCENT), window);
    }

    // Each copper layer's pours (as filled, faint, fainter while they
    // refill) and then its tracks, together: the far layers first, the
    // face being looked at last (the top from above, the bottom from
    // below). The active layer goes over the other far layers, but never
    // over nearer copper or the parts.
    let near = if overlay.from_below {
        CopperLayer::Bottom
    } else {
        CopperLayer::Top
    };
    let active = match overlay.shown.active {
        BoardLayer::Copper(layer) => Some(layer),
        _ => None,
    };
    for layer in far_to_near(board.layers(), overlay.from_below) {
        if layer == near || Some(layer) == active {
            continue;
        }
        draw_layer_copper(view, board, layer, bs, overlay, window);
    }
    if let Some(layer) = active.filter(|&layer| layer != near) {
        draw_layer_copper(view, board, layer, bs, overlay, window);
    }
    let copper = board.layers();
    let holes = overlay.shown.shows(BoardLayer::Holes);

    // Footprints: their drawing, pads, and text (the reference in the
    // middle when the footprint doesn't place it). Those on the far face
    // first, so the near face's parts are drawn over them.
    for placement in far_face_first(&board.placements, overlay.from_below) {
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
            fill_rect_model(view, halo, pick_color(0.12), window);
            stroke_rect_model(view, halo, 1.5, pick_color(1.0), window);
        } else if overlay.hover == Some(placement.id) {
            stroke_rect_model(view, halo, 1.0, pick_color(0.65), window);
        }
        // Not fitted in the variant chosen: its pads faded, its drawing
        // left out, a faint box round it.
        let unfitted = overlay.unfitted.contains(&placement.id);
        if unfitted {
            stroke_rect_model(view, halo, 1.0, pick_color(0.3), window);
        } else {
            draw_footprint_graphics(footprint, placement, bs, overlay.shown, view, window);
        }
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
            let alpha = if unfitted { alpha * 0.25 } else { alpha };
            let color = faded(
                bs.pad_copper(pad.on_bottom(placement), pad.drill.is_some()),
                alpha,
            );
            let on_board = |p: Pt| bs.pt(placement.world(p));
            fill_pad(pad, &on_board, board.scale, color, view, window);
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
            let near = placement.is_bottom() == overlay.from_below;
            let ink = faded(graphic_color(FootprintLayer::Silk, near), alpha);
            let face = (size_mm, placement.is_bottom());
            draw_board_text(reference, center, face, ink, bs, view, window);
        }
    }

    // A footprint being drawn.
    draw_drafts(view, board, bs, overlay, window);

    // The near face's copper, then vias on top of everything.
    draw_layer_copper(view, board, near, bs, overlay, window);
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
            fill_circle(view.sp(center), r + 2.5, pick_color(1.0), window);
        }
        fill_circle(
            view.sp(center),
            r,
            Rgba {
                a: alpha,
                ..board_colors::VIA
            },
            window,
        );
        // A blind or buried via: rings in its two end layers' colours.
        if via.kind() != ecad_core::board::ViaKind::Through {
            let (top, bottom) = via.ends(board.layer_count);
            let ring = (r * 0.18).clamp(1.0, 2.5);
            stroke_circle(
                view.sp(center),
                r - ring / 2.0,
                ring,
                faded(bs.copper(top), alpha),
                window,
            );
            stroke_circle(
                view.sp(center),
                r - ring * 1.5,
                ring,
                faded(bs.copper(bottom), alpha),
                window,
            );
        }
        if !holes {
            continue;
        }
        let d = view.len(via.drill * board.scale / 2.0).max(0.5);
        fill_circle(view.sp(center), d, board_colors::VIA_HOLE, window);
    }

    // Keep-out areas, hatched.
    paint_keepouts(view, bs, &board.keepouts, overlay.picked_keepout, window);

    // The ratsnest: connections still to route.
    if overlay.shown.shows(BoardLayer::Ratsnest) {
        paint_ratsnest(view, bs, &overlay.ratsnest, window, cx);
    }

    // Routes following a dragged footprint, and suggested routes, as ghosts.
    paint_reflow(view, bs, overlay.reflowing, window);
    paint_suggestions(view, bs, overlay.suggested, window, cx);
    if let Some(ghost) = &overlay.nudge {
        paint_nudge(view, bs, ghost, window);
    }
    paint_sketch(view, bs, overlay.sketch, overlay.sketch_brush, window);
    // The new router's ghost, under the track being routed.
    if let Some(topo) = &overlay.topo {
        paint_topo(view, bs, topo, window, cx);
    }
    // The track being routed, its guide, and why a step is refused.
    if let Some(route) = &overlay.route {
        paint_route(view, bs, route, window, cx);
    }
    // A pour's outline being drawn, or the picked pour's.
    if let Some(outline) = &overlay.pour_outline {
        paint_pour_outline(view, bs, outline, window);
    }
    if let Some(stitching) = overlay.stitching {
        paint_suggested_vias(view, bs, stitching, window);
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
    let color = faded(bs.copper(layer), alpha);
    let selection = overlay.selection;
    for drop in overlay.teardrops.iter().filter(|d| d.layer == layer) {
        let pts: Vec<Pt> = drop.outline.iter().map(|p| bs.pt(*p)).collect();
        fill_poly(&pts, color, view, window);
    }
    for track in &board.tracks {
        if track.layer != layer || track.points.len() < 2 {
            continue;
        }
        // A route being laid again, or copper a suggestion shown pushes
        // aside: its old track fades.
        let moving = overlay
            .reflowing
            .iter()
            .any(|r| r.old.tracks.contains(&track.id))
            || overlay
                .suggested
                .iter()
                .filter_map(|s| s.result.as_ref().ok())
                .any(|l| l.shoved.tracks.iter().any(|t| t.id == track.id));
        let color = if moving { faded(color, 0.25) } else { color };
        let pts: Vec<Pt> = track.points.iter().map(|p| bs.pt(*p)).collect();
        let width = view.len(track.width * board.scale).max(1.0);
        if selection.contains(&track.id) {
            stroke_track(&pts, width + 5.0, pick_color(1.0), view, window);
        }
        if overlay.lit_copper.contains(&track.id) {
            stroke_track(&pts, width + 4.0, NET_LIT_BOARD, view, window);
        }
        let editing = overlay.track_edit.filter(|(id, _)| *id == track.id);
        // The picked piece: a stronger glow of its own.
        if let Some(index) = editing.and_then(|(_, piece)| piece) {
            if let Some(piece) = pts.get(index..index + 2) {
                stroke_track(piece, width + 9.0, pick_color(0.95), view, window);
            }
        }
        stroke_track(&pts, width, color, view, window);
        // Handles on its corners, to drag.
        if editing.is_some() {
            for p in &pts {
                let center = view.sp(*p);
                fill_circle(center, 3.5, rgb(palette::WHITE), window);
                stroke_circle(center, 3.5, 1.5, rgb(palette::ACCENT), window);
            }
        }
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

/// A suggested nudge: the footprint's pads where it would go, and its
/// connections from there.
fn paint_nudge(view: &View, bs: BoardToSheet<'_>, ghost: &NudgeGhost<'_>, window: &mut Window) {
    let ink = canvas::GHOST_LINE;
    let fill = Rgba { a: 0.35, ..ink };
    let on_board = |p: Pt| bs.pt(ghost.placement.world(p));
    for pad in &ghost.footprint.pads {
        fill_pad(pad, &on_board, bs.scale(), fill, view, window);
    }
    for &(a, b) in ghost.lines {
        stroke_poly(&[bs.pt(a), bs.pt(b)], false, 1.5, ink, view, window);
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::{layer_color, opaque_if, pad_color, BoardToSheet};
    use crate::settings::board as board_colors;
    use ecad_core::Board;
    use ecad_core::CopperLayer;

    const GOLD: gpui::Rgba = board_colors::NEAR_COPPER;
    const BLUE: gpui::Rgba = board_colors::FAR_COPPER;

    #[test]
    fn opaque_copper_hides_what_is_under_it() {
        let board = Board::default();
        let mut bs = BoardToSheet::new(&board, false);
        // See-through as it was.
        assert!(bs.copper(CopperLayer::Top).a < 1.0);
        assert!(bs.pad_copper(true, false).a < 1.0);
        bs.opaque = true;
        for color in [
            bs.copper(CopperLayer::Top),
            bs.copper(CopperLayer::Bottom),
            bs.pad_copper(false, true),
        ] {
            assert_eq!(color.a, 1.0);
        }
        // Only the transparency changes, not the colour.
        assert_eq!(
            bs.copper(CopperLayer::Top),
            opaque_if(layer_color(CopperLayer::Top, false, 2), true)
        );
        assert_eq!(bs.copper(CopperLayer::Top).r, GOLD.r);
    }

    #[test]
    fn pads_on_the_face_looked_at_are_gold() {
        // From above: top pads gold, bottom ones blue.
        assert_eq!(pad_color(false, false, false), GOLD);
        assert_eq!(pad_color(true, false, false), BLUE);
        // From below: the other way round.
        assert_eq!(pad_color(true, false, true), GOLD);
        assert_eq!(pad_color(false, false, true), BLUE);
        // Through-hole pads show on both faces.
        assert_eq!(pad_color(true, true, false), GOLD);
        assert_eq!(pad_color(false, true, true), GOLD);
    }

    #[test]
    fn tracks_match_their_pads_and_swap_when_flipped() {
        for from_below in [false, true] {
            assert_eq!(
                layer_color(CopperLayer::Top, from_below, 2),
                pad_color(false, false, from_below)
            );
            assert_eq!(
                layer_color(CopperLayer::Bottom, from_below, 2),
                pad_color(true, false, from_below)
            );
        }
        assert_eq!(layer_color(CopperLayer::Top, false, 2), GOLD);
        assert_eq!(layer_color(CopperLayer::Top, true, 2), BLUE);
        assert_eq!(layer_color(CopperLayer::Bottom, true, 2), GOLD);
    }

    #[test]
    fn layers_are_drawn_far_face_first() {
        let layers = vec![CopperLayer::Top, CopperLayer::Inner(1), CopperLayer::Bottom];
        assert_eq!(
            super::far_to_near(layers.clone(), false),
            [CopperLayer::Bottom, CopperLayer::Inner(1), CopperLayer::Top]
        );
        assert_eq!(super::far_to_near(layers.clone(), true), layers);
    }

    #[test]
    fn turning_the_board_over_turns_the_colour_order_over() {
        // Four layers: top, inner 1, inner 2, bottom.
        let layers = [
            CopperLayer::Top,
            CopperLayer::Inner(1),
            CopperLayer::Inner(2),
            CopperLayer::Bottom,
        ];
        let above: Vec<_> = layers.iter().map(|&l| layer_color(l, false, 4)).collect();
        let below: Vec<_> = layers
            .iter()
            .rev()
            .map(|&l| layer_color(l, true, 4))
            .collect();
        // Nearest to farthest, the colours are the same either way up.
        assert_eq!(above, below);
        assert_ne!(above[1], above[2]);
    }
}
