//! One page of a drawing on screen, with selection, moving, zoom, drawing wires,
//! control points, in-place text editing, clipboard, undo and saving.
//!
//! `SheetView` is split by feature, a file each. Words used in the app, where
//! the file's name doesn't say:
//!
//! - the Actions card's buttons: `route_actions`; the Route button:
//!   `route_button`; its runs: `candidates_card`, `improve_card`
//! - Route, Improve, Combine and the rest of routing itself: core's
//!   `jobs/suggest/`
//! - the Pins card and its Swap column: `pins`, `swap_column`; the swaps found:
//!   `swap_card`
//! - Change Part: `part_picker`; the Aa button: `board_text`, `text_menu`;
//!   Cmd-K: `command_palette` and `crate::commands_index`
//! - clicking again in one place on the board: `click_through`; the turn
//!   handle: `turn_drag`; the layer button: `layer_menu`
//! - the Layers activity's cards: `view_card`, `layers_panel`, `board_card`;
//!   Pours': `pours_panel`, `pour_card`; colour themes: `theme_menu`
//! - floating palettes: `palette_view`; the menu button, where there's no menu
//!   bar: `menu_button`; text a browser sends: `text_input`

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
mod board_text;
mod bus_view;
mod candidates_card;
mod canvas_scene;
mod cards;
mod caret;
mod check_panel;
mod click_through;
mod clipboard;
mod command_palette;
mod commands;
mod compare_card;
mod connections_panel;
mod copper_panel;
mod cost_card;
mod cutout_tool;
mod derived;
mod details_card;
mod draft;
mod draft_panel;
mod dxf_import;
mod edge_card;
mod edit;
mod edit_overlay;
#[cfg(test)]
mod edit_tests;
mod edit_text;
mod electrical_card;
mod engine_row;
mod examples_picker;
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
#[cfg(test)]
mod input_tests;
mod interface_card;
mod job_notice;
mod keepout_tool;
mod keys;
mod knowledge_card;
mod layer_menu;
mod layers_panel;
mod leaving;
mod lengths_view;
mod library;
mod library_behind;
pub(crate) mod library_edit;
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
mod overlay;
mod pad_notch;
mod pad_select;
mod palette_view;
mod panels;
mod part_details;
mod part_fields;
mod part_fields_edit;
mod part_picker;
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
mod text_menu;
pub(crate) use job_notice::on_job_notice_clicked;
pub(crate) use leaving::quit;
mod rules_classes;
mod rules_edit;
mod rules_panel;
mod segmented;
mod shape_panel;
mod sheet_drag;
mod sheet_panel;
mod sheet_tabs;
mod shove_route;
mod state;
mod suggesting;
mod swap_card;
mod swap_column;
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
mod turn_drag;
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
use self::tool::{Hand, Outlined, Stroke, Tool};
use self::toolbar::ToolbarPopup;
pub(crate) use self::tooltips::{IconTooltip, TextTooltip};
pub(crate) use self::types::{
    BoardDrag, BoardField, ClassField, Drag, EditTarget, FabField, InspectorField, NetField,
    PaletteDrag, PlacementField, PourField, ReplaceText, TitleField, TrackPiece,
};
use self::viewport::Viewport;
use crate::activity::Activity;
use crate::settings::{palette, ui};
use crate::text_edit::TextEdit;
use ecad_core::shape_edit::ShapeField;
use state::{
    BoardView, DrawingFile, Ink, Looks, Menus, PageViews, Panels, Previews, Routing, Schematic,
    Typing,
};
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
    /// Where the drawing is saved, and what of it isn't yet.
    pub(crate) file: DrawingFile,
    history: ecad_core::history::History,
    focus: FocusHandle,
    /// The last click was in the PCB, so the PCB toolbar is shown.
    in_pcb: bool,

    /// Footprint definitions by the name a placement uses, cached after lookup.
    footprint_cache: ecad_core::footprints::Cache,
    /// The netlist, copper and connections, worked out once per change.
    derived_cache: derived::DerivedCache,
    /// The pours' fills, refilled in the background as the drawing changes.
    pours: pours::PourState,

    /// What the window shows of the sheet.
    viewport: Viewport,
    /// Each sheet's zoom and pan, and the view as last looked at.
    page_views: PageViews,
    /// The window's bounds as last kept.
    window_state: history::WindowState,

    /// What's picked, pointed at and dragged on the schematic.
    schematic: Schematic,
    /// What's picked, pointed at and dragged on the PCB, and how it's seen.
    pub(crate) pcb: BoardView,
    /// Routing the board: its settings, what's suggested, and the runs going.
    pub(crate) routing: Routing,
    /// What's being typed in place, and the caret.
    typing: Typing,
    /// The tool in hand, with what it has drawn so far, and Pan.
    hand: Hand,
    /// What new lines, shapes and text are drawn with.
    ink: Ink,
    /// What was pasted last, and which drawing this is.
    copying: clipboard::Copying,

    /// Which panels and palettes are out.
    panels: Panels,
    /// The toolbar layouts for the schematic and the PCB.
    toolbars: toolbar::Toolbars,
    /// The menus down from the bars round the drawing.
    menus: Menus,
    /// The board's and the schematic's colour themes' menus.
    theme_menus: theme_menu::ThemeMenus,
    /// How the drawing is coloured.
    looks: Looks,
    /// The row of buttons over the selection.
    mini_toolbar: mini_toolbar_view::MiniToolbar,
    /// What the bar along the bottom says.
    message_bar: messages::MessageBar,
    /// The command palette (Cmd-K), while it's open.
    command_palette: Option<command_palette::CommandPalette>,
    recent_commands: command_palette::RecentCommands,
    /// The examples to pick from, while they're showing.
    examples: Option<examples_picker::ExamplesPicker>,

    /// The library sidebar.
    library: LibraryPanel,
    /// A library part or footprint being edited in place of the drawing,
    /// which it holds meanwhile.
    library_edit: Option<Box<library_edit::LibraryEdit>>,

    /// Which cards and folds in the panels are open.
    open: OpenCards,
    /// The cards' fields drawn last time, for Tab (`tab_stops.rs`).
    tab_stops: tab_stops::TabStops,
    /// Design Check's last report, and the fix or waiver begun from it.
    design_check: live_check::DesignCheck,
    /// Numbering, replacing or a part from a pin table, being set up.
    previews: Previews,
    /// The Tidy Sheet card: which tidyings are on, and what it found.
    tidy: tidy_panel::Tidy,
    /// Comparing with another version (S8 visual diff), while open.
    compare: Option<compare_card::Compare>,
    /// The History card (S8 timeline).
    timeline: timeline_card::Timeline,
    /// Which of the Connections card's lists shows, and their scrolling.
    connections_card: connections_panel::ConnectionsCard,
    /// The spacing of stitching vias, and those suggested.
    stitching: pour_stitch::Stitching,
    /// The Pins card's drop-downs, for a pin's type and for its swap set.
    pin_menu: pins::PinMenu,
    swap_menu: swap_column::SwapMenu,
    /// What a card says of the last thing done in it.
    notch_note: pad_notch::NotchNote,
    interface_note: interface_card::InterfaceNote,
    facts_note: knowledge_card::FactsNote,
}
