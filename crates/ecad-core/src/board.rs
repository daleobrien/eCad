//! PCB data types that live inside a drawing.
//!
//! These are the saved structure of the board (placements, tracks, vias,
//! footprints). The routing/connectivity and copper checks come with the PCB
//! phases; this module is just the data, with defaults so older or partial
//! files still open.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::geometry::{Pt, Rect};
use crate::model::{Drawing, Part, Primitive, PrimitiveKind, Size};
use crate::primitive::Extent;

/// The copper layer counts a board can have.
pub const LAYER_COUNTS: [u32; 13] = [1, 2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32];

/// A copper layer of the board: the top, an inner layer (numbered from 1 just
/// under the top), or the bottom. Saved as `"top"`, `"inner3"`, `"bottom"`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum CopperLayer {
    Top,
    Inner(u8),
    Bottom,
}

impl CopperLayer {
    /// The copper layers of a board with `count` of them, top first: just
    /// the top for one, then the inner layers between top and bottom.
    pub fn stack(count: u32) -> Vec<CopperLayer> {
        if count <= 1 {
            return vec![CopperLayer::Top];
        }
        let inner = (1..count.min(32) - 1).map(|n| CopperLayer::Inner(n as u8));
        std::iter::once(CopperLayer::Top)
            .chain(inner)
            .chain(std::iter::once(CopperLayer::Bottom))
            .collect()
    }

    /// Where a via takes a track on a board of `count` layers: to the layer
    /// at the same depth from the other face (top and bottom swap).
    pub fn other(self, count: u32) -> CopperLayer {
        let stack = CopperLayer::stack(count);
        match stack.iter().position(|l| *l == self) {
            Some(i) => stack[stack.len() - 1 - i],
            None => CopperLayer::Top,
        }
    }

    pub fn title(self) -> String {
        match self {
            CopperLayer::Top => "Top".to_string(),
            CopperLayer::Inner(n) => format!("Inner {n}"),
            CopperLayer::Bottom => "Bottom".to_string(),
        }
    }

    /// Where the layer sits in the stack, from 0 at the top; the bottom is
    /// always 31, below any inner layer.
    pub fn depth(self) -> u32 {
        match self {
            CopperLayer::Top => 0,
            CopperLayer::Inner(n) => u32::from(n),
            CopperLayer::Bottom => 31,
        }
    }

    /// Gerber file suffix and function, as KiCad names them.
    pub fn gerber(self, count: u32) -> (String, String) {
        match self {
            CopperLayer::Top => ("F_Cu".to_string(), "Copper,L1,Top".to_string()),
            CopperLayer::Inner(n) => (format!("In{n}_Cu"), format!("Copper,L{},Inr", n + 1)),
            CopperLayer::Bottom => ("B_Cu".to_string(), format!("Copper,L{count},Bot")),
        }
    }
}

impl From<CopperLayer> for String {
    fn from(layer: CopperLayer) -> String {
        match layer {
            CopperLayer::Top => "top".to_string(),
            CopperLayer::Inner(n) => format!("inner{n}"),
            CopperLayer::Bottom => "bottom".to_string(),
        }
    }
}

impl TryFrom<String> for CopperLayer {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "top" => Ok(CopperLayer::Top),
            "bottom" => Ok(CopperLayer::Bottom),
            other => other
                .strip_prefix("inner")
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|n| (1..=30).contains(n))
                .map(CopperLayer::Inner)
                .ok_or_else(|| format!("unknown copper layer {other:?}")),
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
    /// On the footprint's far face (KiCad's B.Cu): the board's bottom when
    /// the footprint is on the top. Only for pads without a drill.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    /// A bare hole, `drill` across, with no copper (KiCad's np_thru_hole).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unplated: bool,
}

/// A PCB footprint: pads plus silkscreen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Footprint {
    pub name: String,
    pub pads: Vec<Pad>,
    /// Silkscreen lines and circles.
    pub silk: Vec<Primitive>,
    pub description: String,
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
    /// Copper layers: one of [`LAYER_COUNTS`].
    pub layer_count: u32,
    pub thickness: f64,
    pub copper_weight: String,
    pub mask_colour: String,
    pub finish: String,
    /// Give each schematic part with a footprint a placement as it appears
    /// (see [`crate::auto_place`]). Saved only when off.
    #[serde(skip_serializing_if = "is_true")]
    pub auto_place: bool,
}

fn is_true(value: &bool) -> bool {
    *value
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
            auto_place: true,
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

    /// Whether every track and zone would still have its layer with `count`
    /// copper layers, so changing to that many loses no copper.
    pub fn fits_layers(&self, count: u32) -> bool {
        let stack = CopperLayer::stack(count);
        self.tracks.iter().all(|t| stack.contains(&t.layer))
            && self.zones.iter().all(|z| stack.contains(&z.layer))
    }

    /// `p` (board millimetres) as seen from below: mirrored left to right
    /// about the middle of the outline. Its own inverse.
    pub fn seen_from_below(&self, p: Pt) -> Pt {
        let b = self.outline_bounds();
        Pt::new(2.0 * b.x + b.w - p.x, p.y)
    }

    /// The layer a via takes a track on `from` to.
    pub fn via_layer(&self, from: CopperLayer) -> CopperLayer {
        from.other(self.layer_count)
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

    /// The area the placements, tracks and vias with these `ids` cover, in
    /// board millimetres; `None` if none of them is on the board.
    /// `footprint` finds a placement's footprint by name; one it can't find
    /// counts as a small square about the placement.
    pub fn bounds_of(
        &self,
        ids: &HashSet<Uuid>,
        footprint: impl Fn(&str) -> Option<Footprint>,
    ) -> Option<Rect> {
        let around = |p: Pt, r: f64| Rect::new(p.x - r, p.y - r, 2.0 * r, 2.0 * r);
        let placements = self
            .placements
            .iter()
            .filter(|p| ids.contains(&p.id))
            .map(|p| match footprint(&p.footprint) {
                Some(f) => f.placed_bounds(p),
                None => around(p.offset, 1.0),
            });
        let tracks = self
            .tracks
            .iter()
            .filter(|t| ids.contains(&t.id))
            .flat_map(|t| t.points.iter().map(move |q| around(*q, t.width / 2.0)));
        let vias = self
            .vias
            .iter()
            .filter(|v| ids.contains(&v.id))
            .map(|v| around(v.at, v.diameter / 2.0));
        placements
            .chain(tracks)
            .chain(vias)
            .reduce(|a, b| a.union(b))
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
    /// Whether the copper of this one-faced pad is on the board's bottom,
    /// with its footprint placed by `placement`.
    pub fn on_bottom(&self, placement: &BoardPlacement) -> bool {
        placement.is_bottom() != self.back
    }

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

    /// Give part `part` the footprint `name` (trimmed) both on the schematic,
    /// in its details, and on the board, in its placement, so the two always
    /// agree whichever one is changed. Returns whether anything changed.
    pub fn set_footprint(&mut self, part: Uuid, name: &str) -> bool {
        let name = name.trim();
        let mut changed = false;
        for page in &mut self.pages {
            for found in page.parts.iter_mut().filter(|p| p.id == part) {
                if let Some(info) = found.info.as_mut() {
                    if info.footprint != name {
                        info.footprint = name.to_string();
                        changed = true;
                    }
                }
                found.sync_labels();
            }
            if let Some(board) = page.board.as_mut() {
                for placement in board.placements.iter_mut().filter(|p| p.part == part) {
                    if placement.footprint != name {
                        placement.footprint = name.to_string();
                        changed = true;
                    }
                }
            }
        }
        changed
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
    fn a_footprint_set_on_either_side_reaches_both() {
        use crate::model::{Page, PartInfo};
        let part = Part::new(
            Vec::new(),
            Some(PartInfo {
                footprint: "0805".into(),
                ..PartInfo::default()
            }),
        );
        let placement = BoardPlacement {
            id: Uuid::new_v4(),
            part: part.id,
            footprint: "0805".into(),
            offset: Pt::ORIGIN,
            rotation: 0.0,
            side: None,
        };
        let id = part.id;
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts.push(part);
        drawing.pages.push(Page {
            board: Some(Board {
                placements: vec![placement],
                ..Board::default()
            }),
            ..Page::new("Board")
        });
        assert!(drawing.set_footprint(id, " SOT-23 "));
        let info = drawing.pages[0].parts[0].info.as_ref().unwrap();
        assert_eq!(info.footprint, "SOT-23");
        let board = drawing.pages[1].board.as_ref().unwrap();
        assert_eq!(board.placements[0].footprint, "SOT-23");
        assert!(!drawing.set_footprint(id, "SOT-23"));
    }

    #[test]
    fn copper_only_fits_stacks_that_still_have_its_layers() {
        let mut board = Board {
            layer_count: 6,
            ..Board::default()
        };
        assert!(board.fits_layers(1));
        board
            .tracks
            .push(Track::new(CopperLayer::Bottom, 0.25, vec![Pt::ORIGIN]));
        assert!(!board.fits_layers(1) && board.fits_layers(2));
        board.zones.push(Zone {
            id: Uuid::new_v4(),
            net: "GND".into(),
            layer: CopperLayer::Inner(3),
        });
        assert!(!board.fits_layers(4) && board.fits_layers(6) && board.fits_layers(32));
    }

    #[test]
    fn bounds_of_covers_just_the_items_asked_for() {
        let mut board = Board::default();
        let placement = BoardPlacement {
            id: Uuid::new_v4(),
            part: Uuid::new_v4(),
            footprint: "X".into(),
            offset: Pt::new(10.0, 20.0),
            rotation: 0.0,
            side: None,
        };
        let track = Track::new(
            CopperLayer::Top,
            0.5,
            vec![Pt::new(30.0, 5.0), Pt::new(40.0, 5.0)],
        );
        let ids_placement = HashSet::from([placement.id]);
        let ids_both = HashSet::from([placement.id, track.id]);
        board.placements.push(placement);
        board.tracks.push(track);
        // An unknown footprint is a 2 mm square about the placement.
        assert_eq!(
            board.bounds_of(&ids_placement, |_| None),
            Some(Rect::new(9.0, 19.0, 2.0, 2.0))
        );
        let both = board.bounds_of(&ids_both, |_| None).unwrap();
        assert_eq!((both.x, both.y), (9.0, 4.75));
        assert_eq!((both.max_x(), both.max_y()), (40.25, 21.0));
        assert_eq!(board.bounds_of(&HashSet::new(), |_| None), None);
    }

    #[test]
    fn seen_from_below_the_board_mirrors_about_its_middle() {
        let board = Board::default(); // 80 × 50 from the origin
        assert_eq!(
            board.seen_from_below(Pt::new(10.0, 5.0)),
            Pt::new(70.0, 5.0)
        );
        assert_eq!(
            board.seen_from_below(Pt::new(40.0, 7.0)),
            Pt::new(40.0, 7.0)
        );
        let p = Pt::new(3.0, 4.0);
        assert_eq!(board.seen_from_below(board.seen_from_below(p)), p);
    }

    #[test]
    fn layer_stacks_from_one_to_thirty_two() {
        assert_eq!(CopperLayer::stack(1), vec![CopperLayer::Top]);
        assert_eq!(
            CopperLayer::stack(2),
            vec![CopperLayer::Top, CopperLayer::Bottom]
        );
        for count in LAYER_COUNTS {
            let stack = CopperLayer::stack(count);
            assert_eq!(stack.len() as u32, count);
            assert!(stack.windows(2).all(|w| w[0].depth() < w[1].depth()));
        }
        assert_eq!(CopperLayer::Top.other(2), CopperLayer::Bottom);
        assert_eq!(CopperLayer::Inner(1).other(6), CopperLayer::Inner(4));
        assert_eq!(CopperLayer::Top.other(1), CopperLayer::Top);
    }

    #[test]
    fn gerber_names_number_every_inner_layer() {
        assert_eq!(
            CopperLayer::Inner(5).gerber(8),
            ("In5_Cu".to_string(), "Copper,L6,Inr".to_string())
        );
        assert_eq!(CopperLayer::Bottom.gerber(8).1, "Copper,L8,Bot");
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
            serde_json::to_string(&CopperLayer::Inner(1)).unwrap(),
            "\"inner1\""
        );
        let deep: CopperLayer = serde_json::from_str("\"inner12\"").unwrap();
        assert_eq!(deep, CopperLayer::Inner(12));
        assert!(serde_json::from_str::<CopperLayer>("\"inner0\"").is_err());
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
            back: false,
            unplated: false,
        };
        let mut placement = BoardPlacement {
            id: Uuid::nil(),
            part: Uuid::nil(),
            footprint: String::new(),
            offset: Pt::ORIGIN,
            rotation: 0.0,
            side: None,
        };
        assert!(!pad.on_bottom(&placement));
        let back = Pad {
            back: true,
            ..pad.clone()
        };
        assert!(back.on_bottom(&placement));
        placement.side = Some(CopperLayer::Bottom);
        assert!(pad.on_bottom(&placement) && !back.on_bottom(&placement));
        assert!(pad.outline(8).len() >= 4);
        let b = pad.bounds();
        assert!((b.w - 2.0).abs() < 1e-9 && (b.h - 1.0).abs() < 1e-9);
    }
}
