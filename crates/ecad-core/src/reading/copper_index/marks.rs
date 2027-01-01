//! A board's copper as marks to set beside another's: which pieces two
//! boards don't share, found without comparing every pair.

use super::{Item, Shape};
use crate::board_copper::BoardCopper;
use crate::fnv::Fnv;
use crate::geometry::{Pt, Rect};

/// One piece of copper: a hash of all that routing goes by of it, and the
/// box round it.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    hash: u64,
    bounds: Rect,
    /// A pad, or a keep-out: those aren't routed.
    fixed: bool,
}

/// Every piece of copper on a board, by hash.
#[derive(Clone, Debug)]
pub(crate) struct Marks {
    all: Vec<Mark>,
    /// Of them all in the order they're filed, which breaks ties.
    in_order: u64,
}

impl Marks {
    /// Those of `shapes`, filed from `copper`.
    pub(super) fn new(shapes: &[Shape], copper: &BoardCopper) -> Self {
        let mut in_order = Fnv::new();
        let mut all: Vec<Mark> = shapes
            .iter()
            .map(|shape| {
                let hash = hash_of(shape, copper);
                in_order.eat(hash);
                Mark {
                    hash,
                    bounds: shape.bounds,
                    fixed: matches!(shape.item, Item::Pad(_) | Item::Keepout(_)),
                }
            })
            .collect();
        all.sort_unstable_by_key(|mark| mark.hash);
        Self {
            all,
            in_order: in_order.finish(),
        }
    }

    /// Whether `other` is the same copper, filed in the same order.
    pub(crate) fn same_in_order(&self, other: &Self) -> bool {
        self.in_order == other.in_order && self.all.len() == other.all.len()
    }

    /// Whether every piece only one of `self` and `other` has is a track or
    /// via, and `may` says its box may differ.
    pub(crate) fn differ(&self, other: &Self, may: impl Fn(Rect) -> bool) -> bool {
        let may = |mark: &Mark| !mark.fixed && may(mark.bounds);
        let (mut a, mut b) = (self.all.as_slice(), other.all.as_slice());
        while let (Some((x, a_rest)), Some((y, b_rest))) = (a.split_first(), b.split_first()) {
            if x.hash == y.hash {
                (a, b) = (a_rest, b_rest);
            } else if x.hash < y.hash {
                if !may(x) {
                    return false;
                }
                a = a_rest;
            } else {
                if !may(y) {
                    return false;
                }
                b = b_rest;
            }
        }
        a.iter().chain(b).all(may)
    }
}

/// A hash of `shape`'s outline, layers and net, and what its item adds: how
/// it's drilled, and whether it's plated.
fn hash_of(shape: &Shape, copper: &BoardCopper) -> u64 {
    let mut hash = Fnv::new();
    let mut eat = |value: f64| hash.eat(value.to_bits());
    shape.outline_to(&mut eat);
    match shape.item {
        Item::Pad(p) => {
            let pad = &copper.pads[p];
            eat(1.0);
            eat(pad.drill.unwrap_or(-1.0));
            eat(f64::from(u8::from(pad.unplated)));
            eat(f64::from(u8::from(pad.slot.is_some())));
            eat(pad.clearance.unwrap_or(-1.0));
            for p in [pad.hole, pad.center] {
                eat(p.x);
                eat(p.y);
            }
        }
        Item::Track { .. } => eat(2.0),
        Item::Via(v) => {
            eat(3.0);
            eat(copper.vias[v].drill);
            eat(copper.vias[v].diameter);
        }
        Item::Keepout(_) => eat(4.0),
    }
    hash.eat(u64::from(shape.layers));
    hash.eat(shape.net.map_or(u64::MAX, |net| net as u64));
    hash.finish()
}

impl Shape {
    /// The numbers its outline is made of, handed to `eat`.
    fn outline_to(&self, eat: &mut dyn FnMut(f64)) {
        use super::shape::Outline;
        let mut points = |all: &[Pt], more: f64| {
            all.iter().for_each(|p| {
                eat(p.x);
                eat(p.y);
            });
            eat(more);
        };
        match &self.outline {
            Outline::Piece { a, b, half } => points(&[*a, *b], *half),
            Outline::Round { centre, radius } => points(&[*centre], *radius),
            Outline::Corners(corners) => points(corners, -1.0),
            Outline::Area(outline) => points(outline, -2.0),
        }
    }
}
