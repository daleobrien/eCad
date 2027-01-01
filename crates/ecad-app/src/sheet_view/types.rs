//! Shared interaction, editing and library types for the sheet view.

use super::arrange_panel::ArrangeValue;
use crate::render::TitleCell;
use crate::text_edit::TextEdit;
use ecad_core::board_text::BoardTextField;
use ecad_core::copper_edit::CopperField;
use ecad_core::draft_edit::DraftField;
use ecad_core::edge_edit::{EdgeField, EdgeId};
pub(crate) use ecad_core::part_edit::InspectorField;
use ecad_core::shape_edit::ShapeField;
use ecad_core::{Pt, TitleBlock};
use std::collections::HashSet;
use uuid::Uuid;

/// A palette being dragged (see `palette_view.rs`). Points are window
/// pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PaletteDrag {
    /// The docked panel's title row, torn off once the pointer leaves the
    /// panel; `grab` is the pointer's offset in the title row.
    TearOff {
        activity: crate::activity::Activity,
        grab: (f32, f32),
    },
    /// A floating palette's header; `grab` as above.
    Move {
        activity: crate::activity::Activity,
        grab: (f32, f32),
    },
    /// A palette's resize corner, from `start` with the size it had then.
    Resize {
        activity: crate::activity::Activity,
        start: (f32, f32),
        size: (f32, f32),
    },
}

pub(crate) enum Drag {
    Idle,
    /// A wire being dragged out of the pin end at `from`, laid round the
    /// parts in the way (`SheetView::pin_wire_to`) as far as `way` goes.
    PinWire {
        from: Pt,
        way: Vec<Pt>,
    },
    /// One segment of a lone selected wire (see [`ecad_core::segment_drag`]).
    Segment {
        segment: Box<ecad_core::segment_drag::SegmentDrag>,
        origin: Pt,
        recorded: bool,
    },
    Move {
        start: Pt,
        reference: Pt,
        applied: Pt,
        recorded: bool,
    },
    Control {
        part: Uuid,
        index: usize,
        recorded: bool,
    },
    /// One of a part's field labels (reference, value…), moved on its own.
    Label {
        part: Uuid,
        item: usize,
        /// Where the drag began, and where the label was then.
        start: Pt,
        origin: Pt,
        recorded: bool,
    },
    Band {
        origin: Pt,
        current: Pt,
        base: HashSet<Uuid>,
    },
    Pan {
        start: (f32, f32),
        ox: f32,
        oy: f32,
    },
}

/// What the pointer is doing on the PCB.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum BoardDrag {
    Idle,
    /// A route the new router laid, dragged from `grab` to `at` to pass
    /// there.
    Nudge {
        route: Uuid,
        grab: Pt,
        at: Pt,
    },
    Move {
        start: Pt,
        reference: Pt,
        applied: Pt,
        recorded: bool,
        pitch: f64,
    },
    /// Turning footprint `id` by its handle, pressed at `grab` when the
    /// footprint was at `from` (radians) and now at `at` (`turn_drag.rs`).
    Turn {
        id: Uuid,
        grab: Pt,
        from: f64,
        at: Pt,
        recorded: bool,
    },
    /// Moving corner `index` of the board's outline or a hole's.
    Corner {
        edge: EdgeId,
        index: usize,
        recorded: bool,
        pitch: f64,
    },
    /// Dragging the handle in the middle of side `side`, pressed at `grab`:
    /// once it's moved there's a corner there, and it's that, or an arc
    /// bends.
    EdgeMiddle {
        edge: EdgeId,
        side: usize,
        grab: Pt,
        pitch: f64,
    },
    /// Bending side `side`, an arc, by the handle in its middle.
    EdgeBend {
        edge: EdgeId,
        side: usize,
        recorded: bool,
        pitch: f64,
    },
    /// Moving the whole of a hole, `applied` so far from where it was
    /// pressed, at `start`.
    Edge {
        edge: EdgeId,
        start: Pt,
        applied: Pt,
        recorded: bool,
        pitch: f64,
    },
    Band {
        origin: Pt,
        current: Pt,
    },
    AreaMove {
        start: Pt,
        origin: Pt,
        recorded: bool,
    },
    /// Sliding piece `index` of track `id` across, from where it was
    /// (`BoardView::track_drag_from`).
    TrackPiece {
        id: Uuid,
        index: usize,
        start: Pt,
        recorded: bool,
        pitch: f64,
    },
    /// Moving corner `index` of track `id`.
    TrackCorner {
        id: Uuid,
        index: usize,
        recorded: bool,
        pitch: f64,
    },
    /// Moving via `id` from `from`, pressed at `start`, with the track ends
    /// on it (`BoardView::via_drag_ends`).
    Via {
        id: Uuid,
        start: Pt,
        from: Pt,
        recorded: bool,
        pitch: f64,
    },
    /// Moving corner `index` of pour `zone`'s outline.
    PourCorner {
        zone: Uuid,
        index: usize,
        recorded: bool,
        pitch: f64,
    },
}

/// One straight piece of a track, picked by clicking a selected track: the
/// track, which piece, and where on it the click was.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct TrackPiece {
    pub id: Uuid,
    pub index: usize,
    pub at: Pt,
}

/// A title-block field that can be edited in the panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum TitleField {
    Title,
    Revision,
    Date,
    Author,
    Company,
}

impl TitleField {
    pub(super) const ALL: [TitleField; 5] = [
        TitleField::Title,
        TitleField::Revision,
        TitleField::Date,
        TitleField::Author,
        TitleField::Company,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            TitleField::Title => "Title",
            TitleField::Revision => "Revision",
            TitleField::Date => "Date",
            TitleField::Author => "Author",
            TitleField::Company => "Company",
        }
    }

    pub(super) fn value(self, block: &TitleBlock) -> &str {
        match self {
            TitleField::Title => &block.title,
            TitleField::Revision => &block.revision,
            TitleField::Date => &block.date,
            TitleField::Author => &block.author,
            TitleField::Company => &block.company,
        }
    }

    pub(super) fn set(self, block: &mut TitleBlock, value: String) {
        let slot = match self {
            TitleField::Title => &mut block.title,
            TitleField::Revision => &mut block.revision,
            TitleField::Date => &mut block.date,
            TitleField::Author => &mut block.author,
            TitleField::Company => &mut block.company,
        };
        *slot = value;
    }

    /// The title-block cell this field is drawn in.
    pub(super) fn cell(self) -> TitleCell {
        match self {
            TitleField::Title => TitleCell::Title,
            TitleField::Revision => TitleCell::Revision,
            TitleField::Date => TitleCell::Date,
            TitleField::Author => TitleCell::Author,
            TitleField::Company => TitleCell::Company,
        }
    }
}

/// An editable board setting.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum BoardField {
    Scale,
    Width,
    Height,
}

impl BoardField {
    pub(super) fn label(self) -> &'static str {
        match self {
            BoardField::Scale => "Scale",
            BoardField::Width => "Width",
            BoardField::Height => "Height",
        }
    }

    /// What it is, for its tooltip.
    pub(super) fn help(self) -> &'static str {
        match self {
            BoardField::Scale => {
                "How many times its real size the board is drawn on the sheet. It's made the same size."
            }
            BoardField::Width => "How wide the board is, in millimetres.",
            BoardField::Height => "How high the board is, in millimetres.",
        }
    }
}

/// An editable placement setting.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum PlacementField {
    Rotation,
    X,
    Y,
}

impl PlacementField {
    pub(super) fn label(self) -> &'static str {
        match self {
            PlacementField::Rotation => "Rotation",
            PlacementField::X => "X",
            PlacementField::Y => "Y",
        }
    }
}

/// What the in-place editor is editing.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum EditTarget {
    Item {
        part: Uuid,
        item: usize,
    },
    Field {
        part: Uuid,
        field: InspectorField,
    },
    /// A field of all the selected parts at once.
    PartsField(InspectorField),
    /// A setting of all the selected footprints on the PCB at once.
    PlacementsField(PlacementField),
    /// One of Arrange's numbers, for the schematic or the PCB (`board`).
    Arrange {
        board: bool,
        value: ArrangeValue,
    },
    TitleField(TitleField),
    /// Where a part is across, or up (`y`), in its details.
    PartLocation {
        part: Uuid,
        y: bool,
    },
    BoardField(BoardField),
    PlacementField {
        id: Uuid,
        field: PlacementField,
    },
    /// A number of a via or track, in the PCB details.
    CopperField {
        id: Uuid,
        field: CopperField,
    },
    /// A number of a footprint draft (a loose pad or drawing).
    DraftField {
        id: Uuid,
        field: DraftField,
    },
    /// A value of the user's own text on the board.
    BoardText {
        id: Uuid,
        field: BoardTextField,
    },
    Shape {
        part: Uuid,
        field: ShapeField,
    },
    PinNumber {
        part: Uuid,
        item: usize,
    },
    /// Lines of what part `part`'s datasheet says, typed or pasted into its
    /// Datasheet card.
    Facts {
        part: Uuid,
    },
    Find,
    /// The name of a sheet, typed into its tab.
    PageName(usize),
    /// A text of Find and Replace, in its card.
    Replace(ReplaceText),
    /// The name of the net through wire or label `part`, in its net card.
    NetName {
        part: Uuid,
    },
    /// A value of the net through wire or label `part`, in its net card.
    NetValue {
        part: Uuid,
        field: NetField,
    },
    /// A net's track width (or, with `gap`, clearance) set by hand, in row
    /// `row` of the Rules card's net table.
    RuleNet {
        row: usize,
        gap: bool,
    },
    /// A class's value in row `row` of the Rules card (the built-in classes,
    /// then the drawing's own).
    RuleClass {
        row: usize,
        field: ClassField,
    },
    /// One of a Custom fab's minimums.
    FabLimit(FabField),
    /// What part `part` draws (or, with `gives`, can supply), in its
    /// Parameters.
    Supply {
        part: Uuid,
        gives: bool,
    },
    /// The name (or, with `value`, the value) of field `index` of part
    /// `part`, in its Parameters.
    PartField {
        part: Uuid,
        index: usize,
        value: bool,
    },
    /// What power pin `item` of part `part` draws, in its Pins list.
    PinCurrent {
        part: Uuid,
        item: usize,
    },
    /// Why a Design Check problem is fine, waiving it (which problem is
    /// `SheetView::waiving`).
    Waiver,
    /// The chosen variant's name, in the sheet's Variants card.
    VariantName,
    /// Physical part `group`'s value in the chosen variant, in its Variant
    /// card.
    VariantValue {
        group: Uuid,
    },
    /// The name of setting `setting` of block `block`, in its Block card.
    BlockSetting {
        block: Uuid,
        setting: usize,
    },
    /// A name to save copy `copy`'s values under as a choice of setting
    /// `setting` of block `block`, in its Block card.
    BlockChoice {
        block: Uuid,
        copy: Uuid,
        setting: usize,
    },
    /// A value of pour `zone`, in its card in the Pours activity.
    Pour {
        zone: Uuid,
        field: PourField,
    },
    /// A keep-out's name, in its card.
    KeepoutName(Uuid),
    /// A cut-out's name, in its card.
    CutoutName(Uuid),
    /// A number of the board's outline or a cut-out, in its card.
    Edge {
        edge: EdgeId,
        field: EdgeField,
    },
    /// The net name for pin `item` of `part`, typed at its end on the sheet.
    PinNet {
        part: Uuid,
        item: usize,
    },
}

/// A class's values in the Rules card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClassField {
    Name,
    Track,
    Gap,
}

/// A pour's values, typed into its card in the Pours activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PourField {
    Net,
    Priority,
    Gap,
    Spoke,
    Neck,
}

impl PourField {
    /// Its box's element id.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Net => "pour-net",
            Self::Priority => "pour-priority",
            Self::Gap => "pour-gap",
            Self::Spoke => "pour-spoke",
            Self::Neck => "pour-neck",
        }
    }

    /// Its name and what it is, for its tooltip.
    pub(crate) fn help(self) -> (&'static str, &'static str) {
        match self {
            Self::Net => ("Net", "The net this pour joins."),
            Self::Priority => (
                "Priority",
                "Where pours overlap, the higher fills first. Empty goes by the net's kind: \
                 signals, then power, then ground.",
            ),
            Self::Gap => (
                "Gap",
                "Room kept to other copper. Empty follows the nets' rules; a number only \
                 ever widens it.",
            ),
            Self::Spoke => (
                "Spokes",
                "How wide the four thermal spokes are that join its net's pads to it. \
                 They're never thinner than Min neck.",
            ),
            Self::Neck => (
                "Min neck",
                "The narrowest the fill may be: anything thinner is taken out, even where \
                 it joins two parts. Empty is the fab's narrowest track.",
            ),
        }
    }
}

/// A fab's minimums, typed into the Rules card for a Custom fab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FabField {
    Track,
    Gap,
    Drill,
    ViaDiameter,
    Ring,
    HoleGap,
    PadGap,
    ViaGap,
    HoleTrack,
    BareHole,
    PlatedHole,
    Edge,
}

/// The values typed into a net card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NetField {
    Current,
    Voltage,
    PairWith,
    /// The gap kept to the net it pairs with.
    PairGap,
    Length,
    /// The shortest its routing should be.
    MinLength,
    /// The track width, set by hand over the worked-out one.
    TrackWidth,
    /// The clearance, set by hand over the worked-out one.
    Clearance,
}

/// The two texts of Find and Replace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReplaceText {
    /// What to find.
    Find,
    /// What to put in its place.
    With,
}

/// The label or field currently being edited.
pub(crate) struct EditState {
    pub(super) target: EditTarget,
    pub(super) buffer: TextEdit,
}
