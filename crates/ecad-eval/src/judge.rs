//! A routed board judged (E1 of `docs/evals.md`): every
//! suggestion that found a way laid as Lay route does (or the board a
//! router left, for Improve, which swaps pins too), the pours filled
//! again, the connections still open counted, the problems new since the
//! board was made ready sorted into the gate (rules a fab or KiCad's DRC
//! would fail), the board's relaxed rules and the rest, and the laid
//! copper measured and hashed. What was laid, the new fill and where the
//! open connections and gate problems are stay in [`Judged`] for the
//! picture.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

use ecad_core::checks::{self, Rule};
use ecad_core::connections::Connections;
use ecad_core::geometry::Pt;
use ecad_core::model::Drawing;
use ecad_core::pour::{fill_board, Fill};
use ecad_core::suggest::cost::{bends, Figures};
use ecad_core::suggest::{figures_of, put, sharing, Suggestion};
use ecad_core::{Board, BoardCopper, Netlist, Track, Via};
use uuid::Uuid;

use crate::board::Ready;
use crate::routers::Routed;

/// The rules a routed board must not break, each with why: what a fab or
/// KiCad's DRC would fail. Not in it: NarrowForNet (a class's width is what
/// KiCad routes at, not a least), Unrouted (that is `open`), the stand-in
/// schematic's rules, and DFM warnings (slivers, acid traps).
pub const GATE: [(Rule, &str); 6] = [
    (
        Rule::TooClose,
        "copper of two nets closer than their gap, copper too near a hole, or holes closer than the fab's hole gap: a short or a failed DRC",
    ),
    (
        Rule::NarrowForFab,
        "a track narrower than the fab can etch",
    ),
    (
        Rule::NearEdge,
        "copper too near the board's edge: cut into when the board is milled",
    ),
    (
        Rule::TrackOffBoard,
        "copper off the board: not made, or cut through",
    ),
    (
        Rule::ViaSpan,
        "a via joining layers the stackup can't drill between",
    ),
    (
        Rule::InKeepout,
        "copper in a keep-out the board's designer drew",
    ),
];

/// Whether `rule` is in the [`GATE`].
pub fn in_gate(rule: Rule) -> bool {
    GATE.iter().any(|(r, _)| *r == rule)
}

/// What judging found.
pub struct Judged {
    pub open: usize,
    pub gate: usize,
    pub gate_by_rule: BTreeMap<String, usize>,
    /// Gate problems on rules the board relaxes, counted apart.
    pub relaxed_problems: usize,
    /// New problems on rules outside the gate, by rule.
    pub other: BTreeMap<String, usize>,
    pub length_mm: f64,
    pub direct_mm: f64,
    pub vias: usize,
    pub bends: usize,
    pub sharp: usize,
    pub worst_detour: f64,
    /// Pads that share another's way into their pour.
    pub shared: usize,
    pub refill_s: f64,
    /// A hash of the laid copper (see [`copper_hash`]).
    pub copper: String,
    /// Each gate problem: its rule, message and place, board millimetres.
    pub gate_problems: Vec<String>,
    /// Where each gate problem is, board millimetres.
    pub gate_at: Vec<Pt>,
    /// Each connection left open: its two pads' places.
    pub open_ends: Vec<(Pt, Pt)>,
    /// The board with the routing laid, its fill and its copper.
    pub laid: Drawing,
    pub fill: Vec<Fill>,
    pub laid_copper: BoardCopper,
}

impl Judged {
    /// Whether nothing is open and nothing broke the gate.
    pub fn clean(&self) -> bool {
        self.open == 0 && self.gate == 0
    }
}

/// Judge what a router made of `board`: its suggestions, or the board it
/// left.
pub fn judge_routed(board: &Ready, routed: &Routed) -> Judged {
    match &routed.board {
        Some(drawing) => judge_drawing(board, drawing),
        None => judge(board, &routed.suggestions),
    }
}

/// Judge `suggestions` routed on `board`.
pub fn judge(board: &Ready, suggestions: &[Suggestion]) -> Judged {
    crate::system::stage("judge");
    // 1. Lay every suggestion that found a way, as Lay route does.
    let mut laid = board.drawing.clone();
    for laying in suggestions.iter().filter_map(|s| s.result.as_ref().ok()) {
        put(&mut laid, laying);
    }
    let figures = figures_of(suggestions);
    judge_laid(board, laid, figures, copper_hash(suggestions))
}

/// Judge `laid`, `board` as a router left it, by the copper it has that
/// `board` hasn't. Its straight length is its ratsnest without that
/// copper, less what's still open: with pins swapped it isn't `board`'s.
pub fn judge_drawing(board: &Ready, laid: &Drawing) -> Judged {
    crate::system::stage("judge");
    let empty = Board::default();
    let (start, now) = (
        board_of(&board.drawing).unwrap_or(&empty),
        board_of(laid).unwrap_or(&empty),
    );
    let had: HashSet<Uuid> = start
        .tracks
        .iter()
        .map(|t| t.id)
        .chain(start.vias.iter().map(|v| v.id))
        .collect();
    let mut tracks: HashMap<Uuid, &Track> = now
        .tracks
        .iter()
        .filter(|t| !had.contains(&t.id))
        .map(|t| (t.id, t))
        .collect();
    let vias: Vec<&Via> = now.vias.iter().filter(|v| !had.contains(&v.id)).collect();
    let copper = hash_of(tracks.values().copied(), vias.iter().copied());
    let length_of = |t: &Track| -> f64 { t.points.windows(2).map(|w| w[0].distance(w[1])).sum() };
    let mut figures = Figures {
        length: now
            .tracks
            .iter()
            .filter(|t| !had.contains(&t.id))
            .map(length_of)
            .sum::<f64>()
            + 0.0,
        vias: vias.len(),
        worst_detour: 1.0,
        ..Figures::default()
    };
    let mut bend = |own: &[Track]| {
        let (all, sharp) = bends(own);
        figures.bends += all;
        figures.sharp += sharp;
    };
    // Route by route, then any track no route has a record of.
    let mut worst: f64 = 1.0;
    for route in &now.routes {
        let own: Vec<Track> = route
            .tracks
            .iter()
            .filter_map(|id| tracks.remove(id).cloned())
            .collect();
        bend(&own);
        let straight = route.from.distance(route.to);
        if route.from_pad.is_some() && route.to_pad.is_some() && straight > 1e-6 {
            worst = worst.max(own.iter().map(length_of).sum::<f64>() / straight);
        }
    }
    for track in tracks.into_values() {
        bend(std::slice::from_ref(track));
    }
    figures.worst_detour = worst;

    let mut bare = laid.clone();
    if let Some(b) = bare
        .board_page_index()
        .and_then(|page| bare.pages[page].board.as_mut())
    {
        b.tracks.retain(|t| had.contains(&t.id));
        b.vias.retain(|v| had.contains(&v.id));
        b.routes.clear();
    }
    let fill = fill_board(&bare, &board.footprints);
    let all = Connections::new(&BoardCopper::with_fills(
        &bare,
        &board.footprints,
        Some(&fill),
    ));
    figures.direct = all.routability().length;
    let mut judged = judge_laid(board, laid.clone(), figures, copper);
    let open: f64 = judged.open_ends.iter().map(|(a, b)| a.distance(*b)).sum();
    judged.direct_mm = (judged.direct_mm - open).max(0.0);
    judged
}

fn board_of(drawing: &Drawing) -> Option<&Board> {
    drawing.pages[drawing.board_page_index()?].board.as_ref()
}

/// Judge `laid`, `board` with a router's copper on it, whose `figures` and
/// hash (`hashed`) these are.
fn judge_laid(board: &Ready, laid: Drawing, figures: Figures, hashed: String) -> Judged {
    // 2. Refill.
    let started = Instant::now();
    let fill = fill_board(&laid, &board.footprints);
    let refill_s = started.elapsed().as_secs_f64();
    // 3. Open: a connection a pour now makes is routed.
    let copper = BoardCopper::with_fills(&laid, &board.footprints, Some(&fill));
    let open_list = Connections::new(&copper).list;
    let open = open_list.len();
    let open_ends = open_list.iter().map(|c| (c.from.at, c.to.at)).collect();
    // 4. Problems new since the board was made ready.
    let report = checks::run(&laid, &board.footprints, Some(&fill));
    let (mut gate, mut relaxed_problems) = (0, 0);
    let mut gate_by_rule = BTreeMap::new();
    let mut other = BTreeMap::new();
    let mut gate_problems = Vec::new();
    let mut gate_at = Vec::new();
    for issue in report
        .open
        .iter()
        .filter(|i| !board.start_keys.contains(&i.key))
    {
        let name = format!("{:?}", issue.rule);
        if !in_gate(issue.rule) {
            *other.entry(name).or_insert(0) += 1;
        } else if board.relaxed.contains(&issue.rule) {
            relaxed_problems += 1;
        } else {
            gate += 1;
            let at = match issue.place {
                checks::Place::Board { at, .. } => {
                    gate_at.push(at);
                    format!(" at ({:.3}, {:.3})", at.x, at.y)
                }
                _ => String::new(),
            };
            gate_problems.push(format!("{name}: {}{at}", issue.message));
            *gate_by_rule.entry(name).or_insert(0) += 1;
        }
    }
    // 5. Measures.
    let shared = board_of(&laid).map_or(0, |b| {
        sharing(&laid, &Netlist::new(&laid), b, &copper, &fill).pads
    });
    Judged {
        open,
        gate,
        gate_by_rule,
        relaxed_problems,
        other,
        length_mm: figures.length,
        direct_mm: figures.direct,
        vias: figures.vias,
        bends: figures.bends,
        sharp: figures.sharp,
        worst_detour: figures.worst_detour,
        shared,
        refill_s,
        copper: hashed,
        gate_problems,
        gate_at,
        open_ends,
        laid,
        fill,
        laid_copper: copper,
    }
}

/// A hash of the copper `suggestions` lay: each track's layer and points
/// and each via's place, to 1 µm, sorted (as Candidates' `same_copper`
/// compares), FNV-1a 64, in hex.
pub fn copper_hash(suggestions: &[Suggestion]) -> String {
    let layings = || suggestions.iter().filter_map(|s| s.result.as_ref().ok());
    hash_of(
        layings().flat_map(|l| &l.tracks),
        layings().flat_map(|l| &l.vias),
    )
}

/// [`copper_hash`] of `tracks` and `vias`, in any order.
fn hash_of<'a>(
    tracks: impl Iterator<Item = &'a Track>,
    vias: impl Iterator<Item = &'a Via>,
) -> String {
    let um = |v: f64| (v * 1000.0).round() as i64;
    let mut pieces: Vec<String> = Vec::new();
    for track in tracks {
        let points: Vec<(i64, i64)> = track.points.iter().map(|p| (um(p.x), um(p.y))).collect();
        pieces.push(format!("{:?}{points:?}", track.layer));
    }
    for via in vias {
        pieces.push(format!("via({},{})", um(via.at.x), um(via.at.y)));
    }
    pieces.sort();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in pieces.iter().flat_map(|p| p.bytes().chain(*b"\n")) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}
