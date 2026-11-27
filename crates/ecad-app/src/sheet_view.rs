//! One page of a drawing on screen, with selection, moving, zoom, drawing wires,
//! control points, in-place text editing, clipboard, undo and saving.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ecad_core::{
    number_parts, CopperLayer, DesignCheck, DesignIssue, Drawing, Footprint, Geometry, ItemRef,
    LabelField, LibraryLink, Netlist, Page, Part, PartInfo, PinLayout, PinTable, Primitive,
    PrimitiveKind, Pt, Rect, Severity, TitleBlock, GRID_PITCH, RGBA,
};
use gpui::prelude::*;
use gpui::*;
use uuid::Uuid;

use crate::render::{
    paint_board, paint_page, title_cell, title_cell_at, BoardOverlay, EditOverlay, Icon, Overlay,
    TitleCell, View,
};

const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 64.0;
const PICK_PIXELS: f32 = 6.0;
const UNDO_LIMIT: usize = 200;

// Chrome geometry, in window pixels, used to keep pointer events that land on
// the toolbar, page tabs or panels from reaching the drawing underneath.
const TOP_CHROME: f32 = 84.0;
const BOTTOM_CHROME: f32 = 34.0;
const LIBRARY_WIDTH: f32 = 240.0;
const INSPECTOR_WIDTH: f32 = 280.0;

enum Drag {
    Idle,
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
enum BoardDrag {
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
}

/// A part detail that can be edited in the inspector.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum InspectorField {
    Prefix,
    Index,
    Name,
    Value,
    Footprint,
    Manufacturer,
    Description,
    Datasheet,
}

/// A title-block field that can be edited in the panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum TitleField {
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
enum BoardField {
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
enum PlacementField {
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
enum RightTab {
    Details,
    Check,
    Title,
    Board,
}

/// What the in-place editor is editing.
enum EditTarget {
    Item { part: Uuid, item: usize },
    Field { part: Uuid, field: InspectorField },
    TitleField(TitleField),
    BoardField(BoardField),
    PlacementField { id: Uuid, field: PlacementField },
    Find,
}

/// The label or field currently being edited.
struct EditState {
    target: EditTarget,
    buffer: String,
}

/// Which field of the New IC dialog has the keyboard.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum DialogField {
    Name,
    Prefix,
    Footprint,
    Table,
}

/// The New IC from a pasted pin table.
struct PinDialog {
    name: String,
    prefix: String,
    footprint: String,
    table: String,
    layout: PinLayout,
    focus: DialogField,
    error: Option<String>,
}

impl PinDialog {
    fn focused_text_mut(&mut self) -> &mut String {
        match self.focus {
            DialogField::Name => &mut self.name,
            DialogField::Prefix => &mut self.prefix,
            DialogField::Footprint => &mut self.footprint,
            DialogField::Table => &mut self.table,
        }
    }
}

fn next_field(field: DialogField, backward: bool) -> DialogField {
    let order = [
        DialogField::Name,
        DialogField::Prefix,
        DialogField::Footprint,
        DialogField::Table,
    ];
    let i = order.iter().position(|f| *f == field).unwrap_or(0);
    let n = order.len();
    if backward {
        order[(i + n - 1) % n]
    } else {
        order[(i + 1) % n]
    }
}

/// One part found in the parts library.
#[derive(Clone)]
struct LibraryEntry {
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
    dialog: Option<PinDialog>,
    ink_color: RGBA,
    ink_width: f64,
    show_library: bool,
    show_right: bool,
    right_tab: RightTab,
    library: Option<Vec<LibraryEntry>>,
    /// Footprint definitions by the name a placement uses, cached after lookup.
    footprint_cache: HashMap<String, Option<Footprint>>,
    /// Board items (placements) selected by clicking in the PCB.
    board_selection: HashSet<Uuid>,
    board_hover: Option<Uuid>,
    board_drag: BoardDrag,
    /// Routing tracks: pending corners and cursor in board millimetres.
    routing: bool,
    route_layer: CopperLayer,
    route_pending: Vec<Pt>,
    route_cursor: Option<Pt>,

    wire_mode: bool,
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
}

impl SheetView {
    pub fn new(
        drawing: Drawing,
        display_name: String,
        path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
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
            dialog: None,
            ink_color: RGBA::INK,
            ink_width: 0.5,
            show_library: false,
            show_right: true,
            right_tab: RightTab::Details,
            library: None,
            footprint_cache: HashMap::new(),
            board_selection: HashSet::new(),
            board_hover: None,
            board_drag: BoardDrag::Idle,
            routing: false,
            route_layer: CopperLayer::Top,
            route_pending: Vec::new(),
            route_cursor: None,
            wire_mode: false,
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
        }
    }

    // MARK: - Geometry

    fn model_at(&self, p: Point<Pixels>) -> Pt {
        let sx: f32 = p.x.into();
        let sy: f32 = p.y.into();
        let zoom = self.zoom.max(0.0001);
        Pt::new(
            ((sx - self.ox) / zoom) as f64,
            (self.sheet_h - (sy - self.oy) / zoom) as f64,
        )
    }

    fn hit_test(&self, p: Pt) -> Option<Uuid> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        page.parts
            .iter()
            .rev()
            .find(|part| part.distance_to(p) <= tolerance)
            .map(|part| part.id)
    }

    /// The text-bearing item (label, pin or text) near `p`, for editing.
    fn hit_editable(&self, p: Pt) -> Option<(Uuid, usize)> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        for part in page.parts.iter().rev() {
            for (i, item) in part.items.iter().enumerate().rev() {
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

    // MARK: - History

    fn push_undo(&mut self) {
        self.undo.push((*self.drawing).clone());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub(crate) fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push((*self.drawing).clone());
            self.drawing = Arc::new(previous);
            self.after_history();
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push((*self.drawing).clone());
            self.drawing = Arc::new(next);
            self.after_history();
        }
    }

    fn after_history(&mut self) {
        let ids: HashSet<Uuid> = self
            .drawing
            .pages
            .get(self.page_index)
            .map(|p| p.parts.iter().map(|x| x.id).collect())
            .unwrap_or_default();
        self.selection.retain(|id| ids.contains(id));
        self.hover = None;
        self.drag = Drag::Idle;
        self.editing = None;
        self.wire_cursor = None;
        self.dirty = true;
    }

    /// Write the drawing to its file without touching the window title.
    fn autosave(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        match ecad_core::document::save_drawing(self.drawing.as_ref(), &path) {
            Ok(()) => self.dirty = false,
            Err(error) => eprintln!("autosave failed: {error:#}"),
        }
    }

    /// Save the window's size and position so the next launch restores it.
    fn save_window_state(&mut self, window: &Window) {
        let b = window.bounds();
        let x: f32 = b.origin.x.into();
        let y: f32 = b.origin.y.into();
        let w: f32 = b.size.width.into();
        let h: f32 = b.size.height.into();
        let state = (x.round(), y.round(), w.round(), h.round());
        if self.last_bounds == Some(state) {
            return;
        }
        self.last_bounds = Some(state);
        if let Some(dir) = crate::app_support_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(
                dir.join("window_state.txt"),
                format!("{} {} {} {}", state.0, state.1, state.2, state.3),
            );
        }
    }

    /// After a change, save once the user pauses for a moment.
    fn maybe_schedule_autosave(&mut self, cx: &mut Context<Self>) {
        if self.path.is_none() || !self.dirty || self.autosave_scheduled {
            return;
        }
        self.autosave_scheduled = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            cx.update(|app| {
                this.update(app, |view, _cx| {
                    view.autosave_scheduled = false;
                    if view.dirty {
                        view.autosave();
                    }
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    // MARK: - Editing

    fn move_selection(&mut self, d: Pt) {
        let selection = self.selection.clone();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    part.move_by(d);
                }
            }
        }
    }

    fn rotate_selection(&mut self, angle: f64) {
        let selection = self.selection.clone();
        let Some(center) = self.selection_center(&selection) else {
            return;
        };
        self.push_undo();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    part.rotate(angle, center);
                }
            }
        }
    }

    fn flip_selection(&mut self) {
        let selection = self.selection.clone();
        let Some(center) = self.selection_center(&selection) else {
            return;
        };
        self.push_undo();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    part.mirror(center.x);
                }
            }
        }
    }

    fn toggle_fill(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let selection = self.selection.clone();
        self.push_undo();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    for item in &mut part.items {
                        if item.can_fill() {
                            item.filled = !item.filled;
                        }
                    }
                }
            }
        }
    }

    fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let selection = self.selection.clone();
        self.push_undo();
        if let Some(page) = self.page_mut() {
            page.parts.retain(|part| !selection.contains(&part.id));
        }
        self.selection.clear();
        self.editing = None;
    }

    // MARK: - Clipboard

    fn copy(&mut self, cx: &mut Context<Self>) {
        let selected: Vec<Part> = match self.drawing.pages.get(self.page_index) {
            Some(page) => page
                .parts
                .iter()
                .filter(|p| self.selection.contains(&p.id))
                .cloned()
                .collect(),
            None => Vec::new(),
        };
        self.clipboard = selected;
        cx.notify();
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if self.clipboard.is_empty() {
            return;
        }
        let clip = self.clipboard.clone();
        self.push_undo();
        let offset = Pt::new(GRID_PITCH, -GRID_PITCH);
        let mut ids = HashSet::new();
        let mut pasted = Vec::new();
        if let Some(page) = self.page_mut() {
            for mut part in clip {
                part.id = Uuid::new_v4();
                part.move_by(offset);
                ids.insert(part.id);
                pasted.push(part.clone());
                page.parts.push(part);
            }
        }
        self.clipboard = pasted;
        self.selection = ids;
        self.editing = None;
        cx.notify();
    }

    // MARK: - Text editing

    fn start_edit(&mut self, part: Uuid, item: usize, cx: &mut Context<Self>) {
        let buffer = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| p.items.get(item))
            .map(|it| it.text.clone());
        if let Some(buffer) = buffer {
            self.selection.clear();
            self.selection.insert(part);
            self.drag = Drag::Idle;
            self.wire_mode = false;
            self.pending.clear();
            self.wire_cursor = None;
            self.editing = Some(EditState {
                target: EditTarget::Item { part, item },
                buffer,
            });
            cx.notify();
        }
    }

    fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        if matches!(&edit.target, EditTarget::Find) {
            self.run_find(&edit.buffer, cx);
            return;
        }
        let buffer = edit.buffer;
        self.push_undo();
        let mut changed = false;
        match edit.target {
            EditTarget::Item { part, item } => {
                if let Some(page) = self.page_mut() {
                    if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                        let field = p.items.get(item).and_then(|it| it.field);
                        match field {
                            Some(LabelField::Reference) => {
                                if let Some((prefix, index)) = PartInfo::parse_reference(&buffer) {
                                    if let Some(info) = p.info.as_mut() {
                                        changed = info.prefix != prefix || info.index != index;
                                        info.prefix = prefix;
                                        info.index = index;
                                    }
                                }
                            }
                            Some(LabelField::Value) => {
                                if let Some(info) = p.info.as_mut() {
                                    changed = info.value != buffer;
                                    info.value = buffer.clone();
                                }
                            }
                            Some(LabelField::Name) => {
                                if let Some(info) = p.info.as_mut() {
                                    changed = info.name != buffer;
                                    info.name = buffer.clone();
                                }
                            }
                            Some(LabelField::Footprint) => {
                                if let Some(info) = p.info.as_mut() {
                                    changed = info.footprint != buffer;
                                    info.footprint = buffer.clone();
                                }
                            }
                            None => {
                                if let Some(it) = p.items.get_mut(item) {
                                    changed = it.text != buffer;
                                    it.text = buffer.clone();
                                }
                            }
                        }
                        if changed {
                            p.sync_labels();
                        }
                    }
                }
            }
            EditTarget::Field { part, field } => {
                if let Some(page) = self.page_mut() {
                    if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                        let value = buffer.trim().to_string();
                        if let Some(info) = p.info.as_mut() {
                            match field {
                                InspectorField::Prefix => {
                                    changed = info.prefix != value;
                                    info.prefix = value;
                                }
                                InspectorField::Index => {
                                    let index = value.parse::<i32>().ok();
                                    changed = info.index != index;
                                    info.index = index;
                                }
                                InspectorField::Name => {
                                    changed = info.name != value;
                                    info.name = value;
                                }
                                InspectorField::Value => {
                                    changed = info.value != value;
                                    info.value = value;
                                }
                                InspectorField::Footprint => {
                                    changed = info.footprint != value;
                                    info.footprint = value;
                                }
                                InspectorField::Manufacturer => {
                                    changed = info.manufacturer != value;
                                    info.manufacturer = value;
                                }
                                InspectorField::Description => {
                                    changed = info.description != value;
                                    info.description = value;
                                }
                                InspectorField::Datasheet => {
                                    changed = info.datasheet != value;
                                    info.datasheet = value;
                                }
                            }
                        }
                        if changed {
                            p.sync_labels();
                        }
                    }
                }
            }
            EditTarget::TitleField(field) => {
                let value = buffer.trim().to_string();
                let current = self
                    .drawing
                    .title_block
                    .as_ref()
                    .map(|block| field.value(block).to_string())
                    .unwrap_or_default();
                if current != value {
                    let block = Arc::make_mut(&mut self.drawing)
                        .title_block
                        .get_or_insert_with(TitleBlock::default);
                    field.set(block, value);
                    changed = true;
                }
            }
            EditTarget::BoardField(field) => {
                let value = buffer.trim().parse::<f64>().ok();
                if let Some(v) = value.filter(|v| v.is_finite()) {
                    changed = match field {
                        BoardField::Scale => {
                            if v > 0.0 {
                                if let Some(board) = self.board_mut() {
                                    board.scale = v;
                                }
                                true
                            } else {
                                false
                            }
                        }
                        BoardField::Width => self.resize_board(Some(v), None),
                        BoardField::Height => self.resize_board(None, Some(v)),
                    };
                }
            }
            EditTarget::PlacementField { id, field } => {
                if let Some(board) = self.board_mut() {
                    if let Some(placement) = board.placements.iter_mut().find(|p| p.id == id) {
                        match field {
                            PlacementField::Rotation => {
                                if let Ok(deg) = buffer.trim().parse::<f64>() {
                                    placement.rotation =
                                        deg.to_radians().rem_euclid(std::f64::consts::TAU);
                                    changed = true;
                                }
                            }
                            PlacementField::X => {
                                if let Ok(v) = buffer.trim().parse::<f64>() {
                                    placement.offset.x = v;
                                    changed = true;
                                }
                            }
                            PlacementField::Y => {
                                if let Ok(v) = buffer.trim().parse::<f64>() {
                                    placement.offset.y = v;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
            EditTarget::Find => {}
        }
        if !changed {
            self.undo.pop();
        }
        cx.notify();
    }

    fn start_field_edit(&mut self, part: Uuid, field: InspectorField, cx: &mut Context<Self>) {
        let buffer = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| p.info.as_ref())
            .map(|info| match field {
                InspectorField::Prefix => info.prefix.clone(),
                InspectorField::Index => info.index.map(|n| n.to_string()).unwrap_or_default(),
                InspectorField::Name => info.name.clone(),
                InspectorField::Value => info.value.clone(),
                InspectorField::Footprint => info.footprint.clone(),
                InspectorField::Manufacturer => info.manufacturer.clone(),
                InspectorField::Description => info.description.clone(),
                InspectorField::Datasheet => info.datasheet.clone(),
            });
        if let Some(buffer) = buffer {
            self.selection.clear();
            self.selection.insert(part);
            self.drag = Drag::Idle;
            self.wire_mode = false;
            self.pending.clear();
            self.wire_cursor = None;
            self.editing = Some(EditState {
                target: EditTarget::Field { part, field },
                buffer,
            });
            cx.notify();
        }
    }

    fn start_title_edit(&mut self, field: TitleField, cx: &mut Context<Self>) {
        let buffer = self
            .drawing
            .title_block
            .as_ref()
            .map(|block| field.value(block).to_string())
            .unwrap_or_default();
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        self.editing = Some(EditState {
            target: EditTarget::TitleField(field),
            buffer,
        });
        cx.notify();
    }

    /// The title-block field under `p`, if any.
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

    fn toggle_label(&mut self, part: Uuid, field: LabelField, cx: &mut Context<Self>) {
        self.push_undo();
        let mut changed = false;
        if let Some(page) = self.page_mut() {
            if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                let visible = p.shows_label(field);
                p.set_label(field, !visible);
                if !visible {
                    p.sync_labels();
                }
                changed = true;
            }
        }
        if !changed {
            self.undo.pop();
        }
        cx.notify();
    }

    fn toggle_pin_names(&mut self, part: Uuid, cx: &mut Context<Self>) {
        self.push_undo();
        let mut changed = false;
        if let Some(page) = self.page_mut() {
            if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                let visible = p.shows_pin_names();
                p.set_pin_names(!visible);
                changed = true;
            }
        }
        if !changed {
            self.undo.pop();
        }
        cx.notify();
    }

    // MARK: - Parts library

    fn ensure_library(&mut self) {
        if self.library.is_some() {
            return;
        }
        self.library = Some(scan_library(default_library_root()));
    }

    fn place_from_library(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.library.as_ref().and_then(|e| e.get(index)).cloned() else {
            return;
        };
        let definition = match ecad_core::document::load_part(&entry.path) {
            Ok(part) => part,
            Err(error) => {
                eprintln!("could not load {}: {error:#}", entry.path.display());
                return;
            }
        };
        let centre = self
            .model_at(point(px(self.viewport_w / 2.0), px(self.viewport_h / 2.0)))
            .snapped(GRID_PITCH);
        let link = LibraryLink::new(entry.rel.clone(), centre);
        let items = definition
            .items
            .iter()
            .map(|item| link.apply(item))
            .collect();
        let mut placed = Part::new(items, definition.info.clone());
        placed.link = Some(link);
        let mut used = self.drawing.used_indices();
        let mut one = vec![placed];
        number_parts(&mut one, &mut used);
        let mut placed = one.pop().unwrap();
        placed.sync_labels();
        let id = placed.id;
        self.push_undo();
        if let Some(page) = self.page_mut() {
            page.parts.push(placed);
        }
        self.selection.clear();
        self.selection.insert(id);
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        cx.notify();
    }

    pub(crate) fn open_pin_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(PinDialog {
            name: String::new(),
            prefix: "U".to_string(),
            footprint: String::new(),
            table: String::new(),
            layout: PinLayout::PowerLeft,
            focus: DialogField::Table,
            error: None,
        });
        self.editing = None;
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        window.focus(&self.focus);
        cx.notify();
    }

    fn create_pin_part(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.as_ref() else {
            return;
        };
        let rows = PinTable::parse(&dialog.table);
        if rows.is_empty() {
            if let Some(d) = self.dialog.as_mut() {
                d.error = Some("No pins found in the table.".to_string());
            }
            cx.notify();
            return;
        }
        let name = dialog.name.clone();
        let prefix = dialog.prefix.clone();
        let footprint = dialog.footprint.clone();
        let layout = dialog.layout;
        let mut placed = PinTable::make_part(&rows, &name, &prefix, &footprint, layout);
        let centre = self
            .model_at(point(px(self.viewport_w / 2.0), px(self.viewport_h / 2.0)))
            .snapped(GRID_PITCH);
        for item in &mut placed.items {
            item.move_by(centre);
        }
        let mut used = self.drawing.used_indices();
        let mut one = vec![placed];
        number_parts(&mut one, &mut used);
        let mut placed = one.pop().unwrap();
        placed.sync_labels();
        let id = placed.id;
        self.push_undo();
        if let Some(page) = self.page_mut() {
            page.parts.push(placed);
        }
        self.selection.clear();
        self.selection.insert(id);
        self.dialog = None;
        self.drag = Drag::Idle;
        cx.notify();
    }

    fn pin_dialog_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.to_lowercase();
        let command = ev.keystroke.modifiers.platform;
        let shift = ev.keystroke.modifiers.shift;

        if key == "escape" {
            self.dialog = None;
            cx.notify();
            return;
        }
        if (key == "enter" || key == "return") && command {
            self.create_pin_part(cx);
            return;
        }
        if key == "v" && command {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                if let Some(dialog) = self.dialog.as_mut() {
                    dialog.focused_text_mut().push_str(&text);
                }
            }
            cx.notify();
            return;
        }
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        match key.as_str() {
            "enter" | "return" => {
                if dialog.focus == DialogField::Table {
                    dialog.table.push('\n');
                } else {
                    dialog.focus = next_field(dialog.focus, shift);
                }
            }
            "tab" => dialog.focus = next_field(dialog.focus, shift),
            "backspace" | "delete" => {
                dialog.focused_text_mut().pop();
            }
            _ => {
                if !command {
                    let typed = ev
                        .keystroke
                        .key_char
                        .clone()
                        .or_else(|| (key == "space").then(|| " ".to_string()));
                    if let Some(typed) = typed {
                        if !typed.is_empty() && typed.chars().all(|c| !c.is_control()) {
                            dialog.focused_text_mut().push_str(&typed);
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    fn pin_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(dialog) = self.dialog.as_ref() else {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        };
        let name = dialog.name.clone();
        let prefix = dialog.prefix.clone();
        let footprint = dialog.footprint.clone();
        let table = dialog.table.clone();
        let layout = dialog.layout;
        let focus = dialog.focus;
        let error = dialog.error.clone();
        let is_empty = table.is_empty();
        let pin_count = PinTable::parse(&table).len();

        let field_value = |value: &str, focused: bool| -> String {
            if focused {
                format!("{value}\u{258f}")
            } else if value.is_empty() {
                "\u{2014}".to_string()
            } else {
                value.to_string()
            }
        };

        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .w(px(560.0))
            .p(px(16.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(rgb(0x999999))
            .bg(rgb(0xffffff))
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {});
        panel = panel.child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .child("New IC"),
        );
        panel = panel.child(div().text_sm().child(
            "Paste a datasheet pin table: one pin per line — number, name, \
             type (in, out, io, power, passive, nc) and side (L, R, T, B).",
        ));

        for (label, value, field) in [
            ("Name", name.as_str(), DialogField::Name),
            ("Prefix", prefix.as_str(), DialogField::Prefix),
            ("Footprint", footprint.as_str(), DialogField::Footprint),
        ] {
            let focused = focus == field;
            let bg = if focused {
                rgb(0xd6e4ff)
            } else {
                rgb(0xffffff)
            };
            let shown = field_value(value, focused);
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().w(px(72.0)).text_sm().child(label))
                    .child(
                        div()
                            .flex_1()
                            .px(px(5.0))
                            .py(px(3.0))
                            .border_1()
                            .border_color(rgb(0xcccccc))
                            .bg(bg)
                            .child(shown)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev: &MouseDownEvent, _w, cx| {
                                    if let Some(d) = this.dialog.as_mut() {
                                        d.focus = field;
                                    }
                                    cx.notify();
                                }),
                            ),
                    ),
            );
        }

        let mut layout_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(72.0)).text_sm().child("Layout"));
        layout_row = layout_row.child(tool_button(
            cx,
            "Power left",
            layout == PinLayout::PowerLeft,
            |this, cx| {
                if let Some(d) = this.dialog.as_mut() {
                    d.layout = PinLayout::PowerLeft;
                }
                cx.notify();
            },
        ));
        layout_row = layout_row.child(tool_button(
            cx,
            "Split",
            layout == PinLayout::Split,
            |this, cx| {
                if let Some(d) = this.dialog.as_mut() {
                    d.layout = PinLayout::Split;
                }
                cx.notify();
            },
        ));
        layout_row = layout_row.child(tool_button(
            cx,
            "Package",
            layout == PinLayout::Package,
            |this, cx| {
                if let Some(d) = this.dialog.as_mut() {
                    d.layout = PinLayout::Package;
                }
                cx.notify();
            },
        ));
        panel = panel.child(layout_row);

        let table_focused = focus == DialogField::Table;
        let table_bg = if table_focused {
            rgb(0xd6e4ff)
        } else {
            rgb(0xffffff)
        };
        let mut lines = div().flex().flex_col().w_full();
        let split: Vec<&str> = table.split('\n').collect();
        let last = split.len().saturating_sub(1);
        for (i, line) in split.iter().enumerate() {
            let mut text = line.to_string();
            if table_focused && i == last {
                text.push('\u{258f}');
            }
            lines = lines.child(div().child(text));
        }
        if is_empty && !table_focused {
            lines = lines.child(div().text_sm().child("(paste the pin table here)"));
        }
        panel = panel.child(
            div()
                .id("ecad-pin-tableinput")
                .flex()
                .flex_col()
                .h(px(220.0))
                .w_full()
                .p(px(6.0))
                .border_1()
                .border_color(rgb(0xcccccc))
                .bg(table_bg)
                .overflow_y_scroll()
                .child(lines)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseDownEvent, _w, cx| {
                        if let Some(d) = this.dialog.as_mut() {
                            d.focus = DialogField::Table;
                        }
                        cx.notify();
                    }),
                ),
        );

        let mut footer = div().flex().items_center().gap(px(8.0));
        footer = footer.child(div().text_sm().child(format!("{pin_count} pin(s)")));
        if let Some(error) = error {
            footer = footer.child(div().text_sm().child(format!("\u{26a0} {error}")));
        }
        footer = footer.child(div().flex_1());
        footer = footer.child(tool_button(cx, "Cancel", false, |this, cx| {
            this.dialog = None;
            cx.notify();
        }));
        footer = footer.child(tool_button(cx, "Create", true, |this, cx| {
            this.create_pin_part(cx)
        }));
        panel = panel.child(footer);

        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000066))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(panel)
            .into_any_element()
    }

    fn library_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_library {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        self.ensure_library();
        let count = self.library.as_ref().map(|v| v.len()).unwrap_or(0);
        let entries: Vec<(usize, String)> = self
            .library
            .as_ref()
            .map(|v| {
                v.iter()
                    .enumerate()
                    .map(|(i, e)| (i, e.rel.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let mut rows = div().flex().flex_col().gap(px(1.0));
        for (i, label) in entries {
            rows = rows.child(
                div()
                    .text_sm()
                    .px(px(4.0))
                    .py(px(2.0))
                    .rounded(px(3.0))
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            this.place_from_library(i, cx)
                        }),
                    ),
            );
        }
        div()
            .id("ecad-library")
            .absolute()
            .top(px(92.0))
            .bottom(px(34.0))
            .left(px(0.0))
            .w(px(240.0))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(0xcccccc))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .p(px(6.0))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Library ({count})")),
                    )
                    .child(rows),
            )
            .into_any_element()
    }

    fn inspector_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_right || self.right_tab != RightTab::Details {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let mut content = div().flex().flex_col().gap(px(3.0)).p(px(8.0));
        content = content.child(div().font_weight(FontWeight::BOLD).child("Part Details"));

        let selected: Vec<Uuid> = self.selection.iter().copied().collect();
        if selected.len() != 1 {
            let text = if selected.is_empty() {
                "No selection".to_string()
            } else {
                format!("{} selected", selected.len())
            };
            content = content.child(div().text_sm().child(text));
        } else if let Some(part) = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == selected[0]))
        {
            let id = part.id;
            if let Some(info) = part.info.clone() {
                content = content.child(div().text_sm().child(info.reference()));

                let rows: [(&str, InspectorField, String); 8] = [
                    ("Prefix", InspectorField::Prefix, info.prefix.clone()),
                    (
                        "Index",
                        InspectorField::Index,
                        info.index.map(|n| n.to_string()).unwrap_or_default(),
                    ),
                    ("Name", InspectorField::Name, info.name.clone()),
                    ("Value", InspectorField::Value, info.value.clone()),
                    (
                        "Footprint",
                        InspectorField::Footprint,
                        info.footprint.clone(),
                    ),
                    (
                        "Manufacturer",
                        InspectorField::Manufacturer,
                        info.manufacturer.clone(),
                    ),
                    (
                        "Description",
                        InspectorField::Description,
                        info.description.clone(),
                    ),
                    (
                        "Datasheet",
                        InspectorField::Datasheet,
                        info.datasheet.clone(),
                    ),
                ];
                for (label, field, value) in rows {
                    let editing_buffer = match &self.editing {
                        Some(state) => match &state.target {
                            EditTarget::Field { part, field: f } if *part == id && *f == field => {
                                Some(state.buffer.clone())
                            }
                            _ => None,
                        },
                        None => None,
                    };
                    let editing = editing_buffer.is_some();
                    let shown = editing_buffer.unwrap_or(value);
                    let bg = if editing {
                        rgb(0xd6e4ff)
                    } else {
                        rgb(0xffffff)
                    };
                    let row = div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().w(px(84.0)).text_sm().child(label))
                        .child(
                            div()
                                .flex_1()
                                .px(px(4.0))
                                .py(px(2.0))
                                .border_1()
                                .border_color(rgb(0xcccccc))
                                .bg(bg)
                                .child(shown),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                                this.start_field_edit(id, field, cx)
                            }),
                        );
                    content = content.child(row);
                }

                content = content.child(
                    div()
                        .mt(px(4.0))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child("Labels"),
                );
                let mut label_row = div().flex().items_center().gap(px(4.0));
                for field in LabelField::ALL {
                    let on = part.shows_label(field);
                    let text = format!("{} {}", if on { "✓" } else { "·" }, field.title());
                    let bg = if on { rgb(0xd6e4ff) } else { rgb(0xffffff) };
                    label_row = label_row.child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(3.0))
                            .border_1()
                            .border_color(rgb(0x9a9a9a))
                            .bg(bg)
                            .text_sm()
                            .child(text)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                                    this.toggle_label(id, field, cx)
                                }),
                            ),
                    );
                }
                let on = part.shows_pin_names();
                let bg = if on { rgb(0xd6e4ff) } else { rgb(0xffffff) };
                label_row = label_row.child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(3.0))
                        .border_1()
                        .border_color(rgb(0x9a9a9a))
                        .bg(bg)
                        .text_sm()
                        .child(format!("{} Pin names", if on { "✓" } else { "·" }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                                this.toggle_pin_names(id, cx)
                            }),
                        ),
                );
                content = content.child(label_row);

                let pins: Vec<(i32, String, String)> = part
                    .items
                    .iter()
                    .filter(|i| i.kind == PrimitiveKind::Pin)
                    .map(|i| {
                        (
                            i.number,
                            i.text.clone(),
                            i.pin_type
                                .map(|t| t.title().to_string())
                                .unwrap_or_default(),
                        )
                    })
                    .collect();
                if !pins.is_empty() {
                    content = content.child(
                        div()
                            .mt(px(4.0))
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child("Pins"),
                    );
                    for (number, name, ty) in pins {
                        content = content.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_sm()
                                .child(div().w(px(28.0)).child(number.to_string()))
                                .child(div().flex_1().child(name))
                                .child(div().w(px(96.0)).child(ty)),
                        );
                    }
                }
            } else {
                content = content.child(div().text_sm().child("(no details)"));
            }
        } else {
            content = content.child(div().text_sm().child("(missing)"));
        }

        div()
            .id("ecad-inspector")
            .absolute()
            .top(px(92.0))
            .bottom(px(34.0))
            .right(px(0.0))
            .w(px(280.0))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(0xcccccc))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(content)
            .into_any_element()
    }

    fn place(&mut self, kind: PrimitiveKind, cx: &mut Context<Self>) {
        if kind == PrimitiveKind::Wire {
            self.set_wire_mode(true, cx);
            return;
        }
        let centre = self
            .model_at(point(px(self.viewport_w / 2.0), px(self.viewport_h / 2.0)))
            .snapped(GRID_PITCH);
        self.push_undo();
        let mut item = Primitive::template(kind);
        item.color = self.ink_color;
        item.line_width = self.ink_width;
        item.move_by(centre);
        let part = Part::new(vec![item], None);
        let id = part.id;
        if let Some(page) = self.page_mut() {
            page.parts.push(part);
        }
        self.selection.clear();
        self.selection.insert(id);
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        cx.notify();
    }

    fn set_ink_width(&mut self, width: f64, cx: &mut Context<Self>) {
        self.ink_width = width;
        if !self.selection.is_empty() {
            let selection = self.selection.clone();
            self.push_undo();
            if let Some(page) = self.page_mut() {
                for part in page.parts.iter_mut() {
                    if selection.contains(&part.id) {
                        for item in &mut part.items {
                            item.line_width = width;
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    fn set_ink_color(&mut self, color: RGBA, cx: &mut Context<Self>) {
        self.ink_color = color;
        if !self.selection.is_empty() {
            let selection = self.selection.clone();
            self.push_undo();
            if let Some(page) = self.page_mut() {
                for part in page.parts.iter_mut() {
                    if selection.contains(&part.id) {
                        for item in &mut part.items {
                            item.color = color;
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    fn set_wire_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        self.wire_mode = on;
        self.pending.clear();
        self.wire_cursor = None;
        cx.notify();
    }

    fn set_page(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.drawing.pages.len() {
            return;
        }
        self.page_index = index;
        self.selection.clear();
        self.hover = None;
        self.editing = None;
        self.drag = Drag::Idle;
        self.pending.clear();
        self.wire_cursor = None;
        self.board_selection.clear();
        self.board_hover = None;
        self.board_drag = BoardDrag::Idle;
        self.routing = false;
        self.route_pending.clear();
        self.route_cursor = None;
        cx.notify();
    }

    fn reveal(&mut self, page: usize, point: Pt, part: Option<Uuid>, cx: &mut Context<Self>) {
        if page < self.drawing.pages.len() {
            self.page_index = page;
        }
        self.selection.clear();
        if let Some(id) = part {
            self.selection.insert(id);
        }
        self.hover = None;
        self.editing = None;
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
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
        let top = 92.0;
        let bottom = 44.0;
        let screen_x = left + (self.viewport_w - left - right) / 2.0;
        let screen_y = top + (self.viewport_h - top - bottom) / 2.0;
        self.ox = screen_x - point.x as f32 * self.zoom;
        self.oy = screen_y - (self.sheet_h - point.y as f32) * self.zoom;
        self.fits = false;
        self.board_selection.clear();
        self.board_hover = None;
        self.board_drag = BoardDrag::Idle;
        self.routing = false;
        self.route_pending.clear();
        self.route_cursor = None;
        cx.notify();
    }

    fn check_panel(&mut self, cx: &mut Context<Self>, issues: &[DesignIssue]) -> AnyElement {
        if !self.show_right || self.right_tab != RightTab::Check {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let errors = issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .count();
        let warnings = issues.len() - errors;
        let mut content = div().flex().flex_col().gap(px(3.0)).p(px(8.0));
        content = content.child(div().font_weight(FontWeight::BOLD).child("Check Design"));
        let summary = if issues.is_empty() {
            "No problems found".to_string()
        } else {
            format!("{errors} error(s), {warnings} warning(s)")
        };
        content = content.child(div().text_sm().child(summary));
        for issue in issues {
            let color = if issue.severity == Severity::Error {
                rgb(0xcc3333)
            } else {
                rgb(0xe08a1a)
            };
            let page = issue.page;
            let point = issue.point;
            let part = issue.part;
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(2.0))
                    .py(px(1.0))
                    .child(div().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(color))
                    .child(div().flex_1().text_sm().child(issue.message.clone()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            this.reveal(page, point, part, cx)
                        }),
                    ),
            );
        }
        div()
            .id("ecad-check")
            .absolute()
            .top(px(92.0))
            .bottom(px(34.0))
            .right(px(0.0))
            .w(px(INSPECTOR_WIDTH))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(0xcccccc))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(content)
            .into_any_element()
    }

    fn title_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_right || self.right_tab != RightTab::Title {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let block = self.drawing.title_block.clone().unwrap_or_default();
        let mut content = div().flex().flex_col().gap(px(3.0)).p(px(8.0));
        content = content.child(div().font_weight(FontWeight::BOLD).child("Title Block"));
        content = content.child(
            div()
                .text_sm()
                .child("Shown in the sheet's bottom-right corner."),
        );
        for field in TitleField::ALL {
            let value = field.value(&block).to_string();
            let editing_buffer = match &self.editing {
                Some(state) => match &state.target {
                    EditTarget::TitleField(f) if *f == field => Some(state.buffer.clone()),
                    _ => None,
                },
                None => None,
            };
            let editing = editing_buffer.is_some();
            let shown = editing_buffer.unwrap_or(value);
            let bg = if editing {
                rgb(0xd6e4ff)
            } else {
                rgb(0xffffff)
            };
            let row = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(84.0)).text_sm().child(field.label()))
                .child(
                    div()
                        .flex_1()
                        .px(px(4.0))
                        .py(px(2.0))
                        .border_1()
                        .border_color(rgb(0xcccccc))
                        .bg(bg)
                        .child(shown),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.start_title_edit(field, cx)
                    }),
                );
            content = content.child(row);
        }
        div()
            .id("ecad-title")
            .absolute()
            .top(px(92.0))
            .bottom(px(34.0))
            .right(px(0.0))
            .w(px(INSPECTOR_WIDTH))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(0xcccccc))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(content)
            .into_any_element()
    }

    fn start_board_field_edit(&mut self, field: BoardField, cx: &mut Context<Self>) {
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
            buffer,
        });
        cx.notify();
    }

    fn start_placement_field_edit(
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
            buffer,
        });
        cx.notify();
    }

    /// Resize the board's outline to `w`×`h`, keeping its top-left corner.
    fn resize_board(&mut self, w: Option<f64>, h: Option<f64>) -> bool {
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

    fn set_placement_side(&mut self, id: Uuid, bottom: bool, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    fn board_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_right || self.right_tab != RightTab::Board {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let mut content = div().flex().flex_col().gap(px(3.0)).p(px(8.0));
        content = content.child(div().font_weight(FontWeight::BOLD).child("Board"));

        let Some(board) = self.board_ref().cloned() else {
            content = content.child(div().text_sm().child("No PCB on this page."));
            return div()
                .id("ecad-board")
                .absolute()
                .top(px(92.0))
                .bottom(px(34.0))
                .right(px(0.0))
                .w(px(INSPECTOR_WIDTH))
                .bg(rgb(0xfafafa))
                .border_1()
                .border_color(rgb(0xcccccc))
                .overflow_y_scroll()
                .on_mouse_down(MouseButton::Left, |_e, _w, _c| {})
                .child(content)
                .into_any_element();
        };

        let bounds = board.outline_bounds();
        let fields = [
            (BoardField::Scale, format!("{}", board.scale)),
            (BoardField::Width, format!("{}", bounds.w)),
            (BoardField::Height, format!("{}", bounds.h)),
        ];
        for (field, value) in fields {
            let editing_buffer = match &self.editing {
                Some(state) => match &state.target {
                    EditTarget::BoardField(f) if *f == field => Some(state.buffer.clone()),
                    _ => None,
                },
                None => None,
            };
            let editing = editing_buffer.is_some();
            let shown = editing_buffer.unwrap_or(value);
            let bg = if editing {
                rgb(0xd6e4ff)
            } else {
                rgb(0xffffff)
            };
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(90.0)).text_sm().child(field.label()))
                    .child(
                        div()
                            .flex_1()
                            .px(px(4.0))
                            .py(px(2.0))
                            .border_1()
                            .border_color(rgb(0xcccccc))
                            .bg(bg)
                            .child(shown),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _w, cx| {
                            this.start_board_field_edit(field, cx)
                        }),
                    ),
            );
        }

        for (label, value) in [
            ("Layers", format!("{}", board.layer_count)),
            ("Thickness", format!("{:.2} mm", board.thickness)),
            ("Copper", board.copper_weight.clone()),
            ("Mask", board.mask_colour.clone()),
            ("Finish", board.finish.clone()),
            ("Footprints", format!("{}", board.placements.len())),
            ("Tracks", format!("{}", board.tracks.len())),
            ("Vias", format!("{}", board.vias.len())),
        ] {
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(90.0)).text_sm().child(label))
                    .child(div().flex_1().text_sm().child(value)),
            );
        }

        let selected: Vec<Uuid> = self
            .board_selection
            .iter()
            .copied()
            .filter(|id| board.placements.iter().any(|p| p.id == *id))
            .collect();
        if selected.len() == 1 {
            let id = selected[0];
            if let Some(placement) = board.placements.iter().find(|p| p.id == id) {
                let reference = self
                    .drawing
                    .board_parts()
                    .into_iter()
                    .find(|part| part.id == placement.part)
                    .and_then(|part| part.info.as_ref().map(|info| info.reference()))
                    .unwrap_or_default();
                content = content.child(
                    div()
                        .mt(px(6.0))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(format!("Placement {reference}")),
                );
                let bottom = placement.is_bottom();
                let mut side_row = div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(90.0)).text_sm().child("Side"));
                side_row = side_row.child(tool_button(cx, "Top", !bottom, move |this, cx| {
                    this.set_placement_side(id, false, cx)
                }));
                side_row = side_row.child(tool_button(cx, "Bottom", bottom, move |this, cx| {
                    this.set_placement_side(id, true, cx)
                }));
                content = content.child(side_row);

                let pfields = [
                    (
                        PlacementField::Rotation,
                        format!("{:.1}", placement.rotation.to_degrees().rem_euclid(360.0)),
                    ),
                    (PlacementField::X, format!("{:.3}", placement.offset.x)),
                    (PlacementField::Y, format!("{:.3}", placement.offset.y)),
                ];
                for (field, value) in pfields {
                    let editing_buffer = match &self.editing {
                        Some(state) => match &state.target {
                            EditTarget::PlacementField { id: fid, field: f }
                                if *fid == id && *f == field =>
                            {
                                Some(state.buffer.clone())
                            }
                            _ => None,
                        },
                        None => None,
                    };
                    let editing = editing_buffer.is_some();
                    let shown = editing_buffer.unwrap_or(value);
                    let bg = if editing {
                        rgb(0xd6e4ff)
                    } else {
                        rgb(0xffffff)
                    };
                    content = content.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().w(px(90.0)).text_sm().child(field.label()))
                            .child(
                                div()
                                    .flex_1()
                                    .px(px(4.0))
                                    .py(px(2.0))
                                    .border_1()
                                    .border_color(rgb(0xcccccc))
                                    .bg(bg)
                                    .child(shown),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev: &MouseDownEvent, _w, cx| {
                                    this.start_placement_field_edit(id, field, cx)
                                }),
                            ),
                    );
                }
            }
        }

        div()
            .id("ecad-board")
            .absolute()
            .top(px(92.0))
            .bottom(px(34.0))
            .right(px(0.0))
            .w(px(INSPECTOR_WIDTH))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(0xcccccc))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_e, _w, _c| {})
            .child(content)
            .into_any_element()
    }

    pub(crate) fn start_find(&mut self, cx: &mut Context<Self>) {
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        self.editing = Some(EditState {
            target: EditTarget::Find,
            buffer: String::new(),
        });
        cx.notify();
    }

    fn select_and_reveal(
        &mut self,
        page: usize,
        ids: Vec<Uuid>,
        point: Pt,
        cx: &mut Context<Self>,
    ) {
        if page < self.drawing.pages.len() {
            self.page_index = page;
        }
        self.selection = ids.into_iter().collect();
        self.hover = None;
        self.editing = None;
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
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
        let top = 92.0;
        let bottom = 44.0;
        let screen_x = left + (self.viewport_w - left - right) / 2.0;
        let screen_y = top + (self.viewport_h - top - bottom) / 2.0;
        self.ox = screen_x - point.x as f32 * self.zoom;
        self.oy = screen_y - (self.sheet_h - point.y as f32) * self.zoom;
        self.fits = false;
        cx.notify();
    }

    fn run_find(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let upper = query.to_uppercase();

        // 1. A part by reference.
        let reference_hit: Option<(usize, Vec<Uuid>, Pt)> = {
            let mut hit = None;
            'parts: for (p, page) in self.drawing.pages.iter().enumerate() {
                for part in &page.parts {
                    let matches = part
                        .info
                        .as_ref()
                        .map(|info| info.reference().to_uppercase() == upper)
                        .unwrap_or(false);
                    if matches {
                        hit = Some((p, vec![part.id], part.reference_point()));
                        break 'parts;
                    }
                }
            }
            hit
        };
        if let Some((page, ids, point)) = reference_hit {
            self.select_and_reveal(page, ids, point, cx);
            return;
        }

        // 2. A net by name.
        let netlist = Netlist::new(self.drawing.as_ref());
        if let Some(net) = netlist
            .nets
            .iter()
            .find(|n| n.name.eq_ignore_ascii_case(query))
        {
            let refs: Vec<ItemRef> = net
                .wires
                .iter()
                .chain(&net.labels)
                .chain(&net.pins)
                .copied()
                .collect();
            let mut found: Option<(usize, Vec<Uuid>, Pt)> = None;
            'pages: for (p, page) in self.drawing.pages.iter().enumerate() {
                let mut ids: Vec<Uuid> = Vec::new();
                let mut point: Option<Pt> = None;
                for r in &refs {
                    if let Some(part) = page.parts.iter().find(|part| part.id == r.part) {
                        if !ids.contains(&part.id) {
                            ids.push(part.id);
                        }
                        if point.is_none() {
                            if let Some(item) = part.items.get(r.item) {
                                point = item.points.first().copied();
                            }
                        }
                    }
                }
                if !ids.is_empty() {
                    found = Some((p, ids, point.unwrap_or(Pt::ORIGIN)));
                    break 'pages;
                }
            }
            if let Some((page, ids, point)) = found {
                self.select_and_reveal(page, ids, point, cx);
                return;
            }
        }

        // 3. Parts by value or name.
        let value_hit: Option<(usize, Vec<Uuid>, Pt)> = {
            let mut hit = None;
            'vals: for (p, page) in self.drawing.pages.iter().enumerate() {
                let mut ids: Vec<Uuid> = Vec::new();
                let mut point: Option<Pt> = None;
                for part in &page.parts {
                    if let Some(info) = &part.info {
                        if info.value.eq_ignore_ascii_case(query)
                            || info.name.eq_ignore_ascii_case(query)
                        {
                            ids.push(part.id);
                            if point.is_none() {
                                point = Some(part.reference_point());
                            }
                        }
                    }
                }
                if !ids.is_empty() {
                    hit = Some((p, ids, point.unwrap_or(Pt::ORIGIN)));
                    break 'vals;
                }
            }
            hit
        };
        match value_hit {
            Some((page, ids, point)) => self.select_and_reveal(page, ids, point, cx),
            None => eprintln!("find: no match for {query:?}"),
        }
    }

    pub(crate) fn annotate(&mut self, cx: &mut Context<Self>) {
        let mut used = self.drawing.used_indices();
        self.push_undo();
        let drawing = Arc::make_mut(&mut self.drawing);
        let mut changed = false;
        for page in &mut drawing.pages {
            let before: Vec<Option<i32>> = page
                .parts
                .iter()
                .map(|part| part.info.as_ref().and_then(|info| info.index))
                .collect();
            number_parts(&mut page.parts, &mut used);
            let after: Vec<Option<i32>> = page
                .parts
                .iter()
                .map(|part| part.info.as_ref().and_then(|info| info.index))
                .collect();
            if before != after {
                changed = true;
            }
        }
        if !changed {
            self.undo.pop();
        }
        cx.notify();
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

    fn wire_click(&mut self, p: Pt, click_count: usize, cx: &mut Context<Self>) {
        let p = p.snapped(GRID_PITCH);
        match self.pending.last().copied() {
            None => self.pending.push(p),
            Some(last) => {
                if last.distance(p) > 1e-6 {
                    append_route(&mut self.pending, last, p);
                }
            }
        }
        self.wire_cursor = Some(p);
        if click_count >= 2 {
            self.finish_wire(cx);
        } else {
            cx.notify();
        }
    }

    fn finish_wire(&mut self, cx: &mut Context<Self>) {
        if self.pending.len() >= 2 {
            self.push_undo();
            let mut item = Primitive::new(PrimitiveKind::Wire, self.pending.clone());
            item.color = self.ink_color;
            item.line_width = self.ink_width;
            item.simplify_wire();
            let part = Part::new(vec![item], None);
            if let Some(page) = self.page_mut() {
                page.parts.push(part);
            }
        }
        self.pending.clear();
        self.wire_cursor = None;
        cx.notify();
    }

    // MARK: - Files

    fn write_to(&mut self, path: &Path) {
        match ecad_core::document::save_drawing(self.drawing.as_ref(), path) {
            Ok(()) => {
                self.path = Some(path.to_path_buf());
                self.display_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Untitled")
                    .to_string();
                self.dirty = false;
                self.autosave_scheduled = false;
            }
            Err(error) => eprintln!("could not save {}: {error:#}", path.display()),
        }
    }

    pub(crate) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.path.clone() {
            self.write_to(&path);
            window.set_window_title(&format!("eCad — {}", self.display_name));
            cx.notify();
        } else {
            self.save_as(cx);
        }
    }

    pub(crate) fn save_as(&mut self, cx: &mut Context<Self>) {
        let directory = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("{}.ecad", self.display_name);
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else {
                return;
            };
            cx.update(|app| {
                this.update(app, |view, cx| {
                    view.write_to(&path);
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn import_kicad_schematic(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import a KiCad schematic (.kicad_sch)".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported")
                .to_string();
            let Ok(text) = std::fs::read_to_string(&path) else {
                return;
            };
            let result = ecad_core::kicad::import_schematic(&text, &name);
            cx.update(|app| {
                this.update(app, |view, cx| {
                    match result {
                        Ok(imported) => {
                            for note in &imported.notes {
                                eprintln!("{note}");
                            }
                            view.drawing = Arc::new(imported.drawing);
                            view.path = None;
                            view.display_name = name;
                            view.page_index = 0;
                            view.selection.clear();
                            view.board_selection.clear();
                            view.board_hover = None;
                            view.board_drag = BoardDrag::Idle;
                            view.editing = None;
                            view.drag = Drag::Idle;
                            view.undo.clear();
                            view.redo.clear();
                            view.dirty = true;
                            view.autosave_scheduled = false;
                            view.fits = true;
                        }
                        Err(error) => {
                            eprintln!("could not import {}: {error:#}", path.display())
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn import_kicad_symbols(&mut self, cx: &mut Context<Self>) {
        let Some(root) = default_library_root() else {
            eprintln!("no library folder found");
            return;
        };
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import KiCad symbol libraries (.kicad_sym)".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let dir = root.join("Imported");
            let _ = std::fs::create_dir_all(&dir);
            let mut written = 0usize;
            let mut failed = 0usize;
            for path in paths {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    failed += 1;
                    continue;
                };
                match ecad_core::kicad::import_symbols(&text) {
                    Ok(parts) => {
                        for imported in parts {
                            let safe = imported
                                .filename
                                .replace(|c: char| c == '/' || c == '\\', "-");
                            let out = dir.join(format!("{safe}.ecadpart"));
                            let saved = ecad_core::document::write_part(&imported.part)
                                .ok()
                                .and_then(|bytes| std::fs::write(&out, bytes).ok());
                            if saved.is_some() {
                                written += 1;
                            } else {
                                failed += 1;
                            }
                        }
                    }
                    Err(error) => {
                        eprintln!("{}: {error:#}", path.display());
                        failed += 1;
                    }
                }
            }
            eprintln!("KiCad symbols: {written} imported, {failed} failed");
            cx.update(|app| {
                this.update(app, |view, cx| {
                    view.library = None;
                    view.footprint_cache.clear();
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn import_kicad_footprint(&mut self, cx: &mut Context<Self>) {
        let Some(root) = default_library_root() else {
            eprintln!("no library folder found");
            return;
        };
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import KiCad footprints (.kicad_mod)".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let dir = root.join("Footprints");
            let _ = std::fs::create_dir_all(&dir);
            let mut written = 0usize;
            let mut failed = 0usize;
            for path in paths {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    failed += 1;
                    continue;
                };
                match ecad_core::kicad::import_footprint(&text) {
                    Ok(footprint) => {
                        let safe = footprint.name.replace(|c| c == '/' || c == ':', "-");
                        let saved = ecad_core::document::write_footprint(&footprint)
                            .ok()
                            .and_then(|bytes| {
                                std::fs::write(dir.join(format!("{safe}.ecadfoot")), bytes).ok()
                            });
                        if saved.is_some() {
                            written += 1;
                        } else {
                            failed += 1;
                        }
                    }
                    Err(error) => {
                        eprintln!("{}: {error:#}", path.display());
                        failed += 1;
                    }
                }
            }
            eprintln!("KiCad footprints: {written} imported, {failed} failed");
            cx.update(|app| {
                this.update(app, |view, cx| {
                    view.footprint_cache.clear();
                    view.library = None;
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn export_bom(&mut self, cx: &mut Context<Self>) {
        let csv = ecad_core::Bom::csv(self.drawing.as_ref());
        self.export_text("csv", csv, cx);
    }

    pub(crate) fn export_netlist(&mut self, cx: &mut Context<Self>) {
        let netlist = Netlist::new(self.drawing.as_ref());
        let text = netlist.kicad_netlist(self.drawing.as_ref(), &self.display_name);
        self.export_text("net", text, cx);
    }

    pub(crate) fn export_svg(&mut self, cx: &mut Context<Self>) {
        let drawing = self.drawing.clone();
        let page_index = self.page_index;
        let Some(page) = drawing.pages.get(page_index) else {
            return;
        };
        let svg = ecad_core::Svg::page(
            drawing.sheet_size,
            page,
            drawing.title_block.as_ref(),
            &self.display_name,
            page_index,
            drawing.pages.len(),
        );
        self.export_text("svg", svg, cx);
    }

    pub(crate) fn export_manufacturing(&mut self, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let footprints: HashMap<String, Footprint> = self
            .footprint_cache
            .iter()
            .filter_map(|(name, found)| found.clone().map(|f| (name.clone(), f)))
            .collect();
        let Some(output) = ecad_core::gerber::manufacturing(
            self.drawing.as_ref(),
            &footprints,
            &self.display_name,
        ) else {
            return;
        };
        let options = PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose a folder for the manufacturing files".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |_this, _cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(dir) = paths.into_iter().next() else {
                return;
            };
            for (name, content) in &output.files {
                if let Err(error) = std::fs::write(dir.join(name), content.as_bytes()) {
                    eprintln!("could not write {name}: {error:#}");
                }
            }
            for note in &output.notes {
                eprintln!("{note}");
            }
        })
        .detach();
    }

    pub(crate) fn upgrade_library_files(&mut self, cx: &mut Context<Self>) {
        let mut parts = 0;
        let mut footprints = 0;
        let mut drawings = 0;
        let mut changed = 0;
        let mut failed = 0;
        if let Some(root) = default_library_root() {
            match ecad_core::document::upgrade_library(&root) {
                Ok(report) => {
                    parts = report.parts;
                    footprints = report.footprints;
                    drawings = report.drawings;
                    changed = report.changed;
                    failed = report.failed.len();
                    for (path, error) in &report.failed {
                        eprintln!("  {}: {error}", path.display());
                    }
                    self.library = None;
                    self.footprint_cache.clear();
                }
                Err(error) => eprintln!("could not re-save the library: {error:#}"),
            }
        } else {
            eprintln!("no library folder found");
        }

        // The drawing that is open, if its file isn't already current.
        if let Some(path) = self.path.clone() {
            let needs_upgrade = match std::fs::read(&path) {
                Ok(bytes) => match ecad_core::document::inspect(&bytes) {
                    Ok(info) => {
                        info.format.as_deref() != Some(ecad_core::document::FORMAT_DRAWING)
                            || info.version != ecad_core::document::DRAWING_VERSION
                    }
                    Err(_) => true,
                },
                Err(_) => false,
            };
            if needs_upgrade {
                self.write_to(&path);
                drawings += 1;
            }
        }

        eprintln!(
            "upgrade: {drawings} drawings, {footprints} footprints, {parts} parts re-saved; \
             {changed} bytes changed; {failed} failed"
        );
        cx.notify();
    }

    /// Prompt for a path and write `content` there (used by the exporters).
    fn export_text(&mut self, ext: &str, content: String, cx: &mut Context<Self>) {
        let directory = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("{}.{}", self.display_name, ext);
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else {
                return;
            };
            if let Err(error) = std::fs::write(&path, content.as_bytes()) {
                eprintln!("could not write {}: {error:#}", path.display());
            }
            cx.update(|app| {
                this.update(app, |_view, cx| cx.notify()).ok();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn open(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open an eCad drawing".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let loaded = ecad_core::document::load_drawing(&path);
            cx.update(|app| {
                this.update(app, |view, cx| {
                    match &loaded {
                        Ok(drawing) => {
                            view.drawing = Arc::new(drawing.clone());
                            view.path = Some(path.clone());
                            view.display_name = path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("Untitled")
                                .to_string();
                            view.selection.clear();
                            view.hover = None;
                            view.drag = Drag::Idle;
                            view.editing = None;
                            view.undo.clear();
                            view.redo.clear();
                            view.board_selection.clear();
                            view.board_hover = None;
                            view.board_drag = BoardDrag::Idle;
                            view.routing = false;
                            view.route_pending.clear();
                            view.route_cursor = None;
                            view.dirty = false;
                            view.autosave_scheduled = false;
                            view.fits = true;
                        }
                        Err(error) => eprintln!("could not open {}: {error:#}", path.display()),
                    }
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    // MARK: - Event handlers

    // MARK: - PCB

    fn board_ref(&self) -> Option<&ecad_core::Board> {
        self.drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.board.as_ref())
    }

    fn board_mut(&mut self) -> Option<&mut ecad_core::Board> {
        self.dirty = true;
        let index = self.page_index;
        Arc::make_mut(&mut self.drawing)
            .pages
            .get_mut(index)?
            .board
            .as_mut()
    }

    fn board_point(&self, sheet: Pt) -> Option<Pt> {
        let board = self.board_ref()?;
        Some(Pt::new(
            (sheet.x - board.origin.x) / board.scale,
            (sheet.y - board.origin.y) / board.scale,
        ))
    }

    fn board_contains(&self, sheet: Pt) -> bool {
        self.board_ref()
            .is_some_and(|board| rect_contains(board.frame(), sheet))
    }

    fn ensure_board_footprints(&mut self) {
        let names: Vec<String> = match self.board_ref() {
            Some(board) => board
                .placements
                .iter()
                .map(|placement| placement.footprint.clone())
                .collect(),
            None => return,
        };
        let root = default_library_root();
        for name in names {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                self.footprint_cache.entry(name.clone())
            {
                let found = root
                    .as_ref()
                    .and_then(|root| ecad_core::footprints::find(root, &name));
                entry.insert(found);
            }
        }
    }

    fn board_placement_at(&self, bp: Pt) -> Option<Uuid> {
        let board = self.board_ref()?;
        for placement in board.placements.iter().rev() {
            if let Some(Some(footprint)) = self.footprint_cache.get(&placement.footprint) {
                if rect_contains(footprint.placed_bounds(placement).inset(0.5), bp) {
                    return Some(placement.id);
                }
            }
        }
        None
    }

    fn board_corner_at(&self, bp: Pt) -> Option<usize> {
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

    fn rotate_board_selection(&mut self, cx: &mut Context<Self>) {
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            for placement in &mut board.placements {
                if ids.contains(&placement.id) {
                    placement.rotation = (placement.rotation + std::f64::consts::FRAC_PI_2)
                        .rem_euclid(std::f64::consts::TAU);
                }
            }
        }
        cx.notify();
    }

    fn nudge_board_selection(&mut self, d: Pt, cx: &mut Context<Self>) {
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            for placement in &mut board.placements {
                if ids.contains(&placement.id) {
                    placement.offset += d;
                }
            }
        }
        cx.notify();
    }

    fn flip_board_selection(&mut self, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    /// The track or via under `bp`, top copper first.
    fn board_copper_at(&self, bp: Pt) -> Option<Uuid> {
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

    fn delete_board_selection(&mut self, cx: &mut Context<Self>) {
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        let mut removed = false;
        if let Some(board) = self.board_mut() {
            let before = board.tracks.len() + board.vias.len();
            board.tracks.retain(|t| !ids.contains(&t.id));
            board.vias.retain(|v| !ids.contains(&v.id));
            removed = board.tracks.len() + board.vias.len() != before;
        }
        if removed {
            self.board_selection.clear();
        } else {
            self.undo.pop();
        }
        cx.notify();
    }

    fn board_mouse_down(&mut self, sheet: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let Some(bp) = self.board_point(sheet) else {
            return;
        };
        let toggling = ev.modifiers.shift || ev.modifiers.platform;
        let pitch = if ev.modifiers.alt { 0.1 } else { 0.5 };
        self.selection.clear();
        self.hover = None;
        self.drag = Drag::Idle;

        if let Some(index) = self.board_corner_at(bp) {
            self.board_selection.clear();
            self.board_drag = BoardDrag::Corner {
                index,
                recorded: false,
                pitch,
            };
            cx.notify();
            return;
        }
        if let Some(id) = self.board_placement_at(bp) {
            if toggling {
                if !self.board_selection.remove(&id) {
                    self.board_selection.insert(id);
                }
            } else if !self.board_selection.contains(&id) {
                self.board_selection.clear();
                self.board_selection.insert(id);
            }
            let reference = self
                .board_ref()
                .and_then(|board| {
                    board
                        .placements
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.offset)
                })
                .unwrap_or(Pt::ORIGIN);
            self.board_drag = BoardDrag::Move {
                start: bp,
                reference,
                applied: Pt::ORIGIN,
                recorded: false,
                pitch,
            };
            cx.notify();
            return;
        }
        if let Some(id) = self.board_copper_at(bp) {
            if toggling {
                if !self.board_selection.remove(&id) {
                    self.board_selection.insert(id);
                }
            } else {
                self.board_selection.clear();
                self.board_selection.insert(id);
            }
            self.board_drag = BoardDrag::Idle;
            cx.notify();
            return;
        }
        let inside = self
            .board_ref()
            .is_some_and(|board| point_in_polygon(bp, &board.outline));
        if inside {
            if !toggling {
                self.board_selection.clear();
            }
            self.board_drag = BoardDrag::Band {
                origin: bp,
                current: bp,
            };
            cx.notify();
            return;
        }
        if let Some(origin) = self.board_ref().map(|board| board.origin) {
            self.board_drag = BoardDrag::AreaMove {
                start: sheet,
                origin,
                recorded: false,
            };
        }
        cx.notify();
    }

    fn board_mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let sheet = self.model_at(ev.position);
        let Some(bp) = self.board_point(sheet) else {
            return;
        };
        let pitch = if ev.modifiers.alt { 0.1 } else { 0.5 };
        match self.board_drag {
            BoardDrag::Idle => {
                let hot = self.board_placement_at(bp);
                if self.board_hover != hot {
                    self.board_hover = hot;
                    cx.notify();
                }
            }
            BoardDrag::Move {
                start,
                reference,
                applied,
                recorded,
                ..
            } => {
                let target = (reference + (bp - start)).snapped(pitch);
                let delta = target - (reference + applied);
                if delta.x.abs() > 1e-9 || delta.y.abs() > 1e-9 {
                    if !recorded {
                        self.push_undo();
                    }
                    let ids = self.board_selection.clone();
                    if let Some(board) = self.board_mut() {
                        for placement in &mut board.placements {
                            if ids.contains(&placement.id) {
                                placement.offset += delta;
                            }
                        }
                    }
                    self.board_drag = BoardDrag::Move {
                        start,
                        reference,
                        applied: applied + delta,
                        recorded: true,
                        pitch,
                    };
                    cx.notify();
                }
            }
            BoardDrag::Corner {
                index,
                recorded,
                pitch: drag_pitch,
            } => {
                let q = bp.snapped(drag_pitch);
                if !recorded {
                    self.push_undo();
                }
                if let Some(board) = self.board_mut() {
                    if index < board.outline.len() {
                        board.outline[index] = q;
                    }
                }
                self.board_drag = BoardDrag::Corner {
                    index,
                    recorded: true,
                    pitch: drag_pitch,
                };
                cx.notify();
            }
            BoardDrag::Band { origin, .. } => {
                let band = Rect::from_corners(origin, bp);
                let mut ids: HashSet<Uuid> = HashSet::new();
                if let Some(board) = self.board_ref() {
                    for placement in &board.placements {
                        if let Some(Some(footprint)) =
                            self.footprint_cache.get(&placement.footprint)
                        {
                            let b = footprint.placed_bounds(placement);
                            if rect_contains(band, Pt::new(b.x, b.y))
                                && rect_contains(band, Pt::new(b.max_x(), b.max_y()))
                            {
                                ids.insert(placement.id);
                            }
                        }
                    }
                }
                self.board_selection = ids;
                self.board_drag = BoardDrag::Band {
                    origin,
                    current: bp,
                };
                cx.notify();
            }
            BoardDrag::AreaMove {
                start,
                origin,
                recorded,
            } => {
                let d = Pt::new(sheet.x - start.x, sheet.y - start.y);
                let to = (origin + d).snapped(0.5);
                if !recorded {
                    self.push_undo();
                }
                if let Some(board) = self.board_mut() {
                    board.origin = to;
                }
                self.board_drag = BoardDrag::AreaMove {
                    start,
                    origin,
                    recorded: true,
                };
                cx.notify();
            }
        }
    }

    fn board_mouse_up(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.board_drag, BoardDrag::Idle) {
            self.board_drag = BoardDrag::Idle;
            cx.notify();
        }
    }

    pub(crate) fn toggle_routing(&mut self, cx: &mut Context<Self>) {
        self.routing = !self.routing;
        self.route_pending.clear();
        self.route_cursor = None;
        self.selection.clear();
        self.board_selection.clear();
        self.drag = Drag::Idle;
        self.board_drag = BoardDrag::Idle;
        self.wire_mode = false;
        if let Some(board) = self.board_ref() {
            if !board.layers().contains(&self.route_layer) {
                self.route_layer = CopperLayer::Top;
            }
        }
        cx.notify();
    }

    /// The nearest connectable point to a board point, on the route layer.
    fn route_snap(&self, bp: Pt, alt: bool) -> Pt {
        let Some(board) = self.board_ref() else {
            return bp.snapped(0.5);
        };
        if let Some(center) = self.pad_under(bp, self.route_layer) {
            return center;
        }
        let reach = 8.0 / (self.zoom.max(0.0001) as f64 * board.scale);
        let mut best: Option<Pt> = None;
        let mut best_distance = reach;
        for track in &board.tracks {
            if track.layer != self.route_layer {
                continue;
            }
            for q in &track.points {
                let d = q.distance(bp);
                if d < best_distance {
                    best_distance = d;
                    best = Some(*q);
                }
            }
        }
        for via in &board.vias {
            let d = via.at.distance(bp);
            if d < best_distance {
                best_distance = d;
                best = Some(via.at);
            }
        }
        best.unwrap_or_else(|| bp.snapped(if alt { 0.1 } else { 0.5 }))
    }

    /// A pad centre on `layer` whose copper contains `bp`, if any.
    fn pad_under(&self, bp: Pt, layer: CopperLayer) -> Option<Pt> {
        let board = self.board_ref()?;
        for placement in board.placements.iter().rev() {
            let Some(Some(footprint)) = self.footprint_cache.get(&placement.footprint) else {
                continue;
            };
            let pad_layer = if placement.is_bottom() {
                CopperLayer::Bottom
            } else {
                CopperLayer::Top
            };
            for pad in &footprint.pads {
                let matches = pad.drill.is_some() || pad_layer == layer;
                if !matches {
                    continue;
                }
                let center = placement.world(pad.center);
                let r = pad.size.0.max(pad.size.1) / 2.0;
                if center.distance(bp) <= r + 0.01 {
                    return Some(center);
                }
            }
        }
        None
    }

    fn route_click(&mut self, sheet: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let Some(bp) = self.board_point(sheet) else {
            return;
        };
        let q = self.route_snap(bp, ev.modifiers.alt);
        if self.route_pending.is_empty() {
            self.route_pending = vec![q];
            self.route_cursor = Some(q);
            cx.notify();
            return;
        }
        let last = *self.route_pending.last().unwrap();
        if last.distance(q) > 1e-6 {
            self.route_pending.extend(route45(last, q));
        }
        self.route_cursor = Some(q);
        let start = self.route_pending.first().copied().unwrap_or(q);
        let on_pad = self.pad_under(bp, self.route_layer).is_some() && q.distance(start) > 1e-6;
        if on_pad || ev.click_count >= 2 {
            self.finish_route(cx);
        } else {
            cx.notify();
        }
    }

    fn finish_route(&mut self, cx: &mut Context<Self>) {
        let points = std::mem::take(&mut self.route_pending);
        self.route_cursor = None;
        let mut clean: Vec<Pt> = Vec::new();
        for p in points {
            if clean.last().is_none_or(|l| l.distance(p) > 0.001) {
                clean.push(p);
            }
        }
        if clean.len() >= 2 {
            let width = self.board_ref().map(|b| b.track_width).unwrap_or(0.25);
            let layer = self.route_layer;
            self.push_undo();
            if let Some(board) = self.board_mut() {
                board
                    .tracks
                    .push(ecad_core::Track::new(layer, width, clean));
            }
        }
        cx.notify();
    }

    fn add_via(&mut self, cx: &mut Context<Self>) {
        let Some(last) = self.route_pending.last().copied() else {
            self.route_layer = self.route_layer.other();
            cx.notify();
            return;
        };
        self.finish_route(cx);
        self.push_undo();
        if let Some(board) = self.board_mut() {
            if !board.vias.iter().any(|v| v.at.distance(last) < 0.01) {
                board.vias.push(ecad_core::Via {
                    id: Uuid::new_v4(),
                    at: last,
                    diameter: 0.6,
                    drill: 0.3,
                });
            }
        }
        self.route_layer = self.route_layer.other();
        self.route_pending = vec![last];
        self.route_cursor = Some(last);
        cx.notify();
    }

    fn cycle_route_layer(&mut self, cx: &mut Context<Self>) {
        let layers = self
            .board_ref()
            .map(|b| b.layers())
            .unwrap_or_else(|| vec![CopperLayer::Top, CopperLayer::Bottom]);
        let i = layers
            .iter()
            .position(|l| *l == self.route_layer)
            .unwrap_or(0);
        self.route_layer = layers[(i + 1) % layers.len()];
        cx.notify();
    }

    /// True when `position` is over the toolbar, the page tabs, or an open
    /// panel, where the drawing must not react.
    fn in_chrome(&self, position: Point<Pixels>) -> bool {
        let x: f32 = position.x.into();
        let y: f32 = position.y.into();
        if y < TOP_CHROME || y > self.viewport_h - BOTTOM_CHROME {
            return true;
        }
        if self.show_library && x < LIBRARY_WIDTH {
            return true;
        }
        if self.show_right && x > self.viewport_w - INSPECTOR_WIDTH {
            return true;
        }
        false
    }

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_chrome(ev.position) {
            return;
        }
        window.focus(&self.focus);

        if self.editing.is_some() {
            self.commit_edit(cx);
        }

        let p = self.model_at(ev.position);

        if ev.button == MouseButton::Left && self.pan_mode {
            let sx: f32 = ev.position.x.into();
            let sy: f32 = ev.position.y.into();
            self.drag = Drag::Pan {
                start: (sx, sy),
                ox: self.ox,
                oy: self.oy,
            };
            cx.notify();
            return;
        }

        if ev.button == MouseButton::Left {
            if self.board_contains(p) {
                if self.routing {
                    self.route_click(p, ev, cx);
                } else {
                    self.board_mouse_down(p, ev, cx);
                }
                return;
            }
            if !self.board_selection.is_empty() || !matches!(self.board_drag, BoardDrag::Idle) {
                self.board_selection.clear();
                self.board_drag = BoardDrag::Idle;
            }
        }

        if ev.button == MouseButton::Left && self.wire_mode {
            self.wire_click(p, ev.click_count, cx);
            return;
        }

        let toggling = ev.modifiers.platform || ev.modifiers.shift;

        match ev.button {
            MouseButton::Left => {
                if !toggling && ev.click_count >= 2 {
                    if let Some((part, item)) = self.hit_editable(p) {
                        self.start_edit(part, item, cx);
                        return;
                    }
                }
                if !toggling {
                    if let Some((part, index)) = self.hit_control(p) {
                        self.drag = Drag::Control {
                            part,
                            index,
                            recorded: false,
                        };
                        cx.notify();
                        return;
                    }
                }
                if let Some(id) = self.hit_test(p) {
                    if toggling {
                        if !self.selection.remove(&id) {
                            self.selection.insert(id);
                        }
                        self.drag = Drag::Idle;
                    } else {
                        if !self.selection.contains(&id) {
                            self.selection.clear();
                            self.selection.insert(id);
                        }
                        let reference = self.selection_reference(&self.selection);
                        self.drag = Drag::Move {
                            start: p,
                            reference,
                            applied: Pt::ORIGIN,
                            recorded: false,
                        };
                    }
                } else if let Some(field) = self.title_block_hit(p) {
                    self.start_title_edit(field, cx);
                    return;
                } else {
                    if !toggling {
                        self.selection.clear();
                    }
                    let base = self.selection.clone();
                    self.drag = Drag::Band {
                        origin: p,
                        current: p,
                        base,
                    };
                }
            }
            MouseButton::Middle => {
                let sx: f32 = ev.position.x.into();
                let sy: f32 = ev.position.y.into();
                self.drag = Drag::Pan {
                    start: (sx, sy),
                    ox: self.ox,
                    oy: self.oy,
                };
            }
            _ => {}
        }
        cx.notify();
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        if matches!(self.drag, Drag::Idle) && self.in_chrome(ev.position) {
            if self.hover.take().is_some() {
                cx.notify();
            }
            return;
        }
        {
            let sheet = self.model_at(ev.position);
            if self.routing {
                if let Some(bp) = self.board_point(sheet) {
                    self.route_cursor = Some(self.route_snap(bp, ev.modifiers.alt));
                    cx.notify();
                }
                return;
            }
            if !matches!(self.board_drag, BoardDrag::Idle) || self.board_contains(sheet) {
                self.board_mouse_move(ev, cx);
                return;
            }
            if self.board_hover.take().is_some() {
                cx.notify();
            }
        }
        if self.wire_mode && matches!(self.drag, Drag::Idle) {
            self.wire_cursor = Some(self.model_at(ev.position).snapped(GRID_PITCH));
            cx.notify();
            return;
        }

        match std::mem::replace(&mut self.drag, Drag::Idle) {
            Drag::Move {
                start,
                reference,
                applied,
                recorded,
            } => {
                let p = self.model_at(ev.position);
                let step = if ev.modifiers.alt { 1.0 } else { GRID_PITCH };
                let intended = (reference + (p - start)).snapped(step) - reference;
                let delta = intended - applied;
                let mut recorded = recorded;
                if delta.x.abs() > 1e-9 || delta.y.abs() > 1e-9 {
                    if !recorded {
                        self.push_undo();
                        recorded = true;
                    }
                    self.move_selection(delta);
                }
                self.drag = Drag::Move {
                    start,
                    reference,
                    applied: intended,
                    recorded,
                };
                cx.notify();
            }
            Drag::Control {
                part,
                index,
                recorded,
            } => {
                let p = self.model_at(ev.position);
                let step = if ev.modifiers.alt { 1.0 } else { GRID_PITCH };
                if !recorded {
                    self.push_undo();
                }
                if let Some(page) = self.page_mut() {
                    if let Some(found) = page.parts.iter_mut().find(|x| x.id == part) {
                        if let Some(item) = found.items.first_mut() {
                            let target = if item.snaps_control_point(index) {
                                p.snapped(step)
                            } else {
                                p
                            };
                            item.move_control_point(index, target);
                        }
                    }
                }
                self.drag = Drag::Control {
                    part,
                    index,
                    recorded: true,
                };
                cx.notify();
            }
            Drag::Band { origin, base, .. } => {
                let p = self.model_at(ev.position);
                let rect = Rect::from_corners(origin, p);
                let mut selection = base.clone();
                if let Some(page) = self.drawing.pages.get(self.page_index) {
                    for part in &page.parts {
                        if rect_intersects(rect, part.bounds()) {
                            selection.insert(part.id);
                        }
                    }
                }
                self.selection = selection;
                self.drag = Drag::Band {
                    origin,
                    current: p,
                    base,
                };
                cx.notify();
            }
            Drag::Pan { start, ox, oy } => {
                let sx: f32 = ev.position.x.into();
                let sy: f32 = ev.position.y.into();
                self.ox = ox + (sx - start.0);
                self.oy = oy + (sy - start.1);
                self.fits = false;
                self.drag = Drag::Pan { start, ox, oy };
                cx.notify();
            }
            Drag::Idle => {
                let p = self.model_at(ev.position);
                let hover = self.hit_test(p);
                if hover != self.hover {
                    self.hover = hover;
                    cx.notify();
                }
            }
        }
    }

    fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.board_mouse_up(cx);
        self.drag = Drag::Idle;
        cx.notify();
    }

    fn on_scroll(&mut self, ev: &ScrollWheelEvent, cx: &mut Context<Self>) {
        if self.in_chrome(ev.position) {
            return;
        }
        let (dx, dy) = match ev.delta {
            ScrollDelta::Lines(p) => (p.x * 20.0, p.y * 20.0),
            ScrollDelta::Pixels(p) => {
                let x: f32 = p.x.into();
                let y: f32 = p.y.into();
                (x, y)
            }
        };
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        if ev.modifiers.platform {
            let factor = 1.1f32.powf(dy / 30.0).clamp(0.5, 2.0);
            self.zoom_around(ev.position, factor);
        } else {
            self.ox += dx;
            self.oy += dy;
            self.fits = false;
        }
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.to_lowercase();
        let modifiers = &ev.keystroke.modifiers;
        let command = modifiers.platform;

        // While the New IC dialog is open, keys go to it.
        if self.dialog.is_some() {
            self.pin_dialog_key(ev, cx);
            return;
        }

        // While editing a label, keys type into it.
        if self.editing.is_some() {
            match key.as_str() {
                "escape" => self.editing = None,
                "enter" | "return" => {
                    self.commit_edit(cx);
                    return;
                }
                "backspace" | "delete" => {
                    if let Some(edit) = self.editing.as_mut() {
                        edit.buffer.pop();
                    }
                }
                _ => {
                    if !command {
                        let typed = ev
                            .keystroke
                            .key_char
                            .clone()
                            .or_else(|| (key == "space").then(|| " ".to_string()));
                        if let Some(typed) = typed {
                            if !typed.is_empty() && typed.chars().all(|c| !c.is_control()) {
                                if let Some(edit) = self.editing.as_mut() {
                                    edit.buffer.push_str(&typed);
                                }
                            }
                        }
                    }
                }
            }
            cx.notify();
            return;
        }

        if self.routing {
            match key.as_str() {
                "escape" => {
                    if !self.route_pending.is_empty() {
                        self.route_pending.clear();
                        self.route_cursor = None;
                    } else {
                        self.routing = false;
                    }
                    cx.notify();
                    return;
                }
                "enter" | "return" => {
                    self.finish_route(cx);
                    return;
                }
                "l" if !command => {
                    self.cycle_route_layer(cx);
                    return;
                }
                "v" if !command => {
                    self.add_via(cx);
                    return;
                }
                "w" if !command => {
                    self.routing = false;
                    self.route_pending.clear();
                    self.route_cursor = None;
                    cx.notify();
                    return;
                }
                "backspace" | "delete" => {
                    self.route_pending.pop();
                    if self.route_pending.is_empty() {
                        self.route_cursor = None;
                    }
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        if !self.board_selection.is_empty() {
            let step = if modifiers.alt { 0.1 } else { 0.5 };
            match key.as_str() {
                "escape" => {
                    self.board_selection.clear();
                    self.board_drag = BoardDrag::Idle;
                    cx.notify();
                    return;
                }
                "r" if !command => {
                    self.rotate_board_selection(cx);
                    return;
                }
                "left" | "right" | "up" | "down" if !command => {
                    let d = match key.as_str() {
                        "left" => Pt::new(-step, 0.0),
                        "right" => Pt::new(step, 0.0),
                        "up" => Pt::new(0.0, step),
                        _ => Pt::new(0.0, -step),
                    };
                    self.nudge_board_selection(d, cx);
                    return;
                }
                "f" if !command => {
                    self.flip_board_selection(cx);
                    return;
                }
                "delete" | "backspace" => {
                    self.delete_board_selection(cx);
                    return;
                }
                _ => {}
            }
        }
        match key.as_str() {
            "a" if command => {
                if let Some(page) = self.drawing.pages.get(self.page_index) {
                    self.selection = page.parts.iter().map(|p| p.id).collect();
                }
            }
            "c" if command => self.copy(cx),
            "x" if command => {
                self.copy(cx);
                self.delete_selection();
            }
            "v" if command => self.paste(cx),
            "escape" => {
                if self.wire_mode {
                    if !self.pending.is_empty() {
                        self.pending.clear();
                        self.wire_cursor = None;
                    } else {
                        self.wire_mode = false;
                    }
                } else {
                    self.selection.clear();
                    self.drag = Drag::Idle;
                    self.fits = true;
                }
            }
            "w" if !command => {
                self.wire_mode = !self.wire_mode;
                self.pending.clear();
                self.wire_cursor = None;
            }
            "return" | "enter" if !command => {
                if self.wire_mode {
                    self.finish_wire(cx);
                } else {
                    return;
                }
            }
            "delete" | "backspace" => {
                if self.wire_mode {
                    self.pending.pop();
                    self.wire_cursor = None;
                } else {
                    self.delete_selection();
                }
            }
            "0" if !command => self.fits = true,
            "r" if !command => self.rotate_selection(std::f64::consts::FRAC_PI_2),
            "f" if !command => self.flip_selection(),
            "l" if !command => self.toggle_fill(),
            "left" | "right" | "up" | "down" if !command => {
                if self.selection.is_empty() {
                    return;
                }
                let step = if modifiers.alt { 1.0 } else { GRID_PITCH };
                let d = match key.as_str() {
                    "left" => Pt::new(-step, 0.0),
                    "right" => Pt::new(step, 0.0),
                    "up" => Pt::new(0.0, step),
                    _ => Pt::new(0.0, -step),
                };
                self.push_undo();
                self.move_selection(d);
            }
            "=" if !command => self.zoom_by(1.2),
            "-" if !command => self.zoom_by(1.0 / 1.2),
            _ => return,
        }
        cx.notify();
    }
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

fn default_library_root() -> Option<PathBuf> {
    if let Some(repo) = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
    {
        let library = repo.join("Library");
        if library.is_dir() {
            return Some(library);
        }
    }
    let home = std::env::var_os("HOME")?;
    let support = PathBuf::from(home).join("Library/Application Support/eCad/Library");
    support.is_dir().then_some(support)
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

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.maybe_schedule_autosave(cx);
        self.save_window_state(window);
        let vp = window.viewport_size();
        let vw: f32 = vp.width.into();
        let vh: f32 = vp.height.into();
        self.viewport_w = vw;
        self.viewport_h = vh;

        let sheet = self.drawing.sheet_size;
        self.sheet_h = sheet.1 as f32;
        if self.fits || self.zoom <= 0.0 {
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
            let top = 92.0;
            let bottom = 44.0;
            let sw = (sheet.0 as f32).max(1.0);
            let sh = (sheet.1 as f32).max(1.0);
            let avail_w = (vw - left - right).max(1.0);
            let avail_h = (vh - top - bottom).max(1.0);
            let zoom = (avail_w / sw).min(avail_h / sh).clamp(MIN_ZOOM, MAX_ZOOM);
            self.zoom = zoom;
            self.ox = left + (avail_w - sw * zoom) / 2.0;
            self.oy = top + (avail_h - sh * zoom) / 2.0;
        }
        let view = View {
            zoom: self.zoom,
            ox: self.ox,
            oy: self.oy,
            sheet_h: self.sheet_h,
        };

        // Control points of selected single-primitive parts.
        let mut handles = Vec::new();
        if !self.wire_mode && self.editing.is_none() {
            if let Some(page) = self.drawing.pages.get(self.page_index) {
                for part in &page.parts {
                    if self.selection.contains(&part.id) && part.items.len() == 1 {
                        handles.extend(part.items[0].control_points());
                    }
                }
            }
        }

        // The wire being drawn.
        let (wire, wire_cursor) = if self.wire_mode {
            let cursor = self.wire_cursor;
            let mut points = self.pending.clone();
            if let Some(c) = cursor {
                match points.last().copied() {
                    Some(last) if last.distance(c) > 1e-6 => append_route(&mut points, last, c),
                    None => points.push(c),
                    _ => {}
                }
            }
            let wire = if points.is_empty() {
                None
            } else {
                Some(points)
            };
            (wire, cursor)
        } else {
            (None, None)
        };

        // The in-place text editor box (an on-sheet label, or the find box).
        let edit = self.editing.as_ref().and_then(|state| match &state.target {
            EditTarget::Item { part, item } => {
                let page = self.drawing.pages.get(self.page_index)?;
                let part = page.parts.iter().find(|p| p.id == *part)?;
                let item = part.items.get(*item)?;
                let b = item.bounds();
                let top_left = view.sp(Pt::new(b.x, b.max_y()));
                let x: f32 = top_left.x.into();
                let y: f32 = top_left.y.into();
                let w = view.len(b.w).max(60.0) + 10.0;
                let h = view.len(b.h).max(16.0) + 6.0;
                Some(EditOverlay {
                    x,
                    y,
                    w,
                    h,
                    text: state.buffer.clone(),
                    size_px: (5.0 * view.zoom).max(10.0),
                })
            }
            EditTarget::Field { .. } => None,
            EditTarget::BoardField(_) | EditTarget::PlacementField { .. } => None,
            EditTarget::TitleField(field) => {
                let r = title_cell(sheet, (*field).cell());
                let top_left = view.sp(Pt::new(r.x, r.max_y()));
                let x: f32 = top_left.x.into();
                let y: f32 = top_left.y.into();
                let w = view.len(r.w).max(60.0);
                let h = view.len(r.h).max(16.0);
                Some(EditOverlay {
                    x,
                    y,
                    w,
                    h,
                    text: state.buffer.clone(),
                    size_px: (6.0 * view.zoom).max(11.0),
                })
            }
            EditTarget::Find => {
                let w = 320.0f32;
                Some(EditOverlay {
                    x: (self.viewport_w - w) / 2.0,
                    y: 96.0,
                    w,
                    h: 26.0,
                    text: state.buffer.clone(),
                    size_px: 14.0,
                })
            }
        });

        let drawing = self.drawing.clone();
        let page_index = self.page_index;

        // Resolve the board's footprints once (cached), for painting.
        let mut board_footprints: HashMap<String, Footprint> = HashMap::new();
        let mut board_refs: HashMap<Uuid, String> = HashMap::new();
        if let Some(board) = drawing
            .pages
            .get(page_index)
            .and_then(|page| page.board.as_ref())
        {
            let root = default_library_root();
            for placement in &board.placements {
                if let std::collections::hash_map::Entry::Vacant(entry) =
                    self.footprint_cache.entry(placement.footprint.clone())
                {
                    let found = root
                        .as_ref()
                        .and_then(|root| ecad_core::footprints::find(root, &placement.footprint));
                    entry.insert(found);
                }
                if let Some(Some(footprint)) = self.footprint_cache.get(&placement.footprint) {
                    board_footprints.insert(placement.footprint.clone(), footprint.clone());
                }
            }
        }
        for part in drawing.board_parts() {
            if let Some(info) = part.info.as_ref() {
                board_refs.insert(part.id, info.reference());
            }
        }
        let board_selection: HashSet<Uuid> = self.board_selection.clone();
        let board_hover: Option<Uuid> = self.board_hover;
        let route_layer = self.route_layer;
        let route_cursor = if self.routing {
            self.route_cursor
        } else {
            None
        };
        let route_points: Option<Vec<Pt>> = if self.routing {
            let mut pts = self.route_pending.clone();
            if let Some(cursor) = self.route_cursor {
                match pts.last().copied() {
                    Some(last) if last.distance(cursor) > 1e-6 => {
                        pts.extend(route45(last, cursor));
                    }
                    None => pts.push(cursor),
                    _ => {}
                }
            }
            Some(pts)
        } else {
            None
        };
        let mut check_issues: Vec<DesignIssue> =
            if self.show_right && self.right_tab == RightTab::Check {
                DesignCheck::run(self.drawing.as_ref())
            } else {
                Vec::new()
            };
        if self.show_right && self.right_tab == RightTab::Check {
            if let Some(board) = drawing.pages.get(page_index).and_then(|p| p.board.as_ref()) {
                let copper = ecad_core::BoardCopper::new(drawing.as_ref(), &board_footprints);
                let netlist = Netlist::new(drawing.as_ref());
                let problems = copper.problems(board, |n| {
                    netlist
                        .nets
                        .get(n)
                        .map(|net| net.name.clone())
                        .unwrap_or_default()
                });
                for problem in problems {
                    let point = Pt::new(
                        board.origin.x + problem.at.x * board.scale,
                        board.origin.y + problem.at.y * board.scale,
                    );
                    check_issues.push(DesignIssue {
                        severity: if problem.error {
                            Severity::Error
                        } else {
                            Severity::Warning
                        },
                        message: problem.message,
                        page: page_index,
                        point,
                        part: None,
                    });
                }
            }
        }
        let issue_marks: Vec<(Pt, bool)> = check_issues
            .iter()
            .filter(|issue| issue.page == page_index)
            .map(|issue| (issue.point, issue.severity == Severity::Error))
            .collect();
        let display_name = self.display_name.clone();
        let title = drawing.title_block.clone();
        let page_count = drawing.pages.len();
        let junctions = Netlist::new(drawing.as_ref())
            .junctions
            .get(&page_index)
            .cloned()
            .unwrap_or_default();
        let band = match &self.drag {
            Drag::Band {
                origin, current, ..
            } => Some((*origin, *current)),
            _ => None,
        };
        let overlay = Overlay {
            selection: self.selection.clone(),
            hover: self.hover,
            band,
            handles,
            wire,
            wire_cursor,
            edit,
            issues: issue_marks,
        };

        let idle_bg = rgb(0xffffff);
        let active_bg = rgb(0xd6e4ff);
        let button_border = rgb(0x9a9a9a);

        let toolbar = div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w_full()
            .h(px(44.0))
            .bg(rgb(0xf2f2f2))
            .border_1()
            .border_color(rgb(0xcccccc))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(icon_button(
                cx,
                Icon::Select,
                !self.wire_mode && !self.pan_mode,
                |this, cx| {
                    this.pan_mode = false;
                    this.set_wire_mode(false, cx)
                },
            ))
            .child(icon_button(cx, Icon::Wire, self.wire_mode, |this, cx| {
                this.pan_mode = false;
                this.set_wire_mode(true, cx)
            }))
            .child(icon_button(cx, Icon::Pan, self.pan_mode, |this, cx| {
                this.pan_mode = true;
                this.set_wire_mode(false, cx)
            }))
            .child(div().w(px(1.0)).h(px(22.0)).bg(rgb(0xcccccc)))
            .child(icon_button(cx, Icon::ZoomOut, false, |this, cx| {
                this.zoom_by(1.0 / 1.2);
                cx.notify();
            }))
            .child(icon_button(cx, Icon::ZoomIn, false, |this, cx| {
                this.zoom_by(1.2);
                cx.notify();
            }))
            .child(icon_button(cx, Icon::Fit, false, |this, cx| {
                this.fits = true;
                cx.notify();
            }));

        let mut style_bar_children = div().flex().items_center().gap(px(6.0));

        // Place tools.
        for kind in PrimitiveKind::ALL {
            if kind == PrimitiveKind::Wire {
                continue;
            }
            let k = kind;
            style_bar_children = style_bar_children.child(icon_button(
                cx,
                Icon::for_kind(kind),
                false,
                move |this, cx| this.place(k, cx),
            ));
        }
        style_bar_children =
            style_bar_children.child(div().w(px(1.0)).h(px(22.0)).bg(rgb(0xcccccc)));

        // Line widths.
        for width in [0.25f64, 0.5, 1.0, 2.0] {
            let active = (self.ink_width - width).abs() < 1e-9;
            let label = if (width - 1.0).abs() < 1e-9 {
                "1".to_string()
            } else {
                format!("{width}")
            };
            style_bar_children =
                style_bar_children.child(tool_button(cx, &label, active, move |this, cx| {
                    this.set_ink_width(width, cx)
                }));
        }
        style_bar_children =
            style_bar_children.child(div().w(px(1.0)).h(px(22.0)).bg(rgb(0xcccccc)));

        // Colours.
        let palette = [
            RGBA::INK,
            RGBA::new(0.85, 0.20, 0.20, 1.0),
            RGBA::new(0.20, 0.60, 0.30, 1.0),
            RGBA::new(0.20, 0.40, 0.85, 1.0),
            RGBA::new(0.95, 0.55, 0.10, 1.0),
            RGBA::new(0.65, 0.35, 0.75, 1.0),
        ];
        for color in palette {
            let active = self.ink_color == color;
            style_bar_children =
                style_bar_children.child(swatch_button(cx, color, active, move |this, cx| {
                    this.set_ink_color(color, cx)
                }));
        }

        style_bar_children =
            style_bar_children.child(div().w(px(1.0)).h(px(22.0)).bg(rgb(0xcccccc)));
        let library_active = self.show_library;
        style_bar_children = style_bar_children.child(icon_button(
            cx,
            Icon::Library,
            library_active,
            |this, cx| {
                this.show_library = !this.show_library;
                this.fits = true;
                cx.notify();
            },
        ));
        let details_active = self.show_right && self.right_tab == RightTab::Details;
        style_bar_children = style_bar_children.child(icon_button(
            cx,
            Icon::Details,
            details_active,
            |this, cx| {
                if this.show_right && this.right_tab == RightTab::Details {
                    this.show_right = false;
                } else {
                    this.show_right = true;
                    this.right_tab = RightTab::Details;
                }
                this.fits = true;
                cx.notify();
            },
        ));
        let check_active = self.show_right && self.right_tab == RightTab::Check;
        style_bar_children =
            style_bar_children.child(icon_button(cx, Icon::Check, check_active, |this, cx| {
                if this.show_right && this.right_tab == RightTab::Check {
                    this.show_right = false;
                } else {
                    this.show_right = true;
                    this.right_tab = RightTab::Check;
                }
                this.fits = true;
                cx.notify();
            }));
        let title_active = self.show_right && self.right_tab == RightTab::Title;
        style_bar_children =
            style_bar_children.child(icon_button(cx, Icon::Title, title_active, |this, cx| {
                if this.show_right && this.right_tab == RightTab::Title {
                    this.show_right = false;
                } else {
                    this.show_right = true;
                    this.right_tab = RightTab::Title;
                }
                this.fits = true;
                cx.notify();
            }));

        let board_active = self.show_right && self.right_tab == RightTab::Board;
        style_bar_children =
            style_bar_children.child(icon_button(cx, Icon::Board, board_active, |this, cx| {
                if this.show_right && this.right_tab == RightTab::Board {
                    this.show_right = false;
                } else {
                    this.show_right = true;
                    this.right_tab = RightTab::Board;
                }
                this.fits = true;
                cx.notify();
            }));

        let style_bar = div()
            .absolute()
            .top(px(44.0))
            .left(px(0.0))
            .w_full()
            .h(px(40.0))
            .bg(rgb(0xf7f7f7))
            .border_1()
            .border_color(rgb(0xcccccc))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(style_bar_children);

        let mut tabs: Vec<AnyElement> = Vec::new();
        for (i, page) in self.drawing.pages.iter().enumerate() {
            let active = i == self.page_index;
            let bg = if active { active_bg } else { idle_bg };
            let name = page.name.clone();
            let tab = div()
                .px(px(10.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(button_border)
                .bg(bg)
                .child(name)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.set_page(i, cx)
                    }),
                );
            tabs.push(tab.into_any_element());
        }
        let tab_bar = div()
            .absolute()
            .bottom(px(0.0))
            .left(px(0.0))
            .w_full()
            .h(px(34.0))
            .bg(rgb(0xf2f2f2))
            .border_1()
            .border_color(rgb(0xcccccc))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .children(tabs);

        let canvas_area = div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w_full()
            .h_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(ev, window, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(ev, window, cx)
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| this.on_mouse_up(cx)),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| this.on_mouse_up(cx)),
            )
            .on_mouse_move(
                cx.listener(|this, ev: &MouseMoveEvent, _window, cx| this.on_mouse_move(ev, cx)),
            )
            .on_scroll_wheel(
                cx.listener(|this, ev: &ScrollWheelEvent, _window, cx| this.on_scroll(ev, cx)),
            )
            .child(
                canvas(
                    move |_bounds, _window, _cx| (),
                    move |bounds, _state, window, cx| {
                        window.paint_quad(fill(bounds, rgb(0xffffff)));
                        if let Some(page) = drawing.pages.get(page_index) {
                            paint_page(
                                &view,
                                sheet,
                                page,
                                page_index,
                                page_count,
                                title.as_ref(),
                                &display_name,
                                &junctions,
                                &overlay,
                                window,
                                cx,
                            );
                            if let Some(board) = page.board.as_ref() {
                                let copper =
                                    ecad_core::BoardCopper::new(&drawing, &board_footprints);
                                let ratsnest = copper.unrouted();
                                let board_overlay = BoardOverlay {
                                    selection: &board_selection,
                                    hover: board_hover,
                                    route: route_points.as_deref(),
                                    route_layer,
                                    route_cursor,
                                    ratsnest: &ratsnest,
                                };
                                paint_board(
                                    &view,
                                    board,
                                    &board_footprints,
                                    &board_refs,
                                    &board_overlay,
                                    window,
                                    cx,
                                );
                            }
                        }
                    },
                )
                .size_full(),
            );

        let library_panel = self.library_panel(cx);
        let inspector_panel = self.inspector_panel(cx);
        let check_panel = self.check_panel(cx, &check_issues);
        let title_panel = self.title_panel(cx);
        let board_panel = self.board_panel(cx);
        let pin_dialog = self.pin_dialog(cx);

        div()
            .size_full()
            .relative()
            .bg(rgb(0xffffff))
            .id("ecad-sheet")
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, ev: &KeyDownEvent, window, cx| this.on_key(ev, window, cx)),
            )
            .child(canvas_area)
            .child(toolbar)
            .child(style_bar)
            .child(library_panel)
            .child(inspector_panel)
            .child(check_panel)
            .child(title_panel)
            .child(board_panel)
            .child(tab_bar)
            .child(pin_dialog)
    }
}

struct IconTooltip {
    text: &'static str,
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

fn icon_button<F>(cx: &Context<SheetView>, icon: Icon, active: bool, on: F) -> AnyElement
where
    F: Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
{
    let bg = if active { rgb(0xd6e4ff) } else { rgb(0xffffff) };
    let border = if active { rgb(0x0b74ff) } else { rgb(0x9a9a9a) };
    let color = if active {
        Rgba {
            r: 0.04,
            g: 0.45,
            b: 1.0,
            a: 1.0,
        }
    } else {
        Rgba {
            r: 0.10,
            g: 0.10,
            b: 0.10,
            a: 1.0,
        }
    };
    div()
        .id(icon.label())
        .w(px(28.0))
        .h(px(28.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(border)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| on(this, cx)),
        )
        .tooltip(move |_window, cx| cx.new(|_cx| IconTooltip { text: icon.label() }).into())
        .child(
            canvas(
                move |_bounds, _window, _cx| (),
                move |bounds, _state, window, cx| {
                    crate::render::paint_icon(icon, bounds, color, window, cx);
                },
            )
            .w(px(22.0))
            .h(px(22.0)),
        )
        .into_any_element()
}

fn tool_button<F>(cx: &Context<SheetView>, label: &str, active: bool, on: F) -> Div
where
    F: Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
{
    let bg = if active { rgb(0xd6e4ff) } else { rgb(0xffffff) };
    div()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(rgb(0x9a9a9a))
        .bg(bg)
        .child(label.to_string())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| on(this, cx)),
        )
}

fn swatch_button<F>(cx: &Context<SheetView>, color: RGBA, active: bool, on: F) -> Div
where
    F: Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
{
    let border = if active { rgb(0x0b74ff) } else { rgb(0x9a9a9a) };
    div()
        .w(px(18.0))
        .h(px(18.0))
        .rounded(px(3.0))
        .border_1()
        .border_color(border)
        .bg(Rgba {
            r: color.r as f32,
            g: color.g as f32,
            b: color.b as f32,
            a: color.a as f32,
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| on(this, cx)),
        )
}
