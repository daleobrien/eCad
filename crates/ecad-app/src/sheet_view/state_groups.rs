//! The parts of a [`SheetView`](super::SheetView)'s state that go together:
//! its file, what's done on the PCB, and routing. Each is one field of it.

use super::*;

/// Where the drawing is saved, and what of it isn't yet.
pub(crate) struct DrawingFile {
    pub(super) path: Option<PathBuf>,
    /// Changes not yet saved to disk (drives autosave).
    pub(super) dirty: bool,
    /// Whether the drawing is saved in the text form (for version
    /// control) rather than compressed.
    pub(super) as_text: bool,
    pub(super) autosave_scheduled: bool,
    /// Moves on when the file is written or another drawing is shown, so an
    /// autosave got ready before then isn't written after it.
    pub(super) save_turn: u64,
    /// Whether the user is being asked about changes not saved (`leaving.rs`).
    pub(super) asked_to_leave: bool,
    /// The file as this window last read or wrote it, and whether something
    /// else has changed it since (`file_watch.rs`).
    pub(super) mark: Option<ecad_core::file_mark::FileMark>,
    pub(super) changed: bool,
    /// The view as last saved, once this window has saved it; until then
    /// it's the drawing's own.
    pub(super) view_saved: Option<ViewState>,
}

/// What's picked, pointed at and dragged on the PCB, and how it's seen.
pub(crate) struct BoardView {
    /// The drawing as the board was last brought in step with it.
    pub(super) synced: std::sync::Weak<Drawing>,
    /// Board items (placements) selected by clicking in the PCB.
    pub(super) selection: HashSet<Uuid>,
    /// The piece of the selected track picked, if one is.
    pub(super) track_piece: Option<TrackPiece>,
    /// What the selected track is electrically, as last worked out.
    pub(super) electrical: std::cell::RefCell<Option<electrical_card::Worked>>,
    /// Where the Corners card's list is scrolled to.
    pub(super) corners_scroll: gpui::ScrollHandle,
    /// A track's corners as they were when dragging part of it began.
    pub(super) track_drag_from: Vec<Pt>,
    /// The track ends (track, corner) on the via being dragged.
    pub(super) via_drag_ends: Vec<(Uuid, usize)>,
    /// What's under the footprint pressed, already selected alone: another
    /// footprint, or the via in its pad. Letting go without a drag picks it.
    pub(super) next_under: Option<Uuid>,
    /// Where the board was last pressed: only a click there again picks
    /// what's under the footprint selected.
    pub(super) last_press: Option<Pt>,
    pub(super) hover: Option<Uuid>,
    /// The board's outline is selected (its corners can be dragged), or the
    /// pointer is over its edge.
    pub(super) outline_selected: bool,
    pub(super) outline_hover: bool,
    /// The board is shown as seen from below.
    pub(super) from_below: bool,
    /// The pad picked on the PCB, whose net is lit up.
    pub(super) pad: Option<ecad_core::net_highlight::PadRef>,
    pub(super) drag: BoardDrag,
    /// The pour picked on the board, whose settings show.
    pub(super) picked_pour: Option<Uuid>,
    /// The keep-out picked on the board, whose settings show.
    pub(super) picked_keepout: Option<Uuid>,
    /// The placement whose suggested nudge shows as a ghost.
    pub(super) nudge_shown: Option<Uuid>,
    pub(super) arrange: arrange_panel::ArrangeSettings,
    /// Which PCB layers show, the one worked on, and how the others look.
    pub(super) layers: ecad_core::LayerView,
    /// The Layers card's groups folded away.
    pub(super) layer_groups_folded: HashSet<ecad_core::LayerGroup>,
    /// The layer shown on its own (⌥-click), and the layers hidden before,
    /// put back with another ⌥-click.
    pub(super) layer_solo: Option<(ecad_core::BoardLayer, HashSet<ecad_core::BoardLayer>)>,
}

/// Routing the board: its settings, what's suggested, and the runs going.
pub(crate) struct Routing {
    /// The copper layer routes and pours go on.
    pub(super) layer: CopperLayer,
    /// The id of the routing engine chosen in the Options card.
    pub(super) engine: &'static str,
    /// The routing options loosened since the board was last laid again to
    /// match them (see `rematch_row`).
    pub(super) loosened: ecad_core::suggest::Loosened,
    /// Whether a blocked Route tool step pushes laid copper aside (kept in
    /// the state folder, see `push_aside`).
    pub(super) push_aside: bool,
    /// Where Swap all's run has got to (see `swap_card`).
    pub(super) swap_stage: Arc<std::sync::Mutex<Option<ecad_core::suggest::SwapStage>>>,
    /// Whether Route lays the best way when its run ends, rather than
    /// waiting for Lay (kept in the state folder, see `lay_when_done`).
    pub(super) lay_when_done: bool,
    /// What the Route button does (kept in the state folder, see
    /// `route_choice`).
    pub(super) choice: crate::route_choice::RouteChoice,
    /// The connections picked in the Connections card's list, which Route
    /// routes ahead of the board's selection; empty for none.
    pub(super) picked_connections: Vec<connections_panel::Picked>,
    /// The route going: what it started on and the copper then.
    pub(super) session: Option<route_plan::RouteSession>,
    /// Suggested routes, shown as ghosts until accepted or dismissed.
    pub(super) suggesting: Option<suggesting::Suggesting>,
    /// Ways of routing to compare (P6 candidates), while shown.
    pub(super) candidates: Option<candidates_card::Candidates>,
    /// The board being improved, or improved and not yet kept.
    pub(super) improving: Option<improve_card::Improving>,
    /// The routing job running away from the screen, if any.
    pub(super) job: Option<routing_job::RoutingJob>,
    /// How many routing jobs have been started, to tell them apart.
    pub(super) jobs_started: u64,
    /// A stroke to route along, armed by Sketch or being drawn.
    pub(super) sketch: Option<guide::Sketch>,
    /// The ghost of a laid route being dragged to pass somewhere new.
    pub(super) nudge: nudge_drag::NudgeState,
    /// The new router's routes a footprint drag carries, as ghosts.
    pub(super) reflow: reflow_live::ReflowState,
    /// How routable the board was before the last move of a footprint, to
    /// show what the move changed; cleared by any other change.
    pub(super) routability_before: Option<ecad_core::connections::Routability>,
    /// Whether a route in progress shows the new router's ghost.
    pub(super) show_topo: bool,
    /// Whether the board shades where many connections pass.
    pub(super) show_congestion: bool,
    /// The Connections card's bundles opened to list their connections, by
    /// their two footprints' placements.
    pub(super) open_bundles: Vec<[Uuid; 2]>,
    /// Whether the ratsnest draws connections between two footprints as one
    /// line.
    pub(super) bundle_ratsnest: bool,
    /// How the Actions card's last action went, for a few seconds
    /// (`note_fade.rs`).
    pub(super) lay_note: Option<String>,
    /// The note whose time is running, and how many have been timed.
    pub(super) note_timed: Option<String>,
    pub(super) note_turn: usize,
}
