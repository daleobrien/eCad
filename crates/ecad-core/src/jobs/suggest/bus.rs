//! Bus routing (R14): a bundle of three or more connections between two
//! parts laid as tracks side by side on one layer. First a **spine** is
//! found: a corridor wide enough for the whole bus, between the bundle's
//! trunk ends, round other copper. Each lane's middle is then the spine
//! offset sideways to where that lane belongs, laid just as it is (no
//! search can pull it off its line); only the short fans from each end of
//! the middle to its pad are routed. Only connections in the same order
//! across the trunk at both ends can be lanes (tracks on one layer can't
//! cross); the rest, and any lane that couldn't be laid on the bus, are
//! routed plainly.

use std::collections::HashMap;

use super::pair::stroke;
use super::{
    end_layers, end_pads, grow, joined, pad_ref, plan_connection_in, route_along, setup, style_of,
    Pours, Request, Setup, Suggestion, Why,
};
use crate::band::{self, finish, Style};
use crate::board::{CopperLayer, Track};
use crate::board_copper::layer_bit;
use crate::connections::{bundles_of, Bundle, End};
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::geometry::path_length;
use crate::geometry::Pt;
use crate::laid::{lay_points, Ends, Laying};
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::{Router, Start};
use crate::topo::{Guide, Map, Steer};

/// The fewest lanes that make a bus.
pub const BUS_LEAST: usize = 3;

/// The shortest trunk that makes a bus, millimetres; below it the fans are
/// most of each track.
pub const BUS_TRUNK_LEAST: f64 = 5.0;

/// Room beyond what the bus needs, millimetres, so it isn't too tight to
/// search (as a pair's).
const BUS_SPARE: f64 = 0.05;

/// Where a spine end is tried: these fractions of the way from a trunk
/// end to the trunk's middle.
const END_STEPS: [f64; 5] = [0.0, 0.1, 0.2, 0.3, 0.4];

/// The shortest lane middle worth laying, millimetres, once its ends are
/// cut back.
const MIDDLE_LEAST: f64 = 1.0;

/// How far beyond the room of the copper in the spine's way its side
/// guides pass, millimetres.
const SIDE_CLEAR: f64 = 1.0;

/// What routing as a bus made of the connections asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Bused {
    /// One for each connection the board didn't already join, in
    /// `wanted`'s order.
    pub suggestions: Vec<Suggestion>,
    /// How many bundles were laid as a bus (a spine found and at least
    /// one lane laid on it).
    pub buses: usize,
    /// How many connections were laid as lanes of a bus.
    pub on_bus: usize,
}

/// The bundles among `wanted` worth laying as a bus: at least
/// [`BUS_LEAST`] members and a trunk at least [`BUS_TRUNK_LEAST`] long.
pub fn bus_bundles(wanted: &[(End, End)]) -> Vec<Bundle> {
    bundles_of(wanted)
        .into_iter()
        .filter(|b| b.count() >= BUS_LEAST && b.trunk.0.distance(b.trunk.1) >= BUS_TRUNK_LEAST)
        .collect()
}

/// One lane of a bus being made.
struct Lane<'a> {
    /// Its connection, an index into `wanted`.
    i: usize,
    near: &'a End,
    far: &'a End,
    net: Option<usize>,
    width: f64,
    /// Still on the bus.
    on: bool,
    line: Vec<Pt>,
    middle: Vec<Pt>,
    /// Near pad to the middle's start, and far pad to its end.
    fans: [Vec<Pt>; 2],
}

/// `wanted` routed with each bundle [`bus_bundles`] finds laid first as a
/// bus: its lanes side by side on one layer, each the spine found for
/// all of them offset sideways, with a short fan to each pad. Then the
/// rest in `wanted`'s order as [`super::suggest_steered`] routes them, by
/// `engine`: connections in no bus, those out of order, and lanes that
/// couldn't be laid on the bus. `go_on` is called after each connection;
/// `None` when it stopped the work.
pub fn suggest_bus(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engine: &'static dyn RouteEngine,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Bused> {
    let netlist = Netlist::new(drawing);
    let mut work = Work {
        footprints,
        netlist: &netlist,
        wanted,
        engine,
        drawing: drawing.clone(),
        router: Router::new(drawing, footprints),
        pours: Pours::default(),
        result: vec![None; wanted.len()],
        loose: vec![true; wanted.len()],
        buses: 0,
        on_bus: 0,
    };
    if let (Some(_), Some(setup)) = (&work.router, setup(drawing)) {
        for bundle in bus_bundles(wanted) {
            work.bus(&bundle, &setup, go_on)?;
        }
    }
    work.rest(go_on)?;

    let suggestions = work
        .result
        .into_iter()
        .enumerate()
        .filter_map(|(i, found)| {
            Some(Suggestion {
                from: wanted[i].0.clone(),
                to: wanted[i].1.clone(),
                result: found?,
            })
        })
        .collect();
    Some(Bused {
        suggestions,
        buses: work.buses,
        on_bus: work.on_bus,
    })
}

/// The routing as it goes: the board with what's laid so far, and what
/// became of each connection.
struct Work<'a> {
    footprints: &'a HashMap<String, Footprint>,
    netlist: &'a Netlist,
    wanted: &'a [(End, End)],
    engine: &'static dyn RouteEngine,
    drawing: Drawing,
    router: Option<Router>,
    pours: Pours,
    result: Vec<Option<Result<Laying, Why>>>,
    /// Those still to route plainly.
    loose: Vec<bool>,
    buses: usize,
    on_bus: usize,
}

impl Work<'_> {
    /// Lay what can be of `bundle` as a bus; the rest of it stays loose.
    /// `None` when `go_on` stopped the work.
    fn bus(
        &mut self,
        bundle: &Bundle,
        setup: &Setup,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Option<()> {
        // Members not joined already.
        let mut members: Vec<usize> = Vec::new();
        for &i in &bundle.members {
            if joined(
                &self.drawing,
                self.footprints,
                &mut self.pours,
                self.wanted[i].0.at,
                self.wanted[i].1.at,
            ) {
                self.loose[i] = false;
            } else {
                members.push(i);
            }
        }
        let ends = |i: usize| {
            let (a, b) = &self.wanted[i];
            if a.placement == bundle.ends[0] {
                (a, b)
            } else {
                (b, a)
            }
        };
        let sides: Vec<(f64, f64)> = members
            .iter()
            .map(|&i| {
                let (near, far) = ends(i);
                (side(bundle.trunk, near.at), side(bundle.trunk, far.at))
            })
            .collect();
        let picked: Vec<usize> = in_lanes(&sides).0.into_iter().map(|k| members[k]).collect();
        if picked.len() < BUS_LEAST {
            return Some(());
        }
        let Some(real) = &self.router else {
            return Some(());
        };
        let copper = real.copper();
        let limits = real.limits();
        let mut lanes: Vec<Lane> = picked
            .iter()
            .map(|&i| {
                let (near, far) = ends(i);
                let net = real.start_at(near.at, CopperLayer::Top).net.or_else(|| {
                    end_pads(copper, near.at, far.at)
                        .0
                        .and_then(|p| copper.pads[p].net)
                });
                Lane {
                    i,
                    near,
                    far,
                    net,
                    width: limits.width(net).unwrap_or(setup.track_width),
                    on: true,
                    line: Vec::new(),
                    middle: Vec::new(),
                    fans: [Vec::new(), Vec::new()],
                }
            })
            .collect();
        let mut layers = u32::MAX;
        for lane in &lanes {
            let (a, b) = end_layers(copper, lane.near.at, lane.far.at);
            layers &= a & b;
        }
        let widths: Vec<f64> = lanes.iter().map(|l| l.width).collect();
        let gaps: Vec<f64> = lanes
            .windows(2)
            .map(|w| limits.gap_between(w[0].net, w[1].net))
            .collect();
        let (place, half) = places(&widths, &gaps);
        let step = place.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        // The bus's style: the lanes' own when they share one, and square
        // when any must be.
        let style = {
            let of = style_of(&self.drawing, self.netlist);
            let styles: Vec<Style> = lanes
                .iter()
                .map(|l| l.net.map_or_else(Style::default, &of))
                .collect();
            if styles.contains(&Style::Square) {
                Style::Square
            } else if styles.iter().all(|s| *s == styles[0]) {
                styles[0]
            } else {
                Style::AnyAngle
            }
        };
        let Some((layer, spine)) = spine(real, setup, layers, bundle.trunk, half, style) else {
            return Some(());
        };
        let on_layer = Setup {
            stack: vec![layer],
            ..setup.clone()
        };

        cut_lanes(&mut lanes, &spine, &place, step);
        // Tried in a scratch copy of the router.
        let mut trial = Router::from_parts(copper.clone(), limits.clone(), real.names().to_vec())
            .on_board(real.outline());
        let pads = lay_middles(&mut trial, &mut lanes, layer);
        lay_fans(
            &mut trial,
            &mut lanes,
            &pads,
            (&on_layer, style),
            self.engine,
        );
        self.lay_lanes(&lanes, layer, style, go_on)
    }

    /// Lay `lanes` in near-side order, each round the ones before. `None`
    /// when `go_on` stopped the work.
    fn lay_lanes(
        &mut self,
        lanes: &[Lane],
        layer: CopperLayer,
        style: Style,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Option<()> {
        let on = layer_bit(layer);
        let mut laid_any = false;
        for lane in lanes {
            let i = lane.i;
            if lane.on
                && !joined(
                    &self.drawing,
                    self.footprints,
                    &mut self.pours,
                    lane.near.at,
                    lane.far.at,
                )
            {
                let Some(real) = &self.router else { break };
                let mut points: Vec<Pt> = Vec::new();
                let far_fan = lane.fans[1].iter().rev();
                for &p in lane.fans[0].iter().chain(&lane.middle).chain(far_fan) {
                    if points.last().is_none_or(|q| q.distance(p) > 1e-9) {
                        points.push(p);
                    }
                }
                let copper = real.copper();
                let laying = lay_points(
                    real,
                    real.start_at(lane.near.at, layer),
                    (layer, style, lane.width),
                    Ends {
                        from: lane.near.at,
                        from_pad: pad_ref(copper, lane.near.at, on),
                        to: lane.far.at,
                        to_pad: pad_ref(copper, lane.far.at, on),
                    },
                    points,
                );
                let request = Request {
                    from: lane.near.at,
                    from_layers: None,
                    to: lane.far.at,
                    to_layers: None,
                    width: None,
                };
                self.pours.put(&mut self.drawing, &laying);
                grow(
                    &mut self.router,
                    &self.drawing,
                    self.footprints,
                    &laying,
                    request,
                );
                self.result[i] = Some(Ok(laying));
                self.loose[i] = false;
                self.on_bus += 1;
                laid_any = true;
            } else if lane.on {
                // An earlier lane joined it.
                self.loose[i] = false;
            }
            if !go_on() {
                return None;
            }
        }
        if laid_any {
            self.buses += 1;
        }
        Some(())
    }

    /// Route the loose ones plainly, in `wanted`'s order. `None` when
    /// `go_on` stopped the work.
    fn rest(&mut self, go_on: &mut dyn FnMut() -> bool) -> Option<()> {
        for (i, (from, to)) in self.wanted.iter().enumerate() {
            if !self.loose[i] {
                continue;
            }
            if joined(
                &self.drawing,
                self.footprints,
                &mut self.pours,
                from.at,
                to.at,
            ) {
                continue;
            }
            let request = Request {
                from: from.at,
                from_layers: None,
                to: to.at,
                to_layers: None,
                width: None,
            };
            let found = match &self.router {
                Some(real) => plan_connection_in(
                    real,
                    &self.drawing,
                    self.footprints,
                    self.netlist,
                    &mut self.pours,
                    request,
                    Steer::default().with_engine(Some(self.engine)),
                ),
                None => Err(Why::plain("There's no board")),
            };
            if let Ok(laying) = &found {
                self.pours.put(&mut self.drawing, laying);
                grow(
                    &mut self.router,
                    &self.drawing,
                    self.footprints,
                    laying,
                    request,
                );
            }
            self.result[i] = Some(found);
            if !go_on() {
                return None;
            }
        }
        Some(())
    }
}

/// Give each of `lanes` its line, `spine` offset to its `place`, and its
/// middle: the line's ends cut back, so each fan can leave towards its
/// pad. A lane with no room for one is off the bus.
fn cut_lanes(lanes: &mut [Lane], spine: &[Pt], place: &[f64], step: f64) {
    for (lane, &by) in lanes.iter_mut().zip(place) {
        match offset(spine, by) {
            Some(line) => lane.line = line,
            None => lane.on = false,
        }
    }
    let m = spine.len();
    let toward = |from: Pt, to: Pt| {
        let d = to - from;
        let length = d.x.hypot(d.y);
        if length < 1e-12 {
            Pt::ORIGIN
        } else {
            d * (1.0 / length)
        }
    };
    let live: Vec<usize> = (0..lanes.len()).filter(|&k| lanes[k].on).collect();
    let staggered = |at_start: bool| {
        let ends: Vec<Pt> = live
            .iter()
            .map(|&k| {
                let line = &lanes[k].line;
                if at_start {
                    line[0]
                } else {
                    line[line.len() - 1]
                }
            })
            .collect();
        let pads: Vec<Pt> = live
            .iter()
            .map(|&k| {
                if at_start {
                    lanes[k].near.at
                } else {
                    lanes[k].far.at
                }
            })
            .collect();
        let into = if at_start {
            toward(spine[0], spine[1])
        } else {
            toward(spine[m - 1], spine[m - 2])
        };
        staggers(&ends, &pads, into, step)
    };
    let (near_cut, far_cut) = (staggered(true), staggered(false));
    for (j, &k) in live.iter().enumerate() {
        match trim(&lanes[k].line, near_cut[j], far_cut[j], MIDDLE_LEAST) {
            Some(middle) => lanes[k].middle = middle,
            None => lanes[k].on = false,
        }
    }
}

/// Lay each lane's middle on `trial`, taking off the bus those with
/// something in the way: the pads each lane joins.
fn lay_middles(trial: &mut Router, lanes: &mut [Lane], layer: CopperLayer) -> Vec<(usize, usize)> {
    let mut pads: Vec<(usize, usize)> = Vec::new();
    for lane in lanes.iter_mut() {
        let pair = end_pads(trial.copper(), lane.near.at, lane.far.at);
        let (Some(a), Some(b), true) = (pair.0, pair.1, lane.on) else {
            pads.push((0, 0));
            lane.on = false;
            continue;
        };
        pads.push((a, b));
        let start = trial.start_at(lane.near.at, layer);
        let m = &lane.middle;
        if trial
            .in_the_way(
                start,
                layer,
                lane.width / 2.0,
                m[0],
                &m[1..],
                m[m.len() - 1],
            )
            .is_some()
        {
            lane.on = false;
            continue;
        }
        trial.add(&[Track::new(layer, lane.width, m.clone())], &[], a);
        trial.refile();
    }
    pads
}

/// Lay each lane's fans on `trial`: straight ones first, then those with
/// something in the way, routed by `engine` on the bus's layer alone. A
/// lane with a fan that can't be is off the bus.
fn lay_fans(
    trial: &mut Router,
    lanes: &mut [Lane],
    pads: &[(usize, usize)],
    (on_layer, style): (&Setup, Style),
    engine: &'static dyn RouteEngine,
) {
    let layer = on_layer.stack[0];
    let on = layer_bit(layer);
    let mut pending: Vec<(usize, usize)> = Vec::new();
    for k in 0..lanes.len() {
        if !lanes[k].on {
            continue;
        }
        for f in 0..2 {
            let lane = &lanes[k];
            let (pad_at, end, pad) = if f == 0 {
                (lane.near.at, lane.middle[0], pads[k].0)
            } else {
                (lane.far.at, lane.middle[lane.middle.len() - 1], pads[k].1)
            };
            let half = lane.width / 2.0;
            let start = trial.start_at(pad_at, layer);
            let way = finish(trial, start, (layer, half), vec![pad_at, end], style).0;
            if way.len() >= 2
                && style.allows(&way)
                && trial
                    .in_the_way(start, layer, half, pad_at, &way[1..], end)
                    .is_none()
            {
                trial.add(&[Track::new(layer, lane.width, way.clone())], &[], pad);
                trial.refile();
                lanes[k].fans[f] = way;
            } else {
                pending.push((k, f));
            }
        }
    }
    for (k, f) in pending {
        if !lanes[k].on {
            continue;
        }
        let lane = &lanes[k];
        let (pad_at, end, pad) = if f == 0 {
            (lane.near.at, lane.middle[0], pads[k].0)
        } else {
            (lane.far.at, lane.middle[lane.middle.len() - 1], pads[k].1)
        };
        let request = Request {
            from: pad_at,
            from_layers: Some(on),
            to: end,
            to_layers: Some(on),
            width: Some(lane.width),
        };
        let found = route_along(
            trial,
            on_layer,
            |_| style,
            request,
            Steer::default().with_engine(Some(engine)),
        );
        match found {
            Ok(laying) => {
                trial.add(&laying.tracks, &laying.vias, pad);
                trial.refile();
                lanes[k].fans[f] = stroke(&laying);
            }
            Err(_) => lanes[k].on = false,
        }
    }
}

/// The bus's centreline between `trunk`'s ends: on each copper layer in
/// `layers` (a bitmask; every lane's pads are on it), a corridor `half`
/// wide either side found on that layer alone, round all other copper,
/// pulled tight and given `style`; tried straight and past each side of
/// the first copper in the way; the shortest. `None` when no layer has
/// room.
fn spine(
    router: &Router,
    setup: &Setup,
    layers: u32,
    trunk: (Pt, Pt),
    half: f64,
    style: Style,
) -> Option<(CopperLayer, Vec<Pt>)> {
    let open = Start::default();
    let middle = (trunk.0 + trunk.1) * 0.5;
    let mut best: Option<(f64, CopperLayer, Vec<Pt>)> = None;
    for &layer in &setup.stack {
        if layers & layer_bit(layer) == 0 {
            continue;
        }
        let map = Map::new(router, open, half, setup.via.0, &setup.outline, &[layer]);
        let Some(space) = map.layer(layer) else {
            continue;
        };
        // The first of each end's tries that's in free space.
        let free = |from: Pt| {
            END_STEPS
                .iter()
                .map(|t| from + (middle - from) * *t)
                .find(|p| !space.faces_at(*p).is_empty())
        };
        let (Some(a), Some(b)) = (free(trunk.0), free(trunk.1)) else {
            continue;
        };
        let mut tries = vec![map.search_on(router, a, b, layer)];
        if let Some(clash) = router.in_the_way(open, layer, half, a, &[b], b) {
            let bounds = router.index().shapes[clash.shape].bounds;
            let c = bounds.center();
            let r = (bounds.max_x() - bounds.min_x()).hypot(bounds.max_y() - bounds.min_y()) / 2.0;
            let d = b - a;
            let length = d.x.hypot(d.y);
            if length > 1e-12 {
                let u = Pt::new(-d.y / length, d.x / length);
                for sign in [1.0, -1.0] {
                    let w = c + u * (sign * (r + clash.needs + half + SIDE_CLEAR));
                    let guide = Guide::new(vec![a, w, b], half);
                    tries.push(map.search_on_along(router, a, b, layer, Steer::guided(&guide)));
                }
            }
        }
        for leg in tries.into_iter().flatten() {
            let line = finish(router, open, (layer, half), band::pull(&leg), style).0;
            if !style.allows(&line) {
                continue;
            }
            let length = path_length(&line);
            if best.as_ref().is_none_or(|(least, _, _)| length < *least) {
                best = Some((length, layer, line));
            }
        }
    }
    best.map(|(_, layer, line)| (layer, line))
}

/// Which side of the line from `trunk.0` to `trunk.1` `p` is, and how far:
/// positive to the left going along it.
pub(super) fn side(trunk: (Pt, Pt), p: Pt) -> f64 {
    let d = trunk.1 - trunk.0;
    let length = d.x.hypot(d.y);
    if length < 1e-12 {
        return 0.0;
    }
    (d.x * (p.y - trunk.0.y) - d.y * (p.x - trunk.0.x)) / length
}

/// Members by (near side, far side): the lanes, in near-side order, and
/// the rest, in their given order. The lanes are the longest run in the
/// same order at both ends.
pub(super) fn in_lanes(sides: &[(f64, f64)]) -> (Vec<usize>, Vec<usize>) {
    let n = sides.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| sides[a].0.total_cmp(&sides[b].0).then(a.cmp(&b)));
    let mut best = vec![1usize; n];
    let mut prev: Vec<Option<usize>> = vec![None; n];
    for i in 0..n {
        for j in 0..i {
            if sides[order[j]].1 < sides[order[i]].1 && best[j] + 1 > best[i] {
                best[i] = best[j] + 1;
                prev[i] = Some(j);
            }
        }
    }
    let mut end = None;
    for i in 0..n {
        if end.is_none_or(|e: usize| best[i] > best[e]) {
            end = Some(i);
        }
    }
    let mut lanes = Vec::new();
    let mut at = end;
    while let Some(i) = at {
        lanes.push(order[i]);
        at = prev[i];
    }
    lanes.reverse();
    let rest = (0..n).filter(|i| !lanes.contains(i)).collect();
    (lanes, rest)
}

/// Each lane's place across the bus, millimetres to the left of the
/// spine (right when negative), lanes in near-side order, and the
/// spine's half width: lane `k` is `widths[k]` wide and `gaps[k]` from
/// lane `k + 1`.
pub(super) fn places(widths: &[f64], gaps: &[f64]) -> (Vec<f64>, f64) {
    let n = widths.len();
    if n == 0 {
        return (Vec::new(), BUS_SPARE);
    }
    let mut at = vec![0.0; n];
    for k in 0..n - 1 {
        at[k + 1] = at[k] + widths[k] / 2.0 + gaps[k] + widths[k + 1] / 2.0;
    }
    let left = -widths[0] / 2.0;
    let right = at[n - 1] + widths[n - 1] / 2.0;
    let centre = (left + right) / 2.0;
    (
        at.iter().map(|p| p - centre).collect(),
        (right - left) / 2.0 + BUS_SPARE,
    )
}

/// `line` moved `by` millimetres to its left going along it (right when
/// negative), its corners mitred; `None` where that can't be done.
pub(super) fn offset(line: &[Pt], by: f64) -> Option<Vec<Pt>> {
    let mut points: Vec<Pt> = Vec::new();
    for &p in line {
        if points.last().is_none_or(|q| q.distance(p) > 1e-9) {
            points.push(p);
        }
    }
    if points.len() < 2 {
        return None;
    }
    // Each piece's direction and where its offset line passes.
    let mut lines: Vec<(Pt, Pt)> = points
        .windows(2)
        .map(|w| {
            let d = w[1] - w[0];
            let length = d.x.hypot(d.y);
            let d = d * (1.0 / length);
            (d, w[0] + Pt::new(-d.y, d.x) * by)
        })
        .collect();
    let last_end = points[points.len() - 1];
    loop {
        let m = lines.len();
        let mut out = vec![lines[0].1];
        for w in lines.windows(2) {
            let ((d1, p1), (d2, p2)) = (w[0], w[1]);
            let cross = d1.x * d2.y - d1.y * d2.x;
            let dot = d1.x * d2.x + d1.y * d2.y;
            if cross.abs() < 1e-9 && dot > 0.0 {
                out.push(p2);
            } else if dot < -0.5 {
                return None;
            } else {
                let q = p2 - p1;
                let t = (q.x * d2.y - q.y * d2.x) / cross;
                out.push(p1 + d1 * t);
            }
        }
        let (d, _) = lines[m - 1];
        out.push(last_end + Pt::new(-d.y, d.x) * by);
        // A piece that now runs the wrong way has collapsed.
        let collapsed = (0..m).find(|&i| {
            let v = out[i + 1] - out[i];
            v.x * lines[i].0.x + v.y * lines[i].0.y < 1e-9
        });
        match collapsed {
            None => return Some(out),
            Some(i) if i == 0 || i == m - 1 => return None,
            Some(i) => {
                lines.remove(i);
            }
        }
    }
}

/// `line` with `from_start` millimetres cut off its start and
/// `from_end` off its end, measured along it; `None` when less than
/// `least` would be left.
pub(super) fn trim(line: &[Pt], from_start: f64, from_end: f64, least: f64) -> Option<Vec<Pt>> {
    let mut walked = vec![0.0];
    for w in line.windows(2) {
        walked.push(walked[walked.len() - 1] + w[0].distance(w[1]));
    }
    let total = *walked.last()?;
    if total < from_start + from_end + least {
        return None;
    }
    let at = |d: f64| -> Pt {
        let i = (1..line.len())
            .find(|&i| walked[i] >= d)
            .unwrap_or(line.len() - 1);
        let span = walked[i] - walked[i - 1];
        if span < 1e-12 {
            line[i]
        } else {
            line[i - 1] + (line[i] - line[i - 1]) * ((d - walked[i - 1]) / span)
        }
    };
    let (a, b) = (from_start, total - from_end);
    let mut out = vec![at(a)];
    for (p, &d) in line.iter().zip(&walked) {
        if d > a + 1e-9 && d < b - 1e-9 {
            out.push(*p);
        }
    }
    out.push(at(b));
    Some(out)
}

/// How far each lane's middle is cut back at one end of the bus, so its
/// fan can leave towards its pad clear of its neighbours: `ends[k]` is
/// lane `k`'s line's end there, `pads[k]` its pad, `into` the way into
/// the bus from that end (a unit vector), `step` the largest spacing of
/// neighbouring lanes.
pub(super) fn staggers(ends: &[Pt], pads: &[Pt], into: Pt, step: f64) -> Vec<f64> {
    let n = Pt::new(-into.y, into.x);
    let across = |p: Pt| p.x * n.x + p.y * n.y;
    let place: Vec<f64> = ends.iter().map(|&p| across(p)).collect();
    let toward: Vec<f64> = ends
        .iter()
        .zip(pads)
        .map(|(&e, &p)| across(p) - across(e))
        .collect();
    (0..ends.len())
        .map(|k| {
            let count = (0..ends.len())
                .filter(|&j| {
                    if toward[k] > 0.0 {
                        toward[j] > 0.0 && place[j] < place[k]
                    } else {
                        toward[j] <= 0.0 && place[j] > place[k]
                    }
                })
                .count();
            step * count as f64
        })
        .collect()
}
