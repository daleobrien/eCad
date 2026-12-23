//! The PCB details for drawing a footprint: the settings of the tool in
//! hand (the layer and face to draw on, or the grid of pads to drop), and
//! for one selected draft its shape, face and numbers, each editable.

use super::draft::DraftTool;
use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::draft::{DraftItem, PadKind};
use ecad_core::draft_edit::DraftField;
use ecad_core::{Board, FootprintLayer, PadShape};

/// Pitches offered for a grid of pads, in millimetres.
const PITCHES: [f64; 12] = [
    0.4, 0.5, 0.65, 0.8, 1.0, 1.27, 2.0, 2.54, 3.5, 3.81, 5.0, 5.08,
];

fn heading(title: &'static str) -> Div {
    div()
        .mt(px(6.0))
        .text_sm()
        .font_weight(FontWeight::BOLD)
        .child(title)
}

fn labelled(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(div().w(px(90.0)).text_sm().child(label))
        .child(control)
}

fn hint(text: &'static str) -> Div {
    div()
        .text_xs()
        .text_color(rgb(palette::TEXT_MUTED))
        .child(text)
}

fn layer_choices() -> Vec<Choice<FootprintLayer>> {
    vec![
        Choice::text("Silk", FootprintLayer::Silk).tip("Silkscreen, printed on the board"),
        Choice::text("Fab", FootprintLayer::Fab).tip("The part's outline, for assembly"),
        Choice::text("Courtyard", FootprintLayer::Courtyard)
            .tip("The area kept clear round the part"),
        Choice::text("Notes", FootprintLayer::User).tip("Notes and drawing for people"),
    ]
}

fn face_choices() -> Vec<Choice<bool>> {
    vec![Choice::text("Top", false), Choice::text("Bottom", true)]
}

fn kind_choices() -> Vec<Choice<PadKind>> {
    vec![
        Choice::text("SMD", PadKind::Smd),
        Choice::text("Through-hole", PadKind::ThroughHole),
        Choice::text("Hole", PadKind::Hole),
    ]
}

impl SheetView {
    /// The settings of the footprint tool in hand, if one is.
    pub(crate) fn draft_tool_details(&self, cx: &mut Context<Self>) -> Option<Div> {
        let tool = self.tool.draft()?;
        let mut content = div().flex().flex_col().gap(px(3.0));
        match tool {
            DraftTool::Pad(_) => {
                content = content.child(heading("New footprint")).child(hint(
                    "Click the board to drop a pad; each is numbered on from the last.",
                ));
            }
            DraftTool::Grid => {
                let columns = (1..=40).map(|n| Choice::text(n.to_string(), n)).collect();
                let rows = (1..=20).map(|n| Choice::text(n.to_string(), n)).collect();
                let pitches = PITCHES
                    .into_iter()
                    .map(|p| Choice::text(format!("{p} mm"), p))
                    .collect();
                let grid = self.draft.grid;
                content = content
                    .child(heading("Pad grid"))
                    .child(labelled(
                        "Pads",
                        chooser(
                            cx,
                            "grid-kind",
                            kind_choices(),
                            self.draft.grid_kind,
                            |this, kind, cx| {
                                this.draft.grid_kind = kind;
                                cx.notify();
                            },
                        ),
                    ))
                    .child(labelled(
                        "Across",
                        chooser(cx, "grid-columns", columns, grid.columns, |this, n, cx| {
                            this.draft.grid.columns = n;
                            cx.notify();
                        }),
                    ))
                    .child(labelled(
                        "Down",
                        chooser(cx, "grid-rows", rows, grid.rows, |this, n, cx| {
                            this.draft.grid.rows = n;
                            cx.notify();
                        }),
                    ))
                    .child(labelled(
                        "Pitch",
                        chooser(cx, "grid-pitch", pitches, grid.pitch, |this, p, cx| {
                            this.draft.grid.pitch = p;
                            cx.notify();
                        }),
                    ))
                    .child(hint(
                        "Click where the first pad goes; they're numbered along each row.",
                    ));
            }
            DraftTool::Shape(_) => {
                // The same layer as the Layers card's active drawing layer.
                let layer = chooser(
                    cx,
                    "draft-layer",
                    layer_choices(),
                    self.draft.layer,
                    |this, layer, cx| {
                        let back = this.draft.back;
                        this.set_active_layer(ecad_core::BoardLayer::of_drawing(layer, back));
                        cx.notify();
                    },
                );
                let face = chooser(
                    cx,
                    "draft-face",
                    face_choices(),
                    self.draft.back,
                    |this, back, cx| {
                        let layer = this.draft.layer;
                        this.set_active_layer(ecad_core::BoardLayer::of_drawing(layer, back));
                        cx.notify();
                    },
                );
                content = content
                    .child(heading("Draw on"))
                    .child(labelled("Layer", layer))
                    .child(labelled("Face", face))
                    .child(hint(
                        "Click to start and click to finish (an arc takes three clicks); Esc stops.",
                    ));
            }
        }
        Some(content)
    }

    /// The details of one selected draft, if one is selected on its own.
    pub(crate) fn draft_details(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        let draft = self.lone_draft()?;
        let id = draft.id;
        let mut content = div().flex().flex_col().gap(px(3.0));
        match &draft.item {
            DraftItem::Pad(pad) => {
                content = content.child(heading("Footprint pad"));
                if !pad.unplated {
                    let shapes = vec![
                        Choice::text("Rect", PadShape::Rect),
                        Choice::text("Rounded", PadShape::RoundRect),
                        Choice::text("Round", PadShape::Circle),
                        Choice::text("Oval", PadShape::Oval),
                    ];
                    content = content.child(labelled(
                        "Shape",
                        chooser(
                            cx,
                            "draft-pad-shape",
                            shapes,
                            pad.shape,
                            move |this, shape, cx| {
                                this.change_draft(
                                    id,
                                    |item| {
                                        if let DraftItem::Pad(pad) = item {
                                            pad.shape = shape;
                                        }
                                    },
                                    cx,
                                )
                            },
                        ),
                    ));
                }
                if PadKind::of(pad) == PadKind::Smd {
                    content = content.child(labelled(
                        "Face",
                        chooser(
                            cx,
                            "draft-pad-face",
                            face_choices(),
                            pad.back,
                            move |this, back, cx| {
                                this.change_draft(
                                    id,
                                    |item| {
                                        if let DraftItem::Pad(pad) = item {
                                            pad.back = back;
                                        }
                                    },
                                    cx,
                                )
                            },
                        ),
                    ));
                }
            }
            DraftItem::Graphic(graphic) => {
                content = content
                    .child(heading("Footprint drawing"))
                    .child(labelled(
                        "Layer",
                        chooser(
                            cx,
                            "draft-item-layer",
                            layer_choices(),
                            graphic.layer,
                            move |this, layer, cx| {
                                this.change_draft(
                                    id,
                                    |item| {
                                        if let DraftItem::Graphic(g) = item {
                                            g.layer = layer;
                                        }
                                    },
                                    cx,
                                )
                            },
                        ),
                    ))
                    .child(labelled(
                        "Face",
                        chooser(
                            cx,
                            "draft-item-face",
                            face_choices(),
                            graphic.back,
                            move |this, back, cx| {
                                this.change_draft(
                                    id,
                                    |item| {
                                        if let DraftItem::Graphic(g) = item {
                                            g.back = back;
                                        }
                                    },
                                    cx,
                                )
                            },
                        ),
                    ));
            }
        }
        for field in DraftField::for_draft(draft) {
            content = content.child(self.draft_row(board, id, field, cx));
        }
        Some(content)
    }

    /// A line under a selection holding drafts, saying how to keep them.
    pub(crate) fn drafts_hint(&self) -> Option<Div> {
        (self.selected_drafts() > 0).then(|| {
            hint("Save Footprint… in the toolbar saves the selected pads and drawing to the library.")
        })
    }

    /// One editable value of draft `id`.
    fn draft_row(&self, board: &Board, id: Uuid, field: DraftField, cx: &mut Context<Self>) -> Div {
        let target = EditTarget::DraftField { id, field };
        self.tab_stop(target, move |this, cx| this.start_draft_edit(id, field, cx));
        let editing = match &self.editing {
            Some(EditState { target: t, buffer }) if *t == target => Some(buffer.clone()),
            _ => None,
        };
        let bg = if editing.is_some() {
            rgb(palette::EDITING_BG)
        } else {
            rgb(palette::WHITE)
        };
        let value = field.value(board, id).unwrap_or_default();
        let spot = FieldSpot::default();
        let shown = edit_text(editing.as_ref(), value, self.caret_on, &spot);
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(90.0)).text_sm().child(field.label()))
            .child(
                div()
                    .flex_1()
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
                    this.drag_field(target, &spot, ev, window, cx)
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.click_field(target, &spot, ev, window, cx, |this, cx| {
                        this.start_draft_edit(id, field, cx)
                    })
                }),
            )
    }

    /// Start typing a new value for `field` of draft `id`.
    pub(crate) fn start_draft_edit(&mut self, id: Uuid, field: DraftField, cx: &mut Context<Self>) {
        let Some(value) = self.board_ref().and_then(|board| field.value(board, id)) else {
            return;
        };
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::DraftField { id, field },
            buffer: TextEdit::new(value),
        });
        cx.notify();
    }
}
