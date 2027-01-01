//! The third layer: what a drawing means (its nets, its rules, the copper on
//! its board), and edits that go by that. It uses [`base`](crate::base) and
//! [`data`](crate::data).

pub mod board_copper;
pub mod bom;
pub mod bus;
pub mod calc;
pub(crate) mod clearance;
pub mod connections;
pub mod copper_index;
pub mod cost;
pub mod dc;
pub(crate) mod exits;
pub(crate) mod findings;
pub mod follow;
pub mod hops;
pub mod interface;
pub mod knowledge;
pub mod label_place;
pub mod lengths;
pub mod neat;
pub mod net_highlight;
pub mod net_tints;
pub(crate) mod net_trade;
pub mod netlist;
pub mod part_search;
pub mod pin_net;
pub mod pin_table;
pub(crate) mod poured;
pub mod rails;
pub mod reference_spot;
pub mod rules;
pub mod segment_drag;
#[cfg(test)]
pub(crate) mod test_copper;
pub mod wire_route;
pub mod wiretidy;
