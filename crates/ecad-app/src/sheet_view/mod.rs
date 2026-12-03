//! One page of a drawing on screen, with selection, moving, zoom, drawing wires,
//! control points, in-place text editing, clipboard, undo and saving.

mod arrange_panel;
mod auto_place;
mod board;
mod board_layers;
mod board_multi;
mod caret;
mod commands;
mod copper_panel;
mod draft;
mod draft_panel;
mod edit;
mod edit_overlay;
mod files;
mod find;
mod follow;
mod footprint_picker;
mod help;
mod history;
mod input;
mod layers_panel;
mod library;
mod library_edit;
mod library_folder;
mod library_rows;
mod library_search;
mod multi_details;
mod no_connect;
mod pad_select;
mod panels;
mod part_details;
mod part_save;
mod pins;
mod placing;
mod segmented;
mod shape_panel;
mod sheet_panel;
mod sheet_tabs;
mod state;
mod toolbar;
mod track_drag;
mod view;

use self::caret::{clipboard_key, edit_text, key_mods, FieldSpot, FIELD_FONT, FIELD_RADIUS};
pub(crate) use self::library::LibraryDrag;
use self::library_rows::{LibraryTab, LibraryThumbs};
use self::library_search::LibrarySearch;
use self::toolbar::ToolbarPopup;
use crate::text_edit::TextEdit;
use ecad_core::copper_edit::CopperField;
use ecad_core::draft_edit::DraftField;
use ecad_core::shape_edit::ShapeField;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ecad_core::{
    number_parts, CopperLayer, DesignCheck, DesignIssue, Drawing, Extent, Footprint, Geometry,
    InspectorTab, ItemRef, LabelField, LibraryLink, LineStyle, NetStyle, Netlist, Page, PageView,
    Part, PartInfo, Primitive, PrimitiveKind, Pt, Rect, Severity, TitleBlock, Transform, ViewState,
    GRID_PITCH, RGBA,
};
use gpui::prelude::*;
use gpui::*;
use uuid::Uuid;

use crate::render::{
    paint_board, paint_page, title_cell, title_cell_at, BoardOverlay, EditOverlay, Icon, Overlay,
    PageContext, TitleCell, View,
};

const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 64.0;
const PICK_PIXELS: f32 = 6.0;
const UNDO_LIMIT: usize = 200;

// Chrome geometry, in window pixels, used to keep pointer events that land on
// the toolbar, page tabs or panels from reaching the drawing underneath.
const TOOLBAR_HEIGHT: f32 = 52.0;
const TOP_CHROME: f32 = TOOLBAR_HEIGHT;
/// Where the inspector's panels start: below the toolbar and its tab row.
const INSPECTOR_TOP: f32 = TOOLBAR_HEIGHT;
const BOTTOM_CHROME: f32 = 34.0;
const LIBRARY_WIDTH: f32 = 240.0;
const INSPECTOR_WIDTH: f32 = 280.0;

pub(crate) enum Drag {
    Idle,
    /// One segment of a lone selected wire (see [`ecad_core::segment_drag`]).
    Segment {
        segment: Box<ecad_core::segment_drag::SegmentDrag>,
        origin: Pt,
        recorded: bool,
    },
    Move {
        start: Pt,
        reference: Pt,
        applied: Pt,
        recorded: bool,
    },
    Control {
        part: Uuid,
        index: usize,
        recorded: bool,
    },
    /// One of a part's field labels (reference, value…), moved on its own.
    Label {
        part: Uuid,
        item: usize,
        /// Where the drag began, and where the label was then.
        start: Pt,
        origin: Pt,
        recorded: bool,
    },
    Band {
        origin: Pt,
        current: Pt,
        base: HashSet<Uuid>,
    },
    Pan {
        start: (f32, f32),
        ox: f32,
        oy: f32,
    },
}

/// What the pointer is doing on the PCB.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum BoardDrag {
    Idle,
    Move {
        start: Pt,
        reference: Pt,
        applied: Pt,
        recorded: bool,
        pitch: f64,
    },
    Corner {
        index: usize,
        recorded: bool,
        pitch: f64,
    },
    Band {
        origin: Pt,
        current: Pt,
    },
    AreaMove {
        start: Pt,
        origin: Pt,
        recorded: bool,
    },
    /// Sliding piece `index` of track `id` across, from where it was
    /// (`SheetView::track_drag_from`).
    TrackPiece {
        id: Uuid,
        index: usize,
        start: Pt,
        recorded: bool,
        pitch: f64,
    },
    /// Moving corner `index` of track `id`.
    TrackCorner {
        id: Uuid,
        index: usize,
        recorded: bool,
        pitch: f64,
    },
}

/// One straight piece of a track, picked by clicking a selected track: the
/// track, which piece, and where on it the click was.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct TrackPiece {
    pub id: Uuid,
    pub index: usize,
    pub at: Pt,
}

/// A part detail that can be edited in the inspector.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum InspectorField {
    /// Prefix and index together, typed as R12 or R?.
    Reference,
    Prefix,
    Name,
    Value,
    Footprint,
    Manufacturer,
    Description,
    Datasheet,
}

/// A title-block field that can be edited in the panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum TitleField {
    Title,
    Revision,
    Date,
    Author,
    Company,
}

impl TitleField {
    const ALL: [TitleField; 5] = [
        TitleField::Title,
        TitleField::Revision,
        TitleField::Date,
        TitleField::Author,
        TitleField::Company,
    ];

    fn label(self) -> &'static str {
        match self {
            TitleField::Title => "Title",
            TitleField::Revision => "Revision",
            TitleField::Date => "Date",
            TitleField::Author => "Author",
            TitleField::Company => "Company",
        }
    }

    fn value(self, block: &TitleBlock) -> &str {
        match self {
            TitleField::Title => &block.title,
            TitleField::Revision => &block.revision,
            TitleField::Date => &block.date,
            TitleField::Author => &block.author,
            TitleField::Company => &block.company,
        }
    }

    fn set(self, block: &mut TitleBlock, value: String) {
        let slot = match self {
            TitleField::Title => &mut block.title,
            TitleField::Revision => &mut block.revision,
            TitleField::Date => &mut block.date,
            TitleField::Author => &mut block.author,
            TitleField::Company => &mut block.company,
        };
        *slot = value;
    }

    /// The title-block cell this field is drawn in.
    fn cell(self) -> TitleCell {
        match self {
            TitleField::Title => TitleCell::Title,
            TitleField::Revision => TitleCell::Revision,
            TitleField::Date => TitleCell::Date,
            TitleField::Author => TitleCell::Author,
            TitleField::Company => TitleCell::Company,
        }
    }
}

/// An editable board setting.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum BoardField {
    Scale,
    Width,
    Height,
}

impl BoardField {
    fn label(self) -> &'static str {
        match self {
            BoardField::Scale => "Scale",
            BoardField::Width => "Width",
            BoardField::Height => "Height",
        }
    }
}

/// An editable placement setting.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum PlacementField {
    Rotation,
    X,
    Y,
}

impl PlacementField {
    fn label(self) -> &'static str {
        match self {
            PlacementField::Rotation => "Rotation",
            PlacementField::X => "X",
            PlacementField::Y => "Y",
        }
    }
}

/// Which tab the right panel shows.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum RightTab {
    Details,
    Check,
    Board,
}

impl From<RightTab> for InspectorTab {
    fn from(tab: RightTab) -> Self {
        match tab {
            RightTab::Details => InspectorTab::Details,
            RightTab::Check => InspectorTab::Check,
            RightTab::Board => InspectorTab::Board,
        }
    }
}

impl From<InspectorTab> for RightTab {
    fn from(tab: InspectorTab) -> Self {
        match tab {
            InspectorTab::Details => RightTab::Details,
            InspectorTab::Check => RightTab::Check,
            // The title block now lives in the sheet's details.
            InspectorTab::Title => RightTab::Details,
            InspectorTab::Board => RightTab::Board,
            // Layers are now a card in the PCB panel.
            InspectorTab::Layers => RightTab::Board,
        }
    }
}

/// What the in-place editor is editing.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum EditTarget {
    Item {
        part: Uuid,
        item: usize,
    },
    Field {
        part: Uuid,
        field: InspectorField,
    },
    /// A field of all the selected parts at once.
    PartsField(InspectorField),
    /// A setting of all the selected footprints on the PCB at once.
    PlacementsField(PlacementField),
    /// One of Arrange's numbers, for the schematic or the PCB (`board`).
    Arrange {
        board: bool,
        value: arrange_panel::ArrangeValue,
    },
    TitleField(TitleField),
    /// Where a part is across, or up (`y`), in its details.
    PartLocation {
        part: Uuid,
        y: bool,
    },
    BoardField(BoardField),
    PlacementField {
        id: Uuid,
        field: PlacementField,
    },
    /// A number of a via or track, in the PCB details.
    CopperField {
        id: Uuid,
        field: CopperField,
    },
    /// A number of a footprint draft (a loose pad or drawing).
    DraftField {
        id: Uuid,
        field: DraftField,
    },
    Shape {
        part: Uuid,
        field: ShapeField,
    },
    PinNumber {
        part: Uuid,
        item: usize,
    },
    Find,
    /// The name of a sheet, typed into its tab.
    PageName(usize),
}

/// The label or field currently being edited.
pub(crate) struct EditState {
    target: EditTarget,
    buffer: TextEdit,
}

/// One part found in the parts library.
#[derive(Clone)]
pub(crate) struct LibraryEntry {
    rel: String,
    path: PathBuf,
}

pub struct SheetView {
    drawing: Arc<Drawing>,
    page_index: usize,
    display_name: String,
    path: Option<PathBuf>,
    /// Changes not yet saved to disk (drives autosave).
    dirty: bool,
    autosave_scheduled: bool,
    focus: FocusHandle,

    selection: HashSet<Uuid>,
    hover: Option<Uuid>,
    drag: Drag,
    undo: Vec<Drawing>,
    redo: Vec<Drawing>,
    clipboard: Vec<Part>,
    editing: Option<EditState>,
    ink_color: RGBA,
    ink_width: f64,
    ink_style: LineStyle,
    show_library: bool,
    show_right: bool,
    right_tab: RightTab,
    library: Option<Vec<LibraryEntry>>,
    /// The names of the library's footprints, read with `library`.
    library_footprints: Vec<String>,
    /// Which list the library sidebar shows.
    library_tab: LibraryTab,
    /// The library sidebar's search box, while it's open.
    library_search: Option<LibrarySearch>,
    /// The drawings behind the library rows' thumbnails.
    library_thumbs: LibraryThumbs,
    /// Library folders the user has collapsed, by relative path.
    library_collapsed: HashSet<String>,
    /// Footprint definitions by the name a placement uses, cached after lookup.
    footprint_cache: HashMap<String, Option<Footprint>>,
    /// The drawing as the board was last brought in step with it.
    board_synced: std::sync::Weak<Drawing>,
    /// Board items (placements) selected by clicking in the PCB.
    board_selection: HashSet<Uuid>,
    /// The piece of the selected track picked, if one is.
    track_piece: Option<TrackPiece>,
    /// A track's corners as they were when dragging part of it began.
    track_drag_from: Vec<Pt>,
    board_hover: Option<Uuid>,
    /// The board's outline is selected (its corners can be dragged), or the
    /// pointer is over its edge.
    outline_selected: bool,
    outline_hover: bool,
    /// The board is shown as seen from below.
    board_from_below: bool,
    /// The pad picked on the PCB, whose net is lit up.
    board_pad: Option<ecad_core::net_highlight::PadRef>,
    /// The footprint tool in hand, the clicks so far of the shape it's
    /// drawing and the pointer, and what it draws on and with.
    draft_tool: Option<draft::DraftTool>,
    /// A library part or footprint being edited in place of the drawing,
    /// which it holds meanwhile; and whether closing it asks to discard.
    library_edit: Option<Box<library_edit::LibraryEdit>>,
    /// An area to fill the view with at the next draw (what an edit opened).
    zoom_target: Option<Rect>,
    edit_close_confirm: bool,
    draft_points: Vec<Pt>,
    draft_cursor: Option<Pt>,
    draft_layer: ecad_core::FootprintLayer,
    draft_back: bool,
    draft_grid: ecad_core::draft::PadGrid,
    draft_grid_kind: ecad_core::draft::PadKind,
    /// The wire, net label or pin picked on the schematic, whose net is lit.
    net_pick: Option<ecad_core::ItemRef>,
    /// Which PCB layers show, the one worked on, and how the others look.
    layers: ecad_core::LayerView,
    /// The Layers card's groups folded away.
    layer_groups_folded: HashSet<ecad_core::LayerGroup>,
    /// Whether the Layers card at the top of the PCB panel is open.
    layers_open: bool,
    /// The layer shown on its own (⌥-click), and the layers hidden before,
    /// put back with another ⌥-click.
    layer_solo: Option<(ecad_core::BoardLayer, HashSet<ecad_core::BoardLayer>)>,
    /// The sheet whose tab's right-click menu is open.
    page_menu: Option<usize>,
    /// What a field of several parts showed when typing into it began
    /// (empty when mixed), so leaving it unchanged changes nothing.
    parts_field_original: Option<String>,
    /// Arrange's settings, for several selected parts, and for several
    /// selected footprints on the PCB.
    /// Whether part details show the pin table (folded away at first).
    pins_open: bool,
    /// Whether part details show manufacturer, description and datasheet.
    details_open: bool,
    /// Whether part details show where the part is and which way it faces.
    placement_open: bool,
    arrange: arrange_panel::ArrangeSettings,
    board_arrange: arrange_panel::ArrangeSettings,
    /// A part's footprint being chosen in the library sidebar.
    footprint_choice: Option<footprint_picker::FootprintChoice>,
    /// The library sidebar list's scrolling.
    library_scroll: ScrollHandle,
    /// A drag that began in the in-place text editor, selecting text.
    text_drag: bool,
    board_drag: BoardDrag,
    /// Routing tracks: pending corners and cursor in board millimetres.
    routing: bool,
    route_layer: CopperLayer,
    route_pending: Vec<Pt>,
    route_cursor: Option<Pt>,

    wire_mode: bool,
    /// Clicking a pin end marks it not connected, or clears the mark.
    no_connect_mode: bool,
    /// A shape picked from the toolbar, following the pointer until a click
    /// drops it; `placing_shown` while the pointer is over the sheet.
    placing: Option<PrimitiveKind>,
    placing_shown: bool,
    pan_mode: bool,
    pending: Vec<Pt>,
    wire_cursor: Option<Pt>,

    zoom: f32,
    ox: f32,
    oy: f32,
    sheet_h: f32,
    fits: bool,
    viewport_w: f32,
    viewport_h: f32,
    /// Last window bounds written to Application Support (to restore next launch).
    last_bounds: Option<(f32, f32, f32, f32)>,
    /// A saved pan, applied on the next render once the window size is known.
    restore_centre: Option<[f64; 2]>,
    /// Each sheet's last zoom and pan, by sheet index; the shown sheet's is
    /// the live view, written back here when switching away.
    page_views: Vec<PageView>,
    /// The last view state captured, to detect changes worth saving.
    view_synced: Option<ViewState>,
    /// A new (or older) drawing starts with the library's categories folded.
    library_default_collapsed: bool,

    /// The toolbar layouts for the schematic and the PCB.
    schematic_toolbar: crate::toolbar::Layout,
    pcb_toolbar: crate::toolbar::Layout,
    /// The toolbar pop-up that is open (line width or colour), if any.
    toolbar_popup: Option<ToolbarPopup>,
    /// The pin whose type drop-down is open: its part and item.
    pin_menu: Option<(Uuid, usize)>,
    /// The last click was in the PCB, so the PCB toolbar is shown.
    in_pcb: bool,
    /// The wiring that follows the parts being dragged.
    follow: Option<ecad_core::follow::Follow>,
    /// Whether the text caret is showing (it blinks while typing).
    caret_on: bool,
    caret_blink: Option<Task<()>>,
    /// The view from before the last Fit, so Fit again can go back.
    fit_undo: Option<state::FitUndo>,
}

impl SheetView {
    pub fn new(
        drawing: Drawing,
        display_name: String,
        path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Self {
        let saved = drawing.view.clone();
        let mut this = Self {
            drawing: Arc::new(drawing),
            page_index: 0,
            display_name,
            path,
            dirty: false,
            autosave_scheduled: false,
            focus: cx.focus_handle(),
            selection: HashSet::new(),
            hover: None,
            drag: Drag::Idle,
            undo: Vec::new(),
            redo: Vec::new(),
            clipboard: Vec::new(),
            editing: None,
            ink_color: RGBA::INK,
            ink_width: 0.5,
            ink_style: LineStyle::Solid,
            show_library: false,
            show_right: true,
            right_tab: RightTab::Details,
            library: None,
            library_footprints: Vec::new(),
            library_tab: LibraryTab::default(),
            library_search: None,
            library_thumbs: LibraryThumbs::default(),
            library_collapsed: HashSet::new(),
            footprint_cache: HashMap::new(),
            board_synced: std::sync::Weak::new(),
            board_selection: HashSet::new(),
            track_piece: None,
            track_drag_from: Vec::new(),
            board_hover: None,
            outline_selected: false,
            outline_hover: false,
            board_from_below: false,
            board_pad: None,
            draft_tool: None,
            library_edit: None,
            zoom_target: None,
            edit_close_confirm: false,
            draft_points: Vec::new(),
            draft_cursor: None,
            draft_layer: ecad_core::FootprintLayer::Silk,
            draft_back: false,
            draft_grid: ecad_core::draft::PadGrid::default(),
            draft_grid_kind: ecad_core::draft::PadKind::ThroughHole,
            net_pick: None,
            layers: ecad_core::LayerView::default(),
            layer_groups_folded: layers_panel::FOLDED_AT_FIRST.into_iter().collect(),
            layers_open: false,
            layer_solo: None,
            page_menu: None,
            parts_field_original: None,
            pins_open: false,
            details_open: false,
            placement_open: false,
            arrange: arrange_panel::ArrangeSettings::schematic(),
            board_arrange: arrange_panel::ArrangeSettings::board(),
            footprint_choice: None,
            library_scroll: ScrollHandle::new(),
            text_drag: false,
            board_drag: BoardDrag::Idle,
            routing: false,
            route_layer: CopperLayer::Top,
            route_pending: Vec::new(),
            route_cursor: None,
            wire_mode: false,
            no_connect_mode: false,
            placing: None,
            placing_shown: false,
            pan_mode: false,
            pending: Vec::new(),
            wire_cursor: None,
            zoom: 0.0,
            ox: 0.0,
            oy: 0.0,
            sheet_h: 297.0,
            fits: true,
            viewport_w: 1200.0,
            viewport_h: 800.0,
            last_bounds: None,
            restore_centre: None,
            page_views: Vec::new(),
            view_synced: None,
            library_default_collapsed: saved.is_none(),
            schematic_toolbar: crate::toolbar::Layout::load(
                crate::toolbar::ToolbarContext::Schematic,
            ),
            pcb_toolbar: crate::toolbar::Layout::load(crate::toolbar::ToolbarContext::Pcb),
            toolbar_popup: None,
            pin_menu: None,
            in_pcb: false,
            follow: None,
            caret_on: true,
            caret_blink: None,
            fit_undo: None,
        };
        if let Some(state) = saved {
            this.apply_view_state(&state);
        }
        this
    }

    // MARK: - Geometry

    fn model_at(&self, p: Point<Pixels>) -> Pt {
        self.view().model_at(p)
    }

    /// How the sheet maps onto the screen right now.
    pub(crate) fn view(&self) -> View {
        View {
            zoom: self.zoom,
            ox: self.ox,
            oy: self.oy,
            sheet_h: self.sheet_h,
        }
    }

    /// The part nearest `p` within picking distance; on a tie, the one drawn
    /// on top. (Nearest rather than topmost, so a net label sitting on a wire
    /// can still be picked.)
    fn hit_test(&self, p: Pt) -> Option<Uuid> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        let mut best: Option<(Uuid, f64)> = None;
        for part in page.parts.iter().rev() {
            let d = part.distance_to(p);
            if d <= tolerance && best.is_none_or(|(_, nearest)| d < nearest) {
                best = Some((part.id, d));
            }
        }
        best.map(|(id, _)| id)
    }

    /// The field label (reference, value…) of a part near `p`, with where it
    /// sits, for dragging it on its own.
    fn hit_label(&self, p: Pt) -> Option<(Uuid, usize, Pt)> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        page.parts.iter().rev().find_map(|part| {
            part.items.iter().enumerate().rev().find_map(|(i, item)| {
                let near = rect_contains(item.bounds(), p) || item.distance_to(p) <= tolerance;
                let at = *item.points.first()?;
                (item.field.is_some() && !item.is_hidden() && near).then_some((part.id, i, at))
            })
        })
    }

    /// The text-bearing item (label, pin or text) near `p`, for editing.
    fn hit_editable(&self, p: Pt) -> Option<(Uuid, usize)> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        for part in page.parts.iter().rev() {
            for (i, item) in part.items.iter().enumerate().rev() {
                if item.is_hidden() {
                    continue;
                }
                if !matches!(
                    item.kind,
                    PrimitiveKind::Text | PrimitiveKind::NetLabel | PrimitiveKind::Pin
                ) {
                    continue;
                }
                if rect_contains(item.bounds(), p) || item.distance_to(p) <= tolerance {
                    return Some((part.id, i));
                }
            }
        }
        None
    }

    /// A control point of a selected single-primitive part near `p`.
    fn hit_control(&self, p: Pt) -> Option<(Uuid, usize)> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        for part in page.parts.iter().rev() {
            if !self.selection.contains(&part.id) || part.items.len() != 1 {
                continue;
            }
            let item = &part.items[0];
            for (i, cp) in item.control_points().iter().enumerate() {
                if cp.distance(p) <= tolerance {
                    return Some((part.id, i));
                }
            }
        }
        None
    }

    fn page_mut(&mut self) -> Option<&mut Page> {
        self.dirty = true;
        let index = self.page_index;
        Arc::make_mut(&mut self.drawing).pages.get_mut(index)
    }

    fn selection_reference(&self, selection: &HashSet<Uuid>) -> Pt {
        if let Some(page) = self.drawing.pages.get(self.page_index) {
            if let Some(part) = page.parts.iter().find(|p| selection.contains(&p.id)) {
                return part.reference_point();
            }
        }
        Pt::ORIGIN
    }

    fn selection_center(&self, selection: &HashSet<Uuid>) -> Option<Pt> {
        let page = self.drawing.pages.get(self.page_index)?;
        let mut bounds: Option<Rect> = None;
        for part in &page.parts {
            if selection.contains(&part.id) {
                let b = part.bounds();
                bounds = Some(match bounds {
                    Some(r) => r.union(b),
                    None => b,
                });
            }
        }
        bounds.map(|r| r.center())
    }

    /// Whether everything in `selection` is a lone net label. Those turn and
    /// flip about their own attach points, so they stay on their wires.
    fn only_net_labels(&self, selection: &HashSet<Uuid>) -> bool {
        self.drawing.pages.get(self.page_index).is_some_and(|page| {
            page.parts
                .iter()
                .filter(|part| selection.contains(&part.id))
                .all(|part| part.net_label_point().is_some())
        })
    }

    // MARK: - History

    fn title_block_hit(&self, p: Pt) -> Option<TitleField> {
        match title_cell_at(self.drawing.sheet_size, p)? {
            TitleCell::Title => Some(TitleField::Title),
            TitleCell::Revision => Some(TitleField::Revision),
            TitleCell::Date => Some(TitleField::Date),
            TitleCell::Author => Some(TitleField::Author),
            TitleCell::Company => Some(TitleField::Company),
            TitleCell::Page | TitleCell::SheetNumber => None,
        }
    }

    fn ensure_library(&mut self) {
        if self.library.is_some() {
            return;
        }
        let root = crate::library_location::library_root();
        self.library_footprints = root
            .as_deref()
            .map(ecad_core::footprints::names)
            .unwrap_or_default();
        self.library_thumbs.clear();
        self.library = Some(scan_library(root));
        if self.library_default_collapsed {
            self.fold_library_categories();
        }
    }

    fn zoom_by(&mut self, factor: f32) {
        let cx = self.viewport_w / 2.0;
        let cy = self.viewport_h / 2.0;
        self.zoom_around(point(px(cx), px(cy)), factor);
    }

    fn zoom_around(&mut self, screen: Point<Pixels>, factor: f32) {
        let model = self.model_at(screen);
        let new_zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - self.zoom).abs() < 1e-6 {
            return;
        }
        let sx: f32 = screen.x.into();
        let sy: f32 = screen.y.into();
        self.zoom = new_zoom;
        self.fits = false;
        self.ox = sx - model.x as f32 * new_zoom;
        self.oy = sy - (self.sheet_h - model.y as f32) * new_zoom;
    }

    // MARK: - Wires
}

fn append_route(points: &mut Vec<Pt>, from: Pt, to: Pt) {
    if (from.x - to.x).abs() > 1e-6 && (from.y - to.y).abs() > 1e-6 {
        points.push(Pt::new(to.x, from.y));
    }
    points.push(to);
}

/// Straight, then 45°: the usual way tracks bend.
fn route45(from: Pt, to: Pt) -> Vec<Pt> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let ax = dx.abs();
    let ay = dy.abs();
    if ax < 0.001 || ay < 0.001 || (ax - ay).abs() < 0.001 {
        return vec![to];
    }
    let d = ax.min(ay);
    let corner = if ax > ay {
        Pt::new(from.x + dx.signum() * (ax - d), from.y)
    } else {
        Pt::new(from.x, from.y + dy.signum() * (ay - d))
    };
    vec![corner, to]
}

fn rect_intersects(a: Rect, b: Rect) -> bool {
    !(b.max_x() < a.x || b.x > a.max_x() || b.max_y() < a.y || b.y > a.max_y())
}

fn rect_contains(r: Rect, p: Pt) -> bool {
    p.x >= r.x && p.x <= r.max_x() && p.y >= r.y && p.y <= r.max_y()
}

/// Ray-casting point-in-polygon test.
fn point_in_polygon(p: Pt, poly: &[Pt]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[j];
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if p.x < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn scan_library(root: Option<PathBuf>) -> Vec<LibraryEntry> {
    let Some(root) = root else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    collect_parts(&root, &root, &mut entries);
    entries.sort_by(|a, b| a.rel.cmp(&b.rel));
    entries
}

fn collect_parts(root: &Path, dir: &Path, out: &mut Vec<LibraryEntry>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some("Footprints") {
                continue;
            }
            collect_parts(root, &path, out);
        } else if path.extension().and_then(|x| x.to_str()) == Some("ecadpart") {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            out.push(LibraryEntry { rel, path });
        }
    }
}

pub(crate) struct IconTooltip {
    text: &'static str,
}

/// A tooltip whose text is worked out when shown (a file's path, say).
pub(crate) struct TextTooltip {
    pub(crate) text: SharedString,
}

impl Render for TextTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(6.0))
            .py(px(3.0))
            .rounded(px(4.0))
            .bg(rgb(0x303030))
            .text_color(rgb(0xffffff))
            .text_sm()
            .child(self.text.clone())
    }
}

impl Render for IconTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(6.0))
            .py(px(3.0))
            .rounded(px(4.0))
            .bg(rgb(0x303030))
            .text_color(rgb(0xffffff))
            .text_sm()
            .child(self.text)
    }
}
