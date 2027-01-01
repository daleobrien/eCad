//! What the commands give back: small types of the API's own, made from
//! core's, so the API's spec doesn't follow the file format and core
//! takes no JSON Schema. Distances are millimetres; points are `[x, y]`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A session as the client sees it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SessionInfo {
    pub id: String,
    /// Its file, once it has one: relative to the server's first folder
    /// when under it.
    pub path: Option<String>,
    /// What names its manufacturing files and netlist.
    pub name: String,
    /// It has changes not yet saved.
    pub dirty: bool,
    /// Moves on with every change; pass it as `base_revision` to make sure
    /// nothing changed since.
    pub revision: u64,
    /// `save` writes the readable text form.
    pub text: bool,
    /// Its routing job, the last one started.
    pub job: Option<JobStatus>,
}

/// A session just opened.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Opened {
    pub session: SessionInfo,
    /// What didn't come in exactly, or that the file is from a newer eCad.
    pub notes: Vec<String>,
}

/// A session ended.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Closed {
    pub id: String,
}

/// The open sessions.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SessionList {
    pub sessions: Vec<SessionInfo>,
}

/// The drawing in outline.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Info {
    pub name: String,
    pub revision: u64,
    pub pages: Vec<PageInfo>,
    /// Parts on the schematic (each unit of a multi-unit part counts).
    pub parts: usize,
    pub board: Option<BoardInfo>,
}

/// A page (sheet) of the drawing.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PageInfo {
    pub index: usize,
    pub name: String,
    pub parts: usize,
    /// It holds the board.
    pub board: bool,
}

/// The board in outline.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct BoardInfo {
    /// The page it's on.
    pub page: usize,
    /// The outline's bounds.
    pub width: f64,
    pub height: f64,
    /// Its corners in order, `[x, y]` each, or `[x, y, bend]` where the side on
    /// to the next is an arc: the tangent of a quarter of its turn, more than 0
    /// for anticlockwise. `set_outline` takes the same.
    pub outline: Vec<Vec<f64>>,
    pub cutouts: Vec<CutoutRow>,
    pub layers: u32,
    pub thickness: f64,
    pub placements: usize,
    pub tracks: usize,
    pub vias: usize,
    pub pours: usize,
    pub pads: usize,
    /// Footprints the board names that neither the drawing nor the parts
    /// library has.
    pub missing_footprints: Vec<String>,
}

/// A hole cut in the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CutoutRow {
    pub id: String,
    pub name: Option<String>,
    /// Its corners, as the outline's.
    pub corners: Vec<Vec<f64>>,
}

/// The schematic's parts.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PartList {
    pub parts: Vec<PartRow>,
}

/// A part.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PartRow {
    pub id: String,
    pub page: usize,
    /// "R1", or "U2B" for a unit.
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub name: String,
    pub description: String,
    /// Where it is on the board, when it's placed.
    pub placement: Option<PlacementRow>,
}

/// A part's place on the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlacementRow {
    pub id: String,
    pub at: [f64; 2],
    /// Degrees, anticlockwise.
    pub rotation: f64,
    /// "top" or "bottom".
    pub side: String,
    pub locked: bool,
}

/// The nets.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetList {
    pub nets: Vec<NetRow>,
}

/// A net in the list.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetRow {
    pub name: String,
    /// Named by a label, not made up.
    pub named: bool,
    pub pins: usize,
}

/// One net in full.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetInfo {
    pub name: String,
    pub named: bool,
    /// "R1-2", or "Q1-3 (C)" when the pin has a name.
    pub pins: Vec<String>,
    /// The class it's under, its own or the one its name and symbols give.
    pub class: String,
    /// Current it carries, amps, when set.
    pub current: Option<f64>,
    /// Voltage on it, volts, when set.
    pub voltage: Option<f64>,
    /// How soon it's routed.
    pub priority: NetPriority,
    /// The other net of its differential pair, and the gap to keep between
    /// them, when set.
    pub pair_with: Option<String>,
    pub pair_gap: Option<f64>,
    /// The longest and shortest its routing should be, when set.
    pub max_length: Option<f64>,
    pub min_length: Option<f64>,
    /// Its track width on the board, and where that comes from.
    pub track_width: Option<Ruled>,
    /// Its clearance on the board, and where that comes from.
    pub clearance: Option<Ruled>,
    /// How narrow its tracks may be at a pad too tight for their width;
    /// left empty when they may not.
    pub narrow_to: Option<f64>,
}

/// How soon a net is routed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NetPriority {
    Low,
    Normal,
    First,
}

/// A worked-out value and why.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Ruled {
    pub value: f64,
    /// "Power class", "from 500 mA", "fab minimum", "set by hand".
    pub reason: String,
}

/// The board's connections still to route.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ConnectionList {
    /// Connections still to route.
    pub unrouted: usize,
    /// Pairs of them on different nets that cross.
    pub crossings: usize,
    /// Their total straight-line length.
    pub length: f64,
    pub connections: Vec<ConnectionRow>,
}

/// A connection still to route: two pads of one net.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ConnectionRow {
    pub net: String,
    /// The pads as "R4.2".
    pub from: String,
    pub to: String,
    pub from_at: [f64; 2],
    pub to_at: [f64; 2],
}

/// The drawing in its readable text form.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TextForm {
    pub text: String,
}

/// What changed between two drawings.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DiffReport {
    /// "3 parts and 2 nets changed", or "No changes".
    pub summary: String,
    pub parts: Vec<PartChange>,
    pub nets: Vec<NetChange>,
}

/// "added", "removed" or "changed".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    Changed,
}

/// A part added, removed or changed.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PartChange {
    pub kind: ChangeKind,
    pub page: usize,
    pub label: String,
    /// For a change: what changed ("value 10k → 4k7", "moved").
    pub what: Vec<String>,
}

/// A net added, removed or changed.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetChange {
    pub kind: ChangeKind,
    pub name: String,
    /// Its name before, when renamed.
    pub was: Option<String>,
    /// Pins now on it that weren't.
    pub joined: Vec<String>,
    /// Pins that were on it and aren't.
    pub left: Vec<String>,
}

/// Design Check's report.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CheckReport {
    /// "2 errors · 1 warning", or "All good".
    pub summary: String,
    pub errors: usize,
    pub warnings: usize,
    /// Connections still to route (not listed as problems).
    pub unrouted: usize,
    /// Problems not waived, worst first.
    pub problems: Vec<CheckProblem>,
    /// Problems waived, with the reason given.
    pub waived: Vec<WaivedProblem>,
}

/// "error" or "warning".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// A problem Design Check found.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CheckProblem {
    pub severity: Severity,
    /// The rule, as a short name ("track-gap").
    pub rule: String,
    pub message: String,
    /// Why the rule matters.
    pub why: String,
    /// Names the problem, for waiving it.
    pub key: String,
    /// The sheet it's on (the board's sheet for a board problem).
    pub page: usize,
    /// It's on the board, at `at` in board millimetres; else on the sheet.
    pub on_board: bool,
    pub at: [f64; 2],
    /// The fix's button, when there is one ("Mark not connected").
    pub fix: Option<String>,
    /// Names the fix, for `apply_fix`.
    pub fix_key: Option<String>,
}

/// A problem waived.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct WaivedProblem {
    pub problem: CheckProblem,
    pub reason: String,
}

/// Cost and lead-time hints: a rough guide relative to a basic two-layer
/// board up to 100 × 100 mm (×1.0), not a quote.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Costs {
    pub layers: u32,
    pub now: Estimate,
    /// With two layers more.
    pub more: LayerEstimate,
    /// With two layers fewer, from four or more.
    pub fewer: Option<LayerEstimate>,
}

/// What a board would cost and take.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Estimate {
    /// Relative to a basic board.
    pub cost: f64,
    /// Working days to make it, least and most.
    pub days: [u32; 2],
    /// What raises it ("4 layers ×2.5").
    pub reasons: Vec<String>,
    /// "×2.5 · 3–4 days".
    pub summary: String,
}

/// An estimate with another number of layers.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct LayerEstimate {
    pub layers: u32,
    pub estimate: Estimate,
}

/// Files exported.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Exported {
    pub files: Vec<ExportedFile>,
    /// What the export wants you to know ("no drills").
    pub notes: Vec<String>,
}

/// A file exported: written (`written`), or given here (`text`, or
/// `base64` for a PDF).
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ExportedFile {
    pub name: String,
    pub bytes: usize,
    /// Where it was written, when `to` was given.
    pub written: Option<String>,
    pub text: Option<String>,
    pub base64: Option<String>,
}

/// Where a routing job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Running,
    /// Told to stop: `job_resume` carries it on.
    Stopped,
    Done,
    /// It broke off by itself: `job_resume` tries again.
    Failed,
}

/// What a job does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    /// Finds ways to route connections: see `candidates`.
    Route,
    /// Makes the whole board better: see `improved` in its status.
    Improve,
}

/// The best board an `improve` job has found, beside the one it was given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImprovedRow {
    pub before: BoardFigures,
    pub after: BoardFigures,
    /// The pin and gate swaps made, in order: "U1 6↔23".
    pub swaps: Vec<String>,
    /// Whether it's no better, only neater: its tracks can be laid more neatly
    /// for nothing or, asked for `neater`, for a little more length and a few
    /// more bends. Said only once it's done.
    pub only_neater: bool,
}

/// How a whole board scores.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardFigures {
    /// Places copper breaks a rule a fab would fail.
    pub broken: usize,
    /// Connections still to route.
    pub unrouted: usize,
    /// Its tracks' length in all.
    pub length: f64,
    pub vias: usize,
    pub bends: usize,
    /// Its length, vias and bends weighed together, over the straight length
    /// of its connections; lower is better. Fewer rules broken comes first,
    /// then fewer unrouted.
    pub score: f64,
}

/// How far a routing job has got.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JobStatus {
    /// The job's id.
    pub job: String,
    /// The session it routes.
    pub session: String,
    /// The command that began it.
    pub kind: JobKind,
    pub state: JobState,
    /// Never 100 before it's done.
    pub percent: usize,
    /// Steps done, of `total`: a step is one connection routed one way. An
    /// `improve` job can be done well before its total. Stopped, those carrying on starts from.
    pub done: usize,
    pub total: usize,
    /// Ways found so far; for `improve`, 1 once it has a better or neater board.
    pub ways: usize,
    /// Connections it routes; for `improve`, those open when it began.
    pub connections: usize,
    /// What `improve` has made of the board so far, once that's better, or at
    /// its end only neater.
    pub improved: Option<ImprovedRow>,
    /// The drawing's revision when it began: its ways can be laid while the
    /// drawing is still at it.
    pub revision: u64,
    /// What went wrong, when it failed.
    pub error: Option<String>,
}

/// The ways a routing job has found.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CandidateList {
    pub job: String,
    pub state: JobState,
    /// The drawing is as it was when the job began, so `lay` takes them.
    pub current: bool,
    /// The best way's number.
    pub best: Option<usize>,
    /// Best first: fewest rules broken, then fewest open, then the score.
    pub ways: Vec<WayRow>,
    /// The way `missed` is about: the one asked for, else the best.
    pub missed_of: Option<usize>,
    /// The connections it left unrouted, and why.
    pub missed: Vec<MissedRow>,
}

/// A way of routing the connections asked for.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct WayRow {
    /// Its number, for `lay`. It keeps it as more ways are found.
    pub way: usize,
    /// "Topological · Shortest first".
    pub name: String,
    /// Connections it routed, and those it couldn't. One already joined by
    /// its other routes or a pour is in neither.
    pub routed: usize,
    pub unrouted: usize,
    /// Connections open on the whole board once it's laid and the pours
    /// filled again, asked for or not: a track can cut a pour that joined
    /// others.
    pub open: usize,
    /// Its tracks' length in all.
    pub length: f64,
    pub vias: usize,
    /// Rules a fab would fail that its copper breaks, as `check` finds
    /// them: too close, too narrow, off the board or near its edge, or in
    /// a keep-out.
    pub clashes: usize,
    /// Tracks and vias of other nets it pushes aside.
    pub moved: usize,
    /// Room to spare beyond the gap needed, at its closest to another net.
    pub margin: Option<f64>,
    /// Its length, vias, bends and detours weighed together; lower is better.
    pub score: f64,
    /// "12 of 14 routed, 86.2 mm, 3 vias, 0.12 mm to spare".
    pub summary: String,
    /// "score 1.24, 6 bends, worst detour 1.8×".
    pub note: String,
}

/// A connection a way left unrouted.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MissedRow {
    /// The pads as "R4.2".
    pub from: String,
    pub to: String,
    /// "A track needs 0.65 mm between U3 pad 2 and U3 pad 3; there's 0.40 mm".
    pub reason: String,
    /// Where it got stuck.
    pub at: Option<[f64; 2]>,
    /// What to try ("Move J1 0.3 mm right").
    pub fix: Option<String>,
}

/// A way laid on the board, or an `improve` job's board put on.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Laid {
    pub session: SessionInfo,
    /// The way's number; 0 for `improve`.
    pub way: usize,
    /// The way's name; "Improve" for `improve`.
    pub name: String,
    /// Connections laid; for `improve`, how many fewer are left to route.
    pub laid: usize,
    /// Connections it had no way for: still to route.
    pub missed: usize,
}

/// A session, and the steps it can go back and forward.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HistoryInfo {
    pub session: SessionInfo,
    pub undo: usize,
    pub redo: usize,
}

/// The board's copper, its drafts (loose pads and lines of a footprint
/// being drawn), and the text put on it.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CopperList {
    pub revision: u64,
    pub tracks: Vec<TrackRow>,
    pub vias: Vec<ViaRow>,
    pub drafts: Vec<DraftRow>,
    pub texts: Vec<TextRow>,
}

/// A track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrackRow {
    /// For `delete`. A track laid again gets a new one.
    pub id: String,
    /// The net it's joined to; none for copper joined to no pad.
    pub net: Option<String>,
    /// "top", "bottom", or "inner1" and so on from the top.
    pub layer: String,
    pub width: f64,
    pub points: Vec<[f64; 2]>,
    /// The laid route it's part of, which follows the parts it joins.
    pub route: Option<String>,
}

/// A via.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ViaRow {
    /// For `delete`.
    pub id: String,
    pub net: Option<String>,
    pub at: [f64; 2],
    pub diameter: f64,
    pub drill: f64,
    /// The copper layers it's on.
    pub layers: Vec<String>,
}

/// Text put on the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextRow {
    /// For `delete`.
    pub id: String,
    pub text: String,
    /// Left, bottom, right, top.
    pub bounds: [f64; 4],
}

/// A loose pad or line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DraftRow {
    /// For `delete`.
    pub id: String,
    /// A pad's number; none for a line.
    pub number: Option<i32>,
    /// Left, bottom, right, top.
    pub bounds: [f64; 4],
}

/// The pin and gate swaps that leave the whole board better.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SwapList {
    pub revision: u64,
    /// Best first.
    pub swaps: Vec<SwapRow>,
    /// How many swaps look better by straight lines. Those that leave the
    /// board worse once routed again aren't in `swaps`.
    pub suggested: usize,
    /// How many of those were checked. Fewer than `suggested` when time ran
    /// out: call again on the same session to check more.
    pub checked: usize,
}

/// A swap that leaves fewer connections crossing, or shorter ones.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SwapRow {
    /// Names it, for `swap_pins`.
    pub key: String,
    /// "R3: swap pins 1 and 2".
    pub text: String,
    /// "R3 1↔2".
    pub short: String,
    /// "2 fewer crossings, 4.1 mm shorter".
    pub gain: String,
    pub before: SwapFigures,
    pub after: SwapFigures,
    /// The copper that goes with it: it would join two nets.
    pub deletes_tracks: usize,
    pub deletes_vias: usize,
    /// The pads that change net.
    pub pads: Vec<[f64; 2]>,
}

/// How routable the board is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SwapFigures {
    pub unrouted: usize,
    pub crossings: usize,
    pub length: f64,
}

/// What an edit did. It's one undo step, or none when nothing changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Edited {
    pub session: SessionInfo,
    /// False when the drawing was that way already: no undo step, and the
    /// revision stays.
    pub changed: bool,
    /// What it wants you to know ("R1 is off the board").
    pub notes: Vec<String>,
    /// For an edit of the board: what became of its routing.
    pub board: Option<BoardEffect>,
}

/// What an edit did to the board's routing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardEffect {
    /// Laid routes that followed the parts moved: new tracks, with new ids.
    pub relaid: Vec<Relaid>,
    /// Routes that didn't: their copper is still in its old place.
    pub left: Vec<LeftRoute>,
    /// Connections to route before the edit, and after.
    pub unrouted_before: usize,
    pub unrouted: usize,
    /// Nets with more connections to route than before.
    pub opened: Vec<String>,
}

/// A route laid again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Relaid {
    pub route: String,
    pub net: Option<String>,
    /// It goes the same way round what's in between.
    pub same_way: bool,
    /// Its tracks now.
    pub tracks: Vec<String>,
}

/// A route that didn't follow the part moved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LeftRoute {
    pub route: String,
    pub net: Option<String>,
    pub reason: LeftReason,
}

/// Why a route didn't follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeftReason {
    /// Its copper was changed by hand since it was laid.
    ChangedByHand,
    /// There's no way for it now, on the layers it was laid on.
    NoWay,
}

/// What `delete` took.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeletedItems {
    pub edit: Edited,
    pub tracks: usize,
    pub vias: usize,
    pub drafts: usize,
    pub texts: usize,
    pub cutouts: usize,
}

/// A cut-out made.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddedCutout {
    pub edit: Edited,
    /// Its id.
    pub cutout: String,
}

/// What `remove_copper` took.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RemovedCopper {
    pub edit: Edited,
    /// Tracks and vias of the nets named.
    pub tracks: usize,
    pub vias: usize,
    /// What trimming did besides, when asked ("Removed 3 dead tracks.").
    pub trimmed: Option<String>,
}

/// A track drawn.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddedTrack {
    pub edit: Edited,
    /// Its id.
    pub track: String,
    /// The net it joined; none when neither end is on copper.
    pub net: Option<String>,
    pub width: f64,
}

/// A swap made.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SwapMade {
    pub edit: Edited,
    /// "R3: swap pins 1 and 2".
    pub text: String,
    /// How many connections it routed again, with `lay`.
    pub laid: usize,
}

/// Parts numbered.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Annotated {
    pub edit: Edited,
    pub renamed: Vec<Renamed>,
}

/// A part's reference changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Renamed {
    /// The part's id (one unit's, for a multi-unit part).
    pub part: String,
    pub from: String,
    pub to: String,
}
