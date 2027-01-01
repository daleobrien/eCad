//! What's picked, pointed at and dragged on the schematic, as
//! [`BoardView`](super::BoardView) is for the board. Working out what is
//! under the pointer needs the drawing, and is the editor's.

use std::collections::{HashMap, HashSet};

use ecad_core::follow::Follow;
use ecad_core::ItemRef;
use uuid::Uuid;

use crate::sheet_view::arrange_panel::ArrangeSettings;
use crate::sheet_view::types::Drag;

/// What's picked, pointed at and dragged on the schematic.
pub(crate) struct Schematic {
    selection: HashSet<Uuid>,
    hover: Option<Uuid>,
    /// A swappable pin under the pointer and its twin's pin under it, lit
    /// on the sheet: each placed unit and pin number.
    pins_lit: Vec<(Uuid, i32)>,
    drag: Drag,
    /// The wiring that follows the parts being dragged.
    follow: Option<Follow>,
    /// The wire, net label or pin picked, whose net is lit.
    net_pick: Option<ItemRef>,
    /// Arrange's settings, for several selected parts.
    arrange: ArrangeSettings,
}

impl Schematic {
    /// With nothing picked.
    pub(crate) fn new() -> Self {
        Self {
            selection: HashSet::new(),
            hover: None,
            pins_lit: Vec::new(),
            drag: Drag::Idle,
            follow: None,
            net_pick: None,
            arrange: ArrangeSettings::schematic(),
        }
    }

    // MARK: - The selection

    /// The parts, wires and shapes selected.
    pub(crate) fn selection(&self) -> &HashSet<Uuid> {
        &self.selection
    }

    /// The one selected on its own, if one is.
    pub(crate) fn lone_selected(&self) -> Option<Uuid> {
        let mut ids = self.selection.iter();
        let id = *ids.next()?;
        ids.next().is_none().then_some(id)
    }

    /// Select `ids` in place of what was.
    pub(crate) fn select(&mut self, ids: HashSet<Uuid>) {
        self.selection = ids;
    }

    pub(crate) fn select_only(&mut self, id: Uuid) {
        self.select(HashSet::from([id]));
    }

    /// A press takes hold of `id`: with all that's selected if it is, else
    /// alone.
    pub(crate) fn select_held(&mut self, id: Uuid) {
        if !self.selection.contains(&id) {
            self.select_only(id);
        }
    }

    /// A shift-click on `id`: add it, or take it out.
    pub(crate) fn toggle_selected(&mut self, id: Uuid) {
        if !self.selection.remove(&id) {
            self.selection.insert(id);
        }
    }

    /// Select only those selected that `keep` says yes to.
    pub(crate) fn keep_selected(&mut self, keep: impl FnMut(&Uuid) -> bool) {
        self.selection.retain(keep);
    }

    /// Tidying joined wires: those selected are now part of the ones
    /// `merged` gives for them.
    pub(crate) fn merged(&mut self, merged: &HashMap<Uuid, Uuid>) {
        self.selection = self
            .selection
            .iter()
            .map(|id| merged.get(id).copied().unwrap_or(*id))
            .collect();
    }

    /// Select nothing. The net picked stays lit.
    pub(crate) fn deselect(&mut self) {
        self.selection.clear();
    }

    /// Something else is looked at: `ids`, selected, and nothing else
    /// pointed at or dragged.
    pub(crate) fn look_at(&mut self, ids: HashSet<Uuid>) {
        self.select(ids);
        self.hover = None;
        self.end_drag();
    }

    /// Somewhere else is looked at, such as another sheet.
    pub(crate) fn look_away(&mut self) {
        self.look_at(HashSet::new());
    }

    /// Put down all that's selected, pointed at and dragged, and the net
    /// picked: the board was pressed, or another drawing is shown.
    pub(crate) fn clear(&mut self) {
        self.look_away();
        self.net_pick = None;
    }

    /// Undo or redo left only `there` on the sheet.
    pub(crate) fn now_there(&mut self, there: &HashSet<Uuid>) {
        self.keep_selected(|id| there.contains(id));
        self.hover = None;
        self.end_drag();
    }

    /// The wire, net label or pin picked, whose net is lit.
    pub(crate) fn net_pick(&self) -> Option<ItemRef> {
        self.net_pick
    }

    /// Light the net of `item`, if there is one there, and of no other.
    /// Whether there is.
    pub(crate) fn pick_net(&mut self, item: Option<ItemRef>) -> bool {
        self.net_pick = item;
        item.is_some()
    }

    pub(crate) fn unpick_net(&mut self) {
        self.net_pick = None;
    }

    // MARK: - Pointing

    /// What the pointer is over.
    pub(crate) fn hover(&self) -> Option<Uuid> {
        self.hover
    }

    /// The pointer is over `hover`, or nothing. Whether that's a change.
    pub(crate) fn point_at(&mut self, hover: Option<Uuid>) -> bool {
        let changed = self.hover != hover;
        self.hover = hover;
        changed
    }

    /// The pins lit for swapping.
    pub(crate) fn pins_lit(&self) -> &[(Uuid, i32)] {
        &self.pins_lit
    }

    /// Light `pins`, and no others. Whether that's a change.
    pub(crate) fn light_pins(&mut self, pins: Vec<(Uuid, i32)>) -> bool {
        let changed = self.pins_lit != pins;
        self.pins_lit = pins;
        changed
    }

    // MARK: - Dragging

    pub(crate) fn drag(&self) -> &Drag {
        &self.drag
    }

    pub(crate) fn is_dragging(&self) -> bool {
        !matches!(self.drag, Drag::Idle)
    }

    /// A press takes hold of something: `drag`, not yet moved.
    pub(crate) fn begin_drag(&mut self, drag: Drag) {
        self.drag = drag;
    }

    /// The pointer moved: the drag as it was, for
    /// [`drag_on`](Self::drag_on) to be given as it is now. Until then
    /// nothing is being dragged.
    pub(crate) fn take_drag(&mut self) -> Drag {
        std::mem::replace(&mut self.drag, Drag::Idle)
    }

    /// The drag goes on, as `drag`.
    pub(crate) fn drag_on(&mut self, drag: Drag) {
        self.drag = drag;
    }

    /// Nothing is being dragged any more.
    pub(crate) fn end_drag(&mut self) {
        self.drag = Drag::Idle;
    }

    /// `follow` is the wiring to follow what's dragged.
    pub(crate) fn follow_with(&mut self, follow: Option<Follow>) {
        self.follow = follow;
    }

    /// The wiring following what's dragged, to move or to finish with.
    pub(crate) fn take_follow(&mut self) -> Option<Follow> {
        self.follow.take()
    }

    // MARK: - Arrange

    pub(crate) fn arrange(&self) -> &ArrangeSettings {
        &self.arrange
    }

    pub(crate) fn arrange_mut(&mut self) -> &mut ArrangeSettings {
        &mut self.arrange
    }
}
