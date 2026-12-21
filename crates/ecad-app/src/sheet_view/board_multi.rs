//! The details of several footprints selected on the PCB at once, as
//! several parts' are on the schematic: which side they're on (none raised
//! when they differ), their rotation (or *Mixed*), typed to set it for all,
//! their footprint, chosen for all in the library sidebar, and Arrange.

use super::caret::{edit_text, FieldSpot, FIELD_FONT};
use super::multi_details::shared;
use super::segmented::{chooser, Choice};
use super::*;

const QUIET: u32 = palette::TEXT_SUBTLE;

/// A rotation as the details show it, in degrees.
fn degrees(radians: f64) -> String {
    format!("{:.1}", radians.to_degrees().rem_euclid(360.0))
}

impl SheetView {
    /// Put all of footprints `ids` on the bottom (or the top), as one undo.
    /// Lock the placements `ids` where they are, or free them.
    pub(crate) fn set_placements_locked(
        &mut self,
        ids: &[Uuid],
        locked: bool,
        cx: &mut Context<Self>,
    ) {
        self.push_undo();
        let mut changed = false;
        if let Some(board) = self.board_mut() {
            for p in board.placements.iter_mut().filter(|p| ids.contains(&p.id)) {
                if p.locked != locked {
                    p.locked = locked;
                    changed = true;
                }
            }
        }
        if !changed {
            self.history.undo.pop();
        }
        cx.notify();
    }

    pub(crate) fn set_placements_side(
        &mut self,
        ids: &[Uuid],
        bottom: bool,
        cx: &mut Context<Self>,
    ) {
        let side = bottom.then_some(CopperLayer::Bottom);
        self.push_undo();
        let mut changed = false;
        if let Some(board) = self.board_mut() {
            for p in board.placements.iter_mut().filter(|p| ids.contains(&p.id)) {
                if p.side != side {
                    p.side = side;
                    changed = true;
                }
            }
        }
        if changed {
            // Routes they carry, or now land on, are laid again.
            self.reflow_moved(&ids.iter().copied().collect(), cx);
        } else {
            self.history.undo.pop();
        }
        cx.notify();
    }

    /// Start typing a setting of all the selected footprints, from their
    /// shared value (or empty, when it's mixed).
    pub(crate) fn start_placements_field_edit(
        &mut self,
        field: PlacementField,
        cx: &mut Context<Self>,
    ) {
        let value = shared(
            self.selected_footprints()
                .iter()
                .map(|(p, _)| degrees(p.rotation)),
        )
        .filter(|_| field == PlacementField::Rotation)
        .unwrap_or_default();
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::PlacementsField(field),
            buffer: TextEdit::new(value),
        });
        cx.notify();
    }

    /// Set a setting of all the selected footprints from `typed`; whether
    /// anything changed. Only the rotation is offered: the same position for
    /// all would pile them up. Text that isn't a number changes nothing, so a
    /// mixed field left empty stays mixed.
    pub(crate) fn commit_placements_field(&mut self, field: PlacementField, typed: &str) -> bool {
        let Ok(deg) = typed.parse::<f64>() else {
            return false;
        };
        if field != PlacementField::Rotation {
            return false;
        }
        let rotation = deg.to_radians().rem_euclid(std::f64::consts::TAU);
        let selection = self.board_selection.clone();
        let mut changed = false;
        if let Some(board) = self.board_mut() {
            for p in board
                .placements
                .iter_mut()
                .filter(|p| selection.contains(&p.id))
            {
                if (p.rotation - rotation).abs() > 1e-9 {
                    p.rotation = rotation;
                    changed = true;
                }
            }
        }
        changed
    }

    /// The details of several selected footprints, or `None` if fewer than
    /// two footprints are selected.
    pub(crate) fn placements_details(&self, cx: &mut Context<Self>) -> Option<Div> {
        let placements = self.selected_footprints();
        if placements.len() < 2 {
            return None;
        }
        let references: Vec<String> = placements
            .iter()
            .filter_map(|(p, _)| {
                self.drawing
                    .placement_part(p)
                    .and_then(|part| part.info.as_ref().map(|info| info.reference()))
            })
            .collect();
        let mut title = format!("{} footprints", placements.len());
        if let (Some(first), Some(last)) = (references.first(), references.last()) {
            title.push_str(&format!(" · {first}–{last}"));
        }
        let ids: Vec<Uuid> = placements.iter().map(|(p, _)| p.id).collect();

        let side = shared(placements.iter().map(|(p, _)| p.is_bottom()));
        let sides = vec![
            Choice::text("Top", Some(false)),
            Choice::text("Bottom", Some(true)),
        ];
        let side_ids = ids.clone();
        let side_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(super::panels::field_label("Side"))
            .child(chooser(
                cx,
                "placements-side",
                sides,
                side,
                move |this, bottom, cx| {
                    if let Some(bottom) = bottom {
                        this.set_placements_side(&side_ids, bottom, cx);
                    }
                },
            ));

        let locked = shared(placements.iter().map(|(p, _)| p.locked));
        let lock_ids = ids.clone();
        let lock_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(super::panels::field_label("Position"))
            .child(chooser(
                cx,
                "placements-lock",
                vec![
                    Choice::text("Free", Some(false)),
                    Choice::text("Locked", Some(true))
                        .tip("Kept where they are: not dragged, turned or nudged"),
                ],
                locked,
                move |this, locked, cx| {
                    if let Some(locked) = locked {
                        this.set_placements_locked(&lock_ids, locked, cx);
                    }
                },
            ));
        let rotation = shared(placements.iter().map(|(p, _)| degrees(p.rotation)));
        let footprint = shared(placements.iter().map(|(p, _)| p.footprint.clone()));
        let part_ids: Vec<Uuid> = placements.iter().map(|(p, _)| p.part).collect();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(div().font_weight(FontWeight::BOLD).child(title))
                .child(side_row)
                .child(lock_row)
                .child(self.placements_rotation_row(rotation, cx))
                .child(self.footprint_row_for(part_ids, footprint.as_deref(), None, cx))
                .child(self.arrange_section(true, cx)),
        )
    }

    /// The rotation of several footprints: shared, or *Mixed*, typed into to
    /// set it for all.
    fn placements_rotation_row(&self, value: Option<String>, cx: &mut Context<Self>) -> Div {
        let target = EditTarget::PlacementsField(PlacementField::Rotation);
        self.tab_stop(target, |this, cx| {
            this.start_placements_field_edit(PlacementField::Rotation, cx)
        });
        let editing = self.editing.as_ref().filter(|state| state.target == target);
        let spot = FieldSpot::default();
        let shown = if value.is_none() && editing.is_none() {
            div()
                .italic()
                .text_color(rgb(QUIET))
                .child("Mixed")
                .into_any_element()
        } else {
            edit_text(
                editing.map(|state| &state.buffer),
                value.unwrap_or_default(),
                self.caret_on,
                &spot,
            )
        };
        let bg = if editing.is_some() {
            rgb(palette::EDITING_BG)
        } else {
            rgb(palette::WHITE)
        };
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(super::panels::field_label("Rotation"))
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
                    this.drag_field(target, &spot, ev, window, cx)
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.click_field(target, &spot, ev, window, cx, |this, cx| {
                        this.start_placements_field_edit(PlacementField::Rotation, cx)
                    })
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::degrees;

    #[test]
    fn rotations_show_in_whole_turns_of_degrees() {
        assert_eq!(degrees(std::f64::consts::FRAC_PI_2), "90.0");
        assert_eq!(degrees(-std::f64::consts::FRAC_PI_2), "270.0");
    }
}
