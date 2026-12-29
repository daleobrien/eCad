//! What's left of a layer once the room copper needs is cut out of it
//! ([`cut_out`]). A route laid changes a little of that, so what it hasn't
//! come near is kept and used again.
//!
//! The contours to cut are put in clusters: those that meet, straight or
//! through others. A cluster is cut on its own, and its holes kept
//! ([`Kept`]) by what it's made of. One with many contours, most often what
//! joins the board's edge, is first added up by tiles ([`TILE`]), each kept
//! as well, so a contour more costs its own tile and putting the tiles
//! together, which have far fewer corners than what they're made of.
//!
//! All of it is worked out on the one grid `i_overlay` would use for the
//! whole layer, so a corner is where cutting it all at once puts it, or a
//! step of the grid (about 1e-7 mm) away where tiles were put together. The
//! contours come in the same order too: the order decides the triangulation
//! where there's more than one.

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;
use std::sync::{Arc, LazyLock, Mutex};

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::ShapeType;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::core::solver::{Precision, Solver, Strategy};
use i_overlay::float::overlay::FloatOverlay;
use i_overlay::i_float::adapter::FloatPointAdapter;

use crate::geometry::Pt;
use crate::pour::outlines::{shape_contains, signed_area, Contour};
use crate::threads::lock;

/// Where `i_overlay` puts points: whole numbers, so many to a millimetre.
type Grid = FloatPointAdapter<[f64; 2], i32>;

/// Contours nearer than this count as meeting, millimetres: many steps of
/// the grid.
const NEAR: f64 = 1e-5;

/// How far outside a cluster the box it's cut from is, millimetres.
const ROUND: f64 = 1e-4;

/// The side of a tile, millimetres. From 2.5 to 10 it's much the same.
const TILE: f64 = 5.0;

/// The most contours a cluster is cut with at once, not by tiles.
const FEW: usize = 16;

/// The most corners kept, about, twice over ([`Kept`]): 16 MB each.
const CORNERS_KEPT: usize = 1_000_000;

/// What's left of `board` with `clip` cut out of it, filled by non-zero
/// winding: the outlines anticlockwise, each followed by its holes,
/// clockwise. The first `strips` of `clip` are those along the board's edge.
/// In `clip` a hole comes after the outline it's in.
pub(super) fn cut_out(board: &Contour, clip: &[Contour], strips: usize) -> Vec<Contour> {
    if board.is_empty() {
        return Vec::new();
    }
    let grid = Grid::with_iter_conservative(board.iter().chain(clip.iter().flatten()));
    let pieces: Vec<Piece> = clip.iter().map(Piece::new).collect();
    let cutter = Cutter {
        board,
        key: [grid.offset(), [grid.dir_scale(), 0.0]]
            .iter()
            .chain(board)
            .flatten()
            .fold(Mark::default(), |mark, v| mark.and(v.to_bits())),
        grid,
    };
    let mut out: Vec<Contour> = Vec::new();
    for (first, cluster) in clusters(&pieces, strips) {
        let at_edge = first < strips;
        // One clear of the edge is all on the board, or all off it.
        if !at_edge && !cutter.on_board(pieces[first].contour) {
            continue;
        }
        out.extend(cutter.cut(&cluster, at_edge).iter().cloned());
    }
    in_order(out)
}

/// A contour to cut, and what's asked of it over and over.
struct Piece<'a> {
    contour: &'a Contour,
    /// Least x and y, most x and y.
    bounds: [f64; 4],
    /// Whether it's convex, and anticlockwise.
    convex: bool,
    mark: Mark,
}

impl<'a> Piece<'a> {
    fn new(contour: &'a Contour) -> Self {
        let none = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        Self {
            contour,
            bounds: contour
                .iter()
                .fold(none, |b, p| around(b, [p[0], p[1], p[0], p[1]])),
            convex: is_convex(contour),
            mark: contour
                .iter()
                .flatten()
                .fold(Mark::default().and(contour.len() as u64), |mark, v| {
                    mark.and(v.to_bits())
                }),
        }
    }

    /// Whether they may meet. Sure for two convex ones; else it goes by
    /// their boxes, and may say so when they don't.
    fn meets(&self, other: &Self) -> bool {
        let ([a0, b0, a1, b1], [c0, d0, c1, d1]) = (self.bounds, other.bounds);
        let boxes = a0 <= c1 + NEAR && c0 <= a1 + NEAR && b0 <= d1 + NEAR && d0 <= b1 + NEAR;
        let apart = || beyond_a_side(self.contour, other.contour);
        let apart_too = || beyond_a_side(other.contour, self.contour);
        boxes && !(self.convex && other.convex && (apart() || apart_too()))
    }

    /// The tile its middle is in.
    fn tile(&self) -> (i64, i64) {
        let [x0, y0, x1, y1] = self.bounds;
        let at = |a: f64, b: f64| ((a + b) / 2.0 / TILE).floor() as i64;
        (at(x0, x1), at(y0, y1))
    }
}

/// The box round two.
fn around(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Whether `contour` turns left at every corner, and once round in all.
fn is_convex(contour: &Contour) -> bool {
    let n = contour.len();
    let mut turned = 0.0;
    let left = (0..n).all(|i| {
        let (a, b, c) = (contour[i], contour[(i + 1) % n], contour[(i + 2) % n]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let cross = u[0] * v[1] - u[1] * v[0];
        turned += cross.atan2(u[0] * v[0] + u[1] * v[1]);
        cross >= -1e-12
    });
    left && (turned - TAU).abs() < 1e-6
}

/// Whether all of `other` is outside one of the sides of `convex`.
fn beyond_a_side(convex: &Contour, other: &Contour) -> bool {
    (0..convex.len()).any(|i| {
        let (a, b) = (convex[i], convex[(i + 1) % convex.len()]);
        let out = [b[1] - a[1], a[0] - b[0]];
        let long = (out[0] * out[0] + out[1] * out[1]).sqrt();
        let beyond = |p: &[f64; 2]| (p[0] - a[0]) * out[0] + (p[1] - a[1]) * out[1] > NEAR * long;
        long > 1e-12 && other.iter().all(beyond)
    })
}

/// `pieces` in clusters, each by the place of its first and in order; the
/// first `strips` are in one.
fn clusters<'a, 'b>(pieces: &'b [Piece<'a>], strips: usize) -> BTreeMap<usize, Vec<&'b Piece<'a>>> {
    // Each piece's way to the first of its cluster.
    let mut up: Vec<usize> = (0..pieces.len())
        .map(|i| if i < strips { 0 } else { i })
        .collect();
    fn first(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut across: Vec<usize> = (0..pieces.len()).collect();
    across.sort_by(|a, b| pieces[*a].bounds[0].total_cmp(&pieces[*b].bounds[0]));
    // Those that go on as far as the one looked at.
    let mut live: Vec<usize> = Vec::new();
    for i in across {
        live.retain(|j| pieces[*j].bounds[2] >= pieces[i].bounds[0] - NEAR);
        for &j in &live {
            let (a, b) = (first(&mut up, i), first(&mut up, j));
            if a != b && pieces[i].meets(&pieces[j]) {
                up[a.max(b)] = a.min(b);
            }
        }
        live.push(i);
    }
    let mut out: BTreeMap<usize, Vec<&Piece>> = BTreeMap::new();
    for (i, piece) in pieces.iter().enumerate() {
        out.entry(first(&mut up, i)).or_default().push(piece);
    }
    out
}

struct Cutter<'a> {
    board: &'a Contour,
    grid: Grid,
    /// Names the board and the grid.
    key: Mark,
}

/// What a kept shape is.
#[derive(Clone, Copy)]
enum What {
    Cluster,
    AtEdge,
    Tile,
}

impl Cutter<'_> {
    fn on_board(&self, contour: &Contour) -> bool {
        let board = std::slice::from_ref(self.board);
        contour
            .first()
            .is_some_and(|p| shape_contains(board, Pt::new(p[0], p[1])))
    }

    fn key(&self, what: What, pieces: &[&Piece]) -> Mark {
        let start = self.key.and(what as u64);
        pieces.iter().fold(start, |mark, p| mark.with(p.mark))
    }

    /// What `cluster` leaves: the holes it makes and what's free inside
    /// them, or with `at_edge` what's left of the board.
    fn cut(&self, cluster: &[&Piece], at_edge: bool) -> Arc<Vec<Contour>> {
        let what = if at_edge { What::AtEdge } else { What::Cluster };
        kept(self.key(what, cluster), || {
            let parts = self.parts(cluster);
            let clip = parts.iter().flat_map(|part| part.iter());
            if at_edge {
                return self.overlay(self.board, clip, OverlayRule::Difference);
            }
            // Cut from a box round it, which comes first and is left out.
            let boxes = cluster.iter().map(|p| p.bounds);
            let [x0, y0, x1, y1] = boxes.reduce(around).unwrap_or_default();
            let (x0, y0, x1, y1) = (x0 - ROUND, y0 - ROUND, x1 + ROUND, y1 + ROUND);
            let round = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            let mut left = self.overlay(&round, clip, OverlayRule::Difference);
            left.drain(..1.min(left.len()));
            left
        })
    }

    /// `cluster` as contours to cut out: added up by tiles if there are many.
    fn parts(&self, cluster: &[&Piece]) -> Vec<Arc<Vec<Contour>>> {
        let as_they_are =
            |pieces: &[&Piece]| Arc::new(pieces.iter().map(|p| p.contour.clone()).collect());
        if cluster.len() <= FEW {
            return vec![as_they_are(cluster)];
        }
        let mut tiles: BTreeMap<(i64, i64), Vec<&Piece>> = BTreeMap::new();
        let mut tile = (0, 0);
        for piece in cluster {
            // A hole goes with its outline, or it would be cut out of nothing.
            if piece.convex || signed_area(piece.contour) >= 0.0 {
                tile = piece.tile();
            }
            tiles.entry(tile).or_default().push(piece);
        }
        tiles
            .into_values()
            .map(|pieces| match pieces.len() {
                1 => as_they_are(&pieces),
                _ => kept(self.key(What::Tile, &pieces), || {
                    let all = pieces.iter().map(|p| p.contour);
                    self.overlay(&Vec::new(), all, OverlayRule::Union)
                }),
            })
            .collect()
    }

    fn overlay<'c>(
        &self,
        subject: &Contour,
        clip: impl Iterator<Item = &'c Contour>,
        rule: OverlayRule,
    ) -> Vec<Contour> {
        let solver = Solver::with_strategy_and_precision(Strategy::Frag, Precision::HIGH);
        let grid = self.grid.clone();
        let subject = FloatOverlay::<[f64; 2]>::new_custom(grid, Default::default(), solver, 0)
            .unsafe_add_contour(subject, ShapeType::Subject);
        clip.fold(subject, |all, c| all.unsafe_add_contour(c, ShapeType::Clip))
            .overlay(rule, FillRule::NonZero)
            .into_iter()
            .flatten()
            .collect()
    }
}

/// `contours` as `i_overlay` gives them: outlines by their leftmost point,
/// each followed by the holes in it, by theirs.
fn in_order(contours: Vec<Contour>) -> Vec<Contour> {
    let leftmost = |c: &Contour| {
        let points = c.iter().copied();
        points
            .min_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])))
            .unwrap_or_default()
    };
    let mut all: Vec<([f64; 2], Contour)> =
        contours.into_iter().map(|c| (leftmost(&c), c)).collect();
    all.sort_by(|(a, _), (b, _)| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let (outlines, holes): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|(_, c)| signed_area(c) >= 0.0);
    let areas: Vec<f64> = outlines.iter().map(|(_, c)| signed_area(c)).collect();
    let mut shapes: Vec<Vec<Contour>> = outlines.into_iter().map(|(_, c)| vec![c]).collect();
    for (at, hole) in holes {
        // The smallest it's in.
        let p = Pt::new(at[0], at[1]);
        let round = (0..shapes.len())
            .filter(|_| shapes.len() > 1)
            .filter(|i| shape_contains(&shapes[*i][..1], p))
            .min_by(|a, b| areas[*a].total_cmp(&areas[*b]));
        if let Some(shape) = shapes.get_mut(round.unwrap_or(0)) {
            shape.push(hole);
        }
    }
    shapes.into_iter().flatten().collect()
}

/// Names contours by every bit of their corners. 128 bits, so no two of the
/// millions a run makes share one.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Mark(u128);

impl Mark {
    fn and(self, value: u64) -> Self {
        const BY: u128 = 0x2d35_8dcc_aa6c_78a5_8bb8_4b93_962e_acc9;
        let mixed = (self.0 ^ u128::from(value))
            .wrapping_add(1)
            .wrapping_mul(BY);
        Self(mixed ^ (mixed >> 67))
    }

    fn with(self, other: Self) -> Self {
        self.and(other.0 as u64).and((other.0 >> 64) as u64)
    }
}

/// Clusters and tiles worked out, for every router: what each is depends on
/// its [`Mark`] and nothing else. When there are enough, those not asked for
/// since the last time there were are let go.
#[derive(Default)]
struct Kept {
    new: HashMap<Mark, Arc<Vec<Contour>>>,
    old: HashMap<Mark, Arc<Vec<Contour>>>,
    /// The corners in `new`.
    corners: usize,
}

static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

impl Kept {
    fn get(&mut self, key: Mark) -> Option<Arc<Vec<Contour>>> {
        if let Some(shape) = self.new.get(&key) {
            return Some(shape.clone());
        }
        let shape = self.old.remove(&key)?;
        self.put(key, &shape);
        Some(shape)
    }

    fn put(&mut self, key: Mark, shape: &Arc<Vec<Contour>>) {
        self.corners += shape.iter().map(Vec::len).sum::<usize>();
        self.new.insert(key, shape.clone());
        if self.corners > CORNERS_KEPT {
            self.old = std::mem::take(&mut self.new);
            self.corners = 0;
        }
    }
}

/// The shape `key` names, made if it isn't kept.
fn kept(key: Mark, make: impl FnOnce() -> Vec<Contour>) -> Arc<Vec<Contour>> {
    if let Some(shape) = lock(&KEPT).get(key) {
        return shape;
    }
    // Made with the lock let go: at worst two threads do it.
    let shape = Arc::new(make());
    lock(&KEPT).put(key, &shape);
    shape
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pour::outlines::{capsule, circle, edge_strips, overlay, polygon};
    use crate::random::Random;

    fn board() -> Vec<Pt> {
        [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)]
            .map(|(x, y)| Pt::new(x, y))
            .to_vec()
    }

    /// The board's edge strips, then `n` tracks and pads anywhere, on the
    /// board or a little off it, up to `long`.
    fn copper(random: &mut Random, n: usize, long: f64) -> Vec<Contour> {
        let mut clip = edge_strips(&board(), 0.4);
        for i in 0..n {
            let at = Pt::new(random.unit() * 44.0 - 2.0, random.unit() * 34.0 - 2.0);
            let by = Pt::new(random.unit() - 0.5, random.unit() - 0.5) * (2.0 * long);
            clip.push(if i % 3 == 0 {
                circle(at, 0.3 + random.unit() * 0.5)
            } else {
                capsule(at, at + by, 0.3)
            });
        }
        clip
    }

    fn at_once(clip: &Vec<Contour>) -> Vec<Contour> {
        let board = vec![vec![polygon(&board())]];
        overlay(&board, clip, OverlayRule::Difference).concat()
    }

    fn area(of: &[Contour]) -> f64 {
        of.iter().map(|c| signed_area(c) / 2.0).sum()
    }

    #[test]
    fn copper_in_small_clusters_leaves_what_it_does_cut_at_once() {
        let mut random = Random(7);
        for n in [0, 1, 5, 12] {
            for _ in 0..20 {
                let clip = copper(&mut random, n, 2.0);
                let left = cut_out(&polygon(&board()), &clip, 4);
                assert_eq!(left, at_once(&clip), "{n} pieces");
            }
        }
    }

    #[test]
    fn copper_cut_by_tiles_leaves_the_same_area() {
        let mut random = Random(11);
        for n in [40, 120, 300] {
            let mut clip = copper(&mut random, n, 6.0);
            // Then a piece more at a time, as routes are laid.
            for _ in 0..8 {
                clip.extend(copper(&mut random, 2, 6.0).split_off(4));
                let left = cut_out(&polygon(&board()), &clip, 4);
                let expected = at_once(&clip);
                assert!((area(&left) - area(&expected)).abs() < 1e-4);
                let near = |a: &Contour, p: Pt| {
                    (0..a.len()).any(|i| {
                        let (u, v) = (a[i], a[(i + 1) % a.len()]);
                        let (u, v) = (Pt::new(u[0], u[1]), Pt::new(v[0], v[1]));
                        crate::geometry::Geometry::distance_to_segment(p, u, v) < 1e-5
                    })
                };
                for _ in 0..200 {
                    let p = Pt::new(random.unit() * 40.0, random.unit() * 30.0);
                    // Even-odd over all the contours: in an outline, not a hole.
                    let (a, b) = (shape_in(&left, p), shape_in(&expected, p));
                    assert!(a == b || expected.iter().any(|c| near(c, p)), "at {p:?}");
                }
            }
        }
    }

    fn shape_in(of: &[Contour], p: Pt) -> bool {
        let round = of
            .iter()
            .filter(|c| shape_contains(std::slice::from_ref(c), p));
        round.count() % 2 == 1
    }

    #[test]
    fn a_pad_with_a_hole_keeps_it_and_what_is_in_it() {
        let mut clip = edge_strips(&board(), 0.4);
        let mut hole = circle(Pt::new(20.0, 15.0), 4.0);
        hole.reverse();
        // More than a few, so by tiles; the ring is far wider than one.
        clip.extend([circle(Pt::new(20.0, 15.0), 9.0), hole]);
        clip.push(circle(Pt::new(20.0, 15.0), 1.0));
        clip.extend((0..20).map(|i| circle(Pt::new(13.0 + f64::from(i) * 0.1, 15.0), 0.5)));
        let left = cut_out(&polygon(&board()), &clip, 4);
        assert!((area(&left) - area(&at_once(&clip))).abs() < 1e-4);
        assert!(shape_in(&left, Pt::new(20.0, 17.0)));
        assert!(!shape_in(&left, Pt::new(20.0, 15.0)));
        assert!(!shape_in(&left, Pt::new(20.0, 22.0)));
    }

    #[test]
    fn copper_off_the_board_leaves_it_whole() {
        let mut clip = edge_strips(&board(), 0.4);
        let bare = cut_out(&polygon(&board()), &clip, 4);
        clip.push(circle(Pt::new(60.0, 15.0), 1.0));
        assert_eq!(cut_out(&polygon(&board()), &clip, 4).len(), bare.len());
    }
}
