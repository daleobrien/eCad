//! The note a pin or gate swap leaves on the drawing until it's reviewed.
//! [`crate::swaps`] makes the swaps.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A swap made, kept until reviewed: the placed parts it changed and the
/// pin numbers to show on them (all their pins when empty).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Swapped {
    pub parts: Vec<Uuid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<i32>,
    /// What was done, e.g. "R3: pins 1 and 2 swapped".
    pub text: String,
}
