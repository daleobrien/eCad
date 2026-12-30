//! Drawing a new footprint on the PCB (see [`ecad_core::draft`]). The pad
//! tools drop a pad, or a grid of pads, at each click; the drawing tools
//! draw on the chosen footprint layer and face: a line or rectangle from two
//! clicks, a circle from its centre and a point on it, an arc through three
//! points. **Save Footprint…** saves the selected pads and drawing to the
//! library.

use super::*;
use ecad_core::draft::{line_width, BoardDraft, DraftItem, PadKind};
use ecad_core::FootprintGraphic;

/// A tool for drawing a footprint.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum DraftTool {
    Pad(PadKind),
    Grid,
    Shape(PrimitiveKind),
}

/// What a footprint tool draws on and with.
pub(crate) struct DraftSettings {
    pub(crate) layer: ecad_core::FootprintLayer,
    /// Drawing on the back face.
    pub(crate) back: bool,
    pub(crate) grid: ecad_core::draft::PadGrid,
    pub(crate) grid_kind: PadKind,
}

impl Default for DraftSettings {
    fn default() -> Self {
        Self {
            layer: ecad_core::FootprintLayer::Silk,
            back: false,
            grid: Default::default(),
            grid_kind: PadKind::ThroughHole,
        }
    }
}

impl DraftTool {
    /// How many clicks draw one of the tool's shapes.
    fn clicks(self) -> usize {
        match self {
            DraftTool::Shape(PrimitiveKind::Arc3pt) => 3,
            DraftTool::Shape(_) => 2,
            _ => 1,
        }
    }
}

/// Footprint drawing is on a 0.05 mm grid; ⌥ for 0.01 mm.
pub(super) fn draft_pitch(alt: bool) -> f64 {
    if alt {
        0.01
    } else {
        0.05
    }
}

/// The primitive drawn through `points` with a drawing tool, once there are
/// enough of them.
pub(crate) fn draft_shape(kind: PrimitiveKind, points: &[Pt]) -> Option<Primitive> {
    let points = match (kind, points) {
        (PrimitiveKind::Rectangle, [a, b]) => vec![*a, Pt::new(b.x, a.y), *b, Pt::new(a.x, b.y)],
        (PrimitiveKind::Arc3pt, [a, b, c]) => vec![*a, *b, *c],
        (PrimitiveKind::Line | PrimitiveKind::Circle2pt, [a, b]) => vec![*a, *b],
        _ => return None,
    };
    let degenerate = points.windows(2).all(|w| w[0].distance(w[1]) < 1e-9);
    (!degenerate).then(|| Primitive::new(kind, points))
}

impl SheetView {
    /// Pick up `tool`, or put it away if it's already in hand.
    pub(crate) fn toggle_draft_tool(&mut self, tool: DraftTool, cx: &mut Context<Self>) {
        let again = self.tool.draft() == Some(tool);
        self.set_draft_tool((!again).then_some(tool), cx);
    }

    pub(crate) fn set_draft_tool(&mut self, tool: Option<DraftTool>, cx: &mut Context<Self>) {
        if let Some(tool) = tool {
            if self.tool.is_route() {
                self.toggle_routing(cx);
            }
            let line = Stroke::default();
            self.take_up(Tool::Draft { tool, line });
            // The tool's settings show in the PCB's details.
            self.show_properties();
        } else if self.tool.draft().is_some() {
            self.tool = Tool::Select;
        }
        cx.notify();
    }

    /// A click on the board with a footprint tool in hand.
    pub(crate) fn draft_click(&mut self, sheet: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let (Some(tool), Some(bp)) = (self.tool.draft(), self.board_point(sheet)) else {
            return;
        };
        let at = bp.snapped(draft_pitch(ev.modifiers.alt));
        match tool {
            DraftTool::Pad(kind) => {
                let number = self.board_ref().map_or(1, |b| b.next_pad_number());
                self.add_drafts(vec![BoardDraft::pad(kind.pad(at, number))]);
            }
            DraftTool::Grid => {
                let number = self.board_ref().map_or(1, |b| b.next_pad_number());
                let pads = self.draft.grid.pads(self.draft.grid_kind, at, number);
                self.add_drafts(pads.into_iter().map(BoardDraft::pad).collect());
            }
            DraftTool::Shape(kind) => {
                let Some(line) = self.tool.draft_mut() else {
                    return;
                };
                line.points.push(at);
                if line.points.len() >= tool.clicks() {
                    let points = std::mem::take(&mut line.points);
                    if let Some(mut item) = draft_shape(kind, &points) {
                        item.line_width = line_width(self.draft.layer);
                        self.add_drafts(vec![BoardDraft::graphic(FootprintGraphic {
                            layer: self.draft.layer,
                            back: self.draft.back,
                            item,
                        })]);
                    }
                }
            }
        }
        cx.notify();
    }

    /// Follow the pointer with the shape being drawn.
    pub(crate) fn draft_move(&mut self, sheet: Pt, alt: bool, cx: &mut Context<Self>) {
        let cursor = self
            .board_point(sheet)
            .map(|bp| bp.snapped(draft_pitch(alt)));
        if let Some(line) = self.tool.draft_mut().filter(|line| line.cursor != cursor) {
            line.cursor = cursor;
            cx.notify();
        }
    }

    /// Esc while drawing: drop the clicks so far, or put the tool away.
    pub(crate) fn draft_escape(&mut self, cx: &mut Context<Self>) {
        match self.tool.draft_mut() {
            Some(line) if !line.points.is_empty() => {
                line.points.clear();
                cx.notify();
            }
            _ => self.set_draft_tool(None, cx),
        }
    }

    /// The shape being drawn, through the clicks so far and the pointer.
    pub(crate) fn draft_preview(&self) -> Option<Primitive> {
        let Tool::Draft {
            tool: DraftTool::Shape(kind),
            line,
        } = &self.tool
        else {
            return None;
        };
        let kind = *kind;
        let mut points = line.points.clone();
        points.push(line.cursor?);
        // An arc with only two points so far shows as a line.
        let kind = if kind == PrimitiveKind::Arc3pt && points.len() < 3 {
            PrimitiveKind::Line
        } else {
            kind
        };
        let mut item = draft_shape(kind, &points)?;
        item.line_width = line_width(self.draft.layer);
        Some(item)
    }

    /// Put `drafts` on the board, as one undo step, and select them.
    fn add_drafts(&mut self, drafts: Vec<BoardDraft>) {
        if drafts.is_empty() {
            return;
        }
        self.push_undo();
        let ids: HashSet<Uuid> = drafts.iter().map(|d| d.id).collect();
        if let Some(board) = self.board_mut() {
            board.drafts.extend(drafts);
        }
        self.pcb.selection = ids;
    }

    /// The draft nearest `bp` (board millimetres), within picking distance.
    pub(crate) fn board_draft_at(&self, bp: Pt) -> Option<Uuid> {
        let board = self.board_ref()?;
        let reach =
            f64::from(PICK_PIXELS) / (f64::from(self.viewport.zoom.max(0.0001)) * board.scale);
        board
            .drafts
            .iter()
            .rev()
            .map(|d| (d.id, d.distance_to(bp)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// How many of the selected board items are drafts.
    pub(crate) fn selected_drafts(&self) -> usize {
        self.board_ref().map_or(0, |board| {
            board
                .drafts
                .iter()
                .filter(|d| self.pcb.selection.contains(&d.id))
                .count()
        })
    }

    /// The draft selected on its own, if one is.
    pub(crate) fn lone_draft(&self) -> Option<&BoardDraft> {
        let mut ids = self.pcb.selection.iter();
        let id = *ids.next()?;
        if ids.next().is_some() {
            return None;
        }
        self.board_ref()?.drafts.iter().find(|d| d.id == id)
    }

    /// Change draft `id` with `change`, as one undo step.
    pub(crate) fn change_draft(
        &mut self,
        id: Uuid,
        change: impl FnOnce(&mut DraftItem),
        cx: &mut Context<Self>,
    ) {
        self.push_undo();
        if let Some(draft) = self
            .board_mut()
            .and_then(|board| board.drafts.iter_mut().find(|d| d.id == id))
        {
            change(&mut draft.item);
        }
        cx.notify();
    }

    /// Save the selected drafts as a footprint in the library's
    /// `Footprints` folder, under a name chosen in the save dialog.
    pub(crate) fn save_footprint(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.board_ref() else {
            return;
        };
        let ids = self.pcb.selection.clone();
        let Some(footprint) = board.footprint_of(&ids, "Footprint") else {
            return;
        };
        let root = crate::library_location::library_root();
        let directory = root
            .as_ref()
            .map(|root| root.join("Footprints"))
            .filter(|dir| ecad_core::disk::is_dir(dir))
            .or_else(|| root.clone())
            .unwrap_or_else(|| crate::file_dialogs::folder_of(None));
        let suggested = format!("Footprint.{}", ecad_core::footprints::EXTENSION);
        let receiver = crate::file_dialogs::save_as(&directory, &suggested, cx);
        cx.spawn(async move |this, cx| {
            let Some(path) = receiver.await else {
                return;
            };
            let path = if path.extension().is_some() {
                path
            } else {
                path.with_extension(ecad_core::footprints::EXTENSION)
            };
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let footprint = Footprint {
                name: name.clone(),
                ..footprint
            };
            if let Err(error) = ecad_core::document::save_footprint(&footprint, &path) {
                this.update(cx, |view, cx| {
                    view.problem(format!("Could not save {}: {error:#}", path.display()));
                    cx.notify();
                })
                .ok();
                return;
            }
            cx.update(|app| {
                this.update(app, |view, cx| {
                    // Look it up afresh next time, as saved, and list it;
                    // it replaces the drawing's own copy of one so named.
                    if ecad_core::footprints::keeps(&view.drawing, &name) {
                        ecad_core::footprints::replace(
                            Arc::make_mut(&mut view.drawing),
                            &footprint,
                        );
                    }
                    view.footprint_cache.remove(&name);
                    view.library.entries = None;
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::draft_shape;
    use ecad_core::{PrimitiveKind, Pt};

    #[test]
    fn shapes_are_drawn_from_their_clicks() {
        let (a, b) = (Pt::new(0.0, 0.0), Pt::new(2.0, 1.0));
        let rect = draft_shape(PrimitiveKind::Rectangle, &[a, b]).unwrap();
        assert_eq!(rect.points.len(), 4);
        assert_eq!(rect.points[1], Pt::new(2.0, 0.0));
        assert!(draft_shape(PrimitiveKind::Arc3pt, &[a, b]).is_none());
        assert!(draft_shape(PrimitiveKind::Line, &[a, a]).is_none());
        let circle = draft_shape(PrimitiveKind::Circle2pt, &[a, b]).unwrap();
        assert_eq!(circle.points, vec![a, b]);
    }
}
