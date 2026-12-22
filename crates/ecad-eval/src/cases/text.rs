//! The drawn cases (E4): `crates/ecad-eval/cases/<family>.txt`, each file a
//! family, read into [`Case`]s. A case is header lines (`case:`, `layers:`,
//! `pitch:`, `pad:`, `open:`, `vias:`, `why:`), then `board:` and a picture
//! up to a blank line or its witness, a `way` line per net routed. Lines
//! starting `# ` are notes, outside a picture.
//!
//! In a picture each character is a cell `pitch` mm across:
//!
//! - `.` clear board, `~` off the board
//! - `#` copper in the way on every layer, `=` on the top only, `_` on the
//!   bottom only; it fills its cell, so an opening of two cells is exactly
//!   two pitches wide
//! - `A` a surface pad of net A on the top, `a` a through-hole pad of net A
//!
//! `way A: 2,3 5,3 via 9,3` is net A's copper through those cell centres
//! (column, row, counted from 0 at the top left; fractions allowed), on
//! the top until `via`, which goes to the other side where it stands.
//! `bottom` first starts there.

use std::collections::{BTreeMap, HashSet};

use anyhow::{bail, ensure, Context, Result};
use ecad_core::model::Size;
use ecad_core::{CopperLayer, Pt};

use super::{track, via, Case, CasePad, Wall};

/// The families drawn, in the order the tables show them.
const FILES: [(&str, &str); 5] = [
    ("gap", include_str!("../../cases/gap.txt")),
    ("order", include_str!("../../cases/order.txt")),
    ("crossing", include_str!("../../cases/crossing.txt")),
    ("edge", include_str!("../../cases/edge.txt")),
    ("impossible", include_str!("../../cases/impossible.txt")),
];

/// Every drawn case.
pub fn drawn() -> Result<Vec<Case>> {
    let mut out = Vec::new();
    for (family, text) in FILES {
        out.extend(parse(family, text).with_context(|| format!("cases/{family}.txt"))?);
    }
    Ok(out)
}

/// The cases in a family's file.
pub fn parse(family: &str, text: &str) -> Result<Vec<Case>> {
    let mut out = Vec::new();
    let mut draft: Option<Draft> = None;
    let mut drawing = false;
    for (n, line) in text.lines().enumerate() {
        let at = || format!("line {}", n + 1);
        let line = line.trim_end();
        let way = line.strip_prefix("way ");
        if line.is_empty() || way.is_some() {
            drawing = false;
        }
        if drawing {
            let draft = draft.as_mut().with_context(at)?;
            draft.rows.push(line.chars().collect());
            continue;
        }
        if line.is_empty() || line == "#" || line.starts_with("# ") {
            continue;
        }
        if let Some(name) = line.strip_prefix("case:") {
            if let Some(done) = draft.take() {
                out.push(done.case()?);
            }
            draft = Some(Draft {
                id: format!("{family}.{}", name.trim()),
                ..Draft::default()
            });
            continue;
        }
        let draft = draft
            .as_mut()
            .with_context(|| format!("{}: before any case:", at()))?;
        let (name, value) = way
            .unwrap_or(line)
            .split_once(':')
            .with_context(|| format!("{}: {line:?} isn't name: value", at()))?;
        let value = value.trim();
        match (way.is_some(), name) {
            (true, net) => draft.ways.push((net.to_string(), value.to_string())),
            (_, "board") => drawing = true,
            (_, "why") => draft.why = value.to_string(),
            (_, "layers") => draft.layers = value.parse().with_context(at)?,
            (_, "pitch") => draft.pitch = value.parse().with_context(at)?,
            (_, "pad") => draft.pad = value.parse().with_context(at)?,
            (_, "open") => draft.open = value.parse().with_context(at)?,
            (_, "vias") => draft.vias = Some(value.parse().with_context(at)?),
            _ => bail!("{}: no header {name:?}", at()),
        }
    }
    if let Some(done) = draft {
        out.push(done.case()?);
    }
    Ok(out)
}

/// A case as it's read.
struct Draft {
    id: String,
    why: String,
    layers: u32,
    pitch: f64,
    pad: f64,
    open: usize,
    vias: Option<usize>,
    rows: Vec<Vec<char>>,
    ways: Vec<(String, String)>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            id: String::new(),
            why: String::new(),
            layers: 1,
            pitch: 0.5,
            pad: 0.6,
            open: 0,
            vias: None,
            rows: Vec::new(),
            ways: Vec::new(),
        }
    }
}

impl Draft {
    /// The middle of the cell at `column`, `row`, board mm (y up).
    fn at(&self, column: f64, row: f64) -> Pt {
        let up = self.rows.len() as f64 - 0.5 - row;
        Pt::new((column + 0.5) * self.pitch, up * self.pitch)
    }

    fn case(self) -> Result<Case> {
        let id = self.id.clone();
        self.read().with_context(|| format!("case {id}"))
    }

    fn read(self) -> Result<Case> {
        let width = self.rows.first().context("no board:")?.len();
        ensure!(!self.why.is_empty(), "no why:");
        let mut nets: BTreeMap<String, Vec<CasePad>> = BTreeMap::new();
        for (r, row) in self.rows.iter().enumerate() {
            ensure!(
                row.len() == width,
                "row {r} is {} across, not {width}",
                row.len()
            );
            for (c, &cell) in row.iter().enumerate() {
                if cell.is_ascii_alphabetic() {
                    let pad = CasePad {
                        at: self.at(c as f64, r as f64),
                        through: cell.is_ascii_lowercase(),
                    };
                    let net = cell.to_ascii_uppercase().to_string();
                    nets.entry(net).or_default().push(pad);
                } else if !".~#=_".contains(cell) {
                    bail!("row {r} has {cell:?}");
                }
            }
        }
        for (net, pads) in &nets {
            ensure!(pads.len() > 1, "net {net} has one pad");
        }
        let (mut tracks, mut drilled) = (Vec::new(), Vec::new());
        for (net, way) in &self.ways {
            ensure!(nets.contains_key(net), "way {net}: no such net");
            let mut layer = CopperLayer::Top;
            let mut points: Vec<Pt> = Vec::new();
            for (i, word) in way.split_whitespace().enumerate() {
                match word {
                    "bottom" if i == 0 => layer = CopperLayer::Bottom,
                    "via" => {
                        let at = *points.last().with_context(|| format!("way {net}: via"))?;
                        tracks.push(track(layer, std::mem::replace(&mut points, vec![at])));
                        drilled.push(via(at));
                        layer = layer.other(2);
                    }
                    _ => {
                        let (c, r) = word
                            .split_once(',')
                            .and_then(|(c, r)| Some((c.parse().ok()?, r.parse().ok()?)))
                            .with_context(|| format!("way {net}: {word:?}"))?;
                        points.push(self.at(c, r));
                    }
                }
            }
            ensure!(points.len() > 1, "way {net} ends with one point");
            tracks.push(track(layer, points));
        }
        Ok(Case {
            outline: self.outline()?,
            walls: self.walls(),
            nets: nets.into_iter().collect(),
            id: self.id,
            why: self.why,
            layers: self.layers,
            pad: self.pad,
            open: self.open,
            vias: self.vias,
            tracks,
            drilled,
        })
    }

    /// The walls, as few rectangles as going row by row finds: each grown
    /// right, then down.
    fn walls(&self) -> Vec<Wall> {
        let mut used = HashSet::new();
        let mut out = Vec::new();
        for (r, row) in self.rows.iter().enumerate() {
            for (c, &kind) in row.iter().enumerate() {
                if !"#=_".contains(kind) || used.contains(&(r, c)) {
                    continue;
                }
                let is = |r: usize, c: usize| {
                    self.rows.get(r).and_then(|row| row.get(c)) == Some(&kind)
                        && !used.contains(&(r, c))
                };
                let across = (c..).take_while(|&c| is(r, c)).count();
                let down = (r..)
                    .take_while(|&r| (c..c + across).all(|c| is(r, c)))
                    .count();
                for r in r..r + down {
                    used.extend((c..c + across).map(|c| (r, c)));
                }
                let middle = |from: usize, n: usize| from as f64 + (n as f64 - 1.0) / 2.0;
                out.push(Wall {
                    at: self.at(middle(c, across), middle(r, down)),
                    size: Size::new(across as f64 * self.pitch, down as f64 * self.pitch),
                    top: kind != '_',
                    bottom: kind != '=' && self.layers > 1,
                });
            }
        }
        out
    }

    /// The board's edge: round every cell that isn't `~`, which must be in
    /// one piece with no holes.
    fn outline(&self) -> Result<Vec<Pt>> {
        // Each cell's sides, the board on their left, less those shared.
        let mut next: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
        let on = |r: Option<usize>, c: Option<usize>| {
            r.zip(c)
                .and_then(|(r, c)| self.rows.get(r)?.get(c))
                .is_some_and(|&cell| cell != '~')
        };
        for (r, row) in self.rows.iter().enumerate() {
            for (c, &cell) in row.iter().enumerate() {
                if cell == '~' {
                    continue;
                }
                let sides = [
                    (on(r.checked_sub(1), Some(c)), (r, c + 1), (r, c)),
                    (on(Some(r), c.checked_sub(1)), (r, c), (r + 1, c)),
                    (on(Some(r + 1), Some(c)), (r + 1, c), (r + 1, c + 1)),
                    (on(Some(r), Some(c + 1)), (r + 1, c + 1), (r, c + 1)),
                ];
                for (_, from, to) in sides.into_iter().filter(|(shared, ..)| !shared) {
                    ensure!(
                        next.insert(from, to).is_none(),
                        "the board meets itself at a corner"
                    );
                }
            }
        }
        let first = *next.keys().next().context("no board")?;
        let mut corners = vec![first];
        let mut at = first;
        while let Some(to) = next.remove(&at) {
            at = to;
            corners.push(at);
        }
        ensure!(next.is_empty(), "the board has a hole or is in pieces");
        corners.pop();
        let n = corners.len();
        let turns = (0..n).filter(|&i| {
            let (a, b, c) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);
            !(a.0 == b.0 && b.0 == c.0 || a.1 == b.1 && b.1 == c.1)
        });
        Ok(turns
            .map(|i| self.at(corners[i].1 as f64 - 0.5, corners[i].0 as f64 - 0.5))
            .collect())
    }
}
