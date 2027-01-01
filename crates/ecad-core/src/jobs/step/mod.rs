//! STEP export: the bare board as a solid, for a mechanical CAD to fit a case
//! round. [`board`] gives it its outline, cut-outs and thickness, and the
//! holes its pads drill; curves are true arcs. Vias are left out, as they're
//! tiny, many and usually covered. Parts, copper and silkscreen aren't there.
//!
//! It lies where the Gerbers have it, its bottom at z = 0. What's cut is
//! worked out here, and written down in `writer.rs`.

mod writer;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use anyhow::{bail, Context, Result};
use i_overlay::core::overlay_rule::OverlayRule;

use crate::arc_path::{ArcPath, Piece};
use crate::board_copper::BoardCopper;
use crate::footprint::Footprint;
use crate::geometry::{segment_distance, Pt, Rect};
use crate::model::Drawing;
use crate::outlines::{overlay, polygon, ring_area, ring_holds, Contour};

/// Edges nearer than this, millimetres, are taken to meet: a wall that thin
/// is no wall, and edges that touch make no valid solid.
const MEET: f64 = 0.005;

/// A side shorter than this, millimetres, is left out.
const SHORT: f64 = 1e-5;

/// A piece or a hole smaller than this, square millimetres, is left out.
const SPECK: f64 = 1e-3;

/// A board in STEP.
pub struct Step {
    pub text: String,
    /// What to know about the file.
    pub notes: Vec<String>,
}

/// The drawing's board as a STEP file (AP214, millimetres), named `name`.
pub fn board(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    name: &str,
) -> Result<Step> {
    let board = drawing
        .board_page_index()
        .and_then(|index| drawing.pages.get(index)?.board.as_ref())
        .context("the drawing has no board")?;
    if board.thickness.is_nan() || board.thickness <= 0.0 {
        bail!("the board has no thickness");
    }
    let mut edges = board.edge_paths().into_iter();
    let outline = edges
        .next()
        .filter(|_| board.area().is_area())
        .and_then(Ring::new)
        .context("the board has no outline")?;
    let copper = BoardCopper::new(drawing, footprints);
    let holes = edges.chain(drilled(&copper));
    let cut = cut(outline, holes.filter_map(Ring::new).collect());
    if cut.pieces.is_empty() {
        bail!("its holes leave nothing of the board");
    }

    let mut notes = Vec::new();
    let missing = board
        .placements
        .iter()
        .filter(|p| !footprints.contains_key(&p.footprint))
        .count();
    if missing > 0 {
        notes.push(if missing == 1 {
            "1 part's footprint isn't in the library, so any holes it has are missing.".to_string()
        } else {
            format!("{missing} parts' footprints aren't in the library, so any holes they have are missing.")
        });
    }
    if cut.straightened {
        notes.push(
            "Where holes meet each other or the board's edge, curves are short straight sides."
                .to_string(),
        );
    }
    if cut.pieces.len() > 1 {
        notes.push(format!(
            "Its cut-outs leave the board in {} pieces.",
            cut.pieces.len()
        ));
    }
    Ok(Step {
        text: writer::file(name, &cut.pieces, board.thickness),
        notes,
    })
}

/// The holes the pads drill, as they're drilled: round, or slots.
fn drilled(copper: &BoardCopper) -> impl Iterator<Item = ArcPath> + '_ {
    copper.pads.iter().filter_map(|site| {
        let radius = site.drill.filter(|d| *d > 0.0)? / 2.0;
        let (a, b) = site.slot.unwrap_or((site.hole, site.hole));
        Some(hole(a, b, radius))
    })
}

/// The edge of what a drill of `radius` cuts going from `a` to `b`,
/// anticlockwise.
fn hole(a: Pt, b: Pt, radius: f64) -> ArcPath {
    let along = (b - a).unit().unwrap_or(Pt::new(1.0, 0.0));
    let side = Pt::new(along.y, -along.x) * radius;
    let half = |end, center| Piece::Arc {
        end,
        center,
        anticlockwise: true,
    };
    // A round hole's straight sides have no length, and `Ring::new` drops them.
    ArcPath {
        start: a + side,
        pieces: vec![
            Piece::Line(b + side),
            half(b + (-side), b),
            Piece::Line(a + (-side)),
            half(a + side, a),
        ],
    }
}

/// A closed edge, anticlockwise.
#[derive(Clone)]
struct Ring {
    path: ArcPath,
    /// Its corners in straight sides, the first not repeated.
    flat: Vec<Pt>,
    bounds: Rect,
}

impl Ring {
    /// The ring round `path`, which ends where it starts; `None` if it has
    /// next to no area.
    fn new(path: ArcPath) -> Option<Self> {
        let mut at = path.start;
        let mut pieces = Vec::new();
        for piece in path.pieces {
            if piece.end().distance(at) > SHORT {
                at = piece.end();
                pieces.push(piece);
            }
        }
        // Back to the very start, if what was left out was the last of it.
        match pieces.last_mut()? {
            Piece::Line(end) | Piece::Arc { end, .. } => *end = path.start,
        }
        let mut path = ArcPath {
            start: path.start,
            pieces,
        };
        let mut flat = path.flat();
        flat.pop();
        let area = ring_area(&flat);
        if path.pieces.len() < 2 || area.abs() < SPECK {
            return None;
        }
        if area < 0.0 {
            path = reversed(&path);
            flat.reverse();
        }
        let (first, rest) = flat.split_first()?;
        let bounds = rest
            .iter()
            .fold(Rect::from_corners(*first, *first), |all, p| {
                all.union(Rect::from_corners(*p, *p))
            });
        Some(Self { path, flat, bounds })
    }

    fn of_contour(contour: &Contour) -> Option<Self> {
        let mut points: Vec<Pt> = contour.iter().map(|p| Pt::new(p[0], p[1])).collect();
        points.push(*points.first()?);
        Self::new(ArcPath::lines(&points)?)
    }

    fn sides(&self) -> impl Iterator<Item = (Pt, Pt)> + Clone + '_ {
        crate::board_shape::ring_sides(&self.flat)
    }

    /// Whether its edge and `other`'s meet.
    fn meets(&self, other: &Ring) -> bool {
        if !near(self.bounds, other.bounds) {
            return false;
        }
        let close: Vec<(Pt, Pt)> = other
            .sides()
            .filter(|s| near(side_bounds(*s), self.bounds))
            .collect();
        self.sides()
            .filter(|s| near(side_bounds(*s), other.bounds))
            .any(|(a, b)| {
                close
                    .iter()
                    .any(|(c, d)| segment_distance(a, b, *c, *d) < MEET)
            })
    }

    /// Whether `other` is inside it, when their edges don't meet.
    fn holds(&self, other: &Ring) -> bool {
        ring_holds(&self.flat, other.flat[0])
    }
}

fn side_bounds((a, b): (Pt, Pt)) -> Rect {
    Rect::from_corners(a, b)
}

/// Whether two boxes are within [`MEET`] of each other.
fn near(a: Rect, b: Rect) -> bool {
    a.x <= b.x + b.w + MEET
        && b.x <= a.x + a.w + MEET
        && a.y <= b.y + b.h + MEET
        && b.y <= a.y + a.h + MEET
}

/// `path` the other way round.
fn reversed(path: &ArcPath) -> ArcPath {
    let mut starts = vec![path.start];
    starts.extend(path.pieces.iter().map(Piece::end));
    let start = starts.pop().unwrap_or(path.start);
    ArcPath {
        start,
        pieces: path
            .pieces
            .iter()
            .zip(&starts)
            .rev()
            .map(|(piece, from)| match *piece {
                Piece::Line(_) => Piece::Line(*from),
                Piece::Arc {
                    center,
                    anticlockwise,
                    ..
                } => Piece::Arc {
                    end: *from,
                    center,
                    anticlockwise: !anticlockwise,
                },
            })
            .collect(),
    }
}

/// A piece of board seen from above.
struct Plate {
    /// Anticlockwise.
    outline: ArcPath,
    /// Clockwise, so the board is to the left of every edge.
    holes: Vec<ArcPath>,
}

struct Cut {
    pieces: Vec<Plate>,
    /// Edges that meet were joined up, in straight sides.
    straightened: bool,
}

/// `outline` with `holes` cut in it. Edges that stay clear of each other stay
/// as they are; those that meet are joined as polygons.
fn cut(outline: Ring, holes: Vec<Ring>) -> Cut {
    let (holes, mut straightened) = joined(holes);
    let (breaking, clear): (Vec<Ring>, Vec<Ring>) =
        holes.into_iter().partition(|hole| hole.meets(&outline));
    let mut pieces: Vec<Vec<Ring>> = if breaking.is_empty() {
        vec![vec![outline]]
    } else {
        straightened = true;
        let subject = vec![polygon(&outline.flat)];
        let clip: Vec<Contour> = breaking.iter().map(|hole| polygon(&hole.flat)).collect();
        overlay(&subject, &clip, OverlayRule::Difference)
            .iter()
            .map(|piece| piece.iter().filter_map(Ring::of_contour).collect())
            .filter(|rings: &Vec<Ring>| !rings.is_empty())
            .collect()
    };
    for hole in clear {
        // One in no piece is off the board, or in a hole already.
        let piece = pieces.iter_mut().find(|rings| {
            rings[0].holds(&hole) && !rings[1..].iter().any(|other| other.holds(&hole))
        });
        if let Some(rings) = piece {
            rings.push(hole);
        }
    }
    let pieces = pieces
        .into_iter()
        .filter_map(|rings| {
            let mut rings = rings.into_iter().map(|ring| ring.path);
            Some(Plate {
                outline: rings.next()?,
                holes: rings.map(|path| reversed(&path)).collect(),
            })
        })
        .collect();
    Cut {
        pieces,
        straightened,
    }
}

/// `holes` with those that meet made one, and those inside another left out.
/// Also whether any were made one.
fn joined(holes: Vec<Ring>) -> (Vec<Ring>, bool) {
    // The same hole twice, as two footprints on one spot have, is one.
    let mut apart: Vec<Ring> = Vec::new();
    for hole in holes {
        let same = |other: &Ring| {
            other.flat.len() == hole.flat.len()
                && other
                    .flat
                    .iter()
                    .zip(&hole.flat)
                    .all(|(a, b)| a.distance(*b) < SHORT)
        };
        if !apart.iter().any(same) {
            apart.push(hole);
        }
    }

    // Which meet, by the first of each bunch.
    let mut bunch: Vec<usize> = (0..apart.len()).collect();
    for i in 0..apart.len() {
        for j in 0..i {
            if bunch[i] != bunch[j] && apart[i].meets(&apart[j]) {
                let (from, to) = (bunch[i].max(bunch[j]), bunch[i].min(bunch[j]));
                bunch
                    .iter_mut()
                    .filter(|b| **b == from)
                    .for_each(|b| *b = to);
            }
        }
    }
    let mut out = Vec::new();
    let mut straightened = false;
    for first in 0..apart.len() {
        let of: Vec<&Ring> = (0..apart.len())
            .filter(|i| bunch[*i] == first)
            .map(|i| &apart[i])
            .collect();
        match of[..] {
            [] => {}
            [one] => out.push(one.clone()),
            _ => {
                straightened = true;
                let all: Vec<Contour> = of.iter().map(|hole| polygon(&hole.flat)).collect();
                let none: Vec<Contour> = Vec::new();
                // Only their outlines: what they go right round falls out.
                out.extend(
                    overlay(&all, &none, OverlayRule::Subject)
                        .iter()
                        .filter_map(|shape| Ring::of_contour(shape.first()?)),
                );
            }
        }
    }
    let inside: Vec<bool> = (0..out.len())
        .map(|i| (0..out.len()).any(|j| j != i && out[j].holds(&out[i])))
        .collect();
    let mut inside = inside.into_iter();
    out.retain(|_| !inside.next().unwrap_or(false));
    (out, straightened)
}
