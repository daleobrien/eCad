//! Dragging one segment of a wire, as the Swift app did, without breaking
//! the connections on it.
//!
//! The segment slides across (a horizontal segment moves up and down, a
//! vertical one left and right) and its neighbours stretch to follow. An end
//! segment whose end is connected keeps that end where it is with a short
//! leg. Wires that end on the segment move their end with it, and a pin or
//! net label sitting on the segment gets a new wire from where it is to where
//! the segment went, so nothing is left disconnected.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::geometry::{Geometry, Pt};
use crate::model::{Page, Part, Primitive, PrimitiveKind, RGBA};
use crate::netlist::TOLERANCE;

/// A wire whose end sits on the dragged segment.
#[derive(Clone, Debug, PartialEq)]
pub struct Follower {
    pub wire: Uuid,
    pub original: Vec<Pt>,
    pub at_start: bool,
}

/// A pin or net label on the dragged segment, and the wire laid to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tap {
    pub at: Pt,
    pub wire: Option<Uuid>,
}

/// One segment of a wire being dragged.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentDrag {
    pub wire: Uuid,
    pub index: usize,
    pub original: Vec<Pt>,
    pub keep_start: bool,
    pub keep_end: bool,
    pub followers: Vec<Follower>,
    pub taps: Vec<Tap>,
}

fn lone_wire(part: &Part) -> Option<&[Pt]> {
    (part.items.len() == 1
        && part.items[0].kind == PrimitiveKind::Wire
        && part.items[0].points.len() >= 2)
        .then(|| part.items[0].points.as_slice())
}

/// The segment of `path` nearest `p`.
pub fn nearest_segment(path: &[Pt], p: Pt) -> Option<usize> {
    (0..path.len().saturating_sub(1)).min_by(|&i, &j| {
        let di = Geometry::distance_to_segment(p, path[i], path[i + 1]);
        let dj = Geometry::distance_to_segment(p, path[j], path[j + 1]);
        di.total_cmp(&dj)
    })
}

impl SegmentDrag {
    /// Start dragging segment `index` of the wire part `wire`.
    pub fn begin(page: &Page, wire: Uuid, index: usize) -> Option<SegmentDrag> {
        let path = page
            .parts
            .iter()
            .find(|p| p.id == wire)
            .and_then(lone_wire)?;
        if index + 1 >= path.len() {
            return None;
        }
        let (a, b) = (path[index], path[index + 1]);
        let last = path.len() - 1;
        let keep_start = index == 0 && page.is_connected(path[0], wire);
        let keep_end = index + 1 == last && page.is_connected(path[last], wire);
        // A connection at a wire end of a kept leg stays connected anyway.
        let kept = |q: Pt| {
            (index == 0 && q.distance(path[0]) < TOLERANCE)
                || (index + 1 == last && q.distance(path[last]) < TOLERANCE)
        };
        let on_segment = |q: Pt| !kept(q) && Geometry::distance_to_segment(q, a, b) < TOLERANCE;

        let mut followers = Vec::new();
        let mut taps = Vec::new();
        for part in page.parts.iter().filter(|p| p.id != wire) {
            if let Some(other) = lone_wire(part) {
                if on_segment(other[0]) {
                    followers.push(Follower {
                        wire: part.id,
                        original: other.to_vec(),
                        at_start: true,
                    });
                } else if on_segment(other[other.len() - 1]) {
                    followers.push(Follower {
                        wire: part.id,
                        original: other.to_vec(),
                        at_start: false,
                    });
                }
                continue;
            }
            for item in &part.items {
                if !matches!(item.kind, PrimitiveKind::Pin | PrimitiveKind::NetLabel) {
                    continue;
                }
                if let Some(&at) = item.points.first() {
                    if on_segment(at) && !taps.iter().any(|t: &Tap| t.at.distance(at) < TOLERANCE) {
                        taps.push(Tap { at, wire: None });
                    }
                }
            }
        }
        Some(SegmentDrag {
            wire,
            index,
            original: path.to_vec(),
            keep_start,
            keep_end,
            followers,
            taps,
        })
    }

    /// Slide the segment by `offset` from where it started (only its
    /// across part counts for a straight segment). New tap wires are drawn in
    /// `width` and `color`.
    pub fn apply(&mut self, page: &mut Page, offset: Pt, width: f64, color: RGBA) {
        let (a, b) = (self.original[self.index], self.original[self.index + 1]);
        let d = Page::segment_offset(a, b, offset);
        let moved = Page::dragging_segment(
            &self.original,
            self.index,
            offset,
            self.keep_start,
            self.keep_end,
        );
        set_points(page, self.wire, moved);
        for f in &self.followers {
            set_points(page, f.wire, Page::moving_end(&f.original, f.at_start, d));
        }
        let moved_away = d.x.abs() > TOLERANCE || d.y.abs() > TOLERANCE;
        for tap in &mut self.taps {
            let to = tap.at + d;
            let points =
                if (to.x - tap.at.x).abs() < TOLERANCE || (to.y - tap.at.y).abs() < TOLERANCE {
                    vec![tap.at, to]
                } else {
                    vec![tap.at, Pt::new(to.x, tap.at.y), to]
                };
            match tap.wire {
                Some(id) => set_points(page, id, points),
                None if moved_away => {
                    let mut wire = Primitive::new(PrimitiveKind::Wire, points);
                    wire.line_width = width;
                    wire.color = color;
                    let part = Part::new(vec![wire], None);
                    tap.wire = Some(part.id);
                    page.parts.push(part);
                }
                None => {}
            }
        }
    }

    /// End the drag: simplify the wires it moved, drop any that shrank to
    /// nothing, and tidy the page's wiring. Returns merged wire ids, as
    /// [`Page::tidy_wires`] does.
    pub fn finish(&self, page: &mut Page) -> HashMap<Uuid, Uuid> {
        let mut moved: HashSet<Uuid> = HashSet::from([self.wire]);
        moved.extend(self.followers.iter().map(|f| f.wire));
        moved.extend(self.taps.iter().filter_map(|t| t.wire));
        for part in &mut page.parts {
            if moved.contains(&part.id) && part.items.len() == 1 {
                part.items[0].simplify_wire();
            }
        }
        page.parts.retain(|part| {
            !moved.contains(&part.id)
                || part.items.first().is_some_and(|item| {
                    item.points.len() >= 2
                        && item.points[0].distance(item.points[item.points.len() - 1]) > TOLERANCE
                })
        });
        page.tidy_wires()
    }
}

fn set_points(page: &mut Page, id: Uuid, points: Vec<Pt>) {
    if let Some(part) = page.parts.iter_mut().find(|p| p.id == id) {
        if let Some(item) = part.items.first_mut() {
            item.points = points;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    fn wire_part(points: Vec<Pt>) -> Part {
        Part::new(vec![Primitive::new(PrimitiveKind::Wire, points)], None)
    }

    fn pin_part(at: Pt) -> Part {
        Part::new(vec![Primitive::new(PrimitiveKind::Pin, vec![at])], None)
    }

    fn page(parts: Vec<Part>) -> Page {
        let mut page = Page::new("1");
        page.parts = parts;
        page
    }

    fn points_of(page: &Page, id: Uuid) -> Vec<Pt> {
        page.parts.iter().find(|p| p.id == id).unwrap().items[0]
            .points
            .clone()
    }

    #[test]
    fn nearest_segment_picks_the_closest_leg() {
        let path = [pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)];
        assert_eq!(nearest_segment(&path, pt(5.0, 1.0)), Some(0));
        assert_eq!(nearest_segment(&path, pt(11.0, 6.0)), Some(1));
        assert_eq!(nearest_segment(&[pt(0.0, 0.0)], pt(0.0, 0.0)), None);
    }

    #[test]
    fn the_middle_segment_slides_across_and_its_neighbours_stretch() {
        let wire = wire_part(vec![
            pt(0.0, 0.0),
            pt(0.0, 10.0),
            pt(20.0, 10.0),
            pt(20.0, 0.0),
        ]);
        let id = wire.id;
        let mut page = page(vec![wire]);
        let mut drag = SegmentDrag::begin(&page, id, 1).unwrap();
        // Only the vertical part of the offset moves a horizontal segment.
        drag.apply(&mut page, pt(7.0, 10.0), 0.5, RGBA::INK);
        assert_eq!(
            points_of(&page, id),
            vec![pt(0.0, 0.0), pt(0.0, 20.0), pt(20.0, 20.0), pt(20.0, 0.0)]
        );
    }

    #[test]
    fn pins_on_the_segment_get_wires_and_tapping_wires_follow() {
        // A vertical bus with a pin on it and a wire ending on it.
        let bus = wire_part(vec![pt(0.0, 0.0), pt(0.0, 40.0)]);
        let pin = pin_part(pt(0.0, 10.0));
        let branch = wire_part(vec![pt(30.0, 20.0), pt(0.0, 20.0)]);
        let (bus_id, branch_id) = (bus.id, branch.id);
        let mut page = page(vec![bus, pin, branch]);
        let mut drag = SegmentDrag::begin(&page, bus_id, 0).unwrap();
        assert_eq!(drag.taps.len(), 1);
        assert_eq!(drag.followers.len(), 1);

        drag.apply(&mut page, pt(-10.0, 0.0), 0.5, RGBA::INK);
        // The branch's end went with the bus.
        assert_eq!(points_of(&page, branch_id).last(), Some(&pt(-10.0, 20.0)));
        // The pin keeps a wire to the bus.
        let tap = drag.taps[0].wire.expect("a wire to the pin");
        assert_eq!(points_of(&page, tap), vec![pt(0.0, 10.0), pt(-10.0, 10.0)]);
    }

    #[test]
    fn a_connected_end_keeps_its_place_with_a_leg() {
        let wire = wire_part(vec![pt(0.0, 0.0), pt(20.0, 0.0)]);
        let pin = pin_part(pt(0.0, 0.0));
        let id = wire.id;
        let mut page = page(vec![wire, pin]);
        let mut drag = SegmentDrag::begin(&page, id, 0).unwrap();
        assert!(drag.keep_start);
        assert!(drag.taps.is_empty());
        drag.apply(&mut page, pt(0.0, 10.0), 0.5, RGBA::INK);
        assert_eq!(
            points_of(&page, id),
            vec![pt(0.0, 0.0), pt(0.0, 10.0), pt(20.0, 10.0)]
        );
    }

    #[test]
    fn finishing_drops_tap_wires_that_came_back_to_nothing() {
        let bus = wire_part(vec![pt(0.0, 0.0), pt(0.0, 40.0)]);
        let pin = pin_part(pt(0.0, 10.0));
        let bus_id = bus.id;
        let mut page = page(vec![bus, pin]);
        let mut drag = SegmentDrag::begin(&page, bus_id, 0).unwrap();
        drag.apply(&mut page, pt(10.0, 0.0), 0.5, RGBA::INK);
        drag.apply(&mut page, pt(0.0, 0.0), 0.5, RGBA::INK);
        drag.finish(&mut page);
        assert_eq!(page.parts.len(), 2);
    }
}
