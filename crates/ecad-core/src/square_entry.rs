//! Tracks that meet pads and vias square: part of the rounded-corners finish
//! ([`crate::corners`]), done before the arcs. A track whose last bend is at
//! a pad's edge, or under it, crosses the edge on a slant. Its bend is moved
//! out along the track, so it goes straight out from the pad, across the
//! edge at a right angle, and turns once it's clear of it. Between a pad and
//! a via close by it goes straight from one to the other.
//!
//! A pad is taken as a core and all within `edge` of it: a round pad's or a
//! via's core is its middle, so square to its edge is straight at its middle.
//! Of a pad with straight sides it's the pad drawn in on every side, so a
//! track may leave anywhere along a side but its very ends. One going off by a
//! corner leaves from the side's end, then crosses to its line.
//!
//! The saved tracks stay as they are. One is left on its slant where the way
//! out would come too near other copper or the board's edge, where its own
//! net's copper joins the piece that would go, and at a polygon pad.

use crate::board::{CopperLayer, Track};
use crate::board_copper::{layer_bit, BoardCopper, PadSite};
use crate::copper_index::Item;
use crate::corners::clear_of_edge;
use crate::geometry::{path_length, Geometry, Pt, Rect};
use crate::route::{Router, Start};
use crate::rules::NetLimits;

/// How far off a right angle a track may be and be left alone, as a cosine:
/// 10°.
const SQUARE: f64 = 0.985;
/// The same for one that's moved, off the side it leaves by.
const EXACT: f64 = 0.9999;
/// How far past the pad's edge a track goes straight, in its widths.
const STRAIGHT: f64 = 1.0;
/// The sharpest turn in a way out by a side's end, as a cosine: 70°.
const SHARPEST: f64 = 0.342;
/// What each track width of such a way costs, against radians turned.
const FURTHER: f64 = 0.01;
/// How far apart the places tried for the bend are, in track widths, and how
/// many are.
const STEP: f64 = 0.5;
const STEPS: usize = 24;
/// How far in from a side's end a track may leave it, in its widths.
const INSET: f64 = 0.75;
/// The most the track turns there, as a cosine: the first that finds a place.
const TURNS: [f64; 3] = [0.7, 0.35, 0.0];
/// A track no longer than this between two pads or vias, in its widths, may
/// go straight from one to the other.
const DIRECT: f64 = 14.0;
/// Rounding, millimetres.
const NEAR: f64 = 1e-6;

/// A pad or via a track ends on.
struct Landing {
    item: Item,
    middle: Pt,
    /// The core's half width and height, along `along` and across it.
    half: (f64, f64),
    along: Pt,
    /// How far its copper's edge is from its core.
    edge: f64,
    /// It has straight sides, which a track leaves at a right angle, even by
    /// a corner; not so a round pad, a via or an oval.
    sides: bool,
}

impl Landing {
    fn round(item: Item, middle: Pt, edge: f64) -> Self {
        Self {
            item,
            middle,
            half: (0.0, 0.0),
            along: Pt::new(1.0, 0.0),
            edge,
            sides: false,
        }
    }

    /// `pad`, for a track `width` wide; `None` for a polygon pad.
    fn pad(index: usize, pad: &PadSite, width: f64) -> Option<Self> {
        let item = Item::Pad(index);
        if !pad.polygon.is_empty() {
            return None;
        }
        if pad.corners.is_none() {
            return Some(Self::round(item, pad.center, pad.radius));
        }
        let (w, h) = (pad.size.0 / 2.0, pad.size.1 / 2.0);
        let edge = pad.rounding().max(width * INSET).min(w).min(h);
        Some(Self {
            half: (w - edge, h - edge),
            along: Pt::polar(1.0, pad.rotation),
            sides: pad.rounding() < w.min(h) - NEAR,
            ..Self::round(item, pad.center, edge)
        })
    }

    /// The point of its core nearest `p`.
    fn nearest(&self, p: Pt) -> Pt {
        let (u, v) = (self.along, Pt::new(-self.along.y, self.along.x));
        let off = p - self.middle;
        let x = off.dot(u).clamp(-self.half.0, self.half.0);
        let y = off.dot(v).clamp(-self.half.1, self.half.1);
        self.middle + u * x + v * y
    }

    /// How far `p` is from its edge, less than 0 inside.
    fn off(&self, p: Pt) -> f64 {
        self.nearest(p).distance(p) - self.edge
    }

    /// Where `from`–`to` crosses its edge, from inside it to outside.
    fn crossed(&self, from: Pt, to: Pt) -> Pt {
        let (mut a, mut b) = (from, to);
        for _ in 0..40 {
            let middle = (a + b) * 0.5;
            if self.off(middle) > 0.0 {
                b = middle;
            } else {
                a = middle;
            }
        }
        b
    }

    /// Whether `way` is at a right angle to one of its sides, to within
    /// `least`, a cosine; any way is when it has none.
    fn by_a_side(&self, way: Pt, least: f64) -> bool {
        let across = Pt::new(-self.along.y, self.along.x);
        !self.sides || way.dot(self.along).abs() >= least || way.dot(across).abs() >= least
    }

    /// Whether a track `width` wide along `points`, from it, crosses its edge
    /// square and goes straight on far enough.
    fn square(&self, points: &[Pt], width: f64) -> bool {
        let clear = width * STRAIGHT;
        points.windows(2).all(|w| {
            // Pieces all under it or all past it don't matter, but one that
            // starts past the edge and not yet clear of it is a bend there.
            let (a, b) = (self.off(w[0]), self.off(w[1]));
            if b <= NEAR || a >= clear - NEAR {
                return true;
            }
            let at = self.crossed(w[0], w[1]);
            let (Some(way), Some(out)) = ((w[1] - w[0]).unit(), (at - self.nearest(at)).unit())
            else {
                return true;
            };
            a <= NEAR && b >= clear - NEAR && way.dot(out) >= SQUARE && self.by_a_side(way, SQUARE)
        })
    }
}

/// `copper` with its tracks' ends square to the pads and vias they're on,
/// where they weren't and can be, inside `outline`; and which tracks changed.
pub(crate) fn squared(
    copper: &BoardCopper,
    limits: &NetLimits,
    outline: &[Pt],
) -> (BoardCopper, Vec<usize>) {
    let slanted: Vec<usize> = (0..copper.tracks.len())
        .filter(|&t| {
            let slants =
                |piece: &Vec<Pt>| ends(copper, t, piece).iter().flatten().any(|(_, ok)| !ok);
            stretches(copper, t).iter().any(slants)
        })
        .collect();
    let mut out = copper.clone();
    let mut changed = Vec::new();
    if slanted.is_empty() {
        return (out, changed);
    }
    let nets = copper.net_of_group();
    let board = Board {
        router: Router::from_parts(copper.clone(), limits.clone(), Vec::new()),
        outline,
        edge: limits.fab.edge,
    };
    let start_of = |t: usize| {
        let group = copper.group[copper.track_base() + t];
        Start {
            group: Some(group),
            net: nets.get(&group).copied(),
        }
    };
    for t in slanted {
        if let Some(points) = board.track(copper, t, start_of(t)) {
            out.tracks[t].points = points;
            changed.push(t);
        }
    }
    // Each kept clear of where the others were: those too near where another
    // now goes are put back, until none is.
    loop {
        let router = Router::from_parts(out.clone(), limits.clone(), Vec::new());
        let clear = |t: usize| {
            let (track, was) = (&out.tracks[t], &copper.tracks[t]);
            let clash = |track: &Track| {
                let points = &track.points;
                let (half, last) = (track.width / 2.0, points[points.len() - 1]);
                router.in_the_way(start_of(t), track.layer, half, points[0], points, last)
            };
            // One in the way as it was is no worse for being square.
            clash(track).is_none() || clash(was).is_some()
        };
        let (kept, back): (Vec<usize>, Vec<usize>) = changed.iter().partition(|&&t| clear(t));
        if back.is_empty() {
            return (out, changed);
        }
        for t in back {
            out.tracks[t].points.clone_from(&copper.tracks[t].points);
        }
        changed = kept;
    }
}

/// Track `t`'s points, cut where it bends on a pad or via it goes through:
/// there it's an end of each stretch. A cut's point is in both.
fn stretches(copper: &BoardCopper, t: usize) -> Vec<Vec<Pt>> {
    let mut points = copper.tracks[t].points.clone();
    points.dedup_by(|a, b| a.distance(*b) < NEAR);
    let on: Vec<Option<Landing>> = points.iter().map(|p| landing(copper, t, *p)).collect();
    let item = |v: usize| on[v].as_ref().map(|on| on.item);
    let mut cuts = Vec::new();
    let mut from = 0;
    // Bends one after another on the same pad: the one nearest its middle.
    while from < points.len() {
        let mut to = from + 1;
        while to < points.len() && item(to) == item(from) {
            to += 1;
        }
        if let Some(on) = on[from].as_ref().filter(|_| from > 0 && to < points.len()) {
            let off = |v: &usize| points[*v].distance(on.middle);
            cuts.extend((from..to).min_by(|a, b| off(a).total_cmp(&off(b))));
        }
        from = to;
    }
    let mut out = Vec::new();
    let mut from = 0;
    for to in cuts.into_iter().chain([points.len().saturating_sub(1)]) {
        out.push(points[from..=to].to_vec());
        from = to;
    }
    out
}

/// What track `t`'s stretch along `points` is on at its start and its end,
/// and whether it leaves it square.
fn ends(copper: &BoardCopper, t: usize, points: &[Pt]) -> [Option<(Landing, bool)>; 2] {
    let from = |points: &[Pt]| {
        if points.len() < 2 {
            return None;
        }
        let on = landing(copper, t, points[0])?;
        let square = on.square(points, copper.tracks[t].width);
        Some((on, square))
    };
    let back: Vec<Pt> = points.iter().rev().copied().collect();
    [from(points), from(&back)]
}

/// How much of `at`–`next`, an end of track `t`, is under the pad or via it's
/// on.
pub(crate) fn under(copper: &BoardCopper, t: usize, at: Pt, next: Pt) -> Option<f64> {
    let on = landing(copper, t, at)?;
    Some(at.distance(on.crossed(at, next)))
}

/// The pad or via of its own that track `t` ends on at `at`.
fn landing(copper: &BoardCopper, t: usize, at: Pt) -> Option<Landing> {
    let track = &copper.tracks[t];
    let group = copper.group[copper.track_base() + t];
    let pad = copper.pads.iter().enumerate().find(|(p, pad)| {
        copper.group[*p] == group && !pad.unplated && pad.has_layer(track.layer) && pad.contains(at)
    });
    if let Some((p, pad)) = pad {
        return Landing::pad(p, pad, track.width);
    }
    let base = copper.track_base() + copper.tracks.len();
    let via = copper.vias.iter().enumerate().find(|(v, via)| {
        copper.group[base + v] == group
            && via.on(track.layer)
            && via.at.distance(at) <= via.diameter / 2.0
    });
    via.map(|(v, via)| Landing::round(Item::Via(v), via.at, via.diameter / 2.0))
}

/// The board a track's new way has to fit on.
struct Board<'a> {
    router: Router,
    outline: &'a [Pt],
    edge: f64,
}

/// A track being changed.
struct Moving {
    t: usize,
    layer: CopperLayer,
    width: f64,
    start: Start,
}

impl Board<'_> {
    /// Track `t` with its slanted ends square, those that can be.
    fn track(&self, copper: &BoardCopper, t: usize, start: Start) -> Option<Vec<Pt>> {
        let track = &copper.tracks[t];
        let moving = Moving {
            t,
            layer: track.layer,
            width: track.width,
            start,
        };
        let mut changed = false;
        let mut out: Vec<Pt> = Vec::new();
        for piece in stretches(copper, t) {
            let way = self.stretch(copper, &moving, &piece);
            changed |= way.is_some();
            out.extend(way.unwrap_or(piece));
        }
        out.dedup_by(|a, b| a.distance(*b) < NEAR);
        changed.then_some(out)
    }

    /// One of its stretches, along `points`, with its slanted ends square.
    fn stretch(&self, copper: &BoardCopper, moving: &Moving, points: &[Pt]) -> Option<Vec<Pt>> {
        let [first, last] = ends(copper, moving.t, points);
        let slanted = |end: &Option<(Landing, bool)>| end.as_ref().is_some_and(|(_, ok)| !ok);
        if !slanted(&first) && !slanted(&last) {
            return None;
        }
        let mut points = points.to_vec();
        if let (Some((a, _)), Some((b, _))) = (&first, &last) {
            if let Some(way) = self.direct(moving, &points, a, b) {
                return Some(way);
            }
        }
        let mut changed = false;
        let sides = [(&first, &last), (&last, &first)];
        for (here, there) in sides {
            if let Some((here, false)) = here {
                let there = there.as_ref().map(|(on, _)| on);
                if let Some(way) = self.end(moving, &points, here, there) {
                    points = way;
                    changed = true;
                }
            }
            points.reverse();
        }
        changed.then_some(points)
    }

    /// Straight from `a` to `b`, for a short track between them.
    fn direct(&self, moving: &Moving, points: &[Pt], a: &Landing, b: &Landing) -> Option<Vec<Pt>> {
        if a.item == b.item || path_length(points) > moving.width * DIRECT {
            return None;
        }
        let from = a.nearest(b.middle);
        let to = b.nearest(from);
        let way = vec![a.nearest(to), to];
        let back = [way[1], way[0]];
        let line = (to - way[0]).unit()?;
        let fits = a.by_a_side(line, EXACT)
            && b.by_a_side(line, EXACT)
            && a.square(&way, moving.width)
            && b.square(&back, moving.width)
            && self.free(moving, points, &way, &[a, b]);
        fits.then_some(way)
    }

    /// `points`, which start on `here`, leaving it square: straight out to
    /// the first place along them it can turn onto them.
    fn end(
        &self,
        moving: &Moving,
        points: &[Pt],
        here: &Landing,
        there: Option<&Landing>,
    ) -> Option<Vec<Pt>> {
        let width = moving.width;
        let clear = width * STRAIGHT;
        let mut places: Vec<(usize, Pt)> = Vec::new();
        for (i, w) in points.windows(2).enumerate() {
            let length = w[0].distance(w[1]);
            let steps = (length / (width * STEP)).ceil() as usize;
            for k in 0..steps {
                let p = w[0] + (w[1] - w[0]) * (k as f64 / steps as f64);
                let past = here.off(p) >= clear - NEAR;
                if past && there.is_none_or(|on| on.off(p) >= clear - NEAR) {
                    places.push((i, p));
                }
            }
            if places.len() >= STEPS {
                break;
            }
        }
        let onto = |i: usize, p: Pt, new: Vec<Pt>| {
            let mut old = points[..=i].to_vec();
            old.push(p);
            if !here.square(&new, width) || !self.free(moving, &old, &new, &[here]) {
                return None;
            }
            let mut way = new;
            way.extend(&points[i + 1..]);
            way.dedup_by(|a, b| a.distance(*b) < NEAR);
            Some(way)
        };
        let places = || places.iter().take(STEPS).copied();
        let one_bend = TURNS.iter().find_map(|least| {
            places().find_map(|(i, p)| {
                let from = here.nearest(p);
                let (out, on) = ((p - from).unit()?, (points[i + 1] - p).unit()?);
                if out.dot(on) < *least || !here.by_a_side(out, EXACT) {
                    return None;
                }
                onto(i, p, vec![from, p])
            })
        });
        if one_bend.is_some() || !here.sides {
            return one_bend;
        }
        // By a corner nothing on its line is straight out from a side: out
        // from the side's end, then over to the line.
        let across = Pt::new(-here.along.y, here.along.x);
        let mut ways: Vec<(f64, usize, Pt, Vec<Pt>)> = Vec::new();
        for (i, p) in places() {
            let from = here.nearest(p);
            for side in [here.along, across] {
                let side = if side.dot(p - from) < 0.0 {
                    -side
                } else {
                    side
                };
                let new = vec![from, from + side * (here.edge + clear), p];
                let mut way = new.clone();
                way.extend(&points[i + 1..]);
                if let Some(turned) = turned(&way) {
                    ways.push((turned + FURTHER * path_length(&new) / width, i, p, new));
                }
            }
        }
        ways.sort_by(|a, b| a.0.total_cmp(&b.0));
        ways.into_iter().find_map(|(_, i, p, new)| onto(i, p, new))
    }

    /// Whether the track may go along `new` in place of `old`: clear of other
    /// nets and the board's edge, with none of its own net's copper on
    /// either past what it lands `on`.
    fn free(&self, moving: &Moving, old: &[Pt], new: &[Pt], on: &[&Landing]) -> bool {
        let half = moving.width / 2.0;
        let clear = self
            .router
            .in_the_way(
                moving.start,
                moving.layer,
                half,
                new[0],
                &new[1..],
                new[new.len() - 1],
            )
            .is_none();
        clear
            && clear_of_edge(self.outline, new, half + self.edge)
            && !self.joined(moving, old, on)
            && !self.joined(moving, new, on)
    }

    /// Whether other copper of its own net is joined to a track along
    /// `points`, outside what it lands `on`: a pad or via on it, or a track
    /// that ends on it or crosses it. One only beside it, on its way to the
    /// same pad, isn't.
    fn joined(&self, moving: &Moving, points: &[Pt], on: &[&Landing]) -> bool {
        let half = moving.width / 2.0;
        // Under what it lands on, others may be too.
        let index = self.router.index();
        let past = |p: Pt| on.iter().all(|on| on.off(p) > 0.0);
        points.windows(2).any(|w| {
            let (a, b) = (w[0], w[1]);
            let area = Rect::from_corners(a, b).inset(half);
            let near = index.near(layer_bit(moving.layer), area);
            near.into_iter()
                .map(|s| &index.shapes[s])
                .filter(|shape| moving.start.owns(shape))
                .filter(|shape| on.iter().all(|on| on.item != shape.item))
                .any(|shape| match shape.item {
                    Item::Track { track, .. } if track == moving.t => false,
                    Item::Track { track, piece } => {
                        let points = &self.router.copper().tracks[track].points;
                        let (p, q) = (points[piece], points[piece + 1]);
                        let ends = [(p, piece == 0), (q, piece + 2 == points.len())];
                        ends.iter().any(|&(p, end)| {
                            end && past(p) && Geometry::distance_to_segment(p, a, b) <= half
                        }) || crossing(a, b, p, q).is_some_and(past)
                    }
                    _ => shape.distance_to_segment(a, b) <= half,
                })
        })
    }
}

/// How far a track along `points` turns in all, radians; `None` when one of
/// its first two turns is too sharp.
fn turned(points: &[Pt]) -> Option<f64> {
    let mut points = points.to_vec();
    points.dedup_by(|a, b| a.distance(*b) < NEAR);
    let mut total = 0.0;
    for (i, w) in points.windows(3).enumerate() {
        let on = (w[1] - w[0]).unit()?.dot((w[2] - w[1]).unit()?);
        if i < 2 && on < SHARPEST {
            return None;
        }
        total += on.clamp(-1.0, 1.0).acos();
    }
    Some(total)
}

/// Where `a`–`b` and `c`–`d` cross.
fn crossing(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<Pt> {
    let (u, v, w) = (b - a, d - c, c - a);
    let across = u.x * v.y - u.y * v.x;
    if across.abs() < 1e-12 {
        return None;
    }
    let s = (w.x * v.y - w.y * v.x) / across;
    let t = (w.x * u.y - w.y * u.x) / across;
    let on = 0.0..=1.0;
    (on.contains(&s) && on.contains(&t)).then(|| a + u * s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::PadShape;
    use crate::model::Size;
    use crate::rules::FabLimits;
    use crate::test_copper::{copper, pad, track};

    /// A 0.2 mm track through `points` from `a`, 1 mm across at the origin
    /// unless it's changed, with other nets' pads at `others`, made square.
    fn made(a: PadSite, points: &[(f64, f64)], others: &[(f64, f64)]) -> Option<Vec<Pt>> {
        let mut pads = vec![a];
        for (i, (x, y)) in others.iter().enumerate() {
            pads.push(pad(&format!("X{i}"), *x, *y, 1));
        }
        let c = copper(pads, vec![(track(points), Some(0))], Vec::new());
        let limits = NetLimits::uniform(0.2, FabLimits::default());
        let (out, changed) = squared(&c, &limits, &[]);
        assert_eq!(
            out.tracks[0].points != c.tracks[0].points,
            !changed.is_empty()
        );
        (!changed.is_empty()).then(|| out.tracks[0].points.clone())
    }

    /// Out at 45° with its bend just inside the edge, then level.
    const PAST: [(f64, f64); 3] = [(0.0, 0.0), (0.35, 0.35), (6.0, 0.35)];

    #[test]
    fn a_bend_at_a_round_pads_edge_moves_out_along_the_track() {
        let points = made(pad("A", 0.0, 0.0, 0), &PAST, &[]).unwrap();
        // Straight from the middle to a place on its old line, past the edge.
        assert_eq!((points.len(), points[0]), (3, Pt::ORIGIN));
        assert!((points[1].y - 0.35).abs() < 1e-9 && points[1].length() >= 0.7 - 1e-6);
        assert_eq!(points[2], Pt::new(6.0, 0.35));
    }

    #[test]
    fn one_that_leaves_square_is_left_alone() {
        let a = || pad("A", 0.0, 0.0, 0);
        assert!(made(a(), &[(0.0, 0.0), (6.0, 0.0)], &[]).is_none());
        // A bend well clear of the pad is no matter.
        assert!(made(a(), &[(0.0, 0.0), (1.0, 1.0), (6.0, 1.0)], &[]).is_none());
    }

    #[test]
    fn it_leaves_a_straight_side_at_a_right_angle() {
        // 4 × 1 mm, left through its top at 45°.
        let wide = PadSite {
            corners: Some(
                [(-2.0, -0.5), (2.0, -0.5), (2.0, 0.5), (-2.0, 0.5)].map(|(x, y)| Pt::new(x, y)),
            ),
            shape: PadShape::Rect,
            size: Size::new(4.0, 1.0),
            ..pad("A", 0.0, 0.0, 0)
        };
        let points = made(wide, &[(0.0, 0.0), (5.0, 5.0)], &[]).unwrap();
        assert_eq!(points.len(), 3);
        // Up from the pad to the old line, and on along it.
        assert!((points[0].x - points[1].x).abs() < 1e-9 && points[0].y < 0.5);
        assert!((points[1].x - points[1].y).abs() < 1e-9 && points[1].y >= 0.7 - 1e-6);
    }

    #[test]
    fn one_off_by_a_corner_leaves_by_a_side() {
        let block = || PadSite {
            corners: Some(
                [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| Pt::new(x, y)),
            ),
            shape: PadShape::Rect,
            size: Size::new(2.0, 2.0),
            ..pad("A", 0.0, 0.0, 0)
        };
        // Out at the corner, then level: straight out of the right side's
        // end, which turns less in all than going up out of the top.
        let points = made(block(), &[(0.0, 0.0), (1.8, 1.8), (6.0, 1.8)], &[]).unwrap();
        assert!((points[0].y - points[1].y).abs() < 1e-9, "{points:?}");
        assert!(points[0].x < 1.0 && points[0].y < 1.0 && points[1].x >= 1.2 - 1e-6);
        assert!(turned(&points).unwrap() < std::f64::consts::FRAC_PI_2);
        assert_eq!(points[points.len() - 1], Pt::new(6.0, 1.8));
        // Too near what it ends at to turn twice: as it was.
        assert!(made(block(), &[(0.0, 0.0), (1.3, 1.3)], &[]).is_none());
    }

    #[test]
    fn a_track_through_a_pad_is_square_on_both_sides() {
        let through = [
            (-6.0, 0.35),
            (-0.35, 0.35),
            (0.0, 0.0),
            (0.35, 0.35),
            (6.0, 0.35),
        ];
        let points = made(pad("A", 0.0, 0.0, 0), &through, &[]).unwrap();
        assert_eq!((points.len(), points[2]), (5, Pt::ORIGIN));
        assert!(points[1].length() >= 0.7 - 1e-6 && points[3].length() >= 0.7 - 1e-6);
    }

    #[test]
    fn a_short_track_to_a_via_goes_straight_to_it() {
        let points = [(0.0, 0.0), (0.35, 0.35), (1.6, 0.35)];
        let mut c = copper(
            vec![pad("A", 0.0, 0.0, 0)],
            vec![(track(&points), Some(0))],
            vec![crate::board::Via {
                at: Pt::new(1.6, 0.35),
                id: uuid::Uuid::nil(),
                diameter: 0.6,
                drill: 0.3,
                span: None,
                net: None,
            }],
        );
        c.group[2] = 0;
        let limits = NetLimits::uniform(0.2, FabLimits::default());
        let (out, _) = squared(&c, &limits, &[]);
        assert_eq!(out.tracks[0].points, [Pt::ORIGIN, Pt::new(1.6, 0.35)]);
    }

    #[test]
    fn it_stays_where_other_copper_needs_it_to() {
        // Another net's pad under the track, where every way out would go.
        assert!(made(pad("A", 0.0, 0.0, 0), &PAST, &[(0.72, -0.452)]).is_none());
        // Another track of its net ends on the piece that would go.
        let c = copper(
            vec![pad("A", 0.0, 0.0, 0)],
            vec![
                (track(&PAST), Some(0)),
                (track(&[(0.55, 0.35), (0.55, 4.0)]), Some(0)),
            ],
            Vec::new(),
        );
        let limits = NetLimits::uniform(0.2, FabLimits::default());
        assert!(squared(&c, &limits, &[]).1.is_empty());
    }
}
