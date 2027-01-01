use super::*;
use ecad_core::edge_edit::{self, EdgeId, EdgePart};
use ecad_core::reference_spot::{reference_spots, ReferenceSpot};
use ecad_core::Corner;

/// Board millimetres <-> sheet millimetres (a uniform scale about `origin`),
/// mirrored first when the board is seen from below.
#[derive(Copy, Clone)]
pub(crate) struct BoardToSheet<'a> {
    board: &'a Board,
    from_below: bool,
    look: CopperLook,
}

/// How copper's coloured: the user's choices, which don't change what's
/// where.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CopperLook {
    /// The colours are turned over: the back has the front's, as when the
    /// board is seen from below and colours go by the face looked at.
    pub flipped: bool,
    /// Tracks and pads drawn opaque rather than see-through.
    pub opaque: bool,
    /// The colours themselves.
    pub theme: BoardTheme,
}

impl<'a> BoardToSheet<'a> {
    pub(crate) fn pt(&self, p: Pt) -> Pt {
        board_to_sheet(self.board, self.from_below, p)
    }

    /// A mapping for `board`, seen from below or above, its copper coloured
    /// as `look` says.
    pub(crate) fn new(board: &'a Board, from_below: bool, look: CopperLook) -> Self {
        Self {
            board,
            from_below,
            look,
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

impl CopperLook {
    /// `theme`'s colours, for a footprint shown by itself.
    pub(crate) fn in_theme(theme: BoardTheme) -> Self {
        Self {
            theme,
            ..Self::default()
        }
    }

    /// `layer`'s colour on a board of `layer_count` copper layers: the
    /// theme's front, then its inner colours in turn, then its back; when
    /// `flipped` that order is turned over, so the back has the front's.
    /// Flipped with the board, the nearest copper is always the front's
    /// colour; not flipped, a layer keeps its own.
    pub(crate) fn layer_color(self, layer: CopperLayer, layer_count: u32) -> Rgba {
        let colours = self.theme.colours();
        let face = |bottom: bool| colours.faces[usize::from(bottom != self.flipped)];
        match layer {
            CopperLayer::Top => face(false),
            CopperLayer::Inner(n) => {
                let n = u32::from(n.max(1));
                let depth = if self.flipped {
                    layer_count.saturating_sub(1).saturating_sub(n).max(1)
                } else {
                    n
                };
                colours.inner[(depth as usize - 1) % colours.inner.len()]
            }
            CopperLayer::Bottom => face(true),
        }
    }

    /// The colour of drawing on `layer` of the board's bottom face, or its
    /// top one; turned over with the copper's.
    pub(crate) fn drawing_color(self, layer: FootprintLayer, bottom: bool) -> Rgba {
        self.theme.colours().drawing(layer, bottom != self.flipped)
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

/// A plated pad's hole, round or slotted: the theme's colour for it, or the
/// paper behind, with its wall if the theme draws one.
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
    let colours = bs.colours();
    let hole = colours.pad_hole.unwrap_or(PAPER);
    let wall = colours.pad_wall.map(|wall| (r + wall_width(r), wall));
    for (r, ink) in wall.into_iter().chain([(r, hole)]) {
        match pad.slot_ends() {
            Some((a, b)) => {
                let (a, b) = (on_board(a), on_board(b));
                fill_circle(view.sp(a), r, ink, window);
                fill_circle(view.sp(b), r, ink, window);
                stroke_poly(&[a, b], false, 2.0 * r, ink, view, window);
            }
            None => fill_circle(view.sp(on_board(pad.hole_center())), r, ink, window),
        }
    }
}

/// How thick a hole's wall is drawn, for a hole of radius `r` pixels.
fn wall_width(r: f32) -> f32 {
    (r * 0.25).clamp(0.5, 3.0)
}

/// A picked pad's net on the board: bright cyan, which no copper has.
const NET_LIT_BOARD: Rgba = board_colors::NET_LIT;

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

/// What's selected on the board, `alpha` strong: white, which stands out on
/// every theme's board and copper.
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

impl BoardToSheet<'_> {
    /// `layer`'s colour for its tracks, as the user has copper look.
    pub(crate) fn copper(&self, layer: CopperLayer) -> Rgba {
        self.strength(self.look.layer_color(layer, self.board.layer_count))
    }

    /// The theme's colours.
    pub(crate) fn colours(&self) -> &'static BoardColours {
        self.look.theme.colours()
    }

    /// The colour of what goes through the board, vias and through-hole pads:
    /// the theme's own, or the copper's of the face looked at.
    pub(crate) fn plated(&self) -> Rgba {
        let near = if self.from_below {
            CopperLayer::Bottom
        } else {
            CopperLayer::Top
        };
        let copper = || self.look.layer_color(near, self.board.layer_count);
        self.colours().plated.unwrap_or_else(copper)
    }

    /// The colour of drawing on `layer`, on the near face or, faded, the far
    /// one.
    pub(crate) fn drawing(&self, layer: FootprintLayer, near: bool) -> Rgba {
        let bottom = near == self.from_below;
        let strength = if near {
            1.0
        } else {
            board_colors::FAR_FACE_ALPHA
        };
        faded(self.look.drawing_color(layer, bottom), strength)
    }

    /// The colour of a surface pad's bare copper, if the theme has one: for a
    /// `pad` the solder mask leaves open, on the face `in_front`.
    fn exposed(&self, pad: &Pad, in_front: bool) -> Option<Rgba> {
        let color = self.colours().exposed?;
        (in_front && !pad.no_mask).then(|| self.strength(color))
    }

    /// A pad's colour as the user has copper look, with the face looked at in
    /// front: [`Self::plated`] for a through-hole one, which is on every
    /// layer, or [`Self::exposed`], or its face's, as its tracks have (the
    /// bottom's when `on_bottom`).
    pub(crate) fn pad_copper(&self, pad: &Pad, on_bottom: bool) -> Rgba {
        if pad.drill.is_some() {
            self.strength(self.plated())
        } else if let Some(color) = self.exposed(pad, on_bottom == self.from_below) {
            color
        } else if on_bottom {
            self.copper(CopperLayer::Bottom)
        } else {
            self.copper(CopperLayer::Top)
        }
    }

    /// `color`, or a quiet grey if `shown` has `layer` in grey.
    fn toned(&self, color: Rgba, layer: BoardLayer, shown: &LayerView) -> Rgba {
        if shown.greys(layer) {
            self.colours().quiet(color)
        } else {
            color
        }
    }

    /// `layer`'s copper as `shown`: in its colour ([`Self::copper`]) or grey.
    pub(crate) fn layer_copper(&self, layer: CopperLayer, shown: &LayerView) -> Rgba {
        self.toned(self.copper(layer), BoardLayer::Copper(layer), shown)
    }

    /// Drawing as `shown`: in its colour ([`Self::drawing`]) or grey.
    pub(crate) fn layer_drawing(
        &self,
        layer: FootprintLayer,
        near: bool,
        shown: &LayerView,
    ) -> Rgba {
        let landed = BoardLayer::of_drawing(layer, near == self.from_below);
        self.toned(self.drawing(layer, near), landed, shown)
    }

    /// What goes through the board, as `shown`: always in colour, as it's on
    /// the layer worked on too. With the others in grey, a theme with no
    /// colour for it takes the copper's of that layer.
    pub(crate) fn layer_plated(&self, shown: &LayerView) -> Rgba {
        match (self.colours().plated, shown.active) {
            (None, BoardLayer::Copper(active)) if shown.mode == LayerMode::Grey => {
                self.look.layer_color(active, self.board.layer_count)
            }
            _ => self.plated(),
        }
    }

    /// A pad's colour ([`Self::pad_copper`]) as `shown`, in colour or grey,
    /// with the face worked on in front, or else the one looked at.
    pub(crate) fn layer_pad(&self, pad: &Pad, on_bottom: bool, shown: &LayerView) -> Rgba {
        if pad.drill.is_some() {
            return self.strength(self.layer_plated(shown));
        }
        let layer = if on_bottom {
            CopperLayer::Bottom
        } else {
            CopperLayer::Top
        };
        let in_front = match front_layer(shown.active) {
            Some(CopperLayer::Top) => !on_bottom,
            Some(CopperLayer::Bottom) => on_bottom,
            _ => on_bottom == self.from_below,
        };
        self.exposed(pad, in_front)
            .filter(|_| !shown.greys(BoardLayer::Copper(layer)))
            .unwrap_or_else(|| self.layer_copper(layer, shown))
    }

    /// `color`, solid or see-through.
    fn strength(&self, color: Rgba) -> Rgba {
        if self.look.opaque {
            color
        } else {
            faded(color, board_colors::SEE_THROUGH)
        }
    }
}

/// The copper brought to the front by working on `active`: drawing on a face
/// brings the whole face.
fn front_layer(active: BoardLayer) -> Option<CopperLayer> {
    match active {
        BoardLayer::Copper(layer) => Some(layer),
        BoardLayer::Front(_) => Some(CopperLayer::Top),
        BoardLayer::Back(_) => Some(CopperLayer::Bottom),
        _ => None,
    }
}

/// `layer`'s pours, as filled.
fn draw_layer_pours(
    view: &View,
    layer: CopperLayer,
    bs: BoardToSheet<'_>,
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    if let Some(alpha) = overlay.shown.alpha(BoardLayer::Copper(layer)) {
        paint_fills(
            view,
            bs,
            overlay
                .pours
                .iter()
                .filter(|fill| fill.layer == layer)
                .flat_map(|fill| &fill.shapes),
            (layer, alpha, overlay.shown),
            overlay.pour_look,
            window,
        );
    }
}

/// One thing the board is painted with, in turn.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Coat {
    Pours(CopperLayer),
    Tracks(CopperLayer),
    /// What the parts have on a face, the one looked at when `near`: their
    /// pads and drawing. `through` for the last of them, which has the
    /// through-hole pads as well, and the marks round the parts.
    Parts {
        near: bool,
        through: bool,
    },
    /// The through-hole pads by themselves, with the marks round the parts.
    ThroughPads,
}

/// The order the copper `layers` (top first) and the parts are painted in:
/// from the face turned away to the one looked at, each layer's tracks over
/// its pours, and a face's parts over its copper. So a pour never covers its
/// own face's tracks, pads or silkscreen. The `active` layer comes to the
/// front whole, pours and all (and its face's parts), as if it were the near
/// one: another layer's tracks over its pours would seem to be on it.
/// Through-hole pads are on every layer, so always in front.
fn coats(layers: Vec<CopperLayer>, from_below: bool, active: Option<CopperLayer>) -> Vec<Coat> {
    let (near, far) = if from_below {
        (CopperLayer::Bottom, CopperLayer::Top)
    } else {
        (CopperLayer::Top, CopperLayer::Bottom)
    };
    let active = active.filter(|layer| *layer != near && (*layer == far || layers.contains(layer)));
    let far_parts = Coat::Parts {
        near: false,
        through: active == Some(far),
    };
    let near_parts = Coat::Parts {
        near: true,
        through: active.is_none(),
    };
    let mut out = Vec::new();
    // With no copper on the far face, what's drawn there is under it all.
    if !layers.contains(&far) && active != Some(far) {
        out.push(far_parts);
    }
    for layer in far_to_near(layers, from_below) {
        if layer == near || Some(layer) == active {
            continue;
        }
        out.extend([Coat::Pours(layer), Coat::Tracks(layer)]);
        if layer == far {
            out.push(far_parts);
        }
    }
    out.extend([Coat::Pours(near), Coat::Tracks(near), near_parts]);
    if let Some(layer) = active {
        out.extend([Coat::Pours(layer), Coat::Tracks(layer)]);
        out.push(if layer == far {
            far_parts
        } else {
            Coat::ThroughPads
        });
    }
    out
}

// MARK: - Icons

/// The least a side is long, in pixels, to have a handle in its middle.
pub(crate) const MIDDLE_ROOM: f32 = 30.0;

/// The handles on the corners of the edge picked, filled for the one
/// `picked`, and a faint one in the middle of each side. A side picked is
/// drawn thicker.
fn paint_edge_handles(
    view: &View,
    bs: BoardToSheet<'_>,
    corners: &[Corner],
    picked: Option<EdgePart>,
    window: &mut Window,
) {
    let ink = rgb(palette::ACCENT);
    if let Some(EdgePart::Side(side)) = picked {
        let line = edge_edit::side_line(corners, side);
        let line: Vec<Pt> = line.into_iter().map(|p| bs.pt(p)).collect();
        stroke_poly(&line, false, 5.0, ink, view, window);
    }
    let room = MIDDLE_ROOM as f64 / view.len(bs.scale()).max(1e-9) as f64;
    for (_, at) in edge_edit::middles(corners, room) {
        let c = view.sp(bs.pt(at));
        fill_circle(c, 2.5, faded(canvas::WHITE, 0.7), window);
        stroke_circle(c, 2.5, 1.0, faded(ink, 0.6), window);
    }
    for (i, corner) in corners.iter().enumerate() {
        let c = view.sp(bs.pt(corner.at));
        let (size, fill) = match picked == Some(EdgePart::Corner(i)) {
            true => (4.0, ink),
            false => (3.0, canvas::WHITE),
        };
        fill_circle(c, size, fill, window);
        stroke_circle(c, size, 1.0, ink, window);
    }
}

/// The line along `edge`, as it's picked or pointed at.
fn paint_edge(
    view: &View,
    bs: BoardToSheet<'_>,
    board: &Board,
    edge: EdgeId,
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    let ring = board.edge_ring(edge).unwrap_or_default();
    if ring.len() < 3 {
        return;
    }
    let (ink, width) = if overlay.edge == Some(edge) {
        (SELECT, 2.5)
    } else if overlay.edge_hover == Some(edge) {
        (HOVER, 1.75)
    } else {
        (board_colors::HOLE_RIM, 1.0)
    };
    let ring: Vec<Pt> = ring.iter().map(|p| bs.pt(*p)).collect();
    stroke_poly(&ring, true, width, ink, view, window);
}

pub fn paint_board(
    view: &View,
    board: &Board,
    footprints: &HashMap<String, Footprint>,
    labels: &PartLabels,
    overlay: &BoardOverlay,
    window: &mut Window,
    cx: &mut App,
) {
    let bs = BoardToSheet::new(board, overlay.from_below, overlay.look);

    // The board's shape on the sheet (also the extent of its copper zones).
    let outline: Vec<Pt> = board.outline.iter().map(|p| bs.pt(*p)).collect();
    if let Some(area) = overlay.endless {
        // A footprint being edited: solder mask without end, and no outline.
        fill_rect_model(view, area, bs.colours().board, window);
        paint_board_dots(view, board, area, MASK_DOT, window);
    } else {
        // The area panel the board sits in: warm paper with a dot grid.
        let frame = board.frame();
        fill_rect_model(view, frame, PAPER, window);
        paint_board_dots(view, board, frame, PAPER_DOT, window);
        stroke_rect_model(view, frame, 1.0, board_colors::FRAME_EDGE, window);

        // The board shape: solder mask, edged when the
        // Edge layer shows.
        if outline.len() >= 3 {
            fill_poly(&outline, bs.colours().board, view, window);
        }
        // What's under the board shows through the holes cut in it.
        for hole in board.cutouts.iter().filter(|c| c.is_area()) {
            let hole: Vec<Pt> = hole.outline.iter().map(|p| bs.pt(*p)).collect();
            fill_poly(&hole, PAPER, view, window);
        }
        if overlay.shown.shows(BoardLayer::Edge) {
            let holes = board.cutouts.iter().map(|c| EdgeId::Cutout(c.id));
            for edge in std::iter::once(EdgeId::Outline).chain(holes) {
                paint_edge(view, bs, board, edge, overlay, window);
            }
        }
    }

    // Corner handles for reshaping the edge picked.
    if let Some(corners) = overlay.edge.and_then(|edge| board.edge(edge)) {
        paint_edge_handles(view, bs, &corners, overlay.edge_part, window);
    }

    let active = front_layer(overlay.shown.active);
    let spots = reference_spots(board, footprints, |placement| {
        let (reference, value) = labels.get(&placement.part)?;
        Some((reference.as_str(), value.as_str()))
    });
    let names = (labels, &spots);
    for coat in coats(board.layers(), overlay.from_below, active) {
        match coat {
            Coat::Pours(layer) => draw_layer_pours(view, layer, bs, overlay, window),
            Coat::Tracks(layer) => draw_board_tracks(view, board, layer, bs, overlay, window),
            Coat::Parts { near, through } => {
                let face = (bs, near, through);
                draw_parts(view, footprints, names, face, overlay, window, cx);
            }
            Coat::ThroughPads => {
                draw_through_pads(view, footprints, labels, bs, overlay, window, cx)
            }
        }
    }
    draw_track_handles(view, board, bs, overlay, window);
    let copper = board.layers();
    let holes = overlay.shown.shows(BoardLayer::Holes);

    // A footprint being drawn.
    draw_drafts(view, board, bs, overlay, window);

    // Vias, on top of everything. A via shows while any copper layer does.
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
                ..bs.layer_plated(overlay.shown)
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
                faded(bs.layer_copper(top, overlay.shown), alpha),
                window,
            );
            stroke_circle(
                view.sp(center),
                r - ring * 1.5,
                ring,
                faded(bs.layer_copper(bottom, overlay.shown), alpha),
                window,
            );
        }
        if !holes {
            continue;
        }
        let d = view.len(via.drill * board.scale / 2.0).max(0.5);
        let colours = bs.colours();
        if let Some(wall) = colours.via_wall {
            fill_circle(view.sp(center), d + wall_width(d), wall, window);
        }
        fill_circle(view.sp(center), d, colours.via_hole, window);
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
    if let Some(handle) = overlay.turn {
        draw_turn_handle(view, bs, handle, window, cx);
    }
}

/// What the parts have on one face, the one looked at when `near_face`: their
/// drawing, pads, and text (the reference in the middle when the footprint
/// doesn't place it). With the last face drawn (`through`) go what's on both,
/// through-hole pads and holes, and the marks round a part. Parts on the far face are drawn
/// first, so the near face's are over them.
fn draw_parts(
    view: &View,
    footprints: &HashMap<String, Footprint>,
    (labels, spots): (&PartLabels, &HashMap<Uuid, ReferenceSpot>),
    (bs, near_face, through): (BoardToSheet<'_>, bool, bool),
    overlay: &BoardOverlay,
    window: &mut Window,
    cx: &mut App,
) {
    let board = bs.board;
    let pads = PadsOn {
        face: Some(near_face),
        through,
    };
    for placement in far_face_first(&board.placements, bs.seen_from_below()) {
        if through {
            draw_part_marks(view, footprints, labels, placement, bs, overlay, window, cx);
        }
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        // Not fitted in the variant chosen: its pads faded, its drawing left out.
        if !overlay.unfitted.contains(&placement.id) {
            let shown = (overlay.shown, near_face, false);
            draw_footprint_graphics(footprint, placement, bs, shown, view, window);
        }
        draw_pads(
            view,
            footprint,
            placement,
            (bs, pads),
            true,
            overlay,
            window,
        );
    }
    // Silkscreen isn't printed on bare copper, so every part's is under all
    // the pads the solder mask leaves open, and over those it covers.
    let placed = || {
        far_face_first(&board.placements, bs.seen_from_below())
            .filter_map(|p| Some((p, footprints.get(&p.footprint)?)))
    };
    for (placement, footprint) in placed() {
        let label = (labels.get(&placement.part), spots.get(&placement.id));
        let face = (bs, near_face);
        draw_silk(view, footprint, placement, label, face, overlay, window);
    }
    draw_own_texts(view, bs, near_face, overlay, window);
    for (placement, footprint) in placed() {
        draw_pads(
            view,
            footprint,
            placement,
            (bs, pads),
            false,
            overlay,
            window,
        );
        if through {
            draw_lit_pads(view, footprint, placement, bs, overlay, window);
        }
        let label = labels.get(&placement.part);
        let shown = (overlay.shown, near_face, false);
        draw_footprint_texts(footprint, placement, label, bs, shown, view, window);
    }
}

/// The marks round a part: a halo while it's picked or pointed at, a faint
/// box if it's not fitted in the variant chosen, and what stands in for a
/// footprint that can't be found.
#[allow(clippy::too_many_arguments)]
fn draw_part_marks(
    view: &View,
    footprints: &HashMap<String, Footprint>,
    labels: &PartLabels,
    placement: &BoardPlacement,
    bs: BoardToSheet<'_>,
    overlay: &BoardOverlay,
    window: &mut Window,
    cx: &mut App,
) {
    let picked =
        overlay.selection.contains(&placement.id) || overlay.linked.contains(&placement.id);
    let Some(footprint) = footprints.get(&placement.footprint) else {
        let label = labels.get(&placement.part);
        draw_missing_footprint(view, placement, label, bs, picked, window, cx);
        return;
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
    if overlay.unfitted.contains(&placement.id) {
        stroke_rect_model(view, halo, 1.0, pick_color(0.3), window);
    }
}

/// The through-hole pads by themselves, over a layer inside the board that's
/// in front, with the marks round the parts and the rings round the picked
/// pad's net.
fn draw_through_pads(
    view: &View,
    footprints: &HashMap<String, Footprint>,
    labels: &PartLabels,
    bs: BoardToSheet<'_>,
    overlay: &BoardOverlay,
    window: &mut Window,
    cx: &mut App,
) {
    let pads = PadsOn {
        face: None,
        through: true,
    };
    for placement in far_face_first(&bs.board.placements, bs.seen_from_below()) {
        draw_part_marks(view, footprints, labels, placement, bs, overlay, window, cx);
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        for covered in [true, false] {
            let on = (bs, pads);
            draw_pads(view, footprint, placement, on, covered, overlay, window);
        }
        draw_lit_pads(view, footprint, placement, bs, overlay, window);
    }
}

/// The picked pad's net: a ring round each of its pads on a part.
fn draw_lit_pads(
    view: &View,
    footprint: &Footprint,
    placement: &BoardPlacement,
    bs: BoardToSheet<'_>,
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    for (index, pad) in footprint.pads.iter().enumerate() {
        let key = (placement.id, index);
        if !overlay.lit_pads.contains(&key) {
            continue;
        }
        let ring: Vec<Pt> = pad
            .outline(circle_steps(
                view.len(pad.size.0.max(pad.size.1) * bs.scale() / 2.0),
            ))
            .into_iter()
            .map(|p| bs.pt(placement.world(p)))
            .collect();
        let width = if overlay.pad == Some(key) { 3.0 } else { 1.75 };
        stroke_poly(&ring, true, width, NET_LIT_BOARD, view, window);
    }
}

/// A part's silkscreen on one face: its footprint's drawing (left out of a
/// part not fitted) and text, and its reference at `spot` if the footprint
/// places none.
fn draw_silk(
    view: &View,
    footprint: &Footprint,
    placement: &BoardPlacement,
    (label, spot): (Option<&(String, String)>, Option<&ReferenceSpot>),
    (bs, near_face): (BoardToSheet<'_>, bool),
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    let shown = (overlay.shown, near_face, true);
    if !overlay.unfitted.contains(&placement.id) {
        draw_footprint_graphics(footprint, placement, bs, shown, view, window);
    }
    draw_footprint_texts(footprint, placement, label, bs, shown, view, window);
    let near = placement.is_bottom() == bs.seen_from_below();
    let silk = BoardLayer::of_drawing(FootprintLayer::Silk, placement.is_bottom());
    let (Some((reference, _)), Some(spot), Some(alpha)) = (
        label.filter(|_| near == near_face),
        spot,
        overlay.shown.alpha(silk),
    ) else {
        return;
    };
    let ink = faded(
        bs.layer_drawing(FootprintLayer::Silk, near, overlay.shown),
        alpha,
    );
    let face = (spot.size, placement.is_bottom());
    draw_board_text(reference, spot.at, face, ink, bs, view, window);
}

/// The user's own text on one face, as it's made, the picked ones haloed,
/// and the one following the pointer.
fn draw_own_texts(
    view: &View,
    bs: BoardToSheet<'_>,
    near_face: bool,
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    let placed = bs.board.texts.iter().map(|text| (text, 1.0));
    for (text, strength) in placed.chain(overlay.text_preview.map(|text| (text, 0.6))) {
        if (text.back == bs.seen_from_below()) != near_face {
            continue;
        }
        if overlay.selection.contains(&text.id) {
            let b = text.bounds();
            let halo = Rect::from_corners(
                bs.pt(Pt::new(b.x, b.y)),
                bs.pt(Pt::new(b.max_x(), b.max_y())),
            )
            .inset(0.3);
            fill_rect_model(view, halo, pick_color(0.12), window);
            stroke_rect_model(view, halo, 1.0, pick_color(0.65), window);
        }
        let layer = BoardLayer::of_drawing(text.layer, text.back);
        let Some(alpha) = overlay.shown.alpha(layer) else {
            continue;
        };
        let color = bs.layer_drawing(text.layer, near_face, overlay.shown);
        let color = faded(color, alpha * strength);
        let width = view.len(text.pen() * bs.scale()).max(1.0);
        for run in text.strokes() {
            let pts: Vec<Pt> = run.flat().into_iter().map(|p| bs.pt(p)).collect();
            stroke_track(&pts, width, color, view, window);
        }
    }
}

/// Which of the parts' pads to draw: the surface ones on a face, the one
/// looked at when `Some(true)`, and the `through`-hole ones.
#[derive(Copy, Clone)]
struct PadsOn {
    face: Option<bool>,
    through: bool,
}

/// A part's pads `on` a face, with their holes: those the solder mask
/// covers, or the rest, bare holes among them.
fn draw_pads(
    view: &View,
    footprint: &Footprint,
    placement: &BoardPlacement,
    (bs, on): (BoardToSheet<'_>, PadsOn),
    covered: bool,
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    let board = bs.board;
    let copper = board.layers();
    let holes = overlay.shown.shows(BoardLayer::Holes);
    let unfitted = overlay.unfitted.contains(&placement.id);
    for pad in &footprint.pads {
        if (pad.no_mask && !pad.unplated) != covered {
            continue;
        }
        let through = pad.unplated || pad.drill.is_some();
        let near = pad.on_bottom(placement) == bs.seen_from_below();
        let wanted = if through {
            on.through
        } else {
            on.face == Some(near)
        };
        if !wanted {
            continue;
        }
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
        let Some(alpha) = pad_alpha(pad, pad.on_bottom(placement), &copper, overlay.shown) else {
            continue;
        };
        let alpha = if unfitted { alpha * 0.25 } else { alpha };
        let color = faded(
            bs.layer_pad(pad, pad.on_bottom(placement), overlay.shown),
            alpha,
        );
        let on_board = |p: Pt| bs.pt(placement.world(p));
        fill_pad(pad, &on_board, board.scale, color, view, window);
        if holes {
            draw_pad_hole(pad, placement, bs, view, window);
        }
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
    let color = faded(bs.layer_copper(layer, overlay.shown), alpha);
    let selection = overlay.selection;
    paint_fills(
        view,
        bs,
        overlay
            .expanded
            .iter()
            .filter(|grown| grown.layer == layer)
            .flat_map(|grown| &grown.shapes),
        (layer, alpha, overlay.shown),
        overlay.expanded_look,
        window,
    );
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
        let on_sheet = |points: &[Pt]| points.iter().map(|p| bs.pt(*p)).collect::<Vec<_>>();
        let made = overlay.rounded.get(&track.id).unwrap_or(&track.points);
        let pts = on_sheet(made);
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
            if let Some(piece) = track.points.get(index..index + 2) {
                stroke_track(
                    &on_sheet(piece),
                    width + 9.0,
                    pick_color(0.95),
                    view,
                    window,
                );
            }
        }
        stroke_track(&pts, width, color, view, window);
    }
}

/// The handle a footprint is turned by: a disc with a turning arrow and,
/// while it's dragged, a line from what it turns about and the angle.
fn draw_turn_handle(
    view: &View,
    bs: BoardToSheet<'_>,
    handle: &TurnHandle,
    window: &mut Window,
    cx: &mut App,
) {
    const RADIUS: f32 = 8.0;
    let accent = rgb(palette::ACCENT);
    let centre = view.sp(bs.pt(handle.at));
    let (x, y): (f32, f32) = (centre.x.into(), centre.y.into());
    if let Some((about, _)) = &handle.turning {
        let about = view.sp(bs.pt(*about));
        stroke_screen_line(about.x.into(), about.y.into(), x, y, 1.0, accent, window);
        fill_circle(about, 2.5, accent, window);
    }
    fill_circle(centre, RADIUS, rgb(palette::WHITE), window);
    stroke_circle(centre, RADIUS, 1.5, accent, window);
    let bounds = Bounds::new(
        point(px(x - RADIUS + 2.0), px(y - RADIUS + 2.0)),
        size(px(2.0 * RADIUS - 4.0), px(2.0 * RADIUS - 4.0)),
    );
    paint_icon(Icon::Rotate, bounds, accent, window, cx);
    if let Some((_, angle)) = &handle.turning {
        draw_badge(
            angle,
            x + 14.0,
            y + 18.0,
            board_colors::RATSNEST,
            window,
            cx,
        );
    }
}

/// Handles on the corners of the track being edited, to drag, over the pads
/// it ends on.
fn draw_track_handles(
    view: &View,
    board: &Board,
    bs: BoardToSheet<'_>,
    overlay: &BoardOverlay,
    window: &mut Window,
) {
    let Some((id, _)) = overlay.track_edit else {
        return;
    };
    let shown = |layer| overlay.shown.shows(BoardLayer::Copper(layer));
    for track in board.tracks.iter().filter(|t| t.id == id && shown(t.layer)) {
        for p in &track.points {
            let center = view.sp(bs.pt(*p));
            fill_circle(center, 3.5, rgb(palette::WHITE), window);
            stroke_circle(center, 3.5, 1.5, rgb(palette::ACCENT), window);
        }
    }
}

/// A track through `pts` (sheet millimetres), `width` pixels wide with
/// round ends and bends, as a board's copper is. Each piece is drawn on its
/// own with a disc at every point, so a track that doubles back or crosses
/// itself draws cleanly, rather than as one outline whose sharp corners spike
/// out and whose overlaps cancel. An arc's short pieces are drawn as one
/// ([`gentle_runs`]), or see-through copper would darken where they overlap.
pub(crate) fn stroke_track(pts: &[Pt], width: f32, color: Rgba, view: &View, window: &mut Window) {
    let runs = gentle_runs(pts);
    for run in &runs {
        stroke_poly(&pts[run.clone()], false, width, color, view, window);
    }
    let ends = runs.iter().map(|run| run.end - 1);
    for i in pts.first().map(|_| 0).into_iter().chain(ends) {
        fill_circle(view.sp(pts[i]), width / 2.0, color, window);
    }
}

/// `pts` cut where it turns sharply, as ranges that share their ends: each
/// a stretch that bends gently, and by less than half a turn in all, so it
/// can't cross itself.
fn gentle_runs(pts: &[Pt]) -> Vec<std::ops::Range<usize>> {
    /// The sharpest turn inside a run, radians: an arc's, not a corner's.
    const GENTLE: f64 = 0.4;
    let mut runs = Vec::new();
    let (mut from, mut turned) = (0, 0.0);
    for i in 1..pts.len() {
        let turn = pts.get(i + 1).and_then(|next| {
            let (a, b) = ((pts[i] - pts[i - 1]).unit()?, (*next - pts[i]).unit()?);
            Some(a.dot(b).clamp(-1.0, 1.0).acos())
        });
        match turn {
            Some(turn) if turn < GENTLE && turned + turn < std::f64::consts::PI => turned += turn,
            _ => {
                runs.push(from..i + 1);
                (from, turned) = (i, 0.0);
            }
        }
    }
    runs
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
    let ink = board_colors::RATSNEST;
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
    use super::{coats, gentle_runs, BoardToSheet, Coat, CopperLook};
    use crate::board_theme::BoardTheme;
    use crate::settings::board as board_colors;
    use ecad_core::{Board, Pad, Pt};
    use ecad_core::{BoardLayer, CopperLayer, FootprintLayer, LayerMode, LayerView};
    use gpui::Rgba;

    /// eCad's own colours, turned over or not.
    fn look(flipped: bool) -> CopperLook {
        CopperLook {
            flipped,
            opaque: true,
            theme: BoardTheme::Ecad,
        }
    }

    /// A surface pad, and one with a hole through the board.
    fn pads() -> (Pad, Pad) {
        let through = Pad {
            drill: Some(0.9),
            ..Pad::default()
        };
        (Pad::default(), through)
    }

    const STACK: [CopperLayer; 4] = [
        CopperLayer::Top,
        CopperLayer::Inner(1),
        CopperLayer::Inner(2),
        CopperLayer::Bottom,
    ];

    /// How far apart in lightness two colours are (WCAG's contrast ratio).
    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let light = |c: Rgba| 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b);
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn ecads_copper_stands_out_on_the_board() {
        let colours = BoardTheme::Ecad.colours();
        let copper = colours.faces.into_iter().chain(colours.inner);
        for color in copper.chain([colours.plated.expect("gold"), board_colors::KEEPOUT]) {
            let ratio = contrast(color, colours.board);
            assert!(ratio >= 4.0, "{color:?} is only {ratio}");
        }
        // A via's hole shows in its ring.
        assert!(contrast(colours.plated.expect("gold"), colours.via_hole) >= 4.0);
    }

    #[test]
    fn opaque_changes_only_the_transparency() {
        let board = Board::default();
        let (surface, through) = pads();
        for theme in BoardTheme::ALL {
            let bs = |opaque| {
                let look = CopperLook {
                    flipped: false,
                    opaque,
                    theme,
                };
                BoardToSheet::new(&board, false, look)
            };
            assert!(bs(false).copper(CopperLayer::Top).a < 1.0);
            assert!(bs(false).pad_copper(&surface, true).a < 1.0);
            let [front, back] = theme.colours().faces;
            assert_eq!(bs(true).copper(CopperLayer::Top), front);
            assert_eq!(bs(true).copper(CopperLayer::Bottom), back);
            assert!(bs(false).pad_copper(&surface, false).a < 1.0);
            assert_eq!(bs(true).pad_copper(&through, false), bs(true).plated());
        }
    }

    #[test]
    fn colours_turn_over_with_the_copper_and_through_hole_pads_dont() {
        let board = Board::default();
        let colours = BoardTheme::Ecad.colours();
        let [front, back] = colours.faces;
        let (surface, through) = pads();
        let covered = Pad {
            no_mask: true,
            ..surface
        };
        for (flipped, top, bottom) in [(false, front, back), (true, back, front)] {
            let bs = BoardToSheet::new(&board, flipped, look(flipped));
            assert_eq!(bs.copper(CopperLayer::Top), top);
            assert_eq!(bs.copper(CopperLayer::Bottom), bottom);
            // Covered by the solder mask, so as its tracks are.
            assert_eq!(bs.pad_copper(&covered, false), top);
            assert_eq!(bs.pad_copper(&covered, true), bottom);
            assert_eq!(Some(bs.pad_copper(&through, true)), colours.plated);
        }
    }

    #[test]
    fn bare_pads_on_the_face_in_front_are_gold() {
        let board = Board::default();
        let gold = BoardTheme::Ecad.colours().exposed.expect("gold");
        let [front, back] = BoardTheme::Ecad.colours().faces;
        let (pad, _) = pads();
        let working_on = |active| LayerView {
            active,
            ..LayerView::default()
        };
        let (top, bottom) = (CopperLayer::Top, CopperLayer::Bottom);
        for from_below in [false, true] {
            let bs = BoardToSheet::new(&board, from_below, look(false));
            // The face worked on, from either side.
            for active in [
                BoardLayer::Copper(top),
                BoardLayer::Front(FootprintLayer::Silk),
            ] {
                assert_eq!(bs.layer_pad(&pad, false, &working_on(active)), gold);
                assert_eq!(bs.layer_pad(&pad, true, &working_on(active)), back);
            }
            let shown = working_on(BoardLayer::Copper(bottom));
            assert_eq!(bs.layer_pad(&pad, false, &shown), front);
            assert_eq!(bs.layer_pad(&pad, true, &shown), gold);
            // Inside the board, the face looked at.
            let shown = working_on(BoardLayer::Copper(CopperLayer::Inner(1)));
            assert_eq!(bs.layer_pad(&pad, from_below, &shown), gold);
            assert_ne!(bs.layer_pad(&pad, !from_below, &shown), gold);
            assert_eq!(bs.pad_copper(&pad, from_below), gold);
            assert_ne!(bs.pad_copper(&pad, !from_below), gold);
            // The other programs' themes have pads in their layer's colour.
            let kicad = CopperLook {
                theme: BoardTheme::Kicad,
                ..look(false)
            };
            let bs = BoardToSheet::new(&board, from_below, kicad);
            let copper = bs.copper(if from_below { bottom } else { top });
            assert_eq!(bs.pad_copper(&pad, from_below), copper);
        }
    }

    #[test]
    fn a_theme_with_no_plated_colour_takes_the_face_looked_ats() {
        let board = Board::default();
        let [front, back] = BoardTheme::Kicad.colours().faces;
        for (from_below, flipped, plated) in [
            (false, false, front),
            (true, false, back),
            (true, true, front),
        ] {
            let look = CopperLook {
                flipped,
                opaque: true,
                theme: BoardTheme::Kicad,
            };
            assert_eq!(BoardToSheet::new(&board, from_below, look).plated(), plated);
        }
    }

    #[test]
    fn in_grey_only_the_layer_worked_on_is_in_colour() {
        let board = Board::default();
        let shown = LayerView {
            active: BoardLayer::Copper(CopperLayer::Bottom),
            mode: LayerMode::Grey,
            ..LayerView::default()
        };
        let (surface, _) = pads();
        for theme in BoardTheme::ALL {
            let look = CopperLook {
                theme,
                ..look(false)
            };
            let bs = BoardToSheet::new(&board, false, look);
            let [front, back] = theme.colours().faces;
            assert_eq!(bs.layer_copper(CopperLayer::Bottom, &shown), back);
            let bare = theme.colours().exposed.unwrap_or(back);
            assert_eq!(bs.layer_pad(&surface, true, &shown), bare);
            let grey = theme.colours().quiet(front);
            assert_eq!(bs.layer_copper(CopperLayer::Top, &shown), grey);
            assert_eq!(bs.layer_pad(&surface, false, &shown), grey);
            // What's on every layer keeps its colour, or has the layer's.
            let plated = theme.colours().plated.unwrap_or(back);
            assert_eq!(bs.layer_plated(&shown), plated);
            // Both faces' silkscreen is grey.
            for near in [false, true] {
                let silk = bs.drawing(FootprintLayer::Silk, near);
                assert_eq!(
                    bs.layer_drawing(FootprintLayer::Silk, near, &shown),
                    theme.colours().quiet(silk)
                );
            }
        }
    }

    #[test]
    fn each_faces_silkscreen_has_its_own_colour_and_the_far_one_is_faint() {
        let board = Board::default();
        let [front, back] = BoardTheme::Kicad.colours().silk;
        let look = CopperLook {
            theme: BoardTheme::Kicad,
            ..look(false)
        };
        let silk = |from_below, near| {
            BoardToSheet::new(&board, from_below, look).drawing(FootprintLayer::Silk, near)
        };
        assert_eq!(silk(false, true), front);
        assert_eq!(silk(true, true), back);
        assert_eq!(silk(true, false).r, front.r);
        assert_eq!(silk(false, false).r, back.r);
        assert!(silk(false, false).a < 1.0);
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
    fn flipping_the_colours_turns_their_order_over() {
        let up: Vec<_> = STACK
            .iter()
            .map(|&l| look(false).layer_color(l, 4))
            .collect();
        let over: Vec<_> = STACK
            .iter()
            .rev()
            .map(|&l| look(true).layer_color(l, 4))
            .collect();
        assert_eq!(up, over);
        assert_ne!(up[1], up[2]);
    }

    /// Where `coat` comes in the painting.
    fn turn(coats: &[Coat], coat: Coat) -> usize {
        coats.iter().position(|c| *c == coat).expect("painted")
    }

    #[test]
    fn pours_never_cover_their_own_faces_tracks_or_parts() {
        for from_below in [false, true] {
            for active in STACK {
                let order = coats(STACK.to_vec(), from_below, Some(active));
                // Each once.
                let coats = 2 * STACK.len() + 2;
                let inside = matches!(active, CopperLayer::Inner(_));
                assert_eq!(order.len(), coats + usize::from(inside));
                for layer in STACK {
                    let pours = turn(&order, Coat::Pours(layer));
                    assert!(pours < turn(&order, Coat::Tracks(layer)));
                }
                // Through-hole pads once, over it all.
                let through = |coat: &Coat| {
                    matches!(coat, Coat::ThroughPads | Coat::Parts { through: true, .. })
                };
                assert_eq!(order.iter().filter(|c| through(c)).count(), 1);
                assert!(through(order.last().unwrap()));
            }
        }
    }

    #[test]
    fn the_layer_worked_on_is_in_front_from_either_side() {
        for from_below in [false, true] {
            for active in STACK {
                let order = coats(STACK.to_vec(), from_below, Some(active));
                // The whole of it, with only its own face's parts, or
                // through-hole pads, after it: nothing of another layer's
                // is over its pours.
                let last = &order[order.len() - 3..];
                assert_eq!(last[..2], [Coat::Pours(active), Coat::Tracks(active)]);
                let near = (active == CopperLayer::Bottom) == from_below;
                let parts = Coat::Parts {
                    near,
                    through: true,
                };
                let inside = matches!(active, CopperLayer::Inner(_));
                assert_eq!(last[2], if inside { Coat::ThroughPads } else { parts });
            }
        }
        // Worked on from the other side, a board of two layers is painted in
        // the order it is from its own.
        let two = || vec![CopperLayer::Top, CopperLayer::Bottom];
        let copper = |from_below| {
            let mut order = coats(two(), from_below, Some(CopperLayer::Top));
            order.retain(|coat| matches!(coat, Coat::Pours(_) | Coat::Tracks(_)));
            order
        };
        assert_eq!(copper(true), copper(false));
    }

    #[test]
    fn a_board_with_no_far_copper_still_shows_whats_on_that_face() {
        let far = |through| Coat::Parts {
            near: false,
            through,
        };
        let order = coats(vec![CopperLayer::Top], false, None);
        assert_eq!(order[0], far(false));
        assert_eq!(order.len(), 4);
        // Drawing on it brings it to the front.
        let order = coats(vec![CopperLayer::Top], false, Some(CopperLayer::Bottom));
        assert_eq!(order.last(), Some(&far(true)));
        assert!(!order.contains(&far(false)));
    }

    #[test]
    fn a_track_is_cut_at_corners_but_not_along_arcs() {
        let sharp = [(0.0, 0.0), (5.0, 0.0), (8.0, 3.0), (8.0, 3.0)].map(|(x, y)| Pt::new(x, y));
        assert_eq!(gentle_runs(&sharp), [0..2, 1..3, 2..4]);
        let arc = |turn: f64| -> Vec<Pt> {
            let at = |k: i32| Pt::polar(1.0, turn * f64::from(k) / 40.0);
            (0..=40).map(at).collect()
        };
        assert_eq!(gentle_runs(&arc(1.5)).len(), 1);
        // Round and round is cut before it could cross itself.
        assert!(gentle_runs(&arc(12.0)).len() > 3);
        assert!(gentle_runs(&[]).is_empty());
    }
}
