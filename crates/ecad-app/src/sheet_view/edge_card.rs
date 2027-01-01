//! The cards and keys of the board's edge picked, its outline or a cut-out:
//! how big it is, the corner picked with its place to type, and a list of all
//! its corners. Delete takes the corner picked away, or with none the cut-out.
//! Its corners are dragged in `board_input.rs`.

use super::details_card::{actions_card, detail_row, pair_row};
use super::help::help_tip;
use super::keys::KeyPress;
use super::route_actions::{action_icon, Look};
use super::*;
use crate::toolbar::format_width;
use ecad_core::edge_edit::{self, EdgeField, EdgeId, EdgeRefused};
use ecad_core::{Board, Corner};

impl SheetView {
    /// Keys for the edge picked. Delete takes away the corner picked, or
    /// with none the hole; Esc puts the corner down first.
    pub(super) fn edge_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        let Some(edge) = self
            .pcb
            .edge()
            .filter(|_| *self.hand.tool() == Tool::Select)
        else {
            return false;
        };
        match (press.key(), self.pcb.edge_corner(), edge) {
            ("delete" | "backspace", Some(corner), _) => self.remove_corner(edge, corner, cx),
            ("delete" | "backspace", None, EdgeId::Cutout(id)) => self.remove_cutout(id, cx),
            ("escape", Some(_), _) => {
                self.pcb.pick_edge_corner(None);
                cx.notify();
            }
            _ => return false,
        }
        true
    }

    fn remove_corner(&mut self, edge: EdgeId, corner: usize, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        let change = |corners: &[Corner]| edge_edit::without_corner(corners, corner);
        if self.change_edge(edge, cx, change) {
            self.pcb.pick_edge_corner(None);
        }
    }

    /// Change `edge` by `change`, as one step to undo, or say why not.
    /// Whether it changed.
    fn change_edge(
        &mut self,
        edge: EdgeId,
        cx: &mut Context<Self>,
        change: impl FnOnce(&[Corner]) -> Result<Vec<Corner>, EdgeRefused>,
    ) -> bool {
        cx.notify();
        self.edit(|this| {
            let Some(board) = this.board_mut() else {
                return false;
            };
            let changed = board
                .edge(edge)
                .ok_or(EdgeRefused::Missing)
                .and_then(|corners| change(&corners))
                .and_then(|corners| board.set_edge(edge, corners));
            this.said_if_refused(changed)
        })
    }

    /// Say why an edge couldn't change, if it couldn't. Whether it did.
    fn said_if_refused(&mut self, changed: Result<bool, EdgeRefused>) -> bool {
        changed.unwrap_or_else(|refused| {
            self.notice(refused.to_string());
            false
        })
    }

    fn start_edge_field(&mut self, edge: EdgeId, field: EdgeField, cx: &mut Context<Self>) {
        let corners = self.board_ref().and_then(|board| board.edge(edge));
        let Some(value) = corners.and_then(|corners| field.value(&corners)) else {
            return;
        };
        self.schematic.end_drag();
        self.typing
            .begin(EditTarget::Edge { edge, field }, TextEdit::new(value));
        cx.notify();
    }

    /// Write a typed number of `edge`'s back. Whether anything changed.
    pub(super) fn commit_edge_field(&mut self, edge: EdgeId, field: EdgeField, text: &str) -> bool {
        let Some(board) = self.board_mut() else {
            return false;
        };
        let changed = field.apply(board, edge, text);
        self.said_if_refused(changed)
    }

    /// The box `field` of `edge` is typed in.
    fn edge_box(
        &self,
        edge: EdgeId,
        corners: &[Corner],
        field: EdgeField,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id: ElementId = match field {
            EdgeField::CornerX(n) => ("edge-corner-x", n).into(),
            EdgeField::CornerY(n) => ("edge-corner-y", n).into(),
        };
        self.edit_box(
            id,
            EditTarget::Edge { edge, field },
            field.value(corners).unwrap_or_default(),
            cx,
            move |this, cx| this.start_edge_field(edge, field, cx),
        )
        .tooltip(help_tip(field.label(), "In millimetres."))
    }

    /// The picked edge's cards: itself, the corner picked, and every corner.
    pub(crate) fn picked_edge_details(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        let edge = self.pcb.edge()?;
        let corners = board.edge(edge)?;
        let corner = self.pcb.edge_corner().filter(|&n| n < corners.len());
        let place = |n: usize, cx: &mut Context<Self>| {
            (
                self.edge_box(edge, &corners, EdgeField::CornerX(n), cx),
                self.edge_box(edge, &corners, EdgeField::CornerY(n), cx),
            )
        };
        let mut cards = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(self.edge_card(board, edge, cx));
        if let Some(n) = corner {
            let title = format!("Corner {}", n + 1);
            let (card, open) = self.details_card("edge-corner-card", title, None, None, cx);
            cards = cards.child(card.children(open.then(|| {
                let (x, y) = place(n, cx);
                pair_row("Position", x, ",", y)
            })));
        }
        cards = cards.child(self.corner_list(corners.len(), cx, place));
        let buttons = self.edge_actions(edge, corner, cx);
        if !buttons.is_empty() {
            cards = cards.child(actions_card(buttons));
        }
        Some(cards)
    }

    /// The edge itself: its size, and a cut-out's name.
    fn edge_card(&self, board: &Board, edge: EdgeId, cx: &mut Context<Self>) -> Div {
        let hole = match edge {
            EdgeId::Cutout(id) => board.cutout(id),
            EdgeId::Outline => None,
        };
        let bounds = hole.map_or_else(|| board.outline_bounds(), |c| c.keepout().bounds());
        let size = format!("{} × {} mm", format_width(bounds.w), format_width(bounds.h));
        let title = match edge {
            EdgeId::Outline => "Board edge",
            EdgeId::Cutout(_) => "Cut-out",
        };
        let (mut card, open) = self.details_card("edge-card", title, None, Some(size.clone()), cx);
        if !open {
            return card;
        }
        if let Some(hole) = hole {
            let (id, name) = (hole.id, hole.name.clone());
            let name = self.edit_box(
                "cutout-name",
                EditTarget::CutoutName(id),
                name,
                cx,
                move |this, cx| this.start_cutout_name_edit(id, cx),
            );
            card = card.child(detail_row("Name", name.flex_1()));
        }
        card.child(detail_row("Size", div().text_xs().child(size)))
    }

    /// What can be done with `edge`, and the corner of it picked.
    fn edge_actions(
        &self,
        edge: EdgeId,
        corner: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let words = match (corner, edge) {
            (Some(n), _) => (
                format!("Delete corner {}", n + 1),
                "Takes this corner away: a straight side joins the ones next to it.",
            ),
            (None, EdgeId::Cutout(_)) => ("Delete".to_string(), "Fills this hole in again."),
            (None, EdgeId::Outline) => return Vec::new(),
        };
        let remove = action_icon(
            "edge-remove",
            Icon::Trash,
            Look::Plain,
            words,
            cx,
            move |this, cx| match (corner, edge) {
                (Some(corner), _) => this.remove_corner(edge, corner, cx),
                (None, EdgeId::Cutout(id)) => this.remove_cutout(id, cx),
                (None, EdgeId::Outline) => {}
            },
        );
        vec![remove.into_any_element()]
    }
}
