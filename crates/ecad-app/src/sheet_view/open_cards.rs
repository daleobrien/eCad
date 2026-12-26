//! Which cards and folds in the panels are open. Not saved, but for those
//! `state.rs` puts in the drawing's view.

use super::*;

/// Which cards and folds are open.
pub(crate) struct OpenCards {
    /// Whether part details show the pin table (folded away at first).
    pub(crate) pins: bool,
    /// Whether a net card lists the net's pins (folded away at first).
    pub(crate) net_pins: bool,
    /// Whether the net card's Class drop-down is open.
    pub(crate) net_class: bool,
    /// Whether a power net's card shows its rail open.
    pub(crate) net_rail: bool,
    /// Whether the board's details show the Rules card open.
    pub(crate) rules: bool,
    /// Whether the Rules card lists every named net, not just those with
    /// rules of their own.
    pub(crate) rules_all_nets: bool,
    /// Whether the Check tab shows the waived problems.
    pub(crate) check_waived: bool,
    /// Whether the Pours activity's list of pours is open, and its View and
    /// picked pour's cards (these two not saved).
    pub(crate) pours: bool,
    pub(crate) pours_view: bool,
    pub(crate) pour: bool,
    /// Whether the board's details show the Connections card open.
    pub(crate) connections: bool,
    /// Whether Route's table of ways is open (folded away at first; not
    /// saved).
    pub(crate) other_ways: bool,
    /// Whether part details show manufacturer, description and datasheet.
    pub(crate) details: bool,
    /// Whether part details show where the part is and which way it faces.
    pub(crate) placement: bool,
    /// Whether part details show the Interfaces card open.
    pub(crate) interfaces: bool,
    /// Whether a part's Datasheet card is open.
    pub(crate) knows: bool,
    /// Whether the Route activity's Options card (rows of icon choices) is
    /// open.
    pub(crate) routing_options: bool,
    /// Whether the Layers card at the top of the PCB panel is open.
    pub(crate) layers: bool,
    /// Whether the Layers activity's View and Board cards are open (not
    /// saved).
    pub(crate) view: bool,
    pub(crate) board: bool,
    /// The right-hand details' cards folded away, by their ids (not saved).
    pub(crate) details_shut: HashSet<&'static str>,
}

impl Default for OpenCards {
    fn default() -> Self {
        Self {
            pins: false,
            net_pins: false,
            net_class: false,
            net_rail: true,
            rules: true,
            rules_all_nets: false,
            check_waived: false,
            pours: true,
            pours_view: true,
            pour: true,
            connections: true,
            other_ways: false,
            details: false,
            placement: false,
            interfaces: false,
            knows: false,
            routing_options: true,
            layers: false,
            view: true,
            board: true,
            // A routed track has many corners, and they're dragged on the
            // board more than typed.
            details_shut: HashSet::from(["corners-card"]),
        }
    }
}
