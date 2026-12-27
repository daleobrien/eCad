//! One layer's free space: the board, less the room every other net's
//! copper needs, triangulated. Obstacles are grown by the clearance they
//! need plus half the track's width, so a track's centre line may go
//! anywhere in the free triangles, and the triangles' sides along an
//! obstacle or the board edge are fixed (constraint) edges it can't cross.
//! A router keeps the last few worked out ([`SpaceMemo`]), so maps made
//! from the same copper and room share one. Points are found in it with
//! [`Seeds`] and a search over neighbouring triangles, not spade's
//! `locate`, whose walk can go round for ever in a constrained
//! triangulation and panic.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use spade::handles::{FixedFaceHandle, InnerTag};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::copper_index::Item;
use crate::geometry::Pt;
use crate::pad_polygon::room_round;
use crate::pour::outlines::{
    capsule, circle, edge_strips, grown_rectangle, polygon, shape_contains, Contour,
};
use crate::route::{Router, Start};
use crate::threads::lock;

pub(crate) type Cdt = ConstrainedDelaunayTriangulation<Point2<f64>>;

/// A triangle of a layer's free space.
pub type Face = FixedFaceHandle<InnerTag>;

/// Pieces of area, each an outline then its holes.
type Shapes = Vec<Vec<Contour>>;

/// A crossing out of a triangle into the next: the side's ends, left and
/// right as seen going across, and the triangle beyond.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct Crossing {
    pub left: Pt,
    pub right: Pt,
    pub next: Face,
}

/// One copper layer's free space for one route.
#[derive(Clone)]
pub struct FreeSpace {
    pub layer: CopperLayer,
    cdt: Cdt,
    /// Whether each triangle (by its index) is free.
    free: Vec<bool>,
    /// Where to start looking for a point, shared by clones.
    seeds: std::sync::Arc<Seeds>,
}

/// What a route needs room for: its net and where it started, and half its
/// width.
#[derive(Copy, Clone, Debug)]
pub(crate) struct Room {
    pub start: Start,
    pub half: f64,
}

fn pt(p: Point2<f64>) -> Pt {
    Pt::new(p.x, p.y)
}

impl FreeSpace {
    /// The free space on `layer` of the board with `outline`, for a route
    /// that needs `room`, round the copper `router` knows.
    pub(crate) fn new(router: &Router, room: Room, outline: &[Pt], layer: CopperLayer) -> Self {
        let edge = router.limits().fab.edge + room.half;
        let mut clip = edge_strips(outline, edge);
        clip.extend(obstacles(router, room, layer));
        let key = SpaceKey {
            layer,
            board: polygon(outline),
            clip,
        };
        if let Some(space) = router.spaces().get(&key) {
            return space;
        }
        let space = Self::build(&key);
        router.spaces().put(key, &space);
        space
    }

    /// The free space `key` describes, worked out.
    fn build(key: &SpaceKey) -> Self {
        let SpaceKey { layer, board, clip } = key;
        let layer = *layer;
        let board: Shapes = vec![vec![board.clone()]];
        let area: Shapes = board.overlay(clip, OverlayRule::Difference, FillRule::NonZero);
        let (cdt, whole) = triangulate(&area);
        let free = free_faces(&cdt, &Inside::new(&area), whole);
        let seeds = std::sync::Arc::new(Seeds::new(&cdt));
        Self {
            layer,
            cdt,
            free,
            seeds,
        }
    }

    /// A triangle (free or not) that `p` is in or on the side or corner
    /// of; none when it's outside them all. Looks from a triangle near `p`
    /// through the neighbours nearest `p` first, so it always ends, with
    /// spade's exact side tests deciding.
    fn locate(&self, p: Pt) -> Option<Face> {
        use std::cmp::Reverse;
        let q = Point2::new(p.x, p.y);
        let start = self.seeds.near(p)?;
        let mut seen = std::collections::HashSet::from([start]);
        // Distances aren't negative, so their bits sort as they do.
        let mut heap = std::collections::BinaryHeap::from([Reverse((0u64, start))]);
        while let Some(Reverse((_, face))) = heap.pop() {
            let edges = self.cdt.face(face).adjacent_edges();
            if edges
                .iter()
                .all(|edge| edge.side_query(q).is_on_left_side_or_on_line())
            {
                return Some(face);
            }
            for edge in edges {
                if let Some(next) = edge.rev().face().as_inner() {
                    let next = next.fix();
                    if seen.insert(next) {
                        let far = distance_to_triangle(p, self.corners(next));
                        heap.push(Reverse((far.to_bits(), next)));
                    }
                }
            }
        }
        None
    }

    /// Whether `face` is free.
    pub fn is_free(&self, face: Face) -> bool {
        self.free.get(face.index()).copied().unwrap_or(false)
    }

    /// The free triangles that `p` is in (more than one when it's on a
    /// side or a corner).
    pub fn faces_at(&self, p: Pt) -> Vec<Face> {
        let Some(face) = self.locate(p) else {
            return Vec::new();
        };
        let q = Point2::new(p.x, p.y);
        let handle = self.cdt.face(face);
        let corner = handle.vertices().into_iter().find(|v| v.position() == q);
        let side = handle
            .adjacent_edges()
            .into_iter()
            .find(|edge| edge.side_query(q).is_on_line());
        let mut faces = if let Some(vertex) = corner {
            vertex
                .out_edges()
                .filter_map(|edge| edge.face().as_inner().map(|face| face.fix()))
                .collect()
        } else if let Some(edge) = side {
            [edge.face(), edge.rev().face()]
                .into_iter()
                .filter_map(|face| face.as_inner().map(|face| face.fix()))
                .collect()
        } else {
            vec![face]
        };
        faces.retain(|face| self.is_free(*face));
        faces
    }

    /// The middle of `face`.
    pub fn middle(&self, face: Face) -> Pt {
        let [a, b, c] = self.corners(face);
        (a + b + c) * (1.0 / 3.0)
    }

    /// The corners of `face`, anticlockwise.
    pub fn corners(&self, face: Face) -> [Pt; 3] {
        self.cdt.face(face).vertices().map(|v| pt(v.position()))
    }

    /// The ways out of `face` into free triangles next to it, across sides
    /// that aren't an obstacle's or the board edge's.
    pub(crate) fn crossings(&self, face: Face) -> Vec<Crossing> {
        self.cdt
            .face(face)
            .adjacent_edges()
            .into_iter()
            .filter(|edge| !self.cdt.is_constraint_edge(edge.as_undirected().fix()))
            .filter_map(|edge| {
                let next = edge.rev().face().as_inner()?.fix();
                // The face is on each side's left: going out across it, its
                // far end is on the left.
                self.is_free(next).then(|| Crossing {
                    left: pt(edge.to().position()),
                    right: pt(edge.from().position()),
                    next,
                })
            })
            .collect()
    }

    /// Every triangle, and whether it's free: for drawing.
    pub fn triangles(&self) -> Vec<([Pt; 3], bool)> {
        self.cdt
            .fixed_inner_faces()
            .map(|face| (self.corners(face), self.is_free(face)))
            .collect()
    }
}

/// What copper is let off the room it needs, millimetres: rounding would
/// else shut a gap exactly as wide as a track needs (a fine-pitch pin's
/// neighbours). Half what the rules let by.
const ROUNDING: f64 = 5e-7;

/// The room every other net's copper on `layer` needs from a track
/// `room.half` either side of its centre line.
fn obstacles(router: &Router, room: Room, layer: CopperLayer) -> Vec<Contour> {
    let copper = router.copper();
    let index = router.index();
    let bit = layer_bit(layer);
    let mut out: Vec<Contour> = Vec::new();
    // Holes without copper are in the index on every layer.
    for shape in &index.shapes {
        if shape.layers & bit == 0 || room.start.owns(shape) {
            continue;
        }
        let grow = router.needs(room.start, shape) + room.half - ROUNDING;
        // A keep-out: the area itself, and a strip round it a track's
        // half width wide.
        if let Item::Keepout(k) = shape.item {
            let outline = &copper.keepouts[k].outline;
            let n = outline.len();
            out.push(polygon(outline));
            out.extend((0..n).map(|i| capsule(outline[i], outline[(i + 1) % n], grow)));
            continue;
        }
        out.push(match shape.item {
            Item::Pad(p) if copper.pads[p].unplated => {
                let pad = &copper.pads[p];
                let half = pad.drill.unwrap_or(0.0) / 2.0 + grow;
                match pad.slot {
                    Some((a, b)) => capsule(a, b, half),
                    None => circle(pad.hole, half),
                }
            }
            Item::Pad(p) => {
                let pad = &copper.pads[p];
                match pad.corners {
                    Some(_) if !pad.polygon.is_empty() => {
                        out.extend(room_round(&pad.polygon, grow).iter().cloned());
                        continue;
                    }
                    Some(corners) => grown_rectangle(corners, grow),
                    None => circle(pad.center, pad.radius + grow),
                }
            }
            Item::Track { track, piece } => {
                let track = &copper.tracks[track];
                let (a, b) = track.segments()[piece];
                capsule(a, b, track.width / 2.0 + grow)
            }
            Item::Via(v) => {
                let via = &copper.vias[v];
                circle(via.at, via.diameter / 2.0 + grow)
            }
            Item::Keepout(_) => continue,
        });
    }
    out
}

/// Shapes (an outline and its holes each) ready to say what's inside
/// them quickly: each outline's bounding box is kept, so a point is only
/// tested against the few it could be in. The same answer as
/// [`shape_contains`] on each.
struct Inside<'a> {
    /// Each shape's outline and holes, with their bounding boxes.
    shapes: Vec<Vec<(Bounds, &'a Contour)>>,
}

/// A bounding box: least and most x and y.
#[derive(Clone, Copy)]
struct Bounds([f64; 4]);

impl Bounds {
    fn of(contour: &Contour) -> Self {
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for p in contour {
            b = [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ];
        }
        Self(b)
    }

    fn holds(&self, p: Pt) -> bool {
        let [x0, y0, x1, y1] = self.0;
        p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1
    }
}

impl<'a> Inside<'a> {
    fn new(area: &'a Shapes) -> Self {
        let shapes = area
            .iter()
            .map(|shape| shape.iter().map(|c| (Bounds::of(c), c)).collect())
            .collect();
        Self { shapes }
    }

    /// Whether `p` is inside one of the shapes (in its outline, out of its
    /// holes).
    fn contains(&self, p: Pt) -> bool {
        self.shapes.iter().any(|shape| match shape.split_first() {
            Some(((bounds, outline), holes)) => {
                bounds.holds(p)
                    && within(outline, p)
                    && !holes.iter().any(|(b, hole)| b.holds(p) && within(hole, p))
            }
            None => false,
        })
    }
}

/// What a layer's free space is made from: the board's outline, and the
/// edge strips and other copper taken from it.
#[derive(PartialEq)]
struct SpaceKey {
    layer: CopperLayer,
    board: Contour,
    clip: Vec<Contour>,
}

/// How many free spaces [`SpaceMemo`] keeps.
const SPACES_KEPT: usize = 8;

/// The last few layers' free spaces worked out round a router's copper,
/// with what each was made from. Routing one connection makes a map at
/// each end and one across, often the same (the route's own net is left
/// out of each): those after the first are taken from here. Clones of a
/// router share it.
#[derive(Clone, Default)]
pub(crate) struct SpaceMemo(
    std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<(SpaceKey, FreeSpace)>>>,
);

impl SpaceMemo {
    /// The free space made from `key`, if it's kept.
    fn get(&self, key: &SpaceKey) -> Option<FreeSpace> {
        let kept = lock(&self.0);
        kept.iter()
            .find(|(k, _)| k == key)
            .map(|(_, space)| space.clone())
    }

    /// Keep `space`, made from `key`, in place of the oldest.
    fn put(&self, key: SpaceKey, space: &FreeSpace) {
        let space = space.clone();
        let mut kept = lock(&self.0);
        if kept.len() >= SPACES_KEPT {
            kept.pop_front();
        }
        kept.push_back((key, space));
    }
}

/// The inner triangles of a triangulation, each filed under the cell of a
/// grid its middle is in (about four to a cell), to start a search for a
/// point from one near it.
struct Seeds {
    min: Pt,
    max: Pt,
    cell: f64,
    cols: usize,
    rows: usize,
    /// Where each cell's triangles start in `faces`, and one past the last.
    starts: Vec<u32>,
    faces: Vec<Face>,
}

impl Seeds {
    fn new(cdt: &Cdt) -> Self {
        let (mut min, mut max) = (Pt::new(f64::MAX, f64::MAX), Pt::new(f64::MIN, f64::MIN));
        for v in cdt.vertices() {
            let p = pt(v.position());
            min = Pt::new(min.x.min(p.x), min.y.min(p.y));
            max = Pt::new(max.x.max(p.x), max.y.max(p.y));
        }
        let faces = cdt.num_inner_faces().max(1) as f64;
        let (w, h) = ((max.x - min.x).max(0.0), (max.y - min.y).max(0.0));
        let cell = (w * h * 4.0 / faces).sqrt().max(w / 1024.0).max(h / 1024.0);
        let cell = if cell > 0.0 { cell } else { 1.0 };
        let cols = (w / cell) as usize + 1;
        let rows = (h / cell) as usize + 1;
        let mut seeds = Self {
            min,
            max,
            cell,
            cols,
            rows,
            starts: Vec::new(),
            faces: Vec::new(),
        };
        let mut filed: Vec<(usize, Face)> = cdt
            .inner_faces()
            .map(|face| {
                let [a, b, c] = face.vertices().map(|v| pt(v.position()));
                let (i, j) = seeds.cell_of((a + b + c) * (1.0 / 3.0));
                (j * cols + i, face.fix())
            })
            .collect();
        filed.sort_unstable();
        let mut starts = Vec::with_capacity(cols * rows + 1);
        let mut at = 0;
        for cell in 0..=cols * rows {
            while at < filed.len() && filed[at].0 < cell {
                at += 1;
            }
            starts.push(at as u32);
        }
        seeds.starts = starts;
        seeds.faces = filed.into_iter().map(|(_, face)| face).collect();
        seeds
    }

    /// The grid cell `p` is in, or the nearest one when it's off the grid.
    fn cell_of(&self, p: Pt) -> (usize, usize) {
        let at = |v: f64, n: usize| (v.max(0.0) as usize).min(n - 1);
        (
            at((p.x - self.min.x) / self.cell, self.cols),
            at((p.y - self.min.y) / self.cell, self.rows),
        )
    }

    /// A triangle near `p`: one in its cell, or in the nearest ring of
    /// cells round it that has any. None when `p` is off the grid, so
    /// outside every triangle.
    fn near(&self, p: Pt) -> Option<Face> {
        let on = |v: f64, lo: f64, hi: f64| v >= lo && v <= hi;
        if !(on(p.x, self.min.x, self.max.x) && on(p.y, self.min.y, self.max.y)) {
            return None;
        }
        let (i, j) = self.cell_of(p);
        for ring in 0..self.cols.max(self.rows) {
            let (i0, j0) = (i.saturating_sub(ring), j.saturating_sub(ring));
            let (i1, j1) = ((i + ring).min(self.cols - 1), (j + ring).min(self.rows - 1));
            for jj in j0..=j1 {
                for ii in i0..=i1 {
                    if ii.abs_diff(i).max(jj.abs_diff(j)) != ring {
                        continue;
                    }
                    let cell = jj * self.cols + ii;
                    let (from, to) = (self.starts[cell], self.starts[cell + 1]);
                    if from < to {
                        return Some(self.faces[from as usize]);
                    }
                }
            }
        }
        None
    }
}

/// How far `p` is from the triangle with corners `[a, b, c]` (anticlockwise):
/// none when it's inside.
fn distance_to_triangle(p: Pt, [a, b, c]: [Pt; 3]) -> f64 {
    let cross = |u: Pt, v: Pt| (v.x - u.x) * (p.y - u.y) - (v.y - u.y) * (p.x - u.x);
    if cross(a, b) >= 0.0 && cross(b, c) >= 0.0 && cross(c, a) >= 0.0 {
        return 0.0;
    }
    let to_side = |u: Pt, v: Pt| {
        let d = v - u;
        let length = d.x * d.x + d.y * d.y;
        let t = if length > 0.0 {
            (((p - u).x * d.x + (p - u).y * d.y) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let off = p - (u + d * t);
        (off.x * off.x + off.y * off.y).sqrt()
    };
    to_side(a, b).min(to_side(b, c)).min(to_side(c, a))
}

/// Whether `p` is inside `contour` (even-odd).
fn within(contour: &Contour, p: Pt) -> bool {
    shape_contains(std::slice::from_ref(contour), p)
}

/// A constrained Delaunay triangulation of `area`, its outlines and holes'
/// sides fixed; and whether every side is (one that crosses another can't
/// be).
fn triangulate(area: &Shapes) -> (Cdt, bool) {
    let mut cdt = Cdt::new();
    let mut whole = true;
    for contour in area.iter().flatten() {
        let corners: Vec<_> = contour
            .iter()
            .filter_map(|p| cdt.insert(Point2::new(p[0], p[1])).ok())
            .collect();
        whole &= corners.len() == contour.len();
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            if a != b {
                if cdt.can_add_constraint(a, b) {
                    let _ = cdt.add_constraint(a, b);
                } else {
                    whole = false;
                }
            }
        }
    }
    (cdt, whole)
}

/// Whether each triangle of `cdt` (by its index) is `inside` the area it's
/// made from. When the area's sides are all fixed (`whole`), the triangles
/// reached from one another without crossing a side are all in it or all
/// out, so only the largest of them is asked about; else each is.
fn free_faces(cdt: &Cdt, inside: &Inside, whole: bool) -> Vec<bool> {
    let corners = |face: Face| cdt.face(face).vertices().map(|v| pt(v.position()));
    let is_in = |face: Face| {
        let [a, b, c] = corners(face);
        inside.contains((a + b + c) * (1.0 / 3.0))
    };
    let mut free = vec![false; cdt.num_all_faces()];
    if !whole {
        for face in cdt.fixed_inner_faces() {
            free[face.index()] = is_in(face);
        }
        return free;
    }
    let size = |face: Face| {
        let [a, b, c] = corners(face);
        ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs()
    };
    let mut seen = vec![false; cdt.num_all_faces()];
    let mut together: Vec<Face> = Vec::new();
    for first in cdt.fixed_inner_faces() {
        if std::mem::replace(&mut seen[first.index()], true) {
            continue;
        }
        together.clear();
        together.push(first);
        let mut next = 0;
        while let Some(&face) = together.get(next) {
            next += 1;
            for edge in cdt.face(face).adjacent_edges() {
                if cdt.is_constraint_edge(edge.as_undirected().fix()) {
                    continue;
                }
                if let Some(beyond) = edge.rev().face().as_inner() {
                    let beyond = beyond.fix();
                    if !std::mem::replace(&mut seen[beyond.index()], true) {
                        together.push(beyond);
                    }
                }
            }
        }
        let largest = together
            .iter()
            .copied()
            .max_by(|a, b| size(*a).total_cmp(&size(*b)));
        if largest.is_some_and(is_in) {
            for face in &together {
                free[face.index()] = true;
            }
        }
    }
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square contour from (x0, y0) to (x1, y1).
    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    #[test]
    fn inside_answers_as_shape_contains_does() {
        // A board with two holes, one touching another's box, and a second
        // shape sitting in the first's hole.
        let area: Shapes = vec![
            vec![
                square(0.0, 0.0, 20.0, 10.0),
                square(2.0, 2.0, 8.0, 8.0),
                square(7.0, 3.0, 12.0, 6.0),
            ],
            vec![square(3.0, 3.0, 5.0, 5.0)],
        ];
        let inside = Inside::new(&area);
        for i in -4..=88 {
            for j in -4..=48 {
                let p = Pt::new(i as f64 * 0.25 + 0.01, j as f64 * 0.25 + 0.01);
                let expected = area.iter().any(|shape| shape_contains(shape, p));
                assert_eq!(inside.contains(p), expected, "at {p:?}");
            }
        }
    }

    #[test]
    fn triangles_found_together_are_as_asked_one_by_one() {
        // A hole, a shape in it, a hole touching that one's corner, and a
        // shape of its own beside them.
        let area: Shapes = vec![
            vec![
                square(0.0, 0.0, 20.0, 10.0),
                square(2.0, 2.0, 8.0, 8.0),
                square(8.0, 8.0, 12.0, 9.0),
            ],
            vec![square(3.0, 3.0, 5.0, 5.0)],
            vec![square(22.0, 0.0, 25.0, 4.0)],
        ];
        let (cdt, whole) = triangulate(&area);
        assert!(whole);
        let inside = Inside::new(&area);
        let free = free_faces(&cdt, &inside, true);
        assert_eq!(free, free_faces(&cdt, &inside, false));
        let count = |is: bool| {
            let faces = cdt.fixed_inner_faces();
            faces.filter(|f| free[f.index()] == is).count()
        };
        assert!(count(true) > 0 && count(false) > 0);
        // Sides that cross can't all be fixed, and that's said.
        let crossed = vec![vec![square(0.0, 0.0, 4.0, 4.0), square(2.0, 2.0, 6.0, 6.0)]];
        assert!(!triangulate(&crossed).1);
    }

    /// Twenty-one corners cut down from a corpus board's free space
    /// (transistorfet's computie k30-SBC with `topo.via_cost` 2.0): from a
    /// dozen of its vertices spade's walk to the point goes round and
    /// round until it gives up and panics ("Failed to locate position").
    /// `faces_at` finds the point without it.
    #[test]
    fn faces_at_finds_a_point_spades_walk_loops_on() {
        let area: Shapes = vec![vec![
            vec![
                [84.95685982704163, 24.59724187850952],
                [85.99243664741516, 25.63281846046448],
                [117.48499822616576, 27.744121074676514],
                [117.6614727973938, 27.797653913497925],
                [88.92201900482178, 27.536911487579346],
                [92.35503458976746, 27.536911487579346],
                [92.67882823944092, 26.93400812149048],
                [79.61782717704773, 26.93400812149048],
            ],
            vec![
                [83.2457926273346, 26.913837909698486],
                [83.6602783203125, 26.49935221672058],
                [83.1428747177124, 25.86889410018921],
                [83.03995656967163, 25.87903070449829],
                [82.70424103736877, 26.10334873199463],
                [82.65549111366272, 26.19455337524414],
                [82.62547087669373, 26.293516397476196],
            ],
            vec![
                [96.648996591568, 26.766352653503414],
                [96.618976354599, 26.66738963127136],
                [96.57022643089294, 26.57618498802185],
            ],
            vec![
                [92.680157661438, 25.309690237045288],
                [89.26090669631958, 25.28548264503479],
                [89.29092693328857, 25.186519622802734],
            ],
        ]];
        let target = Point2::new(89.40373349189758, 26.6637438138326);
        let (cdt, _) = triangulate(&area);
        let space = FreeSpace {
            layer: CopperLayer::Top,
            free: vec![true; cdt.num_all_faces()],
            seeds: std::sync::Arc::new(Seeds::new(&cdt)),
            cdt,
        };

        // spade's walk loops from some vertices. When it stops doing so,
        // `faces_at` could go back to `locate`.
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let loops = space
            .cdt
            .fixed_vertices()
            .filter(|&v| {
                let walk = || space.cdt.locate_with_hint(target, v);
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(walk)).is_err()
            })
            .count();
        std::panic::set_hook(hook);
        assert!(loops > 0, "spade finds the point from every vertex now");

        let p = pt(target);
        let faces = space.faces_at(p);
        assert_eq!(faces.len(), 1);
        assert_eq!(distance_to_triangle(p, space.corners(faces[0])), 0.0);
        // Every corner and every triangle's middle is found too.
        for v in space.cdt.vertices() {
            assert!(!space.faces_at(pt(v.position())).is_empty());
        }
        for face in space.cdt.inner_faces() {
            let face = face.fix();
            assert!(space.faces_at(space.middle(face)).contains(&face));
        }
        // And nothing off the triangles.
        assert!(space.faces_at(Pt::new(0.0, 0.0)).is_empty());
    }
}
