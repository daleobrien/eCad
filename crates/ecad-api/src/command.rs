//! The commands: one `enum Command`, tagged by name (`{"command": "open",
//! "path": "board.ecad"}`), a struct of arguments each, and a reply type
//! each. The list below is the one place a command is named: the enum, the
//! reply, and the spec's list ([`commands`]) are all made from it, so the
//! MCP tools, the HTTP routes and the OpenAPI document can't drift apart.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

use crate::edit_args::*;
use crate::error::{ApiError, ApiResult};
use crate::reply::*;

/// A command as the spec lists it.
pub struct CommandInfo {
    /// Its name: the `command` tag, the MCP tool, the HTTP route.
    pub name: &'static str,
    /// What it does: its doc comment.
    pub doc: &'static str,
    /// Its arguments' schema.
    pub args: fn(&mut SchemaGenerator) -> Schema,
    /// Its reply's schema.
    pub reply: fn(&mut SchemaGenerator) -> Schema,
}

impl CommandInfo {
    /// The doc comment as one paragraph.
    pub fn description(&self) -> String {
        let lines: Vec<&str> = self.doc.lines().map(str::trim).collect();
        lines.join(" ").trim().to_string()
    }
}

macro_rules! commands {
    ($( $(#[doc = $doc:literal])+ $name:ident => $variant:ident($args:ty) -> $reply:ty; )+) => {
        /// A call to the API. The `command` field names it; the rest are its
        /// arguments.
        #[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
        #[serde(tag = "command", rename_all = "snake_case")]
        pub enum Command {
            $( $(#[doc = $doc])+ $variant($args), )+
        }

        /// What a command gives back: the reply type of the command called.
        #[derive(Clone, Debug, Serialize)]
        #[serde(untagged)]
        pub enum Reply {
            $( $variant($reply), )+
        }

        impl Command {
            /// The command's name, as in its `command` tag.
            pub fn name(&self) -> &'static str {
                match self {
                    $( Command::$variant(_) => stringify!($name), )+
                }
            }
        }

        /// Every command, in order, for the spec and the tool list.
        pub fn commands() -> Vec<CommandInfo> {
            vec![$(
                CommandInfo {
                    name: stringify!($name),
                    doc: concat!($($doc, "\n"),+),
                    args: |g| g.subschema_for::<$args>(),
                    reply: |g| g.subschema_for::<$reply>(),
                },
            )+]
        }
    };
}

impl Command {
    /// The command `name` with `args` (an object, or null for none), as
    /// MCP and HTTP give them.
    pub fn from_args(name: &str, args: serde_json::Value) -> ApiResult<Command> {
        let mut object = match args {
            serde_json::Value::Object(object) => object,
            serde_json::Value::Null => serde_json::Map::new(),
            _ => return Err(ApiError::bad_argument("the arguments must be an object")),
        };
        if object.contains_key("command") {
            return Err(ApiError::bad_argument(
                "`command` is the command's name, not an argument",
            ));
        }
        object.insert("command".into(), name.into());
        Command::from_json(serde_json::Value::Object(object))
    }

    /// A command from its JSON, `command` tag and all.
    pub fn from_json(json: serde_json::Value) -> ApiResult<Command> {
        serde_json::from_value(json).map_err(|e| ApiError::bad_argument(e.to_string()))
    }
}

commands! {
    /// Open a drawing (`.ecad`) under the server's folders as a new session.
    /// Its footprints come from the drawing, else the parts library, and its
    /// board is brought in step with the schematic, as the app does.
    open => Open(OpenArgs) -> Opened;
    /// Start a new, empty drawing as a session, with no file until `save_as`.
    new => New(NoArgs) -> Opened;
    /// Write a session's drawing to its file, in the form it was read in.
    /// Refused if the file was changed outside the session, such as by the
    /// app, unless `overwrite`.
    save => Save(SaveArgs) -> SessionInfo;
    /// Write a session's drawing to a new file, which it then saves to.
    /// Refused if there's a file there already, unless `overwrite`.
    save_as => SaveAs(SaveAsArgs) -> SessionInfo;
    /// End a session. Refused while it has unsaved changes, unless `discard`.
    close => Close(CloseArgs) -> Closed;
    /// The open sessions.
    sessions => Sessions(NoArgs) -> SessionList;
    /// Import a KiCad board (`.kicad_pcb`) as a new session, with the rules of
    /// the `.kicad_pro` and `.kicad_dru` beside it. Its footprints go in the
    /// drawing; the parts library isn't written.
    import_kicad_board => ImportKicadBoard(OpenArgs) -> Opened;
    /// The drawing's pages, parts and board: its outline and cut-outs, size,
    /// layers, and copper counts.
    info => Info(Target) -> Info;
    /// The parts on the schematic, with where each is placed on the board.
    parts => Parts(Target) -> PartList;
    /// The nets, with how many pins each joins.
    nets => Nets(Target) -> NetList;
    /// One net: its pins, its class, and its track width and clearance.
    net => Net(NetArgs) -> NetInfo;
    /// The board's connections still to route, and how routable it looks.
    connections => Connections(Target) -> ConnectionList;
    /// The board's tracks and vias with their nets, its drafts and
    /// its text: what `delete` takes, by id.
    copper => Copper(CopperArgs) -> CopperList;
    /// The pin and gate swaps that would leave the board's connections crossing
    /// less or shorter, and the whole board better once routed again, best
    /// first, for `swap_pins`. Each is tried on a copy of the board, so it can
    /// take some seconds; `checked` says how many it got through.
    swaps => Swaps(Target) -> SwapList;
    /// The drawing in its readable text form.
    text_form => TextForm(Target) -> TextForm;
    /// What changed between another drawing file and this one: parts and nets.
    diff => Diff(DiffArgs) -> DiffReport;
    /// Design Check: every problem, worst first, with why it matters and its
    /// fix. DFM's problems are among them.
    check => Check(Target) -> CheckReport;
    /// The board's rough cost and making time, and with more or fewer layers.
    costs => Costs(Target) -> Costs;
    /// Export the drawing: manufacturing files, a PDF, an SVG page, the BOM,
    /// the netlist or the board in STEP. Written into the folder `to` (under the server's
    /// folders), or given back in the reply.
    export => Export(ExportArgs) -> Exported;
    /// Route the board's connections, as the app's Route button does: every
    /// engine, every way, all of them or those of some nets and parts. It runs
    /// as a job and the reply comes at once, with the job's id: follow it with
    /// `job_wait` or `job_status`, then see `candidates` and `lay` one. A
    /// session has one job at a time; the last one's ways go when another
    /// starts.
    route => Route(RouteArgs) -> JobStatus;
    /// Improve the board, as the app's Improve button does: route what's open,
    /// then swap pins and lay routes again, over and over, keeping what makes
    /// the whole board better. Only copper the router laid is taken up; parts
    /// never move. It runs as a job, as `route` does: follow it with `job_wait`
    /// or `job_status`, whose `improved` has the best board so far beside the
    /// one it was given, and put that on with `lay`, even from a job stopped
    /// early. A large board takes many minutes; `effort: "thorough"` tries
    /// harder, for longer.
    improve => Improve(ImproveArgs) -> JobStatus;
    /// How far a routing job has got.
    job_status => JobStatus(JobArgs) -> JobStatus;
    /// Wait for a routing job to end, or for `timeout_s`. The reply is its
    /// status either way: still `running` when the time ran out, so call it
    /// again. Giving up the wait doesn't stop the job.
    job_wait => JobWait(JobWaitArgs) -> JobStatus;
    /// Stop a routing job, keeping the ways found so far. A job not running is
    /// left as it is.
    job_stop => JobStop(JobArgs) -> JobStatus;
    /// Carry on a stopped (or failed) routing job. A way stopped partway is
    /// tried again from its start; Improve carries on from its best board. A job running or done is left as it is.
    /// Refused once the drawing has changed.
    job_resume => JobResume(JobArgs) -> JobStatus;
    /// The ways a routing job has found, best first, with their figures, and
    /// why one of them left connections unrouted. For `route`'s jobs only.
    candidates => Candidates(CandidatesArgs) -> CandidateList;
    /// Lay one of the ways a routing job found on the board, the best unless
    /// told which: every connection it routed, as one undo step. Of an
    /// `improve` job, put its best board on: its routes, and its pin swaps on
    /// the schematic. Refused once the drawing has changed since the job began.
    lay => Lay(LayArgs) -> Laid;
    /// Move parts on the board, to a place or by a distance. The laid routes
    /// they carry are laid again; the reply's `board.left` has any that
    /// couldn't be, their copper still in its old place. A locked part is
    /// refused.
    move_part => MovePart(MovePartArgs) -> Edited;
    /// Turn parts on the board, each about its own origin, by an angle (a
    /// quarter turn unless told) or to one, in degrees anticlockwise. Their
    /// laid routes follow as for `move_part`, and a locked part is refused.
    rotate_part => RotatePart(RotatePartArgs) -> Edited;
    /// Put parts on the board's other side, or on the side given. A route on
    /// a flipped part's pads stays on its own layers, so it usually has to be
    /// routed again: see `board.left` and `board.opened` in the reply.
    flip_part => FlipPart(FlipPartArgs) -> Edited;
    /// Set a field of parts: their reference, value, footprint and so on, or
    /// one of their own. Every unit of a part takes it, and a footprint
    /// changes on the board too.
    set_field => SetField(SetFieldArgs) -> Edited;
    /// Set or clear a property of a named net (its class, current, voltage,
    /// priority, pair, lengths, track width or clearance), or a net class's
    /// track width or clearance.
    set_net_property => SetNetProperty(SetNetPropertyArgs) -> Edited;
    /// Delete tracks, vias, drafts and text, by the ids `copper` gives, and
    /// cut-outs, by the ids `info` gives. A part leaves the board only with the
    /// schematic's part.
    delete => Delete(DeleteArgs) -> DeletedItems;
    /// Give the board another outline, by its corners. Parts, copper and
    /// cut-outs stay where they are; the notes say what's now off the board.
    /// Refused if it would cross or touch itself.
    set_outline => SetOutline(SetOutlineArgs) -> Edited;
    /// Cut a hole in the board: a circle, a slot, or any shape by its corners.
    /// Routes and pours keep the fab's edge gap from it, and copper already
    /// there stays, to be routed again. `check` says if it crosses the outline
    /// or another hole, or is too narrow to mill.
    add_cutout => AddCutout(AddCutoutArgs) -> AddedCutout;
    /// Change a cut-out's shape, its name, or both. To take one away, use
    /// `delete`.
    set_cutout => SetCutout(SetCutoutArgs) -> Edited;
    /// Take the board's edge from a mechanical drawing, a text DXF: its largest
    /// loop is the outline and those inside it are cut-outs, in place of all the
    /// board had. Its lower left goes where the old outline's was. Refused,
    /// saying what there is to choose from, when the file leaves the layer or
    /// the units open. The notes say what was left out and what's now off the
    /// board.
    import_outline => ImportOutline(ImportOutlineArgs) -> Edited;
    /// Draw a track on one layer through the points given, on the net of the
    /// copper it starts (or ends) on. It goes exactly there: it's refused where
    /// it would come too close to another net's copper. Drawn between two points
    /// of one track, it takes that stretch's place.
    add_track => AddTrack(AddTrackArgs) -> AddedTrack;
    /// Remove the tracks and vias of some nets, trim dead copper from the
    /// whole board, or both.
    remove_copper => RemoveCopper(RemoveCopperArgs) -> RemovedCopper;
    /// Make a swap that `swaps` suggests, on the schematic, deleting the copper
    /// that goes with it, and with `lay` putting on the routes it was checked
    /// with. Refused once the board no longer suggests it.
    swap_pins => SwapPins(SwapPinsArgs) -> SwapMade;
    /// Number the parts: those with no number, or every part afresh.
    annotate => Annotate(AnnotateArgs) -> Annotated;
    /// Apply the fix of a problem `check` found, by its `fix_key`. Refused once
    /// the problem's fix is another one. The fix `Annotate` numbers every part
    /// with no number, not just the one the problem is about.
    apply_fix => ApplyFix(ApplyFixArgs) -> Edited;
    /// Undo the last change to a session's drawing.
    undo => Undo(StepArgs) -> HistoryInfo;
    /// Redo the change last undone.
    redo => Redo(StepArgs) -> HistoryInfo;
    /// How many steps a session can undo and redo.
    history => History(SessionArgs) -> HistoryInfo;
}

/// No arguments.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoArgs {}

/// A file to read.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenArgs {
    /// Under the server's folders; a relative path starts at the first.
    pub path: String,
}

/// Saving a session.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveArgs {
    pub session: String,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
    /// Replace the file whatever is in it now. Without it, a file changed
    /// since the session last read or saved it is a `conflict`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub overwrite: bool,
}

/// Saving a session to a new file.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveAsArgs {
    pub session: String,
    /// The new file, under the server's folders.
    pub path: String,
    /// Write the readable text form instead of the compressed one. Default:
    /// the form it was read in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<bool>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
    /// Replace the file whatever is in it now. Without it, a file that's
    /// there already is a `conflict`, but for the session's own, unchanged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub overwrite: bool,
}

/// Ending a session.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CloseArgs {
    pub session: String,
    /// End it even with unsaved changes, which are lost.
    #[serde(default)]
    pub discard: bool,
}

/// The drawing a reading command is about: an open session, or a file
/// opened for this call only. Give one of them.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Target {
    /// An open session's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// A drawing under the server's folders, opened for this call only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// One net.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The net's name, as `nets` gives it.
    pub name: String,
}

/// What to compare the drawing with.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiffArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The older drawing, a file under the server's folders.
    pub against: String,
}

/// What to export, and where.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub kind: ExportKind,
    /// A folder under the server's folders to write the files into. Without
    /// it the files come back in the reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// What the files are named after: a plain name, with no folder.
    /// Default: the drawing's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// With `to`: replace files that are there already. Without it, one
    /// that's there is a `conflict`, and nothing is written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub overwrite: bool,
    /// For `svg`: the page, counting from 0. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<usize>,
    /// For `manufacturing`: only the files with these names. Default: all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
}

/// The kinds of export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportKind {
    /// The board's Gerbers, drill files, positions and BOM CSVs and
    /// fabrication notes, as Export Manufacturing Files writes them.
    Manufacturing,
    /// Every sheet, one to a page.
    Pdf,
    /// One sheet (`page`).
    Svg,
    /// The bill of materials, as CSV.
    Bom,
    /// The netlist, in KiCad's form.
    Netlist,
    /// The bare board as a solid, for a mechanical CAD: its outline,
    /// cut-outs, pads' holes and thickness, without vias or parts.
    Step,
    /// The board as a KiCad one, for KiCad 9 or later: a `.kicad_pcb`, and a
    /// `.kicad_pro` with its rules, to keep beside it.
    KicadBoard,
}

/// What to route.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RouteArgs {
    pub session: String,
    /// Only these nets' connections, by name as `nets` gives them. With
    /// `parts` too, a connection either names is routed. Default: all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nets: Option<Vec<String>>,
    /// Only connections with an end on these parts, by reference ("R1").
    /// Default: all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<Vec<String>>,
    /// The routing engines to try, by id ("topo", "maze"), in this order: the
    /// first wins a tie. Default: all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engines: Option<Vec<String>>,
    /// Push copper in the way aside when there's no other way.
    #[serde(default)]
    pub push_aside: bool,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// What to improve with.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImproveArgs {
    pub session: String,
    /// The routing engines to use, by id ("topo", "maze"): each change is
    /// tried with the first, and with the others when none helps. Default: all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engines: Option<Vec<String>>,
    /// How hard to try. Default: quick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<ImproveEffort>,
    /// End by laying routes again to run and turn together, for up to 1% more
    /// track and a few more bends. Never leaves more unrouted, broken or vias.
    /// Default: false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub neater: bool,
    /// About the most connections to route in all, trying changes. Default:
    /// as many as `route` takes for the whole board, and five times that when
    /// thorough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub steps: Option<u32>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// How hard `improve` tries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImproveEffort {
    /// Change one board a move at a time, until nothing helps.
    Quick,
    /// Route it afresh every way, change the best a move at a time if much is
    /// still open, and combine the best of the boards. Usually routes more, for several times
    /// the work.
    Thorough,
}

/// A routing job.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobArgs {
    /// The job's id, as `route` or `improve` gave it.
    pub job: String,
}

/// How long to wait when not told, seconds: well under the minute many
/// clients allow a call.
pub const WAIT_S: u32 = 30;

/// The most a call may wait, seconds.
pub const MOST_WAIT_S: u32 = 600;

/// Waiting for a routing job.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobWaitArgs {
    /// The job's id, as `route` or `improve` gave it.
    pub job: String,
    /// Seconds to wait at most, up to 600; 0 gives its status now. Default 30.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 600))]
    pub timeout_s: Option<u32>,
}

/// The ways a routing job found.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CandidatesArgs {
    /// The job's id, as `route` gave it.
    pub job: String,
    /// The way to give the unrouted connections of. Default: the best.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub way: Option<usize>,
}

/// Laying a way.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayArgs {
    /// The job's id, as `route` or `improve` gave it.
    pub job: String,
    /// The way, as `candidates` numbers them. Default: the best. An `improve`
    /// job has only its best, so takes none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub way: Option<usize>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// A step back or forward.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepArgs {
    pub session: String,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// An open session.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionArgs {
    pub session: String,
}
