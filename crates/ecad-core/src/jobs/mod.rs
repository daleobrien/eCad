//! The last layer: whole runs and tools, suggestions, and files in and out. It
//! uses all the others, and none of them uses it.

pub mod annotate;
pub mod auto_place;
pub mod blocks;
pub mod clip;
pub mod diff;
pub mod document;
pub mod dxf;
pub mod examples;
pub mod footprints;
pub mod gerber;
pub mod github_file;
pub mod history;
pub mod kicad;
pub mod nudges;
pub mod part_change;
pub mod part_library;
pub mod part_store;
pub mod pdf;
pub mod plot;
pub mod replace;
pub mod starter_library;
pub mod step;
pub mod suggest;
pub mod svg;
pub(crate) mod swap_rip;
pub mod swaps;
pub mod tidy_sheet;
