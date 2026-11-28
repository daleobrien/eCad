//! What every item on the sheet can do, whatever its kind.

use super::*;

/// Moving, turning and mirroring: primitives, parts and library links.
pub trait Transform {
    /// Move by `d` millimetres.
    fn move_by(&mut self, d: Pt);
    /// Turn by `angle` radians anticlockwise about `about`.
    fn rotate(&mut self, angle: f64, about: Pt);
    /// Mirror left to right about the vertical line `x = about_x`.
    fn mirror(&mut self, about_x: f64);
}

/// Size on the sheet, and how near the pointer is: primitives and parts.
pub trait Extent {
    /// The area covered, in sheet millimetres.
    fn bounds(&self) -> Rect;
    /// How far `p` is from what is drawn (zero on or inside it).
    fn distance_to(&self, p: Pt) -> f64;
}
