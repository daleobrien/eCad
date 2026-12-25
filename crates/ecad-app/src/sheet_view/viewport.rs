//! What the window shows of the sheet: the zoom, where the sheet sits in
//! it, and a change of view waiting for the next draw.

use super::*;

/// What the window shows of the sheet.
pub(crate) struct Viewport {
    /// Window pixels to a sheet millimetre; none until the first draw.
    pub(crate) zoom: f32,
    /// Where the sheet's left and top edges are, in window pixels.
    pub(crate) ox: f32,
    pub(crate) oy: f32,
    /// The sheet's height, to turn window points into sheet ones.
    pub(crate) sheet_h: f32,
    /// What's drawn on the sheet is kept in view, as the window and panels
    /// change.
    pub(crate) fits: bool,
    /// The sheet and the area on it being kept in view while `fits`: worked
    /// out when the fit begins, so the view stays put as things are edited.
    pub(crate) fitted: Option<(usize, Rect)>,
    /// The window's size, as last drawn.
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// A saved pan, applied on the next render once the window size is known.
    pub(crate) restore_centre: Option<[f64; 2]>,
    /// The view from before the last Fit, so Fit again can go back.
    pub(crate) before_fit: Option<state::FitUndo>,
    /// An area to fill the view with at the next draw (what an edit opened).
    pub(crate) target: Option<Rect>,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            zoom: 0.0,
            ox: 0.0,
            oy: 0.0,
            sheet_h: 297.0,
            fits: true,
            fitted: None,
            width: 1200.0,
            height: 800.0,
            restore_centre: None,
            before_fit: None,
            target: None,
        }
    }
}
