//! The demand maps Maze is given by the `maze-…` routers (D1 of
//! `docs/demand_map_plan.md`), to see what one is worth before any model is
//! trained. **Perfect** ones are drawn from copper that's already a good
//! answer: a corpus board's designer's, or on a board made in code
//! PathFinder's or Route's. **Hand-made** ones spread each connection's
//! track over the box round its ends (RUDY, in chip placement). Each comes
//! for all the nets, or leaving some out as each connection is routed.
//! Boards of one and two layers only.

use std::path::Path;

use anyhow::{bail, Context, Result};
use ecad_core::engine::{engines, Demand, DemandMap};
use ecad_core::model::Drawing;
use ecad_core::netlist::Netlist;
use ecad_core::suggest::{best_first, candidates_every, lay, suggest_negotiated, Suggestion};
use ecad_core::{Board, BoardCopper, CopperLayer, Pt};

use crate::board::Ready;

/// Where a map comes from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Perfect,
    Hand,
}

/// Whose copper is on the map as a connection is routed.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Every net's: one map for the whole run, as a model would make.
    All,
    /// Every net's but the connection's own.
    Others,
    /// The nets' still to route after it, its own left out.
    Left,
}

/// Copper wanted: whose, and the share of each cell.
#[derive(Debug)]
struct Piece {
    net: String,
    /// The connection it's for, where it's for one and not a whole net.
    connection: Option<usize>,
    cells: Vec<(usize, f32)>,
}

/// A board's maps, one as each connection is routed.
#[derive(Debug)]
pub struct Maps {
    whose: Whose,
    empty: DemandMap,
    pieces: Vec<Piece>,
    /// Each wanted connection's ends and net, in the order they're routed.
    wanted: Vec<(Pt, Pt, String)>,
}

impl Maps {
    /// The maps for `board`; `None` if it has more than two layers.
    pub fn new(board: &Ready, source: Source, whose: Whose) -> Result<Option<Self>> {
        let own = board_of(&board.drawing).context("there's no board")?;
        let stack = own.layers();
        if stack.len() > 2 {
            return Ok(None);
        }
        let empty = DemandMap::empty(&own.outline, stack.len()).context("no outline")?;
        let wanted = wanted_nets(board);
        let pieces = match source {
            Source::Perfect => {
                let answer = answer(board)?;
                copper_wanted(&answer, board, &empty, &stack)?
            }
            Source::Hand => spread(&wanted, own, &empty),
        };
        Ok(Some(Self {
            whose,
            empty,
            pieces,
            wanted,
        }))
    }
}

impl Demand for Maps {
    fn map_for(&self, from: Pt, to: Pt) -> Option<DemandMap> {
        let at = self
            .wanted
            .iter()
            .position(|(a, b, _)| (*a, *b) == (from, to) || (*b, *a) == (from, to))?;
        let net = &self.wanted[at].2;
        let later = &self.wanted[at + 1..];
        let mut map = self.empty.clone();
        for piece in &self.pieces {
            let on = match self.whose {
                Whose::All => true,
                Whose::Others => piece.net != *net,
                Whose::Left => {
                    piece.net != *net
                        && match piece.connection {
                            Some(c) => c > at,
                            None => later.iter().any(|(_, _, n)| *n == piece.net),
                        }
                }
            };
            if on {
                map.add(&piece.cells);
            }
        }
        Some(map)
    }
}

fn board_of(drawing: &Drawing) -> Option<&Board> {
    drawing.pages[drawing.board_page_index()?].board.as_ref()
}

/// `board`'s wanted connections, each with its net's name.
fn wanted_nets(board: &Ready) -> Vec<(Pt, Pt, String)> {
    let netlist = Netlist::new(&board.drawing);
    let copper = BoardCopper::with_netlist(&board.drawing, &board.footprints, None, &netlist);
    let name = |placement, pad| {
        copper
            .pads
            .iter()
            .find(|p| p.placement == placement && p.index == pad)
            .and_then(|p| p.net)
            .map_or_else(String::new, |n| netlist.nets[n].name.clone())
    };
    board
        .wanted
        .iter()
        .map(|(from, to)| (from.at, to.at, name(from.placement, from.pad)))
        .collect()
}

/// `board` with good copper on it: its designer's, or, for a board with
/// none, what PathFinder lays if that's every connection, else the better
/// of its and Route's.
fn answer(board: &Ready) -> Result<Drawing> {
    if let Some(file) = &board.designed {
        return designed(file, board);
    }
    let (drawing, footprints, wanted) = (&board.drawing, &board.footprints, &board.wanted[..]);
    let routed = |s: &[Suggestion]| s.iter().filter(|s| s.result.is_ok()).count();
    let mut best = suggest_negotiated(drawing, footprints, wanted, None, &mut || true)
        .map(|n| n.suggestions)
        .unwrap_or_default();
    if routed(&best) < wanted.len() {
        let found = candidates_every(
            drawing,
            footprints,
            wanted,
            engines(),
            None,
            &mut || true,
            &mut |_| {},
        );
        if let Some(&first) = best_first(&found).first() {
            if routed(&found[first].suggestions) > routed(&best) {
                best.clone_from(&found[first].suggestions);
            }
        }
    }
    let mut laid = drawing.clone();
    lay(&mut laid, &best);
    Ok(laid)
}

/// `board` with its designer's tracks and vias on it, and its own rules; an
/// error on a board that isn't the corpus's.
pub fn designed_on(board: &Ready) -> Result<Drawing> {
    let file = board.designed.as_ref().context("not a corpus board")?;
    let theirs = designed(file, board)?;
    let mut laid = board.drawing.clone();
    let page = laid.board_page_index().context("no board")?;
    let (Some(to), Some(from)) = (laid.pages[page].board.as_mut(), board_of(&theirs)) else {
        bail!("no board");
    };
    to.tracks.clone_from(&from.tracks);
    to.vias.clone_from(&from.vias);
    Ok(laid)
}

/// The designer's board in `file`, checked to lie where `board` does: as
/// many layers, the same box, and a pad at each end to route. (Its outline
/// may be listed from another corner.)
fn designed(file: &Path, board: &Ready) -> Result<Drawing> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let import = ecad_core::kicad::import_board(&text, "board")?;
    let near = |a: Pt, b: Pt| a.distance(b) < 1e-3;
    let boxed = |b: &Board| {
        let r = b.outline_bounds();
        [Pt::new(r.min_x(), r.min_y()), Pt::new(r.max_x(), r.max_y())]
    };
    let same = board_of(&board.drawing)
        .zip(board_of(&import.drawing))
        .is_some_and(|(a, b)| {
            let (p, q) = (boxed(a), boxed(b));
            a.layer_count == b.layer_count && near(p[0], q[0]) && near(p[1], q[1])
        });
    let pads = BoardCopper::new(&import.drawing, &import.footprints).pads;
    let there = |at: Pt| pads.iter().any(|p| near(p.center, at));
    if !same || !board.wanted.iter().all(|(a, b)| there(a.at) && there(b.at)) {
        bail!("{} isn't the board to route", file.display());
    }
    Ok(import.drawing)
}

/// The room `answer`'s tracks and vias take, each with its gap, net by net.
fn copper_wanted(
    answer: &Drawing,
    board: &Ready,
    empty: &DemandMap,
    stack: &[CopperLayer],
) -> Result<Vec<Piece>> {
    let gap = board_of(&board.drawing).map_or(0.0, |b| b.clearance);
    let netlist = Netlist::new(answer);
    let copper = BoardCopper::with_netlist(answer, &board.footprints, None, &netlist);
    let name = |net: Option<usize>| net.map_or_else(String::new, |n| netlist.nets[n].name.clone());
    // A net's own pieces overlap at every corner: they're one there.
    let mut nets: std::collections::BTreeMap<String, DemandMap> = Default::default();
    let mut put = |net: String, cells: &[(usize, f32)]| {
        nets.entry(net)
            .or_insert_with(|| empty.clone())
            .cover(cells);
    };
    for (t, track) in copper.tracks.iter().enumerate() {
        let Some(layer) = stack.iter().position(|l| *l == track.layer) else {
            continue;
        };
        for w in track.points.windows(2) {
            put(
                name(copper.net_of_track(t)),
                &empty.line(layer, w[0], w[1], track.width + gap),
            );
        }
    }
    for (v, via) in copper.vias.iter().enumerate() {
        for layer in 0..stack.len() {
            put(
                name(copper.net_of_via(v)),
                &empty.line(layer, via.at, via.at, via.diameter + gap),
            );
        }
    }
    if nets.is_empty() {
        bail!("the answer has no copper");
    }
    Ok(nets
        .into_iter()
        .map(|(net, map)| Piece {
            net,
            connection: None,
            cells: map.cells(),
        })
        .collect())
}

/// Each of `wanted`'s track and gap, straight across and down, spread evenly
/// over the box round its ends and shared between the layers.
fn spread(wanted: &[(Pt, Pt, String)], board: &Board, empty: &DemandMap) -> Vec<Piece> {
    let room = board.track_width + board.clearance;
    let piece = |(i, (a, b, net)): (usize, &(Pt, Pt, String))| {
        let (dx, dy) = ((a.x - b.x).abs(), (a.y - b.y).abs());
        let (w, h) = (dx.max(room), dy.max(room));
        let middle = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let share = (dx + dy) * room / (w * h) / empty.layers() as f64;
        let lo = Pt::new(middle.x - w / 2.0, middle.y - h / 2.0);
        let hi = Pt::new(middle.x + w / 2.0, middle.y + h / 2.0);
        let cells = (0..empty.layers())
            .flat_map(|layer| empty.area(layer, lo, hi))
            .map(|(at, part)| (at, part * share as f32))
            .collect();
        Piece {
            net: net.clone(),
            connection: Some(i),
            cells,
        }
    };
    wanted.iter().enumerate().map(piece).collect()
}
