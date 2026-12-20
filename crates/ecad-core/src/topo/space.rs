//! One layer's free space: the board, less the room every other net's
//! copper needs, triangulated. Obstacles are grown by the clearance they
//! need plus half the track's width, so a track's centre line may go
//! anywhere in the free triangles, and the triangles' sides along an
//! obstacle or the board edge are fixed (constraint) edges it can't cross.
//! A router keeps the last few worked out ([`SpaceMemo`]), so maps made
//! from the same copper and room share one.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use spade::handles::{FixedFaceHandle, InnerTag};
use spade::{ConstrainedDelaunayTriangulation, Point2, PositionInTriangulation, Triangulation};

use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::copper_index::Item;
use crate::geometry::Pt;
use crate::pour::outlines::{
    capsule, circle, edge_strips, grown_rectangle, polygon, shape_contains, Contour,
};
use crate::route::{Router, Start};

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
        let cdt = triangulate(&area);
        let inside = Inside::new(&area);
        let mut free = vec![false; cdt.num_all_faces()];
        for face in cdt.inner_faces() {
            let [a, b, c] = face.vertices().map(|v| pt(v.position()));
            let middle = (a + b + c) * (1.0 / 3.0);
            free[face.fix().index()] = inside.contains(middle);
        }
        Self { layer, cdt, free }
    }

    /// Whether `face` is free.
    pub fn is_free(&self, face: Face) -> bool {
        self.free.get(face.index()).copied().unwrap_or(false)
    }

    /// The free triangles that `p` is in (more than one when it's on a
    /// side or a corner).
    pub fn faces_at(&self, p: Pt) -> Vec<Face> {
        let mut faces = match self.cdt.locate(Point2::new(p.x, p.y)) {
            PositionInTriangulation::OnFace(face) => vec![face],
            PositionInTriangulation::OnEdge(edge) => {
                let edge = self.cdt.directed_edge(edge);
                [edge.face(), edge.rev().face()]
                    .into_iter()
                    .filter_map(|face| face.as_inner().map(|face| face.fix()))
                    .collect()
            }
            PositionInTriangulation::OnVertex(vertex) => self
                .cdt
                .vertex(vertex)
                .out_edges()
                .filter_map(|edge| edge.face().as_inner().map(|face| face.fix()))
                .collect(),
            _ => Vec::new(),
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
        let grow = router.needs(room.start, shape) + room.half;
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
        let kept = self.0.lock().ok()?;
        kept.iter()
            .find(|(k, _)| k == key)
            .map(|(_, space)| space.clone())
    }

    /// Keep `space`, made from `key`, in place of the oldest.
    fn put(&self, key: SpaceKey, space: &FreeSpace) {
        if let Ok(mut kept) = self.0.lock() {
            if kept.len() >= SPACES_KEPT {
                kept.pop_front();
            }
            kept.push_back((key, space.clone()));
        }
    }
}

/// Whether `p` is inside `contour` (even-odd).
fn within(contour: &Contour, p: Pt) -> bool {
    shape_contains(std::slice::from_ref(contour), p)
}

/// A constrained Delaunay triangulation of `area`, its outlines and holes'
/// sides fixed.
fn triangulate(area: &Shapes) -> Cdt {
    let mut cdt = Cdt::new();
    for contour in area.iter().flatten() {
        let corners: Vec<_> = contour
            .iter()
            .filter_map(|p| cdt.insert(Point2::new(p[0], p[1])).ok())
            .collect();
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            if a != b && cdt.can_add_constraint(a, b) {
                let _ = cdt.add_constraint(a, b);
            }
        }
    }
    cdt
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
}
