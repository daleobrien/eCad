//! Net-aware routing: a track started on copper takes up that copper's net,
//! points the way to the nearest pad of the net not yet joined, and won't
//! come closer to another net's copper than the rules allow. A step that
//! would is bent the other way round, or round the copper in the way, and
//! only refused, with the reason, when neither works.
//!
//! The copper is the board's as it was when routing started, filed in a
//! [`CopperIndex`]; the track being routed isn't in it until it's finished.

mod bends;
#[cfg(test)]
mod tests;

pub(crate) use bends::{bends, square_bends};

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::fast_hash::FastMap;

use uuid::Uuid;

use crate::board::{CopperLayer, Track, Via};
use crate::board_copper::{layer_bit, BoardCopper};
use crate::copper_index::{Clash, CopperIndex, Item, Marks, Shape, SLACK};
use crate::footprint::Footprint;
use crate::geometry::{polygon_contains, segment_distance};
use crate::geometry::{Geometry, Pt, Rect};
use crate::laid::Laying;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::rules::NetLimits;

/// What a route started on: a piece of copper's connected group and net,
/// or neither for a route started in the open.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Start {
    pub group: Option<usize>,
    pub net: Option<usize>,
}

impl Start {
    /// Whether `shape` is the route's own copper: joined to where it
    /// started, or on its net.
    pub(crate) fn owns(&self, shape: &Shape) -> bool {
        self.group == Some(shape.group) || (self.net.is_some() && shape.net == self.net)
    }
}

/// Where the next piece of a route goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// These corners (after the start) are clear.
    Clear(Vec<Pt>),
    Blocked(Blocked),
}

/// A step refused.
#[derive(Clone, Debug, PartialEq)]
pub struct Blocked {
    /// The way it would have gone, after the start.
    pub points: Vec<Pt>,
    /// Where the copper in the way is, board millimetres.
    pub at: Pt,
    /// Why, in plain words.
    pub reason: String,
}

/// The board's copper and rules, for routing on.
#[derive(Clone)]
pub struct Router {
    copper: BoardCopper,
    index: CopperIndex,
    limits: NetLimits,
    nets: FastMap<usize, usize>,
    names: Vec<String>,
    /// Copper a route may come right up to but never over, as a keep-out
    /// ([`Router::squeezing`]).
    squeezed: Squeezed,
    /// Tracks and vias, by id, that only hold room for a route to come
    /// ([`Router::hold`]).
    held: HashSet<Uuid>,
    /// The board's outline, which shaped copper keeps inside
    /// ([`Router::clear_of_edge`]); none for a router made without a board.
    outline: Vec<Pt>,
    /// The share of its gap a route leaves other nets' tracks and vias
    /// ([`Router::relaxed`]); 1, but for finding what a stuck connection
    /// would come too near.
    relax: f64,
    /// The gap a new via leaves a pad of its own net that it isn't in
    /// ([`Router::crowding`]).
    pad_gap: f64,
}

/// Tracks and vias, by id, that a route may squeeze up against: the
/// copper a pushing way shoves aside once it's laid.
#[derive(Clone, Debug, Default)]
struct Squeezed {
    tracks: HashSet<Uuid>,
    vias: HashSet<Uuid>,
}

/// The room a track leaves a keep-out, or copper it squeezes up against,
/// millimetres: a hair, so that touching it counts as a clash.
const KEEPOUT_ROOM: f64 = 0.01;

/// Those of `all` that `keep` says to, item by item.
fn kept<T: Clone>(all: &[T], keep: &[bool]) -> Vec<T> {
    let each = all.iter().zip(keep);
    each.filter(|(_, keep)| **keep)
        .map(|(item, _)| item.clone())
        .collect()
}

impl Router {
    /// A router over the board in `drawing`, if it has one.
    pub fn new(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Option<Self> {
        let page = drawing.board_page_index()?;
        let board = drawing.pages[page].board.as_ref()?;
        let netlist = Netlist::new(drawing);
        let limits = NetLimits::new(drawing, &netlist, board);
        let copper = BoardCopper::with_netlist(drawing, footprints, None, &netlist);
        let names = netlist.nets.into_iter().map(|net| net.name).collect();
        let router = Self::from_parts(copper, limits, names);
        Some(router.on_board(&board.outline))
    }

    /// This router on a board with `outline`.
    pub(crate) fn on_board(self, outline: &[Pt]) -> Self {
        Self {
            outline: outline.to_vec(),
            ..self
        }
    }

    /// The board's outline, if it knows one.
    pub(crate) fn outline(&self) -> &[Pt] {
        &self.outline
    }

    /// A router over `copper` with `limits`, its nets named by `names`.
    pub fn from_parts(copper: BoardCopper, limits: NetLimits, names: Vec<String>) -> Self {
        let index = CopperIndex::new(&copper, limits.widest_gap());
        let nets = copper.net_of_group();
        Self {
            copper,
            index,
            limits,
            nets,
            names,
            squeezed: Squeezed::default(),
            held: HashSet::new(),
            outline: Vec::new(),
            relax: 1.0,
            pad_gap: crate::tuning::current().topo.pad_gap,
        }
    }

    /// Add `laying`'s copper, a route from pad `pad` (an index into the
    /// copper's pads), as if the router were made again with it on the
    /// board: its tracks and vias go after the others, in the pad's group
    /// (it's the pad's net), the copper it pushes aside is moved, and the
    /// copper is filed again.
    pub fn lay(&mut self, laying: &Laying, pad: usize) {
        self.add(&laying.tracks, &laying.vias, pad);
        self.replace(&laying.shoved.tracks, &laying.shoved.vias);
        self.refile();
    }

    /// This router with the tracks and vias with these ids squeezable: a
    /// route may come up to them (as to a keep-out, [`KEEPOUT_ROOM`]) but
    /// never over them, nor a via onto them. For laying a pushing way
    /// pulled tight against the copper it will shove aside, never across it.
    pub(crate) fn squeezing(&self, tracks: &HashSet<Uuid>, vias: &HashSet<Uuid>) -> Router {
        Router {
            squeezed: Squeezed {
                tracks: tracks.clone(),
                vias: vias.clone(),
            },
            ..self.clone()
        }
    }

    /// This router leaving other nets' tracks and vias only `share` of the
    /// gap the rules ask; their pads all of it. What it lays may break the
    /// rules, so it's only ever for finding what's in the way.
    pub(crate) fn relaxed(&self, share: f64) -> Router {
        Router {
            relax: share,
            ..self.clone()
        }
    }

    /// This router letting a new via nearer a pad of its own net
    /// (`tuning.topo.pad_gap_least`), for a connection with no other way;
    /// `None` when it does already, or the board has one layer, so no vias.
    pub(crate) fn crowding(&self) -> Option<Router> {
        let least = crate::tuning::current().topo.pad_gap_least;
        (self.limits.vias && least < self.pad_gap - 1e-6).then(|| Router {
            pad_gap: least,
            ..self.clone()
        })
    }

    /// The gap a new via leaves a pad of its own net that it isn't in.
    pub(crate) fn pad_gap(&self) -> f64 {
        self.pad_gap
    }

    /// The share of its gap a route leaves other nets' tracks and vias.
    pub(crate) fn share(&self) -> f64 {
        self.relax
    }

    /// The tracks and vias that `laying`, of a route started on `start`,
    /// comes nearer than the rules this router keeps, by id.
    pub(crate) fn too_near(&self, start: Start, laying: &Laying) -> HashSet<Uuid> {
        let mut near = HashSet::new();
        let reach = self.limits.widest_gap().max(self.limits.fab.hole_gap);
        let mut file = |shape: &Shape| match shape.item {
            Item::Track { track, .. } => drop(near.insert(self.copper.tracks[track].id)),
            Item::Via(v) => drop(near.insert(self.copper.vias[v].id)),
            Item::Pad(_) | Item::Keepout(_) => {}
        };
        for track in &laying.tracks {
            let half = track.width / 2.0;
            for (a, b) in track.segments() {
                let area = Rect::from_corners(a, b).inset(half + reach);
                for s in self.index.near(layer_bit(track.layer), area) {
                    let shape = &self.index.shapes[s];
                    let has = shape.distance_to_segment(a, b) - half;
                    if !start.owns(shape) && has < self.needs(start, shape) - SLACK {
                        file(shape);
                    }
                }
            }
        }
        for via in &laying.vias {
            let radius = via.diameter / 2.0;
            let area = Rect::from_corners(via.at, via.at).inset(radius + reach);
            for s in self.index.near(u32::MAX, area) {
                let shape = &self.index.shapes[s];
                let needs = self.via_needs(start, shape, radius);
                let has = shape.distance_to(via.at) - radius;
                if !start.owns(shape) && needs.is_some_and(|needs| has < needs - SLACK) {
                    file(shape);
                }
            }
        }
        near
    }

    /// The share of its gap a route leaves `shape`.
    fn share_of(&self, shape: &Shape) -> f64 {
        match shape.item {
            Item::Track { .. } | Item::Via(_) => self.relax,
            Item::Pad(_) | Item::Keepout(_) => 1.0,
        }
    }

    /// Whether `shape` is copper this router lets a route squeeze up
    /// against ([`Router::squeezing`]).
    pub(crate) fn squeezes(&self, shape: &Shape) -> bool {
        let Squeezed { tracks, vias } = &self.squeezed;
        match shape.item {
            Item::Track { track, .. } => {
                !tracks.is_empty() && tracks.contains(&self.copper.tracks[track].id)
            }
            Item::Via(v) => !vias.is_empty() && vias.contains(&self.copper.vias[v].id),
            Item::Pad(_) | Item::Keepout(_) => false,
        }
    }

    /// Add `tracks` and `vias` from pad `pad` as [`Router::lay`] does,
    /// without filing the copper again: several at once, then
    /// [`Router::refile`].
    pub(crate) fn add(&mut self, tracks: &[Track], vias: &[Via], pad: usize) {
        let group = self.copper.group[pad];
        self.add_in(tracks, vias, group);
    }

    /// [`Router::add`], for copper that only holds room for a route to
    /// come: gone round as any is, but not there for a route to end at.
    pub(crate) fn hold(&mut self, tracks: &[Track], vias: &[Via], pad: usize) {
        self.held.extend(tracks.iter().map(|t| t.id));
        self.held.extend(vias.iter().map(|v| v.id));
        self.add(tracks, vias, pad);
    }

    /// Whether the track or via `id` only holds room ([`Router::hold`]).
    pub(crate) fn holds(&self, id: &Uuid) -> bool {
        self.held.contains(id)
    }

    /// Add `tracks` and `vias` to connected group `group`, as
    /// [`Router::add`] does, without filing the copper again.
    pub(crate) fn add_in(&mut self, tracks: &[Track], vias: &[Via], group: usize) {
        let copper = &mut self.copper;
        let at = copper.track_base() + copper.tracks.len();
        copper.group.splice(at..at, tracks.iter().map(|_| group));
        copper.group.extend(vias.iter().map(|_| group));
        copper.tracks.extend(tracks.iter().cloned());
        if copper.via_nets.len() == copper.vias.len() {
            let net = self.nets.get(&group).copied();
            copper.via_nets.extend(vias.iter().map(|_| net));
        }
        copper.vias.extend(vias.iter().cloned());
    }

    /// This router without the tracks and vias `gone`, and with only the
    /// copper in `area` if there is one, what's joined to it still known by
    /// its net. The copper isn't filed: [`Router::refile`] does that, once
    /// what's to be added has been.
    pub(crate) fn without(&self, gone: &HashSet<Uuid>, area: Option<Rect>) -> Router {
        let all = &self.copper;
        let (track_base, via_base) = (all.track_base(), all.track_base() + all.tracks.len());
        let near = |at: Rect| area.is_none_or(|area| area.intersects(&at));
        let box_of = |p: &Pt| Rect::from_corners(*p, *p);
        let tracks = all.tracks.iter().map(|track| {
            let round = track.points.iter().map(box_of).reduce(|a, b| a.union(b));
            round.is_some_and(near) && !gone.contains(&track.id)
        });
        let vias = all.vias.iter();
        let vias = vias.map(|via| near(box_of(&via.at)) && !gone.contains(&via.id));
        let left: Vec<bool> = tracks.chain(vias).collect();
        // A group is known by the pads in it.
        let known: HashSet<usize> = left
            .iter()
            .enumerate()
            .filter(|(i, left)| {
                **left
                    || all
                        .tracks
                        .get(*i)
                        .is_some_and(|track| gone.contains(&track.id))
            })
            .map(|(i, _)| all.group[track_base + i])
            .collect();
        let pads = all.pads.iter().enumerate().map(|(p, pad)| {
            let half =
                pad.size.0.hypot(pad.size.1) / 2.0 + pad.radius + pad.clearance.unwrap_or(0.0);
            known.contains(&all.group[p]) || near(box_of(&pad.center).inset(half))
        });
        let keep: Vec<bool> = pads.chain(left).collect();
        let copper = BoardCopper {
            pads: kept(&all.pads, &keep),
            tracks: kept(&all.tracks, &keep[track_base..]),
            vias: kept(&all.vias, &keep[via_base..]),
            via_nets: kept(&all.via_nets, &keep[via_base..]),
            group: kept(&all.group, &keep),
            zone_nets: all.zone_nets.clone(),
            keepouts: all.keepouts.clone(),
            vias_in_pads: all.vias_in_pads,
        };
        Router {
            copper,
            index: CopperIndex::default(),
            limits: self.limits.clone(),
            nets: self.nets.clone(),
            names: self.names.clone(),
            squeezed: Squeezed::default(),
            held: HashSet::new(),
            outline: self.outline.clone(),
            relax: self.relax,
            pad_gap: self.pad_gap,
        }
    }

    /// File the copper again, after [`Router::add`].
    pub(crate) fn refile(&mut self) {
        self.index = CopperIndex::new(&self.copper, self.limits.widest_gap());
    }

    /// Put `tracks` and `vias` in place of the copper with their ids,
    /// keeping its group (a push keeps what copper touches), and file the
    /// copper again.
    pub(crate) fn shift(&mut self, tracks: &[Track], vias: &[Via]) {
        self.replace(tracks, vias);
        self.refile();
    }

    /// [`Router::shift`] without filing the copper again.
    fn replace(&mut self, tracks: &[Track], vias: &[Via]) {
        for track in tracks {
            if let Some(old) = self.copper.tracks.iter_mut().find(|t| t.id == track.id) {
                *old = track.clone();
            }
        }
        for via in vias {
            if let Some(old) = self.copper.vias.iter_mut().find(|v| v.id == via.id) {
                *old = via.clone();
            }
        }
    }

    /// What a route started on copper item `item` (pads, then tracks, then
    /// vias, as [`BoardCopper::group`]) is: its group and net.
    pub(crate) fn start_of(&self, item: usize) -> Start {
        let group = self.copper.group[item];
        Start {
            group: Some(group),
            net: self.nets.get(&group).copied(),
        }
    }

    /// What's at `at` on `layer` (board millimetres): a pad, a track or a
    /// via, whose group and net a route from there takes up.
    pub fn start_at(&self, at: Pt, layer: CopperLayer) -> Start {
        let copper = &self.copper;
        let pad = copper
            .pads
            .iter()
            .position(|pad| pad.has_layer(layer) && pad.contains(at));
        let track = || {
            copper
                .tracks
                .iter()
                .position(|track| {
                    track.layer == layer
                        && track.segments().into_iter().any(|(a, b)| {
                            Geometry::distance_to_segment(at, a, b) <= track.width / 2.0 + 1e-3
                        })
                })
                .map(|t| copper.track_base() + t)
        };
        let via = || {
            copper
                .vias
                .iter()
                .position(|via| via.at.distance(at) <= via.diameter / 2.0)
                .map(|v| copper.track_base() + copper.tracks.len() + v)
        };
        match pad.or_else(track).or_else(via) {
            Some(i) => {
                let group = copper.group[i];
                Start {
                    group: Some(group),
                    net: self.nets.get(&group).copied(),
                }
            }
            None => Start::default(),
        }
    }

    /// The copper it routes round, as it was when routing started (and
    /// with what's been laid since).
    pub fn copper(&self) -> &BoardCopper {
        &self.copper
    }

    /// The copper, filed by where it is.
    pub fn index(&self) -> &CopperIndex {
        &self.index
    }

    /// The copper, to set beside another board's; none with some of it
    /// squeezable ([`Router::squeezing`]), which that doesn't tell.
    pub(crate) fn marks(&self) -> Option<Arc<Marks>> {
        let Squeezed { tracks, vias } = &self.squeezed;
        (tracks.is_empty() && vias.is_empty()).then(|| self.index.marks(&self.copper))
    }

    /// Each net's rules.
    pub fn limits(&self) -> &NetLimits {
        &self.limits
    }

    /// Every net's name, by index.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The name of net `net`.
    pub fn net_name(&self, net: usize) -> &str {
        self.names.get(net).map_or("", String::as_str)
    }

    /// The nearest pad to `from` on the route's net that isn't joined to
    /// where it started: where it's heading.
    pub fn guide(&self, start: Start, from: Pt) -> Option<Pt> {
        let net = start.net?;
        self.copper
            .pads
            .iter()
            .enumerate()
            .filter(|(i, pad)| {
                pad.net == Some(net)
                    && pad.layers != 0
                    && Some(self.copper.group[*i]) != start.group
            })
            .map(|(_, pad)| pad.center)
            .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
    }

    /// The next piece of a route that started on `start`, on `layer`,
    /// `half` its width either side, from `from` towards `to`: the way
    /// round that's clear, or the reason there's none.
    pub fn step(&self, start: Start, layer: CopperLayer, half: f64, from: Pt, to: Pt) -> Step {
        let mut refused: Option<(Vec<Pt>, Clash)> = None;
        for way in bends(from, to) {
            match self.in_the_way(start, layer, half, from, &way, to) {
                None => return Step::Clear(way),
                Some(clash) => {
                    refused.get_or_insert((way, clash));
                }
            }
        }
        let Some((points, clash)) = refused else {
            return Step::Clear(Vec::new());
        };
        if let Some(way) = self.round(start, layer, half, (from, to), &clash) {
            return Step::Clear(way);
        }
        Step::Blocked(Blocked {
            points,
            at: self.index.shapes[clash.shape].bounds.center(),
            reason: self.reason(&clash),
        })
    }

    /// The first copper of another net too close to the route `from`
    /// along `way`. Copper that `to` lands on is fair game for a route
    /// started in the open: that's where it joins.
    pub(crate) fn in_the_way(
        &self,
        start: Start,
        layer: CopperLayer,
        half: f64,
        from: Pt,
        way: &[Pt],
        to: Pt,
    ) -> Option<Clash> {
        let open = start.group.is_none();
        let mut a = from;
        for &b in way {
            let other = |shape: &Shape| {
                !start.owns(shape) && !(open && shape.distance_to_segment(to, to) <= 0.0)
            };
            let needs = |shape: &Shape| self.needs(start, shape);
            if let Some(clash) = self.index.clash(layer, (a, b, half), other, needs) {
                return Some(clash);
            }
            a = b;
        }
        None
    }

    /// Whether a track `half` either side from `from` along `way` stays on
    /// the board and as far from its edge as the fab wants. Where `from` or
    /// the way's end is nearer than that already (a pad at the edge), it
    /// may be as near as they are. [`Router::in_the_way`] knows only copper.
    pub(crate) fn clear_of_edge(&self, half: f64, from: Pt, way: &[Pt]) -> bool {
        let outline = &self.outline;
        let n = outline.len();
        let (Some(&to), true) = (way.last(), n > 2) else {
            return true;
        };
        let edges = || (0..n).map(|i| (outline[i], outline[(i + 1) % n]));
        let pieces = || std::iter::once(from).chain(way.iter().copied()).zip(way);
        let keeps = |least: f64| {
            pieces().all(|(a, &b)| {
                let near = Rect::from_corners(a, b).inset(least);
                edges().all(|(p, q)| {
                    p.x.min(q.x) > near.max_x()
                        || p.x.max(q.x) < near.min_x()
                        || p.y.min(q.y) > near.max_y()
                        || p.y.max(q.y) < near.min_y()
                        || segment_distance(a, b, p, q) >= least
                })
            })
        };
        let least = self.limits.fab.edge + half - 1e-6;
        if keeps(least) {
            // Clear of the edge all along, so on the board if it starts on it.
            return true;
        }
        let gap = |at: Pt| {
            edges()
                .map(|(p, q)| Geometry::distance_to_segment(at, p, q))
                .fold(f64::INFINITY, f64::min)
        };
        let least_here = gap(from).min(gap(to)) - 1e-6;
        least_here < least
            && keeps(least_here.max(0.0))
            && pieces().all(|(a, &b)| polygon_contains(outline, (a + b) * 0.5))
    }

    /// The worst clash of a via `radius` round at `at`, of a route started
    /// on `start`, with other copper on any layer: `needs(start, shape)
    /// .max(fab.via_gap)` from each, and its hole the fab's `hole_gap` from
    /// another via's and any pad's, the route's own too
    /// ([`Self::pad_hole`]). Keep-outs aren't counted: a via checks
    /// those itself ([`crate::keepout::via_clear`]).
    pub(crate) fn via_in_the_way(&self, start: Start, at: Pt, radius: f64) -> Option<Clash> {
        let reach = radius + self.limits.widest_gap().max(self.limits.fab.hole_gap);
        let index = &self.index;
        index
            .near(u32::MAX, Rect::from_corners(at, at).inset(reach))
            .into_iter()
            .filter_map(|s| {
                let shape = &index.shapes[s];
                if let Some(clash) = self.hole_clash(s, at) {
                    return Some(clash);
                }
                if start.owns(shape) {
                    return None;
                }
                let needs = self.via_needs(start, shape, radius)?;
                let has = shape.distance_to(at) - radius;
                (has < needs - 1e-6).then_some(Clash {
                    shape: s,
                    has: has.max(0.0),
                    needs,
                })
            })
            .min_by(|x, y| (x.has - x.needs).total_cmp(&(y.has - y.needs)))
    }

    /// Whether a via `radius` round at `at`, of a route started on `start`,
    /// clashes with neither other copper ([`Self::via_in_the_way`]) nor its
    /// own ([`Self::own_via_in_the_way`]).
    pub(crate) fn via_clear(&self, start: Start, at: Pt, radius: f64) -> bool {
        let reach = radius + self.limits.widest_gap().max(self.limits.fab.hole_gap);
        let own = (self.limits.fab.via_gap).max(self.pad_gap);
        let area = Rect::from_corners(at, at).inset(reach.max(radius + own));
        !self.index.any_near(u32::MAX, area, |shape| {
            let drilled = self.pad_hole(shape);
            if drilled.is_some_and(|(hole, least)| hole.distance(at) < least - 1e-6) {
                return true;
            }
            self.via_needs(start, shape, radius).is_some_and(|needs| {
                // Most are told by the box round them.
                let b = shape.bounds;
                let x = (b.min_x() - at.x).max(at.x - b.max_x());
                let y = (b.min_y() - at.y).max(at.y - b.max_y());
                x.max(y) - radius < needs
                    && shape.distance_to(at) - radius < needs - 1e-6
                    && !self.may_be_in(start, shape, at)
            })
        })
    }

    /// The gap a new via `radius` round, of a route started on `start`, needs
    /// from `shape`: from other nets' copper (the hole of each by the fab's
    /// `plated_hole` too), and from the vias of its own
    /// and pads (but for a pad it's in: [`Router::may_be_in`]).
    /// `None` when it needs none; keep-outs aren't counted
    /// ([`Router::via_in_the_way`]).
    pub(crate) fn via_needs(&self, start: Start, shape: &Shape, radius: f64) -> Option<f64> {
        let via_gap = self.limits.fab.via_gap;
        let needs = match shape.item {
            Item::Keepout(_) => return None,
            Item::Via(_) if start.owns(shape) => via_gap,
            Item::Pad(_) if start.owns(shape) => {
                let gap = self.pad_gap;
                if self.copper.vias_in_pads && gap <= 0.0 {
                    return None;
                }
                gap
            }
            _ if start.owns(shape) => return None,
            _ if self.squeezes(shape) => self.needs(start, shape),
            Item::Pad(p) if self.copper.pads[p].unplated => self.needs(start, shape).max(via_gap),
            // Other nets' copper keeps from the via's hole as well as its ring.
            _ => {
                let own = via_gap.max(self.limits.past_new_via(radius));
                self.needs(start, shape).max(own * self.share_of(shape))
            }
        };
        Some(needs.max(self.hole_needs(shape, radius)))
    }

    /// Whether `shape` is a pad of the route's own net that a via at `at` is
    /// in (its middle on the pad), where vias may go in pads: it needs no gap
    /// from that one.
    pub(crate) fn may_be_in(&self, start: Start, shape: &Shape, at: Pt) -> bool {
        self.copper.vias_in_pads
            && matches!(shape.item, Item::Pad(_))
            && start.owns(shape)
            && shape.distance_to(at) <= 0.0
    }

    /// Whether a via `radius` round at `at`, of a route started on `start`,
    /// would be too near a pad of its own net, or in one where vias aren't to
    /// go in pads.
    pub(crate) fn crowds_own_pad(&self, start: Start, at: Pt, radius: f64) -> bool {
        let reach = radius + self.pad_gap;
        let area = Rect::from_corners(at, at).inset(reach);
        self.index.any_near(u32::MAX, area, |shape| {
            matches!(shape.item, Item::Pad(_))
                && start.owns(shape)
                && !self.may_be_in(start, shape, at)
                && self
                    .via_needs(start, shape, radius)
                    .is_some_and(|needs| shape.distance_to(at) - radius < needs - 1e-6)
        })
    }

    /// The gap between the copper of a new via `radius` round and `shape`
    /// that keeps their holes the fab's `hole_gap` apart; 0 if `shape`
    /// isn't a via.
    fn hole_needs(&self, shape: &Shape, radius: f64) -> f64 {
        let Item::Via(v) = shape.item else {
            return 0.0;
        };
        let other = &self.copper.vias[v];
        let drill = crate::rules::via_drill(&self.limits.fab);
        self.limits.fab.hole_gap + (drill + other.drill - other.diameter) / 2.0 - radius
    }

    /// Where `shape` is drilled, when it's a pad with a round hole, and how
    /// far from there a new via's centre must be for the fab's `hole_gap`
    /// between their holes, whatever their nets: nearer, the drill wanders
    /// into the other hole. A slot is milled, so doesn't count.
    pub(crate) fn pad_hole(&self, shape: &Shape) -> Option<(Pt, f64)> {
        let Item::Pad(p) = shape.item else {
            return None;
        };
        let pad = &self.copper.pads[p];
        let drill = pad.drill.filter(|_| pad.slot.is_none())?;
        let fab = &self.limits.fab;
        let least = fab.hole_gap + (crate::rules::via_drill(fab) + drill) / 2.0;
        Some((pad.hole, least))
    }

    /// The clash of a new via's hole at `at` with the hole of shape `s`, a
    /// pad ([`Self::pad_hole`]).
    fn hole_clash(&self, s: usize, at: Pt) -> Option<Clash> {
        let (hole, least) = self.pad_hole(&self.index.shapes[s])?;
        let needs = self.limits.fab.hole_gap;
        let has = hole.distance(at) - (least - needs);
        (has < needs - 1e-6).then_some(Clash {
            shape: s,
            has: has.max(0.0),
            needs,
        })
    }

    /// The worst clash of a via `radius` round at `at` with a via or pad of the
    /// route's own copper (`start`'s net or group). Same-net copper is no
    /// obstacle to a track, but two vias of one net still need the fab's
    /// `via_gap` between them, and `hole_gap` between their holes: closer,
    /// they overlap and are drilled into each other. A route reuses such a via instead (an end
    /// pad's via reaches every layer it's on, see
    /// [`crate::request::pad_via`]).
    pub(crate) fn own_via_in_the_way(&self, start: Start, at: Pt, radius: f64) -> Option<Clash> {
        let via_gap = self.limits.fab.via_gap;
        let index = &self.index;
        let pad_gap = self.pad_gap;
        let reach = radius + via_gap.max(self.limits.fab.hole_gap).max(pad_gap);
        index
            .near(u32::MAX, Rect::from_corners(at, at).inset(reach))
            .into_iter()
            .filter(|&s| start.owns(&index.shapes[s]))
            .filter(|&s| !self.may_be_in(start, &index.shapes[s], at))
            .filter_map(|s| {
                let needs = self.via_needs(start, &index.shapes[s], radius)?;
                let has = index.shapes[s].distance_to(at) - radius;
                (has < needs - 1e-6).then_some(Clash {
                    shape: s,
                    has: has.max(0.0),
                    needs,
                })
            })
            .min_by(|x, y| (x.has - x.needs).total_cmp(&(y.has - y.needs)))
    }

    /// A way round the copper of `clash`: by one of the corners of the room
    /// it needs, the shortest that's clear.
    fn round(
        &self,
        start: Start,
        layer: CopperLayer,
        half: f64,
        (from, to): (Pt, Pt),
        clash: &Clash,
    ) -> Option<Vec<Pt>> {
        let room = self.index.shapes[clash.shape]
            .bounds
            .inset(clash.needs + half + 0.05);
        let corners = [
            Pt::new(room.min_x(), room.min_y()),
            Pt::new(room.max_x(), room.min_y()),
            Pt::new(room.max_x(), room.max_y()),
            Pt::new(room.min_x(), room.max_y()),
        ];
        let mut ways: Vec<Vec<Pt>> = Vec::new();
        for corner in corners {
            for first in bends(from, corner) {
                for second in bends(corner, to) {
                    ways.push(first.iter().chain(&second).copied().collect());
                }
            }
        }
        let length = |way: &Vec<Pt>| {
            let mut a = from;
            way.iter().fold(0.0, |sum, &b| {
                let piece = a.distance(b);
                a = b;
                sum + piece
            })
        };
        ways.sort_by(|x, y| length(x).total_cmp(&length(y)));
        ways.into_iter()
            .find(|way| self.in_the_way(start, layer, half, from, way, to).is_none())
    }

    /// The gap the route needs from `shape`: the larger of the two nets'
    /// gaps, or a pad's own clearance in their place, or more by a plated hole or a via, or where its ring is too
    /// narrow to keep the route from its hole; a hair from copper it
    /// squeezes up against.
    pub(crate) fn needs(&self, start: Start, shape: &Shape) -> f64 {
        if self.squeezes(shape) {
            return KEEPOUT_ROOM;
        }
        let own = match shape.item {
            Item::Pad(p) => self.copper.pads[p].clearance,
            _ => None,
        };
        let gap = self.limits.gap_by_pad(start.net, shape.net, own);
        let gap = match shape.item {
            Item::Pad(p) if self.copper.pads[p].unplated => gap.max(self.limits.fab.to_bare_hole()),
            Item::Pad(p) if self.copper.pads[p].drill.is_some() => {
                let hole = self.past_ring(shape, gap);
                gap.max(self.limits.fab.hole_track).max(hole)
            }
            Item::Via(_) => gap
                .max(self.limits.fab.via_gap)
                .max(self.past_ring(shape, gap)),
            // A track may run up to a keep-out's edge (a hair's room, so
            // that touching it counts as a clash).
            Item::Keepout(_) => return KEEPOUT_ROOM,
            _ => gap,
        };
        gap * self.share_of(shape)
    }

    /// The gap from `shape`, a via or a drilled pad, that keeps a route the
    /// fab's `plated_hole` from its hole; 0 where `gap` sees to that.
    fn past_ring(&self, shape: &Shape, gap: f64) -> f64 {
        let fab = &self.limits.fab;
        if fab.plated_hole.is_none_or(|hole| hole <= gap) {
            return 0.0;
        }
        let ring = match shape.item {
            Item::Pad(p) => self.copper.pads[p].ring(),
            Item::Via(v) => Some(self.copper.vias[v].ring()),
            Item::Track { .. } | Item::Keepout(_) => None,
        };
        ring.map_or(0.0, |ring| fab.past_ring(ring))
    }

    /// Why `clash` refuses a step.
    pub(crate) fn reason(&self, clash: &Clash) -> String {
        let shape = &self.index.shapes[clash.shape];
        let what = self.describe(shape);
        format!(
            "Too close to {what}: {:.2} mm, needs {:.2} mm",
            clash.has, clash.needs
        )
    }

    /// What `shape` is, in plain words: "R2 pad 1 on +3V3", "a track on
    /// GND", "a via".
    pub(crate) fn describe(&self, shape: &Shape) -> String {
        let what = match shape.item {
            Item::Pad(p) => {
                let pad = &self.copper.pads[p];
                if pad.unplated {
                    format!("a hole in {}", pad.reference)
                } else {
                    format!("{} pad {}", pad.reference, pad.number)
                }
            }
            Item::Track { .. } => "a track".to_string(),
            Item::Via(_) => "a via".to_string(),
            Item::Keepout(k) => return self.copper.keepouts[k].title(),
        };
        let on = shape
            .net
            .map(|net| format!(" on {}", self.net_name(net)))
            .unwrap_or_default();
        format!("{what}{on}")
    }
}
