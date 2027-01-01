//! The copper index: the board's copper (pads, track pieces and vias) filed
//! in a grid of squares, so finding what's near a piece of copper looks at
//! a few squares rather than at everything on the board.
//!
//! Each shape is filed under every square its outline, grown by `reach`,
//! touches: `reach` is the widest gap any two nets need, so anything close
//! enough to break a spacing rule shares a square with what it's close to.
//! A pad with a clearance of its own is filed that far out if it's farther.
//! Design Check's spacing rules ([`spacing`]) and routing use it.

mod marks;
pub(crate) mod rows;
mod shape;
pub(crate) mod spacing;
#[cfg(test)]
mod tests;

pub(crate) use marks::Marks;
pub use shape::{Item, Shape};

use std::sync::{Arc, OnceLock};

use crate::board::CopperLayer;
use crate::board_copper::{layer_bit, BoardCopper};
use crate::fast_hash::FastMap;
use crate::geometry::{Pt, Rect};

/// The side of each square, board millimetres.
const CELL: f64 = 2.5;

/// Up to how many pieces of copper aren't filed by [`CopperIndex::small`].
const FEW: usize = 200;

/// How much nearer than it may be copper can come out and still count as
/// clear, millimetres: what working it out rounds away. KiCad's DRC sees
/// half a micron.
pub(crate) const SLACK: f64 = 1e-4;

/// The board's copper, filed by where it is.
#[derive(Clone, Debug, Default)]
pub struct CopperIndex {
    pub shapes: Vec<Shape>,
    /// Not filed, as there are few: every one is looked at.
    flat: bool,
    squares: FastMap<(i64, i64), Vec<usize>>,
    /// Its shapes as [`Marks`], once asked for.
    marks: OnceLock<Arc<Marks>>,
}

/// Copper nearer a piece of track than its gap allows.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Clash {
    /// Which shape, in [`CopperIndex::shapes`].
    pub shape: usize,
    /// How far apart they are, millimetres (0 when they touch).
    pub has: f64,
    /// How far apart they need to be.
    pub needs: f64,
}

impl CopperIndex {
    /// The copper in `copper`, each shape filed `reach` millimetres past its
    /// edge.
    pub fn new(copper: &BoardCopper, reach: f64) -> Self {
        Self::filled(Self::default(), copper, reach)
    }

    /// The copper in `copper`, not filed if it's little. [`Self::near`] then
    /// gives only what's truly near, or within a pad's own clearance.
    pub fn small(copper: &BoardCopper) -> Self {
        let count = copper.pads.len() + copper.tracks.len() + copper.vias.len();
        let index = Self {
            flat: count <= FEW,
            ..Self::default()
        };
        Self::filled(index, copper, 0.0)
    }

    fn filled(mut index: Self, copper: &BoardCopper, reach: f64) -> Self {
        let nets = copper.net_of_group();
        let net_of = |i: usize| nets.get(&copper.group[i]).copied();
        for (p, pad) in copper.pads.iter().enumerate() {
            if pad.layers != 0 || (pad.unplated && pad.drill.is_some()) {
                index.add(Shape::pad(p, pad, copper.group[p], net_of(p)), reach);
            }
        }
        let base = copper.track_base();
        for (t, track) in copper.tracks.iter().enumerate() {
            for (piece, (a, b)) in track.segments().into_iter().enumerate() {
                let i = base + t;
                let shape = Shape::piece(
                    Item::Track { track: t, piece },
                    layer_bit(track.layer),
                    (a, b, track.width / 2.0),
                    (copper.group[i], net_of(i)),
                );
                index.add(shape, reach);
            }
        }
        let base = base + copper.tracks.len();
        for (v, via) in copper.vias.iter().enumerate() {
            let i = base + v;
            index.add(Shape::via(v, via, copper.group[i], net_of(i)), reach);
        }
        for (k, keepout) in copper.keepouts.iter().enumerate() {
            // Only those keeping tracks out are in the way of tracks; vias
            // check every keep-out themselves.
            if keepout.is_area() && keepout.tracks {
                index.add(Shape::keepout(k, keepout), reach);
            }
        }
        index
    }

    /// Its shapes, made from `copper`, to set beside another board's.
    pub(crate) fn marks(&self, copper: &BoardCopper) -> Arc<Marks> {
        let marks = || Arc::new(Marks::new(&self.shapes, copper));
        self.marks.get_or_init(marks).clone()
    }

    fn add(&mut self, shape: Shape, reach: f64) {
        let n = self.shapes.len();
        if !self.flat {
            let reach = reach.max(shape.clearance.unwrap_or(0.0));
            for square in squares(shape.bounds.inset(reach)) {
                self.squares.entry(square).or_default().push(n);
            }
        }
        self.shapes.push(shape);
    }

    /// The shapes on any of `layers` (a bitmask) filed near `area`, each
    /// once, in the order they were filed.
    pub fn near(&self, layers: u32, area: Rect) -> Vec<usize> {
        if self.flat {
            let area = area.inset(1e-6);
            let near = |(_, s): &(usize, &Shape)| {
                let own = s.clearance.unwrap_or(0.0);
                s.layers & layers != 0 && s.bounds.inset(own).intersects(&area)
            };
            return self
                .shapes
                .iter()
                .enumerate()
                .filter(near)
                .map(|(i, _)| i)
                .collect();
        }
        let mut found = Vec::with_capacity(64);
        for filed in squares(area).filter_map(|square| self.squares.get(&square)) {
            let on = |s: &usize| self.shapes[*s].layers & layers != 0;
            found.extend(filed.iter().copied().filter(on));
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Whether `is` says yes to any of the shapes [`Self::near`] gives, in no
    /// order, and maybe asked of one twice.
    pub(crate) fn any_near(
        &self,
        layers: u32,
        area: Rect,
        mut is: impl FnMut(&Shape) -> bool,
    ) -> bool {
        if self.flat {
            let mut near = self.near(layers, area).into_iter();
            return near.any(|s| is(&self.shapes[s]));
        }
        squares(area)
            .filter_map(|square| self.squares.get(&square))
            .flatten()
            .map(|s| &self.shapes[*s])
            .any(|shape| shape.layers & layers != 0 && is(shape))
    }

    /// The copper nearest a track piece `a`–`b`, `half` its width either
    /// side, on `layer`, that's closer than it may be: of the shapes `other`
    /// says aren't its own net, those nearer than the gap `needs` gives
    /// for them.
    pub fn clash(
        &self,
        layer: CopperLayer,
        (a, b, half): (Pt, Pt, f64),
        other: impl Fn(&Shape) -> bool,
        needs: impl Fn(&Shape) -> f64,
    ) -> Option<Clash> {
        let area = Rect::from_corners(a, b).inset(half);
        self.near(layer_bit(layer), area)
            .into_iter()
            .filter(|&s| other(&self.shapes[s]))
            .filter_map(|s| {
                let shape = &self.shapes[s];
                let has = (shape.distance_to_segment(a, b) - half).max(0.0);
                let needs = needs(shape);
                (has < needs - SLACK).then_some(Clash {
                    shape: s,
                    has,
                    needs,
                })
            })
            .min_by(|x, y| (x.has - x.needs).total_cmp(&(y.has - y.needs)))
    }
}

/// The squares `area` covers.
fn squares(area: Rect) -> impl Iterator<Item = (i64, i64)> {
    let at = |v: f64| (v / CELL).floor() as i64;
    let (x0, x1) = (at(area.min_x()), at(area.max_x()));
    let (y0, y1) = (at(area.min_y()), at(area.max_y()));
    (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
}
