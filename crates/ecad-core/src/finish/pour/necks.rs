//! Which of a pour's thin necks stay. A pour is filled twice: `wide`, with
//! nothing thinner than looks well and its corners rounded to suit, and
//! `thin`, with all the fab can make ([`super::rounding`]). It's the wide
//! one, with the necks of the thin one that join two of its pieces, or that
//! are all that reaches a pad, track or via of its net.

use std::collections::HashSet;

use i_overlay::core::overlay_rule::OverlayRule;

use super::dead::Anchor;
use super::rounding::{grown_back, wider};
use super::unite::united;
use crate::cutout::{bounds, Cutter, Grid};
use crate::fast_hash::FastMap;
use crate::geometry::{Geometry, Pt};
use crate::outlines::{shape_area, shape_contains, signed_area, Contour};

/// Pieces of copper, each an outline then its holes.
type Shapes = Vec<Vec<Contour>>;

/// Less than this between the wide fill and the thin is rounding, square
/// millimetres: a neck of 0.1 mm is a hundred times it.
const NOTHING: f64 = 1e-4;

/// The most copper at one pad that's worth nothing, square millimetres.
const SCRAP: f64 = 1.0;

/// Copper nearer than this is copper that touches, millimetres.
const TOUCH: f64 = 1e-5;

/// How far a neck goes into what it joins, millimetres, so they're one piece
/// whatever the grid does. The thin fill keeps this much further from
/// everything, so a neck may grow by it.
pub(super) const INTO: f64 = 2e-3;

/// A pour's pieces, and how many were left out for reaching none of
/// `anchors` (`None` keeps them all). `thin` makes the thin fill, only
/// asked for when it may matter.
pub(super) fn with_necks(
    grid: Grid,
    wide: Shapes,
    anchors: Option<&[Anchor]>,
    thin: impl FnOnce() -> Shapes,
) -> (Shapes, usize) {
    let of = anchors.unwrap_or_default();
    // For each piece whether it reaches an anchor, and the anchors none does.
    let mut reached = vec![false; of.len()];
    let mut live: Vec<bool> = wide
        .iter()
        .map(|piece| reaches(piece, of, &mut reached))
        .collect();
    let missed: Vec<Anchor> = (of.iter().zip(&reached))
        .filter(|(_, reached)| !**reached)
        .map(|(a, _)| *a)
        .collect();
    let mut out = wide;
    if out.len() > 1 || !missed.is_empty() {
        // A piece worth joining to another: not a scrap no net reaches.
        let worth: Vec<bool> = (out.iter().zip(&live))
            .map(|(piece, live)| *live || shape_area(piece) > SCRAP)
            .collect();
        let thin = that_join(thin(), &out, &worth, &missed);
        let necks = if thin.is_empty() {
            Shapes::new()
        } else {
            necks(&grid, &out, &worth, &thin, &missed)
        };
        if !necks.is_empty() {
            out = joined(grid, out, necks);
            live = out
                .iter()
                .map(|piece| reaches(piece, of, &mut reached))
                .collect();
        }
    }
    if anchors.is_none() {
        return (out, 0);
    }
    let before = out.len();
    let mut live = live.into_iter();
    out.retain(|piece| live.next().unwrap_or(false) && !a_scrap(piece, of));
    let gone = before - out.len();
    (out, gone)
}

/// Whether `piece`, which reaches one of `anchors` or more, is only a small
/// scrap at one pad: a spoke into a pocket too small to be of any use.
fn a_scrap(piece: &[Contour], anchors: &[Anchor]) -> bool {
    if shape_area(piece) > SCRAP {
        return false;
    }
    let boxes: Vec<[f64; 4]> = piece.iter().map(bounds).collect();
    let mut at = anchors.iter().filter(|a| a.joins(piece, &boxes));
    at.next()
        .is_some_and(|first| at.all(|other| other.meets(first)))
}

/// Whether `piece` reaches any of `anchors`, noting each it does.
fn reaches(piece: &[Contour], anchors: &[Anchor], reached: &mut [bool]) -> bool {
    let mut any = false;
    let boxes: Vec<[f64; 4]> = piece.iter().map(bounds).collect();
    for (anchor, reached) in anchors.iter().zip(reached) {
        // One reached already says nothing new of a piece that's live.
        if (!any || !*reached) && anchor.joins(piece, &boxes) {
            (any, *reached) = (true, true);
        }
    }
    any
}

/// The pieces of `thin` that hold two pieces of `wide` that are `worth`
/// joining, or that reach one of `missed`: the others have no neck that
/// matters, and it's cheap to tell.
fn that_join(thin: Shapes, wide: &Shapes, worth: &[bool], missed: &[Anchor]) -> Shapes {
    let boxes: Vec<Vec<[f64; 4]>> = thin
        .iter()
        .map(|piece| piece.iter().map(bounds).collect())
        .collect();
    let mut holds = vec![0; thin.len()];
    for (piece, _) in wide.iter().zip(worth).filter(|(_, worth)| **worth) {
        // Any point of its edge will do, but one on the thin one's edge as
        // well may fall either side: most of three say.
        let Some(outline) = piece.first() else {
            continue;
        };
        let n = outline.len();
        let points = [0, n / 3, 2 * n / 3].map(|i| Pt::new(outline[i][0], outline[i][1]));
        let within = |(contours, boxes): (&Vec<Contour>, &Vec<[f64; 4]>)| {
            let holds = |p: Pt| {
                let round = |(c, b): (&Contour, &[f64; 4])| {
                    let near = p.x >= b[0] && p.x <= b[2] && p.y >= b[1] && p.y <= b[3];
                    near && shape_contains(std::slice::from_ref(c), p)
                };
                contours.iter().zip(boxes).filter(|c| round(*c)).count() == 1
            };
            points.iter().filter(|p| holds(**p)).count() >= 2
        };
        match thin.iter().zip(&boxes).position(within) {
            Some(i) => holds[i] += 1,
            // Not sure: they may all matter.
            None => return thin,
        }
    }
    let mut at = 0;
    let mut thin = thin;
    thin.retain(|piece| {
        at += 1;
        holds[at - 1] > 1 || missed.iter().any(|a| a.joins(piece, &boxes[at - 1]))
    });
    thin
}

/// What `thin` has that `wide` hasn't, where it joins two pieces not joined
/// by a wider neck, or reaches one of `missed`.
fn necks(grid: &Grid, wide: &Shapes, worth: &[bool], thin: &Shapes, missed: &[Anchor]) -> Shapes {
    let cutter = Cutter::new(grid.clone(), &[]);
    let (of_thin, of_wide) = less_alike(thin, wide);
    let between = cutter.shapes(
        of_thin.into_iter(),
        of_wide.into_iter(),
        OverlayRule::Difference,
    );
    // The largest piece last: most corners cut off are only by that one.
    let outlined = |i: &usize| wide[*i].first().map_or(0.0, |c| signed_area(c));
    let mut order: Vec<usize> = (0..wide.len()).collect();
    order.sort_by(|a, b| outlined(a).total_cmp(&outlined(b)));
    let boxes: Vec<Vec<[f64; 4]>> = wide
        .iter()
        .map(|piece| piece.iter().map(bounds).collect())
        .collect();

    let mut found: Vec<(f64, Vec<usize>, bool, Vec<Contour>)> = Vec::new();
    for neck in between {
        let area = shape_area(&neck);
        if area < NOTHING {
            continue;
        }
        let own: Vec<[f64; 4]> = neck.iter().map(bounds).collect();
        let needed = missed.iter().any(|a| a.joins(&neck, &own));
        let mut joins: Vec<usize> = Vec::new();
        for (at, &i) in order.iter().enumerate() {
            let last = at + 1 == order.len();
            if last && joins.is_empty() && !needed {
                break;
            }
            if touch(&neck, own[0], &wide[i], &boxes[i]) {
                joins.push(i);
            }
        }
        if needed || joins.len() > 1 {
            let round: f64 = neck.iter().map(length).sum();
            found.push((2.0 * area / round, joins, needed, neck));
        }
    }
    // The widest first, and no more than it takes.
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut up: Vec<usize> = (0..wide.len()).collect();
    fn first(up: &[usize], mut i: usize) -> usize {
        while up[i] != i {
            i = up[i];
        }
        i
    }
    found.retain(|(_, joins, needed, _)| {
        let mut new = *needed;
        for pair in joins.windows(2) {
            let (a, b) = (first(&up, pair[0]), first(&up, pair[1]));
            if a != b {
                up[a] = b;
                new = true;
            }
        }
        new
    });
    // Nor those that lead only to a scrap.
    loop {
        let mut met = vec![0; wide.len()];
        for &i in found.iter().flat_map(|(_, joins, ..)| joins) {
            met[i] += 1;
        }
        let before = found.len();
        found.retain(|(_, joins, needed, _)| {
            *needed || joins.iter().filter(|&&i| worth[i] || met[i] > 1).count() > 1
        });
        if found.len() == before {
            break;
        }
    }
    found.into_iter().map(|(.., neck)| neck).collect()
}

/// How far it is round `contour`.
fn length(contour: &Contour) -> f64 {
    sides(contour).map(|(a, b)| a.distance(b)).sum()
}

fn sides(contour: &Contour) -> impl Iterator<Item = (Pt, Pt)> + '_ {
    let at = |[x, y]: [f64; 2]| Pt::new(x, y);
    (0..contour.len()).map(move |i| (at(contour[i]), at(contour[(i + 1) % contour.len()])))
}

/// Whether `neck`, cut off `piece` or another, has a corner on its edge.
fn touch(neck: &[Contour], own: [f64; 4], piece: &[Contour], boxes: &[[f64; 4]]) -> bool {
    let near = wider(own, TOUCH);
    let meets =
        |b: &[f64; 4]| b[0] <= near[2] && b[2] >= near[0] && b[1] <= near[3] && b[3] >= near[1];
    let corners = || neck.iter().flatten().map(|&[x, y]| Pt::new(x, y));
    let mut close = piece.iter().zip(boxes).filter(|(_, b)| meets(b));
    close.any(|(contour, _)| {
        sides(contour).any(|(a, b)| {
            let side = [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)];
            meets(&side) && corners().any(|p| Geometry::distance_to_segment(p, a, b) < TOUCH)
        })
    })
}

/// Without the holes round a pad or a via that are the same in both, as most
/// are: they cost the most to compare, and there's nothing between them.
fn less_alike<'a>(thin: &'a Shapes, wide: &'a Shapes) -> (Vec<&'a Contour>, Vec<&'a Contour>) {
    // By their middle and how many corners they have.
    let key = |c: &Contour| {
        let [x0, y0, x1, y1] = bounds(c);
        let step = |v: f64| (v * 1e4).round() as i64;
        (step(x0 + x1), step(y0 + y1), c.len())
    };
    let holes = |shapes: &'a Shapes| shapes.iter().flat_map(|s| s.iter().skip(1));
    let of_wide: FastMap<_, &Contour> = holes(wide).map(|c| (key(c), c)).collect();
    let mut alike: HashSet<*const Contour> = HashSet::new();
    for c in holes(thin) {
        let Some(&other) = of_wide.get(&key(c)) else {
            continue;
        };
        // The thin one's is larger by `INTO` all round.
        let (a, b) = (bounds(c), bounds(other));
        let near = |i: usize| (a[i] - b[i]).abs() < 2.0 * INTO;
        let areas = signed_area(c).abs() - signed_area(other).abs();
        if (0..4).all(near) && areas >= 0.0 && areas < 4.0 * INTO * length(c) {
            alike.extend([std::ptr::from_ref(c), std::ptr::from_ref(other)]);
        }
    }
    let rest = |shapes: &'a Shapes| {
        let all = shapes.iter().flatten();
        all.filter(|c| !alike.contains(&std::ptr::from_ref(*c)))
            .collect()
    };
    (rest(thin), rest(wide))
}

/// `wide` and `necks` as one.
fn joined(grid: Grid, wide: Shapes, necks: Shapes) -> Shapes {
    let necks = grown_back(grid.clone(), necks, INTO);
    united(grid, wide.into_iter().chain(necks).collect())
}
