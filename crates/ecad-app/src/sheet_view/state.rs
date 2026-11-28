//! The editor's view of a drawing — page, zoom and pan, open panels, folded
//! library folders and selection — saved with the file so that reopening it
//! looks just as it was left.

use super::*;

impl SheetView {
    /// The margins (left, top, right, bottom) in window pixels between the
    /// window's edges and the area the sheet is drawn in, allowing for the
    /// toolbar, the page tabs and any open panels.
    pub(crate) fn sheet_insets(&self) -> (f32, f32, f32, f32) {
        let left = if self.show_library {
            LIBRARY_WIDTH
        } else {
            24.0
        };
        let right = if self.show_right {
            INSPECTOR_WIDTH
        } else {
            24.0
        };
        (left, TOOLBAR_HEIGHT + 8.0, right, BOTTOM_CHROME + 10.0)
    }

    /// The centre of the area the sheet is drawn in, in window pixels.
    pub(crate) fn sheet_area_centre(&self) -> (f32, f32) {
        let (left, top, right, bottom) = self.sheet_insets();
        (
            left + (self.viewport_w - left - right) / 2.0,
            top + (self.viewport_h - top - bottom) / 2.0,
        )
    }

    /// The sheet millimetre at the centre of the visible area.
    fn centre_model(&self) -> [f64; 2] {
        model_at_screen(
            self.ox,
            self.oy,
            self.zoom,
            self.sheet_h,
            self.sheet_area_centre(),
        )
    }

    /// Snapshot the current view, for saving with the drawing.
    pub(crate) fn capture_view(&self) -> ViewState {
        let mut library_collapsed: Vec<String> = self.library_collapsed.iter().cloned().collect();
        library_collapsed.sort();
        let mut selection: Vec<Uuid> = self.selection.iter().copied().collect();
        selection.sort();
        // While the sheet is fitted to the window, remember "fit" rather than
        // the window's size, so a different window re-fits instead.
        let (centre, zoom) = if self.fits || self.zoom <= 0.0 {
            ([0.0, 0.0], 0.0)
        } else {
            (self.centre_model(), self.zoom)
        };
        ViewState {
            page: self.page_index,
            centre,
            zoom,
            show_library: self.show_library,
            show_inspector: self.show_right,
            inspector_tab: self.right_tab.into(),
            library_collapsed,
            selection,
        }
    }

    /// Restore the view saved in a drawing. The pan is kept as a sheet point and
    /// applied on the next render, once the window size is known.
    pub(crate) fn apply_view_state(&mut self, state: &ViewState) {
        let last_page = self.drawing.pages.len().saturating_sub(1);
        self.page_index = state.page.min(last_page);
        self.show_library = state.show_library;
        self.show_right = state.show_inspector;
        self.right_tab = state.inspector_tab.into();
        self.library_collapsed = state.library_collapsed.iter().cloned().collect();
        self.library_default_collapsed = false;

        let on_page: HashSet<Uuid> = self
            .drawing
            .pages
            .get(self.page_index)
            .map(|page| page.parts.iter().map(|part| part.id).collect())
            .unwrap_or_default();
        self.selection = state
            .selection
            .iter()
            .copied()
            .filter(|id| on_page.contains(id))
            .collect();

        if state.zoom > 0.0 {
            self.zoom = state.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            self.fits = false;
            self.restore_centre = Some(state.centre);
        } else {
            self.fits = true;
            self.restore_centre = None;
        }
        self.view_synced = None;
    }

    /// Apply a saved pan, now that the viewport size is known.
    pub(crate) fn apply_restore_centre(&mut self) {
        let Some(centre) = self.restore_centre.take() else {
            return;
        };
        let (ox, oy) = origin_for_centre(centre, self.zoom, self.sheet_h, self.sheet_area_centre());
        self.ox = ox;
        self.oy = oy;
    }

    /// Keep the drawing's saved view in step with the live view, marking the
    /// drawing dirty when the view has changed so autosave writes it out.
    pub(crate) fn sync_view_state(&mut self) {
        // A drawing without a saved view starts with the library's categories
        // folded, so the sidebar opens tidy rather than fully expanded.
        if self.library_default_collapsed {
            self.ensure_library();
            self.fold_library_categories();
        }

        let state = self.capture_view();
        let moved = match &self.view_synced {
            Some(previous) => !previous.similar(&state),
            None => false,
        };
        let stored_matches = self
            .drawing
            .view
            .as_ref()
            .is_some_and(|stored| stored.similar(&state));
        if !stored_matches {
            Arc::make_mut(&mut self.drawing).view = Some(state.clone());
            if moved {
                self.dirty = true;
            }
        }
        self.view_synced = Some(state);
    }

    /// Fold the library's top-level folders, for a drawing that has no saved
    /// view of its own. If the library has not been scanned yet it is scanned on
    /// the next sync.
    pub(crate) fn fold_library_categories(&mut self) {
        self.library_collapsed.clear();
        match &self.library {
            Some(entries) => {
                for entry in entries {
                    if let Some((top, _)) = entry.rel.split_once('/') {
                        self.library_collapsed.insert(top.to_string());
                    }
                }
                self.library_default_collapsed = false;
            }
            None => self.library_default_collapsed = true,
        }
    }
}

/// The sheet millimetre at a window point, for a view with origin `(ox, oy)`,
/// `zoom` pixels per millimetre and `sheet_h` millimetres tall.
fn model_at_screen(ox: f32, oy: f32, zoom: f32, sheet_h: f32, screen: (f32, f32)) -> [f64; 2] {
    let zoom = zoom.max(0.0001);
    [
        ((screen.0 - ox) / zoom) as f64,
        (sheet_h - (screen.1 - oy) / zoom) as f64,
    ]
}

/// The screen origin that puts `centre` at `screen`, the inverse of
/// [`model_at_screen`].
fn origin_for_centre(centre: [f64; 2], zoom: f32, sheet_h: f32, screen: (f32, f32)) -> (f32, f32) {
    (
        screen.0 - centre[0] as f32 * zoom,
        screen.1 - (sheet_h - centre[1] as f32) * zoom,
    )
}

#[cfg(test)]
mod tests {
    use super::{model_at_screen, origin_for_centre};

    #[test]
    fn a_saved_pan_round_trips_through_the_file() {
        let screen = (500.0, 300.0);
        let (ox, oy) = origin_for_centre([120.0, 80.0], 2.0, 297.0, screen);
        let centre = model_at_screen(ox, oy, 2.0, 297.0, screen);
        assert!((centre[0] - 120.0).abs() < 1e-3, "{centre:?}");
        assert!((centre[1] - 80.0).abs() < 1e-3, "{centre:?}");
    }

    #[test]
    fn the_sheet_point_at_the_centre_tracks_the_origin() {
        // Moving the origin one millimetre left moves the centre point right.
        let centre = model_at_screen(0.0, 0.0, 1.0, 100.0, (50.0, 50.0));
        assert!((centre[0] - 50.0).abs() < 1e-6, "{centre:?}");
        assert!((centre[1] - 50.0).abs() < 1e-6, "{centre:?}");
    }
}
