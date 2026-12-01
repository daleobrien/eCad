use super::help::{field_label_help, part_field_help};
use super::segmented::{chooser, toggles, Choice};
use super::*;

/// The width of the labels before the fields in the details panels: room for
/// "Manufacturer" on one line.
const FIELD_LABEL_WIDTH: f32 = 96.0;

/// A field's label in a details panel, on one line, cut short with an
/// ellipsis if it is too long for its column.
pub(crate) fn field_label(label: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .w(px(FIELD_LABEL_WIDTH))
        .text_sm()
        .truncate()
        .child(label.into())
}

impl SheetView {
    /// Open the inspector (if it is closed) on `tab`. The sheet keeps its
    /// zoom and position rather than refitting, so nothing jumps.
    pub(crate) fn show_inspector_tab(&mut self, tab: RightTab) {
        self.show_right = true;
        self.right_tab = tab;
    }

    /// What the inspector shows after a click: the PCB's details when the
    /// click was on the board, otherwise the details of the selection.
    pub(crate) fn clicked_tab(&self) -> RightTab {
        if self.in_pcb {
            RightTab::Board
        } else {
            RightTab::Details
        }
    }

    pub(crate) fn inspector_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_right || self.right_tab != RightTab::Details {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let mut content = div().flex().flex_col().gap(px(3.0)).p(px(8.0));
        let mut selected: Vec<Uuid> = self.selection.iter().copied().collect();
        // Editing a library part or footprint never shows the sheet: a part's
        // own details stand in for it, and a footprint's summary.
        if selected.is_empty() {
            selected.extend(self.edited_part());
        }
        let footprint = if selected.is_empty() {
            self.footprint_edit_details()
        } else {
            None
        };
        if let Some(footprint) = footprint {
            content = content.child(footprint);
        } else if selected.is_empty() {
            content = content
                .child(div().font_weight(FontWeight::BOLD).child("Sheet Details"))
                .child(self.sheet_details(cx));
        } else {
            content = content.child(div().font_weight(FontWeight::BOLD).child("Part Details"));
        }
        if selected.is_empty() {
            // The sheet's or the footprint's details, shown above.
        } else if selected.len() != 1 {
            content = content.child(self.parts_details(cx));
        } else if let Some(part) = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == selected[0]))
        {
            let id = part.id;
            if let Some(info) = part.info.clone() {
                content = content.child(div().text_sm().child(info.reference()));

                let rows: [(&str, InspectorField, String); 8] = [
                    ("Prefix", InspectorField::Prefix, info.prefix.clone()),
                    (
                        "Index",
                        InspectorField::Index,
                        info.index.map(|n| n.to_string()).unwrap_or_default(),
                    ),
                    ("Name", InspectorField::Name, info.name.clone()),
                    ("Value", InspectorField::Value, info.value.clone()),
                    (
                        "Footprint",
                        InspectorField::Footprint,
                        info.footprint.clone(),
                    ),
                    (
                        "Manufacturer",
                        InspectorField::Manufacturer,
                        info.manufacturer.clone(),
                    ),
                    (
                        "Description",
                        InspectorField::Description,
                        info.description.clone(),
                    ),
                    (
                        "Datasheet",
                        InspectorField::Datasheet,
                        info.datasheet.clone(),
                    ),
                ];
                for (label, field, value) in rows {
                    // The footprint is picked from the library's.
                    if field == InspectorField::Footprint {
                        content = content.child(self.footprint_row(id, &value, cx));
                        continue;
                    }
                    let editing_buffer = match &self.editing {
                        Some(state) => match &state.target {
                            EditTarget::Field { part, field: f } if *part == id && *f == field => {
                                Some(state.buffer.clone())
                            }
                            _ => None,
                        },
                        None => None,
                    };
                    let editing = editing_buffer.is_some();
                    let spot = FieldSpot::default();
                    let shown = edit_text(editing_buffer.as_ref(), value, self.caret_on, &spot);
                    let bg = if editing {
                        rgb(0xd6e4ff)
                    } else {
                        rgb(0xffffff)
                    };
                    let row = div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(field_label_help(label, part_field_help(field)))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .px(px(4.0))
                                .py(px(2.0))
                                .border_1()
                                .border_color(rgb(0xcccccc))
                                .bg(bg)
                                .relative()
                                .text_size(px(FIELD_FONT))
                                .child(shown)
                                .child(spot.tracker()),
                        )
                        .on_mouse_move({
                            let spot = spot.clone();
                            cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                                this.drag_field(
                                    EditTarget::Field { part: id, field },
                                    &spot,
                                    ev,
                                    window,
                                    cx,
                                )
                            })
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.click_field(
                                    EditTarget::Field { part: id, field },
                                    &spot,
                                    ev,
                                    window,
                                    cx,
                                    |this, cx| this.start_field_edit(id, field, cx),
                                )
                            }),
                        );
                    content = content.child(row);
                }

                content = content.child(
                    div()
                        .mt(px(4.0))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child("Labels"),
                );
                let labels = LabelField::ALL
                    .into_iter()
                    .map(|field| (Choice::text(field.title(), field), part.shows_label(field)))
                    .collect();
                content = content.child(toggles(cx, "labels", labels, move |this, field, cx| {
                    this.toggle_label(id, field, cx)
                }));
                if part.has_pins() {
                    let shown = part.shows_pin_names();
                    let names = vec![Choice::text("Shown", true), Choice::text("Hidden", false)];
                    content = content.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(field_label("Pin names"))
                            .child(chooser(
                                cx,
                                "pin-names",
                                names,
                                shown,
                                move |this, show, cx| {
                                    if show != shown {
                                        this.toggle_pin_names(id, cx);
                                    }
                                },
                            )),
                    );
                }

                if let Some(table) = self.pin_table(id, part, cx) {
                    content = content.child(table);
                }
            } else if part.items.len() == 1 {
                let item = part.items[0].clone();
                content = content.child(self.shape_details(id, &item, cx));
            } else {
                content = content.child(self.group_details(id, part, cx));
            }
        } else {
            content = content.child(div().text_sm().child("(missing)"));
        }

        div()
            .id("ecad-inspector")
            .absolute()
            .top(px(INSPECTOR_TOP))
            .bottom(px(34.0))
            .right(px(0.0))
            .w(px(280.0))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(0xcccccc))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(content)
            .into_any_element()
    }

    pub(crate) fn check_panel(
        &mut self,
        cx: &mut Context<Self>,
        issues: &[DesignIssue],
    ) -> AnyElement {
        if !self.show_right || self.right_tab != RightTab::Check {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let errors = issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .count();
        let warnings = issues.len() - errors;
        let mut content = div().flex().flex_col().gap(px(3.0)).p(px(8.0));
        content = content.child(div().font_weight(FontWeight::BOLD).child("Check Design"));
        let summary = if issues.is_empty() {
            "No problems found".to_string()
        } else {
            format!("{errors} error(s), {warnings} warning(s)")
        };
        content = content.child(div().text_sm().child(summary));
        for issue in issues {
            let color = if issue.severity == Severity::Error {
                rgb(0xcc3333)
            } else {
                rgb(0xe08a1a)
            };
            let page = issue.page;
            let point = issue.point;
            let part = issue.part;
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(2.0))
                    .py(px(1.0))
                    .child(div().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(color))
                    .child(div().flex_1().text_sm().child(issue.message.clone()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            this.reveal(page, point, part, cx)
                        }),
                    ),
            );
        }
        div()
            .id("ecad-check")
            .absolute()
            .top(px(INSPECTOR_TOP))
            .bottom(px(34.0))
            .right(px(0.0))
            .w(px(INSPECTOR_WIDTH))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(0xcccccc))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(content)
            .into_any_element()
    }

    pub(crate) fn board_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_right || self.right_tab != RightTab::Board {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let mut content = div().flex().flex_col().gap(px(3.0)).p(px(8.0));

        let Some(board) = self.board_ref().cloned() else {
            content = content
                .child(div().font_weight(FontWeight::BOLD).child("Board"))
                .child(div().text_sm().child("No PCB on this page."));
            return div()
                .id("ecad-board")
                .absolute()
                .top(px(INSPECTOR_TOP))
                .bottom(px(34.0))
                .right(px(0.0))
                .w(px(INSPECTOR_WIDTH))
                .bg(rgb(0xfafafa))
                .border_1()
                .border_color(rgb(0xcccccc))
                .overflow_y_scroll()
                .on_mouse_down(MouseButton::Left, |_e, _w, _c| {})
                .child(content)
                .into_any_element();
        };

        // Something on the board selected shows just its details; the board's
        // own settings show when the board itself is clicked.
        let picked = self.board_selection.len();
        if let Some(tool) = self.draft_tool_details(cx) {
            content = content.child(tool);
        }
        if picked == 0 {
            // A footprint being edited has no board settings to change.
            content = match self.footprint_edit_details() {
                Some(footprint) => content.child(footprint),
                None => content
                    .child(div().font_weight(FontWeight::BOLD).child("Board"))
                    .child(self.board_settings(&board, cx)),
            };
        } else if picked > 1 {
            // Several footprints get details of their own; tracks and vias
            // just a count.
            content = match self.placements_details(cx) {
                Some(details) => content.child(details),
                None => content.child(div().text_sm().child(format!("{picked} selected"))),
            };
        }

        let selected: Vec<Uuid> = self
            .board_selection
            .iter()
            .copied()
            .filter(|id| board.placements.iter().any(|p| p.id == *id))
            .collect();
        if selected.len() == 1 {
            let id = selected[0];
            if let Some(placement) = board.placements.iter().find(|p| p.id == id) {
                let reference = self
                    .drawing
                    .board_parts()
                    .into_iter()
                    .find(|part| part.id == placement.part)
                    .and_then(|part| part.info.as_ref().map(|info| info.reference()))
                    .unwrap_or_default();
                content = content.child(
                    div()
                        .mt(px(6.0))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(format!("Placement {reference}")),
                );
                let bottom = placement.is_bottom();
                let sides = vec![Choice::text("Top", false), Choice::text("Bottom", true)];
                let side = chooser(
                    cx,
                    "placement-side",
                    sides,
                    bottom,
                    move |this, bottom, cx| this.set_placement_side(id, bottom, cx),
                );
                content = content.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().w(px(90.0)).text_sm().child("Side"))
                        .child(side),
                );
                content =
                    content.child(self.footprint_row(placement.part, &placement.footprint, cx));
                let lit = self.net_highlight();
                if let Some(pad) = self.pad_details(lit.as_ref()) {
                    content = content.child(pad);
                }

                let pfields = [
                    (
                        PlacementField::Rotation,
                        format!("{:.1}", placement.rotation.to_degrees().rem_euclid(360.0)),
                    ),
                    (PlacementField::X, format!("{:.3}", placement.offset.x)),
                    (PlacementField::Y, format!("{:.3}", placement.offset.y)),
                ];
                for (field, value) in pfields {
                    let editing_buffer = match &self.editing {
                        Some(state) => match &state.target {
                            EditTarget::PlacementField { id: fid, field: f }
                                if *fid == id && *f == field =>
                            {
                                Some(state.buffer.clone())
                            }
                            _ => None,
                        },
                        None => None,
                    };
                    let editing = editing_buffer.is_some();
                    let spot = FieldSpot::default();
                    let shown = edit_text(editing_buffer.as_ref(), value, self.caret_on, &spot);
                    let bg = if editing {
                        rgb(0xd6e4ff)
                    } else {
                        rgb(0xffffff)
                    };
                    content = content.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().w(px(90.0)).text_sm().child(field.label()))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .px(px(4.0))
                                    .py(px(2.0))
                                    .border_1()
                                    .border_color(rgb(0xcccccc))
                                    .bg(bg)
                                    .relative()
                                    .text_size(px(FIELD_FONT))
                                    .child(shown)
                                    .child(spot.tracker()),
                            )
                            .on_mouse_move({
                                let spot = spot.clone();
                                cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                                    this.drag_field(
                                        EditTarget::PlacementField { id, field },
                                        &spot,
                                        ev,
                                        window,
                                        cx,
                                    )
                                })
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    this.click_field(
                                        EditTarget::PlacementField { id, field },
                                        &spot,
                                        ev,
                                        window,
                                        cx,
                                        |this, cx| this.start_placement_field_edit(id, field, cx),
                                    )
                                }),
                            ),
                    );
                }
            }
        }

        if let Some(section) = self.copper_details(&board, cx) {
            content = content.child(section);
        }
        if let Some(section) = self.draft_details(&board, cx) {
            content = content.child(section);
        }
        if let Some(line) = self.drafts_hint() {
            content = content.child(line);
        }

        div()
            .id("ecad-board")
            .absolute()
            .top(px(INSPECTOR_TOP))
            .bottom(px(34.0))
            .right(px(0.0))
            .w(px(INSPECTOR_WIDTH))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(0xcccccc))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_e, _w, _c| {})
            .child(content)
            .into_any_element()
    }

    /// The board's own settings: scale, size, copper layers and its make-up.
    fn board_settings(&self, board: &ecad_core::Board, cx: &mut Context<Self>) -> Div {
        let mut content = div().flex().flex_col().gap(px(3.0));
        let bounds = board.outline_bounds();
        let fields = [
            (BoardField::Scale, format!("{}", board.scale)),
            (BoardField::Width, format!("{}", bounds.w)),
            (BoardField::Height, format!("{}", bounds.h)),
        ];
        for (field, value) in fields {
            let editing_buffer = match &self.editing {
                Some(state) => match &state.target {
                    EditTarget::BoardField(f) if *f == field => Some(state.buffer.clone()),
                    _ => None,
                },
                None => None,
            };
            let editing = editing_buffer.is_some();
            let spot = FieldSpot::default();
            let shown = edit_text(editing_buffer.as_ref(), value, self.caret_on, &spot);
            let bg = if editing {
                rgb(0xd6e4ff)
            } else {
                rgb(0xffffff)
            };
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(90.0)).text_sm().child(field.label()))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .px(px(4.0))
                            .py(px(2.0))
                            .border_1()
                            .border_color(rgb(0xcccccc))
                            .bg(bg)
                            .relative()
                            .text_size(px(FIELD_FONT))
                            .child(shown)
                            .child(spot.tracker()),
                    )
                    .on_mouse_move({
                        let spot = spot.clone();
                        cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                            this.drag_field(EditTarget::BoardField(field), &spot, ev, window, cx)
                        })
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.click_field(
                                EditTarget::BoardField(field),
                                &spot,
                                ev,
                                window,
                                cx,
                                |this, cx| this.start_board_field_edit(field, cx),
                            )
                        }),
                    ),
            );
        }

        content = content.child(self.layers_row(board, cx));
        content = content.child(self.placing_row(board, cx));
        for (label, value) in [
            ("Thickness", format!("{:.2} mm", board.thickness)),
            ("Copper", board.copper_weight.clone()),
            ("Mask", board.mask_colour.clone()),
            ("Finish", board.finish.clone()),
            ("Footprints", format!("{}", board.placements.len())),
            ("Tracks", format!("{}", board.tracks.len())),
            ("Vias", format!("{}", board.vias.len())),
        ] {
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(90.0)).text_sm().child(label))
                    .child(div().flex_1().text_sm().child(value)),
            );
        }
        content
    }
}
