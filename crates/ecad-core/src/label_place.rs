//! Placing a part's labels (its reference, value and other fields) clear
//! of wires and other parts' drawing and text: stacked in a level column
//! beside the part, on whichever side (right, above, left, below, in that
//! order of liking) has the least in the way.
//!
//! [`place`] always picks the best side (for a part just placed or turned);
//! [`tidy`] moves a part's labels only when something's in their way (after
//! a move, or from Tidy Sheet).

use uuid::Uuid;

use crate::geometry::{Pt, Rect};
use crate::model::{Page, PrimitiveKind};
use crate::primitive::{Extent, Transform};

/// The gap between the part and its labels, and between labels.
const GAP: f64 = 3.0;

/// What's on the sheet that labels should keep off.
struct Clutter {
    rects: Vec<Rect>,
    wires: Vec<Vec<Pt>>,
}

impl Clutter {
    /// Everything on `page` but part `id`'s labels, which are what's
    /// placed (its own drawing counts).
    fn of(page: &Page, id: Uuid) -> Self {
        let mut clutter = Self {
            rects: Vec::new(),
            wires: Vec::new(),
        };
        for part in &page.parts {
            for item in part.items.iter().filter(|i| !i.is_hidden()) {
                if part.id == id && item.field.is_some() {
                    continue;
                }
                if item.kind == PrimitiveKind::Wire {
                    clutter.wires.push(item.points.clone());
                } else {
                    clutter.rects.push(item.bounds());
                }
            }
        }
        clutter
    }

    /// How many things `r` runs into.
    fn hits(&self, r: Rect) -> usize {
        let rects = self.rects.iter().filter(|o| overlaps(r, **o)).count();
        let wires = self
            .wires
            .iter()
            .filter(|w| w.windows(2).any(|s| crosses(r, s[0], s[1])))
            .count();
        rects + wires
    }
}

/// Whether part `id`'s labels run into wires or other drawing.
pub fn crowded(page: &Page, id: Uuid) -> bool {
    let Some(part) = page.parts.iter().find(|p| p.id == id) else {
        return false;
    };
    let clutter = Clutter::of(page, id);
    part.items
        .iter()
        .filter(|i| i.field.is_some() && !i.is_hidden())
        .any(|label| clutter.hits(label.bounds()) > 0)
}

/// Move part `id`'s labels clear, if something's in their way. Returns
/// whether they moved.
pub fn tidy(page: &mut Page, id: Uuid) -> bool {
    crowded(page, id) && place(page, id)
}

/// Stack part `id`'s labels level beside it, on the side with the least
/// in the way. Returns whether any moved.
pub fn place(page: &mut Page, id: Uuid) -> bool {
    let Some(index) = page.parts.iter().position(|p| p.id == id) else {
        return false;
    };
    let labels: Vec<usize> = page.parts[index]
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.field.is_some() && !i.is_hidden() && i.kind == PrimitiveKind::Text)
        .map(|(n, _)| n)
        .collect();
    if labels.is_empty() {
        return false;
    }
    let mut changed = false;
    // Level first, so they're measured as they'll stand.
    for &n in &labels {
        let label = &mut page.parts[index].items[n];
        if label.angle.abs() > 1e-9 {
            label.angle = 0.0;
            changed = true;
        }
    }
    let part = &page.parts[index];
    let Some(body) = part
        .items
        .iter()
        .filter(|i| i.field.is_none() && !i.is_hidden())
        .map(|i| i.bounds())
        .reduce(|a, b| a.union(b))
    else {
        return changed;
    };
    let sizes: Vec<Rect> = labels.iter().map(|&n| part.items[n].bounds()).collect();
    let width = sizes.iter().map(|r| r.w).fold(0.0, f64::max);
    let height = sizes.iter().map(|r| r.h).sum::<f64>() + GAP * (sizes.len() - 1) as f64;
    let middle = body.center();
    // The column's bottom-left corner on each side, best liked first.
    let sides = [
        Pt::new(body.max_x() + GAP, middle.y - height / 2.0),
        Pt::new(middle.x - width / 2.0, body.max_y() + GAP),
        Pt::new(body.min_x() - GAP - width, middle.y - height / 2.0),
        Pt::new(middle.x - width / 2.0, body.min_y() - GAP - height),
    ];
    let clutter = Clutter::of(page, id);
    let spots = |corner: Pt| -> Vec<Rect> {
        let mut top = corner.y + height;
        sizes
            .iter()
            .map(|r| {
                let spot = Rect::new(corner.x, top - r.h, r.w, r.h);
                top -= r.h + GAP;
                spot
            })
            .collect()
    };
    let best = sides
        .iter()
        .map(|&corner| {
            let hits: usize = spots(corner).iter().map(|r| clutter.hits(*r)).sum();
            (hits, corner)
        })
        .min_by_key(|(hits, _)| *hits)
        .map(|(_, corner)| corner)
        .unwrap_or(sides[0]);
    for ((&n, now), spot) in labels.iter().zip(&sizes).zip(spots(best)) {
        let d = Pt::new(spot.x - now.x, spot.y - now.y);
        if d.length() > 1e-9 {
            page.parts[index].items[n].move_by(d);
            changed = true;
        }
    }
    changed
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.min_x() < b.max_x() && b.min_x() < a.max_x() && a.min_y() < b.max_y() && b.min_y() < a.max_y()
}

/// Whether the segment `a`–`b` passes through `r` (clipped to it, Liang and
/// Barsky's way).
fn crosses(r: Rect, a: Pt, b: Pt) -> bool {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-d.x, a.x - r.min_x()),
        (d.x, r.max_x() - a.x),
        (-d.y, a.y - r.min_y()),
        (d.y, r.max_y() - a.y),
    ] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return false;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
        if t0 > t1 {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LabelField, Part, PartInfo, Primitive};

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    /// R1: a 20 × 10 body at the origin with its reference shown.
    fn resistor() -> Part {
        let body = Primitive::new(PrimitiveKind::Rectangle, vec![pt(0.0, 0.0), pt(20.0, 10.0)]);
        let info = PartInfo {
            prefix: "R".into(),
            index: Some(1),
            ..PartInfo::default()
        };
        let mut part = Part::new(vec![body], Some(info));
        part.set_label(LabelField::Reference, true);
        part.sync_labels();
        part
    }

    fn page(parts: Vec<Part>) -> Page {
        Page {
            name: "1".into(),
            parts,
            ..Page::default()
        }
    }

    fn label(page: &Page, id: Uuid) -> Rect {
        let part = page.parts.iter().find(|p| p.id == id).unwrap();
        part.items
            .iter()
            .find(|i| i.field.is_some())
            .unwrap()
            .bounds()
    }

    #[test]
    fn labels_go_right_of_a_part_with_room() {
        let r = resistor();
        let id = r.id;
        let mut p = page(vec![r]);
        place(&mut p, id);
        let l = label(&p, id);
        assert!(l.min_x() >= 20.0, "{l:?}");
        assert!(!crowded(&p, id));
    }

    #[test]
    fn a_wire_in_the_way_sends_them_round() {
        let r = resistor();
        let id = r.id;
        // A wire up the right-hand side, through where the label would go.
        let wire = Part::new(
            vec![Primitive::new(
                PrimitiveKind::Wire,
                vec![pt(30.0, -100.0), pt(30.0, 100.0)],
            )],
            None,
        );
        let mut p = page(vec![r, wire]);
        place(&mut p, id);
        assert!(!crowded(&p, id), "{:?}", label(&p, id));
    }

    #[test]
    fn tidy_leaves_a_clear_label_alone() {
        let r = resistor();
        let id = r.id;
        let mut p = page(vec![r]);
        place(&mut p, id);
        let before = label(&p, id);
        assert!(!tidy(&mut p, id));
        assert_eq!(label(&p, id), before);
    }

    #[test]
    fn a_turned_label_is_levelled() {
        let mut r = resistor();
        let id = r.id;
        for item in r.items.iter_mut().filter(|i| i.field.is_some()) {
            item.angle = std::f64::consts::FRAC_PI_2;
        }
        let mut p = page(vec![r]);
        assert!(place(&mut p, id));
        let part = &p.parts[0];
        assert!(part
            .items
            .iter()
            .filter(|i| i.field.is_some())
            .all(|i| i.angle == 0.0));
    }

    #[test]
    fn segments_and_rects_meet_when_they_should() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(crosses(r, pt(-5.0, 5.0), pt(15.0, 5.0)));
        assert!(crosses(r, pt(2.0, 2.0), pt(3.0, 3.0)));
        assert!(!crosses(r, pt(-5.0, 15.0), pt(15.0, 15.0)));
        assert!(overlaps(r, Rect::new(5.0, 5.0, 10.0, 10.0)));
        assert!(!overlaps(r, Rect::new(10.0, 0.0, 5.0, 5.0)));
    }
}
