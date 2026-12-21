//! Placement nudges (P6) in the Connections card: **Nudges** lists small
//! moves or turns of parts that leave the connections crossing less, or
//! shorter. Click one to see it as a ghost on the board (the footprint
//! where it would go, and its connections); **Move** makes it, as one
//! undo. See [`ecad_core::nudges`].

use std::rc::Rc;

use super::rules_panel::quiet;
use super::segmented::action_button_at;
use super::*;
use ecad_core::nudges::{self, Nudge};

/// A nudge to ghost: the placement as it would be, its footprint, and its
/// connections from there.
pub(crate) type PlacementGhost = (ecad_core::BoardPlacement, Footprint, Vec<(Pt, Pt)>);

/// Nudges listed.
const SHOWN: usize = 5;

impl SheetView {
    /// The nudges the board suggests now (worked out once per change).
    fn nudge_suggestions(&self) -> Rc<Vec<Nudge>> {
        let derived = self.derived();
        let mut cached = derived.nudges.borrow_mut();
        cached
            .get_or_insert_with(|| {
                let board = self
                    .drawing
                    .board_page_index()
                    .and_then(|i| self.drawing.pages[i].board.as_ref());
                Rc::new(match (board, derived.copper.as_ref()) {
                    (Some(board), Some(copper)) => {
                        nudges::suggest(board, copper, &derived.footprints)
                    }
                    _ => Vec::new(),
                })
            })
            .clone()
    }

    /// The nudge shown as a ghost, if it's still suggested: the placement
    /// as it would be, its footprint, and its connections.
    pub(crate) fn placement_ghost(&self) -> Option<PlacementGhost> {
        let id = self.nudge_shown?;
        let found = self.nudge_suggestions();
        let nudge = found.iter().find(|n| n.placement.id == id)?;
        let footprint = self
            .derived()
            .footprints
            .get(&nudge.placement.footprint)?
            .clone();
        Some((nudge.placement.clone(), footprint, nudge.lines.clone()))
    }

    /// The Connections card's Nudges, when there are any worth making.
    pub(crate) fn nudges_section(&self, cx: &mut Context<Self>) -> Option<Div> {
        let found = self.nudge_suggestions();
        if found.is_empty() {
            return None;
        }
        let mut out = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .pt(px(4.0))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Nudges"),
            )
            .child(quiet("Click one to see it on the board.".into()));
        for (i, nudge) in found.iter().take(SHOWN).enumerate() {
            let id = nudge.placement.id;
            let shown = self.nudge_shown == Some(id);
            let what = nudge.clone();
            let mut row = div()
                .id(("nudge-row", i))
                .flex()
                .flex_col()
                .flex_1()
                .px(px(4.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(palette::HOVER_BG_PALE)))
                .child(div().text_sm().child(nudge.text.clone()))
                .child(quiet(nudge.gain()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.nudge_shown = (this.nudge_shown != Some(id)).then_some(id);
                    cx.notify();
                }));
            if shown {
                row = row.bg(rgb(palette::ACTIVE_BG));
            }
            out = out.child(div().flex().items_center().gap(px(6.0)).child(row).child(
                action_button_at(cx, "nudge", i, "Move", false, move |this, cx| {
                    this.make_nudge(&what, cx)
                }),
            ));
        }
        if found.len() > SHOWN {
            out = out.child(quiet(format!("{} more", found.len() - SHOWN)));
        }
        Some(out)
    }

    fn make_nudge(&mut self, nudge: &Nudge, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.push_undo();
        let page = self.drawing.board_page_index();
        let changed = page.is_some_and(|page| {
            Arc::make_mut(&mut self.drawing).pages[page]
                .board
                .as_mut()
                .is_some_and(|board| nudges::apply(board, nudge))
        });
        if changed {
            self.dirty = true;
            self.nudge_shown = None;
        } else {
            self.history.undo.pop();
        }
        cx.notify();
    }
}
