//! The PCB details for drawing a footprint: the settings of the tool in
//! hand (the layer and face to draw on, or the grid of pads to drop), and
//! for one selected draft its shape, face and numbers, each editable.

use super::details_card::{detail_row, pair_row, NUMBER_W};
use super::draft::DraftTool;
use super::rules_panel::quiet;
use super::segmented::{chooser, stepped, Choice};
use super::*;
use ecad_core::draft::{DraftItem, PadKind};
use ecad_core::draft_edit::DraftField;
use ecad_core::{Board, FootprintLayer, PadShape};

/// Pitches offered for a grid of pads, in millimetres.
const PITCHES: [f64; 12] = [
    0.4, 0.5, 0.65, 0.8, 1.0, 1.27, 2.0, 2.54, 3.5, 3.81, 5.0, 5.08,
];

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
        let title = match tool {
            // Nothing to set: each click drops one.
            DraftTool::Pad(_) => return None,
            DraftTool::Grid => "Pad grid",
            DraftTool::Shape(_) => "Draw on",
        };
        let (mut content, open) = self.details_card("draft-tool-card", title, None, None, cx);
        if !open {
            return Some(content);
        }
        match tool {
            DraftTool::Pad(_) => {}
            DraftTool::Grid => {
                let columns = (1..=40).map(|n| Choice::text(n.to_string(), n)).collect();
                let rows = (1..=20).map(|n| Choice::text(n.to_string(), n)).collect();
                let pitches = PITCHES
                    .into_iter()
                    .map(|p| Choice::text(format!("{p} mm"), p))
                    .collect();
                let grid = self.draft.grid;
                content = content
                    .child(detail_row(
                        "Pads",
                        stepped(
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
                    .child(detail_row(
                        "Across",
                        chooser(cx, "grid-columns", columns, grid.columns, |this, n, cx| {
                            this.draft.grid.columns = n;
                            cx.notify();
                        }),
                    ))
                    .child(detail_row(
                        "Down",
                        chooser(cx, "grid-rows", rows, grid.rows, |this, n, cx| {
                            this.draft.grid.rows = n;
                            cx.notify();
                        }),
                    ))
                    .child(detail_row(
                        "Pitch",
                        chooser(cx, "grid-pitch", pitches, grid.pitch, |this, p, cx| {
                            this.draft.grid.pitch = p;
                            cx.notify();
                        }),
                    ));
            }
            DraftTool::Shape(_) => {
                // The same layer as the Layers card's active drawing layer.
                let layer = stepped(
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
                    .child(detail_row("Layer", layer))
                    .child(detail_row("Face", face));
            }
        }
        Some(content)
    }

    /// The details of one selected draft, if one is selected on its own.
    pub(crate) fn draft_details(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        let draft = self.lone_draft()?;
        let id = draft.id;
        let title = match &draft.item {
            DraftItem::Pad(pad) if pad.unplated => "Hole".to_string(),
            DraftItem::Pad(pad) => format!("Pad {}", pad.number),
            DraftItem::Graphic(_) => "Drawing".to_string(),
        };
        let (mut content, open) = self.details_card("draft-card", title, None, None, cx);
        if !open {
            return Some(content);
        }
        match &draft.item {
            DraftItem::Pad(pad) => {
                if !pad.unplated {
                    let mut shapes = vec![
                        Choice::text("Rect", Some(PadShape::Rect)),
                        Choice::text("Rounded", Some(PadShape::RoundRect)),
                        Choice::text("Round", Some(PadShape::Circle)),
                        Choice::text("Oval", Some(PadShape::Oval)),
                    ];
                    // An imported pad's own outline: kept until another
                    // shape is picked.
                    let own = !pad.polygon.is_empty();
                    if own {
                        shapes.push(Choice::text("Custom", None));
                    }
                    content = content.child(detail_row(
                        "Shape",
                        stepped(
                            cx,
                            "draft-pad-shape",
                            shapes,
                            (!own).then_some(pad.shape),
                            move |this, shape, cx| {
                                this.change_draft(
                                    id,
                                    |item| {
                                        if let (DraftItem::Pad(pad), Some(shape)) = (item, shape) {
                                            pad.set_shape(shape);
                                        }
                                    },
                                    cx,
                                )
                            },
                        ),
                    ));
                }
                if PadKind::of(pad) == PadKind::Smd {
                    content = content.child(detail_row(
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
                    .child(detail_row(
                        "Layer",
                        stepped(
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
                    .child(detail_row(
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
            let mut number = || self.draft_box(board, id, field, cx);
            let row = match field {
                // On the row of the one before.
                DraftField::Y | DraftField::Height => continue,
                DraftField::X => {
                    let x = number();
                    pair_row(
                        "Position",
                        x,
                        ",",
                        self.draft_box(board, id, DraftField::Y, cx),
                    )
                }
                DraftField::Width => {
                    let width = number();
                    let height = self.draft_box(board, id, DraftField::Height, cx);
                    pair_row("Size", width, "×", height)
                }
                DraftField::Number => {
                    detail_row(field.label(), number().flex_none().w(px(NUMBER_W)))
                }
                DraftField::Drill | DraftField::LineWidth | DraftField::Rotation => {
                    let unit = if field == DraftField::Rotation {
                        "°"
                    } else {
                        "mm"
                    };
                    detail_row(field.label(), number().flex_none().w(px(NUMBER_W)))
                        .child(quiet(unit.into()))
                }
            };
            content = content.child(row);
        }
        Some(content)
    }

    /// The box `field` of draft `id` is typed in.
    fn draft_box(
        &self,
        board: &Board,
        id: Uuid,
        field: DraftField,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.edit_box(
            field.label(),
            EditTarget::DraftField { id, field },
            field.value(board, id).unwrap_or_default(),
            cx,
            move |this, cx| this.start_draft_edit(id, field, cx),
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
