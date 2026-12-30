//! PCB footprints: pads, drawing on the footprint's layers, text and
//! attributes, as kept in a library's `.ecadfoot` files.
//!
//! A footprint's layers are its own: the *front* is the face its part sits
//! on, the *back* the other. Placed on the board's bottom, its front lands on
//! the bottom and its back on the top.

use serde::{Deserialize, Serialize};

use crate::board::BoardPlacement;
use crate::geometry::{polygon_contains, Pt, Rect};
use crate::model::{Primitive, Size};
use crate::pad_polygon;
use crate::primitive::Extent;

/// The shape of a copper pad.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PadShape {
    #[default]
    Rect,
    RoundRect,
    Circle,
    Oval,
}

/// One copper pad of a footprint (or a bare hole).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    /// Matches the symbol's pin number; 0 for a mechanical pad.
    #[serde(default)]
    pub number: i32,
    pub shape: PadShape,
    pub center: Pt,
    pub size: Size,
    #[serde(default = "default_zero")]
    pub rotation: f64,
    /// Hole diameter for a through-hole pad (the narrower way, for a slot).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<f64>,
    /// A slot rather than a round hole: its width and length, along the
    /// pad's own axes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<Size>,
    /// Where the hole is from the pad's centre, along the pad's own axes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill_offset: Option<Pt>,
    /// On the footprint's far face (KiCad's B.Cu): the board's bottom when
    /// the footprint is on the top. Only for pads without a drill.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    /// A bare hole, `drill` across, with no copper (KiCad's np_thru_hole).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unplated: bool,
    /// A round-cornered pad's corner radius, as a fraction of its shorter
    /// side (KiCad's `roundrect_rratio`; 0.25 when not given).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roundrect_ratio: Option<f64>,
    /// How far the solder-mask opening reaches past the copper, when the
    /// pad sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_margin: Option<f64>,
    /// How far the paste reaches past the copper (usually negative), when
    /// the pad sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_margin: Option<f64>,
    /// The paste margin as a fraction of the pad's size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_ratio: Option<f64>,
    /// The gap other nets' copper keeps from this pad, or from a bare hole's
    /// edge, millimetres, in place of the nets' own: wider or narrower
    /// (KiCad's local clearance, the footprint's where the pad has none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    /// No solder paste on this surface-mount pad.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_paste: bool,
    /// No opening in the solder mask over this pad.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_mask: bool,
    /// Round notches cut out of the copper, keeping it clear of a hole
    /// beside or under it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cuts: Vec<PadCut>,
    /// The copper's own outline, for a pad that's none of the shapes (a
    /// KiCad custom pad): its corners from the pad's centre, along the pad's
    /// own axes. `shape` is then `Rect` and `size` the outline's box, which
    /// needn't have the pad's centre in its middle. Empty for other pads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub polygon: Vec<Pt>,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

/// A round notch cut out of a pad's copper.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PadCut {
    /// Its centre, from the pad's centre, footprint millimetres (not
    /// turned with the pad).
    pub at: Pt,
    pub radius: f64,
}

/// One of a footprint's drawing layers, on its front or back.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FootprintLayer {
    /// Printed on the board.
    Silk,
    /// The part's own outline, for assembly drawings.
    Fab,
    /// The area to keep clear around the part.
    Courtyard,
    /// Notes and drawings for people (KiCad's user layers).
    User,
}

/// A line, shape or curve on one of a footprint's layers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FootprintGraphic {
    pub layer: FootprintLayer,
    /// On the footprint's back rather than its front.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    /// In footprint millimetres.
    pub item: Primitive,
}

/// What a footprint's text shows.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FootprintTextKind {
    /// The part's reference (R12).
    Reference,
    /// The part's value (100kΩ).
    Value,
    /// Text of its own.
    User,
}

/// Text on a footprint: where its part's reference or value goes, or a note.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FootprintText {
    pub kind: FootprintTextKind,
    /// As written in the footprint (KiCad's `REF**`, `%R`, `${REFERENCE}`).
    #[serde(default)]
    pub text: String,
    /// The text's centre, in footprint millimetres.
    pub at: Pt,
    /// Anticlockwise, radians.
    #[serde(default = "default_zero")]
    pub rotation: f64,
    /// Letter height, in millimetres.
    #[serde(default = "default_text_size")]
    pub size: f64,
    pub layer: FootprintLayer,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

impl FootprintText {
    /// Whether it stands for the part's reference.
    pub fn is_reference(&self) -> bool {
        self.kind == FootprintTextKind::Reference
            || matches!(self.text.trim(), "%R" | "${REFERENCE}")
    }

    /// Whether it stands for the part's value.
    pub fn is_value(&self) -> bool {
        self.kind == FootprintTextKind::Value || matches!(self.text.trim(), "%V" | "${VALUE}")
    }

    /// What it shows: the part's reference or value (`labels`) for the
    /// reference and value texts and for KiCad's `%R`, `${REFERENCE}`, `%V`
    /// and `${VALUE}`; any other text as written. `None` when it's the
    /// reference or value and there's no part to take them from.
    pub fn shown(&self, labels: Option<(&str, &str)>) -> Option<String> {
        let words = self.text.trim();
        if self.is_reference() {
            labels.map(|l| l.0.to_string())
        } else if self.is_value() {
            labels.map(|l| l.1.to_string())
        } else if words.is_empty() {
            None
        } else {
            Some(words.to_string())
        }
    }
}

/// What kind of part a footprint is for, and what it's left out of.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FootprintAttributes {
    /// A through-hole part (otherwise surface-mount, or neither).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub through_hole: bool,
    /// Only on the board (a logo, a mounting hole): no part is fitted.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub board_only: bool,
    /// Left out of the bill of materials.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_bom: bool,
    /// Left out of the pick-and-place positions file.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_positions: bool,
    /// Do not fit (KiCad's `dnp`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_fitted: bool,
}

impl FootprintAttributes {
    pub fn is_default(&self) -> bool {
        *self == FootprintAttributes::default()
    }
}

/// A PCB footprint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Footprint {
    pub name: String,
    pub description: String,
    pub pads: Vec<Pad>,
    /// Lines, shapes and curves on the footprint's layers.
    pub graphics: Vec<FootprintGraphic>,
    /// Where the reference and value go, and any other text.
    pub texts: Vec<FootprintText>,
    #[serde(skip_serializing_if = "FootprintAttributes::is_default")]
    pub attributes: FootprintAttributes,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

fn default_zero() -> f64 {
    0.0
}

fn default_text_size() -> f64 {
    1.0
}

impl Pad {
    /// Whether the copper of this one-faced pad is on the board's bottom,
    /// with its footprint placed by `placement`.
    pub fn on_bottom(&self, placement: &BoardPlacement) -> bool {
        placement.is_bottom() != self.back
    }

    /// The pad as a rectangle, centred on the origin, before rotation.
    pub(crate) fn rect_corners(&self) -> [Pt; 4] {
        let hw = self.size.0 / 2.0;
        let hh = self.size.1 / 2.0;
        let mid = self.box_center();
        [
            mid + Pt::new(-hw, -hh),
            mid + Pt::new(hw, -hh),
            mid + Pt::new(hw, hh),
            mid + Pt::new(-hw, hh),
        ]
    }

    /// The middle of the box round the copper, from the pad's centre along
    /// its own axes: the centre itself, but for a polygon's.
    fn box_center(&self) -> Pt {
        if self.polygon.is_empty() {
            Pt::ORIGIN
        } else {
            pad_polygon::bounds(&self.polygon).center()
        }
    }

    /// The radius of the circle round the pad's centre that its copper
    /// holds, notches left out of account.
    pub fn inner_radius(&self) -> f64 {
        if self.polygon.is_empty() {
            self.size.0.min(self.size.1) / 2.0
        } else if polygon_contains(&self.polygon, Pt::ORIGIN) {
            pad_polygon::edge_distance(&self.polygon, Pt::ORIGIN)
        } else {
            0.0
        }
    }

    /// Make it one of the plain shapes: a polygon pad becomes that shape in
    /// the box round it, its hole staying where it is.
    pub fn set_shape(&mut self, shape: PadShape) {
        self.shape = shape;
        let moved = self.box_center();
        self.polygon.clear();
        if moved != Pt::ORIGIN {
            self.center += moved.rotated(self.rotation, Pt::ORIGIN);
            if self.drill.is_some() {
                self.drill_offset = Some(self.drill_offset.unwrap_or(Pt::ORIGIN) - moved);
            }
        }
    }

    /// Set its width and height; a polygon is stretched to them.
    pub fn resize(&mut self, size: Size) {
        let (x, y) = (size.0 / self.size.0, size.1 / self.size.1);
        for p in &mut self.polygon {
            *p = Pt::new(p.x * x, p.y * y);
        }
        self.size = size;
    }

    /// The pad's outline in footprint millimetres, rotated by the pad and
    /// placed at its centre.
    pub fn outline(&self, steps: usize) -> Vec<Pt> {
        let local: Vec<Pt> = match self.shape {
            _ if !self.polygon.is_empty() => self.polygon.clone(),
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

    /// The pad's copper in footprint millimetres: its outline less its
    /// notches, as shapes (each an outline, then any holes in it).
    pub fn copper(&self, steps: usize) -> Vec<Vec<Vec<Pt>>> {
        let outline = self.outline(steps);
        let circles: Vec<(Pt, f64)> = self
            .cuts
            .iter()
            .map(|cut| (self.center + cut.at, cut.radius))
            .collect();
        cut_circles(&outline, &circles)
    }

    /// How far the pad's copper is from `p`, footprint millimetres (0
    /// inside it), notches left out of account.
    pub fn distance_to(&self, p: Pt, steps: usize) -> f64 {
        if self.contains(p) {
            return 0.0;
        }
        let outline = self.outline(steps);
        let n = outline.len();
        (0..n)
            .map(|i| {
                crate::geometry::Geometry::distance_to_segment(p, outline[i], outline[(i + 1) % n])
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Whether the pad's copper covers `p` (footprint millimetres).
    pub fn contains(&self, p: Pt) -> bool {
        let q = (p - self.center).rotated(-self.rotation, Pt::ORIGIN);
        let (hw, hh) = (self.size.0 / 2.0, self.size.1 / 2.0);
        match self.shape {
            _ if !self.polygon.is_empty() => polygon_contains(&self.polygon, q),
            PadShape::Circle => q.distance(Pt::ORIGIN) <= hw.min(hh),
            PadShape::Oval => (q.x / hw).powi(2) + (q.y / hh).powi(2) <= 1.0,
            PadShape::Rect | PadShape::RoundRect => q.x.abs() <= hw && q.y.abs() <= hh,
        }
    }

    /// Where the hole is, in footprint millimetres.
    pub fn hole_center(&self) -> Pt {
        let offset = self.drill_offset.unwrap_or(Pt::ORIGIN);
        self.center + offset.rotated(self.rotation, Pt::ORIGIN)
    }

    /// A slot's two end centres, in footprint millimetres: the hole runs
    /// between them, `drill` wide. `None` for a round hole.
    pub fn slot_ends(&self) -> Option<(Pt, Pt)> {
        let slot = self.slot?;
        let (width, length) = (slot.0.min(slot.1), slot.0.max(slot.1));
        let half = (length - width) / 2.0;
        let along = if slot.0 >= slot.1 {
            Pt::new(half, 0.0)
        } else {
            Pt::new(0.0, half)
        };
        let turned = along.rotated(self.rotation, Pt::ORIGIN);
        let c = self.hole_center();
        Some((c - turned, c + turned))
    }

    /// How far the solder-mask opening reaches past the copper; `None` for
    /// no opening. 0.05 mm unless the pad says otherwise.
    pub fn mask_grow(&self) -> Option<f64> {
        (!self.no_mask).then(|| self.mask_margin.unwrap_or(0.05))
    }

    /// How far the paste reaches past the copper (negative to hold it back)
    /// on a surface-mount pad; `None` for no paste. The ratio is of the pad's
    /// shorter side.
    pub fn paste_grow(&self) -> Option<f64> {
        if self.drill.is_some() || self.no_paste {
            return None;
        }
        let ratio = self.paste_ratio.unwrap_or(0.0) * self.size.0.min(self.size.1);
        Some(self.paste_margin.unwrap_or(0.0) + ratio)
    }

    /// A round-cornered pad's corner radius.
    pub fn corner_radius(&self) -> f64 {
        self.roundrect_ratio.unwrap_or(0.25) * self.size.0.min(self.size.1)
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

/// How many pads [`Footprint::notch_pads_clear_of_holes`] notched, and
/// how many it couldn't (a hole under the pad's middle).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Notched {
    pub notched: usize,
    pub not: usize,
}

impl Footprint {
    /// The copper pads that come within `clearance` of one of the
    /// footprint's bare round holes, not already notched clear of it: each
    /// pad's index and the hole's centre and radius.
    pub fn pads_over_holes(&self, clearance: f64) -> Vec<(usize, Pt, f64)> {
        let holes: Vec<(Pt, f64)> = self
            .pads
            .iter()
            .filter(|pad| pad.unplated && pad.slot.is_none())
            .filter_map(|pad| Some((pad.hole_center(), pad.drill? / 2.0)))
            .collect();
        let mut found = Vec::new();
        for (i, pad) in self.pads.iter().enumerate() {
            if pad.unplated {
                continue;
            }
            for &(at, r) in &holes {
                let cleared = pad.cuts.iter().any(|cut| {
                    let centre = pad.center + cut.at;
                    cut.radius - centre.distance(at) >= r + clearance - 1e-6
                });
                if !cleared && pad.distance_to(at, 32) < r + clearance - 1e-6 {
                    found.push((i, at, r));
                }
            }
        }
        found
    }

    /// Cut a round notch out of each copper pad that comes within
    /// `clearance` of one of the footprint's bare round holes: the hole's
    /// radius plus `clearance`, round the hole. A pad whose middle the
    /// notch would take is left as it is.
    pub fn notch_pads_clear_of_holes(&mut self, clearance: f64) -> Notched {
        let mut done = Notched::default();
        let mut notched = std::collections::HashSet::new();
        let mut not = std::collections::HashSet::new();
        for (i, at, r) in self.pads_over_holes(clearance) {
            let pad = &mut self.pads[i];
            let radius = r + clearance;
            if pad.center.distance(at) < radius {
                not.insert(i);
                continue;
            }
            let offset = at - pad.center;
            match pad
                .cuts
                .iter_mut()
                .find(|cut| cut.at.distance(offset) < 1e-6)
            {
                Some(cut) => cut.radius = cut.radius.max(radius),
                None => pad.cuts.push(PadCut { at: offset, radius }),
            }
            notched.insert(i);
        }
        done.notched = notched.len();
        done.not = not.difference(&notched).count();
        done
    }

    /// The box a placement stands in for when its footprint can't be found,
    /// in footprint millimetres.
    pub const MISSING: Rect = Rect::new(-2.0, -2.0, 4.0, 4.0);

    /// The drawing on `layer`, on the footprint's back or front.
    pub fn graphics_on(
        &self,
        layer: FootprintLayer,
        back: bool,
    ) -> impl Iterator<Item = &Primitive> + '_ {
        self.graphics
            .iter()
            .filter(move |g| g.layer == layer && g.back == back)
            .map(|g| &g.item)
    }

    /// The silkscreen on the footprint's front.
    pub fn silk(&self) -> impl Iterator<Item = &Primitive> + '_ {
        self.graphics_on(FootprintLayer::Silk, false)
    }

    /// The bounds of the pads and silkscreen (both faces), in footprint
    /// millimetres.
    pub fn bounds(&self) -> Rect {
        let silk = self
            .graphics
            .iter()
            .filter(|g| g.layer == FootprintLayer::Silk)
            .map(|g| g.item.bounds());
        self.pads
            .iter()
            .map(Pad::bounds)
            .chain(silk)
            .reduce(|a, b| a.union(b))
            .unwrap_or(Rect::new(-1.0, -1.0, 2.0, 2.0))
    }

    /// The courtyard on the footprint's back (or front): the area its part
    /// keeps clear on that face. `None` if it has none there.
    pub fn courtyard(&self, back: bool) -> Option<Rect> {
        // The outline itself, not widened by its stroke: courtyards that
        // only touch don't overlap.
        self.graphics_on(FootprintLayer::Courtyard, back)
            .map(Primitive::outline_bounds)
            .reduce(|a, b| a.union(b))
    }

    /// The area to keep other parts out of: the courtyard (both faces), or
    /// the pads and silkscreen for a footprint without one.
    pub fn keep_out(&self) -> Rect {
        match (self.courtyard(false), self.courtyard(true)) {
            (Some(a), Some(b)) => a.union(b),
            (Some(r), None) | (None, Some(r)) => r,
            (None, None) => self.bounds(),
        }
    }

    /// The footprint's bounds on the board, after the placement's turn/mirror.
    pub fn placed_bounds(&self, placement: &BoardPlacement) -> Rect {
        placement.world_rect(self.bounds())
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

/// `outline` less the round `circles` (centre, radius), as shapes: each an
/// outline, then any holes in it.
pub fn cut_circles(outline: &[Pt], circles: &[(Pt, f64)]) -> Vec<Vec<Vec<Pt>>> {
    use i_overlay::core::fill_rule::FillRule;
    use i_overlay::core::overlay_rule::OverlayRule;
    use i_overlay::float::single::SingleFloatOverlay;

    use crate::pour::outlines::{circle, polygon};

    if circles.is_empty() {
        return vec![vec![outline.to_vec()]];
    }
    let subject: Vec<Vec<[f64; 2]>> = vec![polygon(outline)];
    let clip: Vec<Vec<[f64; 2]>> = circles.iter().map(|(c, r)| circle(*c, *r)).collect();
    let shapes: Vec<Vec<Vec<[f64; 2]>>> =
        subject.overlay(&clip, OverlayRule::Difference, FillRule::NonZero);
    shapes
        .into_iter()
        .map(|shape| {
            shape
                .into_iter()
                .map(|contour| contour.into_iter().map(|[x, y]| Pt::new(x, y)).collect())
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::CopperLayer;
    use crate::model::PrimitiveKind;
    use uuid::Uuid;

    #[test]
    fn pad_outline_bounds_and_face() {
        let pad = Pad {
            number: 1,
            size: Size::new(2.0, 1.0),
            ..Pad::default()
        };
        let mut placement = BoardPlacement {
            id: Uuid::nil(),
            part: Uuid::nil(),
            footprint: String::new(),
            offset: Pt::ORIGIN,
            rotation: 0.0,
            side: None,
            ..BoardPlacement::default()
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

    #[test]
    fn a_pad_covers_its_own_shape() {
        let rect = Pad {
            center: Pt::new(1.0, 0.0),
            size: Size::new(2.0, 1.0),
            rotation: std::f64::consts::FRAC_PI_2,
            ..Pad::default()
        };
        // Turned upright: 1 wide, 2 tall about (1, 0).
        assert!(rect.contains(Pt::new(1.0, 0.9)));
        assert!(!rect.contains(Pt::new(1.8, 0.0)));
        let round = Pad {
            shape: PadShape::Circle,
            size: Size::new(2.0, 2.0),
            ..Pad::default()
        };
        assert!(round.contains(Pt::new(0.7, 0.7)));
        assert!(!round.contains(Pt::new(0.8, 0.8)));
    }

    #[test]
    fn an_offset_hole_turns_with_its_pad() {
        let pad = Pad {
            center: Pt::new(5.0, 0.0),
            drill: Some(1.0),
            drill_offset: Some(Pt::new(1.0, 0.0)),
            rotation: std::f64::consts::FRAC_PI_2,
            ..Pad::default()
        };
        let hole = pad.hole_center();
        assert!((hole.x - 5.0).abs() < 1e-9 && (hole.y - 1.0).abs() < 1e-9);
    }

    #[test]
    fn slots_run_along_their_long_side_and_margins_have_defaults() {
        let pad = Pad {
            center: Pt::new(2.0, 0.0),
            size: Size::new(2.0, 3.0),
            drill: Some(1.0),
            slot: Some(Size::new(1.0, 2.0)),
            ..Pad::default()
        };
        assert_eq!(
            pad.slot_ends(),
            Some((Pt::new(2.0, -0.5), Pt::new(2.0, 0.5)))
        );
        assert_eq!(pad.paste_grow(), None);
        assert_eq!(pad.mask_grow(), Some(0.05));

        let smd = Pad {
            size: Size::new(1.0, 2.0),
            paste_margin: Some(-0.05),
            paste_ratio: Some(-0.1),
            mask_margin: Some(0.0),
            roundrect_ratio: Some(0.1),
            ..Pad::default()
        };
        assert!((smd.paste_grow().unwrap() + 0.15).abs() < 1e-9);
        assert_eq!(smd.mask_grow(), Some(0.0));
        assert!((smd.corner_radius() - 0.1).abs() < 1e-9);
        let bare = Pad {
            no_paste: true,
            no_mask: true,
            ..Pad::default()
        };
        assert_eq!((bare.paste_grow(), bare.mask_grow()), (None, None));
    }

    #[test]
    fn layers_keep_their_faces_apart() {
        let line = |x: f64| {
            Primitive::new(
                PrimitiveKind::Line,
                vec![Pt::new(x, 0.0), Pt::new(x + 1.0, 0.0)],
            )
        };
        let footprint = Footprint {
            graphics: vec![
                FootprintGraphic {
                    layer: FootprintLayer::Silk,
                    back: false,
                    item: line(0.0),
                },
                FootprintGraphic {
                    layer: FootprintLayer::Silk,
                    back: true,
                    item: line(10.0),
                },
                FootprintGraphic {
                    layer: FootprintLayer::Fab,
                    back: false,
                    item: line(20.0),
                },
            ],
            ..Footprint::default()
        };
        assert_eq!(footprint.silk().count(), 1);
        assert_eq!(footprint.graphics_on(FootprintLayer::Silk, true).count(), 1);
        // Bounds take in both faces' silkscreen, but not the fab drawing.
        let b = footprint.bounds();
        assert!(b.x <= 0.0 && b.max_x() >= 11.0 && b.max_x() < 20.0);
    }
}
