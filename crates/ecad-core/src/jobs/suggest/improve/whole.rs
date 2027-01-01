//! How a whole board scores, so boards with different swaps compare.
//!
//! Route's own score ([`crate::suggest::Candidate::cost`]) divides length
//! by the straight-line length of the connections routed. A swap changes
//! that length: a good one makes both shorter, and could score worse. So
//! here every board is divided by one length, the ratsnest of the board
//! as it was given with no tracks on it. The gates are much the same: rules
//! a fab would fail that copper breaks (too close, but also near or off
//! the board's edge, in a keep-out or too narrow), then connections open.
//! So are the charges for vias, bends and pads sharing a way into a pour. Two of its terms are left out,
//! since they too are a connection's own: the worst detour (long tracks
//! count in the length) and the room to spare. A connection open is
//! charged its straight length, so leaving a long one out never looks
//! short.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use uuid::Uuid;

use super::scope::{Goal, Scope};
use super::shorten::Within;
use crate::board::{Board, Track, Via};
use crate::board_copper::BoardCopper;
use crate::connections::{Connection, Connections, End};
use crate::exits::square_bends;
use crate::fnv::Fnv;
use crate::footprint::Footprint;
use crate::geometry::{path_length, Pt};
use crate::lengths::lengths;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::{fill_board_with, Fill, FillMemo};
use crate::rules::NetLimits;
use crate::suggest::breaks::{about, breaks};
use crate::suggest::cost::{bends, Cost, Figures};
use crate::suggest::{sharing, Sharing};
use crate::trim::clear_tracks_and_vias;
use crate::tuning;

/// A whole board's figures: all its tracks and vias, whoever laid them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardScore {
    /// Places copper breaks a rule a fab would fail (see
    /// [`crate::suggest::breaks`]).
    pub broken: usize,
    /// Connections still open, and their straight-line length, millimetres.
    pub open: usize,
    pub open_length: f64,
    /// Track length, millimetres.
    pub length: f64,
    pub vias: usize,
    /// Its bends, but for those that are only there for a track to leave a pad
    /// square ([`crate::exits::square_bends`]).
    pub bends: usize,
    pub sharp: usize,
    /// Pads that share another's way into their pour
    /// ([`crate::suggest::sharing`]); 0 when that isn't charged for.
    pub shared: usize,
    /// What its length is divided by, the same for every board of a run.
    pub reference: f64,
}

impl BoardScore {
    /// What it costs: rules broken, then open, then quality (lower better).
    pub fn cost(&self) -> Cost {
        Figures {
            clashes: self.broken,
            unrouted: self.open,
            length: self.length + self.open_length,
            direct: self.reference,
            vias: self.vias,
            bends: self.bends,
            sharp: self.sharp,
            worst_detour: 1.0,
            margin: None,
            moved: 0,
            shared: self.shared,
        }
        .cost()
    }

    /// E.g. "score 1.24: 3 open, 812.4 mm, 41 vias, 160 bends".
    pub fn summary(&self) -> String {
        let broken = match self.broken {
            0 => String::new(),
            n => format!("{n} breaking rules, "),
        };
        format!(
            "score {:.3}: {broken}{} open, {:.1} mm, {} vias, {} bends",
            self.cost().quality,
            self.open,
            self.length,
            self.vias,
            self.bends
        )
    }
}

/// A board looked at.
pub(super) struct Seen {
    pub score: BoardScore,
    pub mark: u64,
    /// The connections a move may route (see [`Whole::open`]).
    pub open: Vec<(End, End)>,
    /// The tracks and vias a move may take up.
    pub loose: HashSet<Uuid>,
    pub copper: Arc<BoardCopper>,
    /// For each rule broken, the tracks and vias that break it.
    pub breaks: Vec<Vec<Uuid>>,
    /// The copper that joins pads sharing a way into their pour.
    pub sharing: HashSet<Uuid>,
}

/// What every board of a run is scored with.
pub(super) struct Whole<'a> {
    pub footprints: &'a HashMap<String, Footprint>,
    reference: f64,
    /// The last fills: a pour nothing has come near isn't filled again.
    memo: RefCell<FillMemo>,
    /// The only copper a move may take up, if not all of it.
    within: Option<Within>,
    /// The only connections a move may route, if not all of them.
    goal: Option<Goal>,
    /// Whether pins and gates may swap.
    pub swaps: bool,
}

impl<'a> Whole<'a> {
    /// `None` when `drawing` has no board.
    pub fn new(drawing: &Drawing, footprints: &'a HashMap<String, Footprint>) -> Option<Self> {
        board_of(drawing)?;
        let mut bare = drawing.clone();
        clear_tracks_and_vias(&mut bare);
        let reference = Connections::new(&BoardCopper::new(&bare, footprints))
            .routability()
            .length;
        Some(Self {
            footprints,
            reference,
            memo: RefCell::default(),
            within: None,
            goal: None,
            swaps: true,
        })
    }

    /// [`Self::new`], held to `scope` on `drawing`.
    pub fn scoped(
        drawing: &Drawing,
        footprints: &'a HashMap<String, Footprint>,
        scope: Option<&Scope>,
    ) -> Option<Self> {
        let mut whole = Self::new(drawing, footprints)?;
        let Some(scope) = scope else {
            return Some(whole);
        };
        if let Some(only) = &scope.routes {
            whole.keep_to(drawing, only);
        }
        if let Some(wanted) = &scope.wanted {
            whole.goal = Some(Goal::new(&whole.copper(drawing), wanted));
        }
        whole.swaps = scope.swaps;
        Some(whole)
    }

    /// Let moves take up only the routes of `only` on `given`, the board
    /// the run began with, and what's laid in their place.
    pub fn keep_to(&mut self, given: &Drawing, only: &HashSet<Uuid>) {
        self.within = Some(Within::new(given, only));
    }

    /// The copper of `drawing`'s board, its pours filled.
    pub fn copper(&self, drawing: &Drawing) -> BoardCopper {
        self.filled(drawing).1
    }

    /// The fills of `drawing`'s pours, and its copper with them.
    pub fn filled(&self, drawing: &Drawing) -> (Vec<Fill>, BoardCopper) {
        self.filled_with(drawing, &Netlist::new(drawing))
    }

    /// [`Self::filled`], `drawing`'s nets being `netlist`.
    fn filled_with(&self, drawing: &Drawing, netlist: &Netlist) -> (Vec<Fill>, BoardCopper) {
        let memo = &mut *self.memo.borrow_mut();
        let fills = fill_board_with(drawing, self.footprints, netlist, Some(memo));
        let copper = BoardCopper::with_netlist(drawing, self.footprints, Some(&fills), netlist);
        (fills, copper)
    }

    /// Whether the run may change all of the board, not some of it.
    pub fn unheld(&self) -> bool {
        self.within.is_none() && self.goal.is_none()
    }

    /// The connections open on `drawing`'s board that may be routed one at
    /// a time: all the run is for, but those of a differential pair.
    pub fn open(&self, drawing: &Drawing) -> Vec<Connection> {
        let netlist = Netlist::new(drawing);
        let (_, copper) = self.filled_with(drawing, &netlist);
        self.may_route(drawing, &netlist, &copper)
    }

    fn may_route(
        &self,
        drawing: &Drawing,
        netlist: &Netlist,
        copper: &BoardCopper,
    ) -> Vec<Connection> {
        let mut list = may_route(drawing, netlist, copper);
        if let Some(goal) = &self.goal {
            list.retain(|c| goal.wants(&c.from, &c.to));
        }
        list
    }

    pub fn look(&self, drawing: &Drawing) -> Seen {
        let netlist = Netlist::new(drawing);
        let (fills, copper) = self.filled_with(drawing, &netlist);
        let empty = Board::default();
        let board = board_of(drawing).unwrap_or(&empty);
        let limits = NetLimits::new(drawing, &netlist, board);
        let breaks: Vec<_> = breaks(board, &copper, &limits, self.footprints)
            .iter()
            .map(about)
            .collect();
        let unrouted = copper.unrouted();
        let (all, sharp) = bends_of(board);
        let mut loose = loose(drawing, &netlist, &copper, board);
        if let Some(within) = &self.within {
            loose.retain(|id| within.has(id));
        }
        let sharing = if tuning::current().cost.shared_pour > 0.0 {
            sharing(drawing, &netlist, board, &copper, &fills)
        } else {
            Sharing::default()
        };
        // A sum of nothing is -0.0, which shows as "-0"; adding 0.0 drops the sign.
        let open_length: f64 = unrouted.iter().map(|l| l.from.distance(l.to)).sum();
        let length: f64 = board.tracks.iter().map(length_of).sum();
        let score = BoardScore {
            broken: breaks.len(),
            open: unrouted.len(),
            open_length: open_length + 0.0,
            length: length + 0.0,
            vias: board.vias.len(),
            bends: all.saturating_sub(square_bends(&copper)),
            sharp,
            shared: sharing.pads,
            reference: self.reference,
        };
        Seen {
            score,
            mark: mark(&copper),
            open: Connections::pairs(&self.may_route(drawing, &netlist, &copper)),
            loose,
            copper: Arc::new(copper),
            breaks,
            sharing: sharing.copper,
        }
    }
}

pub(super) fn board_of(drawing: &Drawing) -> Option<&Board> {
    drawing.pages[drawing.board_page_index()?].board.as_ref()
}

pub(super) fn length_of(track: &Track) -> f64 {
    path_length(&track.points)
}

fn may_route(drawing: &Drawing, netlist: &Netlist, copper: &BoardCopper) -> Vec<Connection> {
    let paired: HashSet<usize> = lengths(drawing, netlist, copper)
        .iter()
        .filter(|l| l.pair.is_some())
        .map(|l| l.net)
        .collect();
    let mut list = Connections::new(copper).list;
    list.retain(|c| !paired.contains(&c.net));
    list
}

/// The nets with a pair or a length to keep, whose routes stay.
pub(in crate::jobs::suggest) fn kept_nets(
    drawing: &Drawing,
    netlist: &Netlist,
    copper: &BoardCopper,
) -> HashSet<usize> {
    let lengths = lengths(drawing, netlist, copper);
    lengths.iter().map(|l| l.net).collect()
}

/// The copper a move may take up: the routes just as the router laid
/// them, but for nets with a pair or a length to keep; and the vias at the
/// ends of their stubs into a pour ([`stub_vias`]).
pub(in crate::jobs::suggest) fn loose(
    drawing: &Drawing,
    netlist: &Netlist,
    copper: &BoardCopper,
    board: &Board,
) -> HashSet<Uuid> {
    let kept = kept_nets(drawing, netlist, copper);
    let of_group = copper.net_of_group();
    let ids = copper.tracks.iter().map(|t| t.id);
    let ids = ids.chain(copper.vias.iter().map(|v| v.id));
    let groups = copper.group.iter().skip(copper.track_base());
    let held: HashSet<Uuid> = ids
        .zip(groups)
        .filter(|(_, group)| of_group.get(group).is_some_and(|net| kept.contains(net)))
        .map(|(id, _)| id)
        .collect();
    let mut loose: HashSet<Uuid> = board
        .routes
        .iter()
        .filter(|route| route.intact(board))
        .flat_map(|route| route.tracks.iter().chain(&route.vias).copied())
        .filter(|id| !held.contains(id))
        .collect();
    let vias = stub_vias(board, &loose);
    loose.extend(vias);
    loose
}

/// The vias that `tracks`' routes end at with nothing to say so: a stub's
/// into a pour isn't in its route's record. Not one another track meets, or
/// one given a net, which was put there to stay.
pub(super) fn stub_vias(board: &Board, tracks: &HashSet<Uuid>) -> Vec<Uuid> {
    let routes = board.routes.iter();
    let routes = routes.filter(|r| r.tracks.iter().any(|id| tracks.contains(id)));
    let ends: Vec<Pt> = routes
        .flat_map(|r| [(r.from, r.from_pad), (r.to, r.to_pad)])
        .filter(|(_, pad)| pad.is_none())
        .map(|(at, _)| at)
        .collect();
    if ends.is_empty() {
        return Vec::new();
    }
    let recorded: HashSet<&Uuid> = board.routes.iter().flat_map(|r| &r.vias).collect();
    let meets = |t: &Track, via: &Via| {
        let reach = via.diameter / 2.0;
        via.on(t.layer) && t.points.iter().any(|p| p.distance(via.at) <= reach)
    };
    let vias = board.vias.iter().filter(|via| {
        via.net.is_none()
            && !recorded.contains(&via.id)
            && ends.iter().any(|at| at.distance(via.at) < 1e-6)
            && !board
                .tracks
                .iter()
                .any(|t| !tracks.contains(&t.id) && meets(t, via))
    });
    vias.map(|via| via.id).collect()
}

/// The bends in `board`'s tracks, and the sharp ones: within each route the
/// router laid, and each other track. (Where routes meet isn't a bend.)
fn bends_of(board: &Board) -> (usize, usize) {
    let mut left: HashMap<Uuid, &Track> = board.tracks.iter().map(|t| (t.id, t)).collect();
    let mut total = (0, 0);
    let mut add = |tracks: &[Track]| {
        let (all, sharp) = bends(tracks);
        total = (total.0 + all, total.1 + sharp);
    };
    for route in &board.routes {
        let own: Vec<Track> = route
            .tracks
            .iter()
            .filter_map(|id| left.remove(id).cloned())
            .collect();
        add(&own);
    }
    for track in left.into_values() {
        add(std::slice::from_ref(track));
    }
    total
}

/// A number for the board in `copper`: the same copper on the same nets,
/// in any order, gives the same one.
fn mark(copper: &BoardCopper) -> u64 {
    let mut total: u64 = 0;
    let mut add = |hash: Fnv| total = total.wrapping_add(hash.finish());
    for track in &copper.tracks {
        let mut hash = Fnv::new();
        hash.eat(u64::from(track.layer.depth()));
        for p in &track.points {
            hash.eat_mm(p.x);
            hash.eat_mm(p.y);
        }
        add(hash);
    }
    for via in &copper.vias {
        let mut hash = Fnv::new();
        hash.eat(u64::MAX);
        hash.eat_mm(via.at.x);
        hash.eat_mm(via.at.y);
        add(hash);
    }
    for (i, pad) in copper.pads.iter().enumerate() {
        let mut hash = Fnv::new();
        hash.eat(u64::MAX - 1);
        hash.eat(i as u64);
        hash.eat(pad.net.map_or(u64::MAX, |n| n as u64));
        add(hash);
    }
    total
}
