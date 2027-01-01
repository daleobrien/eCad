//! eCad core: the schematic model, geometry, netlist and file formats.
//!
//! This crate is UI-agnostic: it holds everything that does not need a window,
//! so it can be unit-tested and reused by the GPUI app and the server.

pub mod annotate;
pub mod arc_path;
pub mod arrange;
pub mod auto_place;
pub mod band;
pub mod blocks;
pub mod board;
pub mod board_copper;
pub mod board_text;
pub mod bom;
pub mod bus;
pub mod calc;
pub mod checks;
mod clearance;
pub mod clip;
pub mod connections;
pub mod copper_edit;
pub mod copper_index;
pub mod corners;
pub mod cost;
pub mod courtyard;
pub(crate) mod cutout;
pub mod dc;
pub mod derived;
pub mod design_check;
pub mod dfm;
pub mod diff;
pub mod disk;
pub mod document;
pub mod draft;
pub mod draft_edit;
pub mod draw_track;
pub mod engine;
pub mod examples;
pub mod expand;
mod fab;
pub mod fast_hash;
pub mod file_mark;
mod findings;
mod fnv;
pub mod follow;
pub mod footprint;
pub mod footprint_check;
pub mod footprints;
pub mod fsutil;
pub mod geometry;
pub mod gerber;
pub mod grouping;
pub mod gzip;
pub mod history;
pub mod hops;
pub mod interface;
pub mod keepout;
pub mod kicad;
pub mod knowledge;
pub mod label_place;
pub mod laid;
mod laid_route;
pub mod layer_view;
pub mod lengths;
pub mod line_style;
pub mod model;
pub mod neat;
pub mod net_highlight;
pub mod net_props;
pub mod net_tints;
pub(crate) mod net_trade;
pub mod netlist;
pub mod no_connect;
pub mod nudges;
pub(crate) mod outlines;
mod own_pad;
pub(crate) mod pad_polygon;
pub mod part_change;
pub mod part_edit;
pub mod part_library;
pub mod part_search;
pub mod part_store;
pub mod path_tidy;
pub mod pdf;
pub mod pin_net;
pub mod pin_table;
pub mod placement_edit;
pub mod plot;
pub mod pour;
mod poured;
pub mod primitive;
pub mod rails;
pub mod random;
pub mod reference_spot;
pub mod replace;
pub mod request;
pub mod return_path;
pub mod route;
pub mod rules;
pub mod segment_drag;
pub mod shape_edit;
pub mod shove;
mod silk;
mod square_entry;
pub mod starter_library;
pub mod suggest;
pub mod svg;
pub(crate) mod swap_rip;
pub mod swaps;
pub mod teardrop;
#[cfg(test)]
mod test_copper;
pub mod text_form;
pub mod text_layout;
pub mod threads;
pub mod tidy_sheet;
pub mod topo;
pub mod track_edit;
pub mod track_electrical;
mod track_style;
pub mod tracktidy;
pub mod trim;
pub mod tune;
pub mod tuning;
pub mod units;
pub mod variants;
pub(crate) mod wedge;
pub mod wire_route;
pub mod wiretidy;
pub mod zip;

pub use board::{Board, BoardPlacement, CopperLayer, Track, Via, Zone};
pub use board_copper::{BoardCopper, PadSite, Problem, RatsnestLine};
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
