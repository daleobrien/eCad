//! The **Block** card (S6) under the selection's details: for parts that
//! aren't a block yet, Make Block; for a copy of a block, which block and
//! copy, with Update Copies (the block becomes this copy, and every other
//! copy follows), Place Copy, Select Copy, Fold (or Open) and Unlink; and its settings,
//! each with its choices for this copy, a box to save the copy's values as
//! a new choice, and Remove, then Add Setting. Each is one undo
//! (`ecad_core::blocks`).

use super::cards::card;
use super::segmented::{action_button, action_button_at, chooser, Choice};
use super::*;
use ecad_core::blocks;
use ecad_core::model::{Block, BlockMember};

const QUIET: u32 = palette::TEXT_QUIET;
/// How far below a copy the next is placed, millimetres.
const BELOW: f64 = 10.0;
/// Element ids for each setting shown (its name, choices and new-choice
/// box); no more settings than these are shown.
const SETTING_IDS: [(&str, &str, &str); 4] = [
    ("block-setting-0", "block-choice-0", "block-save-0"),
    ("block-setting-1", "block-choice-1", "block-save-1"),
    ("block-setting-2", "block-choice-2", "block-save-2"),
    ("block-setting-3", "block-choice-3", "block-save-3"),
];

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
        let settings = self.block_settings(block, member, cx);
        let folded = blocks::is_folded(&self.drawing, block.id, member.copy);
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
                            "block-fold",
                            if folded { "Open" } else { "Fold" },
                            false,
                            move |this, cx| this.fold_block_copy(member, !folded, cx),
                        ))
                        .child(action_button(
                            cx,
                            "block-unlink",
                            "Unlink",
                            false,
                            move |this, cx| this.unlink_block_copy(member, cx),
                        )),
                )
                .child(settings),
        )
    }

    /// A copy's settings: each one's name, its choices (this copy's
    /// chosen), a box to save this copy's values as a choice, and Remove;
    /// then Add Setting.
    fn block_settings(&self, block: &Block, member: BlockMember, cx: &mut Context<Self>) -> Div {
        let (id, copy) = (block.id, member.copy);
        let mut out = div().flex().flex_col().gap(px(5.0)).pt(px(4.0)).child(
            div()
                .text_xs()
                .text_color(rgb(QUIET))
                .child("Settings choose part values for each copy."),
        );
        for (index, setting) in block.settings.iter().enumerate().take(SETTING_IDS.len()) {
            let name = EditTarget::BlockSetting {
                block: id,
                setting: index,
            };
            let save = EditTarget::BlockChoice {
                block: id,
                copy,
                setting: index,
            };
            let chosen = blocks::chosen_index(block, copy, index);
            let choices = setting
                .choices
                .iter()
                .enumerate()
                .map(|(i, c)| Choice::text(c.name.clone(), i))
                .collect();
            out = out
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(self.edit_box(
                            SETTING_IDS[index].0,
                            name,
                            setting.name.clone(),
                            cx,
                            move |this, cx| this.start_block_edit(name, cx),
                        ))
                        .child(action_button_at(
                            cx,
                            "block-setting-remove",
                            index,
                            "Remove",
                            false,
                            move |this, cx| this.remove_block_setting(id, index, cx),
                        )),
                )
                .child(chooser(
                    cx,
                    SETTING_IDS[index].1,
                    choices,
                    chosen,
                    move |this, choice, cx| this.choose_block_setting(id, copy, index, choice, cx),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(div().text_xs().text_color(rgb(QUIET)).child("Save as"))
                        .child(self.edit_box(
                            SETTING_IDS[index].2,
                            save,
                            "new choice…".into(),
                            cx,
                            move |this, cx| this.start_block_edit(save, cx),
                        )),
                );
        }
        if block.settings.len() < SETTING_IDS.len() {
            out = out.child(div().flex().child(action_button(
                cx,
                "block-setting-add",
                "Add Setting",
                false,
                move |this, cx| this.add_block_setting(id, cx),
            )));
        }
        out
    }

    /// Start typing a setting's name, or a new choice's.
    fn start_block_edit(&mut self, target: EditTarget, cx: &mut Context<Self>) {
        let text = match target {
            EditTarget::BlockSetting { block, setting } => self
                .drawing
                .blocks
                .iter()
                .find(|b| b.id == block)
                .and_then(|b| b.settings.get(setting))
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            _ => String::new(),
        };
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target,
            buffer: TextEdit::new(text),
        });
        cx.notify();
    }

    /// Write a typed setting name, or save the copy's values as the typed
    /// choice. Returns whether anything changed.
    pub(crate) fn commit_block_text(&mut self, target: EditTarget, text: &str) -> bool {
        let drawing = Arc::make_mut(&mut self.drawing);
        match target {
            EditTarget::BlockSetting { block, setting } => {
                blocks::rename_setting(drawing, block, setting, text)
            }
            EditTarget::BlockChoice {
                block,
                copy,
                setting,
            } => blocks::save_choice(drawing, block, copy, setting, text),
            _ => false,
        }
    }

    fn add_block_setting(&mut self, block: Uuid, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.push_undo();
        if blocks::add_setting(Arc::make_mut(&mut self.drawing), block).is_none() {
            self.history.undo.pop();
        }
        cx.notify();
    }

    fn remove_block_setting(&mut self, block: Uuid, setting: usize, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.push_undo();
        if !blocks::remove_setting(Arc::make_mut(&mut self.drawing), block, setting) {
            self.history.undo.pop();
        }
        cx.notify();
    }

    fn choose_block_setting(
        &mut self,
        block: Uuid,
        copy: Uuid,
        setting: usize,
        choice: usize,
        cx: &mut Context<Self>,
    ) {
        self.commit_edit(cx);
        self.push_undo();
        if !blocks::choose(
            Arc::make_mut(&mut self.drawing),
            block,
            copy,
            setting,
            choice,
        ) {
            self.history.undo.pop();
        }
        cx.notify();
    }

    /// Make the selected parts a block (named "Block n").
    fn make_block(&mut self, cx: &mut Context<Self>) {
        let selection = self.selection.clone();
        let name = format!("Block {}", self.drawing.blocks.len() + 1);
        self.push_undo();
        let page = self.page_index;
        if blocks::make(Arc::make_mut(&mut self.drawing), page, &selection, &name).is_none() {
            self.history.undo.pop();
        }
        cx.notify();
    }

    /// The block becomes copy `member.copy` as it is now; every other copy
    /// follows.
    fn update_block_copies(&mut self, member: BlockMember, cx: &mut Context<Self>) {
        self.push_undo();
        let drawing = Arc::make_mut(&mut self.drawing);
        if blocks::edit_from_copy(drawing, member.block, member.copy) == 0 {
            self.history.undo.pop();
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
                self.history.undo.pop();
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

    /// Fold copy `member.copy` into one box, or open it.
    fn fold_block_copy(&mut self, member: BlockMember, fold: bool, cx: &mut Context<Self>) {
        self.push_undo();
        let drawing = Arc::make_mut(&mut self.drawing);
        if !blocks::set_folded(drawing, member.block, member.copy, fold) {
            self.history.undo.pop();
        }
        cx.notify();
    }

    /// A click on folded copy `folded`'s box at `p`: picks the whole copy
    /// to move; a double-click opens it.
    pub(crate) fn click_folded(
        &mut self,
        folded: blocks::Folded,
        p: Pt,
        clicks: usize,
        cx: &mut Context<Self>,
    ) {
        self.selection = folded.parts.iter().copied().collect();
        self.show_properties();
        if clicks >= 2 {
            self.push_undo();
            let drawing = Arc::make_mut(&mut self.drawing);
            if !blocks::set_folded(drawing, folded.block, folded.copy, false) {
                self.history.undo.pop();
            }
        } else {
            let reference = self.selection_reference(&self.selection);
            self.drag = Drag::Move {
                start: p,
                reference,
                applied: Pt::ORIGIN,
                recorded: false,
            };
        }
        cx.notify();
    }

    /// Unlink copy `member.copy`: its parts become ordinary parts.
    fn unlink_block_copy(&mut self, member: BlockMember, cx: &mut Context<Self>) {
        self.push_undo();
        if blocks::unlink(Arc::make_mut(&mut self.drawing), member.copy) == 0 {
            self.history.undo.pop();
        }
        cx.notify();
    }
}
