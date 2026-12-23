//! One page of a drawing on screen, with selection, moving, zoom, drawing wires,
//! control points, in-place text editing, clipboard, undo and saving.

mod activities;
mod activity_bar;
mod annotate_panel;
mod arrange_panel;
mod auto_place;
mod block_card;
mod board;
mod board_input;
mod board_layers;
mod board_multi;
mod board_route;
mod bus_view;
mod candidates_card;
mod cards;
mod caret;
mod check_panel;
mod command_palette;
mod commands;
mod compare_card;
mod connections_panel;
mod copper_panel;
mod cost_card;
mod derived;
mod draft;
mod draft_panel;
mod edit;
mod edit_overlay;
#[cfg(test)]
mod edit_tests;
mod edit_text;
mod engine_row;
mod file_watch;
mod files;
mod find;
mod follow;
mod footprint_picker;
mod geometry;
mod guide;
mod help;
mod history;
mod improve_card;
mod input;
mod interface_card;
mod job_notice;
mod keepout_tool;
mod knowledge_card;
mod layers_panel;
mod lengths_view;
mod library;
mod library_behind;
mod library_edit;
mod library_folder;
mod library_rows;
mod library_search;
mod live_check;
mod live_values;
mod mini_toolbar_view;
mod multi_details;
mod net_card;
mod net_class_menu;
mod net_edit;
mod net_rail;
mod no_connect;
mod nudge_card;
mod nudge_drag;
mod pad_notch;
mod pad_select;
mod palette_view;
mod panels;
mod part_details;
mod part_fields;
mod part_fields_edit;
mod part_save;
mod pin_net;
mod pin_table_panel;
mod pin_wire;
mod pins;
mod placing;
mod pour_stitch;
mod pour_tool;
mod pours;
mod pours_edit;
mod pours_panel;
mod reflow_live;
mod replace_panel;
mod route_lay;
mod route_plan;
mod routing_job;
mod tab_stops;
pub(crate) use job_notice::on_job_notice_clicked;
mod rules_classes;
mod rules_edit;
mod rules_panel;
mod segmented;
mod shape_panel;
mod sheet_panel;
mod sheet_tabs;
mod shove_route;
mod state;
mod suggesting;
mod swap_card;
mod tidy_panel;
mod timeline_card;
mod toolbar;
mod tooltips;
mod topo_preview;
mod track_drag;
mod track_routing;
mod trim_copper;
mod types;
mod variant_card;
mod via_tool;
mod view;

use self::caret::{clipboard_key, edit_text, key_mods, FieldSpot, FIELD_FONT, FIELD_RADIUS};
use self::geometry::{append_route, point_in_polygon, rect_contains, rect_intersects, route45};
pub(crate) use self::library::{LibraryDrag, LibraryEntry};
use self::library_rows::{LibraryTab, LibraryThumbs};
use self::library_search::LibrarySearch;
use self::toolbar::ToolbarPopup;
pub(crate) use self::tooltips::{IconTooltip, TextTooltip};
pub(crate) use self::types::{
    BoardDrag, BoardField, ClassField, Drag, EditState, EditTarget, FabField, InspectorField,
    NetField, PaletteDrag, PlacementField, PourField, ReplaceText, TitleField, TrackPiece,
};
use crate::activity::Activity;
use crate::settings::{palette, ui};
use crate::text_edit::TextEdit;
use ecad_core::shape_edit::ShapeField;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ecad_core::{
    number_parts, CopperLayer, Drawing, Extent, Footprint, Geometry, ItemRef, LabelField,
    LibraryLink, LineStyle, NetStyle, Netlist, Page, PageView, Part, PartInfo, Primitive,
    PrimitiveKind, Pt, Rect, TitleBlock, Transform, Unit, ViewState, GRID_PITCH, RGBA,
};
use gpui::prelude::*;
use gpui::*;
use uuid::Uuid;

use crate::render::{
    paint_board, paint_page, title_cell, title_cell_at, BoardOverlay, EditOverlay, Icon, Overlay,
    PageContext, TitleCell, View,
};

use ui::{
    ACTIVITY_BAR_WIDTH, BOTTOM_CHROME, INSPECTOR_TOP, INSPECTOR_WIDTH, LEFT_PANEL_WIDTH, MAX_ZOOM,
    MIN_ZOOM, PICK_PIXELS, TOOLBAR_HEIGHT, TOP_CHROME,
};

pub struct SheetView {
    drawing: Arc<Drawing>,
    page_index: usize,
    display_name: String,
    path: Option<PathBuf>,
    /// Changes not yet saved to disk (drives autosave).
    dirty: bool,
    /// Whether the drawing is saved in the text form (for version
    /// control) rather than compressed.
    save_text: bool,
    autosave_scheduled: bool,
    /// The file as this window last read or wrote it, and whether something
    /// else has changed it since (`file_watch.rs`).
    file_mark: Option<ecad_core::file_mark::FileMark>,
    file_changed: bool,
    focus: FocusHandle,

    selection: HashSet<Uuid>,
    hover: Option<Uuid>,
    /// A swappable pin under the pointer and its twin's pin under it, lit
    /// on the sheet: each placed unit and pin number.
    pin_lit: Vec<(Uuid, i32)>,
    drag: Drag,
    history: ecad_core::history::History,
    clipboard: Vec<Part>,
    editing: Option<EditState>,
    /// The cards' fields drawn last time, for Tab (`tab_stops.rs`).
    tab_stops: tab_stops::TabStops,
    ink_color: RGBA,
    ink_width: f64,
    ink_style: LineStyle,
    /// Whether the left panel (the chosen activity) is shown.
    show_left: bool,
    show_right: bool,
    /// The activity the left panel shows (when it's docked).
    activity: Activity,
    /// Where each activity is: docked, or floating over the canvas.
    palettes: crate::palettes::Palettes,
    /// The focus the palettes' layout was last worked out for (none before
    /// the first render), and the layout as last kept in the state folder.
    workspace_focus: Option<crate::focus::Focus>,
    workspace_kept: crate::palettes::Palettes,
    /// A palette being moved, resized or torn off the left panel.
    palette_drag: Option<PaletteDrag>,
    library: Option<Vec<LibraryEntry>>,
    /// The names of the library's footprints, read with `library`.
    library_footprints: Vec<String>,
    /// Footprints whose library file differs from the drawing's copy that
    /// Keep has left as they are, until the library is read again.
    footprints_kept: HashSet<String>,
    /// Which list the library sidebar shows.
    library_tab: LibraryTab,
    /// The library sidebar's search box, while it's open.
    library_search: Option<LibrarySearch>,
    /// The command palette (Cmd-K), while it's open.
    command_palette: Option<command_palette::CommandPalette>,
    /// The ids of the commands run last, latest first.
    recent_commands: Vec<String>,
    /// The drawings behind the library rows' thumbnails.
    library_thumbs: LibraryThumbs,
    /// Library folders the user has collapsed, by relative path.
    library_collapsed: HashSet<String>,
    /// Footprint definitions by the name a placement uses, cached after lookup.
    footprint_cache: ecad_core::footprints::Cache,
    /// The drawing as the board was last brought in step with it.
    board_synced: std::sync::Weak<Drawing>,
    /// Board items (placements) selected by clicking in the PCB.
    board_selection: HashSet<Uuid>,
    /// The piece of the selected track picked, if one is.
    track_piece: Option<TrackPiece>,
    /// A track's corners as they were when dragging part of it began.
    track_drag_from: Vec<Pt>,
    /// The track ends (track, corner) on the via being dragged.
    via_drag_ends: Vec<(Uuid, usize)>,
    /// The via in a pad of the footprint pressed, already selected alone:
    /// letting go without a drag picks it.
    via_in_pad: Option<Uuid>,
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
    /// Whether a net card lists the net's pins (folded away at first).
    net_pins_open: bool,
    /// Whether the net card's Class drop-down is open.
    net_class_open: bool,
    /// Whether a power net's card shows its rail open.
    net_rail_open: bool,
    /// Whether the board's details show the Rules card open.
    rules_open: bool,
    /// Whether the Rules card lists every named net, not just those with
    /// rules of their own.
    rules_all_nets: bool,
    /// The netlist, copper and connections, worked out once per change.
    derived_cache: derived::DerivedCache,
    /// Design Check's last report, and the drawing it was made from.
    checked: Option<live_check::Checked>,
    /// The problem whose waiver reason is being typed, by key.
    waiving: Option<String>,
    /// Whether the Check tab shows the waived problems.
    check_waived_open: bool,
    /// The pours' fills, refilled in the background as the drawing changes.
    pours: pours::PourState,
    /// Whether the board's details show the Pours card open.
    pours_open: bool,
    /// How strongly pours are filled on screen.
    pour_shade: pours::PourShade,
    /// The Pour tool's corners so far, while it's on.
    pour_drawing: Option<Vec<Pt>>,
    /// Where the Pour tool's next corner would go.
    pour_cursor: Option<Pt>,
    /// Whether the Via tool is on: each click drops a via.
    placing_via: bool,
    /// What notching a footprint's pads clear of its holes did: the
    /// footprint, and what to say.
    notch_note: Option<(String, String)>,
    /// Where the Via tool's next via would go.
    via_cursor: Option<Pt>,
    /// The pour picked on the board, whose settings show.
    picked_pour: Option<Uuid>,
    /// Whether the outline being drawn (in `pour_drawing`) is a keep-out's.
    keepout_drawing: bool,
    /// The keep-out picked on the board, whose settings show.
    picked_keepout: Option<Uuid>,
    /// The spacing for stitching vias, millimetres.
    stitch_pitch: f64,
    /// Stitching vias suggested for a pour, not yet added.
    stitch_preview: Option<(Uuid, Vec<Pt>)>,
    /// Whether the board's details show the Connections card open.
    connections_open: bool,
    /// The placement whose suggested nudge shows as a ghost.
    nudge_shown: Option<Uuid>,
    /// Whether the Connections card lists every row, not just the first.
    connections_all: bool,
    /// The Connections card's bundles opened to list their connections, by
    /// their two footprints' placements.
    open_bundles: Vec<[Uuid; 2]>,
    /// Whether the ratsnest draws connections between two footprints as one
    /// line.
    bundle_ratsnest: bool,
    /// Whether the board shades where many connections pass.
    show_congestion: bool,
    /// Whether a route in progress shows the new router's ghost.
    show_topo: bool,
    /// How the Connections card's last Route went.
    lay_note: Option<String>,
    /// The new router's routes a footprint drag carries, as ghosts.
    reflow: reflow_live::ReflowState,
    /// Suggested routes, shown as ghosts until accepted or dismissed.
    suggesting: Option<suggesting::Suggesting>,
    /// Ways of routing to compare (P6 candidates), while shown.
    candidates: Option<candidates_card::Candidates>,
    /// The board being improved, or improved and not yet kept.
    improving: Option<improve_card::Improving>,
    /// Comparing with another version (S8 visual diff), while open.
    compare: Option<compare_card::Compare>,
    /// The History card (S8 timeline), while open.
    timeline: Option<timeline_card::Timeline>,
    /// Later steps left behind by editing from an earlier one.
    branches: timeline_card::Branches,
    /// The routing job running away from the screen, if any.
    routing_job: Option<routing_job::RoutingJob>,
    /// How many routing jobs have been started, to tell them apart.
    routing_jobs: u64,
    /// A stroke to route along, armed by Sketch or being drawn.
    sketch: Option<guide::Sketch>,
    /// The ghost of a laid route being dragged to pass somewhere new.
    nudge: nudge_drag::NudgeState,
    /// How routable the board was before the last move of a footprint, to
    /// show what the move changed; cleared by any other change.
    routability_before: Option<ecad_core::connections::Routability>,
    /// Whether part details show manufacturer, description and datasheet.
    details_open: bool,
    /// Whether part details show where the part is and which way it faces.
    placement_open: bool,
    /// Whether part details show the Interfaces card open.
    interfaces_open: bool,
    /// What connecting two interfaces last did.
    interface_note: Option<String>,
    /// A problem's fix shown on the sheet as a ghost (its key, and the
    /// fix), added with Return.
    offered_fix: Option<(String, ecad_core::checks::Fix)>,
    /// Whether a part's Datasheet card is open.
    knows_open: bool,
    /// What adding facts did, or why a line couldn't be read.
    knows_note: Option<String>,
    /// Tools ▸ Annotate Parts…: its preview, open in the Details panel.
    annotating: Option<ecad_core::annotate::AnnotateMode>,
    /// Tools ▸ Tidy Sheet…: which tidyings are on, while its card is open.
    tidying: Option<ecad_core::tidy_sheet::Which>,
    /// Edit ▸ Find and Replace…: what it's set to, while its card is open.
    replacing: Option<replace_panel::ReplaceSettings>,
    /// Tools ▸ New Part from Pin Table: the table read, while its card is
    /// open.
    pin_table: Option<ecad_core::pin_table::PinTable>,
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
    /// Whether the mini-toolbar shows over the selection.
    mini_toolbar_on: bool,
    /// Where the click that made the selection landed (sheet mm), and the
    /// selection it made; the mini-toolbar sits by it while that is still
    /// the selection. Selections made other ways have none.
    mini_click: Option<(Pt, Vec<Uuid>)>,
    /// Copper layers drawn opaque rather than see-through (kept in the
    /// state folder, see `layer_look`).
    pub(crate) opaque_layers: bool,
    /// The id of the routing engine chosen in the Connections card.
    route_engine: &'static str,
    /// Whether a blocked Route tool step pushes laid copper aside (kept in
    /// the state folder, see `push_aside`).
    pub(crate) push_aside: bool,
    /// The connections picked in the Connections card's list, which Route
    /// routes ahead of the board's selection; empty for none.
    picked_connections: Vec<connections_panel::Picked>,
    /// Whether the Connections card's Advanced fold (the Engine row) is open.
    routing_advanced_open: bool,
    route_pending: Vec<Pt>,
    /// The route going: what it started on and the copper then.
    route_session: Option<route_plan::RouteSession>,
    route_cursor: Option<Pt>,

    wire_mode: bool,
    /// What the wire tool lays: wires, or (the Bus tool) a bus.
    wire_kind: PrimitiveKind,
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
