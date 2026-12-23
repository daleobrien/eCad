//! Breeding boards (G1 of `docs/breeding_plan.md`): crossing two whole
//! routed boards. A child keeps board A's copper but for a few nets, which
//! it takes from board B; where the two clash A's routes go, and what's
//! open then is routed again. Set against it, **clearing**: the same nets
//! taken off A and routed again, with nothing from B.
//!
//! By whole nets, as the routes of one net join in different places on
//! each board and may share a via. Only copper a move may take up
//! ([`Try::loose`]) is ever taken off or brought in.
//!
//! [`CrossTrials`] tries both on Route's ways, for the eval.

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

use super::moves::{self, Move};
use super::whole::{board_of, Whole};
use super::{beats, cleared, BoardScore, Try};
use crate::board_copper::segment_distance;
use crate::connections::End;
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::laid::{LaidRoute, PadRef};
use crate::model::Drawing;
use crate::suggest::breaks::CLEARINGS;
use crate::suggest::{lay, suggest_rip_up, Suggestion};
use crate::topo::Steer;
use crate::tuning;

/// A net's loose copper on a board.
#[derive(Default)]
pub(super) struct Own {
    pub ids: HashSet<Uuid>,
    pub pieces: Vec<(Pt, Pt)>,
}

/// The loose copper of `on`, by net.
pub(super) fn loose_by_net(on: &Try) -> BTreeMap<usize, Own> {
    let copper = &on.copper;
    let of_group = copper.net_of_group();
    let base = copper.track_base();
    let net_at = |i: usize| of_group.get(&copper.group[base + i]).copied();
    let mut out: BTreeMap<usize, Own> = BTreeMap::new();
    for (i, track) in copper.tracks.iter().enumerate() {
        if let (true, Some(net)) = (on.loose.contains(&track.id), net_at(i)) {
            let own = out.entry(net).or_default();
            own.ids.insert(track.id);
            own.pieces
                .extend(track.points.windows(2).map(|w| (w[0], w[1])));
        }
    }
    for (i, via) in copper.vias.iter().enumerate() {
        let net = net_at(copper.tracks.len() + i);
        if let (true, Some(net)) = (on.loose.contains(&via.id), net) {
            let own = out.entry(net).or_default();
            own.ids.insert(via.id);
            own.pieces.push((via.at, via.at));
        }
    }
    out
}

/// `net` and the nets whose copper in `by` comes nearest its own, within
/// `tuning.breed.reach`, at most `tuning.breed.nets` of them. None of
/// `kept`.
pub(super) fn with_near(
    by: &BTreeMap<usize, Own>,
    net: usize,
    kept: &HashSet<usize>,
) -> Vec<usize> {
    let limits = &tuning::current().breed;
    let mut out = vec![net];
    let Some(own) = by.get(&net) else {
        return out;
    };
    let mut near: Vec<(f64, usize)> = by
        .iter()
        .filter(|(n, _)| **n != net && !kept.contains(n))
        .map(|(n, other)| {
            let gap = own
                .pieces
                .iter()
                .flat_map(|a| other.pieces.iter().map(move |b| (a, b)))
                .map(|(a, b)| segment_distance(a.0, a.1, b.0, b.1))
                .fold(f64::INFINITY, f64::min);
            (gap, *n)
        })
        .filter(|(gap, _)| *gap <= limits.reach)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    out.extend(near.into_iter().take(limits.nets).map(|(_, n)| n));
    out
}

/// The nets with too many pads to cross (ground, say): they stay A's.
pub(super) fn many_pads(on: &Try) -> HashSet<usize> {
    let mut pads: HashMap<usize, usize> = HashMap::new();
    for net in on.copper.pads.iter().filter_map(|p| p.net) {
        *pads.entry(net).or_default() += 1;
    }
    let most = tuning::current().breed.pads;
    pads.retain(|_, n| *n > most);
    pads.into_keys().collect()
}

/// `a` with its loose copper of `nets` gone and `b`'s laid in its place,
/// and then without its own routes that clash with those. Gives the pieces
/// of `a`'s track taken up too. What that leaves open isn't routed.
pub(super) fn crossed(whole: &Whole, a: &Try, b: &Try, nets: &[usize]) -> (Drawing, Vec<(Pt, Pt)>) {
    let ids_of = |by: BTreeMap<usize, Own>| -> HashSet<Uuid> {
        by.into_iter()
            .filter(|(net, _)| nets.contains(net))
            .flat_map(|(_, own)| own.ids)
            .collect()
    };
    let mut gone = ids_of(loose_by_net(a));
    let brought = ids_of(loose_by_net(b));
    let mut drawing = a.drawing.clone();
    moves::remove(&mut drawing, &gone);
    if let (Some(page), Some(from)) = (drawing.board_page_index(), board_of(&b.drawing)) {
        if let Some(board) = drawing.pages[page].board.as_mut() {
            let mine = |id: &Uuid| brought.contains(id);
            let tracks = from.tracks.iter().filter(|t| mine(&t.id));
            board.tracks.extend(tracks.cloned());
            let vias = from.vias.iter().filter(|v| mine(&v.id));
            board.vias.extend(vias.cloned());
            let routes = from.routes.iter();
            let routes = routes.filter(|r| r.tracks.iter().chain(&r.vias).any(mine));
            board.routes.extend(routes.cloned());
        }
    }
    for _ in 0..CLEARINGS {
        let now = Try::new(whole, drawing.clone(), Vec::new(), Vec::new());
        if now.score.broken <= a.score.broken {
            break;
        }
        let up = clashing(&now, &brought);
        if up.is_empty() {
            break;
        }
        moves::remove(&mut drawing, &up);
        gone.extend(up);
    }
    let tracks = a.copper.tracks.iter().filter(|t| gone.contains(&t.id));
    let freed = tracks.flat_map(|t| t.points.windows(2).map(|w| (w[0], w[1])));
    (drawing, freed.collect())
}

/// The loose routes in the rules `now` breaks that aren't of `brought`.
fn clashing(now: &Try, brought: &HashSet<Uuid>) -> HashSet<Uuid> {
    let named: HashSet<&Uuid> = now.breaks.iter().flatten().collect();
    let Some(board) = board_of(&now.drawing) else {
        return HashSet::new();
    };
    fn own(r: &LaidRoute) -> impl Iterator<Item = Uuid> + '_ {
        r.tracks.iter().chain(&r.vias).copied()
    }
    let routes = board.routes.iter().filter(|r| {
        own(r).all(|id| now.loose.contains(&id) && !brought.contains(&id))
            && own(r).any(|id| named.contains(&id))
    });
    routes.flat_map(own).collect()
}

/// `drawing` with `wanted` routed by `engine` with rip-up, laid, and
/// cleared of what breaks more rules than `had`; `None` when `go_on`
/// stopped it.
pub(super) fn mended(
    whole: &Whole,
    had: usize,
    mut drawing: Drawing,
    wanted: &[(End, End)],
    engine: &'static dyn RouteEngine,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Try> {
    let steer = Steer::default().with_engine(Some(engine));
    let laid = suggest_rip_up(&drawing, whole.footprints, wanted, steer, go_on)?;
    lay(&mut drawing, &laid);
    let next = Try::new(whole, drawing, Vec::new(), Vec::new());
    Some(cleared(whole, had, next))
}

/// Crossing and clearing tried on Route's ways, a pair of trials for each
/// connection open in the best way and each way that joins it (G1).
pub struct CrossTrials<'a> {
    whole: Whole<'a>,
    /// The ways laid, best first.
    boards: Vec<Try>,
    pub pairs: Vec<CrossPair>,
    /// Connections open in the best way; of those, the ones another way
    /// joins; and of those, the ones on a net with too many pads.
    pub open: usize,
    pub joined: usize,
    pub kept: usize,
}

/// A connection open in the best way, and a way that joins it.
pub struct CrossPair {
    /// Which connection, and which way (0 is the best, never here).
    pub connection: usize,
    pub way: usize,
    ends: (PadRef, PadRef),
    /// The nets crossed or cleared, the connection's first.
    pub nets: Vec<usize>,
}

/// What one trial made.
pub struct CrossOutcome {
    pub score: BoardScore,
    /// Whether it's better than the best way, and than both parents.
    pub better: bool,
    pub better_than_both: bool,
    pub routings: usize,
}

/// The most connections tried on a board, and ways for each.
const CONNECTIONS: usize = 8;
const WAYS: usize = 4;

impl<'a> CrossTrials<'a> {
    /// `None` without a board or a way.
    pub fn new(
        drawing: &Drawing,
        footprints: &'a HashMap<String, Footprint>,
        ways: &[&[Suggestion]],
    ) -> Option<Self> {
        let whole = Whole::new(drawing, footprints)?;
        let mut boards: Vec<Try> = ways
            .iter()
            .map(|way| {
                let mut laid = drawing.clone();
                lay(&mut laid, way);
                Try::new(&whole, laid, Vec::new(), Vec::new())
            })
            .collect();
        boards.sort_by(|a, b| a.score.cost().compare(&b.score.cost()));
        let best = boards.first()?;
        let kept = many_pads(best);
        let by: Vec<_> = boards.iter().map(loose_by_net).collect();
        let mut trials = Self {
            pairs: Vec::new(),
            open: best.open.len(),
            joined: 0,
            kept: 0,
            boards: Vec::new(),
            whole,
        };
        let mut tried = 0;
        for (connection, (from, to)) in best.open.iter().enumerate() {
            let with: Vec<usize> = (1..boards.len())
                .filter(|&b| joins(&boards[b], from, to))
                .collect();
            if with.is_empty() {
                continue;
            }
            trials.joined += 1;
            let Some(net) = net_of(best, from) else {
                continue;
            };
            if kept.contains(&net) {
                trials.kept += 1;
                continue;
            }
            tried += 1;
            if tried > CONNECTIONS {
                continue;
            }
            let ends = (pad_of(from), pad_of(to));
            for way in with.into_iter().take(WAYS) {
                let nets = with_near(&by[way], net, &kept);
                trials.pairs.push(CrossPair {
                    connection,
                    way,
                    ends,
                    nets,
                });
            }
        }
        trials.boards = boards;
        Some(trials)
    }

    /// The best way's score.
    pub fn before(&self) -> BoardScore {
        self.boards[0].score
    }

    /// `pair` crossed, and what's open mended with `engine`.
    pub fn crossed(&self, pair: &CrossPair, engine: &'static dyn RouteEngine) -> CrossOutcome {
        let (a, b) = (&self.boards[0], &self.boards[pair.way]);
        let (drawing, freed) = crossed(&self.whole, a, b, &pair.nets);
        let m = Move::rerouting(HashSet::new(), None);
        self.finish(pair, drawing, &m, &freed, engine)
    }

    /// `pair`'s nets taken off the best way and routed again with `engine`,
    /// the connection first.
    pub fn cleared(&self, pair: &CrossPair, engine: &'static dyn RouteEngine) -> CrossOutcome {
        let a = &self.boards[0];
        let by = loose_by_net(a);
        let nets = pair.nets.iter().filter_map(|n| by.get(n));
        let rip = nets.flat_map(|own| own.ids.iter().copied()).collect();
        let m = Move::rerouting(rip, Some(pair.ends));
        let mut drawing = a.drawing.clone();
        let freed = moves::take_up(&mut drawing, &m, &self.whole, a).unwrap_or_default();
        self.finish(pair, drawing, &m, &freed, engine)
    }

    fn finish(
        &self,
        pair: &CrossPair,
        drawing: Drawing,
        m: &Move,
        freed: &[(Pt, Pt)],
        engine: &'static dyn RouteEngine,
    ) -> CrossOutcome {
        let a = &self.boards[0];
        let wanted = moves::wanted(&drawing, m, &self.whole, &a.open, freed);
        let mut routings = 0;
        let mut count = || {
            routings += 1;
            true
        };
        let had = a.score.broken;
        let next = mended(&self.whole, had, drawing, &wanted, engine, &mut count);
        let score = next.expect("nothing stops it").score;
        let better = beats(&score, &a.score);
        CrossOutcome {
            score,
            better,
            better_than_both: better && beats(&score, &self.boards[pair.way].score),
            routings,
        }
    }
}

fn pad_of(end: &End) -> PadRef {
    PadRef {
        placement: end.placement,
        pad: end.pad,
    }
}

/// Where pad `end` is in `on`'s copper.
fn pad_at(on: &Try, end: &End) -> Option<usize> {
    let pads = &on.copper.pads;
    pads.iter()
        .position(|p| p.placement == end.placement && p.index == end.pad)
}

pub(super) fn net_of(on: &Try, end: &End) -> Option<usize> {
    on.copper.pads[pad_at(on, end)?].net
}

/// Whether `on` joins the pads `from` and `to`.
pub(super) fn joins(on: &Try, from: &End, to: &End) -> bool {
    match (pad_at(on, from), pad_at(on, to)) {
        (Some(a), Some(b)) => on.copper.group[a] == on.copper.group[b],
        _ => false,
    }
}
