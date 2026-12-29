//! The triangulation under a layer's free space: constrained Delaunay, made
//! by adding corners one at a time and fixing each outline's sides.
//!
//! It takes the very steps spade's `ConstrainedDelaunayTriangulation` does,
//! so gives the same triangles, numbered the same: where corners lie on one
//! circle there's more than one answer, and which it is decides a route. It
//! only takes them faster: what's kept is plain arrays of numbers, a side
//! that's there already is fixed without a walk, and testing the sides round
//! a new corner carries what's known of their ends from one to the next.
//! spade still makes the start, until there's a triangle. The tests hold the
//! two against each other.

use robust::{incircle, orient2d, Coord};
use spade::handles::FixedVertexHandle;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use crate::geometry::Pt;
use crate::pour::outlines::Contour;

type Start = ConstrainedDelaunayTriangulation<Point2<f64>>;

/// A triangle of a layer's free space.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Face(u32);

impl Face {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// The number of all that's outside the triangles.
const OUTER: u32 = 0;

/// One way along a side. The two ways are numbered 2n and 2n + 1; a face is
/// on the left of each of its three.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Half {
    /// The next and last along the face's edge.
    next: u32,
    prev: u32,
    face: u32,
    /// The corner it starts at.
    from: u32,
}

#[derive(Clone, Default)]
pub(crate) struct Mesh {
    corners: Vec<[f64; 2]>,
    /// A way out of each corner.
    out: Vec<u32>,
    /// A way along the edge of each face, the outside first.
    faces: Vec<u32>,
    halves: Vec<Half>,
    /// Whether each side (half a way's number) is an outline's.
    fixed: Vec<bool>,
    /// Sides to test, kept to use its room again.
    to_test: Vec<(u32, Seen, Seen)>,
}

/// A corner as seen from the new one, and how far off it is, squared.
#[derive(Clone, Copy)]
struct Seen {
    x: f64,
    y: f64,
    far: f64,
}

impl Seen {
    #[inline(always)]
    fn new(corner: [f64; 2], from: [f64; 2]) -> Self {
        let (x, y) = (corner[0] - from[0], corner[1] - from[1]);
        let far = x * x + y * y;
        Self { x, y, far }
    }
}

/// Where a point is.
enum At {
    Corner(u32),
    Side(u32),
    Face(u32),
    /// Beyond an outer side.
    Outside(u32),
}

/// What a line meets on its way.
#[derive(Clone, Copy)]
enum Meets {
    Side(u32),
    Corner(u32),
    /// It runs along a side.
    Along(u32),
}

fn coord(p: [f64; 2]) -> Coord<f64> {
    Coord { x: p[0], y: p[1] }
}

/// Which side of the line from `a` to `b` the point `p` is on, exactly:
/// more than nothing on the left.
#[inline(always)]
fn side_of(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    orient2d(coord(a), coord(b), coord(p))
}

/// Whether `p`, on `b`'s side of `a`, isn't back behind `a`.
fn ahead(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> bool {
    (p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1]) >= 0.0
}

/// Whether the new corner is inside the circle through `a`, `b` and `c`
/// (clockwise), as it sees them. `exact` decides when it's too near to tell.
#[inline(always)]
fn in_circle(a: Seen, b: Seen, c: Seen, exact: impl FnOnce() -> f64) -> bool {
    // As `robust::incircle` begins.
    let (bc, cb) = (b.x * c.y, c.x * b.y);
    let (ca, ac) = (c.x * a.y, a.x * c.y);
    let (ab, ba) = (a.x * b.y, b.x * a.y);
    let is = a.far * (bc - cb) + b.far * (ca - ac) + c.far * (ab - ba);
    let most = (bc.abs() + cb.abs()) * a.far
        + (ca.abs() + ac.abs()) * b.far
        + (ab.abs() + ba.abs()) * c.far;
    const E: f64 = f64::EPSILON / 2.0;
    if is.abs() > (10.0 + 96.0 * E) * E * most {
        is < 0.0
    } else {
        exact() < 0.0
    }
}

/// Whether spade takes a corner here: it's a number, and neither so small
/// nor so large that the exact tests fail.
fn is_fit(p: [f64; 2]) -> bool {
    let fit = |v: &f64| {
        *v == 0.0 || (spade::MIN_ALLOWED_VALUE..=spade::MAX_ALLOWED_VALUE).contains(&v.abs())
    };
    p.iter().all(fit)
}

/// `area` triangulated, its outlines and holes' sides fixed; and whether
/// every side is (one that crosses another can't be).
pub(crate) fn triangulate(area: &[Contour]) -> (Mesh, bool) {
    let mut whole = true;
    let mut start = Start::new();
    let mut mesh: Option<Mesh> = None;
    let mut last = 0;
    let mut corners: Vec<u32> = Vec::new();
    for contour in area {
        corners.clear();
        for p in contour.iter().filter(|p| is_fit(**p)) {
            if let Some(mesh) = &mut mesh {
                last = mesh.insert(*p, last);
            } else if let Ok(corner) = start.insert(Point2::new(p[0], p[1])) {
                last = corner.index() as u32;
                if start.num_inner_faces() > 0 {
                    mesh = Some(Mesh::carry_on(&start, area.iter().map(Vec::len).sum()));
                }
            } else {
                continue;
            }
            corners.push(last);
        }
        whole &= corners.len() == contour.len();
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            whole &= a == b
                || match &mut mesh {
                    Some(mesh) => mesh.fix(a, b),
                    None => {
                        let [a, b] = [a, b].map(|v| FixedVertexHandle::from_index(v as usize));
                        !start.try_add_constraint(a, b).is_empty()
                    }
                };
        }
    }
    (mesh.unwrap_or_else(|| Mesh::carry_on(&start, 0)), whole)
}

impl Mesh {
    /// What spade has made so far, with room for `corners`.
    fn carry_on(start: &Start, corners: usize) -> Self {
        let mut mesh = Self {
            corners: Vec::with_capacity(corners),
            out: Vec::with_capacity(corners),
            faces: Vec::with_capacity(2 * corners),
            halves: Vec::with_capacity(6 * corners),
            fixed: Vec::with_capacity(3 * corners),
            to_test: Vec::new(),
        };
        for v in start.vertices() {
            mesh.corners.push([v.position().x, v.position().y]);
            let out = v.out_edge().map_or(0, |e| e.fix().index());
            mesh.out.push(out as u32);
        }
        // The outside's isn't asked for.
        mesh.faces.push(0);
        let sides = start.inner_faces().map(|f| f.adjacent_edge().fix().index());
        mesh.faces.extend(sides.map(|e| e as u32));
        mesh.halves.extend(start.directed_edges().map(|e| Half {
            next: e.next().fix().index() as u32,
            prev: e.prev().fix().index() as u32,
            face: e.face().fix().index() as u32,
            from: e.from().fix().index() as u32,
        }));
        let fixed = start.undirected_edges().map(|e| e.is_constraint_edge());
        mesh.fixed.extend(fixed);
        mesh
    }

    /// Every corner.
    pub fn corners(&self) -> impl ExactSizeIterator<Item = Pt> + '_ {
        self.corners.iter().map(|p| Pt::new(p[0], p[1]))
    }

    /// Every triangle.
    pub fn triangles(&self) -> impl ExactSizeIterator<Item = Face> {
        (1..self.faces.len() as u32).map(Face)
    }

    /// One past the largest [`Face::index`].
    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    /// The sides of a triangle, anticlockwise, it on the left of each.
    pub fn sides(&self, face: Face) -> [u32; 3] {
        let side = self.faces[face.index()];
        let half = self.half(side);
        [half.prev, side, half.next]
    }

    /// The corners of a triangle, anticlockwise: where [`Self::sides`] start.
    pub fn corners_of(&self, face: Face) -> [Pt; 3] {
        self.sides(face).map(|side| self.ends(side)[0])
    }

    /// Where `side` starts and ends.
    pub fn ends(&self, side: u32) -> [Pt; 2] {
        [side, side ^ 1].map(|e| {
            let p = self.at(self.half(e).from);
            Pt::new(p[0], p[1])
        })
    }

    /// The triangle on the left of `side`.
    pub fn left(&self, side: u32) -> Option<Face> {
        let face = self.half(side).face;
        (face != OUTER).then_some(Face(face))
    }

    /// The triangle on the right of `side`.
    pub fn right(&self, side: u32) -> Option<Face> {
        self.left(side ^ 1)
    }

    /// Whether `side` is an outline's.
    pub fn is_fixed(&self, side: u32) -> bool {
        self.fixed[side as usize >> 1]
    }

    /// Which side of `side` the point `p` is on, exactly: more than nothing
    /// on the left.
    pub fn which_side(&self, side: u32, p: Pt) -> f64 {
        self.query(side, [p.x, p.y])
    }

    /// The sides out of the corner `side` starts at, anticlockwise.
    pub fn round_start(&self, side: u32) -> impl Iterator<Item = u32> + '_ {
        self.round(self.half(side).from)
    }

    fn round(&self, corner: u32) -> impl Iterator<Item = u32> + '_ {
        let first = self.out[corner as usize];
        std::iter::successors(Some(first), move |e| {
            Some(self.anticlockwise(*e)).filter(|e| *e != first)
        })
    }

    #[inline(always)]
    fn half(&self, e: u32) -> Half {
        self.halves[e as usize]
    }

    #[inline(always)]
    fn half_mut(&mut self, e: u32) -> &mut Half {
        &mut self.halves[e as usize]
    }

    #[inline(always)]
    fn at(&self, corner: u32) -> [f64; 2] {
        self.corners[corner as usize]
    }

    #[inline(always)]
    fn from(&self, e: u32) -> u32 {
        self.half(e).from
    }

    #[inline(always)]
    fn to(&self, e: u32) -> u32 {
        self.half(e ^ 1).from
    }

    #[inline(always)]
    fn query(&self, e: u32, p: [f64; 2]) -> f64 {
        side_of(self.at(self.from(e)), self.at(self.to(e)), p)
    }

    /// The next way out of the corner `e` starts at, and the last.
    #[inline(always)]
    fn anticlockwise(&self, e: u32) -> u32 {
        self.half(e).prev ^ 1
    }

    #[inline(always)]
    fn clockwise(&self, e: u32) -> u32 {
        self.half(e ^ 1).next
    }

    /// A corner near `p`: none next to it is nearer, walking from `start`.
    fn near(&self, start: u32, p: [f64; 2]) -> u32 {
        let far = |v: u32| Seen::new(self.at(v), p).far;
        let (mut corner, mut least) = (start, far(start));
        loop {
            let nearer = self.round(corner).find_map(|e| {
                let to = self.to(e);
                let far = far(to);
                (far < least).then_some((to, far))
            });
            match nearer {
                Some(next) => (corner, least) = next,
                None => return corner,
            }
        }
    }

    /// Where `p` is, from the corner `start`.
    fn locate(&self, p: [f64; 2], start: u32) -> At {
        let mut e = self.out[self.near(start, p) as usize];
        let mut q = self.query(e, p);
        let mut left = q >= 0.0;
        for _ in 0..self.halves.len() {
            for corner in [self.from(e), self.to(e)] {
                if self.at(corner) == p {
                    return At::Corner(corner);
                }
            }
            if q == 0.0 {
                // In line with it, past an end.
                if self.half(e).face == OUTER {
                    e ^= 1;
                }
                e = self.half(e).prev;
                q = self.query(e, p);
                left = q >= 0.0;
                continue;
            }
            let on = if left { e } else { e ^ 1 };
            let half = self.half(on);
            if half.face == OUTER {
                return At::Outside(on);
            }
            let turned = if left {
                self.anticlockwise(e)
            } else {
                self.clockwise(e)
            };
            let turned_q = self.query(turned, p);
            if turned_q == 0.0 || (turned_q > 0.0) == left {
                (e, q) = (turned, turned_q);
                continue;
            }
            // Between the two: in this face, or past its third side.
            let across = if left { half.next } else { half.prev };
            let across_q = self.query(across, p);
            if across_q == 0.0 {
                return At::Side(across);
            }
            if across_q > 0.0 {
                return At::Face(half.face);
            }
            (e, q) = (across ^ 1, -across_q);
            if self.half(e).face != OUTER {
                e = self.half(e).prev;
                q = self.query(e, p);
            }
            left = q >= 0.0;
        }
        self.look_everywhere(p)
    }

    /// Where `p` is, asking every triangle: the walk can go round for ever
    /// among fixed sides. (spade gives up there.)
    fn look_everywhere(&self, p: [f64; 2]) -> At {
        for face in self.triangles() {
            let sides = self.sides(face);
            let queries = sides.map(|e| self.query(e, p));
            if queries.iter().any(|q| *q < 0.0) {
                continue;
            }
            if let Some(e) = sides.into_iter().find(|e| self.at(self.from(*e)) == p) {
                return At::Corner(self.from(e));
            }
            let on = queries.iter().position(|q| *q == 0.0);
            return on.map_or(At::Face(face.0), |i| At::Side(sides[i]));
        }
        let outer = (0..self.halves.len() as u32)
            .find(|e| self.half(*e).face == OUTER && self.query(*e, p) > 0.0);
        At::Outside(outer.expect("a point is in a triangle or beyond an outer side"))
    }

    /// Adds a corner at `p`, looked for from the corner `start`; the one
    /// that's there, if there is.
    fn insert(&mut self, p: [f64; 2], start: u32) -> u32 {
        let at = self.locate(p, start);
        if let At::Corner(corner) = at {
            // Zero and minus zero are the same place.
            self.corners[corner as usize] = p;
            return corner;
        }
        let new = self.corners.len() as u32;
        self.corners.push(p);
        self.out.push(0);
        match at {
            At::Face(face) => {
                self.split_face(face, new);
                self.settle_round(new);
            }
            At::Side(e) => {
                let parts = if self.half(e).face == OUTER {
                    self.split_outer(e ^ 1, new)
                } else if self.half(e ^ 1).face == OUTER {
                    self.split_outer(e, new)
                } else {
                    self.split_side(e, new)
                };
                let fixed = self.is_fixed(e);
                for part in parts {
                    self.fixed[part as usize >> 1] = fixed;
                }
                self.settle_round(new);
            }
            At::Outside(e) => self.add_outside(e, new),
            At::Corner(_) => {}
        }
        new
    }

    /// Adds a side, as its two ways; gives the first's number.
    fn add_side(&mut self, there: Half, back: Half) {
        self.halves.extend([there, back]);
        self.fixed.push(false);
    }

    /// Joins the corner `new`, in the triangle `f0`, to its three.
    fn split_face(&mut self, f0: u32, new: u32) {
        let e0 = self.faces[f0 as usize];
        let e1 = self.half(e0).next;
        let e2 = self.half(e1).next;
        let [v0, v1, v2] = [e0, e1, e2].map(|e| self.from(e));
        let n = self.halves.len() as u32;
        let (e3, e4, e5, e6, e7, e8) = (n, n + 1, n + 2, n + 3, n + 4, n + 5);
        let f1 = self.faces.len() as u32;
        let f2 = f1 + 1;
        self.faces.extend([e1, e2]);
        self.out[new as usize] = e4;
        let half = |next, prev, face, from| Half {
            next,
            prev,
            face,
            from,
        };
        *self.half_mut(e0) = half(e3, e8, f0, v0);
        *self.half_mut(e1) = half(e5, e4, f1, v1);
        *self.half_mut(e2) = half(e7, e6, f2, v2);
        self.add_side(half(e8, e0, f0, v1), half(e1, e5, f1, new));
        self.add_side(half(e4, e1, f1, v2), half(e2, e7, f2, new));
        self.add_side(half(e6, e2, f2, v0), half(e0, e3, f0, new));
    }

    /// Splits `e0`, with a triangle on each side, at the corner `new`; its
    /// two parts.
    fn split_side(&mut self, e0: u32, new: u32) -> [u32; 2] {
        let t0 = e0 ^ 1;
        let (edge, twin) = (self.half(e0), self.half(t0));
        let (ep, en, tn, tp) = (edge.prev, edge.next, twin.next, twin.prev);
        let (f0, f1) = (edge.face, twin.face);
        let f2 = self.faces.len() as u32;
        let f3 = f2 + 1;
        let n = self.halves.len() as u32;
        let (e1, t1, e2, t2, e3, t3) = (n, n + 1, n + 2, n + 3, n + 4, n + 5);
        let (v1, v2, v3, v4) = (edge.from, self.from(tp), twin.from, self.from(ep));
        let half = |next, prev, face, from| Half {
            next,
            prev,
            face,
            from,
        };
        *self.half_mut(e0) = half(t3, ep, f0, v1);
        *self.half_mut(t0) = half(tn, e1, f1, new);
        self.add_side(half(t0, tn, f1, v2), half(tp, e2, f2, new));
        self.add_side(half(t1, tp, f2, v3), half(en, e3, f3, new));
        self.add_side(half(t2, en, f3, v4), half(ep, e0, f0, new));
        *self.half_mut(en) = half(e3, t2, f3, v3);
        *self.half_mut(tp) = half(e2, t1, f2, v2);
        self.half_mut(tn).next = e1;
        self.half_mut(ep).prev = t3;
        self.out[new as usize] = t0;
        self.out[v3 as usize] = e2;
        self.faces[f0 as usize] = e0;
        self.faces[f1 as usize] = e1;
        self.faces.extend([e2, e3]);
        [e0, t2]
    }

    /// Splits `e`, with a triangle on its left only, at the corner `new`;
    /// its two parts.
    fn split_outer(&mut self, e: u32, new: u32) -> [u32; 2] {
        let t = e ^ 1;
        let (edge, twin) = (self.half(e), self.half(t));
        let (en, ep) = (edge.next, edge.prev);
        let (across, to) = (self.from(ep), twin.from);
        let face = self.faces.len() as u32;
        let n = self.halves.len() as u32;
        let (e1, t1, e2, t2) = (n, n + 1, n + 2, n + 3);
        let half = |next, prev, face, from| Half {
            next,
            prev,
            face,
            from,
        };
        self.add_side(half(e2, en, face, across), half(ep, e, edge.face, new));
        self.add_side(half(en, e1, face, new), half(t, twin.prev, twin.face, to));
        self.faces.push(e2);
        self.half_mut(twin.prev).next = t2;
        *self.half_mut(en) = half(e1, e2, face, to);
        self.half_mut(ep).prev = t1;
        self.half_mut(e).next = t1;
        self.half_mut(t).prev = t2;
        self.half_mut(t).from = new;
        self.out[new as usize] = e2;
        self.out[to as usize] = t2;
        self.faces[edge.face as usize] = e;
        [e, e2]
    }

    /// Joins the corner `new`, beyond the outer side `e`, to every corner it
    /// sees.
    fn add_outside(&mut self, e: u32, new: u32) {
        let p = self.at(new);
        let edge = self.half(e);
        let to = self.to(e);
        let face = self.faces.len() as u32;
        let n = self.halves.len() as u32;
        let (on, on_back, back, back_on) = (n, n + 1, n + 2, n + 3);
        let half = |next, prev, face, from| Half {
            next,
            prev,
            face,
            from,
        };
        self.add_side(
            half(back, e, face, to),
            half(edge.next, back_on, OUTER, new),
        );
        self.add_side(
            half(e, on, face, new),
            half(on_back, edge.prev, OUTER, edge.from),
        );
        self.faces.push(e);
        self.out[new as usize] = back;
        *self.half_mut(e) = half(on, back, face, edge.from);
        self.half_mut(edge.next).prev = on_back;
        self.half_mut(edge.prev).next = back_on;
        self.settle(e);
        // Those before it, then those after.
        let mut at = back_on;
        loop {
            at = self.half(at).prev;
            if self.query(at, p) <= 0.0 {
                break;
            }
            let outer = self.close(at);
            self.settle(at);
            at = outer;
        }
        let mut at = on_back;
        loop {
            let next = self.half(at).next;
            if self.query(next, p) <= 0.0 {
                break;
            }
            let outer = self.close(at);
            self.settle(next);
            at = outer;
        }
    }

    /// Makes a triangle of the outer way `e` and the next; its new side's
    /// outer way.
    fn close(&mut self, e: u32) -> u32 {
        let edge = self.half(e);
        let next = self.half(edge.next);
        let to = self.to(edge.next);
        let face = self.faces.len() as u32;
        let inner = self.halves.len() as u32;
        let outer = inner + 1;
        self.add_side(
            Half {
                next: e,
                prev: edge.next,
                face,
                from: to,
            },
            Half {
                next: next.next,
                prev: edge.prev,
                face: OUTER,
                from: edge.from,
            },
        );
        self.half_mut(edge.prev).next = outer;
        self.half_mut(next.next).prev = outer;
        self.half_mut(e).prev = inner;
        self.half_mut(edge.next).next = inner;
        self.half_mut(e).face = face;
        self.half_mut(edge.next).face = face;
        self.faces.push(inner);
        outer
    }

    /// Turns the sides round the corner `new` that aren't Delaunay now.
    fn settle_round(&mut self, new: u32) {
        // Four at most: it's in a triangle, or on a side.
        let (mut across, mut n) = ([0; 4], 0);
        for e in self.round(new) {
            let half = self.half(e);
            if half.face != OUTER {
                across[n] = half.next;
                n += 1;
            }
        }
        for e in &across[..n] {
            self.settle(*e);
        }
    }

    /// Turns `e` if its circle holds the new corner, across the triangle on
    /// its left, then the sides that leaves in question.
    fn settle(&mut self, e: u32) {
        let p = self.at(self.from(self.half(e).prev));
        let seen = |corner| Seen::new(corner, p);
        let mut to_test = std::mem::take(&mut self.to_test);
        let ends = [self.from(e), self.to(e)].map(|v| seen(self.at(v)));
        to_test.push((e, ends[0], ends[1]));
        while let Some((e, a, b)) = to_test.pop() {
            if self.is_fixed(e) {
                continue;
            }
            let twin = self.half(e ^ 1);
            if twin.face == OUTER {
                continue;
            }
            let far = self.at(self.from(twin.prev));
            let c = seen(far);
            let exact = || {
                let ends = [self.from(e), twin.from].map(|v| coord(self.at(v)));
                incircle(ends[0], ends[1], coord(far), coord(p))
            };
            if in_circle(a, b, c, exact) {
                to_test.push((twin.next, a, c));
                to_test.push((twin.prev, c, b));
                self.turn(e);
            }
        }
        self.to_test = to_test;
    }

    /// Turns a side to the other diagonal of the two triangles beside it.
    #[inline(always)]
    fn turn(&mut self, e: u32) {
        let e = e & !1;
        let t = e ^ 1;
        let (edge, twin) = (self.half(e), self.half(t));
        let (en, ep, tn, tp) = (edge.next, edge.prev, twin.next, twin.prev);
        let (a, b) = (self.from(ep), self.from(tp));
        let left = |next, prev, from| Half {
            next,
            prev,
            face: edge.face,
            from,
        };
        let right = |next, prev, from| Half {
            next,
            prev,
            face: twin.face,
            from,
        };
        *self.half_mut(en) = left(e, tp, twin.from);
        *self.half_mut(e) = left(tp, en, a);
        *self.half_mut(tp) = left(en, e, b);
        *self.half_mut(tn) = right(t, ep, edge.from);
        *self.half_mut(t) = right(ep, tn, b);
        *self.half_mut(ep) = right(tn, t, a);
        self.out[edge.from as usize] = tn;
        self.out[twin.from as usize] = en;
        self.faces[edge.face as usize] = e;
        self.faces[twin.face as usize] = t;
    }

    /// Fixes the straight way between two corners, as one side or, with
    /// corners on it, several. Whether it did: one that crosses a fixed side
    /// can't be.
    fn fix(&mut self, from: u32, to: u32) -> bool {
        // Most often it's a side already.
        let there = self.round(from).find(|e| self.to(*e) == to);
        if let Some(e) = there {
            self.fixed[e as usize >> 1] = true;
            return true;
        }
        let ends = [self.at(from), self.at(to)];
        // The sides it crosses up to each corner on it, and those along it.
        let mut crossed: Vec<(Vec<u32>, u32)> = Vec::new();
        let mut done: Vec<u32> = Vec::new();
        let mut crossing = Vec::new();
        let mut meets = Some(Meets::Corner(from));
        while let Some(now) = meets {
            match now {
                Meets::Side(e) if self.is_fixed(e) => return false,
                Meets::Side(e) => crossing.push(e),
                Meets::Corner(corner) => {
                    if !crossing.is_empty() {
                        crossed.push((std::mem::take(&mut crossing), corner));
                    }
                }
                Meets::Along(e) => done.push(e),
            }
            meets = self.next_met(now, ends);
        }
        for (sides, corner) in crossed {
            done.extend(self.clear(&sides, corner));
        }
        for e in &done {
            self.fixed[*e as usize >> 1] = true;
        }
        !done.is_empty()
    }

    /// What the line between `ends` meets after `now`.
    fn next_met(&self, now: Meets, [a, b]: [[f64; 2]; 2]) -> Option<Meets> {
        match now {
            Meets::Side(e) => {
                let half = self.half(e);
                if half.face == OUTER {
                    return None;
                }
                let crosses = |e| self.crosses(e, a, b);
                match (crosses(half.prev), crosses(half.next)) {
                    (true, false) => Some(Meets::Side(half.prev ^ 1)),
                    (false, true) => Some(Meets::Side(half.next ^ 1)),
                    (true, true) => Some(Meets::Corner(self.from(half.prev))),
                    (false, false) => None,
                }
            }
            Meets::Corner(corner) if self.at(corner) == b => None,
            Meets::Corner(corner) => self.out_towards(corner, b),
            Meets::Along(e) => {
                let to = self.to(e);
                let p = self.at(to);
                let along = ahead(a, b, p) && ahead(b, a, p);
                (a != b && along).then_some(Meets::Corner(to))
            }
        }
    }

    /// Whether the line from `a` to `b` crosses the side `e`, or touches it.
    fn crosses(&self, e: u32, a: [f64; 2], b: [f64; 2]) -> bool {
        let (p, q) = (self.at(self.from(e)), self.at(self.to(e)));
        let sign = |v: f64| i8::from(v > 0.0) - i8::from(v < 0.0);
        sign(side_of(p, q, a)) != sign(side_of(p, q, b))
            && sign(side_of(a, b, p)) != sign(side_of(a, b, q))
    }

    /// What a line out of `corner` to `b` meets first.
    fn out_towards(&self, corner: u32, b: [f64; 2]) -> Option<Meets> {
        let is_along =
            |e: u32, q: f64| q == 0.0 && ahead(self.at(self.from(e)), self.at(self.to(e)), b);
        let mut e = self.out[corner as usize];
        let mut q = self.query(e, b);
        let left = q > 0.0;
        for _ in 0..self.halves.len() {
            if is_along(e, q) {
                return Some(Meets::Along(e));
            }
            let next = if left {
                self.anticlockwise(e)
            } else {
                self.clockwise(e)
            };
            let next_q = self.query(next, b);
            if is_along(next, next_q) {
                return Some(Meets::Along(next));
            }
            let between = if left { e } else { next };
            if self.half(between).face == OUTER {
                return None;
            }
            if left == (next_q < 0.0) {
                let across = if left {
                    self.half(e).next
                } else {
                    self.half(e ^ 1).prev
                } ^ 1;
                return (self.query(across, b) >= 0.0).then_some(Meets::Side(across));
            }
            (e, q) = (next, next_q);
        }
        None
    }

    /// Turns the sides `crossed` on the way to the corner `to` out of the
    /// way of it; the way itself, a side now.
    fn clear(&mut self, crossed: &[u32], to: u32) -> Option<u32> {
        let first = self.half(*crossed.first()? ^ 1);
        let (start, end) = (first.prev, first.next);
        for e in crossed {
            self.turn(*e);
        }
        // What's round the ones turned stays while they're settled.
        let mut held: Vec<usize> = Vec::new();
        let mut hold = |fixed: &mut [bool], e: u32| {
            let side = e as usize >> 1;
            if !std::mem::replace(&mut fixed[side], true) {
                held.push(side);
            }
        };
        hold(&mut self.fixed, start);
        hold(&mut self.fixed, end);
        let mut way = None;
        let mut e = start;
        while e != end ^ 1 {
            let next = self.half(e).next;
            if self.to(e) == to {
                self.fixed[e as usize >> 1] = true;
                way = Some(e);
            }
            hold(&mut self.fixed, next);
            e = self.anticlockwise(e);
        }
        let mut to_test: Vec<u32> = crossed.iter().map(|e| e & !1).collect();
        while let Some(e) = to_test.pop() {
            if self.is_fixed(e) || !self.should_turn(e) {
                continue;
            }
            let (edge, twin) = (self.half(e), self.half(e ^ 1));
            for beside in [edge.next, edge.prev, twin.next, twin.prev] {
                let beside = beside & !1;
                if !to_test.contains(&beside) {
                    to_test.push(beside);
                }
            }
            self.turn(e);
        }
        for side in held {
            self.fixed[side] = false;
        }
        way
    }

    /// Whether the side `e` isn't Delaunay, or is bent the wrong way at the
    /// edge.
    fn should_turn(&self, e: u32) -> bool {
        let (edge, twin) = (self.half(e), self.half(e ^ 1));
        let (from, to) = (self.at(edge.from), self.at(twin.from));
        let across = |half: Half| (half.face != OUTER).then(|| self.at(self.from(half.prev)));
        match (across(edge), across(twin)) {
            (Some(l), Some(r)) => incircle(coord(l), coord(to), coord(from), coord(r)) < 0.0,
            (None, Some(r)) => side_of(r, from, to) >= 0.0,
            (Some(l), None) => side_of(l, to, from) >= 0.0,
            (None, None) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pour::outlines::{capsule, circle};
    use crate::random::Random;

    /// As [`triangulate`], by spade alone.
    fn by_spade(area: &[Contour]) -> (Mesh, bool) {
        let mut start = Start::new();
        let mut whole = true;
        for contour in area {
            let points = contour.iter().map(|p| Point2::new(p[0], p[1]));
            let corners: Vec<_> = points.filter_map(|p| start.insert(p).ok()).collect();
            whole &= corners.len() == contour.len();
            for (i, &a) in corners.iter().enumerate() {
                let b = corners[(i + 1) % corners.len()];
                whole &= a == b || !start.try_add_constraint(a, b).is_empty();
            }
        }
        (Mesh::carry_on(&start, 0), whole)
    }

    /// Checks they're the same, numbers and all.
    fn check(area: &[Contour]) -> bool {
        let (ours, whole) = triangulate(area);
        let (spades, spades_whole) = by_spade(area);
        assert_eq!(ours.corners, spades.corners);
        assert_eq!(ours.out, spades.out);
        assert_eq!(ours.faces[1..], spades.faces[1..]);
        assert_eq!(ours.halves, spades.halves);
        assert_eq!(ours.fixed, spades.fixed);
        assert_eq!(whole, spades_whole);
        whole
    }

    #[test]
    fn it_makes_what_spade_does() {
        let mut random = Random(7);
        let mut crossed = 0;
        for round in 0..300 {
            // On a coarse grid many corners are in line, on one circle or
            // the same; off it hardly any are.
            let step = [0.0, 0.5, 2.0][round % 3];
            let mut at = |most: f64| {
                let v = random.unit() * most;
                if step > 0.0 {
                    (v / step).round() * step
                } else {
                    v
                }
            };
            let mut area: Vec<Contour> =
                vec![vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]]];
            for i in 0..round % 40 {
                let (a, b) = (Pt::new(at(44.0), at(33.0)), Pt::new(at(44.0), at(33.0)));
                area.push(match i % 4 {
                    0 => circle(a, 0.5 + at(2.0)),
                    1 => capsule(a, b, 0.4),
                    2 => vec![[a.x, a.y], [b.x, a.y], [b.x, b.y], [a.x, b.y]],
                    _ => vec![[a.x, a.y], [b.x, b.y], [at(44.0), at(33.0)]],
                });
            }
            crossed += usize::from(!check(&area));
        }
        assert!(
            (50..290).contains(&crossed),
            "{crossed} had sides that cross"
        );
    }

    #[test]
    fn corners_in_line_and_none_at_all_are_as_spade_has_them() {
        let line = vec![[0.0, 0.0], [2.0, 0.0], [1.0, 0.0], [3.0, 0.0]];
        let dot = vec![[5.0, 5.0]; 3];
        let square = vec![[0.0, 1.0], [4.0, 1.0], [4.0, 5.0], [0.0, 5.0]];
        check(&[]);
        check(std::slice::from_ref(&line));
        check(std::slice::from_ref(&dot));
        check(&[line.clone(), dot.clone(), square.clone()]);
        check(&[square, line, dot]);
        // Not a number, and too small a one, are passed over.
        let odd = vec![
            [0.0, 0.0],
            [f64::NAN, 1.0],
            [1.0, 1e-60],
            [1.0, 1.0],
            [0.0, 1.0],
        ];
        assert!(!triangulate(&[odd]).1);
    }

    #[test]
    fn a_point_is_found_by_asking_every_triangle_too() {
        let hole = circle(Pt::new(5.0, 5.0), 2.0);
        let board = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let (mesh, _) = triangulate(&[board, hole]);
        for i in -2..=12 {
            for j in -2..=12 {
                let p = [f64::from(i), f64::from(j)];
                let same = match (mesh.locate(p, 0), mesh.look_everywhere(p)) {
                    (At::Corner(a), At::Corner(b)) | (At::Face(a), At::Face(b)) => a == b,
                    (At::Side(a), At::Side(b)) => a >> 1 == b >> 1,
                    (At::Outside(a), At::Outside(b)) => {
                        mesh.query(a, p) > 0.0 && mesh.query(b, p) > 0.0
                    }
                    _ => false,
                };
                assert!(same, "at {p:?}");
            }
        }
    }
}
