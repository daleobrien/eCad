//! The board's copper: what connects to what, the ratsnest of connections still
//! to route, and the board design rules (spacing, unrouted nets, off-board).

use std::collections::HashMap;

use uuid::Uuid;

use crate::board::{Board, BoardPlacement, CopperLayer, Footprint, Pad, PadShape, Track, Via};
use crate::checks::{Fix, Rule};
use crate::geometry::{Geometry, Pt};
use crate::model::{Drawing, PrimitiveKind, Size};
use crate::netlist::{ItemRef, Netlist};
use crate::rules::NetLimits;

fn layer_bit(layer: CopperLayer) -> u32 {
    1 << layer.depth()
}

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
    /// Corners of a rectangular pad, or `None` for a round one.
    pub corners: Option<[Pt; 4]>,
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
}

impl PadSite {
    pub fn has_layer(&self, layer: CopperLayer) -> bool {
        self.layers & layer_bit(layer) != 0
    }

    pub fn disjoint_layers(&self, other: &PadSite) -> bool {
        self.layers & other.layers == 0
    }

    pub fn contains(&self, p: Pt) -> bool {
        match &self.corners {
            Some(corners) => polygon_contains(corners, p),
            None => p.distance(self.center) <= self.radius,
        }
    }

    /// Distance from the pad's edge to the segment `a`–`b` (0 if they touch).
    pub fn distance_to_segment(&self, a: Pt, b: Pt) -> f64 {
        match &self.corners {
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
}

/// A board design-rule problem.
#[derive(Clone, Debug)]
pub struct Problem {
    pub error: bool,
    pub message: String,
    pub at: Pt,
    /// The rule it breaks.
    pub rule: Rule,
    /// An obvious fix, if there is one.
    pub fix: Option<Fix>,
    /// Names the problem for waiving it (see [`crate::checks`]).
    pub key: String,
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

pub struct BoardCopper {
    pub pads: Vec<PadSite>,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    /// The net index of each zone (nil if its net isn't in the schematic).
    pub zone_nets: Vec<Option<usize>>,
    /// Connected group of each pad, track and via (pads, then tracks, then vias).
    pub group: Vec<usize>,
}

impl BoardCopper {
    pub fn new(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> BoardCopper {
        let mut copper = BoardCopper {
            pads: Vec::new(),
            tracks: Vec::new(),
            vias: Vec::new(),
            zone_nets: Vec::new(),
            group: Vec::new(),
        };
        let Some(index) = drawing.board_page_index() else {
            return copper;
        };
        let Some(board) = drawing.pages[index].board.as_ref() else {
            return copper;
        };

        let netlist = Netlist::new(drawing);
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

        for placement in &board.placements {
            let Some(footprint) = footprints.get(&placement.footprint) else {
                continue;
            };
            let group = placement
                .group
                .or_else(|| part_group.get(&placement.part).copied())
                .unwrap_or(placement.part);
            for (index, pad) in footprint.pads.iter().enumerate() {
                copper.pads.push(pad_site(
                    placement,
                    group,
                    (index, pad),
                    board,
                    &references,
                    &net_of_pin,
                ));
            }
        }
        copper.tracks = board.tracks.clone();
        copper.vias = board.vias.clone();

        let pad_count = copper.pads.len();
        let track_count = copper.tracks.len();
        let via_count = copper.vias.len();
        let track_base = pad_count;
        let via_base = pad_count + track_count;

        let mut parent: Vec<usize> = (0..(pad_count + track_count + via_count)).collect();

        for (t, track) in copper.tracks.iter().enumerate() {
            for (p, pad) in copper.pads.iter().enumerate() {
                if pad.has_layer(track.layer) && track.points.iter().any(|pt| pad.contains(*pt)) {
                    join(&mut parent, track_base + t, p);
                }
            }
            for (u, other) in copper.tracks.iter().enumerate().skip(t + 1) {
                if other.layer != track.layer {
                    continue;
                }
                let touches = track
                    .points
                    .iter()
                    .any(|pt| Netlist::is_on(*pt, &other.points))
                    || other
                        .points
                        .iter()
                        .any(|pt| Netlist::is_on(*pt, &track.points));
                if touches {
                    join(&mut parent, track_base + t, track_base + u);
                }
            }
            for (v, via) in copper.vias.iter().enumerate() {
                if track
                    .points
                    .iter()
                    .any(|pt| pt.distance(via.at) <= via.diameter / 2.0)
                {
                    join(&mut parent, track_base + t, via_base + v);
                }
            }
        }
        for (v, via) in copper.vias.iter().enumerate() {
            for (p, pad) in copper.pads.iter().enumerate() {
                if pad.contains(via.at) {
                    join(&mut parent, via_base + v, p);
                }
            }
        }
        // Pads of one footprint with the same number are joined inside it.
        for a in 0..copper.pads.len() {
            for b in (a + 1)..copper.pads.len() {
                let pa = &copper.pads[a];
                let pb = &copper.pads[b];
                if pa.placement == pb.placement && pa.number == pb.number && pa.number != 0 {
                    join(&mut parent, a, b);
                }
            }
        }
        // A fill joins the pads of its net that sit on the board on its layer.
        for zone in &board.zones {
            let net = netlist.nets.iter().position(|n| n.name == zone.net);
            copper.zone_nets.push(net);
            let Some(net) = net else {
                continue;
            };
            let members: Vec<usize> = copper
                .pads
                .iter()
                .enumerate()
                .filter(|(_, pad)| {
                    pad.net == Some(net)
                        && pad.has_layer(zone.layer)
                        && polygon_contains(&board.outline, pad.center)
                })
                .map(|(i, _)| i)
                .collect();
            if let Some((&first, rest)) = members.split_first() {
                for &m in rest {
                    join(&mut parent, first, m);
                }
            }
        }
        copper.group = (0..parent.len()).map(|i| find(&mut parent, i)).collect();
        copper
    }

    pub fn track_base(&self) -> usize {
        self.pads.len()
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
    pub fn net_of_group(&self) -> HashMap<usize, usize> {
        let mut map = HashMap::new();
        for (i, pad) in self.pads.iter().enumerate() {
            if let Some(net) = pad.net {
                map.insert(self.group[i], net);
            }
        }
        map
    }

    /// Pairs of pads on the same net that still need joining, shortest first, as
    /// few as will connect each net (a spanning tree over the groups).
    pub fn unrouted(&self) -> Vec<RatsnestLine> {
        let n = self.group.len();
        let mut parent: Vec<usize> = (0..n).collect();
        let mut result: Vec<RatsnestLine> = Vec::new();

        let mut by_net: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, pad) in self.pads.iter().enumerate() {
            if let Some(net) = pad.net {
                by_net.entry(net).or_default().push(i);
            }
        }
        for (net, members) in by_net {
            if members.len() < 2 {
                continue;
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
        let key = |i: usize| -> i64 {
            match nets.get(&self.group[i]) {
                Some(net) => *net as i64,
                None => -1 - self.group[i] as i64,
            }
        };
        let mm = |v: f64| format!("{v:.2}");
        let pad_name = |i: usize| format!("{} pad {}", self.pads[i].reference, self.pads[i].number);
        let net_at = |i: usize| nets.get(&self.group[i]).copied();
        let clearance = |a: usize, b: usize| limits.gap_between(net_at(a), net_at(b));

        for (t, track) in self.tracks.iter().enumerate() {
            let ti = self.track_base() + t;
            let tk = key(ti);
            let net = net_at(ti);
            let wanted = limits.width(net).unwrap_or(0.0);
            let on_net = net
                .map(|n| format!(" on {}", net_name(n)))
                .unwrap_or_default();
            if track.width < limits.fab.track - 0.001 {
                found.push(Problem {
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
            } else if track.width < wanted - 0.001 {
                found.push(Problem {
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
            for (a, b) in track.segments() {
                for (p, pad) in self.pads.iter().enumerate() {
                    if !pad.has_layer(track.layer) || key(p) == tk {
                        continue;
                    }
                    let gap = pad.distance_to_segment(a, b) - track.width / 2.0;
                    // A plated hole's pad wants more room than the net's gap.
                    let hole = if pad.drill.is_some() {
                        limits.fab.hole_track
                    } else {
                        0.0
                    };
                    let clearance = clearance(ti, p).max(hole);
                    if gap < clearance - 0.001 {
                        found.push(Problem {
                            error: true,
                            message: format!(
                                "Too close: a {} track and {} are {} mm apart ({} mm needed)",
                                track.layer.title().to_lowercase(),
                                pad_name(p),
                                mm(gap.max(0.0)),
                                mm(clearance),
                            ),
                            at: pad.center,
                            rule: Rule::TooClose,
                            fix: None,
                            key: Rule::TooClose
                                .key(format!("{}:{}.{}", track.id, pad.placement, pad.number)),
                        });
                    }
                }
                for (u, other) in self.tracks.iter().enumerate().skip(t + 1) {
                    if other.layer != track.layer || key(self.track_base() + u) == tk {
                        continue;
                    }
                    let clearance = clearance(ti, self.track_base() + u);
                    for (c, d) in other.segments() {
                        let gap = segment_distance(a, b, c, d) - (track.width + other.width) / 2.0;
                        if gap < clearance - 0.001 {
                            found.push(Problem {
                                error: true,
                                message: format!(
                                    "Too close: two {} tracks are {} mm apart ({} mm needed)",
                                    track.layer.title().to_lowercase(),
                                    mm(gap.max(0.0)),
                                    mm(clearance),
                                ),
                                at: c,
                                rule: Rule::TooClose,
                                fix: None,
                                key: Rule::TooClose.key(format!("{}:{}", track.id, other.id)),
                            });
                        }
                    }
                }
                for (v, via) in self.vias.iter().enumerate() {
                    if key(self.track_base() + self.tracks.len() + v) == tk {
                        continue;
                    }
                    let gap = Geometry::distance_to_segment(via.at, a, b)
                        - via.diameter / 2.0
                        - track.width / 2.0;
                    let clearance = clearance(ti, self.track_base() + self.tracks.len() + v)
                        .max(limits.fab.via_gap);
                    if gap < clearance - 0.001 {
                        found.push(Problem {
                            error: true,
                            message: format!(
                                "Too close: a track and a via are {} mm apart ({} mm needed)",
                                mm(gap.max(0.0)),
                                mm(clearance),
                            ),
                            at: via.at,
                            rule: Rule::TooClose,
                            fix: None,
                            key: Rule::TooClose.key(format!("{}:{}", track.id, via.id)),
                        });
                    }
                }
            }
        }

        for a in 0..self.pads.len() {
            for b in (a + 1)..self.pads.len() {
                let pa = &self.pads[a];
                let pb = &self.pads[b];
                if key(a) == key(b) || pa.placement == pb.placement || pa.disjoint_layers(pb) {
                    continue;
                }
                let gap = pa.distance_to_segment(pb.center, pb.center) - pb.radius;
                let clearance = clearance(a, b).max(limits.fab.pad_gap);
                if gap < clearance - 0.001 {
                    found.push(Problem {
                        error: true,
                        message: format!(
                            "Too close: {} and {} are {} mm apart ({} mm needed)",
                            pad_name(a),
                            pad_name(b),
                            mm(gap.max(0.0)),
                            mm(clearance),
                        ),
                        at: pa.center,
                        rule: Rule::TooClose,
                        fix: None,
                        key: Rule::TooClose.key(format!(
                            "{}.{}:{}.{}",
                            pa.placement, pa.number, pb.placement, pb.number
                        )),
                    });
                }
            }
        }

        for line in self.unrouted() {
            found.push(Problem {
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

        let outline = &board.outline;
        let mut off_board: Vec<Uuid> = Vec::new();
        for pad in &self.pads {
            if !polygon_contains(outline, pad.center) && !off_board.contains(&pad.placement) {
                off_board.push(pad.placement);
                found.push(Problem {
                    error: false,
                    message: format!("{} is not on the board", pad.reference),
                    at: pad.center,
                    rule: Rule::OffBoard,
                    fix: None,
                    key: Rule::OffBoard.key(pad.placement),
                });
            }
        }
        for track in &self.tracks {
            if let Some(p) = track
                .points
                .iter()
                .find(|q| !polygon_contains(outline, **q))
            {
                found.push(Problem {
                    error: true,
                    message: format!(
                        "A {} track runs off the board",
                        track.layer.title().to_lowercase()
                    ),
                    at: *p,
                    rule: Rule::TrackOffBoard,
                    fix: None,
                    key: Rule::TrackOffBoard.key(track.id),
                });
            }
        }

        found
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
    let round = pad.shape == PadShape::Circle;
    let corners = if round {
        None
    } else {
        let w = pad.size.0 / 2.0;
        let h = pad.size.1 / 2.0;
        let local = [
            Pt::new(-w, -h),
            Pt::new(w, -h),
            Pt::new(w, h),
            Pt::new(-w, h),
        ];
        let mut out = [Pt::ORIGIN; 4];
        for (i, c) in local.iter().enumerate() {
            let r = c.rotated(pad.rotation, Pt::ORIGIN);
            out[i] = placement.world(pad.center + r);
        }
        Some(out)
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
        radius: pad.size.0.min(pad.size.1) / 2.0,
        layers,
        net,
        shape: pad.shape,
        size: pad.size,
        rotation: placement.rotation + pad.rotation,
        drill: pad.drill,
        bottom: pad.drill.is_none() && pad.on_bottom(placement),
        unplated: pad.unplated,
        hole: placement.world(pad.hole_center()),
        slot: pad
            .slot_ends()
            .map(|(a, b)| (placement.world(a), placement.world(b))),
        corner_radius: pad.corner_radius(),
        mask_grow: pad.mask_grow(),
        paste_grow: pad.paste_grow(),
    }
}

fn find(parent: &mut [usize], x: usize) -> usize {
    let mut root = x;
    while parent[root] != root {
        root = parent[root];
    }
    let mut node = x;
    while parent[node] != root {
        let next = parent[node];
        parent[node] = root;
        node = next;
    }
    root
}

fn join(parent: &mut [usize], a: usize, b: usize) {
    let ra = find(parent, a);
    let rb = find(parent, b);
    if ra != rb {
        parent[ra] = rb;
    }
}

/// Ray-casting point-in-polygon test.
pub fn polygon_contains(poly: &[Pt], p: Pt) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[j];
        if (a.y > p.y) != (b.y > p.y) {
            let x = (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
            if p.x < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// The least distance between two segments (0 if they cross).
pub fn segment_distance(a1: Pt, a2: Pt, b1: Pt, b2: Pt) -> f64 {
    let cross = |o: Pt, a: Pt, b: Pt| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let d1 = cross(b1, b2, a1);
    let d2 = cross(b1, b2, a2);
    let d3 = cross(a1, a2, b1);
    let d4 = cross(a1, a2, b2);
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return 0.0;
    }
    Geometry::distance_to_segment(a1, b1, b2)
        .min(Geometry::distance_to_segment(a2, b1, b2))
        .min(Geometry::distance_to_segment(b1, a1, a2))
        .min(Geometry::distance_to_segment(b2, a1, a2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygon_and_segment_helpers() {
        let square = [
            Pt::new(0.0, 0.0),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 10.0),
            Pt::new(0.0, 10.0),
        ];
        assert!(polygon_contains(&square, Pt::new(5.0, 5.0)));
        assert!(!polygon_contains(&square, Pt::new(15.0, 5.0)));
        // Crossing segments are zero apart.
        assert_eq!(
            segment_distance(
                Pt::new(0.0, 0.0),
                Pt::new(10.0, 10.0),
                Pt::new(0.0, 10.0),
                Pt::new(10.0, 0.0)
            ),
            0.0
        );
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
            radius: 1.0,
            layers: layer_bit(CopperLayer::Top),
            net: Some(0),
            shape: PadShape::Circle,
            size: Size::new(2.0, 2.0),
            rotation: 0.0,
            drill: None,
            bottom: false,
            unplated: false,
            hole: Pt::new(0.0, 0.0),
            slot: None,
            corner_radius: 0.25,
            mask_grow: Some(0.05),
            paste_grow: Some(0.0),
        };
        assert!(pad.contains(Pt::new(0.5, 0.0)));
        assert!(!pad.contains(Pt::new(2.0, 0.0)));
        // A segment 3 mm away from the centre is 2 mm from the edge.
        let d = pad.distance_to_segment(Pt::new(3.0, -5.0), Pt::new(3.0, 5.0));
        assert!((d - 2.0).abs() < 1e-9);
    }
}
