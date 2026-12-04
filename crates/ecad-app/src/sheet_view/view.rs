use super::*;

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        self.sync_view_state();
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
        let (wire, wire_cursor) = if self.wire_mode {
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

        // Resolve the board's footprints once (cached), for painting.
        let mut board_footprints: HashMap<String, Footprint> = HashMap::new();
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
                    let found = root
                        .as_ref()
                        .and_then(|root| ecad_core::footprints::find(root, &placement.footprint));
                    entry.insert(found);
                }
                if let Some(Some(footprint)) = self.footprint_cache.get(&placement.footprint) {
                    board_footprints.insert(placement.footprint.clone(), footprint.clone());
                }
            }
        }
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
        let route_points: Option<Vec<Pt>> = if self.routing {
            let mut pts = self.route_pending.clone();
            if let Some(cursor) = self.route_cursor {
                match pts.last().copied() {
                    Some(last) if last.distance(cursor) > 1e-6 => {
                        pts.extend(route45(last, cursor));
                    }
                    None => pts.push(cursor),
                    _ => {}
                }
            }
            Some(pts)
        } else {
            None
        };
        let mut check_issues: Vec<DesignIssue> =
            if self.show_right && self.right_tab == RightTab::Check {
                DesignCheck::run(self.drawing.as_ref())
            } else {
                Vec::new()
            };
        if self.show_right && self.right_tab == RightTab::Check {
            if let Some(board) = drawing.pages.get(page_index).and_then(|p| p.board.as_ref()) {
                let copper = ecad_core::BoardCopper::new(drawing.as_ref(), &board_footprints);
                let netlist = Netlist::new(drawing.as_ref());
                let limits = ecad_core::rules::NetLimits::new(drawing.as_ref(), &netlist, board);
                let mut problems = copper.problems(board, &limits, |n| {
                    netlist
                        .nets
                        .get(n)
                        .map(|net| net.name.clone())
                        .unwrap_or_default()
                });
                problems.extend(ecad_core::footprint_check::missing_footprints(
                    board,
                    &board_footprints,
                    |part| {
                        board_refs
                            .get(&part)
                            .map(|(reference, _)| reference.clone())
                            .unwrap_or_default()
                    },
                ));
                problems.extend(ecad_core::courtyard::overlaps(
                    board,
                    &board_footprints,
                    |part| {
                        board_refs
                            .get(&part)
                            .map(|(reference, _)| reference.clone())
                            .unwrap_or_default()
                    },
                ));
                for problem in problems {
                    let point =
                        crate::render::board_to_sheet(board, self.board_from_below, problem.at);
                    check_issues.push(DesignIssue {
                        severity: if problem.error {
                            Severity::Error
                        } else {
                            Severity::Warning
                        },
                        message: problem.message,
                        page: page_index,
                        point,
                        part: None,
                    });
                }
            }
        }
        let issue_marks: Vec<(Pt, bool)> = check_issues
            .iter()
            .filter(|issue| issue.page == page_index)
            .map(|issue| (issue.point, issue.severity == Severity::Error))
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
        let netlist = Netlist::new(drawing.as_ref());
        let tints = net_tint_colours(&drawing, &netlist);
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
        let ghosts = self.arrange_ghosts();
        let overlay = Overlay {
            selection: self.selection.clone(),
            hover: self.hover,
            band,
            handles,
            wire,
            wire_cursor,
            edit,
            issues: issue_marks,
            net: net_items,
            linked: linked_parts,
        };

        let toolbar = self.toolbar(cx);
        let tab_bar = self.sheet_tabs(cx);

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
            .on_scroll_wheel(
                cx.listener(|this, ev: &ScrollWheelEvent, _window, cx| this.on_scroll(ev, cx)),
            )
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
                                let copper =
                                    ecad_core::BoardCopper::new(&drawing, &board_footprints);
                                let connections = ecad_core::connections::Connections::new(&copper);
                                let congestion = show_congestion.then(|| {
                                    ecad_core::connections::Congestion::new(&connections.list)
                                });
                                let board_overlay = BoardOverlay {
                                    selection: &board_selection,
                                    hover: board_hover,
                                    outline_selected,
                                    outline_hover,
                                    from_below,
                                    route: route_points.as_deref(),
                                    route_layer,
                                    route_cursor,
                                    ratsnest: crate::render::Ratsnest {
                                        connections: &connections,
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
                                    &board_footprints,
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

        let library_panel = self.library_panel(cx);
        let inspector_panel = self.inspector_panel(cx);
        let check_panel = self.check_panel(cx, &check_issues);
        let board_panel = self.board_panel(cx);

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
            .child(toolbar)
            .child(library_panel)
            .child(inspector_panel)
            .child(check_panel)
            .child(board_panel)
            .child(tab_bar)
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
