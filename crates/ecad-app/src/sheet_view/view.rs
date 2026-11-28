use super::*;

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.save_window_state(window);
        self.update_caret_blink(cx);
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
        let view = View {
            zoom: self.zoom,
            ox: self.ox,
            oy: self.oy,
            sheet_h: self.sheet_h,
        };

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
        let edit = self.editing.as_ref().and_then(|state| match &state.target {
            EditTarget::Item { part, item } | EditTarget::PinNumber { part, item } => {
                let page = self.drawing.pages.get(self.page_index)?;
                let part = page.parts.iter().find(|p| p.id == *part)?;
                let item = part.items.get(*item)?;
                // A pin's box goes over the name or the number being edited.
                let number = matches!(state.target, EditTarget::PinNumber { .. });
                let b = match item.pin_label_boxes() {
                    Some((number_box, _)) if number => number_box,
                    Some((_, name_box)) => name_box,
                    None => item.bounds(),
                };
                let top_left = view.sp(Pt::new(b.x, b.max_y()));
                let x: f32 = top_left.x.into();
                let y: f32 = top_left.y.into();
                let w = view.len(b.w).max(60.0) + 10.0;
                let h = view.len(b.h).max(16.0) + 6.0;
                Some(EditOverlay {
                    x,
                    y,
                    w,
                    h,
                    text: state.buffer.text().to_string(),
                    caret: state.buffer.split().0.len(),
                    caret_on: self.caret_on,
                    size_px: (5.0 * view.zoom).max(10.0),
                })
            }
            EditTarget::Field { .. } | EditTarget::Shape { .. } => None,
            EditTarget::BoardField(_) | EditTarget::PlacementField { .. } => None,
            EditTarget::TitleField(field) => {
                let r = title_cell(sheet, (*field).cell());
                let top_left = view.sp(Pt::new(r.x, r.max_y()));
                let x: f32 = top_left.x.into();
                let y: f32 = top_left.y.into();
                let w = view.len(r.w).max(60.0);
                let h = view.len(r.h).max(16.0);
                Some(EditOverlay {
                    x,
                    y,
                    w,
                    h,
                    text: state.buffer.text().to_string(),
                    caret: state.buffer.split().0.len(),
                    caret_on: self.caret_on,
                    size_px: (6.0 * view.zoom).max(11.0),
                })
            }
            EditTarget::Find => {
                let w = 320.0f32;
                Some(EditOverlay {
                    x: (self.viewport_w - w) / 2.0,
                    y: TOOLBAR_HEIGHT + 12.0,
                    w,
                    h: 26.0,
                    text: state.buffer.text().to_string(),
                    caret: state.buffer.split().0.len(),
                    caret_on: self.caret_on,
                    size_px: 14.0,
                })
            }
        });

        let drawing = self.drawing.clone();
        let page_index = self.page_index;

        // Resolve the board's footprints once (cached), for painting.
        let mut board_footprints: HashMap<String, Footprint> = HashMap::new();
        let mut board_refs: HashMap<Uuid, String> = HashMap::new();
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
        for part in drawing.board_parts() {
            if let Some(info) = part.info.as_ref() {
                board_refs.insert(part.id, info.reference());
            }
        }
        let board_selection: HashSet<Uuid> = self.board_selection.clone();
        let board_hover: Option<Uuid> = self.board_hover;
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
                let problems = copper.problems(board, |n| {
                    netlist
                        .nets
                        .get(n)
                        .map(|net| net.name.clone())
                        .unwrap_or_default()
                });
                for problem in problems {
                    let point = Pt::new(
                        board.origin.x + problem.at.x * board.scale,
                        board.origin.y + problem.at.y * board.scale,
                    );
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
        let display_name = self.display_name.clone();
        let title = drawing.title_block.clone();
        let page_count = drawing.pages.len();
        let off_page = drawing.off_page_nets();
        let junctions = Netlist::new(drawing.as_ref())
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
        let ghost = self.placing_ghost();
        let overlay = Overlay {
            selection: self.selection.clone(),
            hover: self.hover,
            band,
            handles,
            wire,
            wire_cursor,
            edit,
            issues: issue_marks,
        };

        let idle_bg = rgb(0xffffff);
        let active_bg = rgb(0xd6e4ff);
        let button_border = rgb(0x9a9a9a);

        let toolbar = self.toolbar(cx);
        let inspector_tabs = self.inspector_tabs(cx);

        let mut tabs: Vec<AnyElement> = Vec::new();
        for (i, page) in self.drawing.pages.iter().enumerate() {
            let active = i == self.page_index;
            let bg = if active { active_bg } else { idle_bg };
            let name = page.name.clone();
            let tab = div()
                .px(px(10.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(button_border)
                .bg(bg)
                .child(name)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.set_page(i, cx)
                    }),
                );
            tabs.push(tab.into_any_element());
        }
        let tab_bar = div()
            .absolute()
            .bottom(px(0.0))
            .left(px(0.0))
            .w_full()
            .h(px(34.0))
            .bg(rgb(0xf2f2f2))
            .border_1()
            .border_color(rgb(0xcccccc))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .children(tabs);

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
            .on_mouse_move(
                cx.listener(|this, ev: &MouseMoveEvent, _window, cx| this.on_mouse_move(ev, cx)),
            )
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
                        window.paint_quad(fill(bounds, rgb(0xffffff)));
                        if let Some(page) = drawing.pages.get(page_index) {
                            let context = PageContext {
                                sheet,
                                page,
                                page_index,
                                page_count,
                                title: title.as_ref(),
                                display_name: &display_name,
                                off_page: &off_page,
                            };
                            paint_page(&view, &context, &junctions, &overlay, window, cx);
                            placing::paint_ghost(ghost.as_ref(), &view, window, cx);
                            if let Some(board) = page.board.as_ref() {
                                let copper =
                                    ecad_core::BoardCopper::new(&drawing, &board_footprints);
                                let ratsnest = copper.unrouted();
                                let board_overlay = BoardOverlay {
                                    selection: &board_selection,
                                    hover: board_hover,
                                    route: route_points.as_deref(),
                                    route_layer,
                                    route_cursor,
                                    ratsnest: &ratsnest,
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
                    },
                )
                .size_full(),
            );

        let library_panel = self.library_panel(cx);
        let inspector_panel = self.inspector_panel(cx);
        let check_panel = self.check_panel(cx, &check_issues);
        let title_panel = self.title_panel(cx);
        let board_panel = self.board_panel(cx);
        let pin_dialog = self.pin_dialog(cx);

        div()
            .size_full()
            .relative()
            .bg(rgb(0xffffff))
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
            .child(title_panel)
            .child(board_panel)
            .child(inspector_tabs)
            .child(tab_bar)
            .child(pin_dialog)
    }
}
