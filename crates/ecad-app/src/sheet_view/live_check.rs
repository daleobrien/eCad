//! Design Check as you work: the report on the drawing as it is
//! ([`ecad_core::checks`]), worked out again only when the drawing changes,
//! and what the Check panel's links do: fixes, waivers and showing where a
//! problem is.
//!
//! The report remembers the drawing it was made from by a weak pointer.
//! Changing the drawing (`Arc::make_mut`) moves it, and undo replaces it,
//! so either way the pointer no longer matches and the next look runs the
//! check again. While something is being dragged the last report stands,
//! so dragging stays smooth.

use std::rc::Rc;
use std::sync::Weak;

use super::*;
use ecad_core::checks::{run, Fix, Place, Report};

/// A report, and what it was made from.
pub(crate) struct Checked {
    drawing: Weak<Drawing>,
    footprints: (usize, usize),
    /// The pours' fills when it was made ([`SheetView::fills_made`]).
    filled: usize,
    report: Rc<Report>,
}

/// The last report, and what's being done about a problem in it.
#[derive(Default)]
pub(crate) struct DesignCheck {
    checked: Option<Checked>,
    /// The problem whose waiver reason is being typed, by key.
    waiving: Option<String>,
    /// A problem's fix shown on the sheet as a ghost (its key, and the
    /// fix), added with Return.
    offered: Option<(String, Fix)>,
}

impl DesignCheck {
    /// The last report made, without checking again.
    pub(crate) fn last_report(&self) -> Option<Rc<Report>> {
        self.checked.as_ref().map(|c| c.report.clone())
    }

    /// Whether the reason for waiving problem `key` is being typed.
    pub(super) fn is_waiving(&self, key: &str) -> bool {
        self.waiving.as_deref() == Some(key)
    }

    /// Whether a fix is shown as a ghost.
    pub(super) fn offers_fix(&self) -> bool {
        self.offered.is_some()
    }

    /// Whether it's problem `key`'s.
    pub(super) fn offers_fix_for(&self, key: &str) -> bool {
        self.offered.as_ref().is_some_and(|(of, _)| of == key)
    }

    /// Show `fix`, for problem `key`, if it adds parts, in place of any other.
    fn offer_fix(&mut self, key: &str, fix: Option<&Fix>) {
        self.offered = match fix {
            Some(fix @ Fix::AddParts { .. }) => Some((key.to_string(), fix.clone())),
            _ => None,
        };
    }

    /// The drawing changed, or the fix was turned down.
    pub(super) fn withdraw_fix(&mut self) {
        self.offered = None;
    }

    /// The problem whose fix is shown as a ghost, by key.
    pub(super) fn offered_for(&self) -> Option<String> {
        self.offered.as_ref().map(|(key, _)| key.clone())
    }

    /// Offer `fix`, whatever it does.
    #[cfg(test)]
    pub(super) fn test_offer(&mut self, key: &str, fix: Fix) {
        self.offered = Some((key.into(), fix));
    }
}

impl SheetView {
    /// Design Check's report on the drawing as it is now.
    pub(crate) fn check_report(&mut self) -> Rc<Report> {
        let footprints = self.footprints_loaded();
        let filled = self.fills_made();
        if let Some(checked) = &self.design_check.checked {
            let same = checked
                .drawing
                .upgrade()
                .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing))
                && checked.footprints == footprints
                && checked.filled == filled;
            let dragging = self.schematic.is_dragging() || self.pcb.is_dragging();
            if same || dragging {
                return checked.report.clone();
            }
        }
        let derived = self.derived();
        let fills = self.fills_to_check(&derived.netlist);
        let report = Rc::new(run(
            &self.drawing,
            &derived.footprints,
            fills.as_deref().map(Vec::as_slice),
        ));
        self.design_check.checked = Some(Checked {
            drawing: Arc::downgrade(&self.drawing),
            footprints,
            filled,
            report: report.clone(),
        });
        report
    }

    /// Where a problem is on its sheet, in sheet millimetres.
    pub(crate) fn issue_point(&self, place: &Place) -> Pt {
        match place {
            Place::Sheet { point, .. } => *point,
            Place::Board { page, at } => self
                .drawing
                .pages
                .get(*page)
                .and_then(|p| p.board.as_ref())
                .map(|board| crate::render::board_to_sheet(board, self.pcb.seen_from_below(), *at))
                .unwrap_or(*at),
        }
    }

    /// Show where a problem is.
    pub(crate) fn reveal_issue(&mut self, place: &Place, cx: &mut Context<Self>) {
        let point = self.issue_point(place);
        let part = match place {
            Place::Sheet { part, .. } => *part,
            Place::Board { .. } => None,
        };
        self.reveal(place.page(), point, part, cx);
        if let Place::Board { page, at } = place {
            self.zoom_on_board_issue(*page, *at, point);
        }
    }

    /// A problem on the board: the focus goes to the board, and the view
    /// zooms in on the patch of board round it (never out: a closer view
    /// is kept, just centred).
    fn zoom_on_board_issue(&mut self, page: usize, at: Pt, point: Pt) {
        /// How much board, in board millimetres, the view shows round it.
        const SPAN: f64 = 12.0;
        self.in_pcb = true;
        // Board millimetres to sheet millimetres (the board's drawing scale).
        let scale = self
            .drawing
            .pages
            .get(page)
            .and_then(|p| p.board.as_ref())
            .map(|board| {
                let along = Pt::new(at.x + 1.0, at.y);
                let to = crate::render::board_to_sheet(board, self.pcb.seen_from_below(), along);
                (to.x - point.x).hypot(to.y - point.y)
            })
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0);
        let span = SPAN * scale;
        let area =
            ecad_core::geometry::Rect::new(point.x - span / 2.0, point.y - span / 2.0, span, span);
        let (zoom, ox, oy) = (self.viewport.zoom, self.viewport.ox, self.viewport.oy);
        self.fill_view_with(area);
        if self.viewport.zoom < zoom {
            // Already closer than that: keep the zoom, centred as before.
            (self.viewport.zoom, self.viewport.ox, self.viewport.oy) = (zoom, ox, oy);
        }
    }

    /// Show problem `key` at `place`; a fix that adds parts is shown there
    /// as a ghost, already wired, until **Return** adds it or **Esc** (or
    /// any change but typing that leaves the problem there) dismisses it.
    pub(crate) fn show_issue(
        &mut self,
        place: &Place,
        key: &str,
        fix: Option<&Fix>,
        cx: &mut Context<Self>,
    ) {
        self.design_check.offer_fix(key, fix);
        self.reveal_issue(place, cx);
    }

    /// What was typed changed the drawing, with problem `key`'s fix shown:
    /// show it still, as it is for the drawing now, if the problem's there.
    pub(super) fn offer_fix_again(&mut self, key: &str) {
        let report = self.check_report();
        let fix = report.open.iter().find(|issue| issue.key == key);
        let fix = fix.and_then(|issue| issue.fix.as_ref());
        self.design_check.offer_fix(key, fix);
    }

    /// Add the ghosted fix. Returns whether there was one.
    pub(crate) fn accept_offered_fix(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((_, fix)) = self.design_check.offered.take() else {
            return false;
        };
        self.apply_fix(&fix, cx);
        true
    }

    /// The ghosted fix's parts, on the sheet shown.
    pub(crate) fn fix_ghosts(&self) -> Option<Vec<crate::render::Ghost>> {
        let Some((_, Fix::AddParts { page, parts, .. })) = self.design_check.offered.as_ref()
        else {
            return None;
        };
        if *page != self.page_index {
            return None;
        }
        Some(
            parts
                .iter()
                .map(|part| crate::render::Ghost {
                    bounds: part.bounds(),
                    drawn: crate::render::Drawn::Part(Box::new(part.clone())),
                    to: Pt::ORIGIN,
                    in_place: true,
                })
                .collect(),
        )
    }

    /// Carry out a problem's fix: a change to the drawing, as one undo, or
    /// annotating or routing.
    pub(crate) fn apply_fix(&mut self, fix: &Fix, cx: &mut Context<Self>) {
        match fix {
            Fix::Annotate => self.start_annotate(cx),
            Fix::Route { at, .. } => self.start_route_at(*at, cx),
            _ => {
                self.commit_edit(cx);
                self.edit(|this| fix.apply(Arc::make_mut(&mut this.drawing)));
                cx.notify();
            }
        }
    }

    /// Start typing the reason for waiving problem `key`.
    pub(crate) fn start_waive(&mut self, key: String, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        let reason = self
            .drawing
            .waiver(&key)
            .map(|w| w.reason.clone())
            .unwrap_or_default();
        self.design_check.waiving = Some(key);
        self.typing.begin(EditTarget::Waiver, TextEdit::new(reason));
        cx.notify();
    }

    /// Waive the problem being waived with reason `text`. A waiver needs a
    /// reason, so an empty one waives nothing. Returns whether anything
    /// changed.
    pub(crate) fn commit_waiver(&mut self, text: &str) -> bool {
        let Some(key) = self.design_check.waiving.take() else {
            return false;
        };
        if text.trim().is_empty() {
            return false;
        }
        Arc::make_mut(&mut self.drawing).waive(&key, text)
    }

    /// Take the waiver off problem `key`, as one undo.
    pub(crate) fn unwaive(&mut self, key: &str, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.edit(|this| Arc::make_mut(&mut this.drawing).unwaive(key));
        cx.notify();
    }
}
