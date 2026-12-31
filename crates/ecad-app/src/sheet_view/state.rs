//! The editor's view of a drawing — page, each sheet's zoom and pan, open
//! panels, folded library folders and selection — saved with the file. Reopening it
//! looks as it was left, but with each sheet fitted to the window.

use super::*;
use crate::focus::Focus;
use ecad_core::model::Cards;
use ecad_core::{BoardLayer, LayerGroup};

impl SheetView {
    pub fn new(
        drawing: Drawing,
        display_name: String,
        path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Self {
        let saved = drawing.view.clone();
        let file_mark = path
            .as_ref()
            .and_then(|path| ecad_core::file_mark::FileMark::read(path).unwrap_or_default());
        // Saved again the way it was.
        let save_text = path.as_ref().is_some_and(ecad_core::document::is_text_file);
        let mut this = Self {
            drawing: Arc::new(drawing),
            page_index: 0,
            display_name,
            message: None,
            message_timed: false,
            focus: cx.focus_handle(),
            tab_stops: Default::default(),
            selection: HashSet::new(),
            hover: None,
            pin_lit: Vec::new(),
            drag: Drag::Idle,
            history: Default::default(),
            drawing_id: Uuid::new_v4(),
            pasted: None,
            editing: None,
            ink_color: RGBA::INK,
            ink_width: 0.5,
            ink_style: LineStyle::Solid,
            show_left: false,
            show_right: true,
            activity: Activity::Library,
            palettes: crate::palettes::Palettes::default(),
            workspace_focus: None,
            workspace_kept: crate::palettes::Palettes::default(),
            palette_drag: None,
            library: LibraryPanel::new(saved.is_none()),
            open_menu: None,
            composed: None,
            command_palette: None,
            examples: None,
            recent_commands: command_palette::load_recent(),
            footprint_cache: HashMap::new(),
            library_edit: None,
            edit_close_confirm: false,
            draft: Default::default(),
            net_pick: None,
            page_menu: None,
            parts_field_original: None,
            open: OpenCards::default(),
            derived_cache: Default::default(),
            checked: None,
            waiving: None,
            pours: Default::default(),
            pour_shade: Default::default(),
            notch_note: None,
            stitch_pitch: 5.0,
            stitch_preview: None,
            connections_tab: Default::default(),
            connections_scroll: Default::default(),
            connections_list: gpui::UniformListScrollHandle::new(),
            compare: None,
            timeline: Default::default(),
            branches: Default::default(),
            interface_note: None,
            offered_fix: None,
            knows_note: None,
            annotating: None,
            tidy: Default::default(),
            replacing: None,
            pin_table: None,
            arrange: arrange_panel::ArrangeSettings::schematic(),
            text_drag: false,
            tool: Tool::Select,
            mini_toolbar_on: crate::mini_toolbar::chosen(),
            mini_click: None,
            layer_look: crate::layer_look::chosen(),
            sheet_theme: crate::sheet_theme::chosen(),
            theme_menu: None,
            sheet_theme_menu: None,
            pan_mode: false,
            viewport: Viewport::default(),
            last_bounds: None,
            page_views: Vec::new(),
            view_synced: None,
            schematic_toolbar: crate::toolbar::Layout::load(
                crate::toolbar::ToolbarContext::Schematic,
            ),
            pcb_toolbar: crate::toolbar::Layout::load(crate::toolbar::ToolbarContext::Pcb),
            toolbar_popup: None,
            text_shape: match cfg!(test) {
                true => Default::default(),
                false => crate::text_shape::TextShape::chosen(),
            },
            text_hold: None,
            layer_hold: None,
            layer_scroll: gpui::ScrollHandle::new(),
            pin_menu: None,
            swap_menu: None,
            swap_from: None,
            in_pcb: false,
            follow: None,
            caret_on: true,
            caret_blink: None,
            file: DrawingFile {
                path,
                dirty: false,
                as_text: save_text,
                autosave_scheduled: false,
                save_turn: 0,
                asked_to_leave: false,
                mark: file_mark,
                changed: false,
                view_saved: None,
            },
            pcb: BoardView {
                synced: std::sync::Weak::new(),
                selection: HashSet::new(),
                track_piece: None,
                electrical: Default::default(),
                corners_scroll: Default::default(),
                track_drag_from: Vec::new(),
                via_drag_ends: Vec::new(),
                next_under: None,
                last_press: None,
                hover: None,
                outline_selected: false,
                outline_hover: false,
                from_below: false,
                pad: None,
                drag: BoardDrag::Idle,
                picked_pour: None,
                picked_keepout: None,
                nudge_shown: None,
                arrange: arrange_panel::ArrangeSettings::board(),
                layers: ecad_core::LayerView::default(),
                layer_groups_folded: layers_panel::FOLDED_AT_FIRST.into_iter().collect(),
                layer_solo: None,
            },
            routing: Routing {
                layer: CopperLayer::Top,
                engine: crate::route_engine::chosen(),
                loosened: Default::default(),
                push_aside: crate::push_aside::chosen(),
                swap_stage: Arc::default(),
                lay_when_done: crate::lay_when_done::chosen(),
                choice: crate::route_choice::RouteChoice::chosen(),
                picked_connections: Vec::new(),
                session: None,
                suggesting: None,
                candidates: None,
                improving: None,
                job: None,
                jobs_started: 0,
                sketch: None,
                nudge: Default::default(),
                reflow: Default::default(),
                routability_before: None,
                show_topo: false,
                show_congestion: false,
                open_bundles: Vec::new(),
                bundle_ratsnest: true,
                lay_note: None,
                note_timed: None,
                note_turn: 0,
            },
        };
        if let Some(state) = saved {
            this.open_view_state(&state);
        }
        this
    }

    /// The margins (left, top, right, bottom) in window pixels between the
    /// window's edges and the area the sheet is drawn in, allowing for the
    /// toolbar, the page tabs and any open panels.
    pub(crate) fn sheet_insets(&self) -> (f32, f32, f32, f32) {
        let left = if self.left_shown() {
            ACTIVITY_BAR_WIDTH + LEFT_PANEL_WIDTH
        } else {
            ACTIVITY_BAR_WIDTH + 24.0
        };
        let right = if self.show_right {
            INSPECTOR_WIDTH
        } else {
            24.0
        };
        (left, TOOLBAR_HEIGHT + 8.0, right, BOTTOM_CHROME + 10.0)
    }

    /// Zoom to fit: the selection if there is one (on the PCB, the board),
    /// otherwise everything drawn on the sheet. Pressing Fit again with the same selection
    /// goes back to the view from before the fit, even after zooming or
    /// panning in between. With a different selection it fits that instead,
    /// and going back still returns to the view from before the first fit.
    pub(crate) fn zoom_to_fit(&mut self) {
        if self.is_fitted() {
            if let Some(undo) = self.viewport.before_fit.take() {
                self.restore_view(undo.before);
            }
            return;
        }
        let before = match &self.viewport.before_fit {
            Some(undo) => undo.before,
            None => self.view_snap(),
        };
        // On an endless board, with nothing picked, the footprint's area.
        let target = if self.pcb.selection.is_empty() && !self.board_is_endless() {
            self.selection_bounds()
        } else {
            self.board_selection_bounds()
        };
        match target {
            Some(r) => self.zoom_to_rect(r),
            None => {
                self.viewport.fits = true;
                self.viewport.fitted = None;
            }
        }
        self.viewport.before_fit = Some(FitUndo {
            before,
            selection: self.selection.clone(),
            board_selection: self.pcb.selection.clone(),
        });
    }

    /// True after a Fit, while the same things are selected, so pressing Fit
    /// again would go back.
    pub(crate) fn is_fitted(&self) -> bool {
        self.viewport.before_fit.as_ref().is_some_and(|undo| {
            undo.selection == self.selection && undo.board_selection == self.pcb.selection
        })
    }

    fn view_snap(&self) -> ViewSnap {
        ViewSnap {
            zoom: self.viewport.zoom,
            ox: self.viewport.ox,
            oy: self.viewport.oy,
            fits: self.viewport.fits,
        }
    }

    fn restore_view(&mut self, snap: ViewSnap) {
        self.viewport.zoom = snap.zoom;
        self.viewport.ox = snap.ox;
        self.viewport.oy = snap.oy;
        self.viewport.fits = snap.fits;
    }

    /// The area the selected footprints, tracks and vias cover, in sheet
    /// millimetres, as the board is seen; the whole board if none is found.
    pub(crate) fn board_selection_bounds(&self) -> Option<Rect> {
        let board = self.board_ref()?;
        let cache = &self.footprint_cache;
        let found = board.bounds_of(&self.pcb.selection, |name| {
            cache.get(name).cloned().flatten()
        });
        let Some(r) = found else {
            return Some(board.frame());
        };
        let from_below = self.pcb.from_below;
        let a = crate::render::board_to_sheet(board, from_below, Pt::new(r.x, r.y));
        let b = crate::render::board_to_sheet(board, from_below, Pt::new(r.max_x(), r.max_y()));
        Some(Rect::from_corners(a, b))
    }

    /// The area the selected parts cover, in sheet millimetres.
    pub(crate) fn selection_bounds(&self) -> Option<Rect> {
        self.drawing
            .pages
            .get(self.page_index)?
            .parts
            .iter()
            .filter(|part| self.selection.contains(&part.id))
            .map(|part| part.bounds())
            .reduce(|a, b| a.union(b))
    }

    /// The area everything drawn on the shown sheet covers, the board too,
    /// but not the sheet's border and title block. The whole sheet if it's
    /// empty.
    pub(crate) fn content_area(&self) -> Rect {
        let page = self.drawing.pages.get(self.page_index);
        let parts = page.into_iter().flat_map(|page| &page.parts);
        let board = page.and_then(|page| page.board.as_ref());
        parts
            .filter(|part| part.visible_items().next().is_some())
            .map(|part| part.bounds())
            .chain(board.map(|board| board.frame()))
            .reduce(|a, b| a.union(b))
            .unwrap_or_else(|| {
                let sheet = self.drawing.sheet_size;
                Rect::new(0.0, 0.0, sheet.0, sheet.1)
            })
    }

    /// Zoom and pan so everything drawn on the sheet shows between the
    /// panels: the area it covered when the fit began.
    pub(crate) fn fit_content(&mut self) {
        let area = match self.viewport.fitted {
            Some((page, area)) if page == self.page_index => area,
            _ => self.content_area(),
        };
        self.zoom_to_rect(area);
        self.viewport.fits = true;
        self.viewport.fitted = Some((self.page_index, area));
    }

    /// Show `r` (sheet millimetres) as large as it fits, centred.
    pub(crate) fn zoom_to_rect(&mut self, r: Rect) {
        let (left, top, right, bottom) = self.sheet_insets();
        let avail_w = (self.viewport.width - left - right).max(1.0);
        let avail_h = (self.viewport.height - top - bottom).max(1.0);
        let zoom = fit_zoom(avail_w, avail_h, r.w as f32, r.h as f32);
        let c = r.center();
        let (sx, sy) = self.sheet_area_centre();
        self.viewport.zoom = zoom;
        self.viewport.ox = sx - c.x as f32 * zoom;
        self.viewport.oy = sy - (self.viewport.sheet_h - c.y as f32) * zoom;
        self.viewport.fits = false;
    }

    /// Show `r` (sheet millimetres) as large as the view allows, centred,
    /// with a little room round it: unlike [`zoom_to_rect`](Self::zoom_to_rect),
    /// small things fill the view too.
    pub(crate) fn fill_view_with(&mut self, r: Rect) {
        let (left, top, right, bottom) = self.sheet_insets();
        let avail_w = (self.viewport.width - left - right).max(1.0);
        let avail_h = (self.viewport.height - top - bottom).max(1.0);
        let w = (r.w as f32 * 1.15).max(1.0);
        let h = (r.h as f32 * 1.15).max(1.0);
        let zoom = (avail_w / w).min(avail_h / h).clamp(MIN_ZOOM, MAX_ZOOM);
        let c = r.center();
        let (sx, sy) = self.sheet_area_centre();
        self.viewport.zoom = zoom;
        self.viewport.ox = sx - c.x as f32 * zoom;
        self.viewport.oy = sy - (self.viewport.sheet_h - c.y as f32) * zoom;
        self.viewport.fits = false;
        self.viewport.before_fit = None;
    }

    /// Look at the board from its other face, and work on that one, keeping
    /// the same part of the board in the middle of the view. (A view fitted to the sheet stays
    /// as it is.)
    pub(crate) fn toggle_view_from_below(&mut self) {
        self.pcb.from_below = !self.pcb.from_below;
        self.work_on_near_face();
        if self.viewport.fits {
            return;
        }
        let Some(centre) = self
            .board_ref()
            .map(|board| centre_from_other_face(board, self.centre_model()))
        else {
            return;
        };
        (self.viewport.ox, self.viewport.oy) = origin_for_centre(
            centre,
            self.viewport.zoom,
            self.viewport.sheet_h,
            self.sheet_area_centre(),
        );
    }

    /// The centre of the area the sheet is drawn in, in window pixels.
    pub(crate) fn sheet_area_centre(&self) -> (f32, f32) {
        let (left, top, right, bottom) = self.sheet_insets();
        (
            left + (self.viewport.width - left - right) / 2.0,
            top + (self.viewport.height - top - bottom) / 2.0,
        )
    }

    /// The sheet millimetre at the centre of the visible area.
    pub(crate) fn centre_model(&self) -> [f64; 2] {
        model_at_screen(
            self.viewport.ox,
            self.viewport.oy,
            self.viewport.zoom,
            self.viewport.sheet_h,
            self.sheet_area_centre(),
        )
    }

    /// Snapshot the current view, for saving with the drawing.
    pub(crate) fn capture_view(&self) -> ViewState {
        let mut library_collapsed: Vec<String> = self.collapsed_to_save().iter().cloned().collect();
        library_collapsed.sort();
        let mut selection: Vec<Uuid> = self.selection.iter().copied().collect();
        selection.sort();
        let mut hidden_layers: Vec<BoardLayer> = self.pcb.layers.hidden.iter().copied().collect();
        hidden_layers.sort_by_key(|layer| layer.order());
        let shown = self.current_page_view();
        let mut pages = self.page_views.clone();
        pages.resize(self.drawing.pages.len(), PageView::default());
        if let Some(slot) = pages.get_mut(self.page_index) {
            *slot = shown;
        }
        let (show_library, library_tab, activity) = self.library_to_save();
        ViewState {
            page: self.page_index,
            centre: shown.centre,
            zoom: shown.zoom,
            pages,
            show_library,
            show_inspector: self.show_right,
            inspector_tab: activity.saved_tab(),
            activity: Some(activity.id().to_string()),
            library_list: library_tab.into(),
            library_collapsed,
            selection,
            board_layers: Vec::new(),
            hidden_layers: Some(hidden_layers),
            layer_mode: self.pcb.layers.mode.to_saved().0,
            layer_grey: self.pcb.layers.mode.to_saved().1,
            board: ecad_core::model::BoardShow {
                bundle: self.routing.bundle_ratsnest,
                congestion: self.routing.show_congestion,
                router_ghost: self.routing.show_topo,
                pour_shade: self.pour_shade.to_saved().0,
                pour_hatched: self.pour_shade.to_saved().1,
                from_below: self.pcb.from_below,
                active_layer: Some(self.pcb.layers.active),
                stitch_pitch: self.stitch_pitch,
            },
            cards: self.capture_cards(),
        }
    }

    /// Which cards are open, for saving with the drawing.
    fn capture_cards(&self) -> Cards {
        let mut folded: Vec<LayerGroup> = self.pcb.layer_groups_folded.iter().copied().collect();
        folded.sort_by_key(|group| *group as u8);
        Cards {
            layers: self.open.layers,
            layer_groups_folded: Some(folded),
            part_details: self.open.details,
            placement: self.open.placement,
            interfaces: self.open.interfaces,
            knows: self.open.knows,
            pins: self.open.pins,
            net_pins: self.open.net_pins,
            net_rail: self.open.net_rail,
            rules: self.open.rules,
            rules_all_nets: self.open.rules_all_nets,
            waived: self.open.check_waived,
            pours: self.open.pours,
            connections: self.open.connections,
            connections_all: false,
            routing_options: self.open.routing_options,
        }
    }

    /// Open the cards a drawing was saved with open.
    fn apply_cards(&mut self, cards: &Cards) {
        self.open.layers = cards.layers;
        self.pcb.layer_groups_folded = match &cards.layer_groups_folded {
            Some(folded) => folded.iter().copied().collect(),
            None => layers_panel::FOLDED_AT_FIRST.into_iter().collect(),
        };
        self.open.details = cards.part_details;
        self.open.placement = cards.placement;
        self.open.interfaces = cards.interfaces;
        self.open.knows = cards.knows;
        self.open.pins = cards.pins;
        self.open.net_pins = cards.net_pins;
        self.open.net_rail = cards.net_rail;
        self.open.rules = cards.rules;
        self.open.rules_all_nets = cards.rules_all_nets;
        self.open.check_waived = cards.waived;
        self.open.pours = cards.pours;
        self.open.connections = cards.connections;
        self.open.routing_options = cards.routing_options;
    }

    /// The shown sheet's zoom and pan. While it is fitted to the window this
    /// is "fit" rather than the window's size, so a different window re-fits.
    fn current_page_view(&self) -> PageView {
        if self.viewport.fits || self.viewport.zoom <= 0.0 {
            PageView::default()
        } else {
            PageView {
                centre: self.centre_model(),
                zoom: self.viewport.zoom,
            }
        }
    }

    /// Keep the shown sheet's zoom and pan, before showing another sheet.
    pub(crate) fn remember_page_view(&mut self) {
        let view = self.current_page_view();
        let count = self.drawing.pages.len().max(self.page_index + 1);
        if self.page_views.len() < count {
            self.page_views.resize(count, PageView::default());
        }
        self.page_views[self.page_index] = view;
    }

    /// Show the shown sheet as it was last left: its own zoom and pan, or
    /// fitted to the window if it has none yet. The pan is applied on the next
    /// render.
    pub(crate) fn recall_page_view(&mut self) {
        self.viewport.fitted = None;
        let view = self
            .page_views
            .get(self.page_index)
            .copied()
            .unwrap_or_default();
        if view.zoom > 0.0 {
            self.viewport.zoom = view.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            self.viewport.fits = false;
            self.viewport.restore_centre = Some(view.centre);
        } else {
            self.viewport.fits = true;
            self.viewport.restore_centre = None;
        }
        self.viewport.before_fit = None;
    }

    /// Show a drawing just opened as it was saved, but with every sheet
    /// fitted to the window rather than at its saved zoom and pan.
    pub(crate) fn open_view_state(&mut self, state: &ViewState) {
        self.apply_view_state(state);
        self.page_views.clear();
        self.recall_page_view();
    }

    /// Restore the view saved in a drawing. The pan is kept as a sheet point and
    /// applied on the next render, once the window size is known.
    pub(crate) fn apply_view_state(&mut self, state: &ViewState) {
        let last_page = self.drawing.pages.len().saturating_sub(1);
        self.page_index = state.page.min(last_page);
        self.page_views = (0..self.drawing.pages.len())
            .map(|index| state.page_view(index))
            .collect();
        self.library.footprint_choice = None;
        self.library.part_choice = None;
        self.show_left = state.show_library;
        self.library.tab = state.library_list.into();
        self.show_right = state.show_inspector;
        self.activity = Activity::opened(state.activity.as_deref(), state.inspector_tab);
        // A board's activity comes back with the board's focus, so it isn't
        // open greyed out.
        self.in_pcb = !self.activity.suits(Focus::Schematic) && self.board_ref().is_some();
        self.library.collapsed = state.library_collapsed.iter().cloned().collect();
        // Saved before footprints had folders, or with every one open.
        let mut folded = state.library_collapsed.iter();
        self.library.fold_footprints = !folded.any(|rel| rel.starts_with("Footprints/"));
        self.pcb.layers.hidden = match &state.hidden_layers {
            Some(hidden) => hidden.iter().copied().collect(),
            // Older files named the drawing layers shown besides the
            // silkscreen; the rest of those start hidden.
            None => {
                let mut hidden = ecad_core::layer_view::default_hidden();
                for &layer in &state.board_layers {
                    hidden.remove(&BoardLayer::Front(layer));
                    hidden.remove(&BoardLayer::Back(layer));
                }
                hidden
            }
        };
        self.pcb.layers.mode = ecad_core::LayerMode::from_saved(state.layer_mode, state.layer_grey);
        self.routing.bundle_ratsnest = state.board.bundle;
        self.routing.show_congestion = state.board.congestion;
        self.routing.show_topo = state.board.router_ghost;
        self.pour_shade =
            pours::PourShade::from_saved(state.board.pour_shade, state.board.pour_hatched);
        self.pcb.from_below = state.board.from_below;
        if let Some(active) = state.board.active_layer {
            self.pcb.layers.active = active;
            // The tools too, for copper or drawing.
            self.set_active_layer(active);
        }
        if state.board.stitch_pitch > 0.0 {
            self.stitch_pitch = state.board.stitch_pitch;
        }
        self.apply_cards(&state.cards);
        self.pcb.layer_solo = None;
        self.library.default_collapsed = false;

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

        self.recall_page_view();
        self.view_synced = None;
        self.file.view_saved = None;
    }

    /// Apply a saved pan, now that the viewport size is known.
    pub(crate) fn apply_restore_centre(&mut self) {
        let Some(centre) = self.viewport.restore_centre.take() else {
            return;
        };
        let (ox, oy) = origin_for_centre(
            centre,
            self.viewport.zoom,
            self.viewport.sheet_h,
            self.sheet_area_centre(),
        );
        self.viewport.ox = ox;
        self.viewport.oy = oy;
    }

    /// Each frame: mark the drawing dirty when the view has moved, so
    /// autosave writes it out. The view goes only into the copy that's
    /// saved ([`drawing_to_save`](Self::drawing_to_save)): writing it into
    /// the drawing would give that a new identity, and everything worked
    /// out from it (connections, pours, Check) would be worked out again,
    /// and Route's run dropped, for nothing.
    pub(crate) fn note_view(&mut self) {
        // A drawing without a saved view starts with the library's categories
        // folded, so the sidebar opens tidy rather than fully expanded.
        if self.library.default_collapsed {
            self.ensure_library();
            self.fold_library_categories();
        } else if self.library.fold_footprints {
            self.ensure_library();
            self.fold_footprint_folders();
        }

        let state = self.capture_view();
        let moved = match &self.view_synced {
            Some(previous) => !previous.similar(&state),
            None => false,
        };
        let stored = self.file.view_saved.as_ref().or(self.drawing.view.as_ref());
        let stored_matches = stored.is_some_and(|stored| stored.similar(&state));
        if moved && !stored_matches {
            self.file.dirty = true;
        }
        self.view_synced = Some(state);
    }

    /// The drawing as it's saved: with the live view in it.
    pub(crate) fn drawing_to_save(&mut self) -> Arc<Drawing> {
        self.note_view();
        let state = self.capture_view();
        let stored = self.drawing.view.as_ref();
        if stored.is_some_and(|stored| stored.similar(&state)) {
            return self.drawing.clone();
        }
        let mut drawing = (*self.drawing).clone();
        drawing.view = Some(state);
        Arc::new(drawing)
    }

    /// Fold the library's top-level folders, for a drawing that has no saved
    /// view of its own. If the library has not been scanned yet it is scanned on
    /// the next sync.
    pub(crate) fn fold_library_categories(&mut self) {
        self.library.collapsed.clear();
        match &self.library.entries {
            Some(entries) => {
                for entry in entries {
                    if let Some((top, _)) = entry.rel.split_once('/') {
                        self.library.collapsed.insert(top.to_string());
                    }
                }
                self.library.default_collapsed = false;
                self.fold_footprint_folders();
            }
            None => self.library.default_collapsed = true,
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

/// Where the sheet point `centre` goes when the board turns over: the board
/// is mirrored about its middle, so the same board point now shows at the
/// mirror of `centre` about that line.
fn centre_from_other_face(board: &ecad_core::Board, centre: [f64; 2]) -> [f64; 2] {
    let b = board.outline_bounds();
    let axis = board.origin.x + (b.x + b.w / 2.0) * board.scale;
    [2.0 * axis - centre[0], centre[1]]
}

/// The screen origin that puts `centre` at `screen`, the inverse of
/// [`model_at_screen`].
fn origin_for_centre(centre: [f64; 2], zoom: f32, sheet_h: f32, screen: (f32, f32)) -> (f32, f32) {
    (
        screen.0 - centre[0] as f32 * zoom,
        screen.1 - (sheet_h - centre[1] as f32) * zoom,
    )
}

/// The last Fit: the view from before it, and what was selected.
#[derive(Clone, Debug)]
pub(crate) struct FitUndo {
    pub(crate) before: ViewSnap,
    pub(crate) selection: HashSet<Uuid>,
    pub(crate) board_selection: HashSet<Uuid>,
}

/// Where the view was: zoom and pan, or fitted to the window.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct ViewSnap {
    pub(crate) zoom: f32,
    pub(crate) ox: f32,
    pub(crate) oy: f32,
    pub(crate) fits: bool,
}

/// The zoom that shows a `w` by `h` millimetre area in `avail_w` by `avail_h`
/// pixels, with a margin. Small areas count as at least 40 by 30 mm, so
/// fitting one resistor doesn't blow it up to fill the window.
pub(crate) fn fit_zoom(avail_w: f32, avail_h: f32, w: f32, h: f32) -> f32 {
    let w = (w * 1.2).max(40.0);
    let h = (h * 1.2).max(30.0);
    (avail_w / w).min(avail_h / h).clamp(MIN_ZOOM, MAX_ZOOM)
}

#[cfg(test)]
mod tests {
    use super::{centre_from_other_face, fit_zoom, model_at_screen, origin_for_centre};
    use crate::render::board_to_sheet;
    use ecad_core::{Board, Pt};

    #[test]
    fn turning_the_board_over_keeps_the_same_board_point_in_the_middle() {
        let board = Board {
            origin: Pt::new(300.0, 40.0),
            scale: 2.0,
            ..Board::default()
        };
        // A board point, shown from above, then from below at the new centre.
        let p = Pt::new(12.0, 30.0);
        let above = board_to_sheet(&board, false, p);
        let below = centre_from_other_face(&board, [above.x, above.y]);
        let shown = board_to_sheet(&board, true, p);
        assert!((below[0] - shown.x).abs() < 1e-9 && (below[1] - shown.y).abs() < 1e-9);
        // And back again.
        let back = centre_from_other_face(&board, below);
        assert!((back[0] - above.x).abs() < 1e-9);
    }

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

    #[test]
    fn fitting_leaves_a_margin_and_uses_the_tighter_side() {
        // 100 × 50 mm in 1200 × 400 px: height limits, with a 20% margin.
        let zoom = fit_zoom(1200.0, 400.0, 100.0, 50.0);
        assert!((zoom - 400.0 / 60.0).abs() < 1e-4, "{zoom}");
    }

    #[test]
    fn tiny_selections_are_not_blown_up() {
        // Both count as 40 × 30 mm.
        let tiny = fit_zoom(800.0, 600.0, 2.0, 2.0);
        assert_eq!(tiny, fit_zoom(800.0, 600.0, 10.0, 10.0));
        assert!((tiny - 20.0).abs() < 1e-4, "{tiny}");
    }
}
