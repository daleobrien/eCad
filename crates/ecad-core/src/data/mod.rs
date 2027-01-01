//! The second layer: what's saved in a drawing, and simple questions and edits
//! of it. It uses [`base`](crate::base).
//!
//! A new via's size is [`Board::new_via`](crate::board::Board::new_via), by
//! the board's fab (`fab.rs`).

pub mod arc_path;
pub mod board;
pub mod board_edge;
pub mod board_text;
pub mod copper_edit;
pub mod draft;
pub mod draft_edit;
pub mod edge_curve;
pub mod edge_edit;
pub(crate) mod edge_join;
pub(crate) mod fab;
pub mod footprint;
pub mod grouping;
pub mod keepout;
pub(crate) mod laid_route;
pub mod layer_view;
pub mod model;
pub mod net_props;
pub mod no_connect;
pub mod part_edit;
pub mod placement_edit;
pub mod primitive;
pub mod shape_edit;
pub(crate) mod silk;
pub mod track_edit;
pub(crate) mod track_style;
pub mod units;
pub mod variants;
