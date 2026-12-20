//! Footprints following the schematic onto the board (see
//! [`ecad_core::auto_place`]): checked whenever the drawing has changed, the
//! board's changes joining the change that caused them, so one ⌘Z undoes
//! both. The PCB's details can turn it off.

use std::sync::Weak;

use super::segmented::{choice_icon, chooser, Choice};
use super::*;
use ecad_core::{auto_place, Board};

impl SheetView {
    /// Bring the board in step with the schematic, if the drawing changed
    /// since the last look.
    pub(crate) fn sync_board(&mut self) {
        if Weak::as_ptr(&self.board_synced) == Arc::as_ptr(&self.drawing) {
            return;
        }
        self.cache_board_footprints();
        let cache = &self.footprint_cache;
        let bounds = |name: &str| {
            cache
                .get(name)
                .and_then(|f| f.as_ref())
                .map(|f| f.keep_out())
        };
        if let Some(board) = auto_place::synced(&self.drawing, bounds) {
            if let Some(index) = self.drawing.board_page_index() {
                Arc::make_mut(&mut self.drawing).pages[index].board = Some(board);
                self.dirty = true;
            }
        }
        self.board_synced = Arc::downgrade(&self.drawing);
    }

    /// Look up every footprint the schematic's parts and the board name:
    /// the drawing's own copy first, then the library's.
    pub(crate) fn cache_board_footprints(&mut self) {
        let mut names = ecad_core::footprints::used_names(&self.drawing);
        names.retain(|name| !self.footprint_cache.contains_key(name));
        if names.is_empty() {
            return;
        }
        let root = crate::library_location::library_root();
        for name in names {
            let found = ecad_core::footprints::look_up(&self.drawing, root.as_deref(), &name);
            self.footprint_cache.insert(name, found);
        }
    }

    /// Keep the drawing's own copies of the footprints its board uses, as
    /// loaded, so it is saved whole and opens without the library.
    pub(crate) fn keep_footprints(&mut self) {
        self.cache_board_footprints();
        let cache = &self.footprint_cache;
        let kept =
            ecad_core::footprints::kept(&self.drawing, |name| cache.get(name).cloned().flatten());
        if kept != self.drawing.footprints {
            Arc::make_mut(&mut self.drawing).footprints = kept;
        }
    }

    /// The "Placing" row of the PCB's details: automatic or by hand.
    pub(crate) fn placing_row(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::shown(choice_icon(Icon::PlaceAuto), true)
                .tip("Automatic: new parts with footprints appear on the board by themselves"),
            Choice::shown(choice_icon(Icon::PlaceByHand), false)
                .tip("By hand: the board changes only when you change it"),
        ];
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(90.0)).text_sm().child("Placing"))
            .child(chooser(
                cx,
                "auto-place",
                choices,
                board.auto_place,
                |this, on, cx| this.set_auto_place(on, cx),
            ))
    }

    /// The "Teardrops" row of the PCB's details: on or off.
    pub(crate) fn teardrops_row(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::shown(choice_icon(Icon::TeardropOn), true)
                .tip("On: copper widening from each track into its pad or via, in the Gerbers"),
            Choice::shown(choice_icon(Icon::TeardropOff), false)
                .tip("Off: tracks meet pads and vias squarely"),
        ];
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(90.0)).text_sm().child("Teardrops"))
            .child(chooser(
                cx,
                "teardrops",
                choices,
                board.teardrops,
                |this, on, cx| this.set_teardrops(on, cx),
            ))
    }

    fn set_teardrops(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.board_ref().is_none_or(|board| board.teardrops == on) {
            return;
        }
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.teardrops = on;
        }
        cx.notify();
    }

    fn set_auto_place(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.board_ref().is_none_or(|board| board.auto_place == on) {
            return;
        }
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.auto_place = on;
        }
        cx.notify();
    }
}
