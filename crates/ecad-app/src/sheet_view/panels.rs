use super::segmented::{chooser, Choice};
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

    /// Whether `selected` is one part with details, whose reference and
    /// value head the panel in place of "Part Details".
    fn titled_by_part(&self, selected: &[Uuid]) -> bool {
        let [one] = selected else {
            return false;
        };
        self.drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == *one))
            .is_some_and(|part| part.info.is_some())
    }

    pub(crate) fn inspector_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_right || self.right_tab != RightTab::Details {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let mut content = div().flex().flex_col().gap(px(3.0)).p(px(8.0));
        // Annotate's preview stands in for the details while it's open.
        if let Some(annotate) = self.annotate_card(cx) {
            return inspector_frame(content.child(annotate));
        }
        // And Tidy Sheet's.
        if let Some(tidy) = self.tidy_card(cx) {
            return inspector_frame(content.child(tidy));
        }
        // And Find and Replace's.
        if let Some(replace) = self.replace_card(cx) {
            return inspector_frame(content.child(replace));
        }
        // And a new part's from a pin table.
        if let Some(pins) = self.pin_table_card(cx) {
            return inspector_frame(content.child(pins));
        }
        // The history timeline, while open.
        if let Some(history) = self.timeline_card(cx) {
            content = content.child(history);
        }
        // Comparing with another version: the changes first.
        if let Some(changes) = self.compare_card(cx) {
            content = content.child(changes);
        }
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
        let footprint_shown = footprint.as_ref().map(|_| ());
        if let Some(footprint) = footprint {
            content = content.child(footprint);
        } else if selected.is_empty() {
            content = content
                .child(div().font_weight(FontWeight::BOLD).child("Sheet Details"))
                .child(self.sheet_details(cx));
        } else if !self.titled_by_part(&selected) {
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
            if let Some(info) = part.info.as_ref() {
                content = content.child(self.part_details(part, info, cx));
            } else if part.items.len() == 1 {
                let item = part.items[0].clone();
                // A wire or label shows its net first.
                if matches!(item.kind, PrimitiveKind::Wire | PrimitiveKind::NetLabel) {
                    if let Some(net) = self.net_card(id, cx) {
                        content = content.child(net);
                    }
                }
                content = content.child(self.shape_details(id, &item, cx));
            } else {
                content = content.child(self.group_details(id, part, cx));
            }
        } else {
            content = content.child(div().text_sm().child("(missing)"));
        }
        if !selected.is_empty() {
            if let Some(block) = self.block_card(cx) {
                content = content.child(block);
            }
        }
        // Variants: the sheet's, or the picked part's in the one chosen.
        if self.edited_part().is_none() && footprint_shown.is_none() {
            if selected.is_empty() {
                content = content.child(self.variants_card(cx));
                if let Some(card) = self.swapped_card(cx) {
                    content = content.child(card);
                }
            } else if selected.len() == 1 {
                let part = self
                    .drawing
                    .pages
                    .get(self.page_index)
                    .and_then(|page| page.parts.iter().find(|p| p.id == selected[0]))
                    .cloned();
                if let Some(part) = part {
                    if let Some(card) = self.calculator_card(part.id) {
                        content = content.child(card);
                    }
                    if let Some(card) = self.part_variant_card(&part, cx) {
                        content = content.child(card);
                    }
                    if let Some(card) = self.part_swaps_card(&part, cx) {
                        content = content.child(card);
                    }
                }
            }
        }
        inspector_frame(content)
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
            return self.board_panel_frame(content, cx);
        };

        // Something on the board selected shows just its details; the board's
        // own settings show when the board itself is clicked.
        let picked = self.board_selection.len();
        if let Some(tool) = self.draft_tool_details(cx) {
            content = content.child(tool);
        }
        // Moving footprints shows how routable the board is as it changes.
        if board
            .placements
            .iter()
            .any(|p| self.board_selection.contains(&p.id))
        {
            content = content.child(self.routability_strip(self.routability()));
        }
        let pour = (picked == 0)
            .then(|| {
                self.picked_keepout_details(&board, cx)
                    .or_else(|| self.picked_pour_details(&board, cx))
            })
            .flatten();
        if let Some(pour) = pour {
            // A pour picked on the board shows its settings.
            content = content.child(pour);
        } else if picked == 0 {
            // A footprint being edited has no board settings to change.
            content = match self.footprint_edit_details() {
                Some(footprint) => content.child(footprint),
                None => content
                    .child(div().font_weight(FontWeight::BOLD).child("Board"))
                    .child(self.board_settings(&board, cx))
                    .children(self.cost_card())
                    .child(self.connections_card(cx))
                    .children(self.swapped_card(cx))
                    .child(self.pours_card(&board, cx))
                    .child(self.rules_card(&board, cx)),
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
                    .placement_part(placement)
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
                let lock = chooser(
                    cx,
                    "placement-lock",
                    vec![
                        Choice::text("Free", false),
                        Choice::text("Locked", true)
                            .tip("Kept where it is: not dragged, turned or nudged"),
                    ],
                    placement.locked,
                    move |this, locked, cx| this.set_placements_locked(&[id], locked, cx),
                );
                content = content.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().w(px(90.0)).text_sm().child("Position"))
                        .child(lock),
                );
                content =
                    content.child(self.footprint_row(placement.part, &placement.footprint, cx));
                if let Some(row) = self.notch_row(&placement.footprint, cx) {
                    content = content.child(row);
                }
                let lit = self.net_highlight();
                if let Some(pad) = self.pad_details(lit.as_ref()) {
                    content = content.child(pad);
                    if let Some(routing) = self.pad_routing(cx) {
                        content = content.child(routing);
                    }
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
                        rgb(palette::EDITING_BG)
                    } else {
                        rgb(palette::WHITE)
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
                                    .border_color(rgb(palette::BORDER))
                                    .rounded(px(FIELD_RADIUS))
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

        self.board_panel_frame(content, cx)
    }

    /// The PCB panel around `content`: the Layers card pinned at its top,
    /// and `content` scrolling below it.
    fn board_panel_frame(&self, content: Div, cx: &mut Context<Self>) -> AnyElement {
        let layers = self
            .layers_card(cx)
            .map(|card| div().flex_none().px(px(8.0)).pt(px(8.0)).child(card));
        div()
            .id("ecad-board")
            .absolute()
            .top(px(INSPECTOR_TOP))
            .bottom(px(34.0))
            .right(px(0.0))
            .w(px(INSPECTOR_WIDTH))
            .bg(rgb(palette::PANEL_BG))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_e, _w, _c| {})
            .children(layers)
            .child(
                div()
                    .id("ecad-board-details")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(content),
            )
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
                rgb(palette::EDITING_BG)
            } else {
                rgb(palette::WHITE)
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
                            .border_color(rgb(palette::BORDER))
                            .rounded(px(FIELD_RADIUS))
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
        content = content.child(self.teardrops_row(board, cx));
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

/// The Details panel down the right, holding `content`.
fn inspector_frame(content: Div) -> AnyElement {
    div()
        .id("ecad-inspector")
        .absolute()
        .top(px(INSPECTOR_TOP))
        .bottom(px(34.0))
        .right(px(0.0))
        .w(px(INSPECTOR_WIDTH))
        .bg(rgb(palette::PANEL_BG))
        .border_1()
        .border_color(rgb(palette::BORDER))
        .overflow_y_scroll()
        .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
        .child(content)
        .into_any_element()
}
