//! What's left of an area once the room copper needs is cut out of it
//! ([`cut_out`]): a layer's free space, or a pour. A route laid changes a
//! little of that, so what it hasn't come near is kept and used again.
//!
//! The contours to cut are put in clusters: those that meet, straight or
//! through others or the area's border. A cluster is cut on its own, and its
//! holes kept ([`Kept`]) by what it's made of. One with many contours, most
//! often what joins the border, is first added up by tiles ([`TILE`]), each
//! kept as well, so a contour more costs its own tile and putting the tiles
//! together, which have far fewer corners than what they're made of.
//!
//! All of it is worked out on one [`Grid`], so a corner is where cutting it
//! all at once on that puts it, or a step of the grid (about 1e-7 mm) away
//! where tiles were put together. The contours come in the order
//! `i_overlay` gives them too: it decides the triangulation of a free space
//! where there's more than one.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex};

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::ShapeType;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::core::solver::{Precision, Solver, Strategy};
use i_overlay::float::overlay::FloatOverlay;
use i_overlay::i_float::adapter::FloatPointAdapter;
use i_overlay::i_float::float::rect::FloatRect;

use super::outlines::{
    capsule, circle, fine_circle, grown_rectangle, rounded_rectangle, shape_contains, signed_area,
    Contour,
};
use crate::fast_hash::FastMap;
use crate::geometry::Pt;
use crate::threads::lock;

/// Where `i_overlay` puts points: whole numbers, so many to a millimetre.
pub(crate) type Grid = FloatPointAdapter<[f64; 2], i32>;

/// A contour to cut out, and what's asked of it over and over.
#[derive(Debug)]
pub(crate) struct Cut {
    contour: Contour,
    /// Least x and y, most x and y.
    bounds: [f64; 4],
    /// Whether it's convex, and anticlockwise.
    convex: bool,
    mark: Mark,
}

/// The same to the bit.
impl PartialEq for Cut {
    fn eq(&self, other: &Self) -> bool {
        self.mark == other.mark
    }
}

impl Cut {
    pub(crate) fn new(contour: Contour) -> Arc<Self> {
        Arc::new(Self {
            bounds: bounds(&contour),
            convex: is_convex(&contour),
            mark: Mark::of(std::iter::once(&contour)),
            contour,
        })
    }

    pub(crate) fn contour(&self) -> &Contour {
        &self.contour
    }

    pub(crate) fn bounds(&self) -> [f64; 4] {
        self.bounds
    }

    /// Whether `p` is in it.
    pub(crate) fn holds(&self, p: Pt) -> bool {
        let [x0, y0, x1, y1] = self.bounds;
        let near = p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1;
        near && shape_contains(std::slice::from_ref(&self.contour), p)
    }

    /// Names `cuts`, in that order.
    pub(crate) fn mark_all(cuts: &[Arc<Self>]) -> Mark {
        let start = Mark::default().and(cuts.len() as u64);
        cuts.iter().fold(start, |mark, cut| mark.with(cut.mark))
    }
}

/// The grid `i_overlay` would use to cut `clip` out of `area`.
pub(crate) fn grid_round(area: &[Contour], clip: &[Arc<Cut>]) -> Grid {
    let boxes = area.iter().map(bounds).chain(clip.iter().map(|c| c.bounds));
    let [x0, y0, x1, y1] = boxes.reduce(around).unwrap_or_default();
    let rect = FloatRect::new(x0, x1, y0, y1);
    Grid::new_conservative(rect.unwrap_or_else(|_| FloatRect::zero()))
}

/// A grid for contours with `boxes` round them that stays as it is when one more goes a little
/// further: what's kept is on one grid, so is lost with it.
pub(crate) fn steady_grid(boxes: impl Iterator<Item = [f64; 4]>) -> Grid {
    let [x0, y0, x1, y1] = boxes.reduce(around).unwrap_or_default();
    let (least, most) = (
        |v: f64| (v / STEADY).floor() * STEADY,
        |v: f64| (v / STEADY).ceil() * STEADY,
    );
    let rect = FloatRect::new(least(x0), most(x1), least(y0), most(y1));
    Grid::new_conservative(rect.unwrap_or_else(|_| FloatRect::zero()))
}

/// Contours nearer than this count as meeting, millimetres: many steps of
/// the grid.
const NEAR: f64 = 1e-5;

/// How far outside a cluster the box it's cut from is, millimetres.
const ROUND: f64 = 1e-4;

/// What a [`steady_grid`]'s edges are whole numbers of, millimetres.
const STEADY: f64 = 16.0;

/// The side of a tile, millimetres. From 2.5 to 10 it's much the same.
const TILE: f64 = 5.0;

/// How high the rows are that [`clusters`] looks for neighbours in,
/// millimetres.
const ROW: f64 = 4.0;

/// The most contours a cluster is cut with at once, not by tiles.
const FEW: usize = 16;

/// The most corners kept, about, twice over ([`Kept`]): 16 MB each.
const CORNERS_KEPT: usize = 1_000_000;

/// What's left of `area` with `clip` cut out of it, both filled by non-zero
/// winding, as shapes: an outline, anticlockwise, then its holes, clockwise.
/// `area` is shapes too, one after another, that don't meet. In `clip` a
/// hole comes after the outline it's in.
pub(crate) fn cut_out(grid: Grid, area: &[Contour], clip: &[Arc<Cut>]) -> Vec<Vec<Contour>> {
    if area.is_empty() {
        return Vec::new();
    }
    // The border's sides first, only to say what meets them.
    let sides: Vec<Contour> = area.iter().flat_map(sides).collect();
    let border = sides.len();
    let mut pieces: Vec<Piece> = sides.iter().map(Piece::side).collect();
    pieces.extend(clip.iter().map(|cut| Piece::of(cut)));
    let cutter = Cutter::new(grid, area);
    let mut out: Vec<Contour> = Vec::new();
    for (first, mut cluster) in clusters(&pieces, border) {
        if first < border {
            cluster.drain(..border);
            out.extend(cutter.cut_area(&cluster).iter().cloned());
        } else if cutter.in_area(pieces[first].contour) {
            // One clear of the border is all in the area, or all out of it.
            out.extend(cutter.cut_inside(&cluster).iter().cloned());
        }
    }
    in_shapes(out)
}

/// What's left of `subject`, contours that may meet, with `clip` cut out of
/// it: outlines, each followed by its holes. Kept as in [`cut_out`].
pub(crate) fn less(grid: Grid, subject: &[Contour], clip: &[Contour]) -> Vec<Contour> {
    let pieces: Vec<Piece> = subject.iter().chain(clip).map(Piece::new).collect();
    let cutter = Cutter::new(grid, &[]);
    let mut out = Vec::new();
    for (_, cluster) in clusters(&pieces, 0) {
        // In a cluster they're in order still, the subject's first.
        let is_subject = |p: &&Piece| {
            subject
                .as_ptr_range()
                .contains(&std::ptr::from_ref(p.contour))
        };
        let (of, by): (Vec<&Piece>, Vec<&Piece>) = cluster.into_iter().partition(is_subject);
        if of.is_empty() {
            continue;
        }
        let key = cutter
            .key(What::Less, &of)
            .with(cutter.key(What::Less, &by));
        let made = kept(key, || {
            let (of, by) = (of.iter().map(|p| p.contour), by.iter().map(|p| p.contour));
            cutter.overlay(of, by, OverlayRule::Difference)
        });
        out.extend(made.iter().cloned());
    }
    out
}

/// The sides of `contour`, each as its two ends.
fn sides(contour: &Contour) -> impl Iterator<Item = Contour> + '_ {
    let n = contour.len();
    (0..n).map(move |i| vec![contour[i], contour[(i + 1) % n]])
}

/// A contour in a cluster, as [`Cut`] has it.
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
        Self {
            contour,
            bounds: bounds(contour),
            convex: is_convex(contour),
            mark: Mark::of(std::iter::once(contour)),
        }
    }

    fn of(cut: &'a Cut) -> Self {
        Self {
            contour: &cut.contour,
            bounds: cut.bounds,
            convex: cut.convex,
            mark: cut.mark,
        }
    }

    /// A side of the area's border: with no inside, it's convex.
    fn side(ends: &'a Contour) -> Self {
        Self {
            contour: ends,
            bounds: bounds(ends),
            convex: true,
            mark: Mark::default(),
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

/// The box round `contour`: least x and y, most x and y.
pub(crate) fn bounds(contour: &Contour) -> [f64; 4] {
    let none = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    contour
        .iter()
        .fold(none, |b, p| around(b, [p[0], p[1], p[0], p[1]]))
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
    // Turning only left, it goes from up to down once each time round.
    let mut ups = 0;
    let up = |v: [f64; 2]| v[1] > 0.0 || (v[1] == 0.0 && v[0] > 0.0);
    let left = (0..n).all(|i| {
        let (a, b, c) = (contour[i], contour[(i + 1) % n], contour[(i + 2) % n]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let cross = u[0] * v[1] - u[1] * v[0];
        ups += usize::from(up(u) && !up(v));
        cross >= -1e-12
    });
    left && ups == 1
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
/// first `border` are in one.
fn clusters<'a, 'b>(pieces: &'b [Piece<'a>], border: usize) -> BTreeMap<usize, Vec<&'b Piece<'a>>> {
    // Each piece's way to the first of its cluster.
    let mut up: Vec<usize> = (0..pieces.len())
        .map(|i| if i < border { 0 } else { i })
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
    // Those that go on as far as the one looked at, by the rows they're in,
    // with how far that is and how far up and down they go: most are told
    // apart by that alone.
    let row = |y: f64| (y / ROW).floor() as i64;
    let rows = |p: &Piece| row(p.bounds[1] - NEAR)..=row(p.bounds[3] + NEAR);
    let mut live: FastMap<i64, Vec<([f64; 3], usize)>> = FastMap::default();
    for i in across {
        let [x0, y0, x1, y1] = pieces[i].bounds;
        for row in rows(&pieces[i]) {
            let live = live.entry(row).or_default();
            live.retain(|&([to, low, high], j)| {
                if to < x0 - NEAR {
                    return false;
                }
                if low <= y1 + NEAR && y0 <= high + NEAR {
                    let (a, b) = (first(&mut up, i), first(&mut up, j));
                    if a != b && pieces[i].meets(&pieces[j]) {
                        up[a.max(b)] = a.min(b);
                    }
                }
                true
            });
            live.push(([x1, y0, y1], i));
        }
    }
    let mut out: BTreeMap<usize, Vec<&Piece>> = BTreeMap::new();
    for (i, piece) in pieces.iter().enumerate() {
        out.entry(first(&mut up, i)).or_default().push(piece);
    }
    out
}

pub(super) struct Cutter<'a> {
    area: &'a [Contour],
    grid: Grid,
    /// Names the grid.
    key: Mark,
}

/// What a kept shape is.
#[derive(Clone, Copy)]
pub(super) enum What {
    /// The holes a cluster makes, and what's free inside them.
    Inside,
    /// What a cluster on the border leaves of the area.
    Area,
    /// A tile's contours added up.
    Tile,
    /// What [`less`] leaves.
    Less,
    /// A contour grown ([`super::rounding`]).
    Grown,
}

impl<'a> Cutter<'a> {
    pub(super) fn new(grid: Grid, area: &'a [Contour]) -> Self {
        let [x, y] = grid.offset();
        let key = [x, y, grid.dir_scale()];
        Self {
            area,
            key: key
                .iter()
                .fold(Mark::default(), |mark, v| mark.and(v.to_bits())),
            grid,
        }
    }

    /// Whether where `contour` starts is in the area: in one of its shapes,
    /// so in an odd number of their contours.
    fn in_area(&self, contour: &Contour) -> bool {
        let Some(&[x, y]) = contour.first() else {
            return false;
        };
        let round = |c: &&Contour| shape_contains(std::slice::from_ref(*c), Pt::new(x, y));
        self.area.iter().filter(round).count() % 2 == 1
    }

    /// Names something of kind `what` on this grid.
    pub(super) fn mark(&self, what: What) -> Mark {
        self.key.and(what as u64)
    }

    fn key(&self, what: What, pieces: &[&Piece]) -> Mark {
        let start = self.mark(what).and(pieces.len() as u64);
        pieces.iter().fold(start, |mark, p| mark.with(p.mark))
    }

    /// What `cluster`, all that meets the border, leaves of the area.
    fn cut_area(&self, cluster: &[&Piece]) -> Arc<Vec<Contour>> {
        let area = self.area.iter().map(Piece::new);
        let key = area.fold(self.key(What::Area, cluster), |mark, p| mark.with(p.mark));
        kept(key, || {
            let parts = self.parts(cluster);
            let clip = parts.iter().flat_map(|part| part.iter());
            self.overlay(self.area.iter(), clip, OverlayRule::Difference)
        })
    }

    /// The holes `cluster` makes well inside the area, and what's free in them.
    fn cut_inside(&self, cluster: &[&Piece]) -> Arc<Vec<Contour>> {
        kept(self.key(What::Inside, cluster), || {
            let parts = self.parts(cluster);
            let clip = parts.iter().flat_map(|part| part.iter());
            // Cut from a box round it, which comes first and is left out.
            let boxes = cluster.iter().map(|p| p.bounds);
            let [x0, y0, x1, y1] = boxes.reduce(around).unwrap_or_default();
            let (x0, y0, x1, y1) = (x0 - ROUND, y0 - ROUND, x1 + ROUND, y1 + ROUND);
            let round = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            let mut left = self.overlay([&round].into_iter(), clip, OverlayRule::Difference);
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
                    self.overlay(all, std::iter::empty(), OverlayRule::Union)
                }),
            })
            .collect()
    }

    pub(super) fn overlay<'c>(
        &self,
        subject: impl Iterator<Item = &'c Contour>,
        clip: impl Iterator<Item = &'c Contour>,
        rule: OverlayRule,
    ) -> Vec<Contour> {
        self.overlay_by(subject, clip, rule, FillRule::NonZero)
    }

    pub(super) fn overlay_by<'c>(
        &self,
        subject: impl Iterator<Item = &'c Contour>,
        clip: impl Iterator<Item = &'c Contour>,
        rule: OverlayRule,
        fill: FillRule,
    ) -> Vec<Contour> {
        self.laid_over(subject, clip)
            .overlay(rule, fill)
            .into_iter()
            .flatten()
            .collect()
    }

    /// [`Self::overlay`], as shapes: an outline then its holes.
    pub(super) fn shapes<'c>(
        &self,
        subject: impl Iterator<Item = &'c Contour>,
        clip: impl Iterator<Item = &'c Contour>,
        rule: OverlayRule,
    ) -> Vec<Vec<Contour>> {
        self.laid_over(subject, clip)
            .overlay(rule, FillRule::NonZero)
    }

    fn laid_over<'c>(
        &self,
        subject: impl Iterator<Item = &'c Contour>,
        clip: impl Iterator<Item = &'c Contour>,
    ) -> FloatOverlay<[f64; 2]> {
        let solver = Solver::with_strategy_and_precision(Strategy::Frag, Precision::HIGH);
        let grid = self.grid.clone();
        let mut all = FloatOverlay::<[f64; 2]>::new_custom(grid, Default::default(), solver, 0);
        for contour in subject {
            all = all.unsafe_add_contour(contour, ShapeType::Subject);
        }
        for contour in clip {
            all = all.unsafe_add_contour(contour, ShapeType::Clip);
        }
        all
    }
}

/// `contours` as the shapes `i_overlay` gives: by the leftmost point of
/// their outlines, each with the holes in it, by theirs.
pub(super) fn in_shapes(contours: Vec<Contour>) -> Vec<Vec<Contour>> {
    let leftmost = |c: &Contour| {
        let points = c.iter().copied();
        points
            .min_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])))
            .unwrap_or_default()
    };
    let mut all: Vec<([f64; 2], f64, Contour)> = contours
        .into_iter()
        .map(|c| (leftmost(&c), signed_area(&c), c))
        .collect();
    all.sort_by(|(a, ..), (b, ..)| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let (outlines, holes): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|(_, area, _)| *area >= 0.0);
    // The outlines a hole may be in, the smallest first.
    let mut by_size: Vec<(usize, f64, [f64; 4])> = outlines
        .iter()
        .enumerate()
        .map(|(i, (_, area, c))| (i, *area, bounds(c)))
        .collect();
    by_size.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut shapes: Vec<Vec<Contour>> = outlines.into_iter().map(|(.., c)| vec![c]).collect();
    for ([x, y], _, hole) in holes {
        let boxed = by_size
            .iter()
            .filter(|(.., [x0, y0, x1, y1])| x >= *x0 && x <= *x1 && y >= *y0 && y <= *y1);
        let mut boxed = boxed.map(|(i, ..)| *i).peekable();
        // It's in one of them: the last needn't be asked, most often the
        // largest by far.
        let within = std::iter::from_fn(|| boxed.next().map(|i| (i, boxed.peek().is_none())))
            .find(|(i, last)| *last || shape_contains(&shapes[*i][..1], Pt::new(x, y)));
        if let Some((i, _)) = within {
            shapes[i].push(hole);
        }
    }
    shapes
}

/// Names contours by every bit of their corners. 128 bits, so no two of the
/// millions a run makes share one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Mark(u128);

impl Mark {
    /// Names `contours`, in that order.
    pub(crate) fn of<'a>(contours: impl Iterator<Item = &'a Contour>) -> Self {
        contours.fold(Self::default(), |mark, contour| {
            let mark = mark.and(contour.len() as u64);
            let corners = contour.iter().flatten();
            corners.fold(mark, |mark, v| mark.and(v.to_bits()))
        })
    }

    pub(crate) fn and(self, value: u64) -> Self {
        const BY: u128 = 0x2d35_8dcc_aa6c_78a5_8bb8_4b93_962e_acc9;
        let mixed = (self.0 ^ u128::from(value))
            .wrapping_add(1)
            .wrapping_mul(BY);
        Self(mixed ^ (mixed >> 67))
    }

    pub(crate) fn with(self, other: Self) -> Self {
        self.and(other.0 as u64).and((other.0 >> 64) as u64)
    }
}

/// Clusters and tiles worked out, for every router and pour: what each is
/// depends on its [`Mark`] and nothing else. When there are enough, those not
/// asked for since the last time there were are let go.
#[derive(Default)]
struct Kept {
    new: FastMap<Mark, Arc<Vec<Contour>>>,
    old: FastMap<Mark, Arc<Vec<Contour>>>,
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

/// How many outlines a thread keeps, twice over ([`Shapes`]): some 3 MB each.
const SHAPES_KEPT: usize = 4096;

/// The capsules, circles and rectangles a thread has drawn lately, by what
/// they're drawn from to the bit. The room round each piece of copper is asked for by
/// every map of free space and every fill, and drawing it takes a sine and a
/// cosine for each corner. When there are enough, those not asked for since
/// the last time there were are let go.
#[derive(Default)]
struct Shapes {
    new: FastMap<Mark, Arc<Cut>>,
    old: FastMap<Mark, Arc<Cut>>,
}

thread_local! {
    static SHAPES: RefCell<Shapes> = RefCell::default();
}

fn drawn(what: u64, of: &[f64], draw: impl FnOnce() -> Contour) -> Arc<Cut> {
    let start = Mark::default().and(what);
    let key = of.iter().fold(start, |mark, v| mark.and(v.to_bits()));
    SHAPES.with_borrow_mut(|Shapes { new, old }| {
        if let Some(cut) = new.get(&key) {
            return cut.clone();
        }
        let cut = old.remove(&key).unwrap_or_else(|| Cut::new(draw()));
        if new.len() >= SHAPES_KEPT {
            *old = std::mem::take(new);
        }
        new.insert(key, cut.clone());
        cut
    })
}

/// [`capsule`], to cut out.
pub(crate) fn capsule_cut(a: Pt, b: Pt, radius: f64) -> Arc<Cut> {
    drawn(0, &[a.x, a.y, b.x, b.y, radius], || capsule(a, b, radius))
}

/// [`circle`], to cut out.
pub(crate) fn circle_cut(centre: Pt, radius: f64) -> Arc<Cut> {
    drawn(1, &[centre.x, centre.y, radius], || circle(centre, radius))
}

/// [`fine_circle`], to cut out.
pub(crate) fn fine_circle_cut(centre: Pt, radius: f64) -> Arc<Cut> {
    drawn(4, &[centre.x, centre.y, radius], || {
        fine_circle(centre, radius)
    })
}

/// [`grown_rectangle`], to cut out.
pub(crate) fn rectangle_cut(corners: [Pt; 4], by: f64) -> Arc<Cut> {
    let [a, b, c, d] = corners;
    let of = [a.x, a.y, b.x, b.y, c.x, c.y, d.x, d.y, by];
    drawn(2, &of, || grown_rectangle(corners, by))
}

/// [`rounded_rectangle`], to cut out.
pub(crate) fn rounded_cut(corners: [Pt; 4], by: f64) -> Arc<Cut> {
    let [a, b, c, d] = corners;
    let of = [a.x, a.y, b.x, b.y, c.x, c.y, d.x, d.y, by];
    drawn(3, &of, || rounded_rectangle(corners, by))
}

/// [`edge_strips`](super::outlines::edge_strips), to cut out.
pub(crate) fn edge_cuts(points: &[Pt], radius: f64) -> Vec<Arc<Cut>> {
    let next = |i: usize| points[(i + 1) % points.len()];
    (0..points.len())
        .map(|i| capsule_cut(points[i], next(i), radius))
        .collect()
}

/// The shape `key` names, made if it isn't kept.
pub(super) fn kept(key: Mark, make: impl FnOnce() -> Vec<Contour>) -> Arc<Vec<Contour>> {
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
    use super::super::outlines::{edge_strips, overlay, polygon};
    use super::*;
    use crate::random::Random;

    fn board() -> Vec<Pt> {
        [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)]
            .map(|(x, y)| Pt::new(x, y))
            .to_vec()
    }

    fn cuts(contours: &[Contour]) -> Vec<Arc<Cut>> {
        contours.iter().cloned().map(Cut::new).collect()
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

    /// What's left of the board with `clip` cut out.
    fn left_by(clip: &[Contour]) -> Vec<Contour> {
        let board = [polygon(&board())];
        let clip = cuts(clip);
        cut_out(grid_round(&board, &clip), &board, &clip).concat()
    }

    fn at_once(clip: &Vec<Contour>) -> Vec<Contour> {
        let board = vec![vec![polygon(&board())]];
        overlay(&board, clip, OverlayRule::Difference).concat()
    }

    fn area(of: &[Contour]) -> f64 {
        of.iter().map(|c| signed_area(c) / 2.0).sum()
    }

    #[test]
    fn an_outline_kept_is_as_drawn() {
        let mut random = Random(3);
        let mut points = Vec::new();
        for _ in 0..3 * SHAPES_KEPT {
            points.push((
                Pt::new(random.unit(), random.unit()),
                Pt::new(random.unit(), 0.0),
            ));
        }
        for &(a, b) in points.iter().chain(&points[points.len() - 100..]) {
            assert_eq!(*capsule_cut(a, b, 0.2).contour(), capsule(a, b, 0.2));
            assert_eq!(*circle_cut(a, b.x).contour(), circle(a, b.x));
            let pad = [a, b, b + b, a + b];
            assert_eq!(
                *rectangle_cut(pad, 0.2).contour(),
                grown_rectangle(pad, 0.2)
            );
        }
        let kept = SHAPES.with_borrow(|s| s.new.len() + s.old.len());
        assert!(kept <= 2 * SHAPES_KEPT);
        let strips = edge_cuts(&board(), 0.4);
        let strips: Vec<_> = strips.iter().map(|c| c.contour().clone()).collect();
        assert_eq!(strips, edge_strips(&board(), 0.4));
    }

    #[test]
    fn copper_in_small_clusters_leaves_what_it_does_cut_at_once() {
        let mut random = Random(7);
        for n in [0, 1, 5, 12] {
            for _ in 0..20 {
                let clip = copper(&mut random, n, 2.0);
                let left = left_by(&clip);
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
                let left = left_by(&clip);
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
        let left = left_by(&clip);
        assert!((area(&left) - area(&at_once(&clip))).abs() < 1e-4);
        assert!(shape_in(&left, Pt::new(20.0, 17.0)));
        assert!(!shape_in(&left, Pt::new(20.0, 15.0)));
        assert!(!shape_in(&left, Pt::new(20.0, 22.0)));
    }

    #[test]
    fn copper_off_the_board_leaves_it_whole() {
        let mut clip = edge_strips(&board(), 0.4);
        let bare = left_by(&clip);
        clip.push(circle(Pt::new(60.0, 15.0), 1.0));
        assert_eq!(left_by(&clip).len(), bare.len());
    }

    #[test]
    fn what_is_cut_from_contours_that_meet_is_as_cut_at_once() {
        let mut random = Random(3);
        for n in [1, 6, 30] {
            let subject = copper(&mut random, n, 3.0).split_off(4);
            let clip = copper(&mut random, n, 3.0).split_off(4);
            let all = subject.iter().chain(&clip);
            let left = less(steady_grid(all.map(bounds)), &subject, &clip);
            let expected = overlay(&subject, &clip, OverlayRule::Difference).concat();
            assert_eq!(left.len(), expected.len());
            assert!((area(&left) - area(&expected)).abs() < 1e-4);
        }
    }

    #[test]
    fn an_area_of_two_shapes_one_with_a_hole_is_cut_as_at_once() {
        let at = |x: f64, y: f64| Pt::new(x, y);
        let square = |x: f64, y: f64, side: f64| {
            polygon(&[
                at(x, y),
                at(x + side, y),
                at(x + side, y + side),
                at(x, y + side),
            ])
        };
        let mut hole = square(8.0, 8.0, 6.0);
        hole.reverse();
        let pour = [square(2.0, 2.0, 18.0), hole, square(24.0, 4.0, 12.0)];
        let mut random = Random(5);
        for n in [3, 30, 90] {
            let clip = copper(&mut random, n, 4.0).split_off(4);
            let grid = steady_grid(pour.iter().chain(&clip).map(bounds));
            let mut left = cut_out(grid, &pour, &cuts(&clip));
            let shapes = vec![pour[..2].to_vec(), pour[2..].to_vec()];
            let mut expected = overlay(&shapes, &clip, OverlayRule::Difference);
            // On another grid, two that start as far left may change places.
            left.sort_by(|a, b| area(a).total_cmp(&area(b)));
            expected.sort_by(|a, b| area(a).total_cmp(&area(b)));
            assert_eq!(left.len(), expected.len(), "{n} pieces");
            for (a, b) in left.iter().zip(&expected) {
                assert_eq!(a.len(), b.len());
                assert!((area(a) - area(b)).abs() < 1e-4);
            }
        }
    }
}
