//! The **Block** card (S6) under the selection's details: for parts that
//! aren't a block yet, Make Block; for a copy of a block, which block and
//! copy, with Update Copies (the block becomes this copy, and every other
//! copy follows), Place Copy, Select Copy and Unlink. Each is one undo
//! (`ecad_core::blocks`).

use super::cards::card;
use super::segmented::action_button;
use super::*;
use ecad_core::blocks;
use ecad_core::model::BlockMember;

const QUIET: u32 = palette::TEXT_QUIET;
/// How far below a copy the next is placed, millimetres.
const BELOW: f64 = 10.0;

impl SheetView {
    /// The selection's block membership: the first selected part's that
    /// belongs to a copy of a block.
    fn selected_member(&self) -> Option<BlockMember> {
        let page = self.drawing.pages.get(self.page_index)?;
        page.parts
            .iter()
            .filter(|p| self.selection.contains(&p.id))
            .find_map(|p| p.block)
    }

    /// The Block card, or `None` while editing a library part or for a
    /// selection of nothing but plain drawing.
    pub(crate) fn block_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.edited_part().is_some() {
            return None;
        }
        let quiet = |text: String| div().text_sm().text_color(rgb(QUIET)).child(text);
        let heading = div().text_sm().font_weight(FontWeight::SEMIBOLD);
        let Some(member) = self.selected_member() else {
            let page = self.drawing.pages.get(self.page_index)?;
            let parts = page
                .parts
                .iter()
                .filter(|p| self.selection.contains(&p.id) && p.info.is_some())
                .count();
            if parts == 0 {
                return None;
            }
            return Some(
                card()
                    .child(heading.child("Block"))
                    .child(quiet(
                        "Make the selection a block to place it again and again; \
                         edit any copy and update the rest."
                            .into(),
                    ))
                    .child(div().flex().child(action_button(
                        cx,
                        "block-make",
                        "Make Block",
                        true,
                        |this, cx| this.make_block(cx),
                    ))),
            );
        };
        let block = self.drawing.blocks.iter().find(|b| b.id == member.block)?;
        let copies = blocks::copies(&self.drawing, block.id);
        let which = copies
            .iter()
            .position(|c| c.0 == member.copy)
            .map_or(0, |i| i + 1);
        let laid = if block.layout.is_some() {
            " · with its board layout"
        } else {
            ""
        };
        Some(
            card()
                .child(heading.child(format!("Block · {}", block.name)))
                .child(quiet(format!(
                    "Copy {which} of {}, {} parts{laid}",
                    copies.len(),
                    block.parts.len()
                )))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(action_button(
                            cx,
                            "block-update",
                            "Update Copies",
                            true,
                            move |this, cx| this.update_block_copies(member, cx),
                        ))
                        .child(action_button(
                            cx,
                            "block-place",
                            "Place Copy",
                            false,
                            move |this, cx| this.place_block_copy(member, cx),
                        ))
                        .child(action_button(
                            cx,
                            "block-select",
                            "Select Copy",
                            false,
                            move |this, cx| this.select_block_copy(member, cx),
                        ))
                        .child(action_button(
                            cx,
                            "block-unlink",
                            "Unlink",
                            false,
                            move |this, cx| this.unlink_block_copy(member, cx),
                        )),
                ),
        )
    }

    /// Make the selected parts a block (named "Block n").
    fn make_block(&mut self, cx: &mut Context<Self>) {
        let selection = self.selection.clone();
        let name = format!("Block {}", self.drawing.blocks.len() + 1);
        self.push_undo();
        let page = self.page_index;
        if blocks::make(Arc::make_mut(&mut self.drawing), page, &selection, &name).is_none() {
            self.undo.pop();
        }
        cx.notify();
    }

    /// The block becomes copy `member.copy` as it is now; every other copy
    /// follows.
    fn update_block_copies(&mut self, member: BlockMember, cx: &mut Context<Self>) {
        self.push_undo();
        let drawing = Arc::make_mut(&mut self.drawing);
        if blocks::edit_from_copy(drawing, member.block, member.copy) == 0 {
            self.undo.pop();
        }
        self.selection.retain(|id| {
            self.drawing
                .pages
                .iter()
                .any(|p| p.parts.iter().any(|q| q.id == *id))
        });
        cx.notify();
    }

    /// Place another copy of the block, below copy `member.copy`, and
    /// select it.
    fn place_block_copy(&mut self, member: BlockMember, cx: &mut Context<Self>) {
        let page = self.page_index;
        let Some(bounds) = self.drawing.pages.get(page).and_then(|p| {
            p.parts
                .iter()
                .filter(|q| q.block.is_some_and(|m| m.copy == member.copy))
                .map(|q| q.bounds())
                .reduce(|a, b| a.union(b))
        }) else {
            return;
        };
        let at = Pt::new(bounds.min_x(), bounds.max_y() + BELOW);
        self.push_undo();
        match blocks::place(Arc::make_mut(&mut self.drawing), page, member.block, at) {
            Some((_, ids)) => self.selection = ids.into_iter().collect(),
            None => {
                self.undo.pop();
            }
        }
        cx.notify();
    }

    /// Select every part of copy `member.copy`.
    fn select_block_copy(&mut self, member: BlockMember, cx: &mut Context<Self>) {
        if let Some(page) = self.drawing.pages.get(self.page_index) {
            self.selection = page
                .parts
                .iter()
                .filter(|p| p.block.is_some_and(|m| m.copy == member.copy))
                .map(|p| p.id)
                .collect();
        }
        cx.notify();
    }

    /// Unlink copy `member.copy`: its parts become ordinary parts.
    fn unlink_block_copy(&mut self, member: BlockMember, cx: &mut Context<Self>) {
        self.push_undo();
        if blocks::unlink(Arc::make_mut(&mut self.drawing), member.copy) == 0 {
            self.undo.pop();
        }
        cx.notify();
    }
}
