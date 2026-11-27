//! PCB data types that live inside a drawing.
//!
//! These are the saved structure of the board (placements, tracks, vias,
//! footprints). The routing/connectivity and copper checks come with the PCB
//! phases; this module is just the data, with defaults so older or partial
//! files still open.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::geometry::{Pt, Rect};
use crate::model::{Primitive, Size};

/// A copper layer of the board.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CopperLayer {
    Top,
    Inner1,
    Inner2,
    Bottom,
}

impl CopperLayer {
    /// The copper layers of a board with `count` of them (2 or 4), top first.
    pub fn stack(count: u32) -> Vec<CopperLayer> {
        if count >= 4 {
            vec![
                CopperLayer::Top,
                CopperLayer::Inner1,
                CopperLayer::Inner2,
                CopperLayer::Bottom,
            ]
        } else {
            vec![CopperLayer::Top, CopperLayer::Bottom]
        }
    }

    /// Where a via takes a track: top and bottom swap, the inner two swap.
    pub fn other(self) -> CopperLayer {
        match self {
            CopperLayer::Top => CopperLayer::Bottom,
            CopperLayer::Bottom => CopperLayer::Top,
            CopperLayer::Inner1 => CopperLayer::Inner2,
            CopperLayer::Inner2 => CopperLayer::Inner1,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            CopperLayer::Top => "Top",
            CopperLayer::Inner1 => "Inner 1",
            CopperLayer::Inner2 => "Inner 2",
            CopperLayer::Bottom => "Bottom",
        }
    }
}

/// A routed track on one copper layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    #[serde(default = "new_id")]
    pub id: Uuid,
    pub layer: CopperLayer,
    pub width: f64,
    pub points: Vec<Pt>,
}

impl Track {
    pub fn new(layer: CopperLayer, width: f64, points: Vec<Pt>) -> Self {
        Self {
            id: Uuid::new_v4(),
            layer,
            width,
            points,
        }
    }

    /// The track's segments, corner to corner.
    pub fn segments(&self) -> Vec<(Pt, Pt)> {
        self.points.windows(2).map(|w| (w[0], w[1])).collect()
    }
}

/// A copper fill over the whole board on one layer, joined to one net.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    #[serde(default = "new_id")]
    pub id: Uuid,
    pub net: String,
    pub layer: CopperLayer,
}

/// A via between layers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Via {
    #[serde(default = "new_id")]
    pub id: Uuid,
    pub at: Pt,
    #[serde(default = "default_via_diameter")]
    pub diameter: f64,
    #[serde(default = "default_via_drill")]
    pub drill: f64,
}

fn default_via_diameter() -> f64 {
    0.6
}
fn default_via_drill() -> f64 {
    0.3
}

fn new_id() -> Uuid {
    Uuid::new_v4()
}
fn default_zero() -> f64 {
    0.0
}

/// The shape of a copper pad.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PadShape {
    Rect,
    RoundRect,
    Circle,
    Oval,
}

/// One copper pad of a footprint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    /// Matches the symbol's pin number; 0 for a mechanical pad.
    #[serde(default)]
    pub number: i32,
    pub shape: PadShape,
    pub center: Pt,
    pub size: Size,
    #[serde(default = "default_zero")]
    pub rotation: f64,
    /// Hole diameter for a through-hole pad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<f64>,
}

/// A PCB footprint: pads plus silkscreen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Footprint {
    pub name: String,
    pub pads: Vec<Pad>,
    /// Silkscreen lines and circles.
    pub silk: Vec<Primitive>,
    pub description: String,
}

impl Default for Footprint {
    fn default() -> Self {
        Self {
            name: String::new(),
            pads: Vec::new(),
            silk: Vec::new(),
            description: String::new(),
        }
    }
}

/// One schematic part's footprint on the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardPlacement {
    #[serde(default = "new_id")]
    pub id: Uuid,
    /// The schematic part it belongs to.
    pub part: Uuid,
    /// Footprint name, from the part's Footprint field.
    #[serde(default)]
    pub footprint: String,
    #[serde(default)]
    pub offset: Pt,
    /// Anticlockwise, radians.
    #[serde(default = "default_zero")]
    pub rotation: f64,
    /// Which side of the board it sits on; nil is the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<CopperLayer>,
}

impl BoardPlacement {
    pub fn is_bottom(&self) -> bool {
        self.side == Some(CopperLayer::Bottom)
    }
}

/// The PCB, placed on a schematic sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    /// The board's shape: corners of a polygon, in order.
    pub outline: Vec<Pt>,
    pub placements: Vec<BoardPlacement>,
    pub origin: Pt,
    /// Sheet millimetres per board millimetre.
    pub scale: f64,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    /// Width of new tracks, and the least copper-to-copper spacing allowed.
    pub track_width: f64,
    pub clearance: f64,
    pub zones: Vec<Zone>,
    /// Copper layers: 2 (top and bottom) or 4 (with two inner layers).
    pub layer_count: u32,
    pub thickness: f64,
    pub copper_weight: String,
    pub mask_colour: String,
    pub finish: String,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            outline: Board::rectangle(Size::new(80.0, 50.0), Pt::ORIGIN),
            placements: Vec::new(),
            origin: Pt::ORIGIN,
            scale: 2.0,
            tracks: Vec::new(),
            vias: Vec::new(),
            track_width: 0.25,
            clearance: 0.2,
            zones: Vec::new(),
            layer_count: 2,
            thickness: 1.6,
            copper_weight: "1 oz".to_string(),
            mask_colour: "Green".to_string(),
            finish: "HASL (lead free)".to_string(),
        }
    }
}

impl Board {
    pub const MARGIN: f64 = 5.0;

    /// A rectangle's four corners, in the usual order.
    pub fn rectangle(size: Size, corner: Pt) -> Vec<Pt> {
        vec![
            corner,
            Pt::new(corner.x + size.0, corner.y),
            Pt::new(corner.x + size.0, corner.y + size.1),
            Pt::new(corner.x, corner.y + size.1),
        ]
    }

    pub fn layers(&self) -> Vec<CopperLayer> {
        CopperLayer::stack(self.layer_count)
    }

    /// The bounding box of the outline, in board millimetres.
    pub fn outline_bounds(&self) -> Rect {
        let Some(first) = self.outline.first().copied() else {
            return Rect::new(0.0, 0.0, 0.0, 0.0);
        };
        let mut min_x = first.x;
        let mut min_y = first.y;
        let mut max_x = first.x;
        let mut max_y = first.y;
        for p in &self.outline {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    /// True when the outline is a plain rectangle.
    pub fn is_rectangle(&self) -> bool {
        let b = self.outline_bounds();
        self.outline == Board::rectangle(Size::new(b.w, b.h), Pt::new(b.x, b.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_stack_by_count() {
        assert_eq!(
            CopperLayer::stack(2),
            vec![CopperLayer::Top, CopperLayer::Bottom]
        );
        assert_eq!(CopperLayer::stack(4).len(), 4);
        assert_eq!(CopperLayer::Top.other(), CopperLayer::Bottom);
    }

    #[test]
    fn default_board_is_an_80_by_50_rectangle() {
        let board = Board::default();
        assert!(board.is_rectangle());
        let b = board.outline_bounds();
        assert_eq!((b.w, b.h), (80.0, 50.0));
    }

    #[test]
    fn copper_layer_keeps_its_file_value() {
        assert_eq!(
            serde_json::to_string(&CopperLayer::Inner1).unwrap(),
            "\"inner1\""
        );
        let back: CopperLayer = serde_json::from_str("\"bottom\"").unwrap();
        assert_eq!(back, CopperLayer::Bottom);
    }
}
