//! A board's edge from a DXF, as a mechanical drawing gives it: text DXF from
//! any CAD, its units, and the layers that have closed loops to choose from.
//! [`Dxf::read`] reads the file, [`Dxf::edge`] makes an [`Edge`] of a layer at
//! a unit, and [`place`] puts that on a board in place of its own.

mod shapes;
mod tags;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};

use anyhow::{bail, Result};

use crate::board::Board;
use crate::board_edge::{flat, Corner, Cutout, WITHIN};
use crate::edge_curve::{area, bounds};
use crate::edge_edit::{check, moved};
use crate::edge_join::{join_fine, reversed, Joined, Piece};
use crate::geometry::{polygon_contains, Geometry, Pt, Rect};
use tags::Tag;

pub use crate::edge_join::Edge;

/// Bigger than this across, millimetres, and it's no circuit board.
const MOST: f64 = 3000.0;

/// What a drawing's numbers are in.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Unit {
    Millimetres,
    Inches,
    /// Anything else the file names, by how many millimetres it is.
    Other(f64),
}

impl Unit {
    /// How many millimetres it is.
    pub fn mm(self) -> f64 {
        match self {
            Self::Millimetres => 1.0,
            Self::Inches => 25.4,
            Self::Other(mm) => mm,
        }
    }

    /// The unit `$INSUNITS` means by `code`: `None` for no unit, or one no
    /// board is drawn in.
    fn by_code(code: i64) -> Option<Self> {
        Some(match code {
            1 => Self::Inches,
            2 => Self::Other(304.8),
            4 => Self::Millimetres,
            5 => Self::Other(10.0),
            6 => Self::Other(1000.0),
            8 => Self::Other(0.000_025_4),
            9 => Self::Other(0.0254),
            10 => Self::Other(914.4),
            13 => Self::Other(0.001),
            14 => Self::Other(100.0),
            _ => return None,
        })
    }
}

/// A layer with closed loops on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    /// How wide and high what it makes is, in the drawing's units.
    pub size: (f64, f64),
}

/// What's drawn in a DXF.
#[derive(Debug)]
pub struct Dxf {
    /// What its numbers are in, if it says.
    pub unit: Option<Unit>,
    /// In the drawing's units, by layer.
    pieces: BTreeMap<String, Vec<Piece>>,
    /// How many of each sort of thing that isn't an edge there were.
    skipped: shapes::Skipped,
}

impl Dxf {
    /// Read the DXF `bytes`.
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let tags = tags::read(bytes)?;
        let unit = unit_of(&tags);
        // With no unit it may yet be inches: its curves are cut as fine as
        // those need.
        let drawn = shapes::read(&tags, unit.unwrap_or(Unit::Inches).mm())?;
        if drawn.pieces.values().all(Vec::is_empty) {
            bail!("There are no lines, arcs or other edges in it");
        }
        Ok(Self {
            unit,
            pieces: drawn.pieces,
            skipped: drawn.skipped,
        })
    }

    /// The layers with closed loops, the one that goes round the most first.
    pub fn layers(&self) -> Vec<Layer> {
        let layer = |name: &String| {
            Some(Layer {
                name: name.clone(),
                size: self.size(Some(name))?,
            })
        };
        let mut found: Vec<Layer> = self.pieces.keys().filter_map(layer).collect();
        found.sort_by(|a, b| (b.size.0 * b.size.1).total_cmp(&(a.size.0 * a.size.1)));
        found
    }

    /// How wide and high the largest loop on `layer` is, or on every layer
    /// together, in the drawing's units.
    pub fn size(&self, layer: Option<&str>) -> Option<(f64, f64)> {
        let scale = self.unit.map_or(1.0, Unit::mm);
        let (edge, _) = Edge::of(joined(&self.on(layer), scale).loops)?;
        let size = bounds(&edge.outline);
        Some((size.w / scale, size.h / scale))
    }

    /// The pieces on `layer`, or on every one.
    fn on(&self, layer: Option<&str>) -> Vec<Piece> {
        self.pieces
            .iter()
            .filter(|(name, _)| layer.is_none_or(|layer| layer == name.as_str()))
            .flat_map(|(_, pieces)| pieces.iter().cloned())
            .collect()
    }

    /// The edge drawn on `layer`, or on every layer together, in millimetres
    /// with the drawing's numbers in `unit`; and what's worth saying of it.
    pub fn edge(&self, layer: Option<&str>, unit: Unit) -> Result<(Edge, Vec<String>)> {
        let pieces = self.on(layer);
        let elsewhere = self.pieces.values().map(Vec::len).sum::<usize>() - pieces.len();
        let joined = joined(&pieces, unit.mm());
        let mut notes = Vec::new();
        let all = joined.loops.len();
        let Some((mut edge, outside)) = Edge::of(once(joined.loops)) else {
            bail!("Nothing in it closes a loop to be the board's edge");
        };
        let size = bounds(&edge.outline);
        if size.w > MOST || size.h > MOST {
            bail!("It's {:.0} × {:.0} mm, too big for a board", size.w, size.h);
        }
        if let Err(refused) = check(&edge.outline) {
            bail!("{refused}");
        }
        // A hole inside another cuts nothing, so the largest first. Holes
        // that only cross are the drawing's own doing: Design Check says so.
        let mut holes = std::mem::take(&mut edge.cutouts);
        holes.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
        let mut rings: Vec<Vec<Pt>> = Vec::new();
        for hole in holes {
            let ring = flat(&hole);
            let inside = |other: &Vec<Pt>| ring.iter().all(|p| polygon_contains(other, *p));
            if area(&hole).abs() >= WITHIN * WITHIN && !rings.iter().any(inside) {
                rings.push(ring);
                edge.cutouts.push(hole);
            }
        }
        let count = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {many}"),
        };
        let mut left = Vec::new();
        for (n, one, many) in [
            (
                joined.loose,
                "line that closes no loop",
                "lines that close no loop",
            ),
            (outside, "loop outside the edge", "loops outside the edge"),
            (
                all - 1 - outside - edge.cutouts.len(),
                "loop that cuts nothing more",
                "loops that cut nothing more",
            ),
        ] {
            if n > 0 {
                left.push(count(n, one, many));
            }
        }
        if elsewhere > 0 {
            left.push(format!("{elsewhere} on other layers"));
        }
        for ((one, many), n) in &self.skipped {
            left.push(count(*n, one, many));
        }
        if !left.is_empty() {
            notes.push(format!("Left out: {}.", left.join(", ")));
        }
        if joined.slips > 0 {
            let gaps = count(joined.slips, "loop", "loops");
            notes.push(format!("Closed a small gap in {gaps}."));
        }
        Ok((edge, notes))
    }
}

/// `pieces` at `scale`, joined into loops, a line drawn twice being one.
fn joined(pieces: &[Piece], scale: f64) -> Joined {
    let scaled = |run: &[Corner]| -> Vec<Corner> {
        let grown = |c: &Corner| Corner {
            at: c.at * scale,
            ..*c
        };
        run.iter().map(grown).collect()
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Open(run) => {
                let run = scaled(run);
                if seen.insert(trace(&run)) {
                    out.push(Piece::Open(run));
                }
            }
            Piece::Closed(ring) => out.push(Piece::Closed(scaled(ring))),
        }
    }
    join_fine(out)
}

/// What's the same for two lines one over the other, either way round: their
/// corners to a ten-thousandth of a millimetre, and their bends.
fn trace(run: &[Corner]) -> Vec<(i64, i64, i64)> {
    let whole = |v: f64| (v * 1e4).round() as i64;
    let noted = |run: &[Corner]| -> Vec<(i64, i64, i64)> {
        let corner = |c: &Corner| (whole(c.at.x), whole(c.at.y), whole(c.bend));
        run.iter().map(corner).collect()
    };
    noted(run).min(noted(&reversed(run)))
}

/// `loops` with any drawn over another left out.
fn once(loops: Vec<Vec<Corner>>) -> Vec<Vec<Corner>> {
    let along = |a: &[Pt], b: &[Pt]| {
        a.iter()
            .all(|p| Geometry::distance_to_ring(*p, b) <= WITHIN)
    };
    let mut kept: Vec<(Rect, Vec<Pt>, Vec<Corner>)> = Vec::new();
    for corners in loops {
        let (ring, size) = (flat(&corners), bounds(&corners));
        let near = |a: f64, b: f64| (a - b).abs() <= 2.0 * WITHIN;
        let again = kept.iter().any(|(other, drawn, _)| {
            near(size.x, other.x)
                && near(size.y, other.y)
                && near(size.w, other.w)
                && near(size.h, other.h)
                && along(&ring, drawn)
                && along(drawn, &ring)
        });
        if !again {
            kept.push((size, ring, corners));
        }
    }
    kept.into_iter().map(|(_, _, corners)| corners).collect()
}

/// What the header says the units are.
fn unit_of(tags: &[Tag]) -> Option<Unit> {
    let number = |name: &str| {
        let at = tags.iter().position(|t| t.code == 9 && t.text == name)?;
        tags.get(at + 1)?.text.parse::<i64>().ok()
    };
    Unit::by_code(number("$INSUNITS")?)
}

/// Make `edge` `board`'s, with its lower left where the old edge's was, in
/// place of its outline and cut-outs. Everything else stays where it is; what
/// that leaves off the board is said.
pub fn place(board: &mut Board, edge: &Edge) -> Vec<String> {
    let old = match board.outline.is_empty() {
        true => Rect::new(0.0, 0.0, 0.0, 0.0),
        false => board.outline_bounds(),
    };
    let new = bounds(&edge.outline);
    let by = Pt::new(old.x - new.x, old.y - new.y);
    let tidy = |corners: &[Corner]| -> Vec<Corner> {
        let mut out = moved(corners, by);
        // A millionth of a millimetre is as fine as anything's saved.
        let round = |v: f64| (v * 1e6).round() / 1e6;
        for corner in &mut out {
            corner.at = Pt::new(round(corner.at.x), round(corner.at.y));
        }
        out
    };
    board.set_corners(tidy(&edge.outline));
    board.cutouts = edge.cutouts.iter().map(|c| Cutout::of(tidy(c))).collect();
    off_board(board)
}

/// What isn't on `board` any more.
fn off_board(board: &Board) -> Vec<String> {
    let area = board.area();
    let crosses =
        |points: &[Pt]| points.iter().any(|p| !area.contains(*p)) || area.leaves(points).is_some();
    let found = [
        (
            board
                .placements
                .iter()
                .filter(|p| !area.contains(p.offset))
                .count(),
            "part",
        ),
        (
            board.tracks.iter().filter(|t| crosses(&t.points)).count(),
            "track",
        ),
        (
            board.vias.iter().filter(|v| !area.contains(v.at)).count(),
            "via",
        ),
    ];
    let named: Vec<String> = found
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, one)| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {one}s"),
        })
        .collect();
    match named.is_empty() {
        true => Vec::new(),
        false => vec![format!("Now off the board: {}.", named.join(", "))],
    }
}
