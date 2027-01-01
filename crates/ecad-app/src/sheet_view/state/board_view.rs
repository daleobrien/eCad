//! What's picked, pointed at and dragged on the PCB, and how it's seen. What
//! goes together changes together here: putting down what's picked, a press
//! and what it takes hold of, a drag from its start to its end. Working out
//! what is under the pointer needs the drawing, and is the editor's.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Arc, Weak};

use ecad_core::edge_edit::{EdgeId, EdgePart};
use ecad_core::layer_view::default_hidden;
use ecad_core::net_highlight::PadRef;
use ecad_core::track_edit::{move_corner, slide_piece};
use ecad_core::{BoardLayer, Drawing, LayerGroup, LayerMode, LayerView, Pt, ViewState};
use uuid::Uuid;

use crate::sheet_view::arrange_panel::ArrangeSettings;
use crate::sheet_view::click_through::BoardPick;
use crate::sheet_view::electrical_card::Worked;
use crate::sheet_view::layers_panel::FOLDED_AT_FIRST;
use crate::sheet_view::types::{BoardDrag, TrackPiece};

/// What's picked, pointed at and dragged on the PCB, and how it's seen.
pub(crate) struct BoardView {
    /// The drawing as the board was last brought in step with it.
    synced: Weak<Drawing>,
    /// Board items (placements) selected by clicking in the PCB.
    selection: HashSet<Uuid>,
    /// The piece of the selected track picked, if one is.
    track_piece: Option<TrackPiece>,
    /// What the selected track is electrically, as last worked out.
    electrical: RefCell<Option<Worked>>,
    /// Where the Corners card's list is scrolled to.
    corners_scroll: gpui::ScrollHandle,
    /// A track's corners as they were when dragging part of it began.
    track_drag_from: Vec<Pt>,
    /// The track ends (track, corner) on the via being dragged.
    via_drag_ends: Vec<(Uuid, usize)>,
    /// What's under the one thing picked, pressed there again
    /// (`click_through.rs`). Letting go without a drag picks it.
    next_under: Option<BoardPick>,
    /// Where the board was last pressed: only a click there again picks
    /// what's under the one picked.
    last_press: Option<Pt>,
    hover: Option<Uuid>,
    /// The board's outline, or a hole's, is picked (its corners can be
    /// dragged), or has the pointer over it.
    edge: Option<EdgeId>,
    /// The corner or side of it picked.
    edge_part: Option<EdgePart>,
    edge_hover: Option<EdgeId>,
    /// The board is shown as seen from below.
    from_below: bool,
    /// The pad picked on the PCB, whose net is lit up.
    pad: Option<PadRef>,
    drag: BoardDrag,
    /// The pour picked on the board, whose settings show.
    picked_pour: Option<Uuid>,
    /// The keep-out picked on the board, whose settings show.
    picked_keepout: Option<Uuid>,
    /// The placement whose suggested nudge shows as a ghost.
    nudge_shown: Option<Uuid>,
    arrange: ArrangeSettings,
    /// Which PCB layers show, the one worked on, and how the others look.
    layers: LayerView,
    /// The Layers card's groups folded away.
    layer_groups_folded: HashSet<LayerGroup>,
    /// The layer shown on its own (⌥-click), and the layers hidden before,
    /// put back with another ⌥-click.
    layer_solo: Option<(BoardLayer, HashSet<BoardLayer>)>,
}

impl BoardView {
    /// Seen from above, with nothing picked.
    pub(crate) fn new() -> Self {
        Self {
            synced: Weak::new(),
            selection: HashSet::new(),
            track_piece: None,
            electrical: Default::default(),
            corners_scroll: Default::default(),
            track_drag_from: Vec::new(),
            via_drag_ends: Vec::new(),
            next_under: None,
            last_press: None,
            hover: None,
            edge: None,
            edge_part: None,
            edge_hover: None,
            from_below: false,
            pad: None,
            drag: BoardDrag::Idle,
            picked_pour: None,
            picked_keepout: None,
            nudge_shown: None,
            arrange: ArrangeSettings::board(),
            layers: LayerView::default(),
            layer_groups_folded: FOLDED_AT_FIRST.into_iter().collect(),
            layer_solo: None,
        }
    }

    /// Whether the board was last brought in step with `drawing` as it is.
    pub(crate) fn in_step_with(&self, drawing: &Arc<Drawing>) -> bool {
        Weak::as_ptr(&self.synced) == Arc::as_ptr(drawing)
    }

    /// The board has been brought in step with `drawing`.
    pub(crate) fn synced_with(&mut self, drawing: &Arc<Drawing>) {
        self.synced = Arc::downgrade(drawing);
    }

    // MARK: - The selection

    /// The footprints, tracks, vias, texts and drafts selected.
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

    /// `from` is part of `into` now: select that, if it was selected.
    pub(crate) fn merged(&mut self, from: Uuid, into: Uuid) {
        if self.selection.remove(&from) {
            self.selection.insert(into);
        }
    }

    /// Select nothing. The pad, outline, pour or keep-out picked stays.
    pub(crate) fn deselect(&mut self) {
        self.selection.clear();
    }

    /// Select nothing, nor a pad.
    pub(crate) fn let_go(&mut self) {
        self.deselect();
        self.pad = None;
    }

    /// Put down what's selected and dragged, and the pad picked.
    pub(crate) fn put_down(&mut self) {
        self.let_go();
        self.end_drag();
    }

    /// A tool is taken up: put down what's selected and dragged.
    pub(crate) fn clear_for_tool(&mut self) {
        self.deselect();
        self.end_drag();
    }

    /// An outline is about to be drawn: nothing else has one showing.
    pub(crate) fn clear_for_outline(&mut self) {
        self.deselect();
        self.unpick_areas();
    }

    /// Somewhere else is looked at, another sheet or another place.
    pub(crate) fn look_away(&mut self) {
        self.clear_for_tool();
        self.hover = None;
        self.edge = None;
    }

    /// Another drawing is shown.
    pub(crate) fn clear_for_drawing(&mut self) {
        self.look_away();
        self.pad = None;
    }

    /// A press off the board puts down what was held on it.
    pub(crate) fn pressed_elsewhere(&mut self) {
        self.edge = None;
        if !self.selection.is_empty() || self.is_dragging() {
            self.put_down();
        }
    }

    // MARK: - What's picked

    /// The one thing picked on the board, if just one is.
    pub(crate) fn picked(&self) -> Option<BoardPick> {
        if let Some(id) = self.lone_selected() {
            return Some(BoardPick::Item(id));
        }
        match self.selection.is_empty() {
            false => None,
            _ => (self.edge.map(BoardPick::Edge))
                .or(self.picked_keepout.map(BoardPick::Keepout))
                .or(self.picked_pour.map(BoardPick::Pour)),
        }
    }

    /// Pick nothing at all.
    pub(crate) fn unpick_all(&mut self) {
        self.let_go();
        self.track_piece = None;
        self.edge = None;
        self.unpick_areas();
    }

    /// The pad picked, whose net is lit up.
    pub(crate) fn pad(&self) -> Option<PadRef> {
        self.pad
    }

    /// Light the net of `pad`, if there is one there, and of no other.
    pub(crate) fn pick_pad(&mut self, pad: Option<PadRef>) {
        self.pad = pad;
    }

    pub(crate) fn unpick_pad(&mut self) {
        self.pad = None;
    }

    /// The edge picked: the board's outline, or a hole's.
    pub(crate) fn edge(&self) -> Option<EdgeId> {
        self.edge
    }

    /// The corner or side picked of the edge picked.
    pub(crate) fn edge_part(&self) -> Option<EdgePart> {
        self.edge_part.filter(|_| self.edge.is_some())
    }

    /// Pick `part` of the edge picked, or none.
    pub(crate) fn pick_edge_part(&mut self, part: Option<EdgePart>) {
        self.edge_part = part;
    }

    /// Pick `edge`, and nothing else.
    pub(crate) fn select_edge(&mut self, edge: EdgeId) {
        self.edge = Some(edge);
        self.edge_part = None;
        self.deselect();
        self.unpick_areas();
    }

    pub(crate) fn deselect_edge(&mut self) {
        self.edge = None;
    }

    pub(crate) fn picked_pour(&self) -> Option<Uuid> {
        self.picked_pour
    }

    pub(crate) fn picked_keepout(&self) -> Option<Uuid> {
        self.picked_keepout
    }

    /// Pick pour `id`, and no keep-out.
    pub(crate) fn pick_pour(&mut self, id: Uuid) {
        self.picked_pour = Some(id);
        self.picked_keepout = None;
    }

    /// Pick keep-out `id`, and no pour.
    pub(crate) fn pick_keepout(&mut self, id: Uuid) {
        self.picked_pour = None;
        self.picked_keepout = Some(id);
    }

    /// Pick no pour or keep-out.
    pub(crate) fn unpick_areas(&mut self) {
        self.picked_pour = None;
        self.picked_keepout = None;
    }

    pub(crate) fn unpick_keepout(&mut self) {
        self.picked_keepout = None;
    }

    /// Pour `id` is gone.
    pub(crate) fn pour_removed(&mut self, id: Uuid) {
        self.picked_pour = self.picked_pour.filter(|picked| *picked != id);
    }

    /// The piece picked of the track selected, when it was picked.
    pub(crate) fn track_piece(&self) -> Option<TrackPiece> {
        self.track_piece
    }

    pub(crate) fn unpick_piece(&mut self) {
        self.track_piece = None;
    }

    /// The piece picked is a track of its own now.
    pub(crate) fn piece_split_off(&mut self) {
        if let Some(piece) = self.track_piece.as_mut() {
            piece.index = 0;
        }
    }

    // MARK: - Pressing and pointing

    /// A press at `bp`, with `next_under` for letting go without a drag to
    /// pick: puts down the pad, the outline and the piece picked, for what's
    /// pressed to take their place. The edge that was picked.
    pub(crate) fn press(&mut self, bp: Pt, next_under: Option<BoardPick>) -> Option<EdgeId> {
        self.pad = None;
        self.next_under = next_under;
        self.last_press = Some(bp);
        self.track_piece = None;
        self.edge.take()
    }

    /// The press picked something itself: letting go picks nothing else.
    pub(crate) fn press_picked(&mut self) {
        self.next_under = None;
    }

    /// The press is over: what it was to pick, if it was only a click.
    pub(crate) fn take_next_under(&mut self) -> Option<BoardPick> {
        self.next_under.take()
    }

    /// Where the board was last pressed.
    pub(crate) fn last_press(&self) -> Option<Pt> {
        self.last_press
    }

    /// The footprint outlined, with the pointer over it.
    pub(crate) fn hover(&self) -> Option<Uuid> {
        self.hover
    }

    /// Outline the footprint `id`, or none.
    pub(crate) fn hover_over(&mut self, id: Option<Uuid>) {
        self.hover = id;
    }

    /// The edge the pointer is over.
    pub(crate) fn edge_hover(&self) -> Option<EdgeId> {
        self.edge_hover
    }

    /// The pointer is over the footprint `hover`, or an `edge`.
    /// Whether that's a change.
    pub(crate) fn point_at(&mut self, hover: Option<Uuid>, edge: Option<EdgeId>) -> bool {
        let changed = self.hover != hover || self.edge_hover != edge;
        self.hover = hover;
        self.edge_hover = edge;
        changed
    }

    /// The pointer has left the board. Whether it was over something.
    pub(crate) fn point_away(&mut self) -> bool {
        self.hover.take().is_some() | self.edge_hover.take().is_some()
    }

    // MARK: - Dragging

    pub(crate) fn drag(&self) -> BoardDrag {
        self.drag
    }

    pub(crate) fn is_dragging(&self) -> bool {
        !matches!(self.drag, BoardDrag::Idle)
    }

    /// A press takes hold of something: `drag`, not yet moved.
    pub(crate) fn begin_drag(&mut self, drag: BoardDrag) {
        self.drag = drag;
    }

    /// Nothing is being dragged any more.
    pub(crate) fn end_drag(&mut self) {
        self.via_drag_ends.clear();
        self.drag = BoardDrag::Idle;
    }

    /// The drag has changed the board, with its undo step kept: what follows
    /// is part of that step.
    pub(crate) fn drag_recorded(&mut self) {
        match &mut self.drag {
            BoardDrag::Move { recorded, .. }
            | BoardDrag::Turn { recorded, .. }
            | BoardDrag::Corner { recorded, .. }
            | BoardDrag::Edge { recorded, .. }
            | BoardDrag::EdgeBend { recorded, .. }
            | BoardDrag::AreaMove { recorded, .. }
            | BoardDrag::TrackPiece { recorded, .. }
            | BoardDrag::TrackCorner { recorded, .. }
            | BoardDrag::Via { recorded, .. }
            | BoardDrag::PourCorner { recorded, .. } => *recorded = true,
            BoardDrag::Idle
            | BoardDrag::Nudge { .. }
            | BoardDrag::Band { .. }
            | BoardDrag::EdgeMiddle { .. } => {}
        }
    }

    /// What's being moved went `delta` further, on a grid of `grid`.
    pub(crate) fn moved_by(&mut self, delta: Pt, grid: f64) {
        if let BoardDrag::Move { applied, pitch, .. } | BoardDrag::Edge { applied, pitch, .. } =
            &mut self.drag
        {
            *applied += delta;
            *pitch = grid;
        }
        self.drag_recorded();
    }

    /// The handle turning a footprint is at `to` now.
    pub(crate) fn turned_to(&mut self, to: Pt) {
        if let BoardDrag::Turn { at, .. } = &mut self.drag {
            *at = to;
        }
    }

    /// Carry a route drag on to `bp`. Whether one is going.
    pub(crate) fn drag_route(&mut self, bp: Pt) -> bool {
        let BoardDrag::Nudge { at, .. } = &mut self.drag else {
            return false;
        };
        *at = bp;
        true
    }

    /// The band is drawn on to `bp`, with `ids` inside it.
    pub(crate) fn band_to(&mut self, bp: Pt, ids: HashSet<Uuid>) {
        if let BoardDrag::Band { current, .. } = &mut self.drag {
            *current = bp;
        }
        self.selection = ids;
    }

    /// The footprints a drag is moving or turning, once it has.
    pub(crate) fn dragged_placements(&self) -> Option<HashSet<Uuid>> {
        matches!(
            self.drag,
            BoardDrag::Move { recorded: true, .. } | BoardDrag::Turn { recorded: true, .. }
        )
        .then(|| self.selection.clone())
    }

    /// Take hold of corner `index` of track `id`, whose corners are `points`.
    pub(crate) fn hold_track_corner(
        &mut self,
        id: Uuid,
        index: usize,
        points: Vec<Pt>,
        pitch: f64,
    ) {
        self.track_piece = None;
        self.track_drag_from = points;
        self.begin_drag(BoardDrag::TrackCorner {
            id,
            index,
            recorded: false,
            pitch,
        });
    }

    /// Pick `piece` of a track whose corners are `points`, pressed at
    /// `start`, and take hold of it.
    pub(crate) fn hold_track_piece(
        &mut self,
        piece: TrackPiece,
        points: Vec<Pt>,
        start: Pt,
        pitch: f64,
    ) {
        self.track_piece = Some(piece);
        self.track_drag_from = points;
        self.begin_drag(BoardDrag::TrackPiece {
            id: piece.id,
            index: piece.index,
            start,
            recorded: false,
            pitch,
        });
    }

    /// The track part of which is dragged to `bp`, its corners then, and
    /// whether it has been moved before.
    pub(crate) fn track_dragged_to(&self, bp: Pt) -> Option<(Uuid, Vec<Pt>, bool)> {
        match self.drag {
            BoardDrag::TrackPiece {
                id,
                index,
                start,
                recorded,
                pitch,
            } => {
                let offset = (bp - start).snapped(pitch);
                let points = slide_piece(&self.track_drag_from, index, offset);
                Some((id, points, recorded))
            }
            BoardDrag::TrackCorner {
                id,
                index,
                recorded,
                pitch,
            } => {
                let points = move_corner(&self.track_drag_from, index, bp.snapped(pitch));
                Some((id, points, recorded))
            }
            _ => None,
        }
    }

    /// Let go of part of a track: the track, if it moved, its piece no
    /// longer picked.
    pub(crate) fn let_go_of_track(&mut self) -> Option<Uuid> {
        let (BoardDrag::TrackPiece {
            id, recorded: true, ..
        }
        | BoardDrag::TrackCorner {
            id, recorded: true, ..
        }) = self.drag
        else {
            return None;
        };
        self.track_piece = None;
        Some(id)
    }

    /// Take hold of via `id`, at `from` and pressed at `start`, with the
    /// track `ends` on it.
    pub(crate) fn hold_via(
        &mut self,
        id: Uuid,
        (start, from): (Pt, Pt),
        ends: Vec<(Uuid, usize)>,
        pitch: f64,
    ) {
        self.via_drag_ends = ends;
        self.begin_drag(BoardDrag::Via {
            id,
            start,
            from,
            recorded: false,
            pitch,
        });
    }

    /// The track ends that go with the via being dragged.
    pub(crate) fn via_ends(&self) -> &[(Uuid, usize)] {
        &self.via_drag_ends
    }

    /// Let go of a via: the tracks it took along, if it moved.
    pub(crate) fn let_go_of_via(&mut self) -> Vec<Uuid> {
        let ends = std::mem::take(&mut self.via_drag_ends);
        if !matches!(self.drag, BoardDrag::Via { recorded: true, .. }) {
            return Vec::new();
        }
        let mut tracks: Vec<Uuid> = ends.into_iter().map(|(track, _)| track).collect();
        tracks.dedup();
        tracks
    }

    // MARK: - How it's seen

    /// Whether the board is shown as seen from below.
    pub(crate) fn seen_from_below(&self) -> bool {
        self.from_below
    }

    /// See the board from its other face.
    pub(crate) fn turn_over(&mut self) {
        self.from_below = !self.from_below;
    }

    /// Which layers show, the one last picked, and how the others look.
    pub(crate) fn layers(&self) -> &LayerView {
        &self.layers
    }

    /// `layer` is the one picked to work on.
    pub(crate) fn layer_picked(&mut self, layer: BoardLayer) {
        self.layers.active = layer;
    }

    /// Show the layers not worked on as `mode` says.
    pub(crate) fn show_others(&mut self, mode: LayerMode) {
        self.layers.mode = mode;
    }

    /// Hide or show `layer`.
    pub(crate) fn toggle_layer(&mut self, layer: BoardLayer) {
        self.layer_solo = None;
        self.layers.toggle(layer);
    }

    /// Hide or show `layers`, all at once.
    pub(crate) fn toggle_layers(&mut self, layers: &[BoardLayer]) {
        self.layer_solo = None;
        self.layers.toggle_all(layers);
    }

    /// Show `layer` alone of `all` the board has, or if it is already, put
    /// back what showed before.
    pub(crate) fn toggle_solo(&mut self, layer: BoardLayer, all: &[BoardLayer]) {
        let before = match self.layer_solo.take() {
            Some((solo, before)) if solo == layer => {
                self.layers.hidden = before;
                return;
            }
            Some((_, before)) => {
                self.layers.solo(layer, all);
                before
            }
            None => self.layers.solo(layer, all),
        };
        self.layer_solo = Some((layer, before));
    }

    /// Whether `layer` is shown on its own.
    pub(crate) fn is_solo(&self, layer: BoardLayer) -> bool {
        self.layer_solo
            .as_ref()
            .is_some_and(|(solo, _)| *solo == layer)
    }

    /// Show the board as a drawing was `saved` showing it.
    pub(crate) fn show_as_saved(&mut self, saved: &ViewState) {
        self.layers.hidden = match &saved.hidden_layers {
            Some(hidden) => hidden.iter().copied().collect(),
            // Older files named the drawing layers shown besides the
            // silkscreen; the rest of those start hidden.
            None => {
                let mut hidden = default_hidden();
                for &layer in &saved.board_layers {
                    hidden.remove(&BoardLayer::Front(layer));
                    hidden.remove(&BoardLayer::Back(layer));
                }
                hidden
            }
        };
        self.layers.mode = LayerMode::from_saved(saved.layer_mode, saved.layer_grey);
        self.layer_solo = None;
        self.from_below = saved.board.from_below;
        if let Some(active) = saved.board.active_layer {
            self.layers.active = active;
        }
    }

    // MARK: - Cards

    /// The Layers card's groups folded away.
    pub(crate) fn folded_groups(&self) -> &HashSet<LayerGroup> {
        &self.layer_groups_folded
    }

    pub(crate) fn toggle_group(&mut self, group: LayerGroup) {
        if !self.layer_groups_folded.remove(&group) {
            self.layer_groups_folded.insert(group);
        }
    }

    /// Fold the groups a drawing was `saved` with folded, or those folded at
    /// first.
    pub(crate) fn fold_as_saved(&mut self, saved: Option<&[LayerGroup]>) {
        self.layer_groups_folded = match saved {
            Some(folded) => folded.iter().copied().collect(),
            None => FOLDED_AT_FIRST.into_iter().collect(),
        };
    }

    /// The placement whose suggested nudge shows.
    pub(crate) fn nudge_shown(&self) -> Option<Uuid> {
        self.nudge_shown
    }

    /// Show the nudge suggested for placement `id`, or put it away.
    pub(crate) fn toggle_nudge(&mut self, id: Uuid) {
        self.nudge_shown = (self.nudge_shown != Some(id)).then_some(id);
    }

    pub(crate) fn hide_nudge(&mut self) {
        self.nudge_shown = None;
    }

    /// Arrange's settings for the board.
    pub(crate) fn arrange(&self) -> &ArrangeSettings {
        &self.arrange
    }

    pub(crate) fn arrange_mut(&mut self) -> &mut ArrangeSettings {
        &mut self.arrange
    }

    /// What the last track asked about is electrically, for its card to keep.
    pub(crate) fn electrical(&self) -> &RefCell<Option<Worked>> {
        &self.electrical
    }

    pub(crate) fn corners_scroll(&self) -> &gpui::ScrollHandle {
        &self.corners_scroll
    }
}

#[cfg(test)]
impl BoardView {
    /// As if the board had never been pressed, so the next press there isn't
    /// a second one.
    pub(crate) fn forget_press(&mut self) {
        self.last_press = None;
    }
}
