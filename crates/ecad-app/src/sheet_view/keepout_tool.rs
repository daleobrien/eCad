//! Keep-out areas on the board (see [`ecad_core::keepout`]). Tools ▸ Draw
//! Keep-out Area draws one the way the Pour tool draws a pour: click its
//! corners, then the first corner again or double-click to close it.
//! Clicking inside one (with nothing else there) picks it: its card says
//! which layers it's on and what it keeps out, its corners can be dragged,
//! and it can be named or taken away.

use super::cards::{card, icon_button};
use super::rules_panel::quiet;
use super::segmented::{chooser, Choice};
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
        let drawing_one = self.pour_drawing.is_some() && self.keepout_drawing;
        if self.board_ref().is_none() {
            return;
        }
        if self.pour_drawing.is_some() {
            self.toggle_pour_tool(cx);
        }
        if !drawing_one {
            self.toggle_pour_tool(cx);
            self.keepout_drawing = true;
            self.picked_keepout = None;
        }
        cx.notify();
    }

    /// Add a keep-out over `outline` on every layer, and pick it.
    pub(super) fn finish_keepout(&mut self, outline: Vec<Pt>, cx: &mut Context<Self>) {
        self.keepout_drawing = false;
        let keepout = Keepout::new(outline);
        let id = keepout.id;
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.keepouts.push(keepout);
        }
        self.picked_pour = None;
        self.picked_keepout = Some(id);
        self.show_inspector_tab(RightTab::Board);
        cx.notify();
    }

    /// The keep-out at `bp`: the smallest there, if several overlap.
    pub(crate) fn keepout_at(&self, bp: Pt) -> Option<Uuid> {
        let board = self.board_ref()?;
        board
            .keepouts
            .iter()
            .filter(|k| k.contains(bp))
            .min_by(|a, b| {
                let area = |k: &Keepout| k.bounds().w * k.bounds().h;
                area(a).total_cmp(&area(b))
            })
            .map(|k| k.id)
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
        self.picked_keepout = None;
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
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::KeepoutName(id),
            buffer: TextEdit::new(name),
        });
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

    /// The picked keep-out's card.
    pub(crate) fn picked_keepout_details(
        &self,
        board: &Board,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let id = self.picked_keepout?;
        let keepout = board.keepouts.iter().find(|k| k.id == id)?;
        let quiet_label = |text: &'static str| {
            div()
                .w(px(52.0))
                .text_xs()
                .text_color(rgb(palette::TEXT_QUIET))
                .child(text)
        };
        let name = self.edit_box(
            "keepout-name",
            EditTarget::KeepoutName(id),
            keepout.name.clone(),
            cx,
            move |this, cx| this.start_keepout_name_edit(id, cx),
        );
        let remove = icon_button(
            "keepout-remove",
            Icon::Trash,
            false,
            "Take this keep-out away",
            cx,
            move |this, cx| this.remove_keepout(id, cx),
        );
        let mut layers: Vec<Choice<Option<CopperLayer>>> =
            vec![Choice::text("All", None).tip("Every copper layer, and parts on either side")];
        layers.extend(
            board
                .layers()
                .into_iter()
                .map(|layer| Choice::text(layer.title(), Some(layer))),
        );
        let layer = chooser(
            cx,
            "keepout-layer",
            layers,
            keepout.layer,
            move |this, l, cx| this.change_keepout(id, cx, |k| k.layer = l),
        );
        let mut out = card()
            .child(div().font_weight(FontWeight::BOLD).child("Keep-out"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(quiet_label("Name"))
                    .child(div().flex_1().min_w(px(0.0)).child(name))
                    .child(remove),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(quiet_label("Layer"))
                    .child(layer),
            );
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
            out = out.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(quiet_label(what.label()))
                    .child(row),
            );
        }
        Some(out.child(quiet(format!(
            "Keeps out {}. Drag its corners to reshape it.",
            keepout.keeps_out()
        ))))
    }
}
