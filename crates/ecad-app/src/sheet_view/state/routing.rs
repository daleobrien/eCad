//! Routing the board: its settings, what's suggested, and the runs going.
//! What starts, stops and puts away a run is here, as what a run shows
//! changes with it; so are the choices kept in the state folder, each
//! remembered as it's made. What a run is made of is in its own file
//! (`candidates_card.rs`, `improve_card.rs`, `suggesting.rs`).

use std::sync::{Arc, Mutex};

use ecad_core::connections::Routability;
use ecad_core::model::BoardShow;
use ecad_core::suggest::{Loosened, Suggestion, SwapStage};
use ecad_core::threads::lock;
use ecad_core::{CopperLayer, Drawing, Pt};
use uuid::Uuid;

use crate::route_choice::RouteChoice;
use crate::sheet_view::candidates_card::Candidates;
use crate::sheet_view::connections_panel::Picked;
use crate::sheet_view::guide::Sketch;
use crate::sheet_view::improve_card::Improving;
use crate::sheet_view::nudge_drag::NudgeState;
use crate::sheet_view::reflow_live::ReflowState;
use crate::sheet_view::route_plan::RouteSession;
use crate::sheet_view::routing_job::{Progress, RoutingJob};
use crate::sheet_view::suggesting::Suggesting;

/// Routing the board: its settings, what's suggested, and the runs going.
pub(crate) struct Routing {
    /// The copper layer routes and pours go on.
    layer: CopperLayer,
    /// The id of the routing engine chosen in the Options card.
    engine: &'static str,
    /// The routing options loosened since the board was last laid again to
    /// match them (see `rematch_row`).
    loosened: Loosened,
    /// Whether a blocked Route tool step pushes laid copper aside (kept in
    /// the state folder, see `push_aside`).
    push_aside: bool,
    /// Where Swap all's run has got to (see `swap_card`).
    swap_stage: Arc<Mutex<Option<SwapStage>>>,
    /// Whether Route lays the best way when its run ends, rather than
    /// waiting for Lay (kept in the state folder, see `lay_when_done`).
    lay_when_done: bool,
    /// What the Route button does (kept in the state folder, see
    /// `route_choice`).
    choice: RouteChoice,
    /// The connections picked in the Connections card's list, which Route
    /// routes ahead of the board's selection; empty for none.
    picked_connections: Vec<Picked>,
    /// The route going: what it started on and the copper then.
    session: Option<RouteSession>,
    /// Suggested routes, shown as ghosts until accepted or dismissed.
    suggesting: Option<Suggesting>,
    /// Ways of routing to compare (P6 candidates), while shown.
    candidates: Option<Candidates>,
    /// The board being improved, or improved and not yet kept.
    improving: Option<Improving>,
    /// The routing job running away from the screen, if any.
    job: Option<RoutingJob>,
    /// How many routing jobs have been started, to tell them apart.
    jobs_started: u64,
    /// A stroke to route along, armed by Sketch or being drawn.
    sketch: Option<Sketch>,
    /// The ghost of a laid route being dragged to pass somewhere new.
    nudge: NudgeState,
    /// The new router's routes a footprint drag carries, as ghosts.
    reflow: ReflowState,
    /// How routable the board was before the last move of a footprint, to
    /// show what the move changed; cleared by any other change.
    routability_before: Option<Routability>,
    /// Whether a route in progress shows the new router's ghost.
    show_topo: bool,
    /// Whether the board shades where many connections pass.
    show_congestion: bool,
    /// The Connections card's bundles opened to list their connections, by
    /// their two footprints' placements.
    open_bundles: Vec<[Uuid; 2]>,
    /// Whether the ratsnest draws connections between two footprints as one
    /// line.
    bundle_ratsnest: bool,
    /// How the Actions card's last action went, for a few seconds
    /// (`note_fade.rs`).
    lay_note: Option<String>,
    /// The note whose time is running, and how many have been timed.
    note_timed: Option<String>,
    note_turn: usize,
}

impl Routing {
    /// Nothing going, with the choices kept in the state folder.
    pub(crate) fn new() -> Self {
        Self {
            layer: CopperLayer::Top,
            engine: crate::route_engine::chosen(),
            loosened: Default::default(),
            push_aside: crate::push_aside::chosen(),
            swap_stage: Arc::default(),
            lay_when_done: crate::lay_when_done::chosen(),
            choice: RouteChoice::chosen(),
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
        }
    }

    /// Another drawing is shown: routing for the one before stops.
    pub(crate) fn clear_for_drawing(&mut self) {
        self.dismiss_suggestions();
        self.stop();
        self.reflow = Default::default();
        self.nudge = Default::default();
    }

    // MARK: - The job going

    /// A job labelled `label` starts, with `total` pieces (0 when it can't
    /// say), its progress shown `in_card` or in the toolbar: its id, and
    /// what it says its progress with.
    pub(crate) fn begin_job(
        &mut self,
        label: String,
        total: usize,
        in_card: bool,
    ) -> (u64, Progress) {
        self.jobs_started += 1;
        let id = self.jobs_started;
        let job = RoutingJob::new(label, total, id, in_card);
        let progress = job.progress();
        self.job = Some(job);
        (id, progress)
    }

    pub(crate) fn job(&self) -> Option<&RoutingJob> {
        self.job.as_ref()
    }

    /// Whether job `id` is still the one going.
    pub(crate) fn is_job(&self, id: u64) -> bool {
        self.job.as_ref().is_some_and(|j| j.id() == id)
    }

    /// The job going has finished.
    pub(crate) fn end_job(&mut self) -> Option<RoutingJob> {
        self.job.take()
    }

    /// Tell the job going, if any, to stop; it's forgotten (what it found
    /// is dropped), and what shows its run keeps what came in so far.
    pub(crate) fn stop(&mut self) {
        if let Some(job) = self.job.take() {
            job.stop();
        }
        // Candidates coming in stop where they are.
        if let Some(c) = self.candidates.as_mut() {
            c.stop();
        }
        if let Some(improving) = self.improving.as_mut() {
            improving.stop();
        }
        // Suggestions coming in stop where they are.
        self.suggestions_ended();
    }

    // MARK: - Suggestions

    /// The suggestions, if there are any, whether or not the board is still
    /// as they were worked out on.
    pub(crate) fn suggesting(&self) -> Option<&Suggesting> {
        self.suggesting.as_ref()
    }

    /// Show `suggesting` in place of any suggestions there were.
    pub(crate) fn suggest(&mut self, suggesting: Suggesting) {
        self.suggesting = Some(suggesting);
    }

    /// The suggestions to show for `drawing`: none once the board has
    /// changed under them (they're dropped then, as there's no use going on).
    pub(crate) fn suggestions_for(&mut self, drawing: &Arc<Drawing>) -> Arc<Vec<Suggestion>> {
        let Some(s) = self.suggesting.as_mut() else {
            return Arc::default();
        };
        s.catch_up();
        if s.fits(drawing) {
            return s.list();
        }
        self.dismiss_suggestions();
        Arc::default()
    }

    /// No more suggestions are coming: keep those found.
    pub(crate) fn suggestions_ended(&mut self) {
        if let Some(s) = self.suggesting.as_mut() {
            s.stopped();
        }
    }

    /// Stop the job working suggestions out, if one is.
    pub(crate) fn stop_suggesting(&mut self) {
        if self.suggesting.as_ref().is_some_and(Suggesting::is_running) {
            self.stop();
        }
    }

    /// Take the suggestions, to lay them, stopping any still being worked
    /// out.
    pub(crate) fn take_suggestions(&mut self) -> Option<Suggesting> {
        self.stop_suggesting();
        self.suggesting.take()
    }

    /// Put the suggestions away, stopping any still being worked out.
    pub(crate) fn dismiss_suggestions(&mut self) {
        self.stop_suggesting();
        self.forget_suggestions();
    }

    /// Put the suggestions away, leaving the job going, if any, be.
    pub(crate) fn forget_suggestions(&mut self) {
        self.suggesting = None;
    }

    // MARK: - Route's candidates

    pub(crate) fn candidates(&self) -> Option<&Candidates> {
        self.candidates.as_ref()
    }

    pub(crate) fn candidates_mut(&mut self) -> Option<&mut Candidates> {
        self.candidates.as_mut()
    }

    /// List `candidates` in the card.
    pub(crate) fn list_candidates(&mut self, candidates: Candidates) {
        self.candidates = Some(candidates);
    }

    /// Take the candidates out of the card: to start their run, which stops
    /// any job going and would stop theirs with it, or to drop them.
    pub(crate) fn take_candidates(&mut self) -> Option<Candidates> {
        self.candidates.take()
    }

    /// Put Route's candidates away, with their ghosts.
    pub(crate) fn dismiss_candidates(&mut self) {
        if self.candidates.as_ref().is_some_and(Candidates::is_running) {
            self.stop();
        }
        self.candidates = None;
        self.dismiss_suggestions();
    }

    // MARK: - Improve

    pub(crate) fn improving(&self) -> Option<&Improving> {
        self.improving.as_ref()
    }

    pub(crate) fn improving_mut(&mut self) -> Option<&mut Improving> {
        self.improving.as_mut()
    }

    /// Show `improving` in the card.
    pub(crate) fn list_improving(&mut self, improving: Improving) {
        self.improving = Some(improving);
    }

    /// Take the board being improved out of the card, to start its run, as
    /// [`Self::take_candidates`].
    pub(crate) fn take_improving(&mut self) -> Option<Improving> {
        self.improving.take()
    }

    /// Put it away, stopping it.
    pub(crate) fn dismiss_improve(&mut self) {
        if self.improving.as_ref().is_some_and(Improving::is_running) {
            self.stop();
        }
        self.improving = None;
    }

    // MARK: - The note

    /// How the last action went, while it's said.
    pub(crate) fn note(&self) -> Option<&str> {
        self.lay_note.as_deref()
    }

    pub(crate) fn say(&mut self, note: String) {
        self.lay_note = Some(note);
    }

    /// Say `note`, or with none, nothing.
    pub(crate) fn say_or_clear(&mut self, note: Option<String>) {
        self.lay_note = note;
    }

    /// Say `more` after what's said already.
    pub(crate) fn say_also(&mut self, more: String) {
        self.lay_note = Some(match self.lay_note.take() {
            Some(said) => format!("{said} {more}"),
            None => more,
        });
    }

    pub(crate) fn clear_note(&mut self) {
        self.lay_note = None;
    }

    /// Whether what's said now, or nothing, has had its time started.
    pub(crate) fn note_is_timed(&self) -> bool {
        self.note_timed == self.lay_note
    }

    /// Start the time of what's said now: the note, if there is one, and its
    /// turn, for [`Self::end_note`].
    pub(crate) fn time_note(&mut self) -> Option<(usize, &str)> {
        self.note_timed = self.lay_note.clone();
        self.note_turn += 1;
        Some((self.note_turn, self.lay_note.as_deref()?))
    }

    /// The note timed on `turn` has had its time. Whether it went: another
    /// may have come since.
    pub(crate) fn end_note(&mut self, turn: usize) -> bool {
        let same = self.note_turn == turn && self.note_is_timed();
        if same {
            self.lay_note = None;
            self.note_timed = None;
        }
        same
    }

    // MARK: - The Route tool

    /// The copper layer routes and pours go on.
    pub(crate) fn layer(&self) -> CopperLayer {
        self.layer
    }

    /// Put routes and pours on `layer` from now on.
    pub(crate) fn route_on(&mut self, layer: CopperLayer) {
        self.layer = layer;
    }

    /// Route on the top if the board, whose layers are `layers`, hasn't the
    /// layer routed on.
    pub(crate) fn keep_to_layers(&mut self, layers: &[CopperLayer]) {
        if !layers.contains(&self.layer) {
            self.layer = CopperLayer::Top;
        }
    }

    /// The route going.
    pub(crate) fn session(&self) -> Option<&RouteSession> {
        self.session.as_ref()
    }

    pub(crate) fn session_mut(&mut self) -> Option<&mut RouteSession> {
        self.session.as_mut()
    }

    /// A route starts; `None` where there's no board to route on.
    pub(crate) fn begin_session(&mut self, session: Option<RouteSession>) {
        self.session = session;
    }

    // MARK: - Sketch and Paint

    /// The stroke armed or being drawn.
    pub(crate) fn sketch(&self) -> Option<&Sketch> {
        self.sketch.as_ref()
    }

    /// Arm `sketch` in place of any suggestions, and say how it's used.
    pub(crate) fn take_up_sketch(&mut self, sketch: Sketch, how: String) {
        self.sketch = Some(sketch);
        self.dismiss_suggestions();
        self.lay_note = Some(how);
    }

    /// Arm a stroke to route along, with nothing said.
    pub(crate) fn arm_sketch(&mut self) {
        self.sketch = Some(Sketch::default());
    }

    /// Put the stroke away, and what was said of it.
    pub(crate) fn put_away_sketch(&mut self) {
        self.drop_sketch();
        self.clear_note();
    }

    /// Put the stroke away, leaving what's said.
    pub(crate) fn drop_sketch(&mut self) {
        self.sketch = None;
    }

    /// Start drawing the stroke at `bp`, if one is armed.
    pub(crate) fn sketch_press(&mut self, bp: Pt) -> bool {
        let Some(sketch) = self.sketch.as_mut() else {
            return false;
        };
        sketch.stroke = vec![bp];
        sketch.drawing = true;
        true
    }

    /// Carry the stroke on to `bp`, at least `step` from its last point, if
    /// one is being drawn.
    pub(crate) fn sketch_drag(&mut self, bp: Pt, step: f64) -> bool {
        let Some(sketch) = self.sketch.as_mut().filter(|s| s.drawing) else {
            return false;
        };
        if sketch
            .stroke
            .last()
            .is_none_or(|last| last.distance(bp) >= step)
        {
            sketch.stroke.push(bp);
        }
        true
    }

    /// Take the stroke, if one is being drawn: it's finished.
    pub(crate) fn sketch_release(&mut self) -> Option<Sketch> {
        self.sketch.take_if(|s| s.drawing)
    }

    // MARK: - Ghosts of routes that follow

    pub(crate) fn nudge(&self) -> &NudgeState {
        &self.nudge
    }

    pub(crate) fn nudge_mut(&mut self) -> &mut NudgeState {
        &mut self.nudge
    }

    pub(crate) fn reflow(&self) -> &ReflowState {
        &self.reflow
    }

    pub(crate) fn reflow_mut(&mut self) -> &mut ReflowState {
        &mut self.reflow
    }

    /// How routable the board was before the last move, if nothing else has
    /// changed since.
    pub(crate) fn routability_before(&self) -> Option<Routability> {
        self.routability_before
    }

    /// A move of a footprint begins, on a board as routable as `before`.
    pub(crate) fn move_began(&mut self, before: Routability) {
        self.routability_before = Some(before);
    }

    /// The board changed: the last move is no longer what changed it.
    pub(crate) fn forget_move(&mut self) {
        self.routability_before = None;
    }

    // MARK: - Connections

    /// The connections picked in the Connections card.
    pub(crate) fn picked_connections(&self) -> &[Picked] {
        &self.picked_connections
    }

    /// Pick `keys` (a row's connections): on their own, or with `adding`,
    /// added to those picked (or taken away, when all already are).
    pub(crate) fn pick_connections(&mut self, keys: &[Picked], adding: bool) {
        if !adding {
            self.picked_connections = keys.to_vec();
            return;
        }
        if keys.iter().all(|k| self.picked_connections.contains(k)) {
            self.picked_connections.retain(|k| !keys.contains(k));
        } else {
            for k in keys {
                if !self.picked_connections.contains(k) {
                    self.picked_connections.push(*k);
                }
            }
        }
    }

    /// Let go of the connections picked.
    pub(crate) fn unpick_connections(&mut self) {
        self.picked_connections.clear();
    }

    /// Whether the bundle between the placements `ends` lists its
    /// connections.
    pub(crate) fn is_bundle_open(&self, ends: &[Uuid; 2]) -> bool {
        self.open_bundles.contains(ends)
    }

    pub(crate) fn toggle_bundle(&mut self, ends: [Uuid; 2]) {
        if let Some(i) = self.open_bundles.iter().position(|e| *e == ends) {
            self.open_bundles.remove(i);
        } else {
            self.open_bundles.push(ends);
        }
    }

    // MARK: - What the board shows

    pub(crate) fn shows_topo(&self) -> bool {
        self.show_topo
    }

    /// Show the new router's ghost, which says why there's no way.
    pub(crate) fn show_topo(&mut self) {
        self.show_topo = true;
    }

    pub(crate) fn toggle_topo(&mut self) {
        self.show_topo = !self.show_topo;
    }

    pub(crate) fn shows_congestion(&self) -> bool {
        self.show_congestion
    }

    pub(crate) fn toggle_congestion(&mut self) {
        self.show_congestion = !self.show_congestion;
    }

    pub(crate) fn bundles_ratsnest(&self) -> bool {
        self.bundle_ratsnest
    }

    pub(crate) fn toggle_bundling(&mut self) {
        self.bundle_ratsnest = !self.bundle_ratsnest;
    }

    /// Show what a drawing was `saved` showing.
    pub(crate) fn show_as_saved(&mut self, saved: &BoardShow) {
        self.bundle_ratsnest = saved.bundle;
        self.show_congestion = saved.congestion;
        self.show_topo = saved.router_ghost;
    }

    // MARK: - Choices

    /// The id of the engine chosen.
    pub(crate) fn engine(&self) -> &'static str {
        self.engine
    }

    /// Route with engine `id` from now on, and remember it. What was worked
    /// out with the old one is put away. Whether that's another engine.
    pub(crate) fn choose_engine(&mut self, id: &'static str) -> bool {
        if id == self.engine {
            return false;
        }
        self.engine = id;
        crate::route_engine::remember(id);
        self.forget_found();
        self.clear_note();
        true
    }

    /// Put away what was worked out with the old choices: suggestions,
    /// candidates and the routing ghost.
    fn forget_found(&mut self) {
        self.dismiss_suggestions();
        if self.candidates.is_some() {
            self.stop();
            self.candidates = None;
        }
        if let Some(session) = self.session.as_ref() {
            *session.topo.borrow_mut() = None;
        }
    }

    /// The options loosened since the board was laid again to match them.
    pub(crate) fn loosened(&self) -> Loosened {
        self.loosened
    }

    /// Vias may go in pads now, or no longer: what was found before is put
    /// away.
    pub(crate) fn vias_in_pads_chosen(&mut self, on: bool) {
        self.loosened.vias = on;
        self.forget_found();
    }

    /// Tracks have another style now, with more angles than before or not:
    /// what was found before is put away.
    pub(crate) fn style_chosen(&mut self, more_angles: bool) {
        self.loosened.angles = more_angles;
        self.forget_found();
    }

    /// The board was laid again to match the options.
    pub(crate) fn matched(&mut self) {
        self.loosened = Loosened::default();
    }

    pub(crate) fn push_aside(&self) -> bool {
        self.push_aside
    }

    /// Push copper aside or not, from now on, and remember it: the route
    /// going works its step out again.
    pub(crate) fn toggle_push_aside(&mut self) {
        self.push_aside = !self.push_aside;
        crate::push_aside::remember(self.push_aside);
        if let Some(session) = self.session.as_ref() {
            *session.shove.borrow_mut() = None;
        }
    }

    pub(crate) fn lay_when_done(&self) -> bool {
        self.lay_when_done
    }

    /// Lay when done or not, from now on (a run going included), and
    /// remember it.
    pub(crate) fn toggle_lay_when_done(&mut self) {
        self.lay_when_done = !self.lay_when_done;
        crate::lay_when_done::remember(self.lay_when_done);
    }

    /// What the Route button does.
    pub(crate) fn choice(&self) -> RouteChoice {
        self.choice
    }

    /// Choose from the next run on, and remember it.
    pub(crate) fn choose(&mut self, choice: RouteChoice) {
        self.choice = choice;
        choice.remember();
    }

    // MARK: - Swap all

    /// Where Swap all's run has got to.
    pub(crate) fn swap_stage(&self) -> Option<SwapStage> {
        lock(&self.swap_stage).clone()
    }

    /// Swap all starts: where its run says how far it's got.
    pub(crate) fn begin_swapping(&mut self) -> Arc<Mutex<Option<SwapStage>>> {
        self.swap_stage = Arc::default();
        self.swap_stage.clone()
    }
}

/// Choices made for a test, which aren't to be remembered.
#[cfg(test)]
impl Routing {
    pub(crate) fn test_engine(&mut self, id: &'static str) {
        self.engine = id;
    }

    pub(crate) fn test_push_aside(&mut self, on: bool) {
        self.push_aside = on;
    }

    pub(crate) fn test_lay_when_done(&mut self, on: bool) {
        self.lay_when_done = on;
    }

    pub(crate) fn test_choice(&mut self) -> &mut RouteChoice {
        &mut self.choice
    }
}
