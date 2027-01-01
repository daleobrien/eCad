//! Sharp wedges between pieces of one net's copper: where a track, pad, via
//! or teardrop meets another at less than a right angle, leaving a narrow
//! gap that etchant pools in. Design Check calls them acid traps
//! ([`crate::dfm`]), and teardrops fill them with an arc
//! ([`crate::teardrop`]).
//!
//! Each piece is a core (a point, a track's middle line or a pad's outline)
//! and all within a radius of it. A wedge's tip is where two pieces' edges
//! cross with no other copper of theirs over it. Its angle is judged by a
//! ball as wide as the track, pushed in until it touches both: past a round
//! pad's edge a gap can open out so fast that it's no wedge. The arc filling
//! it is a ball's edge too, between where it touches the two.

use std::collections::HashMap;

use crate::arc_path::{ArcPath, Piece as Along};
use crate::board::CopperLayer;
use crate::board_copper::BoardCopper;
use crate::geometry::{polygon_contains, Pt, Rect};
use crate::track_edit::nearest_on;

/// The ball that finds the gap, and judges its angle where the track's own
/// doesn't fit: its radius in millimetres.
const PROBE: f64 = 0.01;
/// Angles this much short of a right angle still pass, degrees.
const ANGLE_SLACK: f64 = 0.5;
/// Gentler than this, two pieces run along each other, degrees.
const ALONGSIDE: f64 = 5.0;
/// Rounding, millimetres.
const NEAR: f64 = 1e-6;

/// What a piece of copper is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Track,
    /// Its index in [`BoardCopper::pads`].
    Pad(usize),
    /// Its index in [`BoardCopper::vias`].
    Via(usize),
    Teardrop,
}

/// The middle of a piece of copper.
#[derive(Clone, Debug)]
enum Core {
    /// A point, or a line through points.
    Line(Vec<Pt>),
    /// An outline and all inside it.
    Area(Vec<Pt>),
}

/// A piece of copper: all within `radius` of its core.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub kind: Kind,
    core: Core,
    radius: f64,
    /// The width of the track it is, or is a teardrop on.
    width: Option<f64>,
    bounds: Rect,
}

impl Piece {
    fn new(kind: Kind, core: Core, radius: f64) -> Self {
        let (Core::Line(points) | Core::Area(points)) = &core;
        let start = Rect::from_corners(points[0], points[0]);
        let bounds = points
            .iter()
            .fold(start, |r, p| r.union(Rect::from_corners(*p, *p)))
            .inset(radius);
        Self {
            kind,
            core,
            radius,
            width: (kind == Kind::Track).then_some(radius * 2.0),
            bounds,
        }
    }

    /// A teardrop's outline, on a track `width` wide.
    pub fn teardrop(outline: &[Pt], width: f64) -> Self {
        Self {
            width: Some(width),
            ..Self::new(Kind::Teardrop, Core::Area(outline.to_vec()), 0.0)
        }
    }

    /// The core's straight pieces; a point's is no length.
    fn lines(&self) -> impl Iterator<Item = (Pt, Pt)> + '_ {
        let (points, count) = match &self.core {
            Core::Line(points) => (points, (points.len() - 1).max(1)),
            Core::Area(points) => (points, points.len()),
        };
        (0..count).map(move |i| (points[i], points[(i + 1) % points.len()]))
    }

    /// The point of the core's line nearest `p`.
    fn nearest(&self, p: Pt) -> Pt {
        let on = |(a, b): (Pt, Pt)| {
            let along = b - a;
            let length = along.dot(along);
            if length < 1e-18 {
                return a;
            }
            a + along * ((p - a).dot(along) / length).clamp(0.0, 1.0)
        };
        self.lines()
            .map(on)
            .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
            .unwrap_or(p)
    }

    /// How far `p` is from its edge, less than 0 inside.
    fn distance(&self, p: Pt) -> f64 {
        let off = self.nearest(p).distance(p);
        match &self.core {
            Core::Area(outline) if polygon_contains(outline, p) => -off - self.radius,
            _ => off - self.radius,
        }
    }

    /// Where its edge is nearest `p`, a point outside it.
    fn foot(&self, p: Pt) -> Pt {
        let on = self.nearest(p);
        match (p - on).unit() {
            Some(out) => on + out * self.radius,
            None => on,
        }
    }

    /// The line `by` outside its edge, near `area`: straight pieces and
    /// circles, with some that aren't that far from all of it.
    fn grown(&self, by: f64, area: &Rect) -> Vec<Edge> {
        let r = self.radius + by;
        let mut out = Vec::new();
        for (a, b) in self.lines() {
            if !Rect::from_corners(a, b).inset(r).intersects(area) {
                continue;
            }
            if let Some(along) = (b - a).unit() {
                let side = Pt::new(-along.y, along.x) * r;
                out.push(Edge::Line(a + side, b + side));
                if r > 0.0 {
                    out.push(Edge::Line(a - side, b - side));
                }
            }
            if r > 0.0 {
                out.push(Edge::Circle(a, r));
                if b.distance(a) > NEAR {
                    out.push(Edge::Circle(b, r));
                }
            }
        }
        out
    }

    /// The way through its copper from where the core is nearest `from` to
    /// where it's nearest `to`.
    fn through(&self, from: Pt, to: Pt) -> Vec<Pt> {
        let straight = || vec![self.nearest(from), self.nearest(to)];
        let Core::Line(points) = &self.core else {
            return straight();
        };
        let (Some((p, i)), Some((q, j))) = (nearest_on(points, from), nearest_on(points, to))
        else {
            return straight();
        };
        let (i, j) = (i.piece, j.piece);
        let mut way = vec![p];
        if i <= j {
            way.extend(&points[i + 1..=j]);
        } else {
            way.extend(points[j + 1..=i].iter().rev());
        }
        way.push(q);
        way
    }
}

/// A piece of the line round some copper.
enum Edge {
    Line(Pt, Pt),
    Circle(Pt, f64),
}

fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Where two edges cross.
fn crossings(a: &Edge, b: &Edge) -> Vec<Pt> {
    match (a, b) {
        (&Edge::Line(a, b), &Edge::Line(c, d)) => {
            let (u, v) = (b - a, d - c);
            let across = cross(u, v);
            if across.abs() < 1e-12 {
                return Vec::new();
            }
            let (s, t) = (cross(c - a, v) / across, cross(c - a, u) / across);
            let on = -1e-9..=1.0 + 1e-9;
            if on.contains(&s) && on.contains(&t) {
                vec![a + u * s]
            } else {
                Vec::new()
            }
        }
        (&Edge::Line(a, b), &Edge::Circle(c, r)) | (&Edge::Circle(c, r), &Edge::Line(a, b)) => {
            let Some(along) = (b - a).unit() else {
                return Vec::new();
            };
            let middle = (c - a).dot(along);
            let off = (a + along * middle).distance(c);
            if off > r {
                return Vec::new();
            }
            let half = (r * r - off * off).sqrt();
            let on = -1e-9..=a.distance(b) + 1e-9;
            [middle - half, middle + half]
                .into_iter()
                .filter(|t| on.contains(t))
                .map(|t| a + along * t)
                .collect()
        }
        (&Edge::Circle(p, r), &Edge::Circle(q, s)) => {
            let apart = p.distance(q);
            let Some(along) = (q - p).unit().filter(|_| apart > NEAR) else {
                return Vec::new();
            };
            let middle = (apart * apart + r * r - s * s) / (2.0 * apart);
            let square = r * r - middle * middle;
            if square < 0.0 {
                return Vec::new();
            }
            let (on, side) = (p + along * middle, Pt::new(-along.y, along.x));
            let half = square.sqrt();
            vec![on + side * half, on - side * half]
        }
    }
}

/// The points `by` from both `a`'s edge and `b`'s, inside `area`.
fn between(a: &Piece, b: &Piece, by: f64, area: &Rect) -> Vec<Pt> {
    let (ours, theirs) = (a.grown(by, area), b.grown(by, area));
    let mut out: Vec<Pt> = Vec::new();
    for x in &ours {
        for y in &theirs {
            for p in crossings(x, y) {
                if (a.distance(p) - by).abs() < NEAR
                    && (b.distance(p) - by).abs() < NEAR
                    && out.iter().all(|q| q.distance(p) > NEAR)
                {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// A sharp wedge between two pieces of copper on one layer.
#[derive(Clone, Debug)]
pub(crate) struct Wedge {
    pub layer: CopperLayer,
    /// The connected group its copper is of ([`BoardCopper::group`]).
    pub group: usize,
    /// Its two sides.
    sides: [Piece; 2],
    /// Where the sides' edges cross.
    pub tip: Pt,
    /// A point just inside the gap.
    pub mouth: Pt,
    /// Its angle, degrees.
    pub angle: f64,
}

impl Wedge {
    /// What its sides are.
    pub fn kinds(&self) -> [Kind; 2] {
        [self.sides[0].kind, self.sides[1].kind]
    }

    /// The width of the narrower track beside it.
    pub fn track_width(&self) -> f64 {
        width(&self.sides[0], &self.sides[1]).unwrap_or(0.0)
    }

    /// Where its sides' middles meet: two tracks' joint. Its tip when they
    /// don't.
    pub fn joint(&self) -> Pt {
        let [a, b] = &self.sides;
        let near = Rect::from_corners(self.tip, self.tip).inset((a.radius + b.radius) * 12.0);
        let ends = |piece: &Piece| -> Vec<Pt> { piece.lines().flat_map(|(p, q)| [p, q]).collect() };
        let on = |piece: &Piece, p: &Pt| piece.nearest(*p).distance(*p) < 1e-3;
        let mut met: Vec<Pt> = ends(a).into_iter().filter(|p| on(b, p)).collect();
        met.extend(ends(b).into_iter().filter(|p| on(a, p)));
        for (p, q) in a.lines() {
            for (r, s) in b.lines() {
                met.extend(crossings(&Edge::Line(p, q), &Edge::Line(r, s)));
            }
        }
        met.into_iter()
            .filter(|p| near.contains(*p))
            .min_by(|p, q| p.distance(self.tip).total_cmp(&q.distance(self.tip)))
            .unwrap_or(self.tip)
    }

    /// Copper that fills it out to an arc of `radius` touching both sides:
    /// its outline, which goes on into the sides, and the arc. `None` when
    /// one that size doesn't fit.
    pub fn filled(&self, radius: f64) -> Option<(Vec<Pt>, Vec<Pt>)> {
        let [a, b] = &self.sides;
        let centre = ball(a, b, self.tip, radius)?;
        let (from, to) = (a.foot(centre), b.foot(centre));
        let arc = ArcPath {
            start: from,
            pieces: vec![Along::Arc {
                end: to,
                center: centre,
                anticlockwise: cross(from - centre, to - centre) > 0.0,
            }],
        }
        .flat();
        let mut outline = a.through(self.tip, centre);
        outline.extend(&arc);
        outline.extend(b.through(centre, self.tip));
        outline.push(self.tip);
        outline.dedup_by(|p, q| p.distance(*q) < NEAR);
        Some((outline, arc))
    }
}

/// The width of the narrower track `a` and `b` are, or are teardrops on;
/// `None` for two pads or vias.
fn width(a: &Piece, b: &Piece) -> Option<f64> {
    [a.width, b.width].into_iter().flatten().reduce(f64::min)
}

/// The angle a ball in the middle of the gap between `a` and `b` sees it at,
/// degrees.
fn angle(a: &Piece, b: &Piece, centre: Pt) -> Option<f64> {
    let u = (a.foot(centre) - centre).unit()?;
    let v = (b.foot(centre) - centre).unit()?;
    Some(180.0 - u.dot(v).clamp(-1.0, 1.0).acos().to_degrees())
}

/// Where the middle of a ball of `radius` is, pushed into the gap between
/// `a` and `b` whose tip is at `tip` until it touches both. `None` when it
/// gets nowhere near it.
fn ball(a: &Piece, b: &Piece, tip: Pt, radius: f64) -> Option<Pt> {
    let reach = radius / (ALONGSIDE.to_radians() / 2.0).sin();
    let area = Rect::from_corners(tip, tip).inset(reach);
    // Nothing of theirs between it and the tip, or it's in another gap. The
    // way there may just clip a curved side.
    let slack = NEAR + radius / 10.0;
    let open = |centre: Pt| {
        (1..8).all(|k| {
            let p = tip + (centre - tip) * (f64::from(k) / 8.0);
            a.distance(p) > -slack && b.distance(p) > -slack
        })
    };
    between(a, b, radius, &area)
        .into_iter()
        .filter(|c| c.distance(tip) <= reach && open(*c))
        .min_by(|p, q| p.distance(tip).total_cmp(&q.distance(tip)))
}

/// The copper on each layer in connected groups: its pads, vias and tracks,
/// a track cut at its own sharp bends.
fn pieces(copper: &BoardCopper) -> HashMap<(CopperLayer, usize), Vec<Piece>> {
    let mut out: HashMap<(CopperLayer, usize), Vec<Piece>> = HashMap::new();
    for (t, track) in copper.tracks.iter().enumerate() {
        let group = copper.group[copper.track_base() + t];
        let list = out.entry((track.layer, group)).or_default();
        let mut points = track.points.clone();
        points.dedup_by(|a, b| a.distance(*b) < NEAR);
        if points.is_empty() {
            continue;
        }
        let mut from = 0;
        for i in 1..points.len() {
            let sharp = i + 1 < points.len()
                && (points[i - 1] - points[i]).dot(points[i + 1] - points[i]) > 0.0;
            if sharp || i + 1 == points.len() {
                let part = points[from..=i].to_vec();
                list.push(Piece::new(Kind::Track, Core::Line(part), track.width / 2.0));
                from = i;
            }
        }
    }
    // Only where there's a track does a wedge need looking for.
    for ((layer, group), list) in &mut out {
        for (p, pad) in copper.pads.iter().enumerate() {
            if copper.group[p] != *group || pad.unplated || !pad.has_layer(*layer) {
                continue;
            }
            let round = pad.rounding();
            let (core, radius) = match (pad.edges(), pad.corners) {
                (None, _) => (Core::Line(vec![pad.center]), pad.radius),
                (Some(_), Some(corners)) if round > 1e-9 => {
                    let inner = |i: usize| {
                        let toward = |j: usize| (corners[j] - corners[i]).unit();
                        let (u, v) = (toward((i + 1) % 4)?, toward((i + 3) % 4)?);
                        Some(corners[i] + (u + v) * round)
                    };
                    match (0..4).map(inner).collect() {
                        Some(core) => (Core::Area(core), round),
                        None => continue,
                    }
                }
                (Some(edges), _) => (Core::Area(edges.to_vec()), 0.0),
            };
            list.push(Piece::new(Kind::Pad(p), core, radius));
        }
        let base = copper.track_base() + copper.tracks.len();
        for (v, via) in copper.vias.iter().enumerate() {
            if copper.group[base + v] == *group && via.on(*layer) {
                list.push(Piece::new(
                    Kind::Via(v),
                    Core::Line(vec![via.at]),
                    via.diameter / 2.0,
                ));
            }
        }
    }
    out
}

/// The sharp wedges in `copper`, with `more` copper on it: each piece with
/// its layer and group.
pub(crate) fn wedges(copper: &BoardCopper, more: Vec<(CopperLayer, usize, Piece)>) -> Vec<Wedge> {
    let mut all = pieces(copper);
    for (layer, group, piece) in more {
        all.entry((layer, group)).or_default().push(piece);
    }
    let mut lists: Vec<_> = all.into_iter().collect();
    lists.sort_by_key(|((layer, group), _)| (layer.depth(), *group));
    let mut out = Vec::new();
    for ((layer, group), mut list) in lists {
        // Those further right than one's right edge can't touch it.
        list.sort_by(|a, b| a.bounds.min_x().total_cmp(&b.bounds.min_x()));
        for (i, a) in list.iter().enumerate() {
            for b in &list[i + 1..] {
                if b.bounds.min_x() > a.bounds.max_x() {
                    break;
                }
                // Two pads or vias are the footprint's or the board's own, and
                // two teardrops are on tracks or a pad already looked at.
                let drops = a.kind == Kind::Teardrop && b.kind == Kind::Teardrop;
                let near = !drops && a.bounds.intersects(&b.bounds);
                let Some(width) = width(a, b).filter(|_| near) else {
                    continue;
                };
                // Where both are.
                let (p, q) = (a.bounds, b.bounds);
                let shared = Rect::from_corners(
                    Pt::new(p.min_x().max(q.min_x()), p.min_y().max(q.min_y())),
                    Pt::new(p.max_x().min(q.max_x()), p.max_y().min(q.max_y())),
                );
                for tip in between(a, b, 0.0, &shared.inset(NEAR)) {
                    if list
                        .iter()
                        .any(|other| other.bounds.contains(tip) && other.distance(tip) < -NEAR)
                    {
                        continue;
                    }
                    let Some(mouth) = ball(a, b, tip, PROBE) else {
                        continue;
                    };
                    let judged = ball(a, b, tip, width / 2.0).unwrap_or(mouth);
                    let (Some(at_tip), Some(further)) = (angle(a, b, mouth), angle(a, b, judged))
                    else {
                        continue;
                    };
                    let sharp = ALONGSIDE..90.0 - ANGLE_SLACK;
                    if sharp.contains(&at_tip)
                        && further < sharp.end
                        && list.iter().all(|other| other.distance(mouth) > 0.0)
                    {
                        out.push(Wedge {
                            layer,
                            group,
                            sides: [a.clone(), b.clone()],
                            tip,
                            mouth,
                            angle: at_tip,
                        });
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Track;
    use crate::geometry::Geometry;
    use crate::test_copper::{copper, pad, track};

    /// The wedges of `tracks` all joined to a round pad 1 mm across at the
    /// origin.
    fn found(tracks: &[Track]) -> Vec<Wedge> {
        let tracks = tracks.iter().map(|t| (t.clone(), Some(0))).collect();
        wedges(
            &copper(vec![pad("A", 0.0, 0.0, 0)], tracks, Vec::new()),
            Vec::new(),
        )
    }

    #[test]
    fn a_track_straight_out_of_a_pad_leaves_none() {
        assert!(found(&[track(&[(0.0, 0.0), (5.0, 0.0)])]).is_empty());
    }

    #[test]
    fn tracks_leaving_a_pad_leave_none_when_it_covers_the_tip() {
        let tracks = [
            track(&[(0.0, 0.0), (5.0, 0.0)]),
            track(&[(0.0, 0.0), (5.0, 5.0)]),
        ];
        assert!(found(&tracks).is_empty());
    }

    #[test]
    fn a_track_past_a_pads_edge_is_filled_to_an_arc_on_both() {
        // Its edge at y = 0.4 to 0.6, over the top of the pad at 0.5.
        let wedges = found(&[track(&[(-3.0, 0.5), (3.0, 0.5)])]);
        assert_eq!(wedges.len(), 2, "one each side");
        for wedge in wedges {
            assert!(wedge.kinds().contains(&Kind::Pad(0)));
            let (outline, arc) = wedge.filled(0.2).unwrap();
            // The arc starts and ends on the two, and is clear of both.
            for end in [arc[0], arc[arc.len() - 1]] {
                let off = (end.length() - 0.5).abs().min((end.y - 0.4).abs());
                assert!(off < 1e-6, "{end:?}");
            }
            assert!(arc
                .iter()
                .all(|p| p.length() > 0.5 - 1e-3 && p.y < 0.4 + 1e-3));
            assert!(polygon_contains(&outline, wedge.mouth));
        }
    }

    #[test]
    fn a_branch_part_way_along_a_track_leaves_one_on_its_sharp_side() {
        let wedges = found(&[
            track(&[(0.0, 0.0), (10.0, 0.0)]),
            track(&[(5.0, 0.0), (8.0, 3.0)]),
        ]);
        assert_eq!(wedges.len(), 1);
        assert!((wedges[0].angle - 45.0).abs() < 1e-6);
        assert!(wedges[0].joint().distance(Pt::new(5.0, 0.0)) < 1e-6);
        // Filled, nothing is left of it but the arc.
        let (_, arc) = wedges[0].filled(0.2).unwrap();
        let near = |p: &Pt| Geometry::distance_to_segment(*p, Pt::ORIGIN, Pt::new(10.0, 0.0));
        assert!(arc.iter().all(|p| near(p) > 0.1 - 1e-3));
    }

    #[test]
    fn a_square_branch_leaves_none() {
        let tracks = [
            track(&[(0.0, 0.0), (10.0, 0.0)]),
            track(&[(5.0, 0.0), (5.0, 3.0)]),
        ];
        assert!(found(&tracks).is_empty());
    }
}
