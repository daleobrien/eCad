//! The ways Compare orders many connections (P6, R2), as sequencers.

use super::stage::Sequencer;
use crate::board::{Board, CopperLayer};
use crate::connections::End;
use crate::geometry::Pt;
use crate::topo::LayerPaint;

fn length((a, b): &(End, End)) -> f64 {
    a.at.distance(b.at)
}

fn shortest_first(wanted: &[(End, End)]) -> Vec<(End, End)> {
    let mut order = wanted.to_vec();
    order.sort_by(|a, b| length(a).total_cmp(&length(b)));
    order
}

/// The short hops first, so they take the direct ways.
pub struct ShortestFirst;

impl Sequencer for ShortestFirst {
    fn name(&self) -> &'static str {
        "Shortest first"
    }

    fn order(&self, _board: &Board, wanted: &[(End, End)]) -> Vec<(End, End)> {
        shortest_first(wanted)
    }
}

/// The long runs first, so they get the open space.
pub struct LongestFirst;

impl Sequencer for LongestFirst {
    fn name(&self) -> &'static str {
        "Longest first"
    }

    fn order(&self, _board: &Board, wanted: &[(End, End)]) -> Vec<(End, End)> {
        let mut order = wanted.to_vec();
        order.sort_by(|a, b| length(b).total_cmp(&length(a)));
        order
    }
}

/// Every track steered onto the bottom layer, leaving the top for parts
/// and short hops.
pub struct BottomFirst;

impl Sequencer for BottomFirst {
    fn name(&self) -> &'static str {
        "Bottom first"
    }

    fn applies(&self, layers: usize) -> bool {
        layers >= 2
    }

    fn order(&self, _board: &Board, wanted: &[(End, End)]) -> Vec<(End, End)> {
        shortest_first(wanted)
    }

    fn paint(&self, board: &Board) -> Option<LayerPaint> {
        // Covering the whole board.
        let bounds = board
            .outline
            .iter()
            .fold(None::<(Pt, Pt)>, |b, p| {
                Some(match b {
                    None => (*p, *p),
                    Some((lo, hi)) => (
                        Pt::new(lo.x.min(p.x), lo.y.min(p.y)),
                        Pt::new(hi.x.max(p.x), hi.y.max(p.y)),
                    ),
                })
            })
            .unwrap_or((Pt::ORIGIN, Pt::ORIGIN));
        Some(LayerPaint {
            stroke: vec![bounds.0, bounds.1],
            radius: bounds.0.distance(bounds.1) + 1.0,
            layer: CopperLayer::Bottom,
        })
    }
}

static SEQUENCERS: [&dyn Sequencer; 3] = [&ShortestFirst, &LongestFirst, &BottomFirst];

/// Every way of ordering, in the order Compare tries them.
pub fn sequencers() -> &'static [&'static dyn Sequencer] {
    &SEQUENCERS
}
