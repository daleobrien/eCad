//! Which copper is joined: every pad, track, via and piece of a pour's
//! fill put in groups that touch or, as KiCad has it, overlap; copper of
//! two nets that touches or overlaps is a short, left apart so the spacing
//! check finds it ([`Groups::part_shorts`]). [`links`] says what joins what, for asking what comes apart
//! without a piece of it.

use super::{
    joined_inside, pad_box, pads_overlap, pieces_touch, track_box, tracks_overlap, via_box,
    BoardCopper, Bounds, FiledPiece, ItemBoxes, ALL, RING_SLACK,
};
use crate::board::{Board, CopperLayer};
use crate::fast_hash::FastMap;
use crate::geometry::{polygon_contains, Geometry};
use crate::netlist::Netlist;
use crate::pour::Fill;

/// The group of each of `copper`'s pads, tracks and vias (in that order):
/// the index of an item in it. Fills in `copper`'s pours' nets.
pub(super) fn groups(
    copper: &mut BoardCopper,
    board: &Board,
    fills: Option<&[Fill]>,
    netlist: &Netlist,
) -> Vec<usize> {
    let item_count = copper.pads.len() + copper.tracks.len() + copper.vias.len();
    let mut groups = Groups {
        parent: (0..item_count).collect(),
        touch: Vec::new(),
        net: FastMap::default(),
        over: Vec::new(),
    };
    groups.join_touching(copper);
    groups.part_shorts(copper);
    groups.name_nets(copper);
    groups.join_overlapping();
    groups.join_bridged();
    groups.join_left_over();
    groups.join_pours(copper, board, fills, netlist);
    groups.named(item_count)
}

/// What touches what in `copper` (grouped with `fills`): pairs of items by
/// their index as in [`BoardCopper::group`], and after those a node for each
/// piece of fill on a net. Also how many nodes there are.
pub(super) fn links(
    copper: &BoardCopper,
    board: &Board,
    fills: &[Fill],
) -> (Vec<(usize, usize)>, usize) {
    let item_count = copper.group.len();
    let mut groups = Groups {
        parent: (0..item_count).collect(),
        touch: Vec::new(),
        net: FastMap::default(),
        over: Vec::new(),
    };
    groups.join_touching(copper);
    // Copper that was joined; the rest is a short or a stray.
    let mut out = groups.touch;
    out.extend(groups.over.iter().map(|&(a, b, _)| (a, b)));
    out.retain(|&(a, b)| copper.group[a] == copper.group[b]);

    let nets = copper.net_of_group();
    let boxes = ItemBoxes::of(copper);
    let mut pieces: Vec<(usize, CopperLayer, usize, FiledPiece<'_>)> = Vec::new();
    let mut count = item_count;
    for (zone, net) in board.zones.iter().zip(&copper.zone_nets) {
        let Some(net) = *net else {
            continue;
        };
        let shapes = fills.iter().find(|f| f.zone == zone.id);
        for shape in shapes.iter().flat_map(|f| &f.shapes) {
            let piece = FiledPiece::new(shape);
            let members = copper.touching_near(&piece, zone.layer, &boxes);
            let own = |m: &usize| nets.get(&copper.group[*m]) == Some(&net);
            out.extend(members.into_iter().filter(own).map(|m| (m, count)));
            pieces.push((count, zone.layer, net, piece));
            count += 1;
        }
    }
    for (i, (a, la, na, sa)) in pieces.iter().enumerate() {
        for (b, lb, nb, sb) in &pieces[i + 1..] {
            if la == lb && na == nb && sa.area.intersects(&sb.area) && pieces_touch(sa, sb) {
                out.push((*a, *b));
            }
        }
    }
    (out, count)
}

/// Which of `boxes` meet `near`, in order. Asked of the boxes alone, as
/// nearly all don't.
fn meeting(boxes: &[Bounds], near: Bounds) -> impl Iterator<Item = usize> + '_ {
    let meet = move |b: &Bounds| near.intersects(b);
    boxes
        .iter()
        .enumerate()
        .filter(move |(_, b)| meet(b))
        .map(|(i, _)| i)
}

/// The groups as they're made: a union-find over the copper, by index.
struct Groups {
    parent: Vec<usize>,
    /// Each two that touch, with a corner of one on the other.
    touch: Vec<(usize, usize)>,
    /// The net of each group that has one, by its root.
    net: FastMap<usize, usize>,
    /// Copper that overlaps without a corner on the other (a track over
    /// a pad, two tracks crossing or side by side, a via's ring on a
    /// track, two pads), joined once the rest is; and whether the two
    /// join though only one has a net (a track over a pad's centre, a
    /// via's ring on a track).
    over: Vec<(usize, usize, bool)>,
}

impl Groups {
    fn find(&mut self, x: usize) -> usize {
        find(&mut self.parent, x)
    }

    fn join(&mut self, a: usize, b: usize) {
        join(&mut self.parent, a, b);
    }

    /// Join `a` and `b`, which touch.
    fn join_touch(&mut self, a: usize, b: usize) {
        self.touch.push((a, b));
        self.join(a, b);
    }

    /// Join copper with a corner on another's, and note what overlaps.
    fn join_touching(&mut self, copper: &BoardCopper) {
        let track_base = copper.pads.len();
        let via_base = track_base + copper.tracks.len();
        let track_boxes: Vec<Bounds> = copper.tracks.iter().map(track_box).collect();
        let pad_boxes: Vec<Bounds> = copper.pads.iter().map(pad_box).collect();
        let via_boxes: Vec<Bounds> = copper.vias.iter().map(via_box).collect();
        for (t, track) in copper.tracks.iter().enumerate() {
            let tb = track_boxes[t];
            for p in meeting(&pad_boxes, tb) {
                let pad = &copper.pads[p];
                if !pad.has_layer(track.layer) {
                    continue;
                }
                if track.points.iter().any(|pt| pad.contains(*pt)) {
                    self.join_touch(track_base + t, p);
                } else if !pad.unplated
                    && track
                        .points
                        .windows(2)
                        .any(|w| pad.distance_to_segment(w[0], w[1]) <= track.width / 2.0)
                {
                    let over_centre = track.points.windows(2).any(|w| {
                        Geometry::distance_to_segment(pad.center, w[0], w[1]) <= track.width / 2.0
                    });
                    self.over.push((track_base + t, p, over_centre));
                }
            }
            for u in meeting(&track_boxes[t + 1..], tb).map(|u| t + 1 + u) {
                let other = &copper.tracks[u];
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
                    self.join_touch(track_base + t, track_base + u);
                } else if tracks_overlap(track, other) {
                    self.over.push((track_base + t, track_base + u, false));
                }
            }
            for v in meeting(&via_boxes, tb) {
                let via = &copper.vias[v];
                if !via.on(track.layer) {
                    continue;
                }
                if track
                    .points
                    .iter()
                    .any(|pt| pt.distance(via.at) <= via.diameter / 2.0)
                {
                    self.join_touch(track_base + t, via_base + v);
                } else if track.points.windows(2).any(|w| {
                    Geometry::distance_to_segment(via.at, w[0], w[1])
                        <= (via.diameter + track.width) / 2.0
                }) {
                    self.over.push((track_base + t, via_base + v, true));
                }
            }
        }
        // A bare hole's slot may go past its box, so those are always asked.
        let wide_boxes: Vec<Bounds> = (copper.pads.iter().zip(&pad_boxes))
            .map(|(pad, b)| {
                if pad.unplated {
                    ALL
                } else {
                    b.grown(RING_SLACK)
                }
            })
            .collect();
        for (v, via) in copper.vias.iter().enumerate() {
            for p in meeting(&wide_boxes, via_boxes[v]) {
                let pad = &copper.pads[p];
                if pad.layers & via.layers() == 0 {
                    continue;
                }
                if pad.contains(via.at) {
                    self.join_touch(via_base + v, p);
                } else if !pad.unplated
                    && pad_boxes[p].intersects(&via_boxes[v])
                    && pad.distance_to_segment(via.at, via.at) <= via.diameter / 2.0
                {
                    self.over.push((p, via_base + v, false));
                }
            }
        }
        // Pads of one footprint with the same number are joined inside it;
        // other pads whose copper overlaps (two pads stacked on one spot)
        // join as KiCad joins them.
        let mut numbered: FastMap<(uuid::Uuid, i32), Vec<usize>> = FastMap::default();
        for (p, pad) in copper.pads.iter().enumerate() {
            numbered
                .entry((pad.placement, pad.number))
                .or_default()
                .push(p);
        }
        for a in 0..copper.pads.len() {
            let after = &pad_boxes[a + 1..];
            let mut others: Vec<usize> = meeting(after, pad_boxes[a]).map(|b| a + 1 + b).collect();
            let same = &numbered[&(copper.pads[a].placement, copper.pads[a].number)];
            if same.len() > 1 {
                others.extend(same.iter().filter(|b| **b > a));
                others.sort_unstable();
                others.dedup();
            }
            for b in others {
                let (pa, pb) = (&copper.pads[a], &copper.pads[b]);
                if joined_inside(pa, pb) {
                    self.join_touch(a, b);
                } else if pad_boxes[a].intersects(&pad_boxes[b]) && pads_overlap(pa, pb) {
                    self.over.push((a, b, false));
                }
            }
        }
    }

    /// Where what touches joined pads of two nets, a short, join it all again
    /// with the nets kept apart. What ends in a pad is joined first, then what
    /// meets end to end, as routes are laid, so what's left apart is where one
    /// runs into another.
    fn part_shorts(&mut self, copper: &BoardCopper) {
        let mut net_of: FastMap<usize, usize> = FastMap::default();
        let shorted = copper.pads.iter().enumerate().any(|(p, pad)| {
            pad.net
                .is_some_and(|net| *net_of.entry(self.find(p)).or_insert(net) != net)
        });
        if !shorted {
            return;
        }
        for (i, parent) in self.parent.iter_mut().enumerate() {
            *parent = i;
        }
        let pads = copper.pads.iter().enumerate();
        self.net = pads.filter_map(|(p, pad)| Some((p, pad.net?))).collect();
        let (ends, rest): (Vec<_>, Vec<_>) = self
            .touch
            .iter()
            .partition(|&&(a, b)| meet_at_ends(copper, a, b));
        let (in_pads, ends) = ends
            .into_iter()
            .partition(|&(a, b)| a.min(b) < copper.track_base());
        for touch in [in_pads, ends, rest] {
            self.join_by_net(touch);
        }
    }

    /// Join each two of `touch` but those on two nets. Those with a net tell
    /// those without theirs first.
    fn join_by_net(&mut self, mut touch: Vec<(usize, usize)>) {
        loop {
            let before = touch.len();
            touch.retain(|&(a, b)| {
                let (ra, rb) = (self.find(a), self.find(b));
                let nets = (self.net.get(&ra).copied(), self.net.get(&rb).copied());
                if let (None, None) = nets {
                    return true;
                }
                if let (Some(x), Some(y)) = nets {
                    if x != y {
                        return false;
                    }
                }
                self.join(ra, rb);
                if let Some(net) = nets.0.or(nets.1) {
                    let root = self.find(ra);
                    self.net.insert(root, net);
                }
                false
            });
            if touch.len() == before {
                break;
            }
        }
        for (a, b) in touch {
            self.join(a, b);
        }
    }

    /// Note the net of each group so far, its pads' first, then its vias'.
    fn name_nets(&mut self, copper: &BoardCopper) {
        let via_base = copper.pads.len() + copper.tracks.len();
        for (p, pad) in copper.pads.iter().enumerate() {
            if let Some(net) = pad.net {
                let root = self.find(p);
                self.net.insert(root, net);
            }
        }
        for (v, net) in copper.via_nets.iter().enumerate() {
            if let Some(net) = net {
                let root = self.find(via_base + v);
                self.net.entry(root).or_insert(*net);
            }
        }
    }

    /// Overlaps join once both sides are known to be on one net (each
    /// join can tell the next), so stray copper of no net that a track
    /// runs into stays apart, too close. A track over a pad's centre,
    /// or a via's ring on a track, joins copper of no net too.
    fn join_overlapping(&mut self) {
        let mut over = std::mem::take(&mut self.over);
        loop {
            let before = over.len();
            over.retain(|&(a, b, lenient)| {
                let (ra, rb) = (self.find(a), self.find(b));
                if ra == rb {
                    return false;
                }
                let (na, nb) = (self.net.get(&ra).copied(), self.net.get(&rb).copied());
                let joins = match (na, nb) {
                    (Some(x), Some(y)) => x == y,
                    (None, None) => false,
                    _ => lenient,
                };
                if joins {
                    self.join(ra, rb);
                    if let Some(net) = na.or(nb) {
                        let root = self.find(ra);
                        self.net.insert(root, net);
                    }
                }
                // Kept for another pass while a side's net is unknown.
                !joins && (na.is_none() || nb.is_none())
            });
            if over.len() == before {
                break;
            }
        }
        self.over = over;
    }

    /// Copper of no net that overlaps two groups or more of one net (a
    /// run of track reached only by overlaps) joins them; one that
    /// overlaps a single group is a stray, left apart.
    fn join_bridged(&mut self) {
        let over = std::mem::take(&mut self.over);
        let mut bridge: FastMap<usize, usize> = FastMap::default();
        let mut reaches: Vec<(usize, usize)> = Vec::new();
        for &(a, b, _) in &over {
            let (ra, rb) = (self.find(a), self.find(b));
            match (self.net.contains_key(&ra), self.net.contains_key(&rb)) {
                (false, false) => {
                    let (x, y) = (top(&mut bridge, ra), top(&mut bridge, rb));
                    bridge.insert(x, y);
                }
                (false, true) => reaches.push((ra, rb)),
                (true, false) => reaches.push((rb, ra)),
                (true, true) => {}
            }
        }
        let mut known_of: FastMap<usize, Vec<usize>> = FastMap::default();
        for (unknown, known) in reaches {
            let cluster = top(&mut bridge, unknown);
            known_of.entry(cluster).or_default().push(known);
        }
        let mut members: FastMap<usize, Vec<usize>> = FastMap::default();
        for x in bridge.keys().copied().collect::<Vec<_>>() {
            let cluster = top(&mut bridge, x);
            members.entry(cluster).or_default().push(x);
        }
        for (cluster, mut known) in known_of {
            known.sort_unstable();
            known.dedup();
            let nets: Vec<usize> = known.iter().map(|k| self.net[k]).collect();
            if known.len() < 2 || nets.iter().any(|n| *n != nets[0]) {
                continue;
            }
            let mut all = members.remove(&cluster).unwrap_or_else(|| vec![cluster]);
            all.extend(known);
            for &x in &all[1..] {
                self.join(all[0], x);
            }
            let root = self.find(all[0]);
            self.net.insert(root, nets[0]);
        }
        self.over = over;
    }

    /// What's left with a side of no net, a centre-over or ring join.
    fn join_left_over(&mut self) {
        for (a, b, lenient) in std::mem::take(&mut self.over) {
            let (ra, rb) = (self.find(a), self.find(b));
            let (na, nb) = (self.net.get(&ra).copied(), self.net.get(&rb).copied());
            if lenient && ra != rb && (na.is_none() || nb.is_none()) {
                self.join(ra, rb);
                if let Some(net) = na.or(nb) {
                    let root = self.find(ra);
                    self.net.insert(root, net);
                }
            }
        }
    }

    /// A pour joins what its fill touches; until it's filled, its net's
    /// pads inside its outline. Not another net's copper, though it
    /// touch: that's a short too. Each piece of fill is a node of its
    /// own, so two pieces of one net that touch join (two pours side
    /// by side), whether or not anything else reaches them.
    fn join_pours(
        &mut self,
        copper: &mut BoardCopper,
        board: &Board,
        fills: Option<&[Fill]>,
        netlist: &Netlist,
    ) {
        let mut pieces_of_fill: Vec<(usize, CopperLayer, usize, FiledPiece<'_>)> = Vec::new();
        let boxes = ItemBoxes::of(copper);
        for zone in &board.zones {
            let net = netlist.nets.iter().position(|n| n.name == zone.net);
            copper.zone_nets.push(net);
            let filled = fills.and_then(|fills| fills.iter().find(|f| f.zone == zone.id));
            let pieces: Vec<(Option<FiledPiece<'_>>, Vec<usize>)> = match filled {
                Some(fill) => fill
                    .shapes
                    .iter()
                    .map(|piece| {
                        let piece = FiledPiece::new(piece);
                        let members = copper.touching_near(&piece, zone.layer, &boxes);
                        (Some(piece), members)
                    })
                    .collect(),
                None => {
                    let Some(net) = net else {
                        continue;
                    };
                    let outline = crate::pour::outline_of(zone, board);
                    vec![(
                        None,
                        copper
                            .pads
                            .iter()
                            .enumerate()
                            .filter(|(_, pad)| {
                                pad.net == Some(net)
                                    && pad.has_layer(zone.layer)
                                    && polygon_contains(outline, pad.center)
                            })
                            .map(|(i, _)| i)
                            .collect(),
                    )]
                }
            };
            for (shape, members) in pieces {
                let node = self.parent.len();
                self.parent.push(node);
                if let Some(net) = net {
                    self.net.insert(node, net);
                }
                if let (Some(shape), Some(net)) = (shape, net) {
                    pieces_of_fill.push((node, zone.layer, net, shape));
                }
                for m in members {
                    let (root, ours) = (self.find(m), self.find(node));
                    let (theirs, piece_net) =
                        (self.net.get(&root).copied(), self.net.get(&ours).copied());
                    if piece_net.is_some() && theirs.is_some() && theirs != piece_net {
                        continue;
                    }
                    self.join(ours, root);
                    if let Some(n) = piece_net.or(theirs) {
                        let root = self.find(node);
                        self.net.insert(root, n);
                    }
                }
            }
        }
        for i in 0..pieces_of_fill.len() {
            for j in (i + 1)..pieces_of_fill.len() {
                let ((a, la, na, sa), (b, lb, nb, sb)) = (&pieces_of_fill[i], &pieces_of_fill[j]);
                if la == lb && na == nb && sa.area.intersects(&sb.area) && pieces_touch(sa, sb) {
                    self.join(*a, *b);
                }
            }
        }
    }

    /// Each of the first `item_count` items' group, named by an item in
    /// it, not by a piece of fill.
    fn named(&mut self, item_count: usize) -> Vec<usize> {
        let roots: Vec<usize> = (0..item_count).map(|i| self.find(i)).collect();
        let mut name_of: FastMap<usize, usize> = FastMap::default();
        for (i, &root) in roots.iter().enumerate() {
            name_of
                .entry(root)
                .or_insert(if root < item_count { root } else { i });
        }
        roots.iter().map(|root| name_of[root]).collect()
    }
}

/// Whether items `a` and `b` of `copper`, which touch, meet as a route's
/// pieces do: a track's end in a pad, at a via's centre or at another's end,
/// or a via in a pad. Not a track passing over the other.
fn meet_at_ends(copper: &BoardCopper, a: usize, b: usize) -> bool {
    /// Ends this near are at one place, millimetres.
    const SAME: f64 = 1e-3;
    let track_base = copper.track_base();
    let ends = |i: usize| {
        let track = i.checked_sub(track_base).and_then(|t| copper.tracks.get(t));
        track.and_then(|t| Some([*t.points.first()?, *t.points.last()?]))
    };
    let (ends, other) = match (ends(a), ends(b)) {
        (None, None) => return true,
        (Some(a), Some(b)) => {
            return a.iter().any(|p| b.iter().any(|q| p.distance(*q) <= SAME));
        }
        (Some(ends), None) => (ends, b),
        (None, Some(ends)) => (ends, a),
    };
    match copper.pads.get(other) {
        Some(pad) => ends.iter().any(|end| pad.contains(*end)),
        None => {
            let via = &copper.vias[other - track_base - copper.tracks.len()];
            ends.iter().any(|end| end.distance(via.at) <= SAME)
        }
    }
}

pub(super) fn find(parent: &mut [usize], x: usize) -> usize {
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

/// The end of the chain from `x` in `map`, each on the way pointed at it.
fn top(map: &mut FastMap<usize, usize>, x: usize) -> usize {
    let next = *map.entry(x).or_insert(x);
    if next == x {
        return x;
    }
    let root = top(map, next);
    map.insert(x, root);
    root
}
