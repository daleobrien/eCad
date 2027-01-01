//! Blocks (S6): a piece of schematic, with its board layout if it has one,
//! kept in the drawing and placed as many times as wanted. Each placed copy
//! is made of ordinary parts that remember the block and copy they belong
//! to, and which of the block's parts each was made from, so editing the
//! block once updates every copy (see [`crate::blocks`]).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::board::{BoardPlacement, Track, Via};
use crate::model::Part;

/// A block: its schematic parts, where they were when it was made, and
/// their board layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub id: Uuid,
    pub name: String,
    /// Its parts, as drawn when the block was made or last edited.
    #[serde(default)]
    pub parts: Vec<Part>,
    /// Its board layout, if its parts were placed on the board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<BlockLayout>,
    /// Its settings, each choosing some of its parts' values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<BlockSetting>,
    /// What each copy has chosen, by copy id then setting name: the
    /// choice's name. A setting a copy hasn't chosen takes its first
    /// choice.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub chosen: BTreeMap<Uuid, BTreeMap<String, String>>,
    /// The copies shown folded, as one box with the block's ports.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub folded: BTreeSet<Uuid>,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

/// A setting of a block (a regulator's output voltage, an LED's current):
/// its name and the choices it offers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlockSetting {
    pub name: String,
    #[serde(default)]
    pub choices: Vec<BlockChoice>,
}

/// One choice of a setting ("3.3 V"): the values it gives the block's
/// parts, by the block part's id. Every choice of a setting gives a value
/// to the same parts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlockChoice {
    pub name: String,
    #[serde(default)]
    pub values: BTreeMap<Uuid, String>,
}

/// A block's board layout: its parts' placements (each `part` one of the
/// block's parts) and the tracks and vias among them, in board
/// millimetres as they were laid.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlockLayout {
    #[serde(default)]
    pub placements: Vec<BoardPlacement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vias: Vec<Via>,
}

/// For a part in a placed copy of a block: which block, which copy, and
/// which of the block's parts it was made from.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlockMember {
    pub block: Uuid,
    /// Shared by every part of one placed copy.
    pub copy: Uuid,
    /// The block's part this was made from.
    pub from: Uuid,
    /// How far the copy sits from where the block was drawn: moving the
    /// part moves it too.
    pub offset: crate::geometry::Pt,
}
