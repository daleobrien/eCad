//! Stitching and fencing vias, as suggestions: where vias would join a
//! pour to its net's pours on other layers. Stitching vias go on a grid
//! across the pour; fencing vias go closer together along the board's edge.
//! A via is suggested only where it sits wholly in the copper of every pour
//! it joins (so other nets keep their gap) and not crowding a pad or via
//! already there.

use uuid::Uuid;

use super::Fill;
use crate::geometry::Pt;

/// How the vias are spaced and sized.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Stitching {
    /// Between stitching vias, millimetres; fencing vias go at half this.
    pub pitch: f64,
    /// The via's copper across, millimetres.
    pub diameter: f64,
    /// How far in from the board's edge the fence runs, millimetres.
    pub inset: f64,
}

/// Points round a via's edge checked to lie in the copper.
const AROUND: usize = 8;

/// Where to put vias joining pour `zone` (as filled in `fills`) to its
/// net's pours on other layers, on a board with `outline`, keeping clear of
/// `taken` (pads and vias already there). None when no other layer has a
/// pour of its net.
pub fn suggest(
    fills: &[Fill],
    zone: Uuid,
    outline: &[Pt],
    taken: &[Pt],
    plan: Stitching,
) -> Vec<Pt> {
    let Some(fill) = fills.iter().find(|f| f.zone == zone) else {
        return Vec::new();
    };
    let Some(net) = fill.net else {
        return Vec::new();
    };
    let mates: Vec<&Fill> = fills
        .iter()
        .filter(|f| f.net == Some(net) && f.layer != fill.layer)
        .collect();
    if mates.is_empty() || plan.pitch <= 0.0 {
        return Vec::new();
    }
    let radius = plan.diameter / 2.0;
    let fits = |p: Pt| {
        let ring = (0..AROUND).map(|i| {
            let angle = std::f64::consts::TAU * i as f64 / AROUND as f64;
            p + Pt::new(angle.cos(), angle.sin()) * radius
        });
        let points: Vec<Pt> = std::iter::once(p).chain(ring).collect();
        let within = |f: &Fill| points.iter().all(|q| f.contains(*q));
        within(fill) && mates.iter().copied().all(&within)
    };
    let room = plan.pitch / 2.0;
    let mut chosen: Vec<Pt> = Vec::new();
    let consider = |p: Pt, chosen: &mut Vec<Pt>| {
        let crowded = taken
            .iter()
            .chain(chosen.iter())
            .any(|q| q.distance(p) < room - 1e-9);
        if !crowded && fits(p) {
            chosen.push(p);
        }
    };
    for p in fence(outline, plan) {
        consider(p, &mut chosen);
    }
    for p in grid(fill, plan.pitch) {
        consider(p, &mut chosen);
    }
    chosen
}

/// Points along the board's edge, `inset` in from it, every half pitch.
fn fence(outline: &[Pt], plan: Stitching) -> Vec<Pt> {
    let n = outline.len();
    if n < 3 {
        return Vec::new();
    }
    // Inwards is to the left of each edge on an anticlockwise outline.
    let area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    let side = if area >= 0.0 { 1.0 } else { -1.0 };
    let step = plan.pitch / 2.0;
    let mut points = Vec::new();
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let Some(along) = (b - a).unit() else {
            continue;
        };
        let inward = Pt::new(-along.y, along.x) * (side * plan.inset);
        let length = a.distance(b);
        let count = (length / step).floor() as usize;
        for k in 0..=count {
            points.push(a + along * (k as f64 * step) + inward);
        }
    }
    points
}

/// Points on a grid of `pitch` (lined up on whole multiples of it) across
/// the fill's extent.
fn grid(fill: &Fill, pitch: f64) -> Vec<Pt> {
    let points = fill.shapes.iter().flatten().flatten();
    let (mut min, mut max) = (Pt::new(f64::MAX, f64::MAX), Pt::new(f64::MIN, f64::MIN));
    for p in points {
        min = Pt::new(min.x.min(p.x), min.y.min(p.y));
        max = Pt::new(max.x.max(p.x), max.y.max(p.y));
    }
    if min.x > max.x {
        return Vec::new();
    }
    let (x0, x1) = (
        (min.x / pitch).ceil() as i64,
        (max.x / pitch).floor() as i64,
    );
    let (y0, y1) = (
        (min.y / pitch).ceil() as i64,
        (max.y / pitch).floor() as i64,
    );
    (y0..=y1)
        .flat_map(|y| (x0..=x1).map(move |x| Pt::new(x as f64 * pitch, y as f64 * pitch)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::CopperLayer;

    /// A square fill from 0 to `size` on `layer`, on net `net`.
    fn square(layer: CopperLayer, net: usize, size: f64) -> Fill {
        Fill {
            zone: Uuid::new_v4(),
            layer,
            net: Some(net),
            priority: 0,
            shapes: vec![vec![vec![
                Pt::new(0.0, 0.0),
                Pt::new(size, 0.0),
                Pt::new(size, size),
                Pt::new(0.0, size),
            ]]],
            islands: 0,
            area: size * size,
        }
    }

    fn outline(size: f64) -> Vec<Pt> {
        vec![
            Pt::new(0.0, 0.0),
            Pt::new(size, 0.0),
            Pt::new(size, size),
            Pt::new(0.0, size),
        ]
    }

    const PLAN: Stitching = Stitching {
        pitch: 5.0,
        diameter: 0.6,
        inset: 1.0,
    };

    #[test]
    fn nothing_to_stitch_to_on_one_layer() {
        let top = square(CopperLayer::Top, 0, 20.0);
        let zone = top.zone;
        assert!(suggest(&[top], zone, &outline(20.0), &[], PLAN).is_empty());
    }

    #[test]
    fn vias_land_in_both_pours_and_keep_their_distance() {
        let top = square(CopperLayer::Top, 0, 20.0);
        let bottom = square(CopperLayer::Bottom, 0, 20.0);
        let zone = top.zone;
        let vias = suggest(&[top, bottom], zone, &outline(20.0), &[], PLAN);
        assert!(!vias.is_empty());
        // All wholly inside the copper, none closer than half a pitch.
        for (i, a) in vias.iter().enumerate() {
            assert!(
                a.x >= 0.3 && a.x <= 19.7 && a.y >= 0.3 && a.y <= 19.7,
                "{a:?}"
            );
            for b in &vias[i + 1..] {
                assert!(a.distance(*b) >= 2.5 - 1e-9);
            }
        }
        // The fence runs a millimetre in from the edge.
        assert!(vias.iter().any(|p| (p.y - 1.0).abs() < 1e-9));
        // The middle of the board gets a stitching via.
        assert!(vias.contains(&Pt::new(10.0, 10.0)));
    }

    #[test]
    fn only_where_the_other_pour_is_too() {
        let top = square(CopperLayer::Top, 0, 20.0);
        // The bottom pour covers only the left half.
        let mut bottom = square(CopperLayer::Bottom, 0, 20.0);
        bottom.shapes[0][0] = vec![
            Pt::new(0.0, 0.0),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 20.0),
            Pt::new(0.0, 20.0),
        ];
        let zone = top.zone;
        let vias = suggest(&[top, bottom], zone, &outline(20.0), &[], PLAN);
        assert!(!vias.is_empty() && vias.iter().all(|p| p.x <= 10.0 - 0.3));
    }

    #[test]
    fn pads_and_vias_already_there_are_kept_clear_of() {
        let top = square(CopperLayer::Top, 0, 20.0);
        let bottom = square(CopperLayer::Bottom, 0, 20.0);
        let zone = top.zone;
        let taken = [Pt::new(10.0, 10.0)];
        let vias = suggest(&[top, bottom], zone, &outline(20.0), &taken, PLAN);
        assert!(vias.iter().all(|p| p.distance(taken[0]) >= 2.5 - 1e-9));
    }

    #[test]
    fn other_nets_pours_are_not_stitched_to() {
        let top = square(CopperLayer::Top, 0, 20.0);
        let bottom = square(CopperLayer::Bottom, 1, 20.0);
        let zone = top.zone;
        assert!(suggest(&[top, bottom], zone, &outline(20.0), &[], PLAN).is_empty());
    }
}
