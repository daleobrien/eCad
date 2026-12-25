//! One page of a drawing on screen, with selection, moving, zoom, drawing wires,
//! control points, in-place text editing, clipboard, undo and saving.

mod activities;
mod activity_bar;
mod annotate_panel;
mod arrange_panel;
mod auto_place;
mod block_card;
mod board;
mod board_card;
mod board_input;
mod board_layers;
mod board_multi;
mod board_route;
mod bus_view;
mod candidates_card;
mod canvas_scene;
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
mod details_card;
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
mod footprint_details;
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
mod leaving;
mod lengths_view;
mod library;
mod library_behind;
mod library_edit;
mod library_folder;
mod library_import;
mod library_rows;
mod library_search;
mod library_state;
mod live_check;
mod live_values;
mod menu_button;
mod messages;
mod mini_toolbar_view;
mod multi_details;
mod net_card;
mod net_class_menu;
mod net_edit;
mod net_rail;
mod no_connect;
mod note_fade;
mod nudge_card;
mod nudge_drag;
mod open_cards;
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
mod pour_card;
mod pour_stitch;
mod pour_tool;
mod pours;
mod pours_edit;
mod pours_panel;
mod reflow_live;
mod rematch_row;
mod replace_panel;
mod route_actions;
mod route_button;
mod route_lay;
mod route_plan;
mod routing_job;
mod run_progress;
mod scroll_box;
mod tab_stops;
#[cfg(any(target_family = "wasm", test))]
mod text_input;
pub(crate) use job_notice::on_job_notice_clicked;
pub(crate) use leaving::quit;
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
mod swap_trial;
mod theme_menu;
mod tidy_panel;
mod timeline_card;
mod tool;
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
mod view_card;
mod viewport;

use self::caret::{clipboard_key, edit_text, key_mods, FieldSpot, FIELD_FONT, FIELD_RADIUS};
use self::geometry::{append_route, rect_intersects, route45};
pub(crate) use self::library::{LibraryDrag, LibraryEntry};
use self::library_rows::{LibraryTab, LibraryThumbs};
use self::library_search::LibrarySearch;
use self::library_state::LibraryPanel;
use self::open_cards::OpenCards;
use self::tool::{Stroke, Tool};
use self::toolbar::ToolbarPopup;
pub(crate) use self::tooltips::{IconTooltip, TextTooltip};
pub(crate) use self::types::{
    BoardDrag, BoardField, ClassField, Drag, EditState, EditTarget, FabField, InspectorField,
    NetField, PaletteDrag, PlacementField, PourField, ReplaceText, TitleField, TrackPiece,
};
use self::viewport::Viewport;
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
    /// Moves on when the file is written or another drawing is shown, so an
    /// autosave got ready before then isn't written after it.
    save_turn: u64,
    /// Whether the user is being asked about changes not saved (`leaving.rs`).
    asked_to_leave: bool,
    /// What the bar along the bottom says, and whether its time has begun
    /// (`messages.rs`).
    message: Option<messages::Message>,
    message_timed: bool,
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
    /// The library sidebar.
    library: LibraryPanel,
    /// The menu button's menu, while it's down: which row is open in each
    /// of its columns.
    open_menu: Option<Vec<usize>>,
    /// Text a browser is still composing, in the box being typed into.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    composed: Option<std::ops::Range<usize>>,
    /// The command palette (Cmd-K), while it's open.
    command_palette: Option<command_palette::CommandPalette>,
    /// The ids of the commands run last, latest first.
    recent_commands: Vec<String>,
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
    /// A library part or footprint being edited in place of the drawing,
    /// which it holds meanwhile; and whether closing it asks to discard.
    library_edit: Option<Box<library_edit::LibraryEdit>>,
    edit_close_confirm: bool,
    /// What the footprint tools draw on and with.
    draft: draft::DraftSettings,
    /// The wire, net label or pin picked on the schematic, whose net is lit.
    net_pick: Option<ecad_core::ItemRef>,
    /// Which PCB layers show, the one worked on, and how the others look.
    layers: ecad_core::LayerView,
    /// The Layers card's groups folded away.
    layer_groups_folded: HashSet<ecad_core::LayerGroup>,
    /// The layer shown on its own (⌥-click), and the layers hidden before,
    /// put back with another ⌥-click.
    layer_solo: Option<(ecad_core::BoardLayer, HashSet<ecad_core::BoardLayer>)>,
    /// The sheet whose tab's right-click menu is open.
    page_menu: Option<usize>,
    /// What a field of several parts showed when typing into it began
    /// (empty when mixed), so leaving it unchanged changes nothing.
    parts_field_original: Option<String>,
    /// Which cards and folds in the panels are open.
    open: OpenCards,
    /// The netlist, copper and connections, worked out once per change.
    derived_cache: derived::DerivedCache,
    /// Design Check's last report, and the drawing it was made from.
    checked: Option<live_check::Checked>,
    /// The problem whose waiver reason is being typed, by key.
    waiving: Option<String>,
    /// The pours' fills, refilled in the background as the drawing changes.
    pours: pours::PourState,
    /// How strongly pours are filled on screen.
    pour_shade: pours::PourShade,
    /// What notching a footprint's pads clear of its holes did: the
    /// footprint, and what to say.
    notch_note: Option<(String, String)>,
    /// The pour picked on the board, whose settings show.
    picked_pour: Option<Uuid>,
    /// The keep-out picked on the board, whose settings show.
    picked_keepout: Option<Uuid>,
    /// The spacing for stitching vias, millimetres.
    stitch_pitch: f64,
    /// Stitching vias suggested for a pour, not yet added.
    stitch_preview: Option<pour_stitch::Suggested>,
    /// The placement whose suggested nudge shows as a ghost.
    nudge_shown: Option<Uuid>,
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
    /// How the Actions card's last action went, for a few seconds
    /// (`note_fade.rs`).
    lay_note: Option<String>,
    /// Which of the Connections card's lists shows, and how far they're
    /// scrolled: its connections, and the others.
    connections_tab: connections_panel::Tab,
    connections_list: gpui::UniformListScrollHandle,
    connections_scroll: gpui::ScrollHandle,
    /// The note whose time is running, and how many have been timed.
    note_timed: Option<String>,
    note_turn: usize,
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
    /// The History card (S8 timeline).
    timeline: timeline_card::Timeline,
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
    /// What connecting two interfaces last did.
    interface_note: Option<String>,
    /// A problem's fix shown on the sheet as a ghost (its key, and the
    /// fix), added with Return.
    offered_fix: Option<(String, ecad_core::checks::Fix)>,
    /// What adding facts did, or why a line couldn't be read.
    knows_note: Option<String>,
    /// Edit ▸ Annotate Parts…: its preview, open in the Tidy activity.
    annotating: Option<ecad_core::annotate::AnnotateMode>,
    /// The Tidy Sheet card: which tidyings are on, and what it found.
    tidy: tidy_panel::Tidy,
    /// Edit ▸ Find and Replace…: what it's set to, while its card is open.
    replacing: Option<replace_panel::ReplaceSettings>,
    /// Tools ▸ New Part from Pin Table: the table read, while its card is
    /// open.
    pin_table: Option<ecad_core::pin_table::PinTable>,
    /// Arrange's settings, for several selected parts, and for several
    /// selected footprints on the PCB.
    arrange: arrange_panel::ArrangeSettings,
    board_arrange: arrange_panel::ArrangeSettings,
    /// A drag that began in the in-place text editor, selecting text.
    text_drag: bool,
    board_drag: BoardDrag,
    /// The tool in hand, with what it has drawn so far.
    tool: Tool,
    /// Dragging anywhere moves the view, whatever tool is in hand.
    pan_mode: bool,
    /// The copper layer routes and pours go on.
    route_layer: CopperLayer,
    /// Whether the mini-toolbar shows over the selection.
    mini_toolbar_on: bool,
    /// Where the click that made the selection landed (sheet mm), and the
    /// selection it made; the mini-toolbar sits by it while that is still
    /// the selection. Selections made other ways have none.
    mini_click: Option<(Pt, Vec<Uuid>)>,
    /// Whether copper is drawn opaque, and keeps its colours when the board
    /// is turned over (kept in the state folder).
    pub(crate) layer_look: crate::layer_look::LayerLook,
    /// The colour themes' menu, while it's down.
    pub(crate) theme_menu: Option<theme_menu::ThemeMenu>,
    /// The id of the routing engine chosen in the Options card.
    route_engine: &'static str,
    /// The routing options loosened since the board was last laid again to
    /// match them (see `rematch_row`).
    loosened: ecad_core::suggest::Loosened,
    /// Whether a blocked Route tool step pushes laid copper aside (kept in
    /// the state folder, see `push_aside`).
    pub(crate) push_aside: bool,
    /// Where Swap all's run has got to (see `swap_card`).
    swap_stage: Arc<std::sync::Mutex<Option<ecad_core::suggest::SwapStage>>>,
    /// Whether Route lays the best way when its run ends, rather than
    /// waiting for Lay (kept in the state folder, see `lay_when_done`).
    pub(crate) lay_when_done: bool,
    /// What the Route button does (kept in the state folder, see
    /// `route_choice`).
    pub(crate) route_choice: crate::route_choice::RouteChoice,
    /// The connections picked in the Connections card's list, which Route
    /// routes ahead of the board's selection; empty for none.
    picked_connections: Vec<connections_panel::Picked>,
    /// The route going: what it started on and the copper then.
    route_session: Option<route_plan::RouteSession>,

    /// What the window shows of the sheet.
    viewport: Viewport,
    /// Last window bounds written to Application Support (to restore next launch).
    last_bounds: Option<(f32, f32, f32, f32)>,
    /// Each sheet's last zoom and pan, by sheet index; the shown sheet's is
    /// the live view, written back here when switching away.
    page_views: Vec<PageView>,
    /// The last view state captured, to detect changes worth saving.
    view_synced: Option<ViewState>,
    /// The view as last saved, once this window has saved it; until then
    /// it's the drawing's own.
    view_saved: Option<ViewState>,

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
}
