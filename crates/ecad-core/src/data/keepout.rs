//! Keep-out areas: places on the board where tracks, vias, pours or parts
//! may not go (under an antenna, round a mounting hole, where a connector
//! or a heatsink sits). Each is an outline on one copper layer or on all of
//! them, saying what it keeps out.
//!
//! The routers treat them as obstacles (through the copper index, as
//! [`crate::copper_index::Item::Keepout`]), pours fill round them, and
//! Design Check reports anything inside one as an error
//! (`crate::checks::keepout`).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::board::{layer_bit, CopperLayer};
use crate::geometry::{polygon_contains, segment_distance, Geometry};
use crate::geometry::{Pt, Rect};

/// A keep-out area.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keepout {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    /// What it's for ("Antenna"); may be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Its outline, board millimetres.
    pub outline: Vec<Pt>,
    /// The copper layer it's on; `None` for every layer. For parts, the top
    /// or bottom layer means parts on that side, an inner layer none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<CopperLayer>,
    #[serde(default = "yes")]
    pub tracks: bool,
    #[serde(default = "yes")]
    pub vias: bool,
    #[serde(default = "yes")]
    pub pours: bool,
    #[serde(default = "yes")]
    pub parts: bool,
    /// Whether it stands for a hole cut in the board, where the board's
    /// copper is worked out ([`crate::board_edge::Cutout::keepout`]). Never
    /// a keep-out that's saved.
    #[serde(skip)]
    pub hole: bool,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

fn yes() -> bool {
    true
}

impl Keepout {
    /// A keep-out over `outline` on every layer, keeping everything out.
    pub fn new(outline: Vec<Pt>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: String::new(),
            outline,
            layer: None,
            tracks: true,
            vias: true,
            pours: true,
            parts: true,
            hole: false,
            extra: Default::default(),
        }
    }

    /// Whether it applies on copper layer `layer`.
    pub fn on(&self, layer: CopperLayer) -> bool {
        self.layer.is_none_or(|own| own == layer)
    }

    /// The copper layers it's on, as a bitmask.
    pub fn layer_bits(&self) -> u32 {
        self.layer.map_or(u32::MAX, layer_bit)
    }

    /// Whether it keeps out parts on the bottom side (`bottom`) or the top.
    pub fn on_side(&self, bottom: bool) -> bool {
        match self.layer {
            None => true,
            Some(CopperLayer::Top) => !bottom,
            Some(CopperLayer::Bottom) => bottom,
            Some(CopperLayer::Inner(_)) => false,
        }
    }

    /// Whether it has an outline to keep anything out of.
    pub fn is_area(&self) -> bool {
        self.outline.len() >= 3
    }

    /// What it keeps out, in words: "tracks, vias and pours".
    pub fn keeps_out(&self) -> String {
        let names: Vec<&str> = [
            (self.tracks, "tracks"),
            (self.vias, "vias"),
            (self.pours, "pours"),
            (self.parts, "parts"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        match names.as_slice() {
            [] => "nothing".into(),
            [one] => (*one).into(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    }

    /// "the keep-out “Antenna”", or "a keep-out".
    pub fn title(&self) -> String {
        let what = if self.hole { "cut-out" } else { "keep-out" };
        if self.name.trim().is_empty() {
            format!("a {what}")
        } else {
            format!("the {what} “{}”", self.name.trim())
        }
    }

    /// Its bounding box.
    pub fn bounds(&self) -> Rect {
        let first = self.outline.first().copied().unwrap_or(Pt::ORIGIN);
        self.outline[1..]
            .iter()
            .fold(Rect::from_corners(first, first), |r, p| {
                r.union(Rect::from_corners(*p, *p))
            })
    }

    /// Whether `p` is inside it.
    pub fn contains(&self, p: Pt) -> bool {
        self.is_area() && polygon_contains(&self.outline, p)
    }

    /// How far `p` is from it: 0 on or inside it.
    pub fn distance_to(&self, p: Pt) -> f64 {
        if !self.is_area() {
            return f64::MAX;
        }
        if polygon_contains(&self.outline, p) {
            return 0.0;
        }
        Geometry::distance_to_ring(p, &self.outline)
    }

    /// How far the segment `a`–`b` is from it: 0 when it touches or is
    /// inside.
    pub fn distance_to_segment(&self, a: Pt, b: Pt) -> f64 {
        if !self.is_area() {
            return f64::MAX;
        }
        if self.contains(a) || self.contains(b) {
            return 0.0;
        }
        self.edges()
            .map(|(c, d)| segment_distance(a, b, c, d))
            .fold(f64::MAX, f64::min)
    }

    /// Whether it overlaps the rectangle `r`.
    pub fn overlaps(&self, r: Rect) -> bool {
        let b = self.bounds();
        let apart = b.max_x() < r.min_x()
            || r.max_x() < b.min_x()
            || b.max_y() < r.min_y()
            || r.max_y() < b.min_y();
        if !self.is_area() || apart {
            return false;
        }
        let corners = [
            Pt::new(r.min_x(), r.min_y()),
            Pt::new(r.max_x(), r.min_y()),
            Pt::new(r.max_x(), r.max_y()),
            Pt::new(r.min_x(), r.max_y()),
        ];
        corners.iter().any(|c| self.contains(*c))
            || self.outline.iter().any(|p| r.contains(*p))
            || (0..4).any(|i| self.distance_to_segment(corners[i], corners[(i + 1) % 4]) <= 0.0)
    }

    fn edges(&self) -> impl Iterator<Item = (Pt, Pt)> + '_ {
        let n = self.outline.len();
        (0..n).map(move |i| (self.outline[i], self.outline[(i + 1) % n]))
    }
}

/// Whether a via `radius` across at `p` is clear of every keep-out that
/// keeps vias out.
pub fn via_clear(keepouts: &[Keepout], p: Pt, radius: f64) -> bool {
    keepouts
        .iter()
        .filter(|k| k.vias)
        .all(|k| k.distance_to(p) >= radius - 1e-6)
}

/// Whether `p` is in a keep-out that keeps parts out on that side.
pub fn keeps_parts_from(keepouts: &[Keepout], area: Rect, bottom: bool) -> bool {
    keepouts
        .iter()
        .any(|k| k.parts && k.on_side(bottom) && k.overlaps(area))
}
