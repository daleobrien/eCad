//! Editing part of a track on the PCB. Click a track to select it; then its
//! corners show handles. Pressing a selected track again picks the piece
//! under the pointer (its details then offer Delete, Split and a width of
//! its own), and dragging slides that piece across while its neighbours
//! stretch; dragging a handle moves that corner. Letting go tidies the
//! track.

use super::*;
use ecad_core::track_edit::{move_corner, nearest_on, piece_at, slide_piece};
use ecad_core::Track;

impl SheetView {
    /// The track selected on its own, if one is.
    pub(crate) fn lone_track(&self) -> Option<&Track> {
        let mut ids = self.pcb.selection.iter();
        let id = *ids.next()?;
        if ids.next().is_some() {
            return None;
        }
        self.board_ref()?.tracks.iter().find(|t| t.id == id)
    }

    /// The piece picked, while its track is still selected on its own and
    /// still has that piece.
    pub(crate) fn picked_piece(&self) -> Option<TrackPiece> {
        let piece = self.pcb.track_piece?;
        let track = self.lone_track()?;
        (track.id == piece.id && piece.index + 1 < track.points.len()).then_some(piece)
    }

    /// `pixels` on screen, in board millimetres.
    pub(crate) fn board_reach(&self, pixels: f64) -> f64 {
        let scale = self.board_ref().map_or(1.0, |board| board.scale);
        pixels / (self.viewport.zoom.max(0.0001) as f64 * scale)
    }

    /// A press at `bp` on the track selected on its own: on a corner, start
    /// moving it; on a piece, pick it and start sliding it. Whether the
    /// press was on that track.
    pub(crate) fn press_selected_track(&mut self, bp: Pt, pitch: f64) -> bool {
        let Some(track) = self.lone_track() else {
            return false;
        };
        let (id, points, width) = (track.id, track.points.clone(), track.width);
        // A via on the track is picked itself, not the track's corner there.
        if self.board_via_at(bp).is_some() {
            return false;
        }
        let reach = self.board_reach(5.0);
        let corner = points
            .iter()
            .position(|p| p.distance(bp) <= reach.max(width / 2.0));
        if let Some(index) = corner {
            self.pcb.track_piece = None;
            self.pcb.track_drag_from = points;
            self.pcb.drag = BoardDrag::TrackCorner {
                id,
                index,
                recorded: false,
                pitch,
            };
            return true;
        }
        let Some(index) = piece_at(&points, bp, width / 2.0 + reach) else {
            return false;
        };
        let at = nearest_on(&points, bp).map_or(bp, |(q, _)| q);
        self.pcb.track_piece = Some(TrackPiece { id, index, at });
        self.pcb.track_drag_from = points;
        self.pcb.drag = BoardDrag::TrackPiece {
            id,
            index,
            start: bp,
            recorded: false,
            pitch,
        };
        true
    }

    /// Drag the piece or corner being dragged to `bp`. Whether the track
    /// changed.
    pub(crate) fn drag_track_part(&mut self, bp: Pt) -> bool {
        let (id, points, recorded) = match self.pcb.drag {
            BoardDrag::TrackPiece {
                id,
                index,
                start,
                recorded,
                pitch,
            } => {
                let offset = (bp - start).snapped(pitch);
                (
                    id,
                    slide_piece(&self.pcb.track_drag_from, index, offset),
                    recorded,
                )
            }
            BoardDrag::TrackCorner {
                id,
                index,
                recorded,
                pitch,
            } => {
                let to = bp.snapped(pitch);
                (
                    id,
                    move_corner(&self.pcb.track_drag_from, index, to),
                    recorded,
                )
            }
            _ => return false,
        };
        let unchanged = self
            .board_ref()
            .and_then(|board| board.tracks.iter().find(|t| t.id == id))
            .is_none_or(|track| track.points == points);
        if unchanged {
            return false;
        }
        if !recorded {
            self.push_undo();
        }
        if let Some(track) = self
            .board_mut()
            .and_then(|board| board.tracks.iter_mut().find(|t| t.id == id))
        {
            track.points = points;
        }
        if let BoardDrag::TrackPiece { recorded, .. } | BoardDrag::TrackCorner { recorded, .. } =
            &mut self.pcb.drag
        {
            *recorded = true;
        }
        true
    }

    /// Letting go of part of a track: tidy it if it moved.
    pub(crate) fn end_track_drag(&mut self) {
        if let BoardDrag::TrackPiece {
            id, recorded: true, ..
        }
        | BoardDrag::TrackCorner {
            id, recorded: true, ..
        } = self.pcb.drag
        {
            self.pcb.track_piece = None;
            self.tidy_board_tracks(&[id]);
        }
    }

    /// A press at `bp` on via `id`: get ready to drag it, the tracks ending
    /// on it following.
    pub(crate) fn press_via(&mut self, id: Uuid, bp: Pt, pitch: f64) {
        let Some(board) = self.board_ref() else {
            return;
        };
        let Some(from) = board.vias.iter().find(|v| v.id == id).map(|v| v.at) else {
            return;
        };
        self.pcb.via_drag_ends = board.ends_on_via(id);
        self.pcb.drag = BoardDrag::Via {
            id,
            start: bp,
            from,
            recorded: false,
            pitch,
        };
    }

    /// Drag the via being dragged to `bp`, by whole steps of its pitch from
    /// where it was. Whether it moved.
    pub(crate) fn drag_via(&mut self, bp: Pt) -> bool {
        let BoardDrag::Via {
            id,
            start,
            from,
            recorded,
            pitch,
        } = self.pcb.drag
        else {
            return false;
        };
        let to = from + (bp - start).snapped(pitch);
        let at = self
            .board_ref()
            .and_then(|board| board.vias.iter().find(|v| v.id == id))
            .map(|v| v.at);
        if at.is_none_or(|at| at == to) {
            return false;
        }
        if !recorded {
            self.push_undo();
        }
        let ends = std::mem::take(&mut self.pcb.via_drag_ends);
        if let Some(board) = self.board_mut() {
            board.move_via(id, &ends, to);
        }
        self.pcb.via_drag_ends = ends;
        if let BoardDrag::Via { recorded, .. } = &mut self.pcb.drag {
            *recorded = true;
        }
        true
    }

    /// Letting go of a via: tidy the tracks it took along, if it moved.
    pub(crate) fn end_via_drag(&mut self) {
        let ends = std::mem::take(&mut self.pcb.via_drag_ends);
        if let BoardDrag::Via { recorded: true, .. } = self.pcb.drag {
            let mut tracks: Vec<Uuid> = ends.into_iter().map(|(track, _)| track).collect();
            tracks.dedup();
            if !tracks.is_empty() {
                self.tidy_board_tracks(&tracks);
            }
        }
    }

    /// Take the picked piece out of its track. Whether there was one.
    pub(crate) fn delete_track_piece(&mut self) -> bool {
        let Some(piece) = self.picked_piece() else {
            return false;
        };
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.delete_piece(piece.id, piece.index);
        }
        self.pcb.track_piece = None;
        self.pcb.selection.clear();
        true
    }

    /// Split the picked piece's track where the piece was picked.
    pub(crate) fn split_at_piece(&mut self, cx: &mut Context<Self>) {
        let Some(piece) = self.picked_piece() else {
            return;
        };
        self.edit(|this| {
            this.board_mut()
                .and_then(|board| board.split_track(piece.id, piece.at))
                .is_some()
        });
        self.pcb.track_piece = None;
        cx.notify();
    }
}
