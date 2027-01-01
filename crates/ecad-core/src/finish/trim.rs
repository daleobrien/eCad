//! Trimming dead copper: what routing, re-routing and hand edits leave
//! behind that connects nothing.
//!
//! - A track's ends that run past the last thing they meet (a pad, a via,
//!   another track, a pour) are cut back to it; a track that meets fewer
//!   than two things, or nothing but itself, goes.
//! - A via that meets nothing goes, and so does one that meets only a
//!   single track (a dead end down to another layer).
//! - Copper on no net goes: an island of tracks and vias reaching no pad,
//!   or copper whose pads are on no net. A via on its own in pours of one
//!   net on two layers or more stays: it stitches them.
//! - Two vias of one net that overlap, or sit closer than the fab's via
//!   gap, are merged first ([`merge_vias`]): the one at a pad's centre is
//!   kept (else the one more tracks meet), and the other's tracks are
//!   moved onto it.
//! - Two vias of one net or more in one pad are merged too
//!   ([`merge_pad_vias`]): one in the pad's middle is kept, else the one
//!   more tracks meet, moved to the middle where a via fits; the others'
//!   tracks are moved onto it, and stubs left lying all in the pad go. Only
//!   when every track moved stays clear and no pads joined come apart.
//!
//! A pour joins only copper of its own net (it fills round the rest).
//!
//! Each removal can leave more dead copper, so it's done again until
//! nothing changes. What it meets follows the board's connection rules
//! ([`BoardCopper`]): a track meets a pad, via or track with a corner in
//! it, or with another track's corner on it, or where their copper overlaps
//! with no corner there (a via on the middle of a track).

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board::{Board, CopperLayer, Track, Via};
use crate::board_copper::{tracks_overlap, BoardCopper, PadSite};
use crate::clearance::Router;
use crate::footprint::Footprint;
use crate::geometry::polygon_contains;
use crate::geometry::{Geometry, Pt};
use crate::model::Drawing;
use crate::netlist::{Netlist, TOLERANCE};
use crate::rules::NetLimits;

/// What [`trim_dead_copper`] took away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trimmed {
    pub tracks_removed: usize,
    pub tracks_shortened: usize,
    pub vias_removed: usize,
    /// Vias merged into another of their net too close to them, or in
    /// the same pad.
    pub vias_merged: usize,
    /// Vias moved to the middle of their pad as others merged into them.
    pub vias_centred: usize,
}

impl Trimmed {
    pub fn is_empty(&self) -> bool {
        *self == Trimmed::default()
    }

    /// "Removed 3 dead tracks and 1 lone via; shortened 2 tracks." or
    /// "No dead copper to trim."
    pub fn note(&self) -> String {
        if self.is_empty() {
            return "No dead copper to trim.".into();
        }
        let count =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let mut removed = Vec::new();
        if self.tracks_removed > 0 {
            removed.push(count(self.tracks_removed, "dead track", "dead tracks"));
        }
        if self.vias_removed > 0 {
            removed.push(count(self.vias_removed, "lone via", "lone vias"));
        }
        let mut parts = Vec::new();
        if self.vias_merged > 0 {
            let merged = count(self.vias_merged, "doubled via", "doubled vias");
            parts.push(format!("Merged {merged}"));
        }
        if self.vias_centred > 0 {
            let centred = if self.vias_centred == 1 {
                "1 via to its pad's middle".to_string()
            } else {
                format!("{} vias to their pads' middles", self.vias_centred)
            };
            let verb = if parts.is_empty() { "Moved" } else { "moved" };
            parts.push(format!("{verb} {centred}"));
        }
        if !removed.is_empty() {
            let verb = if parts.is_empty() {
                "Removed"
            } else {
                "removed"
            };
            parts.push(format!("{verb} {}", removed.join(" and ")));
        }
        if self.tracks_shortened > 0 {
            let shortened = count(self.tracks_shortened, "track", "tracks");
            parts.push(if parts.is_empty() {
                format!("Shortened {shortened}")
            } else {
                format!("shortened {shortened}")
            });
        }
        format!("{}.", parts.join("; "))
    }
}

/// Trim the board's dead copper (see the module notes). Routes the router
/// laid that lose copper are no longer re-flowed: their records go.
pub fn trim_dead_copper(drawing: &mut Drawing, footprints: &HashMap<String, Footprint>) -> Trimmed {
    trim_using(drawing, |drawing| BoardCopper::new(drawing, footprints))
}

/// [`trim_dead_copper`], with `copper_of` working out the copper's
/// connections each pass.
fn trim_using(drawing: &mut Drawing, copper_of: impl Fn(&Drawing) -> BoardCopper) -> Trimmed {
    let mut trimmed = Trimmed::default();
    let mut shortened: HashSet<Uuid> = HashSet::new();
    let mut touched: HashSet<Uuid> = HashSet::new();
    let copper = copper_of(drawing);
    if let Some(board) = board_mut(drawing) {
        let merged = merge_vias(board, &copper);
        trimmed.vias_merged = merged.vias.len();
        touched.extend(merged.vias.iter().chain(&merged.tracks));
    }
    let in_pads = merge_pad_vias(drawing, &copper_of);
    trimmed.vias_merged += in_pads.vias.len();
    trimmed.vias_centred = in_pads.centred;
    touched.extend(in_pads.vias.iter().chain(&in_pads.tracks));
    trimmed.tracks_removed += in_pads.stubs;
    // Each pass removes at least one item, so this always ends; the limit
    // only guards against a mistake.
    for _ in 0..1000 {
        let copper = copper_of(drawing);
        let Some(board) = board_mut(drawing) else {
            break;
        };
        let pass = dead_copper(board, &copper);
        if pass.is_empty() {
            break;
        }
        for (id, points) in &pass.cut {
            if let Some(track) = board.tracks.iter_mut().find(|t| t.id == *id) {
                track.points = points.clone();
                shortened.insert(*id);
                touched.insert(*id);
            }
        }
        let before = (board.tracks.len(), board.vias.len());
        board.tracks.retain(|t| !pass.tracks.contains(&t.id));
        board.vias.retain(|v| !pass.vias.contains(&v.id));
        trimmed.tracks_removed += before.0 - board.tracks.len();
        trimmed.vias_removed += before.1 - board.vias.len();
        touched.extend(pass.tracks.iter().chain(&pass.vias));
        shortened.retain(|id| !pass.tracks.contains(id));
    }
    trimmed.tracks_shortened = shortened.len();
    if let Some(board) = board_mut(drawing) {
        forget_touched(board, &touched);
    }
    trimmed
}

/// Drop the records of routes with any of the copper `touched`.
pub(crate) fn forget_touched(board: &mut Board, touched: &HashSet<Uuid>) {
    board.routes.retain(|route| {
        let mut own = route.tracks.iter().chain(&route.vias);
        !own.any(|id| touched.contains(id))
    });
}

/// Take the tracks and vias on `nets` (indices into the netlist) off the
/// board, and the records of the routes they made; `copper` is the board's
/// as it is. Returns how many tracks and vias went.
pub fn remove_net_copper(
    drawing: &mut Drawing,
    copper: &BoardCopper,
    nets: &HashSet<usize>,
) -> (usize, usize) {
    let of_group = copper.net_of_group();
    let ids = copper.tracks.iter().map(|t| t.id);
    let ids = ids.chain(copper.vias.iter().map(|v| v.id));
    let groups = copper.group.iter().skip(copper.track_base());
    let going: HashSet<Uuid> = ids
        .zip(groups)
        .filter(|(_, group)| of_group.get(group).is_some_and(|net| nets.contains(net)))
        .map(|(id, _)| id)
        .collect();
    let Some(board) = board_mut(drawing) else {
        return (0, 0);
    };
    let gone = board.delete_items(&going);
    forget_touched(board, &going);
    (gone.tracks, gone.vias)
}

/// Take every track and via off the board, and the records of the routes
/// they made. Returns how many tracks and vias went.
pub fn clear_tracks_and_vias(drawing: &mut Drawing) -> (usize, usize) {
    let Some(board) = board_mut(drawing) else {
        return (0, 0);
    };
    let count = (board.tracks.len(), board.vias.len());
    board.tracks.clear();
    board.vias.clear();
    board.routes.clear();
    count
}

fn board_mut(drawing: &mut Drawing) -> Option<&mut Board> {
    let index = drawing.board_page_index()?;
    drawing.pages[index].board.as_mut()
}

/// One pass's findings.
#[derive(Default)]
struct Pass {
    tracks: HashSet<Uuid>,
    vias: HashSet<Uuid>,
    /// Tracks cut back, with the points they keep.
    cut: Vec<(Uuid, Vec<Pt>)>,
}

impl Pass {
    fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.vias.is_empty() && self.cut.is_empty()
    }
}

/// A pour: its layer, net (an index into the netlist) and outline.
struct Pour {
    layer: CopperLayer,
    net: Option<usize>,
    outline: Vec<Pt>,
}

/// The board's pours. One without an outline of its own covers the board.
fn pours(board: &Board, copper: &BoardCopper) -> Vec<Pour> {
    board
        .zones
        .iter()
        .enumerate()
        .map(|(i, zone)| Pour {
            layer: zone.layer,
            net: copper.zone_nets.get(i).copied().flatten(),
            outline: crate::pour::outline_of(zone, board).to_vec(),
        })
        .filter(|pour| pour.outline.len() >= 3)
        .collect()
}

/// Whether copper on net `net` at `p`, on the layers `on` says, is joined
/// by a pour: one of its own net there. A pour fills round other nets'
/// copper, so a pour of another net joins nothing; copper that reaches
/// no pad (`net` `None`) may be the pour's own, a stitching via.
fn in_pour(pours: &[Pour], net: Option<usize>, on: impl Fn(CopperLayer) -> bool, p: Pt) -> bool {
    net.is_some()
        && pours
            .iter()
            .any(|pour| on(pour.layer) && net == pour.net && polygon_contains(&pour.outline, p))
}

/// Whether `via` (on no net) stitches pours: it sits in pours of one net
/// on two of its layers or more.
fn stitches(pours: &[Pour], via: &Via) -> bool {
    let mut layers: HashMap<usize, HashSet<CopperLayer>> = HashMap::new();
    for pour in pours {
        if let Some(net) = pour.net {
            if via.on(pour.layer) && polygon_contains(&pour.outline, via.at) {
                layers.entry(net).or_default().insert(pour.layer);
            }
        }
    }
    layers.values().any(|layers| layers.len() >= 2)
}

/// The vias of `board` (`copper` is its connections) that would stitch its
/// pours together were they on their own: in pours of one net on two layers
/// or more.
pub(crate) fn stitching_vias(board: &Board, copper: &BoardCopper) -> HashSet<Uuid> {
    let pours = pours(board, copper);
    let vias = board.vias.iter().filter(|via| stitches(&pours, via));
    vias.map(|via| via.id).collect()
}

/// What [`merge_vias`] changed: the vias it took away, and the tracks it
/// moved onto the vias kept.
#[derive(Default)]
struct Merged {
    vias: HashSet<Uuid>,
    tracks: HashSet<Uuid>,
}

/// Merge each two vias of one net on `board` (`copper` is its
/// connections) that overlap or sit closer than the fab's via gap, and
/// join the same layers: the one at a pad's centre is kept, else the one
/// more tracks meet, else the first; the other goes, and the corners of
/// its tracks that met it move onto the one kept. Done again until no two
/// are too close.
fn merge_vias(board: &mut Board, copper: &BoardCopper) -> Merged {
    let mut merged = Merged::default();
    let gap = board.limits().via_gap;
    let nets = copper.net_of_group();
    let via_base = copper.track_base() + copper.tracks.len();
    let net_of: HashMap<Uuid, usize> = copper
        .vias
        .iter()
        .enumerate()
        .filter_map(|(v, via)| Some((via.id, *nets.get(&copper.group[via_base + v])?)))
        .collect();
    // At a pad's centre, on a layer of the via, on its net.
    let centred = |via: &Via| {
        copper.pads.iter().any(|pad| {
            pad.layers & via.layers() != 0
                && pad.center.distance(via.at) < 1e-3
                && pad.net.is_some()
                && pad.net == net_of.get(&via.id).copied()
        })
    };
    // Pairs left be: either gone would leave loose a track it's joined to
    // only by its ring.
    let mut left: HashSet<(Uuid, Uuid)> = HashSet::new();
    for _ in 0..board.vias.len().pow(2) {
        let vias = &board.vias;
        let pair = (0..vias.len()).find_map(|i| {
            ((i + 1)..vias.len())
                .find(|&j| {
                    let (a, b) = (&vias[i], &vias[j]);
                    let net = net_of.get(&a.id);
                    net.is_some()
                        && net == net_of.get(&b.id)
                        && !left.contains(&(a.id, b.id))
                        && a.span == b.span
                        && a.at.distance(b.at) - (a.diameter + b.diameter) / 2.0 < gap - 1e-6
                })
                .map(|j| (i, j))
        });
        let Some((i, j)) = pair else {
            break;
        };
        let met = |via: &Via| board.tracks.iter().filter(|t| meets_via(t, via)).count();
        let rank = |via: &Via| (centred(via), met(via));
        let (mut keep, mut drop) = if rank(&vias[j]) > rank(&vias[i]) {
            (j, i)
        } else {
            (i, j)
        };
        let loosens = |drop: usize, keep: usize| {
            board.tracks.iter().any(|t| {
                !meets_via(t, &vias[drop])
                    && ring_place(t, &vias[drop]).is_some()
                    && !meets_via(t, &vias[keep])
                    && ring_place(t, &vias[keep]).is_none()
            })
        };
        if loosens(drop, keep) {
            (keep, drop) = (drop, keep);
            if loosens(drop, keep) {
                left.insert((vias[i].id, vias[j].id));
                continue;
            }
        }
        let to = vias[keep].at;
        let gone = vias[drop].clone();
        for track in &mut board.tracks {
            if !meets_via(track, &gone) {
                continue;
            }
            for p in &mut track.points {
                if p.distance(gone.at) <= gone.diameter / 2.0 && p.distance(to) > 1e-9 {
                    *p = to;
                }
            }
            track.points.dedup_by(|a, b| a.distance(*b) < 1e-9);
            merged.tracks.insert(track.id);
        }
        board.vias.remove(drop);
        merged.vias.insert(gone.id);
    }
    merged
}

/// What [`merge_pad_vias`] changed: the vias it took away, the tracks and
/// vias it moved or took away, how many vias it moved to a pad's middle
/// and how many stubs it took away.
#[derive(Default)]
struct PadMerged {
    vias: HashSet<Uuid>,
    tracks: HashSet<Uuid>,
    centred: usize,
    stubs: usize,
}

/// Merge the vias of one net in one pad (on a layer of the pad, the
/// same span) into one: the one in the pad's middle is kept, else the
/// one more tracks meet, else the first; it moves to the pad's middle
/// where a via fits there. The others go, and the corners of their tracks
/// that met them move onto the one kept; a track left lying all in a pad
/// of its net it meets goes (a stub from the via to the pad it's in now).
/// Done for a pad only when every track moved stays clear of other nets'
/// copper and the pads stay joined just as they were (`copper_of` works
/// out the connections); else that pad's vias are left as they are.
fn merge_pad_vias(
    drawing: &mut Drawing,
    copper_of: &impl Fn(&Drawing) -> BoardCopper,
) -> PadMerged {
    let mut merged = PadMerged::default();
    let Some(page) = drawing.board_page_index() else {
        return merged;
    };
    let netlist = Netlist::new(drawing);
    let Some(board) = drawing.pages[page].board.as_ref() else {
        return merged;
    };
    let limits = NetLimits::new(drawing, &netlist, board);
    let names: Vec<String> = netlist.nets.iter().map(|n| n.name.clone()).collect();
    let mut tried: HashSet<(Uuid, usize)> = HashSet::new();
    let mut copper = copper_of(drawing);
    for _ in 0..1000 {
        let Some(board) = drawing.pages[page].board.as_ref() else {
            break;
        };
        let nets = copper.net_of_group();
        let via_base = copper.track_base() + copper.tracks.len();
        let via_net = |id: Uuid| {
            let v = copper.vias.iter().position(|v| v.id == id)?;
            nets.get(&copper.group[via_base + v]).copied()
        };
        // The next pad with two vias of its net in it or more.
        let found = copper.pads.iter().find_map(|pad| {
            let net = pad.net?;
            if tried.contains(&(pad.placement, pad.index)) {
                return None;
            }
            let ins: Vec<&Via> = board
                .vias
                .iter()
                .filter(|v| {
                    pad.layers & v.layers() != 0 && pad.contains(v.at) && via_net(v.id) == Some(net)
                })
                .collect();
            let span = ins
                .iter()
                .map(|v| v.span)
                .find(|span| ins.iter().filter(|v| v.span == *span).count() >= 2)?;
            let ids: Vec<Uuid> = ins
                .iter()
                .filter(|v| v.span == span)
                .map(|v| v.id)
                .collect();
            Some((pad.clone(), ids))
        });
        let Some((pad, ids)) = found else {
            break;
        };
        tried.insert((pad.placement, pad.index));
        let router = Router::from_parts(copper.clone(), limits.clone(), names.clone());
        let Some(change) = pad_merge(&router, board, &pad, &ids) else {
            continue;
        };
        let before = pads_joined(&copper);
        let Some(board) = board_mut(drawing) else {
            break;
        };
        let old = (board.tracks.clone(), board.vias.clone());
        board.vias.retain(|v| !change.gone.contains(&v.id));
        if let Some(kept) = board.vias.iter_mut().find(|v| v.id == change.kept) {
            kept.at = change.at;
        }
        for (id, points) in &change.moved {
            if let Some(track) = board.tracks.iter_mut().find(|t| t.id == *id) {
                track.points = points.clone();
            }
        }
        board.tracks.retain(|t| !change.stubs.contains(&t.id));
        let after = copper_of(drawing);
        if pads_joined(&after) != before {
            if let Some(board) = board_mut(drawing) {
                (board.tracks, board.vias) = old;
            }
            continue;
        }
        copper = after;
        merged.vias.extend(change.gone.iter().copied());
        merged.tracks.extend(change.moved.iter().map(|(id, _)| *id));
        merged.tracks.extend(change.stubs.iter().copied());
        merged.tracks.insert(change.kept);
        merged.stubs += change.stubs.len();
        merged.centred += usize::from(change.centred);
    }
    merged
}

/// One pad's vias merged ([`pad_merge`]).
struct PadChange {
    /// The via kept, and where it goes.
    kept: Uuid,
    at: Pt,
    centred: bool,
    /// The vias that go.
    gone: Vec<Uuid>,
    /// Tracks with corners moved, and their corners now.
    moved: Vec<(Uuid, Vec<Pt>)>,
    /// Tracks that go: left lying all in a pad.
    stubs: Vec<Uuid>,
}

/// How the vias `ids` of one net in `pad` merge into one (see
/// [`merge_pad_vias`]), round the copper `router` knows; `None` when a
/// track moved would clash.
fn pad_merge(router: &Router, board: &Board, pad: &PadSite, ids: &[Uuid]) -> Option<PadChange> {
    let copper = router.copper();
    let vias: Vec<&Via> = ids
        .iter()
        .filter_map(|id| board.vias.iter().find(|v| v.id == *id))
        .collect();
    let centred = |via: &Via| via.at.distance(pad.center) < 1e-3;
    let met = |via: &Via| board.tracks.iter().filter(|t| meets_via(t, via)).count();
    let keep = *vias
        .iter()
        .enumerate()
        .max_by_key(|(i, via)| (centred(via), met(via), std::cmp::Reverse(*i)))?
        .1;
    let via_base = copper.track_base() + copper.tracks.len();
    let start_of_via = |via: &Via| {
        let v = copper.vias.iter().position(|c| c.id == via.id)?;
        Some(router.start_of(via_base + v))
    };
    let start = start_of_via(keep)?;
    // Every pad of the net any of them is in must hold the via kept too.
    let pads_in: Vec<&PadSite> = copper
        .pads
        .iter()
        .filter(|p| {
            p.net == pad.net
                && p.layers & keep.layers() != 0
                && vias.iter().any(|v| p.contains(v.at))
        })
        .collect();
    let holds = |at: Pt| pads_in.iter().all(|p| p.contains(at));
    // A via at the pad's middle: clear of other nets' copper, keep-outs
    // and the net's other vias.
    let r = keep.diameter / 2.0;
    let gap = router.limits().fab.via_gap;
    let fits = |at: Pt| {
        crate::keepout::via_clear(&copper.keepouts, at, r)
            && router.via_in_the_way(start, at, r).is_none()
            && board
                .vias
                .iter()
                .filter(|v| !ids.contains(&v.id) && v.layers() & keep.layers() != 0)
                .all(|v| v.at.distance(at) - (v.diameter / 2.0 + r) >= gap - 1e-6)
    };
    let mut places = Vec::new();
    if !centred(keep) && holds(pad.center) && fits(pad.center) {
        places.push((pad.center, true));
    }
    if holds(keep.at) {
        places.push((keep.at, false));
    }
    let track_base = copper.track_base();
    places.into_iter().find_map(|(at, centred)| {
        let mut moved = Vec::new();
        for track in &board.tracks {
            let on: Vec<&&Via> = vias.iter().filter(|v| meets_via(track, v)).collect();
            if on.is_empty() {
                continue;
            }
            let mut points = track.points.clone();
            let mut shifted = vec![false; points.len()];
            for (p, s) in points.iter_mut().zip(&mut shifted) {
                if on.iter().any(|v| p.distance(v.at) <= v.diameter / 2.0) && p.distance(at) > 1e-9
                {
                    *p = at;
                    *s = true;
                }
            }
            if !shifted.contains(&true) {
                continue;
            }
            // Each piece that moved stays clear of other nets' copper.
            let t = copper.tracks.iter().position(|c| c.id == track.id)?;
            let from = router.start_of(track_base + t);
            let half = track.width / 2.0;
            for i in 0..points.len().saturating_sub(1) {
                let (a, b) = (points[i], points[i + 1]);
                if (shifted[i] || shifted[i + 1])
                    && a.distance(b) > 1e-9
                    && router
                        .in_the_way(from, track.layer, half, a, &[b], b)
                        .is_some()
                {
                    return None;
                }
            }
            points.dedup_by(|a, b| a.distance(*b) < 1e-9);
            moved.push((track.id, points));
        }
        // Tracks of the net left lying all in a pad of their layer that
        // holds the via: stubs from it to the pad it's in.
        let stubs = moved
            .iter()
            .filter(|(id, points)| {
                let Some(track) = board.tracks.iter().find(|t| t.id == *id) else {
                    return false;
                };
                points.len() < 2
                    || copper.pads.iter().any(|p| {
                        p.net == pad.net
                            && p.has_layer(track.layer)
                            && p.contains(at)
                            && points.iter().all(|q| p.contains(*q))
                            && points.windows(2).all(|w| p.contains((w[0] + w[1]) * 0.5))
                    })
            })
            .map(|(id, _)| *id)
            .collect();
        Some(PadChange {
            kept: keep.id,
            at,
            centred,
            gone: ids.iter().copied().filter(|id| *id != keep.id).collect(),
            moved,
            stubs,
        })
    })
}

/// Which pads are joined: for each pad, the first pad of its group.
fn pads_joined(copper: &BoardCopper) -> Vec<usize> {
    let mut first: HashMap<usize, usize> = HashMap::new();
    (0..copper.pads.len())
        .map(|i| *first.entry(copper.group[i]).or_insert(i))
        .collect()
}

/// What's dead on `board` as it is (`copper` is its connections).
fn dead_copper(board: &Board, copper: &BoardCopper) -> Pass {
    let mut pass = Pass::default();
    let pours = pours(board, copper);
    let tracks = &board.tracks;
    let vias = &board.vias;
    let nets = copper.net_of_group();

    // Copper on no net (reaching no pad on a net) goes, but for vias
    // stitching a net's pours together.
    let track_base = copper.track_base();
    let via_base = track_base + copper.tracks.len();
    let track_net = |t: usize| nets.get(&copper.group[track_base + t]).copied();
    let via_net = |v: usize| nets.get(&copper.group[via_base + v]).copied();
    for (t, track) in tracks.iter().enumerate() {
        if track_net(t).is_none() {
            pass.tracks.insert(track.id);
        }
    }
    let mut stitching: HashSet<Uuid> = HashSet::new();
    for (v, via) in vias.iter().enumerate() {
        if via_net(v).is_some() {
            continue;
        }
        let met = tracks.iter().any(|track| meets_via(track, via));
        if !met && stitches(&pours, via) {
            stitching.insert(via.id);
        } else {
            pass.vias.insert(via.id);
        }
    }

    // Tracks: kept between the first and last places they meet something.
    for (t, track) in tracks.iter().enumerate() {
        if pass.tracks.contains(&track.id) {
            continue;
        }
        let meets = meeting_places(t, tracks, vias, copper, (&pours, track_net(t)));
        match keep_between(&track.points, &meets) {
            None => {
                pass.tracks.insert(track.id);
            }
            Some(kept) if kept != track.points => pass.cut.push((track.id, kept)),
            Some(_) => {}
        }
    }

    // Vias: kept where they're in a pad or a pour, or meet two things or
    // more, tracks or the edges of pads.
    for (v, via) in vias.iter().enumerate() {
        if pass.vias.contains(&via.id) || stitching.contains(&via.id) {
            continue;
        }
        let pad = copper
            .pads
            .iter()
            .any(|pad| pad.layers & via.layers() != 0 && pad.contains(via.at));
        let pour = in_pour(&pours, via_net(v), |layer| via.on(layer), via.at);
        let tracks_met = tracks
            .iter()
            .enumerate()
            .filter(|(t, track)| {
                let joined = copper.group[track_base + t] == copper.group[via_base + v];
                !pass.tracks.contains(&track.id)
                    && (meets_via(track, via) || (joined && ring_place(track, via).is_some()))
            })
            .count();
        let pads_met = copper
            .pads
            .iter()
            .enumerate()
            .filter(|(p, pad)| {
                copper.group[*p] == copper.group[via_base + v]
                    && !pad.unplated
                    && pad.layers & via.layers() != 0
                    && pad.distance_to_segment(via.at, via.at) <= via.diameter / 2.0
            })
            .count();
        if !pad && !pour && tracks_met + pads_met < 2 {
            pass.vias.insert(via.id);
        }
    }
    pass
}

fn meets_via(track: &Track, via: &Via) -> bool {
    via.on(track.layer)
        && track
            .points
            .iter()
            .any(|p| p.distance(via.at) <= via.diameter / 2.0)
}

/// Where along track `t` (as a corner index plus the way to the next) it
/// meets something: a pad, via, pour or track at one of its corners,
/// another track's corner on it, or copper it's joined to that overlaps its
/// own with no corner there (where it comes nearest).
fn meeting_places(
    t: usize,
    tracks: &[Track],
    vias: &[Via],
    copper: &BoardCopper,
    (pours, net): (&[Pour], Option<usize>),
) -> Vec<f64> {
    let track = &tracks[t];
    let layer = track.layer;
    let mut places = Vec::new();
    for (i, &p) in track.points.iter().enumerate() {
        let pad = copper
            .pads
            .iter()
            .any(|pad| pad.has_layer(layer) && pad.contains(p));
        let via = vias
            .iter()
            .any(|via| via.on(layer) && p.distance(via.at) <= via.diameter / 2.0);
        let pour = in_pour(pours, net, |l| l == layer, p);
        let other = tracks
            .iter()
            .enumerate()
            .any(|(u, o)| u != t && o.layer == layer && Netlist::is_on(p, &o.points));
        if pad || via || pour || other {
            places.push(i as f64);
        }
    }
    for (u, other) in tracks.iter().enumerate() {
        if u == t || other.layer != layer {
            continue;
        }
        for &q in &other.points {
            if let Some(s) = place_on(q, &track.points) {
                places.push(s);
            }
        }
    }
    places.extend(overlaps(t, tracks, vias, copper));
    places
}

/// Where along track `t` its copper overlaps a pad, via or track it's
/// joined to with no corner of either on the other, as the board joins them
/// ([`BoardCopper`]).
fn overlaps(t: usize, tracks: &[Track], vias: &[Via], copper: &BoardCopper) -> Vec<f64> {
    let track = &tracks[t];
    let half = track.width / 2.0;
    let track_base = copper.track_base();
    let via_base = track_base + tracks.len();
    let own = copper.group[track_base + t];
    let mut places = Vec::new();
    for (p, pad) in copper.pads.iter().enumerate() {
        if copper.group[p] != own
            || pad.unplated
            || !pad.has_layer(track.layer)
            || track.points.iter().any(|q| pad.contains(*q))
        {
            continue;
        }
        let to = |q: Pt| pad.distance_to_segment(q, q);
        places.extend(nearest_place(&track.points, half, to));
    }
    for (v, via) in vias.iter().enumerate() {
        if copper.group[via_base + v] == own && !meets_via(track, via) {
            places.extend(ring_place(track, via));
        }
    }
    for (u, other) in tracks.iter().enumerate() {
        let corner_on =
            |a: &Track, b: &Track| a.points.iter().any(|q| Netlist::is_on(*q, &b.points));
        if u == t
            || other.layer != track.layer
            || copper.group[track_base + u] != own
            || corner_on(track, other)
            || corner_on(other, track)
            || !tracks_overlap(track, other)
        {
            continue;
        }
        let to = |q: Pt| {
            let pieces = other.points.windows(2);
            pieces
                .map(|w| Geometry::distance_to_segment(q, w[0], w[1]))
                .fold(f64::INFINITY, f64::min)
        };
        places.extend(nearest_place(&track.points, half + other.width / 2.0, to));
    }
    places
}

/// Where along `track` `via`'s ring overlaps its copper, nearest the via's
/// middle; `None` where it doesn't.
fn ring_place(track: &Track, via: &Via) -> Option<f64> {
    if !via.on(track.layer) {
        return None;
    }
    let reach = (via.diameter + track.width) / 2.0;
    nearest_place(&track.points, reach, |q| q.distance(via.at))
}

/// Where along `path` it comes nearest something `to` away (by the way from
/// a point to it), as a corner index plus the fraction of the way to the
/// next; `None` when that's farther than `reach`.
fn nearest_place(path: &[Pt], reach: f64, to: impl Fn(Pt) -> f64) -> Option<f64> {
    /// Enough to find it within a nanometre on any board.
    const HALVINGS: usize = 60;
    let nearest = path.windows(2).enumerate().map(|(i, w)| {
        let point = |f: f64| w[0] + (w[1] - w[0]) * f;
        let (mut lo, mut hi) = (0.0, 1.0);
        // The distance to a pad, a via's middle or a piece of track only
        // falls then rises along a piece, so close in on its least.
        for _ in 0..HALVINGS {
            let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if to(point(a)) <= to(point(b)) {
                hi = b;
            } else {
                lo = a;
            }
        }
        let f = (lo + hi) / 2.0;
        (i as f64 + f, to(point(f)))
    });
    nearest
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, away)| *away <= reach + 1e-9)
        .map(|(place, _)| place)
}

/// Where `p` lies on `path`, as a corner index plus the fraction of the
/// way to the next; `None` if it's not on it.
fn place_on(p: Pt, path: &[Pt]) -> Option<f64> {
    path.windows(2).enumerate().find_map(|(i, w)| {
        if Geometry::distance_to_segment(p, w[0], w[1]) >= TOLERANCE {
            return None;
        }
        let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
        let length2 = dx * dx + dy * dy;
        let f = if length2 > 0.0 {
            (((p.x - w[0].x) * dx + (p.y - w[0].y) * dy) / length2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Some(i as f64 + f)
    })
}

/// The part of `points` between the first and last of `places`; `None`
/// when it meets fewer than two places (apart) and so goes.
fn keep_between(points: &[Pt], places: &[f64]) -> Option<Vec<Pt>> {
    if points.len() < 2 {
        return None;
    }
    let first = places.iter().copied().fold(f64::INFINITY, f64::min);
    let last = places.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !first.is_finite() || at(points, first).distance(at(points, last)) < TOLERANCE {
        return None;
    }
    let mut kept = vec![at(points, first)];
    let next_corner = first.floor() as usize + 1;
    let last_corner = last.ceil() as usize;
    kept.extend(points.iter().take(last_corner).skip(next_corner).copied());
    let end = at(points, last);
    if kept.last().is_none_or(|p| p.distance(end) >= 1e-6) {
        kept.push(end);
    }
    // A cut a hair from a corner keeps that corner as it was.
    if kept.len() == points.len() && kept.iter().zip(points).all(|(a, b)| a.distance(*b) < 1e-6) {
        return Some(points.to_vec());
    }
    Some(kept)
}

/// The point `s` along `points` (a corner index plus a fraction).
fn at(points: &[Pt], s: f64) -> Pt {
    let i = (s.floor() as usize).min(points.len() - 1);
    let f = s - i as f64;
    if i + 1 >= points.len() || f <= 0.0 {
        return points[i];
    }
    let (a, b) = (points[i], points[i + 1]);
    Pt::new(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_part_between_the_first_and_last_meeting() {
        let line = [Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 10.0)];
        // Met at its start and halfway up its second leg.
        let kept = keep_between(&line, &[0.0, 1.5]).expect("kept");
        assert_eq!(
            kept,
            vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 5.0)]
        );
        // Met at both ends: kept whole.
        assert_eq!(keep_between(&line, &[2.0, 0.0]).expect("kept"), line);
        // Met once, or nowhere: it goes.
        assert_eq!(keep_between(&line, &[1.0]), None);
        assert_eq!(keep_between(&line, &[]), None);
    }

    #[test]
    fn finds_where_a_point_lies_along_a_path() {
        let line = [Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 10.0)];
        assert_eq!(place_on(Pt::new(5.0, 0.0), &line), Some(0.5));
        assert_eq!(place_on(Pt::new(10.0, 2.5), &line), Some(1.25));
        assert_eq!(place_on(Pt::new(5.0, 5.0), &line), None);
    }

    fn two_part_board(tracks: Vec<Track>, vias: Vec<Via>) -> (Drawing, HashMap<String, Footprint>) {
        use crate::board::BoardPlacement;
        use crate::footprint::Pad;
        use crate::model::Page;
        use crate::model::Size;
        let mut board = Board::default();
        for (n, x) in [(1u128, 10.0), (2, 30.0)] {
            board.placements.push(BoardPlacement {
                id: Uuid::from_u128(n),
                part: Uuid::from_u128(n + 10),
                footprint: "TWO".into(),
                offset: Pt::new(x, 10.0),
                ..BoardPlacement::default()
            });
        }
        board.tracks = tracks;
        board.vias = vias;
        let footprint = Footprint {
            name: "TWO".into(),
            pads: [(1, -1.0), (2, 1.0)]
                .into_iter()
                .map(|(number, x)| Pad {
                    number,
                    center: Pt::new(x, 0.0),
                    size: Size::new(1.0, 1.0),
                    ..Pad::default()
                })
                .collect(),
            ..Footprint::default()
        };
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                board: Some(board),
                ..Page::default()
            }],
            ..Drawing::default()
        };
        (drawing, HashMap::from([("TWO".to_string(), footprint)]))
    }

    /// The copper's connections with every pad and pour on one net (the
    /// boards here have no schematic to give them nets).
    fn on_one_net(
        footprints: &HashMap<String, Footprint>,
    ) -> impl Fn(&Drawing) -> BoardCopper + '_ {
        move |drawing| {
            let mut copper = BoardCopper::new(drawing, footprints);
            for pad in &mut copper.pads {
                pad.net = Some(1);
            }
            copper.zone_nets = vec![Some(1); copper.zone_nets.len()];
            copper
        }
    }

    fn top(points: &[(f64, f64)]) -> Track {
        let points = points.iter().map(|&(x, y)| Pt::new(x, y)).collect();
        Track::new(CopperLayer::Top, 0.25, points)
    }

    fn via(x: f64, y: f64) -> Via {
        Via {
            id: Uuid::new_v4(),
            at: Pt::new(x, y),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        }
    }

    #[test]
    fn trims_stubs_dead_ends_islands_and_lone_vias() {
        // Pads at x 9, 11 (first part) and 29, 31 (second), y 10.
        let joined = top(&[(11.0, 10.0), (29.0, 10.0), (29.0, 15.0)]);
        let joined_id = joined.id;
        let tracks = vec![
            // Pad to pad, running on past the second pad: cut back.
            joined,
            // A stub off it, going nowhere: goes.
            top(&[(20.0, 10.0), (20.0, 5.0)]),
            // To a via that goes nowhere: both go.
            top(&[(9.0, 10.0), (9.0, 30.0)]),
            // An island: goes.
            top(&[(60.0, 40.0), (70.0, 40.0)]),
        ];
        let vias = vec![via(9.0, 30.0), via(50.0, 45.0)];
        let (mut drawing, footprints) = two_part_board(tracks, vias);
        let trimmed = trim_using(&mut drawing, on_one_net(&footprints));
        assert_eq!(
            trimmed,
            Trimmed {
                tracks_removed: 3,
                tracks_shortened: 1,
                vias_removed: 2,
                vias_merged: 0,
                vias_centred: 0,
            }
        );
        let board = drawing.pages[0].board.as_ref().expect("board");
        assert_eq!(board.tracks.len(), 1);
        assert_eq!(board.tracks[0].id, joined_id);
        assert_eq!(
            board.tracks[0].points,
            vec![Pt::new(11.0, 10.0), Pt::new(29.0, 10.0)]
        );
        assert!(board.vias.is_empty());
        // Nothing more to trim the second time.
        assert!(trim_using(&mut drawing, on_one_net(&footprints)).is_empty());
    }

    #[test]
    fn a_track_into_a_pour_and_a_via_joining_two_tracks_stay() {
        let tracks = vec![
            top(&[(11.0, 10.0), (20.0, 10.0)]),
            top(&[(20.0, 10.0), (29.0, 10.0)]),
            // Off a pad into a pour's outline.
            top(&[(31.0, 10.0), (31.0, 30.0)]),
        ];
        // A via where the first two meet.
        let (mut drawing, footprints) = two_part_board(tracks, vec![via(20.0, 10.0)]);
        {
            let board = drawing.pages[0].board.as_mut().expect("board");
            let mut zone = crate::board::Zone::new("GND", CopperLayer::Top);
            zone.outline = vec![
                Pt::new(25.0, 25.0),
                Pt::new(40.0, 25.0),
                Pt::new(40.0, 40.0),
                Pt::new(25.0, 40.0),
            ];
            board.zones.push(zone);
        }
        assert!(trim_using(&mut drawing, on_one_net(&footprints)).is_empty());
    }

    /// A pad-to-pad track on net 1 and, off the first pad, a track down to
    /// a through via; under a pour over the whole board, on the bottom, of
    /// `pour_net`. What's left after one pass.
    fn dead_end_under_a_pour(pour_net: usize) -> (usize, usize) {
        use crate::test_copper::pad;
        let joined = top(&[(10.0, 10.0), (30.0, 10.0)]);
        let down = top(&[(10.0, 10.0), (10.0, 20.0)]);
        let end = via(10.0, 20.0);
        let board = Board {
            tracks: vec![joined.clone(), down.clone()],
            vias: vec![end.clone()],
            zones: vec![crate::board::Zone::new("NET", CopperLayer::Bottom)],
            ..Board::default()
        };
        // Both tracks and the via are joined to the first pad.
        let copper = BoardCopper {
            pads: vec![pad("A", 10.0, 10.0, 1), pad("B", 30.0, 10.0, 1)],
            tracks: vec![joined, down],
            vias: vec![end],
            via_nets: Vec::new(),
            zone_nets: vec![Some(pour_net)],
            group: vec![0, 0, 0, 0, 0],
            keepouts: Vec::new(),
            vias_in_pads: true,
        };
        let pass = dead_copper(&board, &copper);
        (
            board.tracks.len() - pass.tracks.len(),
            board.vias.len() - pass.vias.len(),
        )
    }

    #[test]
    fn a_pour_of_another_net_joins_nothing() {
        // The via leads nowhere: the pour isn't its net's. (The track
        // down to it goes in the next pass.)
        assert_eq!(dead_end_under_a_pour(2), (2, 0));
        // A pour of their own net joins them.
        assert_eq!(dead_end_under_a_pour(1), (2, 1));
    }

    #[test]
    fn copper_on_no_net_goes() {
        // Pad to pad, but the pads are on no net.
        let (mut drawing, footprints) =
            two_part_board(vec![top(&[(11.0, 10.0), (29.0, 10.0)])], Vec::new());
        let trimmed = trim_dead_copper(&mut drawing, &footprints);
        assert_eq!(trimmed.tracks_removed, 1);
    }

    #[test]
    fn a_via_stitching_pours_of_one_net_stays() {
        let pour = |net: &str, layer| {
            let mut zone = crate::board::Zone::new(net, layer);
            zone.outline = vec![
                Pt::new(40.0, 20.0),
                Pt::new(60.0, 20.0),
                Pt::new(60.0, 40.0),
                Pt::new(40.0, 40.0),
            ];
            zone
        };
        let stitched = |zones: Vec<crate::board::Zone>| {
            let (mut drawing, footprints) = two_part_board(Vec::new(), vec![via(50.0, 30.0)]);
            drawing.pages[0].board.as_mut().expect("board").zones = zones;
            trim_using(&mut drawing, on_one_net(&footprints)).vias_removed
        };
        // In pours of one net on both faces: it stitches them.
        assert_eq!(
            stitched(vec![
                pour("GND", CopperLayer::Top),
                pour("GND", CopperLayer::Bottom)
            ]),
            0
        );
        // In a pour on one face only: it joins nothing.
        assert_eq!(stitched(vec![pour("GND", CopperLayer::Top)]), 1);
    }

    #[test]
    fn two_overlapping_vias_of_one_net_merge_into_one() {
        // Pads at x 9, 11 (first part) and 29, 31 (second), y 10, on the
        // top. A via in the middle of the pad at x 11, a second 0.25 mm
        // off it (overlapping), and from that one a bottom track to a via
        // in the pad at x 29.
        let centred = via(11.0, 10.0);
        let doubled = via(11.0, 10.25);
        let far = via(29.0, 10.0);
        let bottom = Track::new(
            CopperLayer::Bottom,
            0.25,
            vec![
                Pt::new(11.0, 10.25),
                Pt::new(20.0, 10.25),
                Pt::new(29.0, 10.0),
            ],
        );
        let bottom_id = bottom.id;
        let (mut drawing, footprints) = two_part_board(
            vec![bottom],
            vec![centred.clone(), doubled.clone(), far.clone()],
        );
        let trimmed = trim_using(&mut drawing, on_one_net(&footprints));
        assert_eq!(trimmed.vias_merged, 1);
        assert_eq!(trimmed.note(), "Merged 1 doubled via.");
        let board = drawing.pages[0].board.as_ref().expect("board");
        // The one in the pad's middle is kept; the track moved onto it.
        let ids: Vec<Uuid> = board.vias.iter().map(|v| v.id).collect();
        assert_eq!(ids, vec![centred.id, far.id]);
        let track = board
            .tracks
            .iter()
            .find(|t| t.id == bottom_id)
            .expect("kept");
        assert_eq!(track.points.first(), Some(&centred.at));
        assert_eq!(track.points.last(), Some(&far.at));
        // Still joined, pad to pad.
        let copper = on_one_net(&footprints)(&drawing);
        let pad = |x: f64| {
            copper
                .pads
                .iter()
                .position(|p| p.center.distance(Pt::new(x, 10.0)) < 1e-6)
                .expect("pad")
        };
        assert_eq!(copper.group[pad(11.0)], copper.group[pad(29.0)]);
        // Nothing more to merge or trim.
        assert!(trim_using(&mut drawing, on_one_net(&footprints)).is_empty());
    }

    #[test]
    fn clearing_takes_every_track_and_via() {
        let (mut drawing, _) = two_part_board(
            vec![top(&[(11.0, 10.0), (29.0, 10.0)])],
            vec![via(5.0, 5.0)],
        );
        assert_eq!(clear_tracks_and_vias(&mut drawing), (1, 1));
        let board = drawing.pages[0].board.as_ref().expect("board");
        assert!(board.tracks.is_empty() && board.vias.is_empty());
    }

    #[test]
    fn a_nets_copper_goes_and_the_records_of_its_routes() {
        use crate::laid::{fingerprint, LaidRoute};
        let one = top(&[(11.0, 10.0), (29.0, 10.0)]);
        let other = top(&[(9.0, 10.0), (9.0, 15.0)]);
        let lone = via(5.0, 5.0);
        let (kept, own) = (other.id, one.id);
        let record = |track: &Track| LaidRoute {
            id: Uuid::new_v4(),
            style: Default::default(),
            width: track.width,
            from: track.points[0],
            from_pad: None,
            to: track.points[1],
            to_pad: None,
            legs: Vec::new(),
            tracks: vec![track.id],
            vias: Vec::new(),
            fingerprint: fingerprint([track], []),
            extra: Default::default(),
        };
        let routes = vec![record(&one), record(&other)];
        let (mut drawing, footprints) = two_part_board(vec![one, other], vec![lone]);
        drawing.pages[0].board.as_mut().expect("board").routes = routes;
        let mut copper = BoardCopper::new(&drawing, &footprints);
        // The pads the first track joins on net 1, the others on net 2.
        for pad in &mut copper.pads {
            let joined = (10.5..29.5).contains(&pad.center.x);
            pad.net = Some(if joined { 1 } else { 2 });
        }
        let nets = |net| HashSet::from([net]);
        assert_eq!(remove_net_copper(&mut drawing, &copper, &nets(3)), (0, 0));
        assert_eq!(remove_net_copper(&mut drawing, &copper, &nets(1)), (1, 0));
        let board = drawing.pages[0].board.as_ref().expect("board");
        // Copper on no net stays, and the other net's.
        assert_eq!((board.tracks[0].id, board.vias.len()), (kept, 1));
        assert_eq!(board.routes.len(), 1);
        assert!(!board.routes[0].tracks.contains(&own));
    }

    #[test]
    fn the_note_says_what_went() {
        assert_eq!(Trimmed::default().note(), "No dead copper to trim.");
        let t = Trimmed {
            tracks_removed: 3,
            tracks_shortened: 1,
            vias_removed: 1,
            vias_merged: 0,
            vias_centred: 0,
        };
        assert_eq!(
            t.note(),
            "Removed 3 dead tracks and 1 lone via; shortened 1 track."
        );
        let t = Trimmed {
            tracks_removed: 2,
            vias_merged: 1,
            vias_centred: 1,
            ..Trimmed::default()
        };
        assert_eq!(
            t.note(),
            "Merged 1 doubled via; moved 1 via to its pad's middle; removed 2 dead tracks."
        );
    }
}
