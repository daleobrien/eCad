//! Keep-out areas on the board (see [`ecad_core::keepout`]). Tools ▸ Draw
//! Keep-out Area draws one the way the Pour tool draws a pour: click its
//! corners, then the first corner again or double-click to close it.
//! Clicking inside one (with nothing else there) picks it: its card says
//! which layers it's on and what it keeps out, its corners can be dragged,
//! and it can be named or taken away.

use super::details_card::{actions_card, detail_row};
use super::route_actions::{action_icon, Look};
use super::segmented::{chooser, stepped, Choice};
use super::*;
use ecad_core::{Board, CopperLayer, Keepout};

/// What a keep-out keeps out, one row each in its card.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum KeepoutWhat {
    Tracks,
    Vias,
    Pours,
    Parts,
}

impl KeepoutWhat {
    const ALL: [KeepoutWhat; 4] = [Self::Tracks, Self::Vias, Self::Pours, Self::Parts];

    fn label(self) -> &'static str {
        match self {
            Self::Tracks => "Tracks",
            Self::Vias => "Vias",
            Self::Pours => "Pours",
            Self::Parts => "Parts",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Tracks => "keepout-tracks",
            Self::Vias => "keepout-vias",
            Self::Pours => "keepout-pours",
            Self::Parts => "keepout-parts",
        }
    }

    fn of(self, k: &mut Keepout) -> &mut bool {
        match self {
            Self::Tracks => &mut k.tracks,
            Self::Vias => &mut k.vias,
            Self::Pours => &mut k.pours,
            Self::Parts => &mut k.parts,
        }
    }
}

impl SheetView {
    /// Start drawing a keep-out (or stop).
    pub(crate) fn toggle_keepout_tool(&mut self, cx: &mut Context<Self>) {
        if self.board_ref().is_none() {
            return;
        }
        if self.hand.tool().outlining() == Some(Outlined::Keepout) {
            self.hand.put_down();
            cx.notify();
        } else {
            self.start_outline(Outlined::Keepout, cx);
        }
    }

    /// Add a keep-out over `outline` on every layer, and pick it.
    pub(super) fn finish_keepout(&mut self, outline: Vec<Pt>, cx: &mut Context<Self>) {
        let keepout = Keepout::new(outline);
        let id = keepout.id;
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.keepouts.push(keepout);
        }
        self.pcb.pick_keepout(id);
        self.panels.show_properties();
        cx.notify();
    }

    /// The keep-outs at `bp`, the smallest first.
    pub(crate) fn keepouts_at(&self, bp: Pt) -> Vec<Uuid> {
        let Some(board) = self.board_ref() else {
            return Vec::new();
        };
        let mut found: Vec<&Keepout> = board.keepouts.iter().filter(|k| k.contains(bp)).collect();
        let area = |k: &Keepout| k.bounds().w * k.bounds().h;
        found.sort_by(|a, b| area(a).total_cmp(&area(b)));
        found.into_iter().map(|k| k.id).collect()
    }

    /// Change keep-out `id` with `change`, as one step to undo.
    fn change_keepout(
        &mut self,
        id: Uuid,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Keepout),
    ) {
        self.commit_edit(cx);
        let Some(before) = self
            .board_ref()
            .and_then(|b| b.keepouts.iter().find(|k| k.id == id))
            .cloned()
        else {
            return;
        };
        let mut after = before.clone();
        change(&mut after);
        if after == before {
            return;
        }
        self.push_undo();
        if let Some(k) = self
            .board_mut()
            .and_then(|b| b.keepouts.iter_mut().find(|k| k.id == id))
        {
            *k = after;
        }
        cx.notify();
    }

    fn remove_keepout(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.keepouts.retain(|k| k.id != id);
        }
        self.pcb.unpick_keepout();
        cx.notify();
    }

    fn start_keepout_name_edit(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(name) = self
            .board_ref()
            .and_then(|b| b.keepouts.iter().find(|k| k.id == id))
            .map(|k| k.name.clone())
        else {
            return;
        };
        self.schematic.end_drag();
        self.typing
            .begin(EditTarget::KeepoutName(id), TextEdit::new(name));
        cx.notify();
    }

    /// Write a typed keep-out name back. Whether anything changed.
    pub(crate) fn commit_keepout_name(&mut self, id: Uuid, text: &str) -> bool {
        let Some(k) = self
            .board_mut()
            .and_then(|b| b.keepouts.iter_mut().find(|k| k.id == id))
        else {
            return false;
        };
        let changed = k.name != text;
        k.name = text.to_string();
        changed
    }

    /// The picked keep-out's cards: its settings, and Actions.
    pub(crate) fn picked_keepout_details(
        &self,
        board: &Board,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let id = self.pcb.picked_keepout()?;
        let keepout = board.keepouts.iter().find(|k| k.id == id)?;
        let kept = format!("Keeps out {}", keepout.keeps_out());
        let (mut card, open) = self.details_card("keepout-card", "Keep-out", None, Some(kept), cx);
        let name = self.edit_box(
            "keepout-name",
            EditTarget::KeepoutName(id),
            keepout.name.clone(),
            cx,
            move |this, cx| this.start_keepout_name_edit(id, cx),
        );
        let remove = action_icon(
            "keepout-remove",
            Icon::Trash,
            Look::Plain,
            ("Delete".to_string(), "Takes this keep-out away."),
            cx,
            move |this, cx| this.remove_keepout(id, cx),
        );
        let cut = action_icon(
            "keepout-cut",
            Icon::Hole,
            Look::Plain,
            (
                "Make it a cut-out".to_string(),
                "Cuts a hole in the board here, in place of this keep-out.",
            ),
            cx,
            move |this, cx| this.cut_keepout(id, cx),
        );
        let mut layers: Vec<Choice<Option<CopperLayer>>> =
            vec![Choice::text("All", None).tip("Every copper layer, and parts on either side")];
        layers.extend(
            board
                .layers()
                .into_iter()
                .map(|layer| Choice::text(layer.title(), Some(layer))),
        );
        let set = move |this: &mut Self, l, cx: &mut Context<Self>| {
            this.change_keepout(id, cx, |k| k.layer = l)
        };
        // All, and four layers after it, don't fit side by side.
        let layer = if layers.len() <= 3 {
            chooser(cx, "keepout-layer", layers, keepout.layer, set)
        } else {
            stepped(cx, "keepout-layer", layers, keepout.layer, set)
        };
        if open {
            card = card
                .child(detail_row("Name", name.flex_1()))
                .child(detail_row("Layer", layer));
            for what in KeepoutWhat::ALL {
                let mut k = keepout.clone();
                let on = *what.of(&mut k);
                let row = chooser(
                    cx,
                    what.id(),
                    vec![Choice::text("Keep out", true), Choice::text("Allow", false)],
                    on,
                    move |this, on, cx| this.change_keepout(id, cx, |k| *what.of(k) = on),
                );
                card = card.child(detail_row(what.label(), row));
            }
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(card)
                .child(actions_card(vec![
                    cut.into_any_element(),
                    remove.into_any_element(),
                ])),
        )
    }
}
