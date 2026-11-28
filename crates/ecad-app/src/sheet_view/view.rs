use super::*;

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.save_window_state(window);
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
            let left = if self.show_library {
                LIBRARY_WIDTH
            } else {
                24.0
            };
            let right = if self.show_right {
                INSPECTOR_WIDTH
            } else {
                24.0
            };
            let top = 92.0;
            let bottom = 44.0;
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
            EditTarget::Item { part, item } => {
                let page = self.drawing.pages.get(self.page_index)?;
                let part = page.parts.iter().find(|p| p.id == *part)?;
                let item = part.items.get(*item)?;
                let b = item.bounds();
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
                    text: state.buffer.clone(),
                    size_px: (5.0 * view.zoom).max(10.0),
                })
            }
            EditTarget::Field { .. } => None,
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
                    text: state.buffer.clone(),
                    size_px: (6.0 * view.zoom).max(11.0),
                })
            }
            EditTarget::Find => {
                let w = 320.0f32;
                Some(EditOverlay {
                    x: (self.viewport_w - w) / 2.0,
                    y: 96.0,
                    w,
                    h: 26.0,
                    text: state.buffer.clone(),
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
            let root = default_library_root();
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

        let toolbar = div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w_full()
            .h(px(44.0))
            .bg(rgb(0xf2f2f2))
            .border_1()
            .border_color(rgb(0xcccccc))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(icon_button(
                cx,
                Icon::Select,
                !self.wire_mode && !self.pan_mode,
                |this, cx| {
                    this.pan_mode = false;
                    this.set_wire_mode(false, cx)
                },
            ))
            .child(icon_button(cx, Icon::Wire, self.wire_mode, |this, cx| {
                this.pan_mode = false;
                this.set_wire_mode(true, cx)
            }))
            .child(icon_button(cx, Icon::Pan, self.pan_mode, |this, cx| {
                this.pan_mode = true;
                this.set_wire_mode(false, cx)
            }))
            .child(div().w(px(1.0)).h(px(22.0)).bg(rgb(0xcccccc)))
            .child(icon_button(cx, Icon::ZoomOut, false, |this, cx| {
                this.zoom_by(1.0 / 1.2);
                cx.notify();
            }))
            .child(icon_button(cx, Icon::ZoomIn, false, |this, cx| {
                this.zoom_by(1.2);
                cx.notify();
            }))
            .child(icon_button(cx, Icon::Fit, false, |this, cx| {
                this.fits = true;
                cx.notify();
            }));

        let mut style_bar_children = div().flex().items_center().gap(px(6.0));

        // Place tools.
        for kind in PrimitiveKind::ALL {
            if kind == PrimitiveKind::Wire {
                continue;
            }
            let k = kind;
            style_bar_children = style_bar_children.child(icon_button(
                cx,
                Icon::for_kind(kind),
                false,
                move |this, cx| this.place(k, cx),
            ));
        }
        style_bar_children =
            style_bar_children.child(div().w(px(1.0)).h(px(22.0)).bg(rgb(0xcccccc)));

        // Line widths.
        for width in [0.25f64, 0.5, 1.0, 2.0] {
            let active = (self.ink_width - width).abs() < 1e-9;
            let label = if (width - 1.0).abs() < 1e-9 {
                "1".to_string()
            } else {
                format!("{width}")
            };
            style_bar_children =
                style_bar_children.child(tool_button(cx, &label, active, move |this, cx| {
                    this.set_ink_width(width, cx)
                }));
        }
        style_bar_children =
            style_bar_children.child(div().w(px(1.0)).h(px(22.0)).bg(rgb(0xcccccc)));

        // Colours.
        let palette = [
            RGBA::INK,
            RGBA::new(0.85, 0.20, 0.20, 1.0),
            RGBA::new(0.20, 0.60, 0.30, 1.0),
            RGBA::new(0.20, 0.40, 0.85, 1.0),
            RGBA::new(0.95, 0.55, 0.10, 1.0),
            RGBA::new(0.65, 0.35, 0.75, 1.0),
        ];
        for color in palette {
            let active = self.ink_color == color;
            style_bar_children =
                style_bar_children.child(swatch_button(cx, color, active, move |this, cx| {
                    this.set_ink_color(color, cx)
                }));
        }

        style_bar_children =
            style_bar_children.child(div().w(px(1.0)).h(px(22.0)).bg(rgb(0xcccccc)));
        let library_active = self.show_library;
        style_bar_children = style_bar_children.child(icon_button(
            cx,
            Icon::Library,
            library_active,
            |this, cx| {
                this.show_library = !this.show_library;
                this.fits = true;
                cx.notify();
            },
        ));
        let details_active = self.show_right && self.right_tab == RightTab::Details;
        style_bar_children = style_bar_children.child(icon_button(
            cx,
            Icon::Details,
            details_active,
            |this, cx| {
                if this.show_right && this.right_tab == RightTab::Details {
                    this.show_right = false;
                } else {
                    this.show_right = true;
                    this.right_tab = RightTab::Details;
                }
                this.fits = true;
                cx.notify();
            },
        ));
        let check_active = self.show_right && self.right_tab == RightTab::Check;
        style_bar_children =
            style_bar_children.child(icon_button(cx, Icon::Check, check_active, |this, cx| {
                if this.show_right && this.right_tab == RightTab::Check {
                    this.show_right = false;
                } else {
                    this.show_right = true;
                    this.right_tab = RightTab::Check;
                }
                this.fits = true;
                cx.notify();
            }));
        let title_active = self.show_right && self.right_tab == RightTab::Title;
        style_bar_children =
            style_bar_children.child(icon_button(cx, Icon::Title, title_active, |this, cx| {
                if this.show_right && this.right_tab == RightTab::Title {
                    this.show_right = false;
                } else {
                    this.show_right = true;
                    this.right_tab = RightTab::Title;
                }
                this.fits = true;
                cx.notify();
            }));

        let board_active = self.show_right && self.right_tab == RightTab::Board;
        style_bar_children =
            style_bar_children.child(icon_button(cx, Icon::Board, board_active, |this, cx| {
                if this.show_right && this.right_tab == RightTab::Board {
                    this.show_right = false;
                } else {
                    this.show_right = true;
                    this.right_tab = RightTab::Board;
                }
                this.fits = true;
                cx.notify();
            }));

        let style_bar = div()
            .absolute()
            .top(px(44.0))
            .left(px(0.0))
            .w_full()
            .h(px(40.0))
            .bg(rgb(0xf7f7f7))
            .border_1()
            .border_color(rgb(0xcccccc))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(style_bar_children);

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
                            paint_page(
                                &view,
                                sheet,
                                page,
                                page_index,
                                page_count,
                                title.as_ref(),
                                &display_name,
                                &junctions,
                                &overlay,
                                window,
                                cx,
                            );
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
            .child(style_bar)
            .child(library_panel)
            .child(inspector_panel)
            .child(check_panel)
            .child(title_panel)
            .child(board_panel)
            .child(tab_bar)
            .child(pin_dialog)
    }
}
