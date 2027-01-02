//! The board's copper: what connects to what, the ratsnest of connections still
//! to route, and the board design rules (spacing, unrouted nets, off-board).

mod join;
mod touches;

use std::collections::HashMap;

use crate::fast_hash::FastMap;

use uuid::Uuid;

use self::join::find;
use crate::board::{Board, BoardPlacement, CopperLayer, Footprint, Pad, PadShape, Track, Via};
use crate::board_edge::Cutout;
use crate::findings::{Fix, Rule};
use crate::geometry::{polygon_contains, segment_distance, Geometry, Pt};
use crate::model::{Drawing, PrimitiveKind, Size};
use crate::netlist::{ItemRef, Netlist};
use crate::poured::Fill;
use crate::rules::NetLimits;

pub(crate) use crate::board::layer_bit;
pub use crate::findings::Problem;

/// One pad of one placement, placed on the board.
#[derive(Clone, Debug)]
pub struct PadSite {
    pub placement: Uuid,
    pub part: Uuid,
    /// The pad's index in its footprint.
    pub index: usize,
    pub reference: String,
    pub number: i32,
    pub center: Pt,
    /// Corners of a rectangular pad, or `None` for a round one. Of a
    /// polygon pad, those of the box round it: its copper is `polygon`.
    pub corners: Option<[Pt; 4]>,
    /// The outline of a polygon pad's copper, else empty
    /// ([`PadSite::edges`] gives whichever outline it has).
    pub polygon: Vec<Pt>,
    /// The radius of the circle round its centre that its copper holds.
    pub radius: f64,
    /// Bitmask of the copper layers the pad is on.
    pub layers: u32,
    pub net: Option<usize>,
    /// Pad shape and size, for drawing and for Gerber apertures.
    pub shape: PadShape,
    pub size: Size,
    /// Placement rotation plus the pad's own rotation, radians.
    pub rotation: f64,
    pub drill: Option<f64>,
    /// A one-faced pad's copper is on the bottom.
    pub bottom: bool,
    /// A bare hole: no copper, no connections.
    pub unplated: bool,
    /// The gap other nets' copper keeps from it, in place of the nets' own
    /// ([`crate::footprint::Pad::clearance`]).
    pub clearance: Option<f64>,
    /// Where the hole is drilled (the pad's centre unless it is offset).
    pub hole: Pt,
    /// A slot's end centres on the board, for a slotted hole.
    pub slot: Option<(Pt, Pt)>,
    /// A round-cornered pad's corner radius.
    pub corner_radius: f64,
    /// How far the mask opening reaches past the copper; `None` for none.
    pub mask_grow: Option<f64>,
    /// How far the paste reaches past the copper; `None` for no paste.
    pub paste_grow: Option<f64>,
    /// Round notches cut out of its copper: centre on the board, radius.
    pub cuts: Vec<(Pt, f64)>,
}

impl PadSite {
    pub fn has_layer(&self, layer: CopperLayer) -> bool {
        self.layers & layer_bit(layer) != 0
    }

    pub fn disjoint_layers(&self, other: &PadSite) -> bool {
        self.layers & other.layers == 0
    }

    /// The straight edges round its copper, as their corners in order (a
    /// rounded pad's as if square); `None` for a round pad.
    pub fn edges(&self) -> Option<&[Pt]> {
        if self.polygon.is_empty() {
            self.corners.as_ref().map(|c| c.as_slice())
        } else {
            Some(&self.polygon)
        }
    }

    /// Whether `p` is in the pad, a rounded pad taken as square. Whether
    /// copper there joins it is [`Self::holds`].
    pub fn contains(&self, p: Pt) -> bool {
        if self.unplated {
            return self.hole_distance(p, p) <= 0.0;
        }
        match self.edges() {
            Some(corners) => polygon_contains(corners, p),
            None => p.distance(self.center) <= self.radius,
        }
    }

    /// Whether `p` is on the pad's copper as it is, its corners rounded:
    /// past a round corner is no part of it, and can be another net's.
    pub fn holds(&self, p: Pt) -> bool {
        self.contains(p) && self.exact_distance_to_segment(p, p) <= 1e-9
    }

    /// How far the segment `a`–`b` is from its hole's edge (negative inside
    /// it).
    pub(crate) fn hole_distance(&self, a: Pt, b: Pt) -> f64 {
        let half = self.drill.unwrap_or(0.0) / 2.0;
        match self.slot {
            Some((c, d)) => segment_distance(a, b, c, d) - half,
            None => Geometry::distance_to_segment(self.hole, a, b) - half,
        }
    }

    /// The least copper round its plated hole, a rounded pad taken as square;
    /// 0 where the hole reaches its edge, `None` with no plated hole.
    pub(crate) fn ring(&self) -> Option<f64> {
        let drill = self.drill.filter(|_| !self.unplated)?;
        let (a, b) = self.slot.unwrap_or((self.hole, self.hole));
        let ring = match self.edges() {
            Some(edges) if polygon_contains(edges, self.hole) => (0..edges.len())
                .map(|i| segment_distance(a, b, edges[i], edges[(i + 1) % edges.len()]))
                .fold(f64::MAX, f64::min),
            Some(_) => 0.0,
            None => self.radius - self.center.distance(a).max(self.center.distance(b)),
        };
        Some((ring - drill / 2.0).max(0.0))
    }

    /// Distance from the pad's edge to the segment `a`–`b` (0 if they touch).
    /// A bare hole's edge is the hole's.
    pub fn distance_to_segment(&self, a: Pt, b: Pt) -> f64 {
        if self.unplated {
            return self.hole_distance(a, b).max(0.0);
        }
        match self.edges() {
            Some(corners) => {
                if self.contains(a) || self.contains(b) {
                    return 0.0;
                }
                let mut best = f64::MAX;
                for i in 0..corners.len() {
                    let c = corners[i];
                    let d = corners[(i + 1) % corners.len()];
                    best = best.min(segment_distance(a, b, c, d));
                }
                best
            }
            None => (Geometry::distance_to_segment(self.center, a, b) - self.radius).max(0.0),
        }
    }

    /// How round the pad's corners are: a round-cornered pad's corner
    /// radius, half an oval's short side, else 0.
    pub fn rounding(&self) -> f64 {
        let half = self.size.0.min(self.size.1) / 2.0;
        match self.shape {
            _ if !self.polygon.is_empty() => 0.0,
            PadShape::RoundRect => self.corner_radius.clamp(0.0, half),
            PadShape::Oval => half,
            _ => 0.0,
        }
    }

    /// Its copper as corners in order (one for a round pad) and how far it
    /// reaches past them all round: its rounding.
    pub(crate) fn core(&self) -> (Vec<Pt>, f64) {
        let r = self.rounding();
        match self.edges() {
            None => (vec![self.center], self.radius),
            Some(&[a, b, c, d]) if r > 1e-9 && self.polygon.is_empty() => {
                let along = |from: Pt, to: Pt| {
                    let d = to - from;
                    d * (r / (d.x * d.x + d.y * d.y).sqrt().max(1e-12))
                };
                let (u, v) = (along(a, b), along(a, d));
                (vec![a + u + v, b - u + v, c - u - v, d + u - v], r)
            }
            Some(edges) => (edges.to_vec(), 0.0),
        }
    }

    /// Whether no face of the board has both this pad and `other`.
    pub(crate) fn disjoint_faces(&self, other: &PadSite) -> bool {
        let on = |pad: &PadSite, bottom: bool| pad.drill.is_some() || pad.bottom == bottom;
        ![false, true].iter().any(|&b| on(self, b) && on(other, b))
    }

    /// [`Self::distance_to_segment`] to the copper as it is, its corners
    /// rounded (an oval's ends, a round-cornered pad's corners), where
    /// that takes them as square: for the spacing check, which wants the
    /// true gap, and for what's joined. Routing keeps to the square corners, a little farther off.
    pub fn exact_distance_to_segment(&self, a: Pt, b: Pt) -> f64 {
        let r = self.rounding();
        let Some(corners) = self.corners.filter(|_| !self.unplated && r > 1e-9) else {
            return self.distance_to_segment(a, b);
        };
        // The pad is the rectangle `r` in from its edges, grown by `r`.
        let along = |from: Pt, to: Pt| {
            let d = to - from;
            let len = (d.x * d.x + d.y * d.y).sqrt().max(1e-12);
            Pt::new(d.x / len * r, d.y / len * r)
        };
        let (u, v) = (along(corners[0], corners[1]), along(corners[0], corners[3]));
        let inner = [
            corners[0] + u + v,
            corners[1] - u + v,
            corners[2] - u - v,
            corners[3] + u - v,
        ];
        if polygon_contains(&inner, a) || polygon_contains(&inner, b) {
            return 0.0;
        }
        let mut best = f64::MAX;
        for i in 0..4 {
            best = best.min(segment_distance(a, b, inner[i], inner[(i + 1) % 4]));
        }
        (best - r).max(0.0)
    }
}

/// A ratsnest line: a connection still to route, in board millimetres.
#[derive(Copy, Clone, Debug)]
pub struct RatsnestLine {
    pub from: Pt,
    pub to: Pt,
    pub net: usize,
    /// The pads it joins, as indices into [`BoardCopper::pads`].
    pub pads: (usize, usize),
}

#[derive(Clone)]
pub struct BoardCopper {
    pub pads: Vec<PadSite>,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    /// The net index of each via's own net ([`Via::net`]; nil when it has
    /// none or it isn't in the schematic).
    pub via_nets: Vec<Option<usize>>,
    /// The net index of each zone (nil if its net isn't in the schematic).
    pub zone_nets: Vec<Option<usize>>,
    /// Connected group of each pad, track and via (pads, then tracks, then vias).
    pub group: Vec<usize>,
    /// The board's keep-outs that keep tracks or vias out: obstacles to
    /// routing (see [`crate::copper_index::Item::Keepout`]).
    pub keepouts: Vec<crate::keepout::Keepout>,
    /// Whether a new via may be in a pad of its own net
    /// ([`crate::Board::vias_in_pads`]).
    pub vias_in_pads: bool,
}

impl BoardCopper {
    pub fn new(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> BoardCopper {
        Self::with_fills(drawing, footprints, None)
    }

    /// The board's copper, with its pours as filled (see [`crate::pour`])
    /// joining the copper each piece of fill touches; without fills, a
    /// pour joins its net's pads inside its outline.
    pub fn with_fills(
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
        fills: Option<&[Fill]>,
    ) -> BoardCopper {
        Self::with_netlist(drawing, footprints, fills, &Netlist::new(drawing))
    }

    /// [`BoardCopper::with_fills`] with the schematic's nets, `netlist`,
    /// already worked out (from `drawing`, or a drawing with the same
    /// schematic): a run that routes one board many times makes them once.
    pub fn with_netlist(
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
        fills: Option<&[Fill]>,
        netlist: &Netlist,
    ) -> BoardCopper {
        let mut copper = BoardCopper {
            pads: Vec::new(),
            tracks: Vec::new(),
            vias: Vec::new(),
            via_nets: Vec::new(),
            zone_nets: Vec::new(),
            group: Vec::new(),
            keepouts: Vec::new(),
            vias_in_pads: true,
        };
        let Some(index) = drawing.board_page_index() else {
            return copper;
        };
        let Some(board) = drawing.pages[index].board.as_ref() else {
            return copper;
        };
        copper.vias_in_pads = board.vias_in_pads;
        copper.keepouts = board
            .keepouts
            .iter()
            .filter(|k| k.is_area() && (k.tracks || k.vias))
            .cloned()
            .chain(
                board
                    .cutouts
                    .iter()
                    .filter(|c| c.is_area())
                    .map(Cutout::keepout),
            )
            .collect();

        copper.pads = pads_of(drawing, board, footprints, netlist);
        copper.tracks = board.tracks.clone();
        copper.vias = board.vias.clone();
        copper.via_nets = copper
            .vias
            .iter()
            .map(|via| {
                let name = via.net.as_deref()?;
                netlist.nets.iter().position(|n| n.name == name)
            })
            .collect();

        copper.group = join::groups(&mut copper, board, fills, netlist);
        copper
    }

    /// What touches what (see [`join::links`]): this copper is `board`'s,
    /// with its pours filled as `fills`.
    pub(crate) fn links(&self, board: &Board, fills: &[Fill]) -> (Vec<(usize, usize)>, usize) {
        join::links(self, board, fills)
    }

    /// The pads, tracks and vias (as group indices: pads, then tracks,
    /// then vias) on `layer` that a piece of fill touches: a pad or via
    /// whose centre, or a track with a corner, inside it, or whose copper
    /// reaches over its edge.
    pub(crate) fn touching(&self, piece: &[Vec<Pt>], layer: CopperLayer) -> Vec<usize> {
        self.touching_near(
            &FiledPiece::new(piece),
            layer,
            &ItemBoxes::of(self),
            &|_| true,
        )
    }

    /// [`BoardCopper::touching`] for one of many pieces, with the box round
    /// each piece of copper worked out already, and only of the copper `may`
    /// lets by: asked first, for most is another net's.
    fn touching_near(
        &self,
        filed: &FiledPiece<'_>,
        layer: CopperLayer,
        boxes: &ItemBoxes,
        may: &dyn Fn(usize) -> bool,
    ) -> Vec<usize> {
        let inside = |p: Pt| filed.contains(p);
        let area = filed.area;
        // Copper reaching over the piece's edge (a thermal spoke ending
        // on a pad's side, as KiCad fills them).
        let crosses = |near: Bounds, reach: &dyn Fn(Pt, Pt) -> bool| filed.crosses(&near, reach);
        let track_base = self.track_base();
        let via_base = track_base + self.tracks.len();
        let pads = self
            .pads
            .iter()
            .enumerate()
            .filter(|(i, pad)| {
                let near = boxes.pads[*i];
                near.intersects(&area)
                    && pad.has_layer(layer)
                    && may(*i)
                    && (inside(pad.center)
                        || (!pad.unplated
                            && crosses(near, &|a, b| pad.distance_to_segment(a, b) <= 0.0)))
            })
            .map(|(i, _)| i);
        let tracks = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(t, track)| {
                let near = boxes.tracks[*t];
                near.intersects(&area)
                    && track.layer == layer
                    && may(track_base + *t)
                    && (track.points.iter().any(|p| inside(*p))
                        || track.points.windows(2).any(|w| {
                            // Piece by piece: the box round a whole
                            // track can cover much of the board.
                            let half = track.width / 2.0;
                            crosses(Bounds::round([w[0], w[1]], half + RING_SLACK), &|a, b| {
                                segment_distance(w[0], w[1], a, b) <= half
                            })
                        }))
            })
            .map(|(t, _)| track_base + t);
        let vias = self
            .vias
            .iter()
            .enumerate()
            .filter(|(v, via)| {
                let near = boxes.vias[*v];
                near.intersects(&area)
                    && via.on(layer)
                    && may(via_base + *v)
                    && (inside(via.at)
                        || crosses(near, &|a, b| {
                            Geometry::distance_to_segment(via.at, a, b) <= via.diameter / 2.0
                        }))
            })
            .map(|(v, _)| via_base + v);
        pads.chain(tracks).chain(vias).collect()
    }

    /// Whether a new via of `net`, `radius` round at `at`, isn't to go there
    /// for a pad: one it would touch, where vias aren't to go in pads
    /// ([`BoardCopper::vias_in_pads`]), or one of its own net that it isn't
    /// in and is nearer than `pad_gap` ([`crate::tuning::Topo`]).
    pub fn bars_via(&self, net: Option<usize>, at: Pt, radius: f64) -> bool {
        self.bars_via_by(crate::tuning::current().topo.pad_gap, net, at, radius)
    }

    /// [`Self::bars_via`] with the gap from its own net's pads given.
    pub(crate) fn bars_via_by(&self, gap: f64, net: Option<usize>, at: Pt, radius: f64) -> bool {
        self.pads.iter().filter(|pad| !pad.unplated).any(|pad| {
            let gap = if net.is_some() && pad.net == net {
                gap
            } else {
                0.0
            };
            let may_be_in = self.vias_in_pads && (gap <= 0.0 || pad.contains(at));
            !may_be_in && pad.distance_to_segment(at, at) - radius < gap - 1e-6
        })
    }

    /// Whether a via `radius` round at `at` touches a pad.
    pub fn via_in_pad(&self, at: Pt, radius: f64) -> bool {
        self.pads
            .iter()
            .any(|pad| !pad.unplated && pad.distance_to_segment(at, at) < radius - 1e-6)
    }

    pub fn track_base(&self) -> usize {
        self.pads.len()
    }

    /// Whether track `t` is short enough to be a route's narrow end, and
    /// starts or ends on a pad of its own copper.
    fn is_pad_end(&self, t: usize) -> bool {
        let track = &self.tracks[t];
        let length: f64 = track.points.windows(2).map(|w| w[0].distance(w[1])).sum();
        let group = self.group[self.track_base() + t];
        length <= crate::tuning::current().narrow.reach + 1e-6
            && self.pads.iter().enumerate().any(|(p, pad)| {
                let mut ends = track.points.first().into_iter().chain(track.points.last());
                self.group[p] == group
                    && pad.has_layer(track.layer)
                    && ends.any(|end| pad.contains(*end))
            })
    }

    pub fn net_of_track(&self, t: usize) -> Option<usize> {
        self.net_of_group()
            .get(&self.group[self.track_base() + t])
            .copied()
    }

    pub fn net_of_via(&self, v: usize) -> Option<usize> {
        self.net_of_group()
            .get(&self.group[self.track_base() + self.tracks.len() + v])
            .copied()
    }

    /// The net of each connected group, from the pads in it.
    pub fn net_of_group(&self) -> FastMap<usize, usize> {
        let mut map = FastMap::default();
        for (i, pad) in self.pads.iter().enumerate() {
            if let Some(net) = pad.net {
                map.insert(self.group[i], net);
            }
        }
        // A group no pad reaches takes a via's own net (a stitching via).
        let base = self.track_base() + self.tracks.len();
        for (v, net) in self.via_nets.iter().enumerate() {
            if let Some(net) = net {
                map.entry(self.group[base + v]).or_insert(*net);
            }
        }
        map
    }

    /// Pairs of pads on the same net that still need joining, shortest first, as
    /// few as will connect each net (a spanning tree over the groups).
    pub fn unrouted(&self) -> Vec<RatsnestLine> {
        self.unrouted_of(None)
    }

    /// [`Self::unrouted`] for the nets in `only` (every net with `None`).
    pub(crate) fn unrouted_of(
        &self,
        only: Option<&std::collections::HashSet<usize>>,
    ) -> Vec<RatsnestLine> {
        let n = self.group.len();
        let mut parent: Vec<usize> = (0..n).collect();
        let mut result: Vec<RatsnestLine> = Vec::new();

        // Net by net, in order. Each net joins its own groups: a ratsnest
        // line isn't copper, so where copper shorts two nets (a group with
        // pads of both), one net's lines mustn't join the other's groups.
        let mut by_net: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for (i, pad) in self.pads.iter().enumerate() {
            if let Some(net) = pad.net.filter(|n| only.is_none_or(|o| o.contains(n))) {
                by_net.entry(net).or_default().push(i);
            }
        }
        for (net, members) in by_net {
            if members.len() < 2 {
                continue;
            }
            for &a in &members {
                parent[self.group[a]] = self.group[a];
            }
            let mut edges: Vec<(f64, usize, usize)> = Vec::new();
            for (x, &a) in members.iter().enumerate() {
                for &b in &members[x + 1..] {
                    if self.group[a] != self.group[b] {
                        edges.push((self.pads[a].center.distance(self.pads[b].center), a, b));
                    }
                }
            }
            edges.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
            for (_, a, b) in edges {
                let ra = find(&mut parent, self.group[a]);
                let rb = find(&mut parent, self.group[b]);
                if ra == rb {
                    continue;
                }
                parent[ra] = rb;
                result.push(RatsnestLine {
                    from: self.pads[a].center,
                    to: self.pads[b].center,
                    net,
                    pads: (a, b),
                });
            }
        }
        result
    }

    /// Board rules: spacing between copper of different nets (each net's own
    /// clearance, from `limits`), tracks narrower than their net's width or the
    /// fab's minimum, connections still to route, and parts or tracks off the
    /// board.
    pub fn problems(
        &self,
        board: &Board,
        limits: &NetLimits,
        net_name: impl Fn(usize) -> String,
    ) -> Vec<Problem> {
        let mut found: Vec<Problem> = Vec::new();
        let nets = self.net_of_group();
        let mm = |v: f64| format!("{v:.2}");
        let pad_name = |i: usize| format!("{} pad {}", self.pads[i].reference, self.pads[i].number);
        let net_at = |i: usize| nets.get(&self.group[i]).copied();

        for (t, track) in self.tracks.iter().enumerate() {
            let net = net_at(self.track_base() + t);
            let wanted = limits.width(net).unwrap_or(0.0);
            let on_net = net
                .map(|n| format!(" on {}", net_name(n)))
                .unwrap_or_default();
            if track.width < limits.fab.track - 0.001 {
                found.push(Problem {
                    tracks: vec![track.id],
                    error: true,
                    message: format!(
                        "A {} track{on_net} is {} mm wide, under the fab's {} mm",
                        track.layer.title().to_lowercase(),
                        mm(track.width),
                        mm(limits.fab.track),
                    ),
                    at: track.points.first().copied().unwrap_or(Pt::ORIGIN),
                    rule: Rule::NarrowForFab,
                    fix: Some(Fix::WidenTrack {
                        track: track.id,
                        width: limits.fab.track.max(wanted),
                    }),
                    key: Rule::NarrowForFab.key(track.id),
                });
            } else if let Some(narrow) = limits
                .narrow_ends(net)
                .filter(|_| track.width < wanted - 0.001)
                .filter(|narrow| track.width >= narrow.width - 0.001 && self.is_pad_end(t))
            {
                // A narrow end its net may have: only worth saying where
                // nothing says how much it carries.
                if !narrow.sure {
                    found.push(Problem {
                        tracks: vec![track.id],
                        error: false,
                        message: format!(
                            "A {} track{on_net} narrows to {} mm at its pad; set the net's current to check that's enough",
                            track.layer.title().to_lowercase(),
                            mm(track.width),
                        ),
                        at: track.points.first().copied().unwrap_or(Pt::ORIGIN),
                        rule: Rule::NarrowForNet,
                        fix: None,
                        key: Rule::NarrowForNet.key(track.id),
                    });
                }
            } else if track.width < wanted - 0.001 {
                found.push(Problem {
                    tracks: vec![track.id],
                    error: false,
                    message: format!(
                        "A {} track{on_net} is {} mm wide; the net's rules want {} mm",
                        track.layer.title().to_lowercase(),
                        mm(track.width),
                        mm(wanted),
                    ),
                    at: track.points.first().copied().unwrap_or(Pt::ORIGIN),
                    rule: Rule::NarrowForNet,
                    fix: Some(Fix::WidenTrack {
                        track: track.id,
                        width: wanted,
                    }),
                    key: Rule::NarrowForNet.key(track.id),
                });
            }
        }

        // Copper of different nets too close, found with the copper index.
        found.extend(crate::copper_index::spacing::too_close(self, limits));

        for line in self.unrouted() {
            found.push(Problem {
                tracks: Vec::new(),
                error: false,
                message: format!("Net {} still needs a connection routed", net_name(line.net)),
                at: Pt::new(
                    (line.from.x + line.to.x) / 2.0,
                    (line.from.y + line.to.y) / 2.0,
                ),
                rule: Rule::Unrouted,
                fix: Some(Fix::Route {
                    placement: self.pads[line.pads.0].placement,
                    pad: self.pads[line.pads.0].index,
                    at: line.from,
                }),
                key: Rule::Unrouted.key(format!(
                    "{}:{}",
                    pad_name(line.pads.0),
                    pad_name(line.pads.1)
                )),
            });
        }

        let outline = board.area();
        let mut off_board: Vec<Uuid> = Vec::new();
        for pad in &self.pads {
            if !outline.contains(pad.center) && !off_board.contains(&pad.placement) {
                off_board.push(pad.placement);
                found.push(Problem {
                    tracks: Vec::new(),
                    error: false,
                    message: format!("{} is not on the board", pad.reference),
                    at: pad.center,
                    rule: Rule::OffBoard,
                    fix: None,
                    key: Rule::OffBoard.key(pad.placement),
                });
            }
        }
        for via in &self.vias {
            if outline.in_hole(via.at) {
                found.push(Problem {
                    tracks: Vec::new(),
                    error: true,
                    message: "A via is in a hole cut in the board".into(),
                    at: via.at,
                    rule: Rule::TrackOffBoard,
                    fix: None,
                    key: Rule::TrackOffBoard.key(via.id),
                });
            }
        }
        for track in &self.tracks {
            if let Some(p) = outline.leaves(&track.points) {
                found.push(Problem {
                    tracks: vec![track.id],
                    error: true,
                    message: format!(
                        "A {} track runs off the board",
                        track.layer.title().to_lowercase()
                    ),
                    at: p,
                    rule: Rule::TrackOffBoard,
                    fix: None,
                    key: Rule::TrackOffBoard.key(track.id),
                });
            }
        }

        found
    }
}

impl Board {
    /// Design Check's problems with the board's vias: a blind or buried
    /// one between layers it doesn't have.
    pub fn via_problems(&self) -> Vec<Problem> {
        self.vias
            .iter()
            .filter(|via| !via.fits(self.layer_count))
            .map(|via| Problem {
                tracks: Vec::new(),
                error: true,
                message: format!(
                    "A via joins layers this {}-layer board doesn't have",
                    self.layer_count
                ),
                at: via.at,
                rule: Rule::ViaSpan,
                fix: None,
                key: Rule::ViaSpan.key(via.id),
            })
            .collect()
    }
}

fn pad_site(
    placement: &BoardPlacement,
    group: Uuid,
    (index, pad): (usize, &Pad),
    board: &Board,
    references: &HashMap<Uuid, String>,
    net_of_pin: &HashMap<Uuid, HashMap<i32, usize>>,
) -> PadSite {
    let center = placement.world(pad.center);
    let polygon: Vec<Pt> = if pad.polygon.is_empty() {
        Vec::new()
    } else {
        let outline = pad.outline(0);
        outline.into_iter().map(|p| placement.world(p)).collect()
    };
    let round = pad.shape == PadShape::Circle && polygon.is_empty();
    let corners = if round {
        None
    } else {
        let on_board = |c: Pt| placement.world(pad.center + c.rotated(pad.rotation, Pt::ORIGIN));
        Some(pad.rect_corners().map(on_board))
    };
    let layers = if pad.unplated {
        0
    } else if pad.drill.is_none() {
        layer_bit(if pad.on_bottom(placement) {
            CopperLayer::Bottom
        } else {
            CopperLayer::Top
        })
    } else {
        board
            .layers()
            .iter()
            .fold(0u32, |mask, layer| mask | layer_bit(*layer))
    };
    let net = if pad.number == 0 || pad.unplated {
        None
    } else {
        net_of_pin
            .get(&group)
            .and_then(|pins| pins.get(&pad.number))
            .copied()
    };
    PadSite {
        placement: placement.id,
        part: placement.part,
        index,
        reference: references.get(&group).cloned().unwrap_or_default(),
        number: pad.number,
        center,
        corners,
        polygon,
        radius: pad.inner_radius(),
        layers,
        net,
        shape: pad.shape,
        size: pad.size,
        rotation: placement.rotation + pad.rotation,
        drill: pad.drill,
        bottom: pad.drill.is_none() && pad.on_bottom(placement),
        unplated: pad.unplated,
        clearance: pad.clearance,
        hole: placement.world(pad.hole_center()),
        slot: pad
            .slot_ends()
            .map(|(a, b)| (placement.world(a), placement.world(b))),
        corner_radius: pad.corner_radius(),
        mask_grow: pad.mask_grow(),
        paste_grow: pad.paste_grow(),
        cuts: pad
            .cuts
            .iter()
            .map(|cut| (placement.world(pad.center + cut.at), cut.radius))
            .collect(),
    }
}

/// Every pad of the footprints placed on `board`, with its net.
fn pads_of(
    drawing: &Drawing,
    board: &Board,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
) -> Vec<PadSite> {
    let mut net_of_pin: HashMap<Uuid, HashMap<i32, usize>> = HashMap::new();
    let mut references: HashMap<Uuid, String> = HashMap::new();
    let mut part_group: HashMap<Uuid, Uuid> = HashMap::new();
    for part in drawing.board_parts() {
        let group = crate::units::group_id(part);
        part_group.insert(part.id, group);
        references.insert(
            group,
            part.info
                .as_ref()
                .map(|i| i.reference())
                .unwrap_or_else(|| "?".to_string()),
        );
        for (i, item) in part.items.iter().enumerate() {
            if item.kind != PrimitiveKind::Pin {
                continue;
            }
            if let Some(net) = netlist.net_of.get(&ItemRef {
                part: part.id,
                item: i,
            }) {
                net_of_pin
                    .entry(group)
                    .or_default()
                    .insert(item.number, *net);
            }
        }
    }

    let mut pads = Vec::new();
    for placement in &board.placements {
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        let group = placement
            .group
            .or_else(|| part_group.get(&placement.part).copied())
            .unwrap_or(placement.part);
        for (index, pad) in footprint.pads.iter().enumerate() {
            pads.push(pad_site(
                placement,
                group,
                (index, pad),
                board,
                &references,
                &net_of_pin,
            ));
        }
    }
    pads
}

impl BoardCopper {
    /// Whether items `a` and `b` (pads, then tracks, then vias, as in
    /// [`BoardCopper::group`]) touch: an end or corner on the other, or
    /// copper overlapping, on a layer they share. Pours aside, the joins
    /// that make the groups, without asking about nets.
    pub(crate) fn touch(&self, a: usize, b: usize) -> bool {
        enum Item<'a> {
            Pad(&'a PadSite),
            Track(&'a Track),
            Via(&'a Via),
        }
        let item = |i: usize| {
            let (pads, tracks) = (self.pads.len(), self.tracks.len());
            if i < pads {
                Item::Pad(&self.pads[i])
            } else if i < pads + tracks {
                Item::Track(&self.tracks[i - pads])
            } else {
                Item::Via(&self.vias[i - pads - tracks])
            }
        };
        let pad_track = |pad: &PadSite, track: &Track| {
            pad.has_layer(track.layer)
                && track_box(track).intersects(&pad_box(pad))
                && (track.points.iter().any(|pt| pad.holds(*pt))
                    || (!pad.unplated
                        && track.points.windows(2).any(|w| {
                            pad.exact_distance_to_segment(w[0], w[1]) <= track.width / 2.0
                        })))
        };
        let track_via = |track: &Track, via: &Via| {
            let reach = (via.diameter + track.width) / 2.0;
            via.on(track.layer)
                && (track.points.iter().any(|pt| pt.distance(via.at) <= reach)
                    || track
                        .points
                        .windows(2)
                        .any(|w| Geometry::distance_to_segment(via.at, w[0], w[1]) <= reach))
        };
        let pad_via = |pad: &PadSite, via: &Via| {
            pad.layers & via.layers() != 0
                && (pad.holds(via.at)
                    || !pad.unplated
                        && pad.exact_distance_to_segment(via.at, via.at) <= via.diameter / 2.0)
        };
        match (item(a), item(b)) {
            (Item::Pad(x), Item::Pad(y)) => joined_inside(x, y) || pads_overlap(x, y),
            (Item::Pad(p), Item::Track(t)) | (Item::Track(t), Item::Pad(p)) => pad_track(p, t),
            (Item::Pad(p), Item::Via(v)) | (Item::Via(v), Item::Pad(p)) => pad_via(p, v),
            (Item::Track(t), Item::Via(v)) | (Item::Via(v), Item::Track(t)) => track_via(t, v),
            (Item::Track(x), Item::Track(y)) => {
                x.layer == y.layer
                    && track_box(x).intersects(&track_box(y))
                    && (x.points.iter().any(|pt| Netlist::is_on(*pt, &y.points))
                        || y.points.iter().any(|pt| Netlist::is_on(*pt, &x.points))
                        || tracks_overlap(x, y))
            }
            (Item::Via(x), Item::Via(y)) => {
                x.layers() & y.layers() != 0
                    && x.at.distance(y.at) <= (x.diameter + y.diameter) / 2.0
            }
        }
    }
}

/// Whether the part joins two of its pads inside itself: same footprint,
/// same pin number. Surface pads on opposite faces are not joined (a
/// reversible footprint's two copies of a pin): the part sits on one face
/// only, so the board's copper has to join them.
fn joined_inside(a: &PadSite, b: &PadSite) -> bool {
    let opposite_faces = a.drill.is_none() && b.drill.is_none() && a.bottom != b.bottom;
    a.placement == b.placement && a.number == b.number && a.number != 0 && !opposite_faces
}

/// An axis-aligned box round a piece of copper, to skip pairs far apart.
#[derive(Copy, Clone, Default)]
struct Bounds {
    min: Pt,
    max: Pt,
}

/// A box round everything.
const ALL: Bounds = Bounds {
    min: Pt::new(f64::MIN, f64::MIN),
    max: Pt::new(f64::MAX, f64::MAX),
};

/// How far a contour's box is grown before a point outside it is taken to
/// be outside the contour, millimetres: far more than the rounding in the
/// even-odd test, so the answer is the test's own.
const RING_SLACK: f64 = 1e-6;
/// The side of the squares a piece's edges are filed in, millimetres.
const EDGE_CELL: f64 = 1.0;

/// A piece of fill made quick to ask about, for [`BoardCopper::touching`]:
/// each contour's box, and its edges filed by the squares they're in. A
/// ground pour's piece can cover the board with a hole for every pad, so
/// asking of every contour and edge each time was most of the asking.
///
/// The edges are filed once they're asked of: most small pieces have
/// nothing near enough.
struct FiledPiece<'a> {
    piece: &'a [Vec<Pt>],
    /// The box round it all.
    area: Bounds,
    boxes: Vec<Bounds>,
    filed: std::cell::OnceCell<FiledEdges>,
}

/// A piece's edges, and which of them are in each square.
struct FiledEdges {
    edges: Vec<(Pt, Pt)>,
    squares: FastMap<(i64, i64), Vec<usize>>,
}

/// The box round each of a board's pads, tracks and vias.
struct ItemBoxes {
    pads: Vec<Bounds>,
    tracks: Vec<Bounds>,
    vias: Vec<Bounds>,
}

impl ItemBoxes {
    fn of(copper: &BoardCopper) -> Self {
        Self {
            pads: copper.pads.iter().map(pad_box).collect(),
            tracks: copper.tracks.iter().map(track_box).collect(),
            vias: copper.vias.iter().map(via_box).collect(),
        }
    }
}

impl FiledEdges {
    fn of(piece: &[Vec<Pt>]) -> Self {
        let edges: Vec<(Pt, Pt)> = piece
            .iter()
            .flat_map(|c| (0..c.len()).map(move |i| (c[i], c[(i + 1) % c.len()])))
            .collect();
        let mut squares: FastMap<(i64, i64), Vec<usize>> = FastMap::default();
        for (i, &(a, b)) in edges.iter().enumerate() {
            for square in squares_of(&Bounds::round([a, b], 0.0)) {
                squares.entry(square).or_default().push(i);
            }
        }
        Self { edges, squares }
    }
}

impl<'a> FiledPiece<'a> {
    fn new(piece: &'a [Vec<Pt>]) -> Self {
        let boxes = piece
            .iter()
            .map(|c| Bounds::round(c.iter().copied(), RING_SLACK))
            .collect();
        Self {
            piece,
            area: Bounds::round(piece.iter().flatten().copied(), 0.0),
            boxes,
            filed: std::cell::OnceCell::new(),
        }
    }

    fn filed(&self) -> &FiledEdges {
        self.filed.get_or_init(|| FiledEdges::of(self.piece))
    }

    /// [`crate::outlines::piece_contains`], skipping the contours whose box
    /// doesn't hold `p`.
    fn contains(&self, p: Pt) -> bool {
        let holds =
            |i: usize| self.boxes[i].holds(p) && crate::outlines::ring_holds(&self.piece[i], p);
        !self.piece.is_empty() && holds(0) && !(1..self.piece.len()).any(holds)
    }

    /// Whether `reach` says yes of an edge whose box meets `near`.
    fn crosses(&self, near: &Bounds, reach: &dyn Fn(Pt, Pt) -> bool) -> bool {
        let FiledEdges { edges, squares } = self.filed();
        squares_of(near).any(|square| {
            squares.get(&square).is_some_and(|here| {
                here.iter().any(|&i| {
                    let (a, b) = edges[i];
                    Bounds::round([a, b], 0.0).intersects(near) && reach(a, b)
                })
            })
        })
    }
}

/// The squares of [`EDGE_CELL`] that `b` covers.
fn squares_of(b: &Bounds) -> impl Iterator<Item = (i64, i64)> {
    let at = |v: f64| (v / EDGE_CELL).floor() as i64;
    let (x0, x1, y0, y1) = (at(b.min.x), at(b.max.x), at(b.min.y), at(b.max.y));
    (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
}

impl Bounds {
    fn round(points: impl IntoIterator<Item = Pt>, grow: f64) -> Bounds {
        let mut b = Bounds {
            min: Pt::new(f64::MAX, f64::MAX),
            max: Pt::new(f64::MIN, f64::MIN),
        };
        for p in points {
            b.min = Pt::new(b.min.x.min(p.x), b.min.y.min(p.y));
            b.max = Pt::new(b.max.x.max(p.x), b.max.y.max(p.y));
        }
        b.min = Pt::new(b.min.x - grow, b.min.y - grow);
        b.max = Pt::new(b.max.x + grow, b.max.y + grow);
        b
    }

    fn grown(&self, by: f64) -> Bounds {
        let by = Pt::new(by, by);
        Bounds {
            min: self.min - by,
            max: self.max + by,
        }
    }

    fn holds(&self, p: Pt) -> bool {
        self.min.x <= p.x && p.x <= self.max.x && self.min.y <= p.y && p.y <= self.max.y
    }

    fn intersects(&self, o: &Bounds) -> bool {
        self.min.x <= o.max.x
            && o.min.x <= self.max.x
            && self.min.y <= o.max.y
            && o.min.y <= self.max.y
    }
}

fn track_box(track: &Track) -> Bounds {
    Bounds::round(track.points.iter().copied(), track.width / 2.0)
}

fn pad_box(pad: &PadSite) -> Bounds {
    match &pad.corners {
        Some(corners) if !pad.unplated => Bounds::round(corners.iter().copied(), 0.0),
        _ => Bounds::round(
            [pad.center, pad.hole],
            pad.radius.max(pad.drill.unwrap_or(0.0) / 2.0) + pad.size.0.max(pad.size.1),
        ),
    }
}

fn via_box(via: &Via) -> Bounds {
    Bounds::round([via.at], via.diameter / 2.0)
}

/// Whether two tracks' copper overlaps: a segment of one within the two
/// half-widths of a segment of the other.
pub(crate) fn tracks_overlap(a: &Track, b: &Track) -> bool {
    let reach = (a.width + b.width) / 2.0;
    a.points.windows(2).any(|s| {
        b.points
            .windows(2)
            .any(|t| segment_distance(s[0], s[1], t[0], t[1]) <= reach)
    })
}

/// Whether two plated pads on a layer in common overlap.
fn pads_overlap(a: &PadSite, b: &PadSite) -> bool {
    if a.unplated || b.unplated || a.disjoint_layers(b) {
        return false;
    }
    if a.contains(b.center) || b.contains(a.center) {
        return true;
    }
    match a.edges() {
        Some(corners) => {
            let n = corners.len();
            (0..n).any(|i| b.distance_to_segment(corners[i], corners[(i + 1) % n]) <= 0.0)
        }
        None => b.distance_to_segment(a.center, a.center) <= a.radius,
    }
}

/// Whether two pieces of fill (each an outline then its holes) touch or
/// overlap: a corner of one in the other, or edges crossing.
fn pieces_touch(a: &FiledPiece<'_>, b: &FiledPiece<'_>) -> bool {
    let crossing = a.filed().edges.iter().any(|&(p, q)| {
        let near = Bounds::round([p, q], 1e-6);
        near.intersects(&b.area) && b.crosses(&near, &|r, t| segment_distance(p, q, r, t) <= 1e-6)
    });
    // With no edges meeting, all of one's outline is in the other, or none.
    let corner_in = |x: &FiledPiece<'_>, y: &FiledPiece<'_>| {
        let corner = x.piece.first().and_then(|c| c.first());
        corner.is_some_and(|p| y.contains(*p))
    };
    crossing || corner_in(a, b) || corner_in(b, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plated_holes_ring_is_its_narrowest() {
        use crate::test_copper::{hole, pad};
        let near = |pad: &PadSite, ring: f64| (pad.ring().unwrap() - ring).abs() < 1e-9;
        let mut round = pad("J1", 0.0, 0.0, 0);
        assert_eq!(
            (round.ring(), hole("H1", 0.0, 0.0, 1.0).ring()),
            (None, None)
        );
        round.drill = Some(0.6);
        assert!(near(&round, 0.2));
        round.hole = Pt::new(0.15, 0.0);
        assert!(near(&round, 0.05));
        // A hole out past its edge has none.
        round.hole = Pt::new(0.4, 0.0);
        assert!(near(&round, 0.0));
        let mut oblong = PadSite {
            corners: Some(
                [(-1.0, -0.5), (1.0, -0.5), (1.0, 0.5), (-1.0, 0.5)].map(|(x, y)| Pt::new(x, y)),
            ),
            drill: Some(0.6),
            ..pad("J2", 0.0, 0.0, 0)
        };
        assert!(near(&oblong, 0.2));
        oblong.slot = Some((Pt::new(-0.6, 0.0), Pt::new(0.6, 0.0)));
        assert!(near(&oblong, 0.1));
    }

    #[test]
    fn a_short_doesnt_hide_another_nets_connection() {
        // Two groups of copper, each shorting a pad of net 0 to one of net
        // 1. Each net still wants its own line between the two groups:
        // net 0's line isn't copper, so it doesn't join them for net 1.
        // (Sharing the joins between nets dropped one line, and which
        // depended on the order a HashMap gave the nets.)
        use crate::test_copper::pad;
        let copper = BoardCopper {
            pads: vec![
                pad("A", 0.0, 0.0, 0),
                pad("B", 10.0, 0.0, 0),
                pad("C", 0.0, 2.0, 1),
                pad("D", 10.0, 2.0, 1),
            ],
            tracks: Vec::new(),
            vias: Vec::new(),
            via_nets: Vec::new(),
            zone_nets: Vec::new(),
            group: vec![0, 1, 0, 1],
            keepouts: Vec::new(),
            vias_in_pads: true,
        };
        let lines = copper.unrouted();
        let found: Vec<(usize, (usize, usize))> = lines.iter().map(|l| (l.net, l.pads)).collect();
        assert_eq!(found, [(0, (0, 1)), (1, (2, 3))]);
    }

    #[test]
    fn same_numbered_pads_join_unless_surface_pads_on_opposite_faces() {
        let front = crate::test_copper::pad("SW1", 0.0, 0.0, 0);
        let back = PadSite {
            bottom: true,
            layers: layer_bit(CopperLayer::Bottom),
            ..crate::test_copper::pad("SW1", 6.0, 0.0, 0)
        };
        let twin = crate::test_copper::pad("SW1", 0.0, 4.0, 0);
        assert!(joined_inside(&front, &twin));
        assert!(!joined_inside(&front, &back));
        // Through-hole pads go through both faces: still joined.
        let hole_a = PadSite {
            drill: Some(1.0),
            ..front.clone()
        };
        let hole_b = PadSite {
            drill: Some(1.0),
            ..back.clone()
        };
        assert!(joined_inside(&hole_a, &hole_b));
        let other = PadSite { number: 2, ..twin };
        assert!(!joined_inside(&front, &other));
    }

    #[test]
    fn round_pad_contains_and_distance() {
        let pad = PadSite {
            placement: Uuid::nil(),
            part: Uuid::nil(),
            index: 0,
            reference: "R1".into(),
            number: 1,
            center: Pt::new(0.0, 0.0),
            corners: None,
            polygon: Vec::new(),
            radius: 1.0,
            layers: layer_bit(CopperLayer::Top),
            net: Some(0),
            shape: PadShape::Circle,
            size: Size::new(2.0, 2.0),
            rotation: 0.0,
            drill: None,
            bottom: false,
            unplated: false,
            clearance: None,
            hole: Pt::new(0.0, 0.0),
            slot: None,
            corner_radius: 0.25,
            mask_grow: Some(0.05),
            paste_grow: Some(0.0),
            cuts: Vec::new(),
        };
        assert!(pad.contains(Pt::new(0.5, 0.0)));
        assert!(!pad.contains(Pt::new(2.0, 0.0)));
        // A segment 3 mm away from the centre is 2 mm from the edge.
        let d = pad.distance_to_segment(Pt::new(3.0, -5.0), Pt::new(3.0, 5.0));
        assert!((d - 2.0).abs() < 1e-9);
    }
}
