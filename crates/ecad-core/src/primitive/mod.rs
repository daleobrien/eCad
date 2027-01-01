//! Drawn items: templates, control points, transforms, hit testing and
//! measurements for primitives and parts (the job of `OSGraphicLine` /
//! `Rectangle` / `Circle` / `Bezier`, `OSText` and `OSPin` in the original).
//!
//! The behaviour shared by everything on the sheet is in two traits:
//! [`Transform`] (move, turn, mirror) and [`Extent`] (bounds and pointer
//! distance). The rest is split by subject:
//!
//! - `template` — new items, sized to the grid
//! - `edit` — control points and wire tidying
//! - `arc` — circles and arcs
//! - `bus` — how thick a bus is, and where its name goes
//! - `labels` — pins, net-label symbols, styling flags
//! - `extent`, `transform` — the trait implementations
//! - `part` — parts: labels, pins, reference point
//!
//! Text is measured with a small approximation so bounds and hit testing work
//! without a window; the app draws with real font metrics.

mod arc;
pub(crate) mod bus;
mod edit;
mod extent;
mod labels;
mod part;
mod template;
mod traits;
mod transform;

pub use self::arc::Arc;
pub use self::labels::NetSymbol;
pub use self::traits::{Extent, Transform};

use crate::geometry::{Geometry, Pt, Rect};
use crate::model::{LabelField, NetStyle, Part, Primitive, PrimitiveKind, Size};
use crate::text_layout::{flag_label, net_label_piece, piece_bounds, pin_pieces, SymbolAxis};
use crate::GRID_PITCH;

/// Font sizes used by the original (`Primitive.textFontSize` etc.).
pub const TEXT_FONT_SIZE: f64 = 5.0;
pub const PIN_FONT_SIZE: f64 = 3.5;
pub const NET_LABEL_FONT_SIZE: f64 = 4.0;

/// A rough width/height for a run of text, until the real font metrics are
/// available. Average glyph width is taken as 0.6 em.
pub fn approx_text_size(text: &str, font: f64) -> Size {
    Size::new(text.chars().count() as f64 * font * 0.6, font)
}
