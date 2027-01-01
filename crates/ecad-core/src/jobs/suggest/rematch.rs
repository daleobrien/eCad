//! **Re-route to match**: the routes laid before a routing option changed,
//! laid again to go by it. With vias kept out of pads, that's the routes
//! with a via in one; either way, those with a via beside a pad and nearer
//! than its `pad_gap` ([`crate::tuning::Topo`]); with a net's tracks at 0, 45 and 90° only, those with
//! a piece at another angle. These go against the options, so they're laid
//! again whatever that costs. An option loosened leaves nothing wrong, but
//! may make a route shorter: one with a via just outside a pad, now vias
//! may go in pads, or with 45° bends, now any angle will do ([`Loosened`]).
//! Those change only when the new way costs less, counting a via beside a
//! pad as a little worse than one in it.
//!
//! Only routes just as the router laid them are touched, and none on a net
//! with a pair or a length to keep, as Improve does. A connection made by a
//! via in a pad alone (pads back to back, or a pad over a pour) has no
//! record, so a via in a pad that no hand-drawn track meets counts as the
//! router's, though it may have been put there by hand. Routes meeting at a
//! via are laid again together, as the via can't move while one stays. Each
//! such group is taken up on its own and what that leaves open is routed
//! pad to pad; if any of it can't be, or it ends up no better, the group
//! stays as it was. So a run never leaves more to route than there was.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::improve::{kept_nets, loose};
use super::reroute::way_cost;
use super::{plan_connection_along, style_of, Pours, Request};
use crate::band::Style;
use crate::board::{Board, Track, Via};
use crate::board_copper::BoardCopper;
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::{fill_board_with, FillMemo};
use crate::topo::Steer;
use crate::tuning;

/// How far off 0, 45 or 90° a piece's end may be, millimetres: rounding.
const OFF_ANGLE: f64 = 0.005;
/// How near a pad of its net a via beside it is, edge to edge, millimetres.
const BESIDE: f64 = 1.0;
/// What a via beside a pad costs more than one in it, where it may go in
/// and that's what was asked for, millimetres.
const OUTSIDE: f64 = 0.5;
/// How many times groups that couldn't be laid again are tried, others
/// having moved out of their way.
const PASSES: usize = 3;

/// The options loosened since the board was routed: what they now allow is
/// tried too.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Loosened {
    /// Vias may go in pads.
    pub vias: bool,
    /// Tracks may go at more angles: any, or 45° as well as 90°.
    pub angles: bool,
}

/// Routes to lay again together.
#[derive(Clone, Debug, PartialEq)]
struct Group {
    net: usize,
    /// Their records on the board, and vias in pads that have none.
    routes: Vec<Uuid>,
    /// Whether one goes against the options, so any way that doesn't will
    /// do; else only a cheaper one.
    against: bool,
}

/// The routes to lay again so the board goes by its routing options.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rematch {
    groups: Vec<Group>,
    loosened: Loosened,
    /// Vias in pads where they aren't to be, or too near one, that stay: met by a track
    /// drawn by hand, or on a net with a pair or a length to keep.
    pub held: usize,
}

/// What laying them again came to.
#[derive(Clone, Debug)]
pub struct Rematched {
    pub drawing: Drawing,
    /// How many routes were laid again (a via that joins pads alone is one).
    pub relaid: usize,
    /// How many that go against the options stay, having no other way, and
    /// why the first does.
    pub stuck: usize,
    pub why: Option<String>,
}

impl Rematch {
    /// The routes on the board in `drawing` (whose nets are `netlist` and
    /// copper `copper`) that go against its options, and those `loosened`
    /// options might make shorter.
    pub fn of(
        drawing: &Drawing,
        netlist: &Netlist,
        copper: &BoardCopper,
        loosened: Loosened,
    ) -> Rematch {
        let Some(board) = board_of(drawing) else {
            return Rematch::default();
        };
        let may = loose(drawing, netlist, copper, board);
        let style_of = style_of(drawing, netlist);
        let nets = nets_of(copper);
        let owned = |ids: &[Uuid]| ids.iter().all(|id| may.contains(id));
        let routes: Vec<_> = board
            .routes
            .iter()
            .filter(|r| owned(&r.tracks) && owned(&r.vias))
            .filter_map(|r| {
                let net = r.tracks.iter().chain(&r.vias).find_map(|id| nets.get(id))?;
                Some((r, *net))
            })
            .collect();
        let of_track: HashMap<Uuid, usize> = by_id(routes.iter().map(|(r, _)| &r.tracks));
        let of_via: HashMap<Uuid, usize> = by_id(routes.iter().map(|(r, _)| &r.vias));

        let mut out = Rematch {
            loosened,
            ..Rematch::default()
        };
        let kept = kept_nets(drawing, netlist, copper);
        // What may be laid again, with its net: the routes, then the vias
        // in pads that have none.
        let mut items: Vec<(Uuid, usize)> = routes.iter().map(|(r, net)| (r.id, *net)).collect();
        let recorded: HashSet<&Uuid> = board.routes.iter().flat_map(|r| &r.vias).collect();
        let mut group: Vec<usize> = (0..routes.len()).collect();
        let mut against = vec![false; routes.len()];
        let mut shorter = vec![false; routes.len()];
        for via in &board.vias {
            let in_pad = copper.via_in_pad(via.at, via.diameter / 2.0);
            let net = nets.get(&via.id).copied();
            let barred = copper.bars_via(net, via.at, via.diameter / 2.0);
            let mut meet: Vec<usize> = of_via.get(&via.id).copied().into_iter().collect();
            if barred && via.net.is_none() && !recorded.contains(&via.id) {
                if let Some(net) = nets.get(&via.id).filter(|net| !kept.contains(net)) {
                    meet.push(items.len());
                    group.push(items.len());
                    against.push(true);
                    shorter.push(false);
                    items.push((via.id, *net));
                }
            }
            let mut free = !meet.is_empty();
            for track in board.tracks.iter().filter(|t| meets(t, via)) {
                match of_track.get(&track.id) {
                    Some(route) => meet.push(*route),
                    None => free = false,
                }
            }
            // One that must stay does, whichever routes at it are taken up.
            if !free {
                out.held += usize::from(barred);
                if let Some(alone) = meet.first().filter(|&&i| i >= routes.len()) {
                    against[*alone] = false;
                }
                continue;
            }
            let near = loosened.vias
                && board.vias_in_pads
                && !in_pad
                && nets
                    .get(&via.id)
                    .is_some_and(|net| beside_pad(copper, *net, via));
            for &route in &meet {
                against[route] |= barred;
                shorter[route] |= near;
                merge(&mut group, meet[0], route);
            }
        }
        for (i, (route, net)) in routes.iter().enumerate() {
            let tracks = board.tracks.iter().filter(|t| route.tracks.contains(&t.id));
            let (mut off, mut bent, mut slants) = (false, false, false);
            for track in tracks {
                off |= off_angle(track);
                bent |= track.points.len() > 2;
                slants |= !Style::Square.allows(&track.points);
            }
            match style_of(*net) {
                Style::Square => against[i] |= slants,
                Style::Diagonal => {
                    against[i] |= off;
                    // Laid square, before 45° was allowed.
                    shorter[i] |= loosened.angles && bent && !slants;
                }
                Style::AnyAngle | Style::Arcs => shorter[i] |= loosened.angles && bent && !off,
            }
        }
        for g in 0..items.len() {
            let members: Vec<usize> = (0..items.len()).filter(|&i| group[i] == g).collect();
            let any = |of: &[bool]| members.iter().any(|&i| of[i]);
            if !(any(&against) || any(&shorter)) {
                continue;
            }
            out.groups.push(Group {
                net: items[members[0]].1,
                routes: members.iter().map(|&i| items[i].0).collect(),
                against: any(&against),
            });
        }
        out
    }

    /// How many routes go against the options (with those that must be laid
    /// again beside them).
    pub fn against(&self) -> usize {
        self.count(true)
    }

    /// How many routes might be shorter now an option is loosened.
    pub fn shorter(&self) -> usize {
        self.count(false)
    }

    fn count(&self, against: bool) -> usize {
        let groups = self.groups.iter().filter(|g| g.against == against);
        groups.map(|g| g.routes.len()).sum()
    }

    /// How many groups [`Rematch::run`] has to go through, at most, the
    /// first time.
    pub fn steps(&self) -> usize {
        self.groups.len()
    }

    /// Lay them again by `engine` on a copy of the board in `drawing`.
    /// `step` is called after each group, and when one is tried again
    /// (`false`); `None` when it says to stop.
    pub fn run(
        &self,
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
        engine: Option<&'static dyn RouteEngine>,
        step: &mut dyn FnMut(bool) -> bool,
    ) -> Option<Rematched> {
        let netlist = Netlist::new(drawing);
        // Looked for afresh after each: a route may be laid again to a via
        // the next group is to move, and then moves with it.
        let look = |now: &Drawing| {
            let copper = BoardCopper::with_netlist(now, footprints, None, &netlist);
            Rematch::of(now, &netlist, &copper, self.loosened)
        };
        let ids = |d: &Drawing| -> HashSet<Uuid> {
            let Some(board) = board_of(d) else {
                return HashSet::new();
            };
            let routes = board.routes.iter().map(|r| r.id);
            routes.chain(board.vias.iter().map(|v| v.id)).collect()
        };
        let routes = board_of(drawing).into_iter().flat_map(|b| &b.routes);
        let first: HashSet<Uuid> = routes
            .map(|r| r.id)
            .chain(self.groups.iter().flat_map(|g| g.routes.iter().copied()))
            .collect();
        let mut now = drawing.clone();
        let mut why = None;
        let mut tried: HashSet<Uuid> = HashSet::new();
        for pass in 0..PASSES {
            let mut stuck: Vec<Uuid> = Vec::new();
            let mut moved = false;
            why = None;
            loop {
                let found = look(&now);
                let untried = |g: &&Group| g.routes.iter().any(|id| !tried.contains(id));
                let Some(group) = found.groups.iter().find(untried) else {
                    break;
                };
                tried.extend(&group.routes);
                match again(&now, footprints, &netlist, group, engine) {
                    Ok(Some(next)) => {
                        let had = ids(&now);
                        tried.extend(ids(&next).difference(&had));
                        now = next;
                        moved = true;
                    }
                    Ok(None) => {}
                    Err(reason) => {
                        why.get_or_insert(reason);
                        stuck.extend(&group.routes);
                    }
                }
                if !step(pass == 0) {
                    return None;
                }
            }
            if stuck.is_empty() || !moved {
                break;
            }
            // Others have moved, perhaps out of their way.
            tried.retain(|id| !stuck.contains(id));
        }
        Some(Rematched {
            relaid: first.difference(&ids(&now)).count(),
            stuck: look(&now).against(),
            why,
            drawing: now,
        })
    }
}

/// `group` laid again on the board in `drawing`; `None` when it only might
/// have been shorter and isn't, or why there's no way.
fn again(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    group: &Group,
    engine: Option<&'static dyn RouteEngine>,
) -> Result<Option<Drawing>, String> {
    let no_way = |why: String| {
        if group.against {
            Err(why)
        } else {
            Ok(None)
        }
    };
    let (Some(page), Some(old)) = (drawing.board_page_index(), board_of(drawing)) else {
        return Ok(None);
    };
    let mut pours = Pours::default();
    // Counted with the pours as they really fill: a piece of one nothing
    // reaches, which the planner may still go to, joins no pads.
    let mut memo = FillMemo::default();
    let mut open = |drawing: &Drawing| -> (Vec<(Pt, Pt)>, usize) {
        let fills = fill_board_with(drawing, footprints, netlist, Some(&mut memo));
        let lines =
            BoardCopper::with_netlist(drawing, footprints, Some(&fills), netlist).unrouted();
        let ours = lines.iter().filter(|l| l.net == group.net);
        (ours.map(|l| (l.from, l.to)).collect(), lines.len())
    };
    let (ours_before, all_before) = open(drawing);

    // Take it up, but for a via a track that stays meets.
    let mut now = drawing.clone();
    let board = now.pages[page].board.as_mut().ok_or("There's no board")?;
    let taken = |id: &Uuid| group.routes.contains(id);
    let up = |ids: fn(&crate::laid::LaidRoute) -> &Vec<Uuid>| -> HashSet<Uuid> {
        let routes = old.routes.iter().filter(|r| taken(&r.id));
        routes.flat_map(|r| ids(r).iter().copied()).collect()
    };
    let (tracks_up, mut vias_up) = (up(|r| &r.tracks), up(|r| &r.vias));
    vias_up.extend(old.vias.iter().map(|v| v.id).filter(taken));
    let widths: Vec<f64> = old
        .routes
        .iter()
        .filter(|r| taken(&r.id))
        .map(|r| r.width)
        .collect();
    let width = widths
        .first()
        .copied()
        .filter(|first| widths.iter().all(|w| (w - first).abs() < 1e-9));
    board.tracks.retain(|t| !tracks_up.contains(&t.id));
    let tracks = &board.tracks;
    board
        .vias
        .retain(|v| !vias_up.contains(&v.id) || tracks.iter().any(|t| meets(t, v)));
    board.routes.retain(|r| !taken(&r.id));

    // Then route what that leaves open.
    let steer = Steer::default().with_engine(engine);
    let (mut left, mut all) = open(&now);
    while left.len() > ours_before.len() {
        let mut why = String::new();
        let laying = left.iter().find_map(|&(from, to)| {
            let request = Request {
                from,
                from_layers: None,
                to,
                to_layers: None,
                width,
            };
            plan_connection_along(&now, footprints, netlist, &mut pours, request, steer)
                .map_err(|no| why = no.reason)
                .ok()
        });
        let Some(laying) = laying else {
            return no_way(why);
        };
        pours.put(&mut now, &laying);
        // A route that joins nothing would go on for ever.
        let had = left.len();
        (left, all) = open(&now);
        if left.len() >= had {
            return no_way("The new way joins nothing".into());
        }
    }
    // Its tracks may have cut another net's pour in two.
    if all > all_before {
        return no_way("The new way cuts off part of a pour".into());
    }

    let Some(new) = board_of(&now) else {
        return Ok(None);
    };
    if group.against {
        let (tracks, vias) = added(old, new);
        // A via still nearer a pad than it should be will do where the old
        // way was worse: touching the pad, or against the options some other way.
        let (was_tracks, was_vias) = added(new, old);
        let least = tuning::current().topo.pad_gap_least;
        if breaks_options(&now, footprints, &tracks, &vias)
            && (breaks_options_by(least, &now, footprints, &tracks, &vias)
                || !breaks_options_by(least, drawing, footprints, &was_tracks, &was_vias))
        {
            return no_way("The only way found goes against the options too".into());
        }
    } else {
        let copper = BoardCopper::with_netlist(&now, footprints, None, netlist);
        let cost = |board: &Board, other: &Board| {
            let vias = added(other, board).1;
            let own = board.vias.iter().filter(|v| vias.contains(&v.id));
            let outside = own.filter(|v| {
                new.vias_in_pads
                    && !copper.via_in_pad(v.at, v.diameter / 2.0)
                    && beside_pad(&copper, group.net, v)
            });
            cost_beyond(board, other) + OUTSIDE * outside.count() as f64
        };
        if cost(new, old) >= cost(old, new) - 1e-6 {
            return Ok(None);
        }
    }
    Ok(Some(now))
}

/// The tracks and vias on `new` that aren't on `old`.
fn added(old: &Board, new: &Board) -> (Vec<Uuid>, Vec<Uuid>) {
    let tracks: HashSet<Uuid> = old.tracks.iter().map(|t| t.id).collect();
    let vias: HashSet<Uuid> = old.vias.iter().map(|v| v.id).collect();
    let new_tracks = new.tracks.iter().map(|t| t.id);
    let new_vias = new.vias.iter().map(|v| v.id);
    (
        new_tracks.filter(|id| !tracks.contains(id)).collect(),
        new_vias.filter(|id| !vias.contains(id)).collect(),
    )
}

/// What the routes on `board` that aren't on `other` cost: each one's
/// length and bends, and each via once.
fn cost_beyond(board: &Board, other: &Board) -> f64 {
    let (tracks, vias) = added(other, board);
    let routes = board
        .routes
        .iter()
        .filter(|r| r.tracks.iter().any(|id| tracks.contains(id)));
    let ways = routes.map(|route| {
        let own = board.tracks.iter().filter(|t| route.tracks.contains(&t.id));
        way_cost(&own.cloned().collect::<Vec<Track>>(), 0)
    });
    ways.sum::<f64>() + tuning::current().topo.via_cost * vias.len() as f64
}

/// Whether any of `tracks` and `vias` on the board in `drawing` goes
/// against its routing options: a via in a pad where they're kept out, or a
/// piece of track at an angle its net's style doesn't have.
pub(super) fn breaks_options(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    tracks: &[Uuid],
    vias: &[Uuid],
) -> bool {
    let gap = tuning::current().topo.pad_gap;
    breaks_options_by(gap, drawing, footprints, tracks, vias)
}

/// [`breaks_options`] with `gap` the least from a via to its own net's pads.
fn breaks_options_by(
    gap: f64,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    tracks: &[Uuid],
    vias: &[Uuid],
) -> bool {
    let Some(board) = board_of(drawing) else {
        return false;
    };
    let netlist = Netlist::new(drawing);
    let copper = BoardCopper::with_netlist(drawing, footprints, None, &netlist);
    let nets = nets_of(&copper);
    let mut own_vias = board.vias.iter().filter(|v| vias.contains(&v.id));
    if own_vias.any(|v| copper.bars_via_by(gap, nets.get(&v.id).copied(), v.at, v.diameter / 2.0)) {
        return true;
    }
    let style_of = style_of(drawing, &netlist);
    let mut own_tracks = board.tracks.iter().filter(|t| tracks.contains(&t.id));
    own_tracks.any(|t| match nets.get(&t.id).map(|net| style_of(*net)) {
        Some(Style::Diagonal) => off_angle(t),
        Some(style) => !style.allows(&t.points),
        None => false,
    })
}

/// Whether a piece of `track` is at other than 0, 45 or 90°.
fn off_angle(track: &Track) -> bool {
    track.points.windows(2).any(|w| {
        let (dx, dy) = ((w[1].x - w[0].x).abs(), (w[1].y - w[0].y).abs());
        dx.min(dy).min((dx - dy).abs()) > OFF_ANGLE
    })
}

/// Whether `via` is just outside a pad of `net`.
fn beside_pad(copper: &BoardCopper, net: usize, via: &Via) -> bool {
    let reach = via.diameter / 2.0 + BESIDE;
    copper.pads.iter().any(|pad| {
        !pad.unplated && pad.net == Some(net) && pad.distance_to_segment(via.at, via.at) < reach
    })
}

/// Whether `track` has a corner or an end on `via`.
fn meets(track: &Track, via: &Via) -> bool {
    let on = |p: &Pt| p.distance(via.at) <= via.diameter / 2.0;
    via.on(track.layer) && track.points.iter().any(on)
}

/// The net of each track and via in `copper`.
fn nets_of(copper: &BoardCopper) -> HashMap<Uuid, usize> {
    let of_group = copper.net_of_group();
    let ids = copper.tracks.iter().map(|t| t.id);
    ids.chain(copper.vias.iter().map(|v| v.id))
        .zip(copper.group.iter().skip(copper.track_base()))
        .filter_map(|(id, group)| Some((id, *of_group.get(group)?)))
        .collect()
}

/// Which of `lists` each id is in.
fn by_id<'a>(lists: impl Iterator<Item = &'a Vec<Uuid>>) -> HashMap<Uuid, usize> {
    let each = lists.enumerate();
    each.flat_map(|(i, ids)| ids.iter().map(move |id| (*id, i)))
        .collect()
}

/// Put `a` and `b` and all grouped with them in one group.
fn merge(group: &mut [usize], a: usize, b: usize) {
    let (from, to) = (group[b], group[a]);
    for g in group.iter_mut().filter(|g| **g == from) {
        *g = to;
    }
}

fn board_of(drawing: &Drawing) -> Option<&Board> {
    drawing.pages[drawing.board_page_index()?].board.as_ref()
}
