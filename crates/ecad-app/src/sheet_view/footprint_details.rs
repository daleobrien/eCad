//! The PCB details of one selected footprint, laid out by
//! `docs/panel-design.md`: a card named by its reference, with its footprint,
//! side, position, rotation, whether it's locked and its labels shown; its pads that come near
//! holes ([`super::pad_notch`]); the pad picked and what can be done with it
//! ([`super::pad_select`], [`super::track_routing`]). Last, while any
//! footprints are selected, how routable the whole board is.

use super::board_multi::degrees;
use super::details_card::{detail_row, pair_row, NUMBER_W};
use super::help::help_tip;
use super::net_edit::number;
use super::rules_panel::quiet;
use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::{Board, BoardPlacement};

impl SheetView {
    /// The cards for the footprint selected on its own, if one is.
    pub(super) fn footprint_details(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        let mut selected = board
            .placements
            .iter()
            .filter(|p| self.pcb.selection().contains(&p.id));
        let placement = selected.next()?;
        if selected.next().is_some() {
            return None;
        }
        let lit = self.net_highlight();
        let pad = self.pad_details(lit.as_ref(), cx);
        let actions = pad.is_some().then(|| self.pad_actions(cx)).flatten();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(self.footprint_card(placement, cx))
                .children(self.notch_row(&placement.footprint, cx))
                .children(pad)
                .children(actions),
        )
    }

    /// Footprint `placement`'s own card.
    fn footprint_card(&self, placement: &BoardPlacement, cx: &mut Context<Self>) -> Div {
        let id = placement.id;
        let reference = self
            .drawing
            .placement_part(placement)
            .and_then(|part| part.info.as_ref().map(|info| info.reference()))
            .filter(|reference| !reference.is_empty())
            .unwrap_or_else(|| "Footprint".into());
        let side = if placement.is_bottom() {
            "Bottom"
        } else {
            "Top"
        };
        let (x, y) = (number(placement.offset.x), number(placement.offset.y));
        let folded = format!("{side} · {x}, {y}");
        let (card, open) = self.details_card("footprint-card", reference, None, Some(folded), cx);
        if !open {
            return card;
        }
        let sides = chooser(
            cx,
            "placement-side",
            vec![Choice::text("Top", false), Choice::text("Bottom", true)],
            placement.is_bottom(),
            move |this, bottom, cx| this.set_placement_side(id, bottom, cx),
        );
        let lock = chooser(
            cx,
            "placement-lock",
            vec![
                Choice::text("Free", false),
                Choice::text("Locked", true).tip("Kept where it is: not dragged, turned or nudged"),
            ],
            placement.locked,
            move |this, locked, cx| this.set_placements_locked(&[id], locked, cx),
        );
        let x = self.placement_box(id, PlacementField::X, x, cx);
        let y = self.placement_box(id, PlacementField::Y, y, cx);
        let rotation = self
            .placement_box(
                id,
                PlacementField::Rotation,
                degrees(placement.rotation),
                cx,
            )
            .flex_none()
            .w(px(NUMBER_W));
        card.child(self.footprint_line(vec![placement.part], Some(&placement.footprint), cx))
            .child(detail_row("Side", sides))
            .child(pair_row("Position", x, ",", y))
            .child(detail_row("Rotation", rotation).child(quiet("°".into())))
            .child(detail_row("Moving", lock))
            .child(self.board_labels_row(&[placement], cx))
    }

    /// The box `field` of footprint `id` is typed in, showing `value`.
    fn placement_box(
        &self,
        id: Uuid,
        field: PlacementField,
        value: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (key, help) = match field {
            PlacementField::Rotation => ("placement-turn", "In degrees."),
            PlacementField::X => ("placement-x", "In millimetres."),
            PlacementField::Y => ("placement-y", "In millimetres."),
        };
        self.edit_box(
            key,
            EditTarget::PlacementField { id, field },
            value,
            cx,
            move |this, cx| this.start_placement_field_edit(id, field, cx),
        )
        .tooltip(help_tip(field.label(), help))
    }

    /// The Whole board card, while footprints are selected: what's left to
    /// route, crossings and length, and how the last move changed them.
    pub(super) fn whole_board_card(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        board
            .placements
            .iter()
            .any(|p| self.pcb.selection().contains(&p.id))
            .then(|| {
                let now = self.routability();
                let folded = format!("{} to route", now.unrouted);
                let (card, open) =
                    self.details_card("whole-board-card", "Whole board", None, Some(folded), cx);
                card.children(open.then(|| self.routability_strip(now)))
            })
    }
}
