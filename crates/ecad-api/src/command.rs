//! The commands: one `enum Command`, tagged by name (`{"command": "open",
//! "path": "board.ecad"}`), a struct of arguments each, and a reply type
//! each. The list below is the one place a command is named: the enum, the
//! reply, and the spec's list ([`commands`]) are all made from it, so the
//! MCP tools, the HTTP routes and the OpenAPI document can't drift apart.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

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
    save => Save(SaveArgs) -> SessionInfo;
    /// Write a session's drawing to a new file, which it then saves to.
    save_as => SaveAs(SaveAsArgs) -> SessionInfo;
    /// End a session. Refused while it has unsaved changes, unless `discard`.
    close => Close(CloseArgs) -> Closed;
    /// The open sessions.
    sessions => Sessions(NoArgs) -> SessionList;
    /// Import a KiCad board (`.kicad_pcb`) as a new session, with the rules of
    /// the `.kicad_pro` and `.kicad_dru` beside it. Its footprints go in the
    /// drawing; the parts library isn't written.
    import_kicad_board => ImportKicadBoard(OpenArgs) -> Opened;
    /// The drawing's pages, parts and board: size, layers, and copper counts.
    info => Info(Target) -> Info;
    /// The parts on the schematic, with where each is placed on the board.
    parts => Parts(Target) -> PartList;
    /// The nets, with how many pins each joins.
    nets => Nets(Target) -> NetList;
    /// One net: its pins, its class, and its track width and clearance.
    net => Net(NetArgs) -> NetInfo;
    /// The board's connections still to route, and how routable it looks.
    connections => Connections(Target) -> ConnectionList;
    /// The drawing in its readable text form.
    text_form => TextForm(Target) -> TextForm;
    /// What changed between another drawing file and this one: parts and nets.
    diff => Diff(DiffArgs) -> DiffReport;
    /// Design Check: every problem, worst first, with why it matters and its
    /// fix. DFM's problems are among them.
    check => Check(Target) -> CheckReport;
    /// The board's rough cost and making time, and with more or fewer layers.
    costs => Costs(Target) -> Costs;
    /// Export the drawing: manufacturing files, a PDF, an SVG page, the BOM or
    /// the netlist. Written into the folder `to` (under the server's
    /// folders), or given back in the reply.
    export => Export(ExportArgs) -> Exported;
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
    /// What the files are named after. Default: the drawing's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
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
}
