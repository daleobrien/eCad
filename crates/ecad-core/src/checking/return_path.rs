//! Return paths (P8): a fast signal's current comes back in the plane
//! beneath its track, right under it. Where the track crosses a split in
//! that plane (from one pour's copper to another's, or another net's), or
//! runs off the plane's edge, the return current has to go round: the loop
//! grows, and the signal rings and radiates. Design Check warns.
//!
//! High-speed nets are those of the High-speed and Clock classes, and the
//! nets of differential pairs. The plane is each copper layer next to the
//! track's in the stack, where it has a pour of another net under some of
//! the track. The track is followed in small steps; a small hole in the
//! same copper (a via's clearance) is no split.

use std::collections::HashSet;

use crate::board::{Board, CopperLayer, Track};
use crate::board_copper::{BoardCopper, Problem};
use crate::checks::Rule;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::net_props::BaseClass;
use crate::netlist::Netlist;
use crate::pour::{piece_contains, Fill};
use crate::rules::{class_of, guessed_base};

/// A piece of fill: its outline, then its holes.
type Piece = Vec<Vec<Pt>>;

/// How far apart the points followed along a track are, millimetres.
const STEP: f64 = 0.1;
/// Off the plane for longer than this is running off its edge, not a hole
/// in it (a via's or pin's clearance), millimetres.
const OFF: f64 = 3.0;

/// Where a track's return path is broken.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Break {
    /// It crosses from one piece of plane to another at this point.
    Split(Pt),
    /// It runs off the plane's edge here.
    Leaves(Pt),
}

impl Break {
    pub fn at(self) -> Pt {
        match self {
            Break::Split(p) | Break::Leaves(p) => p,
        }
    }
}

/// The nets whose return paths matter: High-speed and Clock nets and
/// differential pairs.
pub fn fast_nets(drawing: &Drawing, netlist: &Netlist) -> HashSet<usize> {
    let mut out: HashSet<usize> = netlist
        .nets
        .iter()
        .enumerate()
        .filter(|(_, net)| {
            let (_, base) = class_of(drawing, &net.name, guessed_base(drawing, net));
            matches!(base, BaseClass::HighSpeed | BaseClass::Clock)
        })
        .map(|(i, _)| i)
        .collect();
    for (a, b) in crate::lengths::pairs(drawing, netlist) {
        out.insert(a);
        out.insert(b);
    }
    out
}

/// The first break in the return path of a track along `points`, over the
/// plane made of `plane`'s copper (one layer's fills); `None` where it
/// stays on one piece of plane, or isn't over the plane at all.
pub fn first_break(points: &[Pt], plane: &[&Fill]) -> Option<Break> {
    // Each piece of plane with its bounds, to skip most quickly.
    let pieces: Vec<(&Piece, (Pt, Pt))> = plane
        .iter()
        .flat_map(|fill| fill.shapes.iter())
        .filter(|shape| !shape.is_empty() && !shape[0].is_empty())
        .map(|shape| (shape, bounds(&shape[0])))
        .collect();
    let under = |p: Pt| {
        pieces.iter().position(|(shape, (lo, hi))| {
            p.x >= lo.x && p.y >= lo.y && p.x <= hi.x && p.y <= hi.y && piece_contains(shape, p)
        })
    };
    // Runs of the same piece (or none), with where they start and end and
    // how long they are.
    let mut runs: Vec<(Option<usize>, Pt, Pt, f64)> = Vec::new();
    let mut add = |piece: Option<usize>, p: Pt, step: f64| match runs.last_mut() {
        Some(run) if run.0 == piece => {
            run.2 = p;
            run.3 += step;
        }
        _ => runs.push((piece, p, p, 0.0)),
    };
    let &first = points.first()?;
    add(under(first), first, 0.0);
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let length = a.distance(b);
        let steps = (length / STEP).ceil().max(1.0) as usize;
        for i in 1..=steps {
            let p = a + (b - a) * (i as f64 / steps as f64);
            add(under(p), p, length / steps as f64);
        }
    }
    if runs.iter().all(|r| r.0.is_none()) {
        return None;
    }
    // Two pieces one after the other, with or without a gap between.
    let mut last: Option<(usize, Pt)> = None;
    for (i, run) in runs.iter().enumerate() {
        match run.0 {
            Some(piece) => {
                if let Some((before, end)) = last {
                    if before != piece {
                        return Some(Break::Split(Pt::new(
                            (end.x + run.1.x) / 2.0,
                            (end.y + run.1.y) / 2.0,
                        )));
                    }
                }
                last = Some((piece, run.2));
            }
            None => {
                // A long way off the plane, next to it.
                let beside = |j: Option<usize>| j.and_then(|j| runs.get(j)).is_some();
                if run.3 > OFF && (beside(i.checked_sub(1)) || beside(Some(i + 1))) {
                    let at = if i > 0 { run.1 } else { run.2 };
                    return Some(Break::Leaves(at));
                }
            }
        }
    }
    None
}

fn bounds(points: &[Pt]) -> (Pt, Pt) {
    let mut lo = Pt::new(f64::MAX, f64::MAX);
    let mut hi = Pt::new(f64::MIN, f64::MIN);
    for p in points {
        lo = Pt::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Pt::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    (lo, hi)
}

/// The layers next to `layer` in `board`'s stack.
fn beside(board: &Board, layer: CopperLayer) -> Vec<CopperLayer> {
    let stack = board.layers();
    let Some(i) = stack.iter().position(|l| *l == layer) else {
        return Vec::new();
    };
    [i.checked_sub(1), Some(i + 1)]
        .into_iter()
        .flatten()
        .filter_map(|j| stack.get(j).copied())
        .collect()
}

/// Design Check's warnings: each fast net's track that crosses a split in
/// the plane beneath it, or runs off it.
pub fn problems(
    drawing: &Drawing,
    netlist: &Netlist,
    board: &Board,
    copper: &BoardCopper,
    fills: &[Fill],
) -> Vec<Problem> {
    let fast = fast_nets(drawing, netlist);
    if fast.is_empty() || fills.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (t, track) in copper.tracks.iter().enumerate() {
        let Some(net) = copper.net_of_track(t).filter(|n| fast.contains(n)) else {
            continue;
        };
        for layer in beside(board, track.layer) {
            let plane: Vec<&Fill> = fills
                .iter()
                .filter(|f| f.layer == layer && f.net != Some(net))
                .collect();
            if plane.is_empty() {
                continue;
            }
            if let Some(found) = first_break(&track.points, &plane) {
                out.push(problem(netlist, net, track, layer, found));
            }
        }
    }
    out
}

fn problem(
    netlist: &Netlist,
    net: usize,
    track: &Track,
    layer: CopperLayer,
    found: Break,
) -> Problem {
    let name = netlist
        .nets
        .get(net)
        .map(|n| n.name.as_str())
        .unwrap_or_default();
    let message = match found {
        Break::Split(_) => format!(
            "{name} crosses a split in the plane on {} beneath it",
            layer.title()
        ),
        Break::Leaves(_) => format!(
            "{name} runs off the edge of the plane on {} beneath it",
            layer.title()
        ),
    };
    Problem {
        tracks: Vec::new(),
        error: false,
        message,
        at: found.at(),
        rule: Rule::ReturnPath,
        fix: None,
        key: Rule::ReturnPath.key(format!("{}:{}", track.id, layer.title())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// A fill of rectangles (one piece each) on the bottom.
    fn plane(rects: &[(f64, f64, f64, f64)]) -> Fill {
        Fill {
            zone: Uuid::nil(),
            layer: CopperLayer::Bottom,
            net: Some(1),
            priority: 0,
            shapes: rects
                .iter()
                .map(|&(x0, y0, x1, y1)| {
                    vec![vec![
                        Pt::new(x0, y0),
                        Pt::new(x1, y0),
                        Pt::new(x1, y1),
                        Pt::new(x0, y1),
                    ]]
                })
                .collect(),
            islands: 0,
            area: 0.0,
        }
    }

    fn line(x0: f64, x1: f64) -> Vec<Pt> {
        vec![Pt::new(x0, 5.0), Pt::new(x1, 5.0)]
    }

    #[test]
    fn one_piece_of_plane_is_a_whole_return_path() {
        let p = plane(&[(0.0, 0.0, 40.0, 10.0)]);
        assert_eq!(first_break(&line(2.0, 38.0), &[&p]), None);
    }

    #[test]
    fn a_gap_between_two_pieces_is_a_split() {
        let p = plane(&[(0.0, 0.0, 19.8, 10.0), (20.2, 0.0, 40.0, 10.0)]);
        match first_break(&line(2.0, 38.0), &[&p]) {
            Some(Break::Split(at)) => assert!((at.x - 20.0).abs() < 0.2, "{at:?}"),
            other => panic!("{other:?}"),
        }
        // Two nets' pours side by side split it too.
        let a = plane(&[(0.0, 0.0, 19.8, 10.0)]);
        let b = plane(&[(20.2, 0.0, 40.0, 10.0)]);
        assert!(matches!(
            first_break(&line(2.0, 38.0), &[&a, &b]),
            Some(Break::Split(_))
        ));
    }

    #[test]
    fn a_small_hole_in_the_same_copper_is_no_split() {
        // The plane with a via's clearance hole under the track.
        let mut p = plane(&[(0.0, 0.0, 40.0, 10.0)]);
        p.shapes[0].push(vec![
            Pt::new(19.5, 4.5),
            Pt::new(20.5, 4.5),
            Pt::new(20.5, 5.5),
            Pt::new(19.5, 5.5),
        ]);
        assert_eq!(first_break(&line(2.0, 38.0), &[&p]), None);
    }

    #[test]
    fn running_off_the_plane_is_a_break() {
        let p = plane(&[(0.0, 0.0, 20.0, 10.0)]);
        assert!(matches!(
            first_break(&line(2.0, 38.0), &[&p]),
            Some(Break::Leaves(at)) if (at.x - 20.0).abs() < 0.2
        ));
        // A track not over the plane at all has none to break.
        assert_eq!(first_break(&line(25.0, 38.0), &[&p]), None);
    }
}
