//! The details of several footprints selected on the PCB at once, as
//! several parts' are on the schematic: which side they're on (none raised
//! when they differ), their rotation (or *Mixed*), typed to set it for all,
//! their footprint, chosen for all in the library sidebar, and Arrange.

use super::details_card::{detail_row, NUMBER_W};
use super::multi_details::shared;
use super::net_edit::number;
use super::rules_panel::quiet;
use super::segmented::{chooser, Choice};
use super::*;

const QUIET: u32 = palette::TEXT_SUBTLE;

/// A rotation as the details show it, in degrees.
pub(super) fn degrees(radians: f64) -> String {
    let tenths = (radians.to_degrees().rem_euclid(360.0) * 10.0).round();
    // Just under a whole turn is none.
    number(tenths / 10.0 % 360.0)
}

impl SheetView {
    /// Lock the placements `ids` where they are, or free them.
    pub(crate) fn set_placements_locked(
        &mut self,
        ids: &[Uuid],
        locked: bool,
        cx: &mut Context<Self>,
    ) {
        self.edit(|this| {
            let mut changed = false;
            if let Some(board) = this.board_mut() {
                for p in board.placements.iter_mut().filter(|p| ids.contains(&p.id)) {
                    if p.locked != locked {
                        p.locked = locked;
                        changed = true;
                    }
                }
            }
            changed
        });
        cx.notify();
    }

    /// Put all of footprints `ids` on the bottom (or the top), as one undo.
    pub(crate) fn set_placements_side(
        &mut self,
        ids: &[Uuid],
        bottom: bool,
        cx: &mut Context<Self>,
    ) {
        let ids: HashSet<Uuid> = ids.iter().copied().collect();
        let changed = self.edit(|this| {
            this.board_mut()
                .is_some_and(|board| board.set_side(&ids, bottom))
        });
        if changed {
            // Routes they carry, or now land on, are laid again.
            self.reflow_moved(&ids, cx);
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
        let side = chooser(
            cx,
            "placements-side",
            sides,
            side,
            move |this, bottom, cx| {
                if let Some(bottom) = bottom {
                    this.set_placements_side(&side_ids, bottom, cx);
                }
            },
        );

        let locked = shared(placements.iter().map(|(p, _)| p.locked));
        let lock_ids = ids.clone();
        let lock = chooser(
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
        );
        let rotation = shared(placements.iter().map(|(p, _)| degrees(p.rotation)));
        let footprint = shared(placements.iter().map(|(p, _)| p.footprint.clone()));
        let part_ids: Vec<Uuid> = placements.iter().map(|(p, _)| p.part).collect();
        let (card, open) = self.details_card("footprints-card", title, None, None, cx);
        let card = match open {
            false => card,
            true => card
                .child(self.footprint_line(part_ids, footprint.as_deref(), cx))
                .child(detail_row("Side", side))
                .child(
                    detail_row("Rotation", self.placements_rotation(rotation, cx))
                        .child(quiet("°".into())),
                )
                .child(detail_row("Moving", lock)),
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(card)
                .child(self.arrange_section(true, cx)),
        )
    }

    /// The box for the rotation of several footprints: shared, or *Mixed*,
    /// typed into to set it for all.
    fn placements_rotation(&self, value: Option<String>, cx: &mut Context<Self>) -> Stateful<Div> {
        let target = EditTarget::PlacementsField(PlacementField::Rotation);
        let typing = self.editing.as_ref().is_some_and(|e| e.target == target);
        let mixed = value.is_none() && !typing;
        self.edit_box(
            "placements-turn",
            target,
            value.unwrap_or_else(|| "Mixed".into()),
            cx,
            |this, cx| this.start_placements_field_edit(PlacementField::Rotation, cx),
        )
        .flex_none()
        .w(px(NUMBER_W))
        .when(mixed, |mixed| mixed.italic().text_color(rgb(QUIET)))
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::degrees;

    #[test]
    fn rotations_show_in_whole_turns_of_degrees() {
        assert_eq!(degrees(std::f64::consts::FRAC_PI_2), "90");
        assert_eq!(degrees(-std::f64::consts::FRAC_PI_2), "270");
        assert_eq!(degrees(0.4), "22.9");
        assert_eq!(degrees(-1e-9), "0");
    }
}
