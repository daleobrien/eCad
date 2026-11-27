//! PCB data types that live inside a drawing.
//!
//! These are the saved structure of the board (placements, tracks, vias,
//! footprints). The routing/connectivity and copper checks come with the PCB
//! phases; this module is just the data, with defaults so older or partial
//! files still open.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::geometry::{Pt, Rect};
use crate::model::{Drawing, Part, Primitive, PrimitiveKind, Size};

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

    /// Gerber file suffix and function, as KiCad names them.
    pub fn gerber(self, count: u32) -> (String, String) {
        match self {
            CopperLayer::Top => ("F_Cu".to_string(), "Copper,L1,Top".to_string()),
            CopperLayer::Inner1 => ("In1_Cu".to_string(), "Copper,L2,Inr".to_string()),
            CopperLayer::Inner2 => ("In2_Cu".to_string(), "Copper,L3,Inr".to_string()),
            CopperLayer::Bottom => ("B_Cu".to_string(), format!("Copper,L{count},Bot")),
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

    /// What the box shows, in board millimetres: the board and anything drawn
    /// off it, with an even margin all round.
    pub fn content(&self) -> Rect {
        let mut r = self.outline_bounds();
        for p in &self.placements {
            r = r.union(Rect::new(p.offset.x - 5.0, p.offset.y - 5.0, 10.0, 10.0));
        }
        for t in &self.tracks {
            for q in &t.points {
                r = r.union(Rect::new(q.x - 1.0, q.y - 1.0, 2.0, 2.0));
            }
        }
        r.inset(Board::MARGIN)
    }

    /// The box on the sheet, in sheet millimetres.
    pub fn frame(&self) -> Rect {
        let c = self.content();
        Rect::new(
            self.origin.x + c.x * self.scale,
            self.origin.y + c.y * self.scale,
            c.w * self.scale,
            c.h * self.scale,
        )
    }
}

impl Pad {
    /// The pad as a rectangle, centred on the origin, before rotation.
    fn rect_corners(&self) -> [Pt; 4] {
        let hw = self.size.0 / 2.0;
        let hh = self.size.1 / 2.0;
        [
            Pt::new(-hw, -hh),
            Pt::new(hw, -hh),
            Pt::new(hw, hh),
            Pt::new(-hw, hh),
        ]
    }

    /// The pad's outline in footprint millimetres, rotated by the pad and
    /// placed at its centre.
    pub fn outline(&self, steps: usize) -> Vec<Pt> {
        let local: Vec<Pt> = match self.shape {
            PadShape::Rect | PadShape::RoundRect => self.rect_corners().to_vec(),
            PadShape::Circle => {
                let r = self.size.0.min(self.size.1) / 2.0;
                sample_ellipse(r, r, steps)
            }
            PadShape::Oval => sample_ellipse(self.size.0 / 2.0, self.size.1 / 2.0, steps),
        };
        local
            .into_iter()
            .map(|p| p.rotated(self.rotation, Pt::ORIGIN) + self.center)
            .collect()
    }

    pub fn bounds(&self) -> Rect {
        let mut corners = self
            .rect_corners()
            .into_iter()
            .map(|p| p.rotated(self.rotation, Pt::ORIGIN) + self.center);
        let first = corners.next().expect("four corners");
        let mut r = Rect::new(first.x, first.y, 0.0, 0.0);
        for c in corners {
            r = r.union(Rect::new(c.x, c.y, 0.0, 0.0));
        }
        r
    }
}

impl Footprint {
    /// The bounds of the pads and silkscreen, in footprint millimetres.
    pub fn bounds(&self) -> Rect {
        let mut r: Option<Rect> = None;
        for pad in &self.pads {
            let b = pad.bounds();
            r = Some(match r {
                Some(x) => x.union(b),
                None => b,
            });
        }
        for item in &self.silk {
            let b = item.bounds();
            r = Some(match r {
                Some(x) => x.union(b),
                None => b,
            });
        }
        r.unwrap_or(Rect::new(-1.0, -1.0, 2.0, 2.0))
    }

    /// The footprint's bounds on the board, after the placement's turn/mirror.
    pub fn placed_bounds(&self, placement: &BoardPlacement) -> Rect {
        let b = self.bounds();
        let corners = [
            Pt::new(b.x, b.y),
            Pt::new(b.max_x(), b.y),
            Pt::new(b.max_x(), b.max_y()),
            Pt::new(b.x, b.max_y()),
        ];
        let mut world = Rect::new(0.0, 0.0, 0.0, 0.0);
        for (i, corner) in corners.iter().enumerate() {
            let w = placement.world(*corner);
            let point = Rect::new(w.x, w.y, 0.0, 0.0);
            world = if i == 0 { point } else { world.union(point) };
        }
        world
    }
}

impl BoardPlacement {
    /// A footprint point on the board. On the bottom the footprint is seen
    /// from above, so it is mirrored left to right before it is turned.
    pub fn world(&self, p: Pt) -> Pt {
        let q = if self.is_bottom() {
            Pt::new(-p.x, p.y)
        } else {
            p
        };
        Pt::new(
            q.x * self.rotation.cos() - q.y * self.rotation.sin() + self.offset.x,
            q.x * self.rotation.sin() + q.y * self.rotation.cos() + self.offset.y,
        )
    }
}

impl Drawing {
    /// The page that holds the PCB, if any.
    pub fn board_page_index(&self) -> Option<usize> {
        self.pages.iter().position(|page| page.board.is_some())
    }

    /// Parts that need a footprint on the board: every part with details and pins.
    pub fn board_parts(&self) -> Vec<&Part> {
        self.pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .filter(|part| {
                part.info.is_some()
                    && part
                        .items
                        .iter()
                        .any(|item| item.kind == PrimitiveKind::Pin)
            })
            .collect()
    }
}

/// Points around an ellipse, starting on the +x axis.
fn sample_ellipse(rx: f64, ry: f64, steps: usize) -> Vec<Pt> {
    let steps = steps.max(8);
    (0..steps)
        .map(|k| {
            let a = k as f64 / steps as f64 * std::f64::consts::TAU;
            Pt::new(rx * a.cos(), ry * a.sin())
        })
        .collect()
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

    #[test]
    fn content_and_frame_add_a_margin_and_scale() {
        let board = Board::default();
        let content = board.content();
        assert_eq!(
            (content.x, content.y, content.w, content.h),
            (-5.0, -5.0, 90.0, 60.0)
        );
        let frame = board.frame();
        assert_eq!(
            (frame.x, frame.y, frame.w, frame.h),
            (-10.0, -10.0, 180.0, 120.0)
        );
    }

    #[test]
    fn placement_world_turns_and_mirrors() {
        let mut placement = BoardPlacement {
            id: Uuid::nil(),
            part: Uuid::nil(),
            footprint: String::new(),
            offset: Pt::new(10.0, 0.0),
            rotation: 0.0,
            side: None,
        };
        assert_eq!(placement.world(Pt::new(1.0, 0.0)), Pt::new(11.0, 0.0));
        placement.side = Some(CopperLayer::Bottom);
        assert_eq!(placement.world(Pt::new(1.0, 0.0)), Pt::new(9.0, 0.0));
    }

    #[test]
    fn pad_outline_and_bounds() {
        let pad = Pad {
            number: 1,
            shape: PadShape::Rect,
            center: Pt::new(0.0, 0.0),
            size: Size::new(2.0, 1.0),
            rotation: 0.0,
            drill: None,
        };
        assert!(pad.outline(8).len() >= 4);
        let b = pad.bounds();
        assert!((b.w - 2.0).abs() < 1e-9 && (b.h - 1.0).abs() < 1e-9);
    }
}
