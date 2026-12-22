//! Rendering the editor: the canvas, panels and overlays, and the colours
//! nets are tinted with.

use super::*;

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.clear_tab_stops();
        self.save_window_state(window);
        self.update_caret_blink(cx);
        self.sync_board();
        let title = format!("eCad — {}", self.display_name);
        if window.window_title() != title {
            window.set_window_title(&title);
        }
        let vp = window.viewport_size();
        let vw: f32 = vp.width.into();
        let vh: f32 = vp.height.into();
        self.viewport_w = vw;
        self.viewport_h = vh;
        self.sync_workspace();
        self.clamp_palettes();
        self.keep_workspace();

        let sheet = self.drawing.sheet_size;
        self.sheet_h = sheet.1 as f32;
        // What an edit opened with fills the view, once its size is known.
        if let Some(area) = self.zoom_target.take() {
            self.fill_view_with(area);
        }
        if self.fits || self.zoom <= 0.0 {
            let (left, top, right, bottom) = self.sheet_insets();
            let sw = (sheet.0 as f32).max(1.0);
            let sh = (sheet.1 as f32).max(1.0);
            let avail_w = (vw - left - right).max(1.0);
            let avail_h = (vh - top - bottom).max(1.0);
            let zoom = (avail_w / sw).min(avail_h / sh).clamp(MIN_ZOOM, MAX_ZOOM);
            self.zoom = zoom;
            self.ox = left + (avail_w - sw * zoom) / 2.0;
            self.oy = top + (avail_h - sh * zoom) / 2.0;
        }
        self.apply_restore_centre();
        self.note_view();
        self.check_improving();
        self.maybe_schedule_autosave(cx);
        let view = self.view();

        // Control points of selected single-primitive parts.
        let mut handles = Vec::new();
        if !self.wire_mode && self.editing.is_none() {
            if let Some(page) = self.drawing.pages.get(self.page_index) {
                for part in &page.parts {
                    if self.selection.contains(&part.id) && part.items.len() == 1 {
                        handles.extend(part.items[0].control_points());
                    }
                }
            }
        }

        // The wire being drawn.
        let (wire, wire_cursor) = if let Drag::PinWire { way, .. } = &self.drag {
            (Some(way.clone()), way.last().copied())
        } else if self.wire_mode {
            let cursor = self.wire_cursor;
            let mut points = self.pending.clone();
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
        };

        // The in-place text editor box (an on-sheet label, or the find box).
        let edit = self.edit_overlay();

        let drawing = self.drawing.clone();
        let page_index = self.page_index;
        let folded = self.folded_here();
        // The variant chosen: parts it leaves off, and its values.
        let unfitted = ecad_core::variants::unfitted(&drawing);
        let variant_values = ecad_core::variants::values(&drawing);
        let swapped = ecad_core::swaps::shown(&drawing);
        let swappable = ecad_core::swaps::swappable(&drawing, &self.twins());
        let unfitted_placements: HashSet<Uuid> = drawing
            .board_page_index()
            .and_then(|i| drawing.pages[i].board.as_ref())
            .map(|board| {
                board
                    .placements
                    .iter()
                    .filter(|p| unfitted.contains(&p.part))
                    .map(|p| p.id)
                    .collect()
            })
            .unwrap_or_default();

        // Load the board's footprints (once; cached), for painting.
        let mut board_refs: crate::render::PartLabels = HashMap::new();
        if let Some(board) = drawing
            .pages
            .get(page_index)
            .and_then(|page| page.board.as_ref())
        {
            let root = crate::library_location::library_root();
            for placement in &board.placements {
                if let std::collections::hash_map::Entry::Vacant(entry) =
                    self.footprint_cache.entry(placement.footprint.clone())
                {
                    entry.insert(ecad_core::footprints::look_up(
                        &drawing,
                        root.as_deref(),
                        &placement.footprint,
                    ));
                }
            }
        }
        // The netlist, copper and connections, worked out once per change.
        let derived = self.derived();
        let board_selection: HashSet<Uuid> = self.board_selection.clone();
        // A part selected on one side shows selected on the other.
        let placements = self
            .drawing
            .board_page_index()
            .and_then(|i| self.drawing.pages[i].board.as_ref())
            .map(|board| board.placements.clone())
            .unwrap_or_default();
        for placement in &placements {
            if let Some(info) = drawing
                .placement_part(placement)
                .and_then(|part| part.info.as_ref())
            {
                board_refs.insert(placement.part, (info.reference(), info.value.clone()));
            }
        }
        let linked_parts: HashSet<Uuid> = placements
            .iter()
            .filter(|p| self.board_selection.contains(&p.id))
            .map(|p| p.part)
            .collect();
        let linked_placements: HashSet<Uuid> = placements
            .iter()
            .filter(|p| self.selection.contains(&p.part))
            .map(|p| p.id)
            .collect();
        // A picked pad's net, lit on the board and the schematic.
        let lit = self.net_highlight().unwrap_or_default();
        let net_items = lit.items.clone();
        let lit_pads = lit.pads.clone();
        let lit_copper = lit.copper.clone();
        let picked_pad = self.board_pad;
        let draft_preview = self.draft_preview();
        let draft_layer = self.draft_layer;
        let board_hover: Option<Uuid> = self.board_hover;
        let track_edit = self
            .lone_track()
            .map(|track| (track.id, self.picked_piece().map(|piece| piece.index)));
        let outline_selected = self.outline_selected;
        let from_below = self.board_from_below;
        let opaque = self.opaque_layers;
        let bundle_ratsnest = self.bundle_ratsnest;
        let show_congestion = self.show_congestion;
        let board_layers = self.shown_layers();
        let outline_hover = self.outline_hover;
        let route_layer = self.route_layer;
        let route_cursor = if self.routing {
            self.route_cursor
        } else {
            None
        };
        // The route going, bent round other nets' copper or refused with the
        // reason, and a guide to the nearest pad of its net not yet joined.
        let (route_points, route_blocked, route_pushes) = if self.routing {
            let (points, blocked, pushes) = self.route_preview_points();
            (Some(points), blocked, pushes)
        } else {
            (None, None, None)
        };
        let route_guide = route_cursor.and_then(|cursor| self.route_guide(cursor));
        let route_width = self.route_session_width();
        let topo = self.topo_ghost(cx);
        // The pours as last filled, and whether a refill is under way.
        let (pour_fills, pours_updating) = self.pour_fills(cx);
        let teardrops = self.derived().teardrops.clone();
        // Routes a footprint drag carries, laid again where they'd go.
        let reflowing = self.reflow_ghosts(cx);
        // Suggested routes, as ghosts.
        let suggested = self.suggestions_shown();
        // A suggested placement nudge picked to see.
        let placement_ghost = self.placement_ghost();
        // A stroke being sketched to route along.
        let sketch_stroke = self.sketch_shown().to_vec();
        let sketch_brush = self.brush_shown();
        let pour_strength = self.pour_shade.strength(pours_updating);
        let pour_hatched = self.pour_shade == pours::PourShade::Hatched;
        let pour_outline = self.pour_outline_shown();
        let picked_keepout = self.picked_keepout;
        let pour_cursor = self.pour_cursor;
        // Vias to show: stitching suggested, or the Via tool's next one.
        let stitching = self.stitch_shown().or_else(|| self.via_shown());
        // Design Check runs as you work; its marks show while its tab is open.
        let report = self.check_report();
        let checking = self.activity_open(Activity::Check);
        let issue_marks: Vec<(Pt, bool)> = report
            .open
            .iter()
            .filter(|issue| checking && issue.place.page() == page_index)
            .map(|issue| (self.issue_point(&issue.place), issue.is_error()))
            .collect();
        let title = drawing.title_block.clone();
        let hops = match drawing.pages.get(page_index) {
            Some(page) if drawing.hop_overs => ecad_core::hops::hop_paths(page),
            _ => HashMap::new(),
        };
        let chrome = self.library_edit.is_none();
        let endless = self.board_is_endless();
        let page_count = drawing.pages.len();
        let off_page = drawing.off_page_nets();
        let netlist = &derived.netlist;
        let mut tints = net_tint_colours(&drawing, netlist);
        // Comparing: changed parts and nets marked.
        let (changes, changed_nets) = self.change_marks(page_index);
        tints.extend(changed_nets);
        let junctions = netlist
            .junctions
            .get(&page_index)
            .cloned()
            .unwrap_or_default();
        let band = match &self.drag {
            Drag::Band {
                origin, current, ..
            } => Some((*origin, *current)),
            _ => None,
        };
        let picked_up = self.placing_preview();
        // Arrange's plan, or Tidy Sheet's, as ghosts on the sheet.
        let ghosts = self
            .arrange_ghosts()
            .or_else(|| self.tidy_ghosts().map(|ghosts| (false, ghosts)))
            .or_else(|| self.fix_ghosts().map(|ghosts| (false, ghosts)));
        let overlay = Overlay {
            selection: self.selection.clone(),
            hover: self.hover,
            band,
            handles,
            wire,
            wire_cursor,
            wire_bus: self.laying(PrimitiveKind::Bus),
            bus_tip: self
                .hover
                .and_then(|id| self.bus_tip(id).or_else(|| self.value_tip(id))),
            edit,
            issues: issue_marks,
            net: net_items,
            linked: linked_parts,
            pins_lit: self.pin_lit.clone(),
        };

        let toolbar = self.toolbar(cx);
        let tab_bar = self.sheet_tabs(cx);
        let file_changed_bar = self.file_changed_bar(cx);

        let canvas_area = div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w_full()
            .h_full()
            .when(self.placing.is_some(), |area| {
                area.cursor(CursorStyle::DragCopy)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(ev, window, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(ev, window, cx)
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| this.on_mouse_up(cx)),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| this.on_mouse_up(cx)),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                this.on_mouse_move(ev, window, cx)
            }))
            .on_drop(cx.listener(|this, drag: &LibraryDrag, window, cx| {
                this.drop_library_part(drag, window, cx)
            }))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| this.on_scroll(ev, cx)))
            .child(
                canvas(
                    move |_bounds, _window, _cx| (),
                    move |bounds, _state, window, cx| {
                        window.paint_quad(fill(bounds, rgb(palette::WHITE)));
                        if let Some(page) = drawing.pages.get(page_index) {
                            let context = PageContext {
                                sheet,
                                page,
                                page_index,
                                page_count,
                                title: title.as_ref(),
                                off_page: &off_page,
                                hops: &hops,
                                tints: &tints,
                                chrome,
                                folded: &folded,
                                unfitted: &unfitted,
                                values: &variant_values,
                                swapped: &swapped,
                                swappable: &swappable,
                                changes: &changes,
                            };
                            // An endless board covers the whole view: no sheet.
                            let endless = endless.then(|| {
                                let top_left = view.model_at(bounds.origin);
                                Rect::from_corners(top_left, view.model_at(bounds.bottom_right()))
                            });
                            if endless.is_none() {
                                paint_page(&view, &context, &junctions, &overlay, window, cx);
                            }
                            if let Some(board) = page.board.as_ref() {
                                let connections = &derived.connections;
                                let congestion = show_congestion.then(|| {
                                    ecad_core::connections::Congestion::new(&connections.list)
                                });
                                let board_overlay = BoardOverlay {
                                    selection: &board_selection,
                                    hover: board_hover,
                                    outline_selected,
                                    outline_hover,
                                    from_below,
                                    opaque,
                                    route: route_points.as_deref().map(|points| {
                                        crate::render::RoutePreview {
                                            points,
                                            layer: route_layer,
                                            width: route_width.unwrap_or(board.track_width),
                                            cursor: route_cursor,
                                            blocked: route_blocked
                                                .as_ref()
                                                .map(|(at, why)| (*at, why.as_str())),
                                            guide: route_guide,
                                            pushes: route_pushes.as_deref(),
                                        }
                                    }),
                                    topo: topo.as_deref().map(|ghost| crate::render::TopoPreview {
                                        triangles: &ghost.triangles,
                                        found: ghost
                                            .found
                                            .as_ref()
                                            .ok()
                                            .map(|pair| (&pair.0, &pair.1)),
                                        width: route_width.unwrap_or(board.track_width),
                                        to: ghost.to,
                                        note: ghost.note(),
                                    }),
                                    reflowing: reflowing.as_slice(),
                                    suggested: suggested.as_slice(),
                                    nudge: placement_ghost.as_ref().map(
                                        |(placement, footprint, lines)| crate::render::NudgeGhost {
                                            placement,
                                            footprint,
                                            lines,
                                        },
                                    ),
                                    sketch: sketch_stroke.as_slice(),
                                    sketch_brush,
                                    pours: &pour_fills,
                                    teardrops: &teardrops,
                                    unfitted: &unfitted_placements,
                                    pour_strength,
                                    pour_hatched,
                                    stitching: stitching
                                        .as_ref()
                                        .map(|(points, diameter)| (points.as_slice(), *diameter)),
                                    picked_keepout,
                                    pour_outline: pour_outline.as_ref().map(
                                        |(points, closed, handles)| crate::render::PourOutline {
                                            points,
                                            closed: *closed,
                                            handles: *handles,
                                            cursor: if *closed { None } else { pour_cursor },
                                        },
                                    ),
                                    ratsnest: crate::render::Ratsnest {
                                        connections,
                                        bundled: bundle_ratsnest,
                                        congestion: congestion.as_ref(),
                                    },
                                    shown: &board_layers,
                                    pad: picked_pad,
                                    lit_pads: &lit_pads,
                                    lit_copper: &lit_copper,
                                    draft_preview: draft_preview.as_ref(),
                                    draft_layer,
                                    linked: &linked_placements,
                                    endless,
                                    track_edit,
                                };
                                paint_board(
                                    &view,
                                    board,
                                    &derived.footprints,
                                    &board_refs,
                                    &board_overlay,
                                    window,
                                    cx,
                                );
                            }
                        }
                        // Arrange's plan, faint, while its settings are open.
                        if let Some((on_board, ghosts)) = ghosts.as_ref() {
                            let page = drawing.pages.get(page_index);
                            let board = page.and_then(|page| page.board.as_ref());
                            let bs = board.map(|b| crate::render::BoardToSheet::new(b, from_below));
                            if !on_board || bs.is_some() {
                                crate::render::paint_ghosts(ghosts, bs, &view, window, cx);
                            }
                        }
                        if let Some(part) = picked_up.as_ref() {
                            library::paint_preview(part, 1, &view, window, cx);
                        }
                    },
                )
                .size_full(),
            );

        let activity_bar = self.activity_bar(cx);
        let left_panel = self.left_panel(cx);
        let right_panel = self.right_panel(cx);
        let pin_net_names = self.pin_net_suggestions(cx);
        // Floating palettes go over the panels; menus and popups are
        // deferred, so they still draw above.
        let palettes = self.palettes_overlay(cx);
        let mini_toolbar = self.mini_toolbar_overlay(cx);
        let command_palette = self.command_palette_overlay(cx);

        div()
            .size_full()
            .relative()
            .bg(rgb(palette::WHITE))
            .id("ecad-sheet")
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, ev: &KeyDownEvent, window, cx| this.on_key(ev, window, cx)),
            )
            .child(canvas_area)
            .child(pin_net_names)
            .child(toolbar)
            .child(activity_bar)
            .child(left_panel)
            .child(right_panel)
            .child(tab_bar)
            .children(file_changed_bar)
            .child(palettes)
            .children(mini_toolbar)
            .children(command_palette)
    }
}

/// The colour each wire and net label is drawn in, when the drawing colours
/// its nets.
fn net_tint_colours(drawing: &Drawing, netlist: &Netlist) -> HashMap<ItemRef, Rgba> {
    use crate::settings::canvas::{INK, NET_CLOCK, NET_FAST, NET_GROUND, NET_POWER, RAILS};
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
                NetTint::Class(BaseClass::Signal) => INK,
                NetTint::Rail(n) => RAILS[n % RAILS.len()],
            };
            (item, colour)
        })
        .collect()
}
