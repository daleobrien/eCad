//! A track laid along a lane ([`Neaten::lane`]): lines beside its neighbours, a
//! few gaps off, and those through its own ends and pieces, are crossed with
//! each other ([`Lanes`]). The shortest way along them is found with track by
//! itself costing more than track in company, at a few prices. The way that
//! leaves the board neatest is taken.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

use super::super::{copper_near, Neaten, Round};
use super::{spent, Spare};
use crate::fast_hash::FastMap;
use crate::geometry::{path_length, segment_distance, Pt, Rect};
use crate::neat::{bounds, marks, reach, Marks};
use crate::suggest::cost::bends;
use crate::tuning;

/// How far from a track a lane may take it, millimetres.
pub(super) const LANE_REACH: f64 = 3.0;
/// The gaps lanes leave to a neighbour, millimetres.
const GAPS: [f64; 3] = [0.25, 0.5, 0.8];
/// A neighbour this near is company, millimetres.
const COMPANY: f64 = 1.0;
/// What a millimetre by itself costs on top of its length: a way is looked for
/// at each.
const ALONE: [f64; 3] = [0.3, 1.0, 3.0];
/// The most of the nearest neighbours' pieces lanes are drawn beside.
const NEIGHBOURS: usize = 16;
/// A neighbour's piece shorter than this has no lane, millimetres.
const SHORT: f64 = 0.5;
/// How often along a piece its company is looked for, millimetres.
const STEP: f64 = 0.5;
/// The most places looked at for one way.
const MOST_PLACES: usize = 20_000;
/// The least the board's neatness has to gain, after what it costs.
const LEAST: f64 = 1e-5;
/// Rounding let by in a length, millimetres.
const SAME: f64 = 1e-6;

/// What came of trying a track along lanes.
pub(super) enum Laned {
    Moved,
    /// The most a price could have been for one of its ways to be taken.
    Stayed {
        worth: f64,
    },
}

/// A piece of a neighbour, and half its width.
type Beside = (Pt, Pt, f64);

/// Lines to run along, and where they cross.
struct Lanes {
    /// The track's start, its end, then where lines cross.
    nodes: Vec<Pt>,
    /// For each node, the lines through it and its place on each.
    on: Vec<Vec<(usize, usize)>>,
    /// Each line's direction (0 to 3) and nodes, in order along it.
    lines: Vec<(usize, Vec<usize>)>,
    beside: Vec<Beside>,
}

/// The eight ways, 45° apart.
fn way(d: usize) -> Pt {
    const H: f64 = FRAC_1_SQRT_2;
    [
        Pt::new(1.0, 0.0),
        Pt::new(H, H),
        Pt::new(0.0, 1.0),
        Pt::new(-H, H),
        Pt::new(-1.0, 0.0),
        Pt::new(-H, -H),
        Pt::new(0.0, -1.0),
        Pt::new(H, -H),
    ][d]
}

/// Which of the first four ways runs along the piece from `p` to `q`, either
/// way round.
fn along(p: Pt, q: Pt) -> Option<usize> {
    let unit = (q - p).unit()?;
    (0..4).find(|&d| cross(way(d), unit).abs() < 1e-3)
}

fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}

/// The shortest there is from `a` to `b` in 45° pieces.
fn shortest(a: Pt, b: Pt) -> f64 {
    let (dx, dy) = ((a.x - b.x).abs(), (a.y - b.y).abs());
    dx.max(dy) + (SQRT_2 - 1.0) * dx.min(dy)
}

impl Neaten {
    /// Track `t` of route `r` laid along lanes, where the board is neater by
    /// enough for the length and bends that takes at `price`. The length comes
    /// out of `spare`.
    pub(super) fn lane(&mut self, r: usize, t: usize, price: f64, spare: &mut Spare) -> Laned {
        let no_way = Laned::Stayed { worth: 0.0 };
        let given = self.router.copper().tracks[t].points.clone();
        let was_long = path_length(&given);
        if given.len() < 2 || was_long < 1.0 || given[0].distance(given[given.len() - 1]) < 1e-3 {
            return no_way;
        }
        let mut round = self.round_in(t, LANE_REACH);
        let lanes = Lanes::new(&round, bounds(&given).inset(LANE_REACH));
        if lanes.beside.is_empty() {
            return no_way;
        }
        let left = spare.left.max(0.0) + SAME;
        let ways = self.ways(t, &round, &lanes, was_long + left);
        // Only the stretch that differs in any of them, and what can see it.
        let differs = ways.iter().map(|w| differing(&given, w));
        let Some(differs) = differs.reduce(|a, b| a.union(b)) else {
            return no_way;
        };
        let look = differs.inset(reach());
        let (mut local, which) = copper_near(&round.copper, look.inset(reach()), None);
        let Some(at) = which.iter().position(|&i| i == round.at) else {
            return no_way;
        };
        let (had, now) = (self.bends_with(r, t, &given), self.marks.neatness().sum());
        let mut was: Option<Marks> = None;
        let mut worth: f64 = 0.0;
        let mut best: Option<(f64, Vec<Pt>, Marks, f64)> = None;
        for points in ways {
            let has = self.bends_with(r, t, &points);
            let extra = path_length(&points) - was_long;
            let worse = has.1 > had.1 || extra > left || round.spoils(&points);
            if worse || !self.fits(t, &round, &points) {
                continue;
            }
            let was = *was.get_or_insert_with(|| marks(&local, Some(look)));
            local.tracks[at].points.clone_from(&points);
            let after = self.marks.changed(&was, &marks(&local, Some(look)));
            let neater = now - after.neatness().sum();
            let spent = spent(extra, has.0 as i64 - had.0 as i64);
            if neater > LEAST {
                worth = worth.max((neater - LEAST) * spare.whole / spent.max(1e-9));
            }
            let gain = neater - price * spent / spare.whole;
            if gain > best.as_ref().map_or(LEAST, |b| b.0) {
                best = Some((gain, points, after, extra));
            }
        }
        let Some((_, points, after, extra)) = best else {
            return Laned::Stayed { worth };
        };
        spare.left -= extra;
        let track = &mut round.copper.tracks[round.at];
        track.points.clone_from(&points);
        self.marks = after;
        self.router.shift(std::slice::from_ref(track), &[]);
        self.moved.insert(track.id, points);
        Laned::Moved
    }

    /// The bends in route `r`, and the sharp ones, with track `t` at `points`.
    fn bends_with(&self, r: usize, t: usize, points: &[Pt]) -> (usize, usize) {
        let tracks = &self.router.copper().tracks;
        let own = self.routes[r].iter().map(|&i| {
            let mut track = tracks[i].clone();
            if i == t {
                track.points = points.to_vec();
            }
            track
        });
        bends(&own.collect::<Vec<_>>())
    }

    /// The other ways track `t` could go along `lanes`, none longer than
    /// `longest`.
    fn ways(&self, t: usize, round: &Round, lanes: &Lanes, longest: f64) -> Vec<Vec<Pt>> {
        let track = &round.copper.tracks[round.at];
        let to = lanes.nodes[1];
        // Whether each piece is clear, kept from one price to the next.
        let mut known: FastMap<(usize, usize), bool> = FastMap::default();
        let mut open = |n: usize, m: usize| {
            *known
                .entry((n.min(m), n.max(m)))
                .or_insert_with(|| self.clear(t, round, &[lanes.nodes[n], lanes.nodes[m]], to))
        };
        let same = |a: &[Pt], b: &[Pt]| {
            a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.distance(*q) < SAME)
        };
        let mut ways: Vec<Vec<Pt>> = Vec::new();
        for alone in ALONE {
            let Some(found) = lanes.way(track.width / 2.0, alone, longest, &mut open) else {
                continue;
            };
            if !same(&track.points, &found) && !ways.iter().any(|w| same(w, &found)) {
                ways.push(found);
            }
        }
        ways
    }
}

/// The box round where two ways between the same ends differ, from the corner
/// before to the one after.
fn differing(a: &[Pt], b: &[Pt]) -> Rect {
    let same = |(p, q): &(&Pt, &Pt)| p.distance(**q) < 1e-9;
    let head = a.iter().zip(b).take_while(same).count();
    let tail = a.iter().rev().zip(b.iter().rev()).take_while(same).count();
    let of = |w: &[Pt]| {
        let last = w.len() - 1;
        let from = head.saturating_sub(1).min(last);
        let to = w.len() - tail.saturating_sub(1).min(last - from);
        bounds(&w[from..to.max(from + 1)])
    };
    of(a).union(of(b))
}

impl Lanes {
    /// Those for the track of `round`, crossing in `area`.
    fn new(round: &Round, area: Rect) -> Self {
        let track = &round.copper.tracks[round.at];
        let ends = [track.points[0], track.points[track.points.len() - 1]];
        let beside = neighbours(round);
        // Each line as a way and how far off the origin.
        let mut lines: Vec<(usize, f64)> = Vec::new();
        let mut add = |d: usize, off: f64| {
            if !lines.iter().any(|l| l.0 == d && (l.1 - off).abs() < 1e-4) {
                lines.push((d, off));
            }
        };
        for end in ends {
            for d in 0..4 {
                add(d, cross(way(d), end));
            }
        }
        for w in track.points.windows(2) {
            if let Some(d) = along(w[0], w[1]) {
                add(d, cross(way(d), w[0]));
            }
        }
        for (p, q, theirs) in beside.iter().take(NEIGHBOURS) {
            if let Some(d) = along(*p, *q) {
                for gap in GAPS {
                    let off = track.width / 2.0 + theirs + gap;
                    add(d, cross(way(d), *p) + off);
                    add(d, cross(way(d), *p) - off);
                }
            }
        }
        Self::crossed(&lines, ends, area, beside)
    }

    /// `lines` with the places they cross in `area`, and the track's `ends`.
    fn crossed(lines: &[(usize, f64)], ends: [Pt; 2], area: Rect, beside: Vec<Beside>) -> Self {
        let mut nodes = ends.to_vec();
        let key = |p: Pt| ((p.x * 1e5).round() as i64, (p.y * 1e5).round() as i64);
        let mut at: FastMap<(i64, i64), usize> = FastMap::default();
        at.extend(ends.iter().enumerate().map(|(n, end)| (key(*end), n)));
        let mut through: Vec<Vec<usize>> = vec![Vec::new(); lines.len()];
        for (i, (d, off)) in lines.iter().enumerate() {
            for (n, end) in ends.iter().enumerate() {
                if (cross(way(*d), *end) - off).abs() < SAME {
                    through[i].push(n);
                }
            }
            for (j, (e, other)) in lines.iter().enumerate().skip(i + 1) {
                if d == e {
                    continue;
                }
                // Where cross(u, p) is `off` and cross(v, p) is `other`.
                let (u, v) = (way(*d), way(*e));
                let det = cross(u, v);
                let x = (v.x * off - u.x * other) / det;
                let p = Pt::new(x, (v.y * off - u.y * other) / det);
                if !area.contains(p) {
                    continue;
                }
                let end = ends.iter().position(|end| p.distance(*end) < 2e-4);
                let n = end.unwrap_or_else(|| {
                    *at.entry(key(p)).or_insert_with(|| {
                        nodes.push(p);
                        nodes.len() - 1
                    })
                });
                through[i].push(n);
                through[j].push(n);
            }
        }
        let mut on = vec![Vec::new(); nodes.len()];
        let lines = lines.iter().zip(through).enumerate();
        let lines = lines
            .map(|(i, ((d, _), mut list))| {
                let far = |n: &usize| nodes[*n].dot(way(*d));
                list.sort_by(|a, b| far(a).total_cmp(&far(b)).then(a.cmp(b)));
                list.dedup();
                for (place, n) in list.iter().enumerate() {
                    on[*n].push((i, place));
                }
                (*d, list)
            })
            .collect();
        Self {
            nodes,
            on,
            lines,
            beside,
        }
    }

    /// The cheapest way from the first node to the second for a track `half`
    /// either side, a millimetre by itself costing `alone` more, no longer
    /// than `longest`, along pieces between nodes that are `open`. It turns
    /// 45° at a time.
    fn way(
        &self,
        half: f64,
        alone: f64,
        longest: f64,
        open: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Option<Vec<Pt>> {
        // A place is a node and the way into it, 0 to 7, or 8 at the start.
        const WAYS: usize = 9;
        const START: usize = 8;
        let bend = tuning::current().bundle.bend_mm;
        let to = self.nodes[1];
        let places = self.nodes.len() * WAYS;
        let mut cost = vec![f64::INFINITY; places];
        let mut long = vec![0.0; places];
        let mut from: Vec<Option<usize>> = vec![None; places];
        let mut closed = vec![false; places];
        let mut heap = BinaryHeap::from([(Reverse(0), START)]);
        cost[START] = 0.0;
        let mut looked = 0;
        let mut at = loop {
            let (_, place) = heap.pop()?;
            if std::mem::replace(&mut closed[place], true) {
                continue;
            }
            let (n, d) = (place / WAYS, place % WAYS);
            if n == 1 {
                break place;
            }
            looked += 1;
            if looked > MOST_PLACES {
                return None;
            }
            for &(line, i) in &self.on[n] {
                let (k, list) = &self.lines[line];
                for (out, next) in [(*k, i.checked_add(1)), (k + 4, i.checked_sub(1))] {
                    let Some(&m) = next.and_then(|i| list.get(i)) else {
                        continue;
                    };
                    let turns = d != START && d != out;
                    if turns && !matches!((out + 8 - d) % 8, 1 | 7) {
                        continue;
                    }
                    let next = m * WAYS + out;
                    let (p, q) = (self.nodes[n], self.nodes[m]);
                    let step = p.distance(q);
                    let far = long[place] + step;
                    if closed[next] || far + shortest(q, to) > longest || !open(n, m) {
                        continue;
                    }
                    let by_itself = 1.0 - self.company(p, q, *k, half);
                    let turn = if turns { bend } else { 0.0 };
                    let total = cost[place] + step * (1.0 + alone * by_itself) + turn;
                    if total < cost[next] - 1e-12 {
                        (cost[next], long[next], from[next]) = (total, far, Some(place));
                        // Costs are never negative, so their bits are in order.
                        heap.push((Reverse((total + shortest(q, to)).to_bits()), next));
                    }
                }
            }
        };
        let mut points = vec![to];
        while let Some(before) = from[at] {
            // Straight on there's no corner.
            if before % WAYS != at % WAYS {
                points.push(self.nodes[before / WAYS]);
            }
            at = before;
        }
        points.reverse();
        Some(points)
    }

    /// The share of the piece from `p` to `q`, along way `d`, with a neighbour
    /// that runs with it near.
    fn company(&self, p: Pt, q: Pt, d: usize, half: f64) -> f64 {
        let u = way(d);
        let steps = (p.distance(q) / STEP).ceil().max(1.0) as usize;
        let with = |(a, b, _): &&Beside| (*b - *a).unit().is_some_and(|v| cross(u, v).abs() < 0.05);
        let near: Vec<&Beside> = self.beside.iter().filter(with).collect();
        let accompanied = |i: &usize| {
            let at = p + (q - p) * ((*i as f64 + 0.5) / steps as f64);
            let along = at.dot(u);
            near.iter().any(|(a, b, theirs)| {
                let (x, y) = (a.dot(u), b.dot(u));
                along >= x.min(y)
                    && along <= x.max(y)
                    && cross(u, at - *a).abs() - half - theirs <= COMPANY + SAME
            })
        };
        (0..steps).filter(accompanied).count() as f64 / steps as f64
    }
}

/// The pieces of other nets' tracks near the track of `round`, on its layer, the
/// nearest first.
fn neighbours(round: &Round) -> Vec<Beside> {
    let copper = &round.copper;
    let track = &copper.tracks[round.at];
    let nets = copper.net_of_group();
    let group = |i: usize| copper.group[copper.track_base() + i];
    let own = group(round.at);
    let net = nets.get(&own);
    let mut found: Vec<(f64, Beside)> = Vec::new();
    for (i, other) in copper.tracks.iter().enumerate() {
        let same_net = net.is_some() && nets.get(&group(i)) == net;
        if other.layer != track.layer || group(i) == own || same_net {
            continue;
        }
        for w in other.points.windows(2) {
            if w[0].distance(w[1]) < SHORT {
                continue;
            }
            let pieces = track.points.windows(2);
            let off = pieces
                .map(|p| segment_distance(p[0], p[1], w[0], w[1]))
                .fold(f64::INFINITY, f64::min);
            if off < LANE_REACH + 1.0 {
                found.push((off, (w[0], w[1], other.width / 2.0)));
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|f| f.1).collect()
}
