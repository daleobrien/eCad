//! The first layer: what knows nothing of drawings. Geometry, text, files,
//! threads and the like. It uses no other layer.

pub mod arrange;
pub mod board_shape;
pub(crate) mod cutout;
pub mod disk;
pub mod fast_hash;
pub mod file_mark;
pub(crate) mod fnv;
pub mod fsutil;
pub mod geometry;
pub mod gzip;
pub mod line_style;
pub(crate) mod outlines;
pub(crate) mod pad_polygon;
pub mod path_tidy;
pub mod random;
pub mod text_form;
pub mod text_layout;
pub mod threads;
pub mod tuning;
pub mod zip;
