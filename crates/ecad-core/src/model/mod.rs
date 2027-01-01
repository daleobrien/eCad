//! The drawing model.
//!
//! The Swift app kept `NSBezierPath` subclasses inside part objects; here
//! everything is plain data so that saving, undo and copy/paste come for free.
//!
//! This is the new file format: struct field names are snake_case and enum
//! values keep their original CamelCase spellings, which is what
//! `Tools/ecad_convert.py` writes.
//!
//! - `color` — [`RGBA`]
//! - `item` — [`Primitive`] and its kinds and styles
//! - `part` — [`Part`], [`PartInfo`], [`Unit`], [`UnitDrawing`] and
//!   [`LibraryLink`]; `units` — the physical parts made of placed units
//! - `fact` — what a part's datasheet says, kept in the part
//! - `block` — [`Block`]s and the parts of their placed copies
//! - `drawing` — [`Page`], [`Drawing`] and the saved view
//! - `net_colours` — [`NetColours`], whether nets are drawn in colours
//! - `swapped` — [`Swapped`], a pin or gate swap to look over

mod block;
mod color;
mod drawing;
pub(crate) mod fact;
mod item;
mod net_colours;
mod pages;
mod part;
mod swapped;
mod waivers;

pub use self::block::{Block, BlockChoice, BlockLayout, BlockMember, BlockSetting};
pub use self::color::RGBA;
pub use self::drawing::{
    number_parts, BoardShow, Cards, Drawing, InspectorTab, LibraryList, Page, PageView, PourShade,
    SheetSize, Size, TitleBlock, ViewState,
};
pub use self::item::{LabelField, NetStyle, PinType, Primitive, PrimitiveKind};
pub use self::net_colours::NetColours;
pub use self::part::{
    unit_letter, ExplodedPart, LibraryLink, Part, PartField, PartInfo, Port, PortPin, Unit,
    UnitDrawing,
};
pub use self::swapped::Swapped;
pub use self::waivers::Waiver;

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::board::Board;
use crate::geometry::Pt;
use crate::line_style::LineStyle;
use crate::primitive::Transform;

/// Fields a newer eCad wrote that this one doesn't know, by name, kept with
/// the data they came in so saving writes them back (see
/// [`crate::document`]). Empty for anything this app made.
pub type Extra = std::collections::BTreeMap<String, serde_json::Value>;
