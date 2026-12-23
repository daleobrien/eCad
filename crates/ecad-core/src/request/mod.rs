//! What a route is asked for with, and what's said when there's none: a
//! [`Request`], the [`Setup`] of the board it's on, the pads and vias at its
//! ends (`ends.rs`), and [`Why`] it couldn't be routed (`why.rs`). The
//! engines, the push and shove and the laid routes share these; Suggest and
//! the tools above it are built on them.

mod ends;
mod why;

pub(crate) use ends::{end_layers, end_pads, pad_via, pads_at};
pub use why::diagnose;

use uuid::Uuid;

use crate::board::CopperLayer;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::rules::NEW_VIA;

/// Why a route couldn't be found, where, and what might fix it.
#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    pub reason: String,
    /// Where it got stuck, board millimetres.
    pub at: Option<Pt>,
    pub fix: Option<MoveFix>,
}

impl Why {
    pub(crate) fn plain(reason: &str) -> Self {
        Self {
            reason: reason.to_string(),
            at: None,
            fix: None,
        }
    }
}

/// A fix to try: move a footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveFix {
    pub placement: Uuid,
    /// How far, board millimetres.
    pub by: Pt,
    /// In plain words: "Move J1 0.3 mm right".
    pub label: String,
}

/// A route asked for: from and to, on the layers given (a bitmask), or on
/// the pad's there when none are, `width` wide or its net's width.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Request {
    pub from: Pt,
    pub from_layers: Option<u32>,
    pub to: Pt,
    pub to_layers: Option<u32>,
    pub width: Option<f64>,
}

/// What the router needs of the board besides its copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub outline: Vec<Pt>,
    pub stack: Vec<CopperLayer>,
    /// The board's track width, for copper on no net with a width.
    pub track_width: f64,
    /// Its vias' diameter and drill.
    pub via: (f64, f64),
}

/// The board's setup in `drawing`, if it has a board.
pub fn setup(drawing: &Drawing) -> Option<Setup> {
    let page = drawing.board_page_index()?;
    let board = drawing.pages[page].board.as_ref()?;
    let limits = board.limits();
    Some(Setup {
        outline: board.outline.clone(),
        stack: CopperLayer::stack(board.layer_count),
        track_width: board.track_width,
        via: (
            NEW_VIA.0.max(limits.via_diameter),
            NEW_VIA.1.max(limits.drill),
        ),
    })
}
