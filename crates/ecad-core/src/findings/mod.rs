//! What a check finds: a [`Problem`] with the board, the [`Rule`] it breaks
//! and the [`Fix`] it may have. Anything that reads a drawing or its copper
//! can report one; [`crate::checks`] gathers them into Design Check's report.

mod fix;
mod rule;
#[cfg(test)]
mod tests;

pub use fix::Fix;
pub use rule::Rule;

use uuid::Uuid;

use crate::geometry::Pt;

/// A board design-rule problem.
#[derive(Clone, Debug)]
pub struct Problem {
    pub error: bool,
    pub message: String,
    pub at: Pt,
    /// The rule it breaks.
    pub rule: Rule,
    /// An obvious fix, if there is one.
    pub fix: Option<Fix>,
    /// Names the problem for waiving it (see [`crate::checks`]).
    pub key: String,
    /// The tracks it's about, when laying them again could put it right
    /// (too close, too narrow, off the board, in a keep-out).
    pub tracks: Vec<Uuid>,
}
