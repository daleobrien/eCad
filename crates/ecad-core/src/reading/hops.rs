//! Hop-overs: where two wires cross without joining, one of them is drawn
//! hopping over the other in a small arc, so a crossing can't be mistaken
//! for a join. Only the drawing changes; the wires keep their points and
//! their nets.
//!
//! Of two wires crossing, the flatter hops (on a usual schematic, the
//! level wire over the upright one), bulging upwards. Crossings where
//! anything else meets — a wire's end or corner, or a pin — are joins, and
//! don't hop. Hops close together on one wire become one longer hop.

use std::collections::HashMap;

use crate::geometry::Pt;
use crate::model::{Page, PrimitiveKind};
use crate::netlist::{ItemRef, TOLERANCE};

/// How far a hop reaches either side of the wire it crosses, and how high
/// it rises, in millimetres.
pub const HOP_RADIUS: f64 = 0.8;

/// Straight pieces each hop's arc is drawn with.
const ARC_STEPS: usize = 12;

/// One straight piece of a wire: `index` from its first corner.
struct Piece {
    wire: ItemRef,
    index: usize,
    a: Pt,
    b: Pt,
}

impl Piece {
    /// How level the piece is: 1 for level, 0 for upright.
    fn flatness(&self) -> f64 {
        let d = self.b - self.a;
        d.x.abs() / d.length().max(f64::EPSILON)
    }
}

fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Where `p` and `q` cross, as distances along each from its start, when
/// they cross clear of both their ends.
fn crossing(p: &Piece, q: &Piece) -> Option<(f64, f64, Pt)> {
    let (r, s) = (p.b - p.a, q.b - q.a);
    let denom = cross(r, s);
    if denom.abs() < 1e-9 {
        return None;
    }
    let qp = q.a - p.a;
    let (t, u) = (cross(qp, s) / denom, cross(qp, r) / denom);
    let (lp, lq) = (r.length(), s.length());
    let inside = |f: f64, len: f64| f * len > TOLERANCE && (1.0 - f) * len > TOLERANCE;
    (inside(t, lp) && inside(u, lq)).then(|| (t * lp, u * lq, p.a + r * t))
}

/// The paths to draw instead of a page's wires that hop, by wire. Wires
/// that don't hop are left out.
pub fn hop_paths(page: &Page) -> HashMap<ItemRef, Vec<Pt>> {
    let mut pieces = Vec::new();
    // Where things meet, so crossings there count as joins.
    let mut meets: Vec<Pt> = Vec::new();
    for part in &page.parts {
        for (item, p) in part.items.iter().enumerate() {
            if p.is_hidden() {
                continue;
            }
            match p.kind {
                PrimitiveKind::Wire => {
                    let wire = ItemRef {
                        part: part.id,
                        item,
                    };
                    for (index, w) in p.points.windows(2).enumerate() {
                        pieces.push(Piece {
                            wire,
                            index,
                            a: w[0],
                            b: w[1],
                        });
                    }
                    meets.extend(&p.points);
                }
                PrimitiveKind::Pin => meets.extend(p.points.first()),
                _ => {}
            }
        }
    }
    // Distances along each piece where it hops.
    let mut hops: HashMap<(ItemRef, usize), Vec<f64>> = HashMap::new();
    for (i, p) in pieces.iter().enumerate() {
        for q in &pieces[i + 1..] {
            let Some((along_p, along_q, at)) = crossing(p, q) else {
                continue;
            };
            if meets.iter().any(|m| m.distance(at) < TOLERANCE) {
                continue;
            }
            // The flatter hops; if they're as flat, the later one.
            let (hopper, along) = if p.flatness() > q.flatness() + 1e-9 {
                (p, along_p)
            } else {
                (q, along_q)
            };
            hops.entry((hopper.wire, hopper.index))
                .or_default()
                .push(along);
        }
    }
    let mut paths: HashMap<ItemRef, Vec<Pt>> = HashMap::new();
    let mut wires: Vec<ItemRef> = hops.keys().map(|(wire, _)| *wire).collect();
    wires.sort_by_key(|w| (w.part, w.item));
    wires.dedup();
    for wire in wires {
        let mut path = Vec::new();
        for piece in pieces.iter().filter(|p| p.wire == wire) {
            if path.is_empty() {
                path.push(piece.a);
            }
            let along = hops
                .get(&(wire, piece.index))
                .map(Vec::as_slice)
                .unwrap_or_default();
            hop_piece(&mut path, piece.a, piece.b, along);
            path.push(piece.b);
        }
        paths.insert(wire, path);
    }
    paths
}

/// A copy of `page` with each wire that hops drawn along its hopping path,
/// for exports.
pub fn with_hops(page: &Page) -> Page {
    let paths = hop_paths(page);
    let mut page = page.clone();
    for part in &mut page.parts {
        for (item, p) in part.items.iter_mut().enumerate() {
            if let Some(path) = paths.get(&ItemRef {
                part: part.id,
                item,
            }) {
                p.points = path.clone();
            }
        }
    }
    page
}

/// Add to `path` the hops on the piece from `a` to `b` (not `a` or `b`
/// themselves), each `along` it from `a`. Hops that overlap merge.
fn hop_piece(path: &mut Vec<Pt>, a: Pt, b: Pt, along: &[f64]) {
    let Some(dir) = (b - a).unit() else {
        return;
    };
    let len = a.distance(b);
    let mut spans: Vec<(f64, f64)> = Vec::new();
    let mut along = along.to_vec();
    along.sort_by(f64::total_cmp);
    for d in along {
        let (start, end) = ((d - HOP_RADIUS).max(0.0), (d + HOP_RADIUS).min(len));
        match spans.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => spans.push((start, end)),
        }
    }
    // Up the page, or for an upright piece, to the right.
    let mut up = Pt::new(-dir.y, dir.x);
    if up.y < -1e-9 || (up.y.abs() <= 1e-9 && up.x < 0.0) {
        up = -up;
    }
    for (start, end) in spans {
        let (mid, half) = ((start + end) / 2.0, (end - start) / 2.0);
        for step in 0..=ARC_STEPS {
            let angle = std::f64::consts::PI * step as f64 / ARC_STEPS as f64;
            path.push(a + dir * (mid - half * angle.cos()) + up * (HOP_RADIUS * angle.sin()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Part, Primitive};

    fn wire(points: &[(f64, f64)]) -> Part {
        let points = points.iter().map(|&(x, y)| Pt::new(x, y)).collect();
        Part::new(vec![Primitive::new(PrimitiveKind::Wire, points)], None)
    }

    fn page(parts: Vec<Part>) -> Page {
        Page {
            name: "1".into(),
            parts,
            board: None,
            ..Page::default()
        }
    }

    fn of(page: &Page, index: usize) -> ItemRef {
        ItemRef {
            part: page.parts[index].id,
            item: 0,
        }
    }

    #[test]
    fn the_level_wire_hops_over_the_upright_one() {
        let p = page(vec![
            wire(&[(0.0, 10.0), (0.0, -10.0)]),
            wire(&[(-10.0, 0.0), (10.0, 0.0)]),
        ]);
        let paths = hop_paths(&p);
        assert_eq!(paths.len(), 1);
        let path = &paths[&of(&p, 1)];
        assert_eq!(path.first(), Some(&Pt::new(-10.0, 0.0)));
        assert_eq!(path.last(), Some(&Pt::new(10.0, 0.0)));
        // It rises to the hop's height over the crossing, and no further.
        let top = path.iter().map(|q| q.y).fold(f64::MIN, f64::max);
        assert!((top - HOP_RADIUS).abs() < 1e-9);
        let over = path.iter().find(|q| q.x.abs() < 1e-9).unwrap();
        assert!((over.y - HOP_RADIUS).abs() < 1e-9);
    }

    #[test]
    fn joins_and_touching_ends_dont_hop() {
        // A tee, and a crossing with a third wire ending on it.
        let tee = page(vec![
            wire(&[(-10.0, 0.0), (10.0, 0.0)]),
            wire(&[(0.0, 0.0), (0.0, 10.0)]),
        ]);
        assert!(hop_paths(&tee).is_empty());
        let joined = page(vec![
            wire(&[(-10.0, 0.0), (10.0, 0.0)]),
            wire(&[(0.0, -10.0), (0.0, 10.0)]),
            wire(&[(0.0, 0.0), (5.0, 5.0)]),
        ]);
        assert!(hop_paths(&joined).is_empty());
    }

    #[test]
    fn close_hops_merge_into_one() {
        let p = page(vec![
            wire(&[(-10.0, 0.0), (10.0, 0.0)]),
            wire(&[(0.0, 10.0), (0.0, -10.0)]),
            wire(&[(1.0, 10.0), (1.0, -10.0)]),
        ]);
        let path = &hop_paths(&p)[&of(&p, 0)];
        // The ends, then one arc of ARC_STEPS + 1 points.
        assert_eq!(path.len(), ARC_STEPS + 3);
        let hopped = with_hops(&p);
        assert_eq!(&hopped.parts[0].items[0].points, path);
        assert_eq!(hopped.parts[1], p.parts[1]);
    }
}
