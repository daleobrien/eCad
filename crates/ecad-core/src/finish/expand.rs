//! Tracks expanded into the free space round them, for looks. A finish, like
//! rounded corners ([`crate::corners`]) and teardrops: worked out from the
//! copper when the board's `expand_tracks` is on, drawn and put in the
//! Gerbers, never saved. The tracks themselves stay as they are, for
//! routing and dragging.
//!
//! It comes out as if every track grew a hair at a time, all together, until
//! they met: each bit of space goes to the track nearest to it, less half the
//! gap the two need. So no track takes the room between it and another, and
//! two always end up their full gap apart. None grows more than `expand_tracks`
//! millimetres on each side: [`WIDE`] or [`FILL`], as the app has it.
//!
//! It keeps the usual gaps from pads, vias, holes, the board's edge and
//! keep-outs, and fills only what the pours leave, so a pour is never cut.
//! Round its own net's pads it keeps a gap too, but for the track itself, so
//! the solder mask's openings show no more copper and a pad is no harder to
//! solder. Nets whose width or length matters stay as drawn ([`held`]).
//!
//! It's worked out on a grid of points ([`STEP`] apart), each with how much
//! room it has to spare ([`Field`]); the outlines run between them, where that
//! is [`ROUND`], and are then grown by as much, which rounds their corners.
//!
//! The app works it out with the pours (`sheet_view/pours.rs`).

use std::collections::HashMap;

use crate::board::{Board, CopperLayer};
use crate::board_copper::BoardCopper;
use crate::fast_hash::FastSet;
use crate::footprint::Footprint;
use crate::geometry::{Geometry, Pt, Rect};
use crate::model::Drawing;
use crate::net_props::BaseClass;
use crate::netlist::Netlist;
use crate::pour::Fill;
use crate::rules::{class_of, guessed_base, NetLimits};
use crate::teardrop::Teardrop;

/// The most a track grows on each side for tracks that are only wider,
/// millimetres.
pub const WIDE: f64 = 1.0;
/// The same to fill the free space: far enough to on most boards.
pub const FILL: f64 = 10.0;
/// How far apart the grid's points are, millimetres.
const STEP: f64 = 0.1;
/// The radius outlines' corners are rounded to, millimetres. With it, two
/// tracks' copper is never on neighbouring points: it must be over [`STEP`].
const ROUND: f64 = 0.2;
/// Room beyond this is as good as any, millimetres: an outline runs where
/// there's [`ROUND`], between a point with less and its neighbour, which has at
/// most a [`STEP`] more. So what's farther than this past its gap doesn't
/// count, and needn't be looked at.
const PLENTY: f64 = ROUND + 2.0 * STEP;
/// Kept from everything over its gap, millimetres, for what's lost between
/// the grid's points and in [`thinned`].
const SPARE: f64 = 0.02;
/// How far a line may move when it's drawn with fewer points, millimetres.
const THIN: f64 = 0.003;
/// A piece that adds less than this to its track's side isn't worth having,
/// millimetres.
const WORTH: f64 = 0.1;
/// Kept round its own net's pads over their mask openings, millimetres.
const PAST_MASK: f64 = 0.05;
/// How far it runs into a pour of its own net, millimetres.
const INTO: f64 = 0.05;

/// The copper added round the tracks of one net on one layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Expanded {
    pub layer: CopperLayer,
    /// Its net, as an index into [`Netlist::nets`].
    pub net: Option<usize>,
    /// Its pieces, each an outline then its holes, board millimetres.
    pub shapes: Vec<Vec<Vec<Pt>>>,
}

/// The copper added to the tracks of the board in `drawing`, whose pours are
/// filled as `fills`; none unless it's turned on.
pub fn for_drawing(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    fills: &[Fill],
) -> Vec<Expanded> {
    let page = drawing.board_page_index();
    let board = page.and_then(|page| drawing.pages[page].board.as_ref());
    let Some(board) = board.filter(|board| board.expand_tracks > 0.0) else {
        return Vec::new();
    };
    let netlist = Netlist::new(drawing);
    let limits = NetLimits::new(drawing, &netlist, board);
    let copper = BoardCopper::with_netlist(drawing, footprints, Some(fills), &netlist);
    let finished = crate::corners::for_board(board, &copper, &limits);
    let copper = finished.map_or(copper, |f| f.copper);
    let drops = crate::teardrop::for_board(board, &copper, &limits);
    expanded(
        board,
        &copper,
        &limits,
        &held(drawing, &netlist),
        fills,
        &drops,
    )
}

/// Nets whose tracks stay as wide as they are: high-speed ones and
/// differential pairs, whose impedance goes by their width, and those with a
/// length to keep, whose meanders would be filled in.
fn held(drawing: &Drawing, netlist: &Netlist) -> FastSet<usize> {
    let mut held = FastSet::default();
    for (a, b) in crate::lengths::pairs(drawing, netlist) {
        held.extend([a, b]);
    }
    for (n, net) in netlist.nets.iter().enumerate() {
        let props = drawing.net_props(&net.name);
        let base = class_of(drawing, &net.name, guessed_base(drawing, net)).1;
        if base == BaseClass::HighSpeed || props.length.is_some() || props.min_length.is_some() {
            held.insert(n);
        }
    }
    held
}

/// The copper added round `copper`'s tracks but those on nets `held`, on
/// `board`, clear of its pours' `fills` and of `drops`.
fn expanded(
    board: &Board,
    copper: &BoardCopper,
    limits: &NetLimits,
    held: &FastSet<usize>,
    fills: &[Fill],
    drops: &[Teardrop],
) -> Vec<Expanded> {
    if board.outline.len() < 3 {
        return Vec::new();
    }
    let around = Around {
        board,
        copper,
        limits,
        held,
        fills,
        drops,
        most: board.expand_tracks,
    };
    let layers = board.layers().into_iter();
    layers.flat_map(|layer| around.on(layer)).collect()
}

/// A straight piece of track.
struct Line {
    a: Pt,
    b: Pt,
    /// Half its width.
    half: f64,
    group: usize,
    net: Option<usize>,
    /// Whether it grows.
    grows: bool,
}

/// What tracks are expanded among.
struct Around<'a> {
    board: &'a Board,
    copper: &'a BoardCopper,
    limits: &'a NetLimits,
    held: &'a FastSet<usize>,
    fills: &'a [Fill],
    drops: &'a [Teardrop],
    /// The most a track grows on each side.
    most: f64,
}

impl Around<'_> {
    /// The copper added on `layer`.
    fn on(&self, layer: CopperLayer) -> Vec<Expanded> {
        let lines = self.lines(layer);
        if !lines.iter().any(|line| line.grows) {
            return Vec::new();
        }
        let grown = lines.iter().filter(|line| line.grows);
        let ends: Vec<Pt> = grown.flat_map(|line| [line.a, line.b]).collect();
        let widest = lines.iter().map(|line| line.half).fold(0.0, f64::max);
        // No farther than they may grow, nor off the board.
        let reach = box_round(&ends).inset(widest + self.most);
        let mut field = Field::new(&self.board.outline, reach, self.most);
        for line in lines.iter().filter(|line| line.grows) {
            field.claim(line);
        }
        field.open();
        self.keep_clear(&mut field, layer, &lines);
        field.drop_loose();
        let mut out: Vec<Expanded> = Vec::new();
        for (group, contours) in field.contours() {
            let shapes = crate::pour::grown(contours, ROUND);
            if shapes.is_empty() {
                continue;
            }
            let net = lines.iter().find(|l| l.group == group).and_then(|l| l.net);
            out.push(Expanded { layer, net, shapes });
        }
        out
    }

    /// The tracks on `layer` in straight pieces.
    fn lines(&self, layer: CopperLayer) -> Vec<Line> {
        let copper = self.copper;
        let nets = copper.net_of_group();
        let mut out = Vec::new();
        for (t, track) in copper.tracks.iter().enumerate() {
            if track.layer != layer {
                continue;
            }
            let group = copper.group[copper.track_base() + t];
            let net = nets.get(&group).copied();
            let points = thinned(&track.points);
            out.extend(points.windows(2).map(|w| Line {
                a: w[0],
                b: w[1],
                half: track.width / 2.0,
                group,
                net,
                grows: net.is_some_and(|net| !self.held.contains(&net)),
            }));
        }
        out
    }

    /// Take from `field` the room everything on `layer` needs.
    fn keep_clear(&self, field: &mut Field, layer: CopperLayer, lines: &[Line]) {
        let (board, copper, limits) = (self.board, self.copper, self.limits);
        let fab = &limits.fab;
        let nets = copper.net_of_group();
        // A point's net, by the group it's nearest to.
        let net_of = |group: usize| nets.get(&group).copied();
        let widest = limits.widest_gap();

        // Two that grow share what's between them. Farther than this from
        // one, copper keeps clear of all it can grow to.
        for line in lines {
            field.share(line, widest + SPARE + 2.0 * PLENTY, |group| {
                limits.gap_between(net_of(group), line.net) + SPARE
            });
        }
        for (p, pad) in copper.pads.iter().enumerate() {
            let (own_group, other) = (copper.group[p], net_of(copper.group[p]));
            let size = pad.size.0.hypot(pad.size.1).max(pad.radius * 2.0);
            let hole = pad.drill.unwrap_or(0.0);
            let slot = pad.slot.map_or(0.0, |(a, b)| a.distance(b));
            let at = match pad.edges() {
                Some(edges) => box_round(edges),
                None => ends(pad.center, pad.hole),
            };
            if pad.unplated {
                let reach = size + hole + slot + widest + PLENTY;
                field.room(at, reach, |p, group, _| {
                    let gap = limits.gap_by_pad(net_of(group), None, pad.clearance);
                    pad.hole_distance(p, p) - gap.max(fab.to_bare_hole()) - SPARE
                });
                continue;
            }
            if !pad.has_layer(layer) {
                continue;
            }
            let past_mask = pad.mask_grow.unwrap_or(0.0) + PAST_MASK;
            let mut least = pad.ring().map_or(0.0, |ring| fab.past_ring(ring));
            if pad.drill.is_some() {
                least = least.max(fab.hole_track);
            }
            let own = pad.clearance.unwrap_or(0.0);
            let reach = size + widest.max(past_mask).max(own) + PLENTY;
            field.room(at, reach, |p, group, _| {
                let net = net_of(group);
                let gap = if group == own_group || other.is_some() && net == other {
                    limits.gap(other).max(past_mask)
                } else {
                    limits.gap_by_pad(net, other, pad.clearance).max(least)
                };
                pad.exact_distance_to_segment(p, p) - gap - SPARE
            });
        }
        let base = copper.track_base() + copper.tracks.len();
        for (v, via) in copper.vias.iter().enumerate() {
            if !via.on(layer) {
                continue;
            }
            let (own_group, other) = (copper.group[base + v], net_of(copper.group[base + v]));
            let least = fab.via_gap.max(fab.past_ring(via.ring()));
            let reach = via.diameter + widest.max(least) + PLENTY;
            field.room(ends(via.at, via.at), reach, |p, group, _| {
                if group == own_group {
                    return f64::MAX;
                }
                let gap = limits.gap_between(net_of(group), other).max(least);
                p.distance(via.at) - via.diameter / 2.0 - gap - SPARE
            });
        }
        for drop in self.drops.iter().filter(|drop| drop.layer == layer) {
            let reach = widest + PLENTY;
            field.room(box_round(&drop.outline), reach, |p, group, _| {
                let net = net_of(group);
                if net == drop.net {
                    return f64::MAX;
                }
                let gap = limits.gap_between(net, drop.net);
                distance_to_area(&drop.outline, p) - gap - SPARE
            });
        }
        for keepout in &board.keepouts {
            let keeps = keepout.pours || keepout.tracks;
            if keeps && keepout.is_area() && keepout.on(layer) {
                field.room(box_round(&keepout.outline), PLENTY, |p, _, _| {
                    distance_to_area(&keepout.outline, p) - SPARE
                });
            }
        }
        for (a, b) in ring(&board.outline) {
            field.room(ends(a, b), fab.edge + PLENTY, |p, _, _| {
                Geometry::distance_to_segment(p, a, b) - fab.edge - SPARE
            });
        }
        field.keep(|p| crate::geometry::polygon_contains(&board.outline, p));
        for fill in self.fills.iter().filter(|fill| fill.layer == layer) {
            self.keep_out_of(field, fill, widest);
        }
    }

    /// Take from `field` where `fill` is, and its gap round it for other nets.
    fn keep_out_of(&self, field: &mut Field, fill: &Fill, widest: f64) {
        let nets = self.copper.net_of_group();
        let zone = self.board.zones.iter().find(|zone| zone.id == fill.zone);
        let wider = zone.and_then(|zone| zone.gap).unwrap_or(0.0);
        let inside = field.inside(fill);
        let edges = || fill.shapes.iter().flatten().flat_map(|c| ring(c));
        let ours = |group: usize| {
            let net = nets.get(&group);
            net.is_some() && net == fill.net.as_ref()
        };
        for (a, b) in edges() {
            let reach = widest.max(wider) + PLENTY;
            field.room(ends(a, b), reach, |p, group, _| {
                if ours(group) {
                    return f64::MAX;
                }
                let gap = self
                    .limits
                    .gap_between(nets.get(&group).copied(), fill.net)
                    .max(wider);
                Geometry::distance_to_segment(p, a, b) - gap - SPARE
            });
        }
        // Into its own net's pour by a little, so no slit is left between.
        let mut deep = vec![f64::MAX; inside.len()];
        for (a, b) in edges() {
            field.each_near(ends(a, b), ROUND + INTO + STEP, |i, p| {
                deep[i] = deep[i].min(Geometry::distance_to_segment(p, a, b));
            });
        }
        for (i, _) in inside.iter().enumerate().filter(|(_, inside)| **inside) {
            let room = match field.owner[i] {
                Some(group) if ours(group) => ROUND + INTO - deep[i],
                _ => -1.0,
            };
            field.room[i] = field.room[i].min(room.max(-1.0));
        }
    }
}

/// The grid a layer is worked out on: at each point the track that's nearest,
/// and how much room there is to spare for its copper there. That changes by
/// no more than the distance moved, so copper with some to spare can grow by
/// as much.
struct Field {
    /// The first point, and how many there are each way.
    from: Pt,
    wide: usize,
    high: usize,
    /// The group of the nearest track, where one may grow so far.
    owner: Vec<Option<usize>>,
    /// The most a track grows on each side.
    most: f64,
    /// How far its edge is: less than 0 on it.
    near: Vec<f64>,
    room: Vec<f64>,
}

impl Field {
    /// Points over all of `reach` that's in `outline`, and more all round.
    fn new(outline: &[Pt], reach: Rect, most: f64) -> Field {
        let board = box_round(outline);
        let least = Pt::new(
            board.min_x().max(reach.min_x()),
            board.min_y().max(reach.min_y()),
        );
        let last = Pt::new(
            board.max_x().min(reach.max_x()).max(least.x),
            board.max_y().min(reach.max_y()).max(least.y),
        );
        let area = Rect::from_corners(least, last).inset(STEP * 1.5);
        let across = |length: f64| (length / STEP).ceil() as usize + 1;
        let (wide, high) = (across(area.w), across(area.h));
        Field {
            from: Pt::new(area.min_x(), area.min_y()),
            wide,
            high,
            most,
            owner: vec![None; wide * high],
            near: vec![f64::MAX; wide * high],
            room: vec![-1.0; wide * high],
        }
    }

    fn at(&self, i: usize) -> Pt {
        let (x, y) = (i % self.wide, i / self.wide);
        self.from + Pt::new(x as f64, y as f64) * STEP
    }

    /// `f` for each point within `reach` of `area`'s sides, with its index.
    fn each_near(&self, area: Rect, reach: f64, mut f: impl FnMut(usize, Pt)) {
        let area = area.inset(reach);
        let cell = |v: f64, most: usize| (v / STEP).clamp(0.0, most as f64) as usize;
        let x0 = cell((area.min_x() - self.from.x).max(0.0), self.wide);
        let y0 = cell((area.min_y() - self.from.y).max(0.0), self.high);
        let x1 = cell(area.max_x() - self.from.x + STEP, self.wide);
        let y1 = cell(area.max_y() - self.from.y + STEP, self.high);
        for y in y0..y1 {
            for i in y * self.wide + x0..y * self.wide + x1.max(x0) {
                f(i, self.at(i));
            }
        }
    }

    /// Give `line` the points it's nearest to.
    fn claim(&mut self, line: &Line) {
        let mut near = std::mem::take(&mut self.near);
        let mut owner = std::mem::take(&mut self.owner);
        self.each_near(ends(line.a, line.b), line.half + self.most, |i, p| {
            let farthest = near[i].min(self.most) + line.half;
            if square_to(p, line) < farthest * farthest {
                near[i] = square_to(p, line).sqrt() - line.half;
                owner[i] = Some(line.group);
            }
        });
        (self.near, self.owner) = (near, owner);
    }

    /// Give every point claimed what room its track may take.
    fn open(&mut self) {
        for (room, near) in self.room.iter_mut().zip(&self.near) {
            *room = (self.most - near).clamp(-1.0, PLENTY);
        }
    }

    /// Leave other tracks' points room to keep `gap` from `line`, or their
    /// half of what's between if it grows too. It counts as far as `past`
    /// beyond what it may grow to.
    fn share(&mut self, line: &Line, past: f64, gap: impl Fn(usize) -> f64) {
        let mut room = std::mem::take(&mut self.room);
        let reach = line.half + self.most + past;
        self.each_near(ends(line.a, line.b), reach, |i, p| {
            let Some(group) = self.owner[i].filter(|group| *group != line.group) else {
                return;
            };
            // Too far to leave less than there is: no need for its root.
            let (near, share) = if line.grows {
                (self.near[i], 2.0)
            } else {
                (0.0, 1.0)
            };
            let farthest = share * room[i] + near + line.half + past;
            let square = square_to(p, line);
            if farthest <= 0.0 || square >= farthest * farthest {
                return;
            }
            let spare = square.sqrt() - line.half - gap(group) - near;
            room[i] = room[i].min(spare / share);
        });
        self.room = room;
    }

    /// Leave no more room than `least` says at each point within `reach` of
    /// `area`: it's given the point, the group that has it, and how far that
    /// group's track is.
    fn room(&mut self, area: Rect, reach: f64, least: impl Fn(Pt, usize, f64) -> f64) {
        let mut room = std::mem::take(&mut self.room);
        self.each_near(area, reach, |i, p| {
            if let Some(group) = self.owner[i] {
                room[i] = room[i].min(least(p, group, self.near[i]));
            }
        });
        self.room = room;
    }

    /// Leave no room but where `may` says.
    fn keep(&mut self, may: impl Fn(Pt) -> bool) {
        for i in 0..self.room.len() {
            if self.room[i] > 0.0 && !may(self.at(i)) {
                self.room[i] = -1.0;
            }
        }
    }

    /// Which points are in `fill`'s copper.
    fn inside(&self, fill: &Fill) -> Vec<bool> {
        let mut inside = vec![false; self.room.len()];
        for y in 0..self.high {
            let level = self.from.y + y as f64 * STEP;
            let mut crossings: Vec<f64> = fill
                .shapes
                .iter()
                .flatten()
                .flat_map(|contour| ring(contour))
                .filter(|(a, b)| (a.y > level) != (b.y > level))
                .map(|(a, b)| a.x + (b.x - a.x) * (level - a.y) / (b.y - a.y))
                .collect();
            crossings.sort_by(f64::total_cmp);
            for pair in crossings.as_chunks::<2>().0 {
                let first = ((pair[0] - self.from.x) / STEP).ceil().max(0.0) as usize;
                let last = ((pair[1] - self.from.x) / STEP).floor();
                if last >= 0.0 {
                    for x in first..(last as usize + 1).min(self.wide) {
                        inside[y * self.wide + x] = true;
                    }
                }
            }
        }
        inside
    }

    /// Whether copper is to go at point `i`, for its owner.
    fn holds(&self, i: usize) -> bool {
        self.room[i] > ROUND && self.owner[i].is_some()
    }

    /// Take out pieces that aren't on their track, or add next to nothing.
    fn drop_loose(&mut self) {
        let mut seen = vec![false; self.room.len()];
        for from in 0..self.room.len() {
            if seen[from] || !self.holds(from) {
                continue;
            }
            seen[from] = true;
            let mut piece = vec![from];
            let mut next = 0;
            while next < piece.len() {
                let i = piece[next];
                next += 1;
                // There's a point all round any with room.
                for j in [i - 1, i + 1, i - self.wide, i + self.wide] {
                    if !seen[j] && self.holds(j) && self.owner[j] == self.owner[i] {
                        seen[j] = true;
                        piece.push(j);
                    }
                }
            }
            let near = piece.iter().map(|&i| self.near[i]);
            let (least, most) = near.fold((f64::MAX, f64::MIN), |(a, b), d| (a.min(d), b.max(d)));
            if least > 0.0 || most + ROUND < WORTH + STEP {
                for i in piece {
                    self.room[i] = -1.0;
                }
            }
        }
    }

    /// The outlines round where there's [`ROUND`] to spare, by group:
    /// anticlockwise, and holes clockwise.
    fn contours(&self) -> Vec<(usize, Vec<Vec<Pt>>)> {
        // Where outlines cross between points, by the side of the grid they
        // cross at: each from there to the next.
        type Side = (usize, bool);
        let mut steps: HashMap<Side, (Side, Pt)> = HashMap::new();
        let mut starts: Vec<(usize, Side)> = Vec::new();
        for y in 0..self.high - 1 {
            for x in 0..self.wide - 1 {
                let i = y * self.wide + x;
                let corners = [i, i + 1, i + self.wide + 1, i + self.wide];
                let sides: [Side; 4] =
                    [(i, false), (i + 1, true), (i + self.wide, false), (i, true)];
                let holds = corners.map(|c| self.holds(c));
                if holds == [false; 4] || holds == [true; 4] {
                    continue;
                }
                for out in 0..4 {
                    if !holds[out] || holds[(out + 1) % 4] {
                        continue;
                    }
                    // Back round to where the copper at this corner starts.
                    let mut first = out;
                    while holds[(first + 3) % 4] {
                        first = (first + 3) % 4;
                    }
                    let (a, b) = (corners[out], corners[(out + 1) % 4]);
                    let (has, not) = (self.room[a] - ROUND, self.room_beside(a, b) - ROUND);
                    let t = has / (has - not);
                    let p = self.at(a) + (self.at(b) - self.at(a)) * t;
                    steps.insert(sides[out], (sides[(first + 3) % 4], p));
                    if let Some(group) = self.owner[a] {
                        starts.push((group, sides[out]));
                    }
                }
            }
        }
        let mut out: Vec<(usize, Vec<Vec<Pt>>)> = Vec::new();
        let mut of: HashMap<usize, usize> = HashMap::new();
        for (group, start) in starts {
            let mut contour = Vec::new();
            let mut side = start;
            while let Some((next, p)) = steps.remove(&side) {
                contour.push(p);
                side = next;
            }
            if contour.len() < 3 {
                continue;
            }
            // Thinned as two lines: a closed one has no ends to keep.
            contour.push(contour[0]);
            let half = contour.len() / 2;
            let mut points = thinned(&contour[..=half]);
            points.pop();
            points.extend(thinned(&contour[half..]));
            points.pop();
            if points.len() < 3 {
                continue;
            }
            let at = *of.entry(group).or_insert_with(|| {
                out.push((group, Vec::new()));
                out.len() - 1
            });
            out[at].1.push(points);
        }
        out
    }

    /// The room at `b`, next to `a`, for the copper `a` is in.
    fn room_beside(&self, a: usize, b: usize) -> f64 {
        if self.owner[a] == self.owner[b] {
            self.room[b].min(ROUND)
        } else {
            -1.0
        }
    }
}

/// The square of how far `p` is from the middle of `line`.
fn square_to(p: Pt, line: &Line) -> f64 {
    let along = line.b - line.a;
    let length = along.dot(along);
    let t = if length > 0.0 {
        ((p - line.a).dot(along) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let off = p - (line.a + along * t);
    off.dot(off)
}

/// The box round `a` and `b`.
fn ends(a: Pt, b: Pt) -> Rect {
    Rect::from_corners(a, b)
}

/// The box round `points`.
fn box_round(points: &[Pt]) -> Rect {
    let first = points.first().copied().unwrap_or(Pt::ORIGIN);
    let start = Rect::from_corners(first, first);
    let boxes = points.iter().map(|p| Rect::from_corners(*p, *p));
    boxes.fold(start, |all, one| all.union(one))
}

/// The sides of the closed outline through `points`.
fn ring(points: &[Pt]) -> impl Iterator<Item = (Pt, Pt)> + '_ {
    let n = points.len();
    (0..n).map(move |i| (points[i], points[(i + 1) % n]))
}

/// How far `p` is from the area `outline` goes round: 0 in it.
fn distance_to_area(outline: &[Pt], p: Pt) -> f64 {
    if crate::geometry::polygon_contains(outline, p) {
        return 0.0;
    }
    let sides = ring(outline).map(|(a, b)| Geometry::distance_to_segment(p, a, b));
    sides.fold(f64::MAX, f64::min)
}

/// The line through `points` with as few of them as keep it within [`THIN`].
fn thinned(points: &[Pt]) -> Vec<Pt> {
    let mut keep = vec![false; points.len()];
    let (Some(first), Some(last)) = (keep.first_mut(), points.len().checked_sub(1)) else {
        return Vec::new();
    };
    *first = true;
    keep[last] = true;
    let mut spans = vec![(0, last)];
    while let Some((from, to)) = spans.pop() {
        let off = |i: usize| Geometry::distance_to_segment(points[i], points[from], points[to]);
        let far = (from + 1..to).map(|i| (i, off(i)));
        if let Some((i, d)) = far.max_by(|a, b| a.1.total_cmp(&b.1)) {
            if d > THIN {
                keep[i] = true;
                spans.extend([(from, i), (i, to)]);
            }
        }
    }
    let kept = points.iter().zip(keep).filter(|(_, keep)| *keep);
    kept.map(|(p, _)| *p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Track;
    use crate::board_copper::PadSite;
    use crate::rules::FabLimits;
    use crate::test_copper::{copper, pad, track};

    const GAP: f64 = 0.2;

    /// A 30 × 20 mm board whose tracks may grow `most`, and its copper: each
    /// track on its own net, in order.
    fn grown_with(
        pads: Vec<PadSite>,
        tracks: &[Track],
        most: f64,
        held: &[usize],
        fills: &[Fill],
    ) -> Vec<Expanded> {
        let corner = Pt::new;
        let board = Board {
            outline: vec![
                corner(0.0, 0.0),
                corner(30.0, 0.0),
                corner(30.0, 20.0),
                corner(0.0, 20.0),
            ],
            expand_tracks: most,
            ..Board::default()
        };
        // On its own net by a pad under its start, too small to matter.
        let mut all: Vec<PadSite> = Vec::new();
        for (n, track) in tracks.iter().enumerate() {
            let mut dot = pad(&format!("T{n}"), track.points[0].x, track.points[0].y, n);
            dot.radius = 0.01;
            dot.size = crate::model::Size::new(0.02, 0.02);
            all.push(dot);
        }
        all.extend(pads);
        let tracks = tracks.iter().cloned().enumerate();
        let copper = copper(all, tracks.map(|(n, t)| (t, Some(n))).collect(), Vec::new());
        let limits = NetLimits::uniform(GAP, FabLimits::default());
        let held = held.iter().copied().collect();
        expanded(&board, &copper, &limits, &held, fills, &[])
    }

    /// How far net `net`'s added copper goes up and down at `x`.
    fn span(grown: &[Expanded], net: usize, x: f64) -> Option<(f64, f64)> {
        let of = grown.iter().filter(|g| g.net == Some(net));
        let sides = of
            .flat_map(|g| g.shapes.iter().flatten())
            .flat_map(|c| ring(c));
        let at = sides
            .filter(|(a, b)| (a.x > x) != (b.x > x))
            .map(|(a, b)| a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x));
        at.fold(None, |s, y| {
            let (low, high) = s.unwrap_or((y, y));
            Some((low.min(y), high.max(y)))
        })
    }

    fn across(y: f64) -> Track {
        track(&[(5.0, y), (25.0, y)])
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.03
    }

    #[test]
    fn a_track_alone_grows_as_far_as_it_may() {
        let grown = grown_with(Vec::new(), &[across(10.0)], WIDE, &[], &[]);
        let (low, high) = span(&grown, 0, 15.0).unwrap();
        // The track is 0.2 wide.
        assert!(near(low, 8.9) && near(high, 11.1), "{low} {high}");
    }

    #[test]
    fn neighbours_share_the_space_between_them_evenly() {
        // A thin one and a thick one, 2 mm from edge to edge.
        let mut thick = across(12.6);
        thick.width = 1.0;
        let grown = grown_with(Vec::new(), &[across(10.0), thick], FILL, &[], &[]);
        let (_, top) = span(&grown, 0, 15.0).unwrap();
        let (bottom, _) = span(&grown, 1, 15.0).unwrap();
        assert!(near(top - 10.1, 12.1 - bottom), "{top} {bottom}");
        assert!(bottom - top >= GAP && bottom - top < GAP + 0.1);
    }

    #[test]
    fn the_middle_of_three_grows_too() {
        let tracks = [across(9.0), across(10.0), across(11.0)];
        let grown = grown_with(Vec::new(), &tracks, FILL, &[], &[]);
        let (low, high) = span(&grown, 1, 15.0).unwrap();
        assert!(near(low, 9.6) && near(high, 10.4), "{low} {high}");
        // The outer two have the rest of the board, but for its edge.
        let edge = FabLimits::default().edge;
        let (low, _) = span(&grown, 0, 15.0).unwrap();
        assert!(near(low, edge + SPARE), "{low}");
    }

    #[test]
    fn a_held_net_keeps_its_width_and_its_gap() {
        let tracks = [across(10.0), across(11.0)];
        let grown = grown_with(Vec::new(), &tracks, WIDE, &[1], &[]);
        assert!(span(&grown, 1, 15.0).is_none());
        let (_, high) = span(&grown, 0, 15.0).unwrap();
        assert!(near(high, 10.9 - GAP - SPARE), "{high}");
    }

    #[test]
    fn pads_keep_a_gap_round_them_their_own_nets_too() {
        for net in [0, 1] {
            let pads = vec![pad("P", 15.0, 11.0, net)];
            let grown = grown_with(pads, &[across(10.0)], FILL, &[], &[]);
            let centre = Pt::new(15.0, 11.0);
            let sides = grown[0].shapes.iter().flatten().flat_map(|c| ring(c));
            let least = sides
                .map(|(a, b)| Geometry::distance_to_segment(centre, a, b))
                .fold(f64::MAX, f64::min);
            assert!((0.0..0.1).contains(&(least - 0.5 - GAP)), "{least}");
        }
    }

    #[test]
    fn a_pour_is_grown_up_to_but_not_into() {
        let shape = [(0.5, 10.6), (29.5, 10.6), (29.5, 19.5), (0.5, 19.5)];
        let fill = |net| Fill {
            zone: uuid::Uuid::nil(),
            layer: CopperLayer::Top,
            net: Some(net),
            priority: 0,
            shapes: vec![vec![shape.map(|(x, y)| Pt::new(x, y)).to_vec()]],
            islands: 0,
            area: 0.0,
        };
        let top = |net| {
            let grown = grown_with(Vec::new(), &[across(10.0)], FILL, &[], &[fill(net)]);
            span(&grown, 0, 15.0).unwrap().1
        };
        let other = top(1);
        assert!(near(other, 10.6 - GAP - SPARE), "{other}");
        // Into its own net's, so they join.
        let own = top(0);
        assert!(own > 10.6 && own < 11.2, "{own}");
    }

    #[test]
    fn a_line_is_thinned_but_stays_where_it_was() {
        let round: Vec<Pt> = (0..=200)
            .map(|i| Pt::polar(5.0, f64::from(i) * 0.01))
            .collect();
        let thin = thinned(&round);
        assert!(thin.len() < 40 && thin[0] == round[0] && thin.last() == round.last());
        let off = |p: &Pt| Geometry::distance_to_ring(*p, &thin);
        assert!(round.iter().map(off).all(|d| d <= THIN));
        assert!(thinned(&[]).is_empty());
    }
}
