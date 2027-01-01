//! Small routing cases with known answers (E4 of `docs/evals.md`): each a
//! board of a few nets that says what's true of it (how few connections
//! must stay open, how few vias it takes) and holds a witness, copper that
//! shows it, judged by the same judge as a router's. [`text`] reads the
//! drawn ones (`crates/ecad-eval/cases/*.txt`), [`planted`] makes boards
//! from copper laid first, [`grade`] grades a router's line against the
//! answer and draws the tables, and [`run`] is `ecad-eval cases`.
//!
//! Every case has the same rules ([`TRACK`], [`GAP`] and the fab's own
//! minimums, all 0.2 mm), so a track needs a gap of 0.65 mm exactly.
//!
//! `crates/ecad-eval/cases/known.txt` records the failures known.

pub mod grade;
pub mod planted;
pub mod run;
#[cfg(test)]
mod tests;
pub mod text;

use std::collections::HashMap;

use anyhow::{ensure, Context, Result};
use ecad_core::footprint::{Footprint, Pad, PadShape};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::rules::{Fab, FabLimits};
use ecad_core::{Board, BoardPlacement, CopperLayer, Pt, Track, Via};
use uuid::Uuid;

use crate::board::Ready;
use crate::judge::{judge_drawing, Judged};

/// A track's width in every case, mm.
pub const TRACK: f64 = 0.25;
/// The least gap between copper of two nets, mm.
pub const GAP: f64 = 0.2;
/// A via's copper and its hole, mm.
pub const VIA: f64 = 0.6;
pub const DRILL: f64 = 0.3;

/// One pad of a net.
#[derive(Clone, Debug, PartialEq)]
pub struct CasePad {
    pub at: Pt,
    /// Through the board, so reached from every layer; else on the top.
    pub through: bool,
}

/// A rectangle of copper on no net, in the way.
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub at: Pt,
    pub size: Size,
    pub top: bool,
    pub bottom: bool,
}

/// A case: its board, its answer and the witness.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    /// `family.name`, as result lines and `--only` name it.
    pub id: String,
    /// Why the answer is right, in a sentence.
    pub why: String,
    pub outline: Vec<Pt>,
    pub layers: u32,
    /// How far across each pad is, mm.
    pub pad: f64,
    /// Each net's name and pads.
    pub nets: Vec<(String, Vec<CasePad>)>,
    pub walls: Vec<Wall>,
    /// The fewest connections that must stay open: 0 when it all routes.
    pub open: usize,
    /// The fewest vias it takes, where that's been argued (`why`); the
    /// witness has as many.
    pub vias: Option<usize>,
    /// The witness: copper that leaves only `open` connections open and
    /// breaks no rule.
    pub tracks: Vec<Track>,
    pub drilled: Vec<Via>,
}

impl Case {
    /// The family: its id up to the dot.
    pub fn family(&self) -> &str {
        self.id.split('.').next().unwrap_or(&self.id)
    }

    /// The case as a board to route: a part per pad, the nets wired on the
    /// first page, the walls one part of pads with no pins. Its ids are
    /// counted, not random, so every run routes the same board.
    pub fn ready(&self) -> Ready {
        let mut ids = 0;
        let mut id = || {
            ids += 1;
            Uuid::from_u128(ids)
        };
        let mut parts = Vec::new();
        let mut placements = Vec::new();
        let mut index = 0;
        for (row, (name, pads)) in self.nets.iter().enumerate() {
            let y = 20.0 * row as f64;
            let x = |i: usize| 50.0 * i as f64;
            for (i, pad) in pads.iter().enumerate() {
                index += 1;
                let footprint = if pad.through { "HOLE" } else { "PAD" };
                let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x(i), y)]);
                pin.number = 1;
                pin.radius = 10.0;
                parts.push(part("R", index, footprint, vec![pin], id()));
                placements.push(placement(&parts[parts.len() - 1], pad.at, id()));
            }
            let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(x(0), y)]);
            label.text = name.clone();
            let wires = (1..pads.len()).map(|i| {
                let ends = vec![Pt::new(x(i - 1), y), Pt::new(x(i), y)];
                Primitive::new(PrimitiveKind::Wire, ends)
            });
            for item in wires.chain([label]) {
                let mut drawn = Part::new(vec![item], None);
                drawn.id = id();
                parts.push(drawn);
            }
        }
        let mut footprints: HashMap<String, Footprint> = [("PAD", None), ("HOLE", Some(DRILL))]
            .into_iter()
            .map(|(name, drill)| {
                let pad = Pad {
                    number: 1,
                    shape: PadShape::Circle,
                    size: Size::new(self.pad, self.pad),
                    drill,
                    ..Pad::default()
                };
                (name.to_string(), footprint(name, vec![pad]))
            })
            .collect();
        if !self.walls.is_empty() {
            // Numbered past any pin, so on no net.
            let faces = self.walls.iter().flat_map(|w| {
                [(w.top, false), (w.bottom, true)]
                    .into_iter()
                    .filter(|(there, _)| *there)
                    .map(move |(_, back)| (w, back))
            });
            let pads = faces
                .zip(100..)
                .map(|((w, back), number)| Pad {
                    number,
                    center: w.at,
                    size: w.size,
                    back,
                    ..Pad::default()
                })
                .collect();
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(0.0, -100.0)]);
            pin.number = 1;
            parts.push(part("W", 1, "WALLS", vec![pin], id()));
            placements.push(placement(&parts[parts.len() - 1], Pt::ORIGIN, id()));
            footprints.insert("WALLS".into(), footprint("WALLS", pads));
        }
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = parts;
        drawing.pages.push(Page {
            board: Some(Board {
                outline: self.outline.clone(),
                placements,
                layer_count: self.layers,
                track_width: TRACK,
                clearance: GAP,
                fab: Fab::Custom,
                fab_limits: FabLimits {
                    track: 0.2,
                    gap: GAP,
                    drill: 0.2,
                    via_diameter: 0.5,
                    ring: 0.15,
                    hole_gap: GAP,
                    pad_gap: GAP,
                    via_gap: GAP,
                    hole_track: GAP,
                    bare_hole: None,
                    plated_hole: None,
                    edge: GAP,
                },
                auto_place: false,
                ..Board::default()
            }),
            ..Page::new("Board")
        });
        Ready::of(drawing, footprints)
    }

    /// The witness judged on `ready`, this case's board; an error if it
    /// doesn't show what the case says.
    pub fn witness(&self, ready: &Ready) -> Result<Judged> {
        let mut laid = ready.drawing.clone();
        let board = laid
            .board_page_index()
            .and_then(|page| laid.pages[page].board.as_mut())
            .context("a case has a board")?;
        board.tracks.extend(self.tracks.iter().cloned());
        board.vias.extend(self.drilled.iter().cloned());
        let judged = judge_drawing(ready, &laid);
        let id = &self.id;
        ensure!(
            judged.gate == 0,
            "{id}: the witness breaks rules: {:?}",
            judged.gate_problems
        );
        ensure!(
            judged.open == self.open,
            "{id}: the witness leaves {} open, not {}: {:?}",
            judged.open,
            self.open,
            judged.open_ends
        );
        if let Some(vias) = self.vias {
            ensure!(
                judged.vias == vias,
                "{id}: the witness has {} vias, not {vias}",
                judged.vias
            );
        }
        Ok(judged)
    }
}

fn part(prefix: &str, index: i32, footprint: &str, items: Vec<Primitive>, id: Uuid) -> Part {
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(index),
        footprint: footprint.into(),
        ..PartInfo::default()
    };
    let mut part = Part::new(items, Some(info));
    part.id = id;
    part
}

fn placement(part: &Part, at: Pt, id: Uuid) -> BoardPlacement {
    BoardPlacement {
        id,
        part: part.id,
        footprint: part
            .info
            .as_ref()
            .map_or_else(String::new, |i| i.footprint.clone()),
        offset: at,
        ..BoardPlacement::default()
    }
}

fn footprint(name: &str, pads: Vec<Pad>) -> Footprint {
    Footprint {
        name: name.into(),
        pads,
        ..Footprint::default()
    }
}

/// A witness's track.
fn track(layer: CopperLayer, points: Vec<Pt>) -> Track {
    Track::new(layer, TRACK, points)
}

/// A witness's via, through the board.
fn via(at: Pt) -> Via {
    Via {
        id: Uuid::new_v4(),
        at,
        diameter: VIA,
        drill: DRILL,
        span: None,
        net: None,
    }
}
