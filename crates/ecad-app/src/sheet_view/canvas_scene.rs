//! What the canvas draws: gathered from the editor on each render
//! ([`SheetView::canvas_scene`]), then painted without it.

use ecad_core::edge_edit::{EdgeId, EdgePart};
use std::rc::Rc;

use super::improve_card::better::Better;
use super::*;
use crate::sheet_theme::SheetColours;
use ecad_core::derived::Derived;
use ecad_core::pour::Fill;
use ecad_core::suggest::Suggestion;

/// Everything on the canvas for one frame.
pub(super) struct CanvasScene {
    drawing: Arc<Drawing>,
    page_index: usize,
    derived: Rc<super::derived::Derived>,
    /// Improve's best board so far, drawn instead of the drawing's.
    better: Option<Arc<Better>>,
    view: View,
    overlay: Overlay,
    /// The board as big as the view, with no sheet round it.
    endless: bool,
    /// Whether the sheet has its border and title block.
    chrome: bool,
    folded: Vec<ecad_core::blocks::Folded>,
    /// The variant chosen: parts it leaves off, and its values.
    unfitted: HashSet<Uuid>,
    values: HashMap<Uuid, String>,
    swappable: HashMap<Uuid, HashMap<i32, usize>>,
    hops: HashMap<ItemRef, Vec<Pt>>,
    off_page: HashSet<String>,
    tints: HashMap<ItemRef, Rgba>,
    changes: crate::render::ChangeMarks,
    /// The colour theme's, with its nets plain while they're coloured by
    /// class or rail.
    colours: SheetColours,
    junctions: Vec<Pt>,
    board: BoardScene,
    /// Arrange's plan, or Tidy Sheet's, as ghosts, and whether it's the
    /// board's.
    ghosts: Option<(bool, Vec<crate::render::Ghost>)>,
    /// A shape picked from the toolbar, following the pointer.
    picked_up: Option<Part>,
}

/// What the board shows besides itself.
struct BoardScene {
    /// The reference and value of each placed part.
    labels: crate::render::PartLabels,
    selection: HashSet<Uuid>,
    /// Placements whose part is selected on the schematic.
    linked: HashSet<Uuid>,
    unfitted: HashSet<Uuid>,
    hover: Option<Uuid>,
    /// The track whose corners can be dragged, and its piece picked.
    track_edit: Option<(Uuid, Option<usize>)>,
    /// The handle that turns the footprint selected.
    turn: Option<crate::render::TurnHandle>,
    edge: Option<EdgeId>,
    edge_part: Option<EdgePart>,
    edge_hover: Option<EdgeId>,
    from_below: bool,
    look: crate::render::CopperLook,
    bundle_ratsnest: bool,
    show_congestion: bool,
    layers: ecad_core::LayerView,
    /// The net of the pad picked, lit.
    lit: ecad_core::net_highlight::NetHighlight,
    picked_pad: Option<ecad_core::net_highlight::PadRef>,
    draft_preview: Option<Primitive>,
    draft_layer: ecad_core::FootprintLayer,
    text_preview: Option<ecad_core::board_text::BoardText>,
    route: RouteScene,
    topo: Option<Rc<topo_preview::TopoGhost>>,
    /// The pours as last filled, and how they're painted.
    fills: Arc<Vec<Fill>>,
    pour_look: crate::render::PourLook,
    teardrops: Vec<ecad_core::teardrop::Teardrop>,
    expanded: Arc<Vec<ecad_core::expand::Expanded>>,
    expanded_look: crate::render::PourLook,
    rounded: HashMap<Uuid, Vec<Pt>>,
    /// Routes a footprint drag carries, laid again where they'd go.
    reflowing: Arc<Vec<ecad_core::laid::Reflowed>>,
    suggested: Arc<Vec<Suggestion>>,
    /// A suggested placement nudge picked to see.
    placement_ghost: Option<nudge_card::PlacementGhost>,
    /// A stroke being sketched to route along, and its brush.
    sketch: Vec<Pt>,
    sketch_brush: Option<(CopperLayer, f64)>,
    pour_outline: Option<(Vec<Pt>, bool, bool)>,
    pour_cursor: Option<Pt>,
    picked_keepout: Option<Uuid>,
    /// Vias to show: stitching suggested, or the Via tool's next one.
    stitching: Option<(Vec<Pt>, f64)>,
}

/// The route going, bent round other nets' copper or refused with the
/// reason, and a guide to the nearest pad of its net not yet joined.
struct RouteScene {
    points: Option<Vec<Pt>>,
    layer: CopperLayer,
    width: Option<f64>,
    cursor: Option<Pt>,
    blocked: Option<(Pt, String)>,
    guide: Option<(Pt, Pt)>,
    pushes: Option<String>,
}

/// The points of `derived`'s tracks with rounded corners, by track.
fn rounded_in(derived: &ecad_core::derived::Derived) -> HashMap<Uuid, Vec<Pt>> {
    let finished = derived.finished.as_ref();
    finished.map(|f| f.points()).unwrap_or_default()
}

impl SheetView {
    /// What the canvas draws now, with footprints and fills brought up to
    /// date for it.
    pub(super) fn canvas_scene(&mut self, cx: &mut Context<Self>) -> CanvasScene {
        let view = self.view();
        let handles = self.shape_handles();
        let (wire, wire_cursor) = self.wire_shown();
        // The in-place text editor box (an on-sheet label, or the find box).
        let edit = self.edit_overlay();

        let drawing = self.drawing.clone();
        let page_index = self.page_index;
        let folded = self.folded_here();
        let unfitted = ecad_core::variants::unfitted(&drawing);
        let values = ecad_core::variants::values(&drawing);
        let swappable = ecad_core::swaps::swappable(&drawing, &self.twins());
        self.load_board_footprints(&drawing);
        // The netlist, copper and connections, worked out once per change.
        let derived = self.derived();
        // A part selected on one side shows selected on the other.
        let linked = drawing
            .board_page_index()
            .and_then(|i| drawing.pages[i].board.as_ref())
            .map(|board| {
                board
                    .placements
                    .iter()
                    .filter(|p| self.pcb.selection().contains(&p.id))
                    .map(|p| p.part)
                    .collect()
            })
            .unwrap_or_default();
        let better = self.better_shown(cx);
        let board = self.board_scene(&drawing, better.as_deref(), &unfitted, cx);
        // Design Check runs as you work; its marks show while its tab is open.
        let report = self.check_report();
        let checking = self.panels.is_open(Activity::Check);
        let issue_marks: Vec<(Pt, bool)> = report
            .open
            .iter()
            .filter(|issue| checking && issue.place.page() == page_index)
            .map(|issue| (self.issue_point(&issue.place), issue.is_error()))
            .collect();
        let hops = match drawing.pages.get(page_index) {
            Some(page) if drawing.hop_overs => ecad_core::hops::hop_paths(page),
            _ => HashMap::new(),
        };
        let netlist = &derived.netlist;
        let theme = *self.looks.sheet().colours();
        let colours = if drawing.net_colours.is_off() {
            theme
        } else {
            theme.with_plain_nets()
        };
        let mut tints = net_tint_colours(&drawing, netlist, &colours);
        // Comparing: changed parts and nets marked.
        let (changes, changed_nets) = self.change_marks(page_index);
        tints.extend(changed_nets);
        let junctions = netlist
            .junctions
            .get(&page_index)
            .cloned()
            .unwrap_or_default();
        let band = match self.schematic.drag() {
            Drag::Band {
                origin, current, ..
            } => Some((*origin, *current)),
            _ => None,
        };
        let picked_up = self.placing_preview();
        let ghosts = self
            .arrange_ghosts()
            .or_else(|| self.fix_ghosts().map(|ghosts| (false, ghosts)))
            .or_else(|| self.tidy_ghosts().map(|ghosts| (false, ghosts)));
        let overlay = Overlay {
            selection: self.schematic.selection().clone(),
            hover: self.schematic.hover(),
            band,
            handles,
            wire,
            wire_cursor,
            wire_bus: self.hand.tool().lays(PrimitiveKind::Bus),
            bus_tip: self
                .schematic
                .hover()
                .and_then(|id| self.bus_tip(id).or_else(|| self.value_tip(id))),
            edit,
            issues: issue_marks,
            net: board.lit.items.clone(),
            linked,
            pins_lit: self.schematic.pins_lit().to_vec(),
        };
        CanvasScene {
            page_index,
            view,
            overlay,
            endless: self.board_is_endless(),
            chrome: self.library_edit.is_none(),
            folded,
            unfitted,
            values,
            swappable,
            hops,
            off_page: drawing.off_page_nets(),
            tints,
            changes,
            colours,
            junctions,
            board,
            ghosts,
            picked_up,
            derived,
            better,
            drawing,
        }
    }

    /// The control points of selected single-primitive parts.
    fn shape_handles(&self) -> Vec<Pt> {
        let mut handles = Vec::new();
        if !self.hand.tool().is_wire() && !self.typing.is_on() {
            if let Some(page) = self.drawing.pages.get(self.page_index) {
                for part in &page.parts {
                    if self.schematic.selection().contains(&part.id) && part.items.len() == 1 {
                        handles.extend(part.items[0].control_points());
                    }
                }
            }
        }
        handles
    }

    /// The wire being drawn, and where its next corner would go.
    fn wire_shown(&self) -> (Option<Vec<Pt>>, Option<Pt>) {
        if let Drag::PinWire { way, .. } = self.schematic.drag() {
            (Some(way.clone()), way.last().copied())
        } else if let Tool::Wire { line, .. } = self.hand.tool() {
            let cursor = line.cursor;
            let mut points = line.points.clone();
            if let Some(c) = cursor {
                match points.last().copied() {
                    Some(last) if last.distance(c) > 1e-6 => append_route(&mut points, last, c),
                    None => points.push(c),
                    _ => {}
                }
            }
            let wire = if points.is_empty() {
                None
            } else {
                Some(points)
            };
            (wire, cursor)
        } else {
            (None, None)
        }
    }

    /// Load the shown board's footprints (once; cached), for painting.
    fn load_board_footprints(&mut self, drawing: &Drawing) {
        let page = drawing.pages.get(self.page_index);
        let Some(board) = page.and_then(|page| page.board.as_ref()) else {
            return;
        };
        let root = crate::library_location::library_root();
        for placement in &board.placements {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                self.footprint_cache.entry(placement.footprint.clone())
            {
                entry.insert(ecad_core::footprints::look_up(
                    drawing,
                    root.as_deref(),
                    &placement.footprint,
                ));
            }
        }
    }

    fn board_scene(
        &mut self,
        drawing: &Drawing,
        better: Option<&Better>,
        unfitted: &HashSet<Uuid>,
        cx: &mut Context<Self>,
    ) -> BoardScene {
        let placements = drawing
            .board_page_index()
            .and_then(|i| drawing.pages[i].board.as_ref())
            .map_or(&[][..], |board| &board.placements);
        let mut labels: crate::render::PartLabels = HashMap::new();
        for placement in placements {
            if let Some(info) = drawing
                .placement_part(placement)
                .and_then(|part| part.info.as_ref())
            {
                labels.insert(placement.part, (info.reference(), info.value.clone()));
            }
        }
        let placed = |on: &dyn Fn(&ecad_core::BoardPlacement) -> bool| -> HashSet<Uuid> {
            placements.iter().filter(|p| on(p)).map(|p| p.id).collect()
        };
        let linked = placed(&|p| self.schematic.selection().contains(&p.part));
        let unfitted = placed(&|p| unfitted.contains(&p.part));
        let track_edit = self
            .lone_track()
            .map(|track| (track.id, self.picked_piece().map(|piece| piece.index)));
        let route = self.route_scene();
        let topo = self.topo_ghost(cx);
        let (fills, updating) = self.pour_fills(cx);
        let (fills, expanded, updating, teardrops, rounded, lit) = match better {
            Some(better) => (
                better.fills.clone(),
                better.expanded.clone(),
                false,
                better.derived.teardrops.clone(),
                rounded_in(&better.derived),
                self.net_highlight_in(better.drawing(), &better.derived.footprints),
            ),
            None => (
                fills,
                self.expanded_shown(),
                updating,
                self.derived().teardrops.clone(),
                rounded_in(&self.derived()),
                self.net_highlight(),
            ),
        };
        BoardScene {
            labels,
            selection: self.pcb.selection().clone(),
            linked,
            unfitted,
            hover: self.pcb.hover(),
            track_edit,
            turn: self.turn_handle(),
            edge: self.pcb.edge(),
            edge_part: self.pcb.edge_part(),
            edge_hover: self.pcb.edge_hover(),
            from_below: self.pcb.seen_from_below(),
            look: self.copper_look(),
            bundle_ratsnest: self.routing.bundles_ratsnest(),
            show_congestion: self.routing.shows_congestion(),
            layers: self.shown_layers(),
            lit: lit.unwrap_or_default(),
            picked_pad: self.pcb.pad(),
            draft_preview: self.draft_preview(),
            draft_layer: self.ink.layer(),
            text_preview: self.board_text_preview(),
            route,
            topo,
            fills,
            pour_look: self.looks.pours().look(updating),
            teardrops,
            expanded,
            expanded_look: super::pours::expanded_look(updating),
            rounded,
            reflowing: self.reflow_ghosts(cx),
            suggested: self.routes_shown(),
            placement_ghost: self.placement_ghost(),
            sketch: self.sketch_shown().to_vec(),
            sketch_brush: self.brush_shown(),
            pour_outline: self.pour_outline_shown(),
            pour_cursor: self.hand.tool().outline().and_then(|line| line.cursor),
            picked_keepout: self.pcb.picked_keepout(),
            stitching: self.stitch_shown().or_else(|| self.via_shown()),
        }
    }

    fn route_scene(&self) -> RouteScene {
        let cursor = self.hand.tool().route_cursor();
        let (points, blocked, pushes) = if self.hand.tool().is_route() {
            let (points, blocked, pushes) = self.route_preview_points();
            (Some(points), blocked, pushes)
        } else {
            (None, None, None)
        };
        RouteScene {
            points,
            layer: self.routing.layer(),
            width: self.route_session_width(),
            cursor,
            blocked,
            guide: cursor.and_then(|cursor| self.route_guide(cursor)),
            pushes,
        }
    }
}

impl CanvasScene {
    pub(super) fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        window.paint_quad(fill(bounds, self.colours.paper));
        let drawing = &self.drawing;
        let from_below = self.board.from_below;
        if let Some(page) = drawing.pages.get(self.page_index) {
            // An endless board covers the whole view: no sheet.
            let endless = self.endless.then(|| {
                let top_left = self.view.model_at(bounds.origin);
                Rect::from_corners(top_left, self.view.model_at(bounds.bottom_right()))
            });
            if endless.is_none() {
                let context = PageContext {
                    sheet: drawing.sheet_size,
                    page,
                    page_index: self.page_index,
                    page_count: drawing.pages.len(),
                    title: drawing.title_block.as_ref(),
                    off_page: &self.off_page,
                    hops: &self.hops,
                    tints: &self.tints,
                    chrome: self.chrome,
                    folded: &self.folded,
                    unfitted: &self.unfitted,
                    values: &self.values,
                    swappable: &self.swappable,
                    changes: &self.changes,
                    colours: &self.colours,
                };
                paint_page(
                    &self.view,
                    &context,
                    &self.junctions,
                    &self.overlay,
                    window,
                    cx,
                );
            }
            if let Some(board) = page.board.as_ref() {
                let better = self.better.as_deref();
                let (board, derived) = better
                    .and_then(|better| Some((better.board()?, &better.derived)))
                    .unwrap_or((board, &self.derived));
                self.board
                    .paint(board, derived, endless, &self.view, window, cx);
            }
        }
        // Arrange's plan, faint, while its settings are open.
        if let Some((on_board, ghosts)) = self.ghosts.as_ref() {
            let page = drawing.pages.get(self.page_index);
            let board = page.and_then(|page| page.board.as_ref());
            let bs =
                board.map(|b| crate::render::BoardToSheet::new(b, from_below, self.board.look));
            if !on_board || bs.is_some() {
                crate::render::paint_ghosts(ghosts, bs, &self.view, &self.colours, window, cx);
            }
        }
        if let Some(part) = self.picked_up.as_ref() {
            library::paint_preview(part, 1, &self.view, &self.colours, window, cx);
        }
    }
}

impl BoardScene {
    fn paint(
        &self,
        board: &ecad_core::Board,
        derived: &Derived,
        endless: Option<Rect>,
        view: &View,
        window: &mut Window,
        cx: &mut App,
    ) {
        let connections = &derived.connections;
        let congestion = self
            .show_congestion
            .then(|| ecad_core::connections::Congestion::new(&connections.list));
        let board_overlay = BoardOverlay {
            selection: &self.selection,
            hover: self.hover,
            edge: self.edge,
            edge_part: self.edge_part,
            edge_hover: self.edge_hover,
            from_below: self.from_below,
            look: self.look,
            route: self
                .route
                .points
                .as_deref()
                .map(|points| crate::render::RoutePreview {
                    points,
                    layer: self.route.layer,
                    width: self.route.width.unwrap_or(board.track_width),
                    cursor: self.route.cursor,
                    blocked: self
                        .route
                        .blocked
                        .as_ref()
                        .map(|(at, why)| (*at, why.as_str())),
                    guide: self.route.guide,
                    pushes: self.route.pushes.as_deref(),
                }),
            topo: self
                .topo
                .as_deref()
                .map(|ghost| crate::render::TopoPreview {
                    triangles: &ghost.triangles,
                    found: ghost.found.as_ref().ok().map(|pair| (&pair.0, &pair.1)),
                    width: self.route.width.unwrap_or(board.track_width),
                    to: ghost.to,
                    note: ghost.note(),
                }),
            reflowing: self.reflowing.as_slice(),
            suggested: self.suggested.as_slice(),
            nudge: self
                .placement_ghost
                .as_ref()
                .map(|(placement, footprint, lines)| crate::render::NudgeGhost {
                    placement,
                    footprint,
                    lines,
                }),
            sketch: self.sketch.as_slice(),
            sketch_brush: self.sketch_brush,
            pours: &self.fills,
            teardrops: &self.teardrops,
            expanded: &self.expanded,
            expanded_look: self.expanded_look,
            rounded: &self.rounded,
            unfitted: &self.unfitted,
            pour_look: self.pour_look,
            stitching: self
                .stitching
                .as_ref()
                .map(|(points, diameter)| (points.as_slice(), *diameter)),
            picked_keepout: self.picked_keepout,
            pour_outline: self.pour_outline.as_ref().map(|(points, closed, handles)| {
                crate::render::PourOutline {
                    points,
                    closed: *closed,
                    handles: *handles,
                    cursor: if *closed { None } else { self.pour_cursor },
                }
            }),
            ratsnest: crate::render::Ratsnest {
                connections,
                bundled: self.bundle_ratsnest,
                congestion: congestion.as_ref(),
            },
            shown: &self.layers,
            pad: self.picked_pad,
            lit_pads: &self.lit.pads,
            lit_copper: &self.lit.copper,
            draft_preview: self.draft_preview.as_ref(),
            draft_layer: self.draft_layer,
            text_preview: self.text_preview.as_ref(),
            linked: &self.linked,
            endless,
            track_edit: self.track_edit,
            turn: self.turn.as_ref(),
        };
        paint_board(
            view,
            board,
            &derived.footprints,
            &self.labels,
            &board_overlay,
            window,
            cx,
        );
    }
}

/// The colour each wire and net label is drawn in, when the drawing colours
/// its nets, as the theme's paper has it.
fn net_tint_colours(
    drawing: &Drawing,
    netlist: &Netlist,
    colours: &SheetColours,
) -> HashMap<ItemRef, Rgba> {
    use crate::settings::canvas::{NET_CLOCK, NET_FAST, NET_GROUND, NET_POWER, RAILS};
    use ecad_core::net_props::BaseClass;
    use ecad_core::net_tints::{net_tints, NetTint};

    net_tints(drawing, netlist, drawing.net_colours)
        .into_iter()
        .map(|(item, tint)| {
            let colour = match tint {
                NetTint::Class(BaseClass::Power) => NET_POWER,
                NetTint::Class(BaseClass::Ground) => NET_GROUND,
                NetTint::Class(BaseClass::Clock) => NET_CLOCK,
                NetTint::Class(BaseClass::HighSpeed) => NET_FAST,
                NetTint::Class(BaseClass::Signal) => return (item, colours.wire),
                NetTint::Rail(n) => RAILS[n % RAILS.len()],
            };
            (item, colours.readable(colour))
        })
        .collect()
}
