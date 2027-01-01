//! eCad core: the schematic model, geometry, netlist and file formats.
//!
//! This crate is UI-agnostic: it holds everything that does not need a window,
//! so it can be unit-tested and reused by the GPUI app and the server.
//!
//! Its modules are in a folder for each layer: `base`, `data`, `reading`,
//! `finish`, `routing`, `checking`, `jobs`. One uses its own layer and those
//! before it, never those after (`tests/it/layers.rs` holds it to that). The
//! folders only say where a module is: it's used as `crate::geometry`, not
//! `crate::base::geometry`.
//!
//! The schematic stages of `docs/roadmap.md` go by other names here: S6 blocks
//! (`blocks`, `model/block.rs`) and `variants`; S8 the text form of a file
//! (`text_form`); S9 live values (`dc`). Datasheet facts are `knowledge`, and
//! ports `interface`.

mod base;
mod checking;
mod data;
mod finish;
mod jobs;
mod reading;
mod routing;

pub use base::*;
pub use checking::*;
pub use data::*;
pub use finish::*;
pub use jobs::*;
pub use reading::*;
pub use routing::*;

pub use board::{Board, BoardPlacement, CopperLayer, Track, Via, Zone};
pub use board_copper::{BoardCopper, PadSite, Problem, RatsnestLine};
pub use board_edge::{Corner, Cutout};
pub use board_shape::BoardShape;
pub use bom::{Bom, BomRow};
pub use design_check::{DesignCheck, DesignIssue, Severity};
pub use footprint::{
    Footprint, FootprintAttributes, FootprintGraphic, FootprintLayer, FootprintText,
    FootprintTextKind, Pad, PadShape,
};
pub use geometry::{Geometry, Pt, Rect};
pub use grouping::{explode, group};
pub use keepout::Keepout;
pub use layer_view::{BoardLayer, LayerGroup, LayerMode, LayerView};
pub use line_style::LineStyle;
pub use model::{
    number_parts, unit_letter, Drawing, ExplodedPart, Extra, InspectorTab, LabelField, LibraryLink,
    LibraryList, NetStyle, Page, PageView, Part, PartField, PartInfo, PinType, Primitive,
    PrimitiveKind, SheetSize, Size, TitleBlock, Unit, UnitDrawing, ViewState, Waiver, RGBA,
};
pub use netlist::{ItemRef, Net, Netlist};
pub use pdf::Pdf;
pub use primitive::{Extent, Transform};
pub use svg::Svg;

/// Grid pitch in sheet units (one unit is a millimetre).
pub const GRID_PITCH: f64 = 10.0;
