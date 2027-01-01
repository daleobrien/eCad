//! The board's selection: editing board and placement fields, finding the
//! footprint, edge, corner or copper under a point, and rotating, nudging,
//! flipping and deleting what is selected.

use super::click_through::BoardPick;
use super::*;
use ecad_core::board_shape::ring_sides;
use ecad_core::edge_edit::{self, EdgeId};

impl SheetView {
    pub(crate) fn start_board_field_edit(&mut self, field: BoardField, cx: &mut Context<Self>) {
        let buffer = self
            .board_ref()
            .map(|board| match field {
                BoardField::Scale => format!("{}", board.scale),
                BoardField::Width => format!("{}", board.outline_bounds().w),
                BoardField::Height => format!("{}", board.outline_bounds().h),
            })
            .unwrap_or_default();
        self.schematic.end_drag();
        self.typing
            .begin(EditTarget::BoardField(field), TextEdit::new(buffer));
        cx.notify();
    }

    pub(crate) fn start_placement_field_edit(
        &mut self,
        id: Uuid,
        field: PlacementField,
        cx: &mut Context<Self>,
    ) {
        let buffer = self
            .board_ref()
            .and_then(|board| board.placements.iter().find(|p| p.id == id))
            .map(|placement| match field {
                PlacementField::Rotation => super::board_multi::degrees(placement.rotation),
                PlacementField::X => super::net_edit::number(placement.offset.x),
                PlacementField::Y => super::net_edit::number(placement.offset.y),
            })
            .unwrap_or_default();
        self.schematic.end_drag();
        self.typing.begin(
            EditTarget::PlacementField { id, field },
            TextEdit::new(buffer),
        );
        cx.notify();
    }

    /// Resize the board's outline to `w`×`h`, keeping its top-left corner.
    pub(crate) fn resize_board(&mut self, w: Option<f64>, h: Option<f64>) -> bool {
        if w.is_some_and(|v| v <= 0.0) || h.is_some_and(|v| v <= 0.0) {
            return false;
        }
        let Some(board) = self.board_mut() else {
            return false;
        };
        let b = board.outline_bounds();
        let nw = w.unwrap_or(b.w);
        let nh = h.unwrap_or(b.h);
        if (nw - b.w).abs() < 1e-9 && (nh - b.h).abs() < 1e-9 {
            return false;
        }
        if board.is_rectangle() {
            board.outline =
                ecad_core::Board::rectangle(ecad_core::Size::new(nw, nh), Pt::new(b.x, b.y));
        } else {
            let sx = nw / b.w.max(1e-9);
            let sy = nh / b.h.max(1e-9);
            for p in &mut board.outline {
                p.x = b.x + (p.x - b.x) * sx;
                p.y = b.y + (p.y - b.y) * sy;
            }
        }
        // Its curves were the old outline's: they stay as straight sides.
        board.shape.clear();
        true
    }

    pub(crate) fn set_placement_side(&mut self, id: Uuid, bottom: bool, cx: &mut Context<Self>) {
        let ids = HashSet::from([id]);
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.set_side(&ids, bottom);
        }
        // Routes it carries, or now lands on, are laid again.
        self.reflow_moved(&ids, cx);
        cx.notify();
    }

    pub(crate) fn board_ref(&self) -> Option<&ecad_core::Board> {
        self.drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.board.as_ref())
    }

    pub(crate) fn board_mut(&mut self) -> Option<&mut ecad_core::Board> {
        self.file.mark_dirty();
        let index = self.page_index;
        Arc::make_mut(&mut self.drawing)
            .pages
            .get_mut(index)?
            .board
            .as_mut()
    }

    /// The board point under sheet point `sheet`, seen from above or below.
    pub(crate) fn board_point(&self, sheet: Pt) -> Option<Pt> {
        let board = self.board_ref()?;
        let p = Pt::new(
            (sheet.x - board.origin.x) / board.scale,
            (sheet.y - board.origin.y) / board.scale,
        );
        Some(if self.pcb.seen_from_below() {
            board.seen_from_below(p)
        } else {
            p
        })
    }

    pub(crate) fn board_contains(&self, sheet: Pt) -> bool {
        self.board_ref()
            .is_some_and(|board| self.board_is_endless() || board.frame().contains(sheet))
    }

    pub(crate) fn ensure_board_footprints(&mut self) {
        if self.board_ref().is_none() {
            return;
        }
        let root = crate::library_location::library_root();
        ecad_core::footprints::refresh(&mut self.footprint_cache, &self.drawing, root.as_deref());
    }

    /// The footprints under `bp`, the one a click picks first: those on the
    /// face that stands out ([`Self::face_strength`]; when neither does, the
    /// one worked on, as it's in front, or else the one looked at), and on a face those with a pad there, then the
    /// smallest. One `bp` is only just outside counts when it's inside none.
    pub(crate) fn board_placements_at(&self, bp: Pt) -> Vec<Uuid> {
        let Some(board) = self.board_ref() else {
            return Vec::new();
        };
        use ecad_core::BoardLayer;
        let front = match self.active_layer() {
            BoardLayer::Copper(CopperLayer::Top) | BoardLayer::Front(_) => false,
            BoardLayer::Copper(CopperLayer::Bottom) | BoardLayer::Back(_) => true,
            _ => self.pcb.seen_from_below(),
        };
        let first_face = if self.face_strength(!front) > self.face_strength(front) {
            !front
        } else {
            front
        };
        let areas: Vec<(&ecad_core::BoardPlacement, Rect)> = board
            .placements
            .iter()
            .rev()
            .map(|placement| {
                // One whose footprint can't be found stands in a small box.
                let area = match self.footprint_cache.get(&placement.footprint) {
                    Some(Some(footprint)) => footprint.placed_bounds(placement),
                    _ => placement.world_rect(Footprint::MISSING),
                };
                (placement, area)
            })
            .filter(|(_, area)| area.inset(0.5).contains(bp))
            .collect();
        let inside = areas.iter().any(|(_, area)| area.contains(bp));
        let mut found: Vec<(bool, bool, f64, Uuid)> = areas
            .into_iter()
            .filter(|(_, area)| !inside || area.contains(bp))
            .map(|(placement, area)| {
                (
                    placement.is_bottom() != first_face,
                    self.pad_of(placement, bp).is_none(),
                    area.w * area.h,
                    placement.id,
                )
            })
            .collect();
        found.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
        found.into_iter().map(|(.., id)| id).collect()
    }

    /// How strongly the bottom face (or the top) is drawn, by its copper and
    /// silkscreen: nothing when both are hidden, less in grey.
    fn face_strength(&self, bottom: bool) -> f32 {
        use ecad_core::{BoardLayer, FootprintLayer};
        let copper = if bottom {
            CopperLayer::Bottom
        } else {
            CopperLayer::Top
        };
        let layers = self.shown_layers();
        [
            BoardLayer::Copper(copper),
            BoardLayer::of_drawing(FootprintLayer::Silk, bottom),
        ]
        .into_iter()
        .filter_map(|layer| {
            let grey = if layers.greys(layer) { 0.5 } else { 1.0 };
            Some(layers.alpha(layer)? * grey)
        })
        .fold(0.0, f32::max)
    }

    /// Whether the board was last pressed at `bp`, within a few pixels.
    pub(crate) fn pressed_there(&self, bp: Pt) -> bool {
        self.pcb
            .last_press()
            .is_some_and(|at| at.distance(bp) <= self.board_reach(4.0))
    }

    /// The footprint to outline with the pointer at `bp`: the one a click
    /// picks, or the one selected when the click goes on to something else.
    pub(crate) fn board_hover_at(&self, bp: Pt) -> Option<Uuid> {
        let stack = self.board_placements_at(bp);
        let next = self
            .pcb
            .picked()
            .filter(|_| self.pressed_there(bp))
            .and_then(|picked| self.board_next_under(picked, bp));
        if let Some(BoardPick::Item(id)) = next {
            if stack.contains(&id) {
                return Some(id);
            }
        }
        stack
            .iter()
            .find(|&&id| *self.pcb.selection() == HashSet::from([id]))
            .or(stack.first())
            .copied()
    }

    /// The edge within a few pixels of `bp` (board millimetres), the nearest:
    /// the board's outline, or a hole's.
    pub(crate) fn board_edge_at(&self, bp: Pt) -> Option<EdgeId> {
        let board = self.board_ref().filter(|_| !self.board_is_endless())?;
        let reach = self.board_reach(6.0);
        let holes = board.cutouts.iter().filter(|c| c.is_area());
        std::iter::once(EdgeId::Outline)
            .chain(holes.map(|c| EdgeId::Cutout(c.id)))
            .filter_map(|edge| {
                let sides = ring_sides(board.edge_ring(edge)?);
                let gaps = sides.map(|(a, b)| Geometry::distance_to_segment(bp, a, b));
                Some((edge, gaps.min_by(f64::total_cmp)?))
            })
            .filter(|(_, gap)| *gap <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(edge, _)| edge)
    }

    /// The corner of `edge` within a few pixels of `bp`.
    pub(crate) fn edge_corner_at(&self, edge: EdgeId, bp: Pt) -> Option<usize> {
        let board = self.board_ref()?;
        let reach = self.board_reach(6.0);
        let corners = board.edge(edge)?;
        let gaps = corners.iter().map(|c| c.at.distance(bp)).enumerate();
        gaps.filter(|(_, gap)| *gap <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The side of `edge` whose middle's handle is within a few pixels of `bp`.
    pub(crate) fn edge_middle_at(&self, edge: EdgeId, bp: Pt) -> Option<usize> {
        let board = self.board_ref()?;
        let corners = board.edge(edge)?;
        let reach = self.board_reach(6.0);
        let room = self.board_reach(crate::render::MIDDLE_ROOM as f64);
        edge_edit::middles(&corners, room)
            .map(|(side, at)| (side, at.distance(bp)))
            .filter(|(_, gap)| *gap <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(side, _)| side)
    }

    pub(crate) fn rotate_board_selection(&mut self, cx: &mut Context<Self>) {
        if self.pcb.selection().is_empty() {
            return;
        }
        let ids = self.pcb.selection().clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.turn_items(&ids, std::f64::consts::FRAC_PI_2);
            // Footprint drafts turn together, about their middle.
            board.rotate_drafts(&ids);
        }
        self.reflow_moved(&ids, cx);
        cx.notify();
    }

    pub(crate) fn nudge_board_selection(&mut self, d: Pt, cx: &mut Context<Self>) {
        if self.pcb.selection().is_empty() {
            return;
        }
        let ids = self.pcb.selection().clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.move_items(&ids, d);
        }
        self.reflow_moved(&ids, cx);
        cx.notify();
    }

    pub(crate) fn flip_board_selection(&mut self, cx: &mut Context<Self>) {
        if self.pcb.selection().is_empty() {
            return;
        }
        let ids = self.pcb.selection().clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.flip_items(&ids);
        }
        self.reflow_moved(&ids, cx);
        cx.notify();
    }

    /// The via under `bp`.
    pub(crate) fn board_via_at(&self, bp: Pt) -> Option<Uuid> {
        let reach = self.board_reach(4.0);
        let vias = &self.board_ref()?.vias;
        vias.iter()
            .rev()
            .find(|via| via.at.distance(bp) <= via.diameter / 2.0 + reach)
            .map(|via| via.id)
    }

    /// The track or via under `bp` a click picks first.
    pub(crate) fn board_copper_at(&self, bp: Pt) -> Option<Uuid> {
        self.board_coppers_at(bp).first().copied()
    }

    /// The tracks and via under `bp`, the via first, then as they're drawn:
    /// the layer worked on, then from the face looked at to the other.
    pub(crate) fn board_coppers_at(&self, bp: Pt) -> Vec<Uuid> {
        let Some(board) = self.board_ref() else {
            return Vec::new();
        };
        let reach = self.board_reach(4.0);
        let mut layers = board.layers();
        if self.pcb.seen_from_below() {
            layers.reverse();
        }
        let active = self.active_layer();
        layers.sort_by_key(|&layer| ecad_core::BoardLayer::Copper(layer) != active);
        let mut found: Vec<Uuid> = self.board_via_at(bp).into_iter().collect();
        for layer in layers {
            for track in board.tracks.iter().rev().filter(|t| t.layer == layer) {
                let near = track.width / 2.0 + reach;
                if track
                    .segments()
                    .into_iter()
                    .any(|(a, b)| Geometry::distance_to_segment(bp, a, b) <= near)
                {
                    found.push(track.id);
                }
            }
        }
        found
    }

    pub(crate) fn delete_board_selection(&mut self, cx: &mut Context<Self>) {
        // A picked piece of a track goes on its own.
        if self.delete_track_piece() {
            cx.notify();
            return;
        }
        if self.pcb.selection().is_empty() {
            return;
        }
        let ids = self.pcb.selection().clone();
        let removed = self.edit(|this| {
            this.board_mut()
                .is_some_and(|board| !board.delete_items(&ids).is_empty())
        });
        if removed {
            self.pcb.deselect();
        }
        cx.notify();
    }
}
