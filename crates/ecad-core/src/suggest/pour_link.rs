//! Joining through a pour: on a net with a pour, a connection can be made
//! by the pour rather than by a track all the way. Each end not already on
//! the pour reaches it the shortest way it can: a short stub to the pour on
//! its own layer, a stub to a via down into a pour on another layer, or a
//! via in the pad itself. The connection goes that way when it costs less
//! than the track straight across ([`plan_connection`]). A track that would
//! have two pads share a way into the pour is charged for it
//! ([`super::shared_pour`]), but for a capacitor and its pin, or a chip's pin
//! and the pad under it.

use std::collections::HashMap;
use std::sync::Arc;

use uuid::Uuid;

use super::shared_pour::{under_chip, under_pour, Parts};
use super::{put, Request, Setup, Why};
use crate::band::Style;
use crate::board::{CopperLayer, Track, Via};
use crate::board_copper::{layer_bit, BoardCopper};
use crate::engine::{route_along, small_via};
use crate::footprint::Footprint;
use crate::geometry::{Geometry, Pt};
use crate::laid::{lay, Ends, LaidRoute, Laying, PadRef};
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::{fill_board_with, piece_contains, Fill, FillMemo};
use crate::route::Router;
use crate::rules::{guessed_base, net_style};
use crate::shove::Pushable;
use crate::topo::Steer;
use crate::topo::{Map, Plan};
use crate::tuning;

/// How far from a pad's edge a stub reaches for its pour, millimetres.
const REACH: f64 = 5.0;
/// How far apart the rings of places tried round a pad are, millimetres.
const RING: f64 = 0.25;
/// How many places are tried on each ring.
const ANGLES: usize = 16;
/// How many places a stub is tried to, for each end and piece of pour.
const TRIES: usize = 4;
/// What a via in a pad costs on top of a via's own cost, millimetres of
/// track: it wants filling at the fab, so a short stub to a via beside the
/// pad goes first.
const IN_PAD: f64 = 2.0;

/// The pours' fills on a board being routed in turn, and its copper with
/// them: worked out when first asked for, and again once a route has been
/// put since. A run asks whether each connection is joined already and
/// whether a pour joins it, many times between routes put; working the
/// whole board out each time was most of a run's time.
#[derive(Default)]
pub struct Pours {
    fills: Option<Arc<Vec<Fill>>>,
    copper: Option<Arc<BoardCopper>>,
    /// The schematic's nets: routes put don't change them, so they're
    /// kept for the whole run.
    netlist: Option<Arc<Netlist>>,
    /// The last fills, kept for the whole run: a refill fills again only
    /// the pours a route put has come near.
    memo: FillMemo,
    /// The board's copper without its fills, for nets no pour is on: as
    /// good, and much sooner had.
    bare: Option<Arc<BoardCopper>>,
    /// Where the pads on nets with a pour are. Pads and their nets stay
    /// put through a run.
    poured: Option<Arc<Vec<Pt>>>,
}

impl Pours {
    /// The board's copper without its fills. Only for nets
    /// [`Pours::reach`] says no pour is on.
    pub(crate) fn bare_copper(
        &mut self,
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
    ) -> &BoardCopper {
        let netlist = self
            .netlist
            .get_or_insert_with(|| Arc::new(Netlist::new(drawing)));
        self.bare.get_or_insert_with(|| {
            let bare = BoardCopper::with_netlist(drawing, footprints, Some(&[]), netlist);
            Arc::new(bare)
        })
    }

    /// Whether a pad centred at `a` or `b` is on a net with a pour, so
    /// that a connection between them may be made through one.
    pub(crate) fn reach(
        &mut self,
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
        a: Pt,
        b: Pt,
    ) -> bool {
        if self.poured.is_none() {
            let copper = self.bare_copper(drawing, footprints);
            let on = |net: Option<usize>| net.is_some() && copper.zone_nets.contains(&net);
            let pads = copper.pads.iter().filter(|p| on(p.net));
            self.poured = Some(Arc::new(pads.map(|p| p.center).collect()));
        }
        let spots = self.poured.as_deref().map_or(&[][..], Vec::as_slice);
        spots
            .iter()
            .any(|p| p.distance(a) < 1e-6 || p.distance(b) < 1e-6)
    }

    /// The board's copper has changed: its fills and copper are out of
    /// date. (Its nets and pads haven't.)
    pub(crate) fn changed(&mut self) {
        self.fills = None;
        self.copper = None;
        self.bare = None;
    }

    /// The fills of the board in `drawing`, as it is now, islands kept: a
    /// pour nothing reaches yet (one on the bottom under SMD parts, say)
    /// is still somewhere to go.
    pub fn of(&mut self, drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> &[Fill] {
        let netlist = self
            .netlist
            .get_or_insert_with(|| Arc::new(Netlist::new(drawing)));
        let memo = &mut self.memo;
        self.fills.get_or_insert_with(|| {
            let mut kept = drawing.clone();
            if let Some(board) = kept
                .board_page_index()
                .and_then(|page| kept.pages[page].board.as_mut())
            {
                for zone in &mut board.zones {
                    zone.keep_islands = true;
                }
            }
            Arc::new(fill_board_with(&kept, footprints, netlist, Some(memo)))
        })
    }

    /// [`Pours::of`], and the board's copper with those fills.
    pub fn with_copper(
        &mut self,
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
    ) -> (&[Fill], &BoardCopper) {
        self.of(drawing, footprints);
        let fills = self.fills.as_deref().map_or(&[][..], Vec::as_slice);
        let netlist = self
            .netlist
            .get_or_insert_with(|| Arc::new(Netlist::new(drawing)));
        let copper = self.copper.get_or_insert_with(|| {
            let copper = BoardCopper::with_netlist(drawing, footprints, Some(fills), netlist);
            Arc::new(copper)
        });
        (fills, copper)
    }

    /// What's known of the board as it is, to go by at the same time as this
    /// or to go back to ([`Pours::back_to`]): all but the last fills.
    pub(super) fn share(&self) -> Self {
        Self {
            fills: self.fills.clone(),
            copper: self.copper.clone(),
            netlist: self.netlist.clone(),
            memo: FillMemo::default(),
            bare: self.bare.clone(),
            poured: self.poured.clone(),
        }
    }

    /// The board is once more as it was when `then` was shared.
    pub(super) fn back_to(&mut self, then: Self) {
        self.fills = then.fills;
        self.copper = then.copper;
        self.bare = then.bare;
    }

    /// Work out what joining the pads at `a` and `b` will ask of the board in `drawing`, for
    /// what's shared to have it.
    pub(super) fn make_ready(
        &mut self,
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
        (a, b): (Pt, Pt),
    ) {
        self.bare_copper(drawing, footprints);
        if self.reach(drawing, footprints, a, b) {
            self.with_copper(drawing, footprints);
        }
    }

    /// Put `laying` on the board in `drawing`; the fills and copper are out
    /// of date.
    pub fn put(&mut self, drawing: &mut Drawing, laying: &Laying) {
        put(drawing, laying);
        self.changed();
    }
}

/// What a laying costs: its length, and `tuning.topo.via_cost` for each via.
pub fn cost(laying: &Laying) -> f64 {
    laying.length() + tuning::current().topo.via_cost * laying.vias.len() as f64
}

/// The way to make the connection `request` asks for on the board in
/// `drawing` (whose nets are `netlist`): the route straight across, or,
/// on a net with a pour, through the pour when that costs less.
pub fn plan_connection(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    pours: &mut Pours,
    request: Request,
) -> Result<Laying, Why> {
    plan_connection_along(
        drawing,
        footprints,
        netlist,
        pours,
        request,
        Steer::default(),
    )
}

/// [`plan_connection`], its track steered by `steer`.
pub fn plan_connection_along(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    pours: &mut Pours,
    request: Request,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    let router = Router::new(drawing, footprints).ok_or_else(|| Why::plain("There's no board"))?;
    plan_connection_in(&router, drawing, footprints, netlist, pours, request, steer)
}

/// [`plan_connection_along`] round the copper `router` knows (made from
/// `drawing`, and grown with what a run has laid since), rather than a
/// router made afresh.
pub fn plan_connection_in(
    router: &Router,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    pours: &mut Pours,
    request: Request,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    let direct = super::plan_route_in(router, drawing, netlist, request, steer);
    let found = plan_connection_with(
        router, drawing, footprints, netlist, pours, request, direct, steer.push,
    );
    let found = found.or_else(|why| {
        // With a via nearer its own pad than it should be, still joined by a track.
        let crowding = (!steer.full_width).then(|| router.crowding()).flatten();
        let setup = super::setup(drawing);
        let (Some(router), Some(setup)) = (crowding, setup) else {
            return Err(why);
        };
        let style = super::style_of(drawing, netlist);
        let direct = route_along(&router, &setup, style, request, steer);
        let way = pour_way(&router, drawing, footprints, netlist, pours, request);
        cheaper(direct, way).map_err(|_| why)
    });
    found.or_else(|why| {
        let small = (!steer.full_width)
            .then(|| super::setup(drawing))
            .flatten()
            .and_then(|setup| {
                let copper = router.copper();
                let (from, _) = super::end_pads(copper, request.from, request.to);
                small_via::small(router.limits(), &setup, copper.pads[from?].net?)
            });
        let Some(setup) = small else {
            return Err(why);
        };
        let style = super::style_of(drawing, netlist);
        let direct = route_along(router, &setup, style, request, steer);
        let way = pour_way_by(router, drawing, footprints, netlist, pours, request, &setup);
        cheaper(direct, way).map_err(|_| why)
    })
}

/// [`plan_connection_in`] with its route across, `direct`, already found:
/// that, or through the pour where that's better ([`through_pour`]). With neither, and
/// `push`, the way pushing aside copper in `push`
/// ([`super::push::plan_pushing`]); when that fails too, `direct`'s
/// reason with the pushing reason after it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_connection_with(
    router: &Router,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    pours: &mut Pours,
    request: Request,
    direct: Result<Laying, Why>,
    push: Option<&Pushable>,
) -> Result<Laying, Why> {
    let Some((most, laying)) = pour_way(router, drawing, footprints, netlist, pours, request)
    else {
        return match (direct, push) {
            (Err(why), Some(may)) if !may.is_empty() => {
                super::push::plan_pushing(router, drawing, footprints, netlist, request, may)
                    .map_err(|pushing| Why {
                        reason: format!("{}; pushing aside: {}", why.reason, pushing.reason),
                        ..why
                    })
            }
            (direct, _) => direct,
        };
    };
    cheaper(direct, Some((most, laying)))
}

/// `direct`, or the way through a pour, `pour`, where that's better
/// ([`through_pour`]).
fn cheaper(direct: Result<Laying, Why>, pour: Option<(f64, Laying)>) -> Result<Laying, Why> {
    match (direct, pour) {
        (Ok(straight), Some((most, _))) if cost(&straight) <= most => Ok(straight),
        (_, Some((_, laying))) => Ok(laying),
        (direct, None) => direct,
    }
}

/// The connection `request` asks for made through a pour of its net, and
/// the most a track across may cost to be laid instead; `None` with no pour on the ends' nets, or as
/// [`through_pour`] finds none.
pub(crate) fn pour_way(
    router: &Router,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    pours: &mut Pours,
    request: Request,
) -> Option<(f64, Laying)> {
    let setup = super::setup(drawing)?;
    pour_way_by(router, drawing, footprints, netlist, pours, request, &setup)
}

/// [`pour_way`] with the vias `setup` has.
fn pour_way_by(
    router: &Router,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    pours: &mut Pours,
    request: Request,
    setup: &Setup,
) -> Option<(f64, Laying)> {
    let has_pours = drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref())
        .is_some_and(|board| !board.zones.is_empty());
    if !has_pours || !pours.reach(drawing, footprints, request.from, request.to) {
        return None;
    }
    let (fills, copper) = pours.with_copper(drawing, footprints);
    through_pour(router, drawing, netlist, (fills, copper), request, setup)
}

/// A piece of a pour of the net being joined.
struct Piece<'a> {
    layer: CopperLayer,
    shape: &'a [Vec<Pt>],
    /// The copper group it joins, if it touches any.
    group: Option<usize>,
}

impl Piece<'_> {
    /// Whether `p` is in it, at least `margin` in from its edges.
    fn holds(&self, p: Pt, margin: f64) -> bool {
        piece_contains(self.shape, p)
            && self.shape.iter().all(|contour| {
                let n = contour.len();
                (0..n).all(|i| {
                    Geometry::distance_to_segment(p, contour[i], contour[(i + 1) % n]) >= margin
                })
            })
    }
}

/// How an end reaches a piece: what it costs, and the copper it adds
/// (none when it's on the piece already).
struct Reach {
    cost: f64,
    laying: Option<Laying>,
}

impl Reach {
    /// Where its new vias are.
    fn vias(&self) -> impl Iterator<Item = Pt> + '_ {
        self.laying.iter().flat_map(|l| &l.vias).map(|v| v.at)
    }
}

/// The connection `request` asks for made through a pour of its net, and
/// the most a track across may cost to be laid instead. With a charge for
/// pads that share a way in, that's what the dearer end's own way costs, less
/// the charge: the other's is needed whether they share or not. Else (the
/// dearer end is on the pour already, or no pour lies over it) it's what both
/// ways cost. `None` if its ends aren't pads, its net has no pour,
/// or no piece of pour can be reached from both ends.
fn through_pour(
    router: &Router,
    drawing: &Drawing,
    netlist: &Netlist,
    (fills, copper): (&[Fill], &BoardCopper),
    request: Request,
    setup: &Setup,
) -> Option<(f64, Laying)> {
    let (a, b) = match super::end_pads(copper, request.from, request.to) {
        (Some(a), Some(b)) => (a, b),
        _ => return None,
    };
    let net = copper.pads[a].net?;
    let pieces: Vec<Piece> = fills
        .iter()
        .filter(|fill| fill.net == Some(net))
        .flat_map(|fill| {
            fill.shapes.iter().map(move |shape| Piece {
                layer: fill.layer,
                shape,
                group: copper
                    .touching(shape, fill.layer)
                    .first()
                    .map(|&i| copper.group[i]),
            })
        })
        .collect();
    if pieces.is_empty() {
        return None;
    }
    let width = request
        .width
        .or_else(|| router.limits().width(Some(net)))
        .unwrap_or(setup.track_width);
    let style = netlist
        .nets
        .get(net)
        .map(|n| net_style(drawing, &n.name, guessed_base(drawing, n)))
        .unwrap_or_default();
    let end = End {
        router,
        copper,
        setup,
        style: (style, width),
    };
    let from = end.reaches(a, &pieces, &[]);
    let to = end.reaches(b, &pieces, &[]);
    let (at, (x, y)) = from
        .into_iter()
        .zip(to)
        .enumerate()
        .filter_map(|(i, (x, y))| Some((i, (x?, y?))))
        .min_by(|(_, p), (_, q)| (p.0.cost + p.1.cost).total_cmp(&(q.0.cost + q.1.cost)))?;
    // Each end's via was found without the other's. Too near each other, one
    // end's is found again clear of the other's, whichever way round is less.
    let (x, y) = if end.vias_clash(&x, &y) {
        let piece = &pieces[at..=at];
        let clear_of = |pad: usize, other: &Reach| {
            let vias: Vec<Pt> = other.vias().collect();
            end.reaches(pad, piece, &vias).pop().flatten()
        };
        let (again_y, again_x) = (clear_of(b, &x), clear_of(a, &y));
        match (again_x, again_y) {
            (Some(x2), Some(y2)) if x2.cost + y.cost < x.cost + y2.cost => (x2, y),
            (_, Some(y2)) => (x, y2),
            (Some(x2), None) => (x2, y),
            (None, None) => return None,
        }
    } else {
        (x, y)
    };
    let shared = tuning::current().cost.shared_pour;
    let (pad_a, pad_b) = (&copper.pads[a], &copper.pads[b]);
    // The pad that would share: not one on the pour already (on another piece
    // of it, say), nor one with none of it to go to.
    let dearer = if x.cost >= y.cost { a } else { b };
    let on_pour = pieces
        .iter()
        .any(|piece| piece.group == Some(copper.group[dearer]));
    let board = drawing.pages[drawing.board_page_index()?].board.as_ref()?;
    let apart = shared > 0.0
        && !on_pour
        && under_pour(board, copper, &copper.pads[dearer])
        && !under_chip(copper, pad_a, pad_b)
        && !under_chip(copper, pad_b, pad_a)
        && !Parts::new(drawing).may_share(drawing, netlist, pad_a, pad_b);
    let most = if apart {
        x.cost.max(y.cost) - shared * tuning::current().topo.via_cost
    } else {
        x.cost + y.cost
    };
    let parts: Vec<Laying> = [x.laying, y.laying].into_iter().flatten().collect();
    // Both on one piece already: nothing to add.
    let mut parts = parts.into_iter();
    let mut laying = parts.next()?;
    for part in parts {
        laying.join(part);
    }
    Some((most, laying))
}

/// What reaching a pour from a pad needs.
struct End<'a> {
    router: &'a Router,
    copper: &'a BoardCopper,
    setup: &'a Setup,
    style: (Style, f64),
}

impl End<'_> {
    /// Whether a via at `at` is as far as the fab needs from vias to be laid
    /// with it at `others`: copper from copper, and hole from hole.
    fn clear_of(&self, at: Pt, others: &[Pt]) -> bool {
        let (diameter, drill) = self.setup.via;
        let fab = &self.router.limits().fab;
        let apart = (diameter + fab.via_gap).max(drill + fab.hole_gap);
        others.iter().all(|o| o.distance(at) >= apart + 1e-6)
    }

    /// Whether a via of `x` is too near one of `y`.
    fn vias_clash(&self, x: &Reach, y: &Reach) -> bool {
        let others: Vec<Pt> = y.vias().collect();
        !x.vias().all(|at| self.clear_of(at, &others))
    }

    /// How pad `p` reaches each of `pieces`, if it can, any via clear of
    /// those at `others`.
    fn reaches(&self, p: usize, pieces: &[Piece], others: &[Pt]) -> Vec<Option<Reach>> {
        let pad = &self.copper.pads[p];
        let group = self.copper.group[p];
        let on = |piece: &Piece| piece.group == Some(group);
        if pieces.iter().all(on) {
            return pieces
                .iter()
                .map(|_| {
                    Some(Reach {
                        cost: 0.0,
                        laying: None,
                    })
                })
                .collect();
        }
        let Some(layer) = self
            .setup
            .stack
            .iter()
            .copied()
            .find(|layer| pad.has_layer(*layer))
        else {
            return pieces.iter().map(|_| None).collect();
        };
        let (_, width) = self.style;
        let half = width / 2.0;
        let start = self.router.start_at(pad.center, layer);
        let map = Map::when_needed(
            start,
            half,
            self.setup.via.0,
            &self.setup.outline,
            &self.setup.stack,
        );
        let mut ring = self.ring(p);
        if !pieces.iter().all(|piece| pad.has_layer(piece.layer)) {
            ring.retain(|&q| self.clear_of(q, others));
        }
        pieces
            .iter()
            .map(|piece| {
                if on(piece) {
                    return Some(Reach {
                        cost: 0.0,
                        laying: None,
                    });
                }
                self.stub(p, layer, &map, piece, &ring).or_else(|| {
                    let clear = self.clear_of(pad.center, others);
                    clear.then(|| self.in_pad(p, layer, &map, piece)).flatten()
                })
            })
            .collect()
    }

    /// The places round pad `p` a stub might reach to, nearest first.
    fn ring(&self, p: usize) -> Vec<Pt> {
        let pad = &self.copper.pads[p];
        let edge = match pad.edges() {
            Some(corners) => corners
                .iter()
                .map(|c| c.distance(pad.center))
                .fold(0.0, f64::max),
            None => pad.radius,
        };
        let first = edge + self.setup.via.0 / 2.0 + self.router.pad_gap();
        let rings = ((REACH / RING).ceil() as usize).max(1);
        (0..rings)
            .flat_map(|r| {
                let radius = first + r as f64 * RING;
                // Each ring turned half a step on from the last.
                let turn = if r % 2 == 0 { 0.0 } else { 0.5 };
                (0..ANGLES).map(move |k| {
                    let angle = (k as f64 + turn) * std::f64::consts::TAU / ANGLES as f64;
                    pad.center + Pt::new(angle.cos(), angle.sin()) * radius
                })
            })
            .collect()
    }

    /// The shortest stub from pad `p` to `piece`: on the piece's layer when
    /// the pad is on it too, else on `layer` to a via down into it.
    fn stub(
        &self,
        p: usize,
        layer: CopperLayer,
        map: &Map,
        piece: &Piece,
        ring: &[Pt],
    ) -> Option<Reach> {
        let pad = &self.copper.pads[p];
        let (_, width) = self.style;
        let same = pad.has_layer(piece.layer);
        // A through-hole pad is on the pour's layer whichever that is: its
        // stub goes there, not on the pad's first layer.
        let layer = if same { piece.layer } else { layer };
        let places = ring
            .iter()
            .copied()
            .filter(|&q| {
                if same {
                    piece.holds(q, width / 2.0)
                } else {
                    piece.holds(q, 0.0) && map.via_fits(self.router, q)
                }
            })
            .take(TRIES);
        places
            .filter_map(|q| {
                let leg = map.search_on(self.router, pad.center, q, layer).ok()?;
                let ends = Ends {
                    from: pad.center,
                    from_pad: Some(pad_ref(self.copper, p)),
                    to: q,
                    to_pad: None,
                };
                let plan = Plan { legs: vec![leg] };
                let mut laying = lay(self.router, map, &plan, self.style, ends, self.setup.via);
                let allowed = |t: &Track| self.style.0.allows(&t.points);
                if laying.tracks.is_empty() || !laying.tracks.iter().all(allowed) {
                    return None;
                }
                if !same {
                    laying.vias.push(self.via(q));
                }
                Some(Reach {
                    cost: cost(&laying),
                    laying: Some(laying),
                })
            })
            .min_by(|x, y| x.cost.total_cmp(&y.cost))
    }

    /// A via in pad `p` (on `layer` alone) down into `piece`, if the pad
    /// is big enough and the via fits.
    fn in_pad(&self, p: usize, layer: CopperLayer, map: &Map, piece: &Piece) -> Option<Reach> {
        let pad = &self.copper.pads[p];
        let alone = pad.layers == layer_bit(layer) && pad.drill.is_none();
        let big = 2.0 * pad.radius >= self.setup.via.0;
        let fits = alone
            && big
            && piece.layer != layer
            && piece.holds(pad.center, 0.0)
            && map.via_fits(self.router, pad.center);
        if !fits {
            return None;
        }
        let (style, width) = self.style;
        let route = LaidRoute {
            id: Uuid::new_v4(),
            style,
            width,
            from: pad.center,
            from_pad: Some(pad_ref(self.copper, p)),
            to: pad.center,
            to_pad: None,
            legs: Vec::new(),
            tracks: Vec::new(),
            vias: Vec::new(),
            fingerprint: 0,
            extra: Default::default(),
        };
        Some(Reach {
            cost: tuning::current().topo.via_cost + IN_PAD,
            laying: Some(Laying {
                tracks: Vec::new(),
                vias: vec![self.via(pad.center)],
                route,
                more: Vec::new(),
                shoved: Default::default(),
            }),
        })
    }

    fn via(&self, at: Pt) -> Via {
        Via {
            id: Uuid::new_v4(),
            at,
            diameter: self.setup.via.0,
            drill: self.setup.via.1,
            span: None,
            net: None,
        }
    }
}

fn pad_ref(copper: &BoardCopper, p: usize) -> PadRef {
    PadRef {
        placement: copper.pads[p].placement,
        pad: copper.pads[p].index,
    }
}
