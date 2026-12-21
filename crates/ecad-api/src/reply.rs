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
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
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
    /// Its track width on the board, and where that comes from.
    pub track_width: Option<Ruled>,
    /// Its clearance on the board, and where that comes from.
    pub clearance: Option<Ruled>,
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
    /// Names the problem, for waiving it or applying its fix.
    pub key: String,
    /// The sheet it's on (the board's sheet for a board problem).
    pub page: usize,
    /// It's on the board, at `at` in board millimetres; else on the sheet.
    pub on_board: bool,
    pub at: [f64; 2],
    /// The fix's button, when there is one ("Mark not connected").
    pub fix: Option<String>,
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

/// How far a routing job has got.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JobStatus {
    /// The job's id.
    pub job: String,
    /// The session it routes.
    pub session: String,
    pub state: JobState,
    /// Never 100 before it's done.
    pub percent: usize,
    /// Steps done, of `total`: a step is one connection routed one way.
    /// Stopped, those carrying on starts from.
    pub done: usize,
    pub total: usize,
    /// Ways found so far.
    pub ways: usize,
    /// Connections it routes.
    pub connections: usize,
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
    /// Best first: fewest clashes, then fewest unrouted, then the score.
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
    /// Its tracks' length in all.
    pub length: f64,
    pub vias: usize,
    /// Places its copper comes closer to another net's than allowed.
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

/// A way laid on the board.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Laid {
    pub session: SessionInfo,
    pub way: usize,
    pub name: String,
    /// Connections laid.
    pub laid: usize,
    /// Connections it had no way for: still to route.
    pub missed: usize,
}

/// A session, and the steps it can go back and forward.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct HistoryInfo {
    pub session: SessionInfo,
    pub undo: usize,
    pub redo: usize,
}
