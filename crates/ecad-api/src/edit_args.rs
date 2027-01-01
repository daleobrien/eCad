//! The edits' arguments. Every edit takes a session and, to be sure nothing
//! changed since it was read, the revision it was read at. Lengths and
//! places are board millimetres, angles degrees anticlockwise.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The board's copper, drafts and text.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CopperArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Only the tracks and vias on these nets, by name. Default: all, and
    /// the drafts and text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nets: Option<Vec<String>>,
}

/// Moving parts on the board.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MovePartArgs {
    pub session: String,
    /// The parts, each with where it goes.
    pub parts: Vec<PartMove>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// Where one part goes: give one of `to` and `by`.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartMove {
    /// Its reference ("R1", or a unit's, "U2B") or id.
    pub part: String,
    /// The place its footprint's origin goes to, `[x, y]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<[f64; 2]>,
    /// How far to move it, `[x, y]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<[f64; 2]>,
}

/// Turning parts on the board, each about its own origin.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RotatePartArgs {
    pub session: String,
    /// The parts, by reference ("R1") or id.
    pub parts: Vec<String>,
    /// How far to turn them. Default 90, when `to_degrees` isn't given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub degrees: Option<f64>,
    /// The rotation to give them, instead of `degrees`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_degrees: Option<f64>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// A side of the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Top,
    Bottom,
}

/// Putting parts on the board's other side.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlipPartArgs {
    pub session: String,
    /// The parts, by reference ("R1") or id.
    pub parts: Vec<String>,
    /// The side to put them on. Default: the other side, for each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// The details every part has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartField {
    /// Prefix and number together: "R12", or "R?" for no number.
    Reference,
    Prefix,
    Name,
    Value,
    /// Changed on the board too.
    Footprint,
    Manufacturer,
    Description,
    Datasheet,
}

/// Setting a field of parts: give one of `field` and `own_field`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetFieldArgs {
    pub session: String,
    /// The parts, by reference ("R1") or id. `reference` takes one.
    pub parts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<PartField>,
    /// A field of the part's own, by name ("Tolerance"): added if it's new,
    /// removed when `value` is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_field: Option<String>,
    pub value: String,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// What can be set on a net. A net class has the last three only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NetProperty {
    /// A built-in class (Signal, Power, Ground, Clock, High-speed) or one of
    /// the drawing's own.
    Class,
    /// The most current it carries, amps.
    Current,
    /// The most voltage on it, volts.
    Voltage,
    /// "low", "normal" or "first": how soon it's routed.
    Priority,
    /// The other net of its differential pair.
    PairWith,
    /// The gap between the pair's two nets.
    PairGap,
    /// The longest its routing may be.
    MaxLength,
    /// The shortest its routing should be.
    MinLength,
    TrackWidth,
    Clearance,
    /// "yes" or "no": whether its tracks may be narrow at a pad too tight
    /// for their width.
    NarrowEnds,
}

/// A number, or text: a name, or an amount with its unit ("500 mA").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PropertyValue {
    Number(f64),
    Text(String),
}

/// Setting a property of a net or a net class: give one of `net` and
/// `class`, and one of `value` and `clear`.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetNetPropertyArgs {
    pub session: String,
    /// A named net, as `nets` gives it. A made-up name ("N1") can change, so
    /// it's refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    /// A net class, for its `track_width`, `clearance` or `narrow_ends`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    pub property: NetProperty,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<PropertyValue>,
    /// Unset it instead, back to what's worked out.
    #[serde(default)]
    pub clear: bool,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// Deleting tracks, vias, drafts and text.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteArgs {
    pub session: String,
    /// Their ids, as `copper` gives them, or `info` for cut-outs.
    pub ids: Vec<String>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// Drawing a track.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddTrackArgs {
    pub session: String,
    /// "top", "bottom", or an inner layer from the top: "inner1".
    pub layer: String,
    /// Its corners, `[x, y]` each, end to end: two or more.
    pub points: Vec<[f64; 2]>,
    /// Default: its net's width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// Removing copper: give `nets`, `trim`, or both.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveCopperArgs {
    pub session: String,
    /// The nets whose tracks and vias go, by name.
    #[serde(default)]
    pub nets: Vec<String>,
    /// Then trim dead copper from the whole board, other nets' too: stubs,
    /// tracks and vias joining nothing, and vias doing the same job.
    #[serde(default)]
    pub trim: bool,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// Making a suggested swap.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwapPinsArgs {
    pub session: String,
    /// The swap's `key`, as `swaps` gives it.
    pub key: String,
    /// Lay the routes the swap was checked with too, in the same undo step,
    /// giving the better board `swaps` found. Without it, what the swap opens
    /// is left to route.
    #[serde(default)]
    pub lay: bool,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// How parts are numbered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Numbering {
    /// Only parts with no number ("R?") get one, the lowest free.
    #[default]
    FillGaps,
    /// Every part is numbered afresh, by sheet and place.
    Renumber,
}

/// Numbering the parts.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnnotateArgs {
    pub session: String,
    /// Default: `fill_gaps`.
    #[serde(default)]
    pub mode: Numbering,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// Applying a problem's fix.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyFixArgs {
    pub session: String,
    /// The problem's `fix_key`, as `check` gives it.
    pub fix_key: String,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// Giving the board another outline.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetOutlineArgs {
    pub session: String,
    /// Its corners in order, either way round: `[x, y]`, or `[x, y, bend]`
    /// where the side on to the next is an arc, as `info` gives them.
    #[schemars(inner(length(min = 2, max = 3)))]
    pub corners: Vec<Vec<f64>>,
    /// Round every corner between straight sides by this radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<f64>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// A hole's shape.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum HoleShape {
    Circle {
        /// Its middle, `[x, y]`.
        at: [f64; 2],
        diameter: f64,
    },
    /// What a cutter going from one point to another takes out: `width` across
    /// with round ends, half of that past each point.
    Slot {
        from: [f64; 2],
        to: [f64; 2],
        width: f64,
    },
    Corners {
        /// As `set_outline`'s.
        #[schemars(inner(length(min = 2, max = 3)))]
        corners: Vec<Vec<f64>>,
        /// Round every corner between straight sides by this radius.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        round: Option<f64>,
    },
}

/// Cutting a hole in the board.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddCutoutArgs {
    pub session: String,
    pub shape: HoleShape,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// Changing a cut-out: give `shape`, `name`, or both.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetCutoutArgs {
    pub session: String,
    /// The cut-out's id, as `info` gives it.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<HoleShape>,
    /// Empty for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}

/// What a DXF's numbers are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DxfUnits {
    Millimetres,
    Inches,
}

/// Taking the board's edge from a DXF.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportOutlineArgs {
    pub session: String,
    /// The DXF, under the server's folders.
    pub path: String,
    /// The layer the edge is on, or "*" for every layer together. Needed only
    /// when more than one could be it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// Default: what the file says. Needed when it doesn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<DxfUnits>,
    /// Refused if the drawing has moved on from this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
}
