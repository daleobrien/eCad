//! Footprints following the schematic onto the board (see
//! [`ecad_core::auto_place`]): checked whenever the drawing has changed, the
//! board's changes joining the change that caused them, so one ⌘Z undoes
//! both. The PCB's details can turn it off.

use std::sync::Weak;

use super::cards::option_row;
use super::segmented::{choice_icon, chooser, Choice};
use super::*;
use ecad_core::{auto_place, Board};

impl SheetView {
    /// Bring the board in step with the schematic, if the drawing changed
    /// since the last look.
    pub(crate) fn sync_board(&mut self) {
        if Weak::as_ptr(&self.pcb.synced) == Arc::as_ptr(&self.drawing) {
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
                self.file.dirty = true;
            }
        }
        self.pcb.synced = Arc::downgrade(&self.drawing);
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
        ecad_core::footprints::refresh(&mut self.footprint_cache, &self.drawing, root.as_deref());
    }

    /// Keep the drawing's own copies of the footprints its board uses, as
    /// loaded, so it is saved whole and opens without the library.
    pub(crate) fn keep_footprints(&mut self) {
        self.cache_board_footprints();
        if let Some(kept) = ecad_core::footprints::keep(&self.drawing, &self.footprint_cache) {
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
        let pick = chooser(
            cx,
            "auto-place",
            choices,
            board.auto_place,
            |this, on, cx| this.set_auto_place(on, cx),
        );
        option_row("Placing", pick)
    }

    /// The "Teardrops" row of the PCB's details: on or off.
    pub(crate) fn teardrops_row(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::shown(choice_icon(Icon::TeardropOn), true)
                .tip("On: copper widening from each track into its pad or via, in the Gerbers"),
            Choice::shown(choice_icon(Icon::TeardropOff), false)
                .tip("Off: tracks meet pads and vias squarely"),
        ];
        let pick = chooser(cx, "teardrops", choices, board.teardrops, |this, on, cx| {
            this.set_teardrops(on, cx)
        });
        option_row("Teardrops", pick)
    }

    /// The "Corners" row of the PCB's details: tracks' bends round or sharp.
    pub(crate) fn corners_row(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::shown(choice_icon(Icon::CornersRound), true)
                .tip("Round: each bend in a track made as an arc, where there's room"),
            Choice::shown(choice_icon(Icon::CornersSharp), false)
                .tip("Sharp: tracks bend at a point"),
        ];
        let pick = chooser(
            cx,
            "round-corners",
            choices,
            board.round_corners,
            |this, on, cx| this.set_round_corners(on, cx),
        );
        option_row("Corners", pick)
    }

    /// The "Expand" row of the PCB's details: how far tracks grow into the
    /// free space round them.
    pub(crate) fn expand_row(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        use ecad_core::expand::{FILL, WIDE};
        let choices = vec![
            Choice::shown(choice_icon(Icon::ExpandOff), 0.0)
                .tip("Off: tracks as wide as they're drawn"),
            Choice::shown(choice_icon(Icon::ExpandWide), WIDE).tip(
                "Wide: tracks grow up to 1 mm each side where there's room, sharing it evenly",
            ),
            Choice::shown(choice_icon(Icon::ExpandFill), FILL)
                .tip("Fill: tracks grow until they fill the free space, sharing it evenly"),
        ];
        let pick = chooser(
            cx,
            "expand-tracks",
            choices,
            board.expand_tracks,
            |this, by, cx| this.set_expand_tracks(by, cx),
        );
        option_row("Expand", pick)
    }

    pub(crate) fn set_expand_tracks(&mut self, by: f64, cx: &mut Context<Self>) {
        if self
            .board_ref()
            .is_none_or(|board| board.expand_tracks == by)
        {
            return;
        }
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.expand_tracks = by;
        }
        cx.notify();
    }

    fn set_round_corners(&mut self, on: bool, cx: &mut Context<Self>) {
        if self
            .board_ref()
            .is_none_or(|board| board.round_corners == on)
        {
            return;
        }
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.round_corners = on;
        }
        cx.notify();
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
