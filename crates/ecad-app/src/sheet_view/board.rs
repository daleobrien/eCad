//! The board's selection: editing board and placement fields, finding the
//! footprint, edge, corner or copper under a point, and rotating, nudging,
//! flipping and deleting what is selected.

use super::*;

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
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::BoardField(field),
            buffer: TextEdit::new(buffer),
        });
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
                PlacementField::Rotation => {
                    format!("{:.1}", placement.rotation.to_degrees().rem_euclid(360.0))
                }
                PlacementField::X => format!("{:.3}", placement.offset.x),
                PlacementField::Y => format!("{:.3}", placement.offset.y),
            })
            .unwrap_or_default();
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::PlacementField { id, field },
            buffer: TextEdit::new(buffer),
        });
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
        true
    }

    pub(crate) fn set_placement_side(&mut self, id: Uuid, bottom: bool, cx: &mut Context<Self>) {
        self.push_undo();
        if let Some(board) = self.board_mut() {
            if let Some(placement) = board.placements.iter_mut().find(|p| p.id == id) {
                placement.side = if bottom {
                    Some(CopperLayer::Bottom)
                } else {
                    None
                };
            }
        }
        // Routes it carries, or now lands on, are laid again.
        self.reflow_moved(&HashSet::from([id]), cx);
        cx.notify();
    }

    pub(crate) fn board_ref(&self) -> Option<&ecad_core::Board> {
        self.drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.board.as_ref())
    }

    pub(crate) fn board_mut(&mut self) -> Option<&mut ecad_core::Board> {
        self.dirty = true;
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
        Some(if self.board_from_below {
            board.seen_from_below(p)
        } else {
            p
        })
    }

    pub(crate) fn board_contains(&self, sheet: Pt) -> bool {
        self.board_ref()
            .is_some_and(|board| self.board_is_endless() || rect_contains(board.frame(), sheet))
    }

    pub(crate) fn ensure_board_footprints(&mut self) {
        let names: Vec<String> = match self.board_ref() {
            Some(board) => board
                .placements
                .iter()
                .map(|placement| placement.footprint.clone())
                .collect(),
            None => return,
        };
        let root = crate::library_location::library_root();
        for name in names {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                self.footprint_cache.entry(name.clone())
            {
                entry.insert(ecad_core::footprints::look_up(
                    &self.drawing,
                    root.as_deref(),
                    &name,
                ));
            }
        }
    }

    pub(crate) fn board_placement_at(&self, bp: Pt) -> Option<Uuid> {
        let board = self.board_ref()?;
        for placement in board.placements.iter().rev() {
            // One whose footprint can't be found stands in a small box.
            let area = match self.footprint_cache.get(&placement.footprint) {
                Some(Some(footprint)) => footprint.placed_bounds(placement),
                _ => placement.world_rect(Footprint::MISSING),
            };
            if rect_contains(area.inset(0.5), bp) {
                return Some(placement.id);
            }
        }
        None
    }

    /// Whether `bp` (board millimetres) is on the outline's edge, within a
    /// few pixels.
    pub(crate) fn board_edge_at(&self, bp: Pt) -> bool {
        let Some(board) = self.board_ref() else {
            return false;
        };
        let reach = 6.0 / (self.zoom.max(0.0001) as f64 * board.scale);
        let n = board.outline.len();
        n >= 2
            && (0..n).any(|i| {
                let (a, b) = (board.outline[i], board.outline[(i + 1) % n]);
                Geometry::distance_to_segment(bp, a, b) <= reach
            })
    }

    pub(crate) fn board_corner_at(&self, bp: Pt) -> Option<usize> {
        let board = self.board_ref()?;
        let reach = 6.0 / (self.zoom.max(0.0001) as f64 * board.scale);
        board
            .outline
            .iter()
            .enumerate()
            .map(|(i, p)| (i, p.distance(bp)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, _)| i)
    }

    pub(crate) fn rotate_board_selection(&mut self, cx: &mut Context<Self>) {
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            for placement in &mut board.placements {
                if ids.contains(&placement.id) && !placement.locked {
                    placement.rotation = (placement.rotation + std::f64::consts::FRAC_PI_2)
                        .rem_euclid(std::f64::consts::TAU);
                }
            }
            // Footprint drafts turn together, about their middle.
            board.rotate_drafts(&ids);
        }
        self.reflow_moved(&ids, cx);
        cx.notify();
    }

    pub(crate) fn nudge_board_selection(&mut self, d: Pt, cx: &mut Context<Self>) {
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            for placement in &mut board.placements {
                if ids.contains(&placement.id) && !placement.locked {
                    placement.offset += d;
                }
            }
            for draft in &mut board.drafts {
                if ids.contains(&draft.id) {
                    draft.move_by(d);
                }
            }
        }
        self.reflow_moved(&ids, cx);
        cx.notify();
    }

    pub(crate) fn flip_board_selection(&mut self, cx: &mut Context<Self>) {
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            for placement in &mut board.placements {
                if ids.contains(&placement.id) {
                    placement.side = if placement.is_bottom() {
                        None
                    } else {
                        Some(CopperLayer::Bottom)
                    };
                }
            }
        }
        self.reflow_moved(&ids, cx);
        cx.notify();
    }

    /// The track or via under `bp`, top copper first.
    pub(crate) fn board_copper_at(&self, bp: Pt) -> Option<Uuid> {
        let board = self.board_ref()?;
        let reach = 4.0 / (self.zoom.max(0.0001) as f64 * board.scale);
        for via in board.vias.iter().rev() {
            if via.at.distance(bp) <= via.diameter / 2.0 + reach {
                return Some(via.id);
            }
        }
        for layer in board.layers().into_iter().rev() {
            for track in board.tracks.iter().rev() {
                if track.layer != layer {
                    continue;
                }
                for (a, b) in track.segments() {
                    if Geometry::distance_to_segment(bp, a, b) <= track.width / 2.0 + reach {
                        return Some(track.id);
                    }
                }
            }
        }
        None
    }

    pub(crate) fn delete_board_selection(&mut self, cx: &mut Context<Self>) {
        // A picked piece of a track goes on its own.
        if self.delete_track_piece() {
            cx.notify();
            return;
        }
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        let mut removed = false;
        if let Some(board) = self.board_mut() {
            let before = board.tracks.len() + board.vias.len() + board.drafts.len();
            board.tracks.retain(|t| !ids.contains(&t.id));
            board.vias.retain(|v| !ids.contains(&v.id));
            board.drafts.retain(|d| !ids.contains(&d.id));
            removed = board.tracks.len() + board.vias.len() + board.drafts.len() != before;
        }
        if removed {
            self.board_selection.clear();
        } else {
            self.undo.pop();
        }
        cx.notify();
    }
}
