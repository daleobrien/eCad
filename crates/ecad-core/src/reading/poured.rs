//! A pour's copper once it's filled ([`Fill`]), as what reads a board's
//! copper takes it. [`crate::pour`] fills it.

use uuid::Uuid;

use crate::board::CopperLayer;
use crate::geometry::Pt;
use crate::outlines::piece_contains;

/// A pour's copper, as filled.
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    /// The pour's id.
    pub zone: Uuid,
    pub layer: CopperLayer,
    /// Its net, as an index into [`Netlist::nets`](crate::netlist::Netlist::nets).
    pub net: Option<usize>,
    /// Its priority: higher fills first.
    pub priority: i32,
    /// Its pieces, each an outline then its holes, board millimetres.
    pub shapes: Vec<Vec<Vec<Pt>>>,
    /// How many islands were taken out.
    pub islands: usize,
    /// The copper's area, square millimetres.
    pub area: f64,
}

impl Fill {
    /// Whether `p` (board millimetres) is in its copper.
    pub fn contains(&self, p: Pt) -> bool {
        self.shapes.iter().any(|shape| piece_contains(shape, p))
    }
}
