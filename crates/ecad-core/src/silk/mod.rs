//! What silkscreen is drawn with, for the Gerbers, the board view and the
//! checks: text as strokes of a font of its own (`font.rs`, its table
//! `glyphs.rs` made by `ecad-font`), and a footprint's drawing (`drawing.rs`).

mod drawing;
mod font;
mod glyphs;
pub use self::drawing::styled_polylines;
pub(crate) use self::drawing::{silk_fill, silk_paths};
pub use self::font::{bent_strokes, silk_pen, silk_strokes, text_width};

/// How far silkscreen keeps from a solder-mask opening, millimetres, so a mask
/// or print a little out of line puts none on the pad.
pub(crate) const SILK_MARGIN: f64 = 0.1;
