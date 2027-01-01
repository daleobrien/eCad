//! PCB data types that live inside a drawing.
//!
//! These are the saved structure of the board (placements, tracks, vias,
//! footprints). The routing/connectivity and copper checks come with the PCB
//! phases; this module is just the data, with defaults so older or partial
//! files still open.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::geometry::{Pt, Rect};
use crate::model::{Drawing, Part, PrimitiveKind, Size};

pub use crate::footprint::{
    Footprint, FootprintAttributes, FootprintGraphic, FootprintLayer, FootprintText,
    FootprintTextKind, Pad, PadShape,
};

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

/// The layer's bit in a bitmask of copper layers.
pub(crate) fn layer_bit(layer: CopperLayer) -> u32 {
    1 << layer.depth()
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
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

impl Track {
    pub fn new(layer: CopperLayer, width: f64, points: Vec<Pt>) -> Self {
        Self {
            id: Uuid::new_v4(),
            layer,
            width,
            points,
            extra: Default::default(),
        }
    }

    /// The track's segments, corner to corner.
    pub fn segments(&self) -> Vec<(Pt, Pt)> {
        self.points.windows(2).map(|w| (w[0], w[1])).collect()
    }
}

/// A copper pour on one layer, joined to one net, filling its outline (the
/// whole board's when it has none). See [`crate::pour`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    #[serde(default = "new_id")]
    pub id: Uuid,
    pub net: String,
    pub layer: CopperLayer,
    /// Its outline, board millimetres; empty for the whole board.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<Pt>,
    /// Pours of higher priority fill first, and others fill round them;
    /// `None` takes it from the net's kind (signal, then power, then ground).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// A wider gap to other nets than their rules give, millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// The width of its thermal spokes, millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoke: Option<f64>,
    /// The narrowest its fill may be, millimetres: necks thinner than this
    /// are taken out, whatever they join. `None` is the fab's narrowest track,
    /// which it's never under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neck: Option<f64>,
    /// Keep pieces of fill that reach none of its net.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_islands: bool,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

impl Zone {
    /// A pour of net `net` over the whole board on `layer`.
    pub fn new(net: &str, layer: CopperLayer) -> Self {
        Self {
            id: Uuid::new_v4(),
            net: net.to_string(),
            layer,
            outline: Vec::new(),
            priority: None,
            gap: None,
            spoke: None,
            neck: None,
            keep_islands: false,
            extra: Default::default(),
        }
    }
}

/// The outline a pour fills: its own, else the board's.
pub fn outline_of<'a>(zone: &'a Zone, board: &'a Board) -> &'a [Pt] {
    if zone.outline.len() >= 3 {
        &zone.outline
    } else {
        &board.outline
    }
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
    /// The two layers a blind or buried via joins (it joins those between
    /// too); `None` for one through the whole board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<[CopperLayer; 2]>,
    /// The net it's on when no pad's copper reaches it: a stitching via
    /// reached only by a pour (KiCad keeps a via's net; an imported one
    /// carries it here). The pads' net wins wherever they reach it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
}

impl Via {
    /// The copper layers it's on, as a bitmask by [`CopperLayer::depth`]:
    /// every one for a through via.
    pub fn layers(&self) -> u32 {
        let Some([a, b]) = self.span else {
            return u32::MAX;
        };
        let (top, bottom) = (a.depth().min(b.depth()), a.depth().max(b.depth()));
        (top..=bottom).fold(0, |mask, depth| mask | (1 << depth))
    }

    /// Whether it's on `layer`.
    pub fn on(&self, layer: CopperLayer) -> bool {
        self.layers() & (1 << layer.depth()) != 0
    }

    /// How wide the copper round its hole is.
    pub fn ring(&self) -> f64 {
        (self.diameter - self.drill) / 2.0
    }

    /// Whether it reaches neither face (buried), or only one (blind).
    pub fn kind(&self) -> ViaKind {
        let outer = |l: CopperLayer| matches!(l, CopperLayer::Top | CopperLayer::Bottom);
        match self.span {
            None => ViaKind::Through,
            Some([a, b]) if outer(a) && outer(b) && a != b => ViaKind::Through,
            Some([a, b]) if outer(a) || outer(b) => ViaKind::Blind,
            Some(_) => ViaKind::Buried,
        }
    }

    /// Its two end layers on a board of `count` layers, top first.
    pub fn ends(&self, count: u32) -> (CopperLayer, CopperLayer) {
        let stack = CopperLayer::stack(count);
        let first = stack.first().copied().unwrap_or(CopperLayer::Top);
        let last = stack.last().copied().unwrap_or(CopperLayer::Bottom);
        match self.span {
            None => (first, last),
            Some([a, b]) if a.depth() <= b.depth() => (a, b),
            Some([a, b]) => (b, a),
        }
    }

    /// Move its top end (`end` 0) or bottom end (1) to `layer`, on a board
    /// of `count` layers; ends that meet the two faces make it a through
    /// via again. Whether the ends stay apart (else nothing changes).
    pub fn set_end(&mut self, end: usize, layer: CopperLayer, count: u32) -> bool {
        let (mut top, mut bottom) = self.ends(count);
        if end == 0 {
            top = layer;
        } else {
            bottom = layer;
        }
        if top == bottom {
            return false;
        }
        let (top, bottom) = if top.depth() <= bottom.depth() {
            (top, bottom)
        } else {
            (bottom, top)
        };
        let stack = CopperLayer::stack(count);
        let through = stack.first() == Some(&top) && stack.last() == Some(&bottom);
        self.span = (!through).then_some([top, bottom]);
        true
    }

    /// Whether its span makes sense on a board of `count` layers: both ends
    /// on the board and apart.
    pub fn fits(&self, count: u32) -> bool {
        let Some([a, b]) = self.span else {
            return true;
        };
        let stack = CopperLayer::stack(count);
        a != b && stack.contains(&a) && stack.contains(&b)
    }
}

/// Through the board, from one face to an inner layer, or between inner
/// layers only.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ViaKind {
    Through,
    Blind,
    Buried,
}

impl ViaKind {
    pub fn name(self) -> &'static str {
        match self {
            ViaKind::Through => "Through",
            ViaKind::Blind => "Blind",
            ViaKind::Buried => "Buried",
        }
    }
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

/// One schematic part's footprint on the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardPlacement {
    #[serde(default = "new_id")]
    pub id: Uuid,
    /// The schematic part it belongs to (one unit of a multi-unit part).
    pub part: Uuid,
    /// The physical part it belongs to, shared by the units of a multi-unit
    /// part; `None` in files saved before multi-unit parts, where it is the
    /// part's own id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<Uuid>,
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
    /// Kept where it is: dragging, arrow keys and turning leave it, and
    /// placement nudges don't suggest moving it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// Its reference isn't printed on the board, or shown there.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_reference: bool,
    /// Its value isn't, where its footprint has a place for one.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_value: bool,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

impl Default for BoardPlacement {
    fn default() -> Self {
        Self {
            id: new_id(),
            part: Uuid::nil(),
            group: None,
            footprint: String::new(),
            offset: Pt::ORIGIN,
            rotation: 0.0,
            side: None,
            locked: false,
            hide_reference: false,
            hide_value: false,
            extra: Default::default(),
        }
    }
}

impl BoardPlacement {
    pub fn is_bottom(&self) -> bool {
        self.side == Some(CopperLayer::Bottom)
    }

    /// What its footprint's `text` shows here ([`FootprintText::shown`]), or
    /// `None` if it's the reference or value and that's hidden.
    pub fn shown_text(&self, text: &FootprintText, labels: Option<(&str, &str)>) -> Option<String> {
        let hidden = if text.is_reference() {
            self.hide_reference
        } else {
            self.hide_value && text.is_value()
        };
        text.shown(labels).filter(|_| !hidden)
    }
}

/// `drawing` for a run to route, with vias smaller than usual where nothing
/// else makes a connection, or never (`on`). The same one if that's how it is.
pub fn allowing_small_vias(drawing: &Arc<Drawing>, on: bool) -> Arc<Drawing> {
    let differs = |d: &Drawing| {
        let boards = d.pages.iter().filter_map(|p| p.board.as_ref());
        boards.into_iter().any(|b| b.small_vias != on)
    };
    if !differs(drawing) {
        return drawing.clone();
    }
    let mut out = Drawing::clone(drawing);
    set_small_vias(&mut out, on);
    Arc::new(out)
}

/// Let routing use smaller vias on `drawing`'s boards, or not.
pub(crate) fn set_small_vias(drawing: &mut Drawing, on: bool) {
    for board in drawing.pages.iter_mut().filter_map(|p| p.board.as_mut()) {
        board.small_vias = on;
    }
}

/// The PCB, placed on a schematic sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    /// The board's shape: corners of a polygon, in order.
    pub outline: Vec<Pt>,
    /// The outline's corners with its curves (see [`crate::board_edge`]);
    /// empty when it has none. [`Board::set_corners`] changes both.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shape: Vec<crate::board_edge::Corner>,
    /// Holes cut in the board.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<crate::board_edge::Cutout>,
    pub placements: Vec<BoardPlacement>,
    pub origin: Pt,
    /// Sheet millimetres per board millimetre.
    pub scale: f64,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    /// Routes the new router laid, kept so they can re-flow (see
    /// [`crate::laid`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<crate::laid_route::LaidRoute>,
    /// Width of new tracks, and the least copper-to-copper spacing allowed.
    pub track_width: f64,
    pub clearance: f64,
    pub zones: Vec<Zone>,
    /// Areas tracks, vias, pours or parts must keep out of (see
    /// [`crate::keepout`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<crate::keepout::Keepout>,
    /// Pads and drawing for a new footprint, loose on the board (see
    /// [`crate::draft`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drafts: Vec<crate::draft::BoardDraft>,
    /// The user's own text (see [`crate::board_text`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<crate::board_text::BoardText>,
    /// Copper layers: one of [`LAYER_COUNTS`].
    pub layer_count: u32,
    pub thickness: f64,
    pub copper_weight: String,
    pub mask_colour: String,
    pub finish: String,
    /// Who makes the board, for its minimums (see [`crate::rules`]).
    pub fab: crate::fab::Fab,
    /// The board's own minimums, used when `fab` is Custom.
    pub fab_limits: crate::fab::FabLimits,
    /// Give each schematic part with a footprint a placement as it appears
    /// (see [`crate::auto_place`]). Saved only when off.
    #[serde(skip_serializing_if = "is_true")]
    pub auto_place: bool,
    /// Teardrops where tracks meet pads and vias, as a finish (see
    /// [`crate::teardrop`], which fills sharp wedges either way). Saved only
    /// when on.
    #[serde(skip_serializing_if = "is_false")]
    pub teardrops: bool,
    /// Each bend in a track as an arc, as a finish (see
    /// [`crate::corners`]). Saved only when on.
    #[serde(skip_serializing_if = "is_false")]
    pub round_corners: bool,
    /// The most tracks are expanded by on each side into the free space
    /// round them, as a finish (see [`crate::expand`]), millimetres; 0 for
    /// not at all, and then it isn't saved.
    #[serde(skip_serializing_if = "is_zero")]
    pub expand_tracks: f64,
    /// Whether the router may put a via in a pad of its own net (see
    /// [`crate::route::Router::via_needs`]). A via in a pad draws solder
    /// down its hole unless the fab fills it. Saved only when off.
    #[serde(skip_serializing_if = "is_true")]
    pub vias_in_pads: bool,
    /// Whether routing may use vias smaller than usual where nothing else
    /// makes a connection ([`Board::smaller_via`]). Never saved: it's put on
    /// the copy a run routes ([`allowing_small_vias`]), not on the user's.
    #[serde(skip)]
    pub small_vias: bool,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

impl Default for Board {
    fn default() -> Self {
        Self {
            outline: Board::rectangle(Size::new(80.0, 50.0), Pt::ORIGIN),
            shape: Vec::new(),
            cutouts: Vec::new(),
            placements: Vec::new(),
            origin: Pt::ORIGIN,
            scale: 2.0,
            tracks: Vec::new(),
            vias: Vec::new(),
            routes: Vec::new(),
            track_width: 0.25,
            clearance: 0.2,
            zones: Vec::new(),
            keepouts: Vec::new(),
            drafts: Vec::new(),
            texts: Vec::new(),
            layer_count: 2,
            thickness: 1.6,
            copper_weight: "1 oz".to_string(),
            mask_colour: "Green".to_string(),
            finish: "HASL (lead free)".to_string(),
            fab: crate::fab::Fab::default(),
            fab_limits: crate::fab::FabLimits::default(),
            auto_place: true,
            teardrops: false,
            round_corners: false,
            expand_tracks: 0.0,
            vias_in_pads: true,
            small_vias: false,
            extra: Default::default(),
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

    /// The area the placements, tracks, vias and texts with these `ids` cover,
    /// in board millimetres; `None` if none of them is on the board.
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
                None => p.world_rect(Footprint::MISSING),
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
        let texts = self.texts.iter().filter(|t| ids.contains(&t.id));
        let texts = texts.map(|t| t.bounds());
        placements
            .chain(tracks)
            .chain(vias)
            .chain(texts)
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

impl BoardPlacement {
    /// The board area covering `local` (footprint millimetres) once placed:
    /// the box round its turned (and mirrored) corners.
    pub fn world_rect(&self, local: Rect) -> Rect {
        [
            Pt::new(local.x, local.y),
            Pt::new(local.max_x(), local.y),
            Pt::new(local.max_x(), local.max_y()),
            Pt::new(local.x, local.max_y()),
        ]
        .into_iter()
        .map(|c| {
            let p = self.world(c);
            Rect::new(p.x, p.y, 0.0, 0.0)
        })
        .reduce(|a, b| a.union(b))
        .unwrap_or(local)
    }

    /// The footprint point at board point `p`: [`world`](Self::world)
    /// undone.
    pub fn local(&self, p: Pt) -> Pt {
        let d = Pt::new(p.x - self.offset.x, p.y - self.offset.y);
        let (sin, cos) = self.rotation.sin_cos();
        let q = Pt::new(d.x * cos + d.y * sin, -d.x * sin + d.y * cos);
        if self.is_bottom() {
            Pt::new(-q.x, q.y)
        } else {
            q
        }
    }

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

    /// Parts that go on the board: those with details and either pins, so
    /// they need a footprint, or a footprint alone (a mounting hole).
    pub fn board_parts(&self) -> Vec<&Part> {
        let has_pins = |part: &Part| {
            let mut kinds = part.items.iter().map(|item| item.kind);
            kinds.any(|kind| kind == PrimitiveKind::Pin)
        };
        self.pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .filter(|part| {
                let info = part.info.as_ref();
                info.is_some_and(|info| !info.footprint.trim().is_empty() || has_pins(part))
            })
            .collect()
    }

    /// The physical parts that need a footprint: a multi-unit part counts
    /// once, however many of its units are placed. In drawing order.
    pub fn board_components(&self) -> Vec<&Part> {
        let groups: std::collections::HashSet<Uuid> = self
            .board_parts()
            .into_iter()
            .map(crate::units::group_id)
            .collect();
        crate::units::representatives(self)
            .into_iter()
            .filter(|part| groups.contains(&crate::units::group_id(part)))
            .collect()
    }

    /// The schematic part a board placement belongs to: the unit it names,
    /// or, if that unit is gone, another unit of the same physical part.
    pub fn placement_part(&self, placement: &BoardPlacement) -> Option<&Part> {
        let parts: Vec<&Part> = self
            .pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .collect();
        if let Some(part) = parts.iter().find(|part| part.id == placement.part) {
            return Some(part);
        }
        if let Some(group) = placement.group {
            if let Some(part) = parts
                .iter()
                .find(|part| crate::units::group_id(part) == group)
            {
                return Some(part);
            }
        }
        None
    }

    /// The physical part a board placement is of: the one it names, or its
    /// part's.
    pub fn placement_group(&self, placement: &BoardPlacement) -> Option<Uuid> {
        placement
            .group
            .or_else(|| crate::units::group_of(self, placement.part))
    }

    /// Give part `part` the footprint `name` (trimmed) both on the schematic,
    /// in its details, and on the board, in its placement, so the two always
    /// agree whichever one is changed. Every unit of a multi-unit part takes
    /// it. Returns whether anything changed.
    pub fn set_footprint(&mut self, part: Uuid, name: &str) -> bool {
        let name = name.trim();
        let Some(group) = crate::units::group_of(self, part) else {
            return false;
        };
        let groups: HashMap<Uuid, Uuid> = self
            .pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .map(|part| (part.id, crate::units::group_id(part)))
            .collect();
        let mut changed = false;
        for page in &mut self.pages {
            for found in page
                .parts
                .iter_mut()
                .filter(|found| crate::units::group_id(found) == group)
            {
                if let Some(info) = found.info.as_mut() {
                    if info.footprint != name {
                        info.footprint = name.to_string();
                        changed = true;
                    }
                }
                found.sync_labels();
            }
            if let Some(board) = page.board.as_mut() {
                for placement in board.placements.iter_mut() {
                    let placement_group = placement
                        .group
                        .or_else(|| groups.get(&placement.part).copied());
                    if placement_group != Some(group) {
                        continue;
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blind_or_buried_via_is_on_the_layers_it_spans() {
        let via = |span| Via {
            id: Uuid::nil(),
            at: Pt::ORIGIN,
            diameter: 0.4,
            drill: 0.2,
            span,
            net: None,
        };
        let through = via(None);
        assert_eq!(through.kind(), ViaKind::Through);
        assert!(through.on(CopperLayer::Inner(2)) && through.on(CopperLayer::Bottom));
        let blind = via(Some([CopperLayer::Inner(1), CopperLayer::Top]));
        assert_eq!(blind.kind(), ViaKind::Blind);
        assert!(blind.on(CopperLayer::Top) && blind.on(CopperLayer::Inner(1)));
        assert!(!blind.on(CopperLayer::Inner(2)) && !blind.on(CopperLayer::Bottom));
        assert_eq!(blind.ends(4), (CopperLayer::Top, CopperLayer::Inner(1)));
        let buried = via(Some([CopperLayer::Inner(1), CopperLayer::Inner(2)]));
        assert_eq!(buried.kind(), ViaKind::Buried);
        assert!(!buried.on(CopperLayer::Top) && !buried.on(CopperLayer::Bottom));
        // On a board without those layers it doesn't fit.
        assert!(buried.fits(4) && !buried.fits(2));

        // Moving its ends: to the two faces makes it a through via again;
        // ends that meet change nothing.
        let mut v = via(None);
        assert!(v.set_end(1, CopperLayer::Inner(1), 4));
        assert_eq!(v.span, Some([CopperLayer::Top, CopperLayer::Inner(1)]));
        assert!(!v.set_end(0, CopperLayer::Inner(1), 4));
        assert!(v.set_end(0, CopperLayer::Bottom, 4));
        assert_eq!(v.span, Some([CopperLayer::Inner(1), CopperLayer::Bottom]));
        assert!(v.set_end(0, CopperLayer::Top, 4));
        assert_eq!(v.span, None);
    }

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
            ..BoardPlacement::default()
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
        board.zones.push(Zone::new("GND", CopperLayer::Inner(3)));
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
            ..BoardPlacement::default()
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
        // An unknown footprint is a 4 mm square about the placement.
        assert_eq!(
            board.bounds_of(&ids_placement, |_| None),
            Some(Rect::new(8.0, 18.0, 4.0, 4.0))
        );
        let both = board.bounds_of(&ids_both, |_| None).unwrap();
        assert_eq!((both.x, both.y), (8.0, 4.75));
        assert_eq!((both.max_x(), both.max_y()), (40.25, 22.0));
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
            ..BoardPlacement::default()
        };
        assert_eq!(placement.world(Pt::new(1.0, 0.0)), Pt::new(11.0, 0.0));
        placement.side = Some(CopperLayer::Bottom);
        assert_eq!(placement.world(Pt::new(1.0, 0.0)), Pt::new(9.0, 0.0));
        // Turned and on the bottom, a point comes back where it started.
        placement.rotation = 0.7;
        let p = Pt::new(1.5, -2.0);
        let back = placement.local(placement.world(p));
        assert!(back.distance(p) < 1e-9, "{back:?}");
    }
}
