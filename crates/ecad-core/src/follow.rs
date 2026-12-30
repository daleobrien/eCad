//! Keeping wiring connected while parts are dragged, as the Swift app did.
//!
//! When a drag starts, [`Follow::begin`] notes two kinds of connection to the
//! parts being moved:
//!
//! - **attached ends**: an unselected wire whose end sits on a moving pin or
//!   net label. The end moves with the part and the wire's last leg bends to
//!   stay horizontal or vertical (a straight two-point wire first gets two
//!   extra corners so it has a leg to bend);
//! - **contacts**: a moving pin or net label that touches a fixed one
//!   directly, or sits part-way along a fixed wire (a T-junction). Pulling
//!   them apart lays a new right-angled wire between them.
//!
//! [`Follow::move_by`] moves the selection and stretches the wiring, and
//! [`Follow::finish`] pulls a pin that was dropped just short of a connection
//! onto it, lays again any wire that would join another net where it now lies
//! (`apart.rs`), then tidies the wires.

mod apart;

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::geometry::{Geometry, Pt};
use crate::model::{Page, Part, Primitive, PrimitiveKind, RGBA};
use crate::netlist::{ItemRef, Netlist, TOLERANCE};
use crate::primitive::Transform;

/// A moving pin or label that touched a fixed one when the drag began.
#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    /// Where the fixed pin or label connects.
    pub fixed: Pt,
    /// The moving part, and which of its items connects.
    pub part: Uuid,
    pub item: usize,
    /// Leave the fixed end horizontally first (in line with a horizontal pin).
    pub horizontal_first: bool,
    /// The wire laid between them, once they have come apart.
    pub wire: Option<Uuid>,
}

/// The wiring that follows a drag.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Follow {
    /// Wire ends that move with the selection: (wire part, corner index).
    pub ends: Vec<(Uuid, usize)>,
    pub contacts: Vec<Contact>,
    /// The page's parts as the drag began, if any wiring follows it.
    before: Vec<Part>,
}

fn connects(kind: PrimitiveKind) -> bool {
    matches!(kind, PrimitiveKind::Pin | PrimitiveKind::NetLabel)
}

/// Where each pin and net label of the parts in `ids` connects.
fn connection_points(page: &Page, ids: &HashSet<Uuid>) -> Vec<Pt> {
    page.parts
        .iter()
        .filter(|part| ids.contains(&part.id))
        .flat_map(|part| part.items.iter())
        .filter(|item| connects(item.kind))
        .filter_map(|item| item.points.first().copied())
        .collect()
}

fn is_lone_wire(part: &Part) -> bool {
    part.items.len() == 1
        && part.items[0].kind == PrimitiveKind::Wire
        && part.items[0].points.len() >= 2
}

impl Follow {
    /// Find the wiring attached to the parts in `selection`. Straight
    /// two-point wires that will follow get a pair of middle corners.
    ///
    /// A wire end only follows if bending its last leg disturbs nothing else:
    /// when other pins, labels or wires join that leg (say the pin sits at the
    /// end of a bus that other parts tap into), the wire stays put and the
    /// pin is treated as a contact, so a new wire is laid to it instead.
    pub fn begin(page: &mut Page, selection: &HashSet<Uuid>) -> Follow {
        let pins = connection_points(page, selection);
        let mut follow = Follow::default();
        if pins.is_empty() {
            return follow;
        }
        let on_pin = |p: Pt| pins.iter().any(|q| q.distance(p) < TOLERANCE);

        // Decide first, while the page can be read freely.
        let mut attach: Vec<(Uuid, bool, bool)> = Vec::new();
        let mut held: Vec<Pt> = Vec::new();
        for part in page.parts.iter() {
            if selection.contains(&part.id) || !is_lone_wire(part) {
                continue;
            }
            let path = &part.items[0].points;
            let mut follows = [false, false];
            for (k, vertex) in [0, path.len() - 1].into_iter().enumerate() {
                if !on_pin(path[vertex]) {
                    continue;
                }
                if leg_is_free(page, selection, part.id, path, vertex) {
                    follows[k] = true;
                } else {
                    held.push(path[vertex]);
                }
            }
            if follows[0] || follows[1] {
                attach.push((part.id, follows[0], follows[1]));
            }
        }

        follow.contacts = contacts(page, selection, &held);
        if !attach.is_empty() || !follow.contacts.is_empty() {
            follow.before = page.parts.clone();
        }
        for (id, first, last) in attach {
            let Some(part) = page.parts.iter_mut().find(|p| p.id == id) else {
                continue;
            };
            let points = &mut part.items[0].points;
            if points.len() == 2 {
                let mid = Pt::new(
                    (points[0].x + points[1].x) / 2.0,
                    (points[0].y + points[1].y) / 2.0,
                );
                points.insert(1, mid);
                points.insert(1, mid);
            }
            if first {
                follow.ends.push((id, 0));
            }
            if last {
                follow.ends.push((id, points.len() - 1));
            }
        }
        follow
    }

    /// Move the selection by `d`, dragging attached wire ends along and
    /// keeping each wire's last leg horizontal or vertical, and re-lay the
    /// contact wires (new ones in `width` and `color`).
    pub fn move_by(
        &mut self,
        page: &mut Page,
        selection: &HashSet<Uuid>,
        d: Pt,
        width: f64,
        color: RGBA,
    ) {
        for part in &mut page.parts {
            if selection.contains(&part.id) {
                part.move_by(d);
            }
        }
        for &(id, vertex) in &self.ends {
            bend(page, id, vertex, d);
        }
        self.lay_contact_wires(page, width, color);
    }

    /// Move each part in `moves`, which are those the wiring was found for,
    /// its own way: a wire goes with the pin its end is on.
    pub(crate) fn move_each(
        &mut self,
        page: &mut Page,
        moves: &HashMap<Uuid, Pt>,
        width: f64,
        color: RGBA,
    ) {
        let mut from: Vec<(Pt, Pt)> = Vec::new();
        for part in &mut page.parts {
            if let Some(&d) = moves.get(&part.id) {
                let connecting = part.items.iter().filter(|item| connects(item.kind));
                from.extend(connecting.filter_map(|item| Some((*item.points.first()?, d))));
                part.move_by(d);
            }
        }
        // Every end's way first: bending one leg can move the next corner.
        let ways: Vec<(Uuid, usize, Pt)> = self
            .ends
            .iter()
            .filter_map(|&(id, vertex)| {
                let wire = page.parts.iter().find(|p| p.id == id)?;
                let end = wire.items[0].points.get(vertex)?;
                let (_, d) = from.iter().find(|(at, _)| at.distance(*end) < TOLERANCE)?;
                Some((id, vertex, *d))
            })
            .collect();
        for (id, vertex, d) in ways {
            bend(page, id, vertex, d);
        }
        self.lay_contact_wires(page, width, color);
    }

    /// Lay (or re-lay) a wire from each fixed connection to its moved pin.
    fn lay_contact_wires(&mut self, page: &mut Page, width: f64, color: RGBA) {
        for contact in &mut self.contacts {
            let Some(end) = page
                .parts
                .iter()
                .find(|p| p.id == contact.part)
                .and_then(|p| p.items.get(contact.item))
                .and_then(|item| item.points.first().copied())
            else {
                continue;
            };
            let corner = if contact.horizontal_first {
                Pt::new(end.x, contact.fixed.y)
            } else {
                Pt::new(contact.fixed.x, end.y)
            };
            let points = vec![contact.fixed, corner, end];
            match contact.wire {
                Some(id) => {
                    if let Some(wire) = page.parts.iter_mut().find(|p| p.id == id) {
                        wire.items[0].points = points;
                    }
                }
                None if end.distance(contact.fixed) > TOLERANCE => {
                    let mut wire = Primitive::new(PrimitiveKind::Wire, points);
                    wire.line_width = width;
                    wire.color = color;
                    let part = Part::new(vec![wire], None);
                    contact.wire = Some(part.id);
                    page.parts.push(part);
                }
                None => {}
            }
        }
    }

    /// The parts that move or stretch with the drag.
    fn moving(&self, selection: &HashSet<Uuid>) -> HashSet<Uuid> {
        let mut moving = selection.clone();
        moving.extend(self.ends.iter().map(|(id, _)| *id));
        moving.extend(self.contacts.iter().filter_map(|c| c.wire));
        moving
    }

    /// Lay again, round whatever is in the way now, the wires eCad laid
    /// (`laid`) whose ends moved with the selection.
    fn relay(&self, page: &mut Page, selection: &HashSet<Uuid>) {
        let wires: HashSet<Uuid> = self
            .ends
            .iter()
            .map(|(wire, _)| *wire)
            .filter(|wire| !selection.contains(wire))
            .collect();
        for id in wires {
            let Some(part) = page.parts.iter().find(|p| p.id == id) else {
                continue;
            };
            let Some(item) = part.items.first().filter(|i| i.laid) else {
                continue;
            };
            let (Some(&from), Some(&to)) = (item.points.first(), item.points.last()) else {
                continue;
            };
            if let Some(way) = crate::wire_route::lay(page, from, to, &[id]) {
                if let Some(part) = page.parts.iter_mut().find(|p| p.id == id) {
                    part.items[0].points = way;
                }
            }
        }
    }

    /// Lay again the following wires that would join another net where they
    /// are now. If one has no other way, everything goes back to where the
    /// drag began.
    fn keep_nets_apart(&self, page: &mut Page) {
        let laid: Vec<(Uuid, ItemRef)> = self
            .contacts
            .iter()
            .filter_map(|c| {
                let (part, item) = (c.part, c.item);
                Some((c.wire?, ItemRef { part, item }))
            })
            .collect();
        let mut followers: Vec<Uuid> = self.ends.iter().map(|(id, _)| *id).collect();
        followers.dedup();
        followers.extend(laid.iter().map(|(wire, _)| *wire));
        if !followers.is_empty() && !apart::keep_apart(page, &self.before, &followers, &laid) {
            page.parts.clone_from(&self.before);
        }
    }

    /// End the drag: a moved pin that landed within `snap` of a fixed pin,
    /// label or wire corner is pulled onto it (taking the selection along),
    /// then wires that followed onto another net are laid clear of it, the
    /// dragged wires are simplified and the page's wiring tidied.
    /// Returns the ids of wires merged away and what they became, as
    /// [`Page::tidy_wires`] does.
    pub fn finish(
        &mut self,
        page: &mut Page,
        selection: &HashSet<Uuid>,
        snap: f64,
        width: f64,
        color: RGBA,
    ) -> HashMap<Uuid, Uuid> {
        let moving = self.moving(selection);
        let pins: Vec<Pt> = page
            .parts
            .iter()
            .filter(|part| selection.contains(&part.id))
            .flat_map(|part| part.items.iter())
            .filter(|item| item.kind == PrimitiveKind::Pin)
            .filter_map(|item| item.points.first().copied())
            .collect();
        for pin in pins {
            if let Some(target) = connection_target(page, pin, snap, &moving) {
                if target.distance(pin) > TOLERANCE {
                    self.move_by(page, selection, target - pin, width, color);
                    break;
                }
            }
        }

        self.relay(page, selection);
        self.keep_nets_apart(page);

        let dragged: HashSet<Uuid> = self.moving(&HashSet::new());
        for part in &mut page.parts {
            if dragged.contains(&part.id) && is_lone_wire(part) {
                part.items[0].simplify_wire();
            }
        }
        page.parts
            .retain(|part| !(dragged.contains(&part.id) && part.items[0].points.len() < 2));
        page.tidy_wires()
    }
}

/// Move the end `vertex` of wire `id` by `d`, its last leg staying horizontal
/// or vertical.
fn bend(page: &mut Page, id: Uuid, vertex: usize, d: Pt) {
    let Some(part) = page.parts.iter_mut().find(|p| p.id == id) else {
        return;
    };
    let points = &mut part.items[0].points;
    if vertex >= points.len() || points.len() < 3 {
        return;
    }
    let next = if vertex == 0 { 1 } else { points.len() - 2 };
    let horizontal = (points[vertex].y - points[next].y).abs() < TOLERANCE;
    let vertical = (points[vertex].x - points[next].x).abs() < TOLERANCE;
    points[vertex] += d;
    if horizontal && !vertical {
        points[next].y += d.y;
    } else if vertical && !horizontal {
        points[next].x += d.x;
    }
}

/// Whether the last leg of `path` at `vertex` (the end and the corner next to
/// it) can bend without disconnecting anything: no pin, label or other wire
/// joins it, except at the end itself. For a straight two-point wire the far
/// end stays where it is, so it may be connected.
fn leg_is_free(
    page: &Page,
    selection: &HashSet<Uuid>,
    wire: Uuid,
    path: &[Pt],
    vertex: usize,
) -> bool {
    let end = path[vertex];
    let next = if vertex == 0 {
        path[1]
    } else {
        path[path.len() - 2]
    };
    let two_point = path.len() == 2;
    let on_leg = |q: Pt| {
        if q.distance(end) < TOLERANCE || (two_point && q.distance(next) < TOLERANCE) {
            return false;
        }
        Geometry::distance_to_segment(q, end, next) < TOLERANCE
    };
    for part in &page.parts {
        if part.id == wire || selection.contains(&part.id) {
            continue;
        }
        for item in &part.items {
            let joins = match item.kind {
                PrimitiveKind::Pin | PrimitiveKind::NetLabel => {
                    item.points.first().is_some_and(|&q| on_leg(q))
                }
                PrimitiveKind::Wire => {
                    item.points.iter().any(|&q| on_leg(q))
                        || (!two_point && Netlist::is_on(next, &item.points))
                }
                _ => false,
            };
            if joins {
                return false;
            }
        }
    }
    true
}

/// Moving pins and labels that touch a fixed pin or label, sit part-way
/// along a fixed wire, or are at a `held` wire end (one that stays put
/// rather than follow). A wire end that follows is an attached end instead.
fn contacts(page: &Page, selection: &HashSet<Uuid>, held: &[Pt]) -> Vec<Contact> {
    let fixed: Vec<&Primitive> = page
        .parts
        .iter()
        .filter(|part| !selection.contains(&part.id))
        .flat_map(|part| part.items.iter())
        .filter(|item| connects(item.kind) && !item.points.is_empty())
        .collect();
    let wires: Vec<&[Pt]> = page
        .parts
        .iter()
        .filter(|part| !selection.contains(&part.id) && is_lone_wire(part))
        .map(|part| part.items[0].points.as_slice())
        .collect();
    let on_fixed_wire = |q: Pt| {
        held.iter().any(|end| end.distance(q) < TOLERANCE)
            || wires.iter().any(|path| {
                let ends = [path[0], path[path.len() - 1]];
                Netlist::is_on(q, path) && ends.iter().all(|end| end.distance(q) >= TOLERANCE)
            })
    };
    let mut found = Vec::new();
    for part in page.parts.iter().filter(|p| selection.contains(&p.id)) {
        for (index, item) in part.items.iter().enumerate() {
            if !connects(item.kind) || item.points.is_empty() {
                continue;
            }
            let at = item.points[0];
            let other = fixed
                .iter()
                .find(|other| other.points[0].distance(at) < TOLERANCE);
            if other.is_none() && !on_fixed_wire(at) {
                continue;
            }
            // Leave in line with whichever of the two is a pin.
            let pin = match other {
                Some(other) if other.kind == PrimitiveKind::Pin => Some(*other),
                _ if item.kind == PrimitiveKind::Pin => Some(item),
                _ => None,
            };
            let horizontal_first =
                pin.is_none_or(|pin| pin.angle.cos().abs() >= pin.angle.sin().abs());
            found.push(Contact {
                fixed: other.map_or(at, |other| other.points[0]),
                part: part.id,
                item: index,
                horizontal_first,
                wire: None,
            });
        }
    }
    found
}

/// The nearest pin end, net label point or wire corner within `reach` of
/// `p`, ignoring the parts in `excluding`.
pub fn connection_target(page: &Page, p: Pt, reach: f64, excluding: &HashSet<Uuid>) -> Option<Pt> {
    let mut best: Option<(Pt, f64)> = None;
    for part in page.parts.iter().filter(|p| !excluding.contains(&p.id)) {
        for item in &part.items {
            let candidates: &[Pt] = match item.kind {
                PrimitiveKind::Pin | PrimitiveKind::NetLabel => {
                    &item.points[..item.points.len().min(1)]
                }
                PrimitiveKind::Wire | PrimitiveKind::Bus => &item.points,
                _ => &[],
            };
            for &q in candidates {
                let d = q.distance(p);
                if d <= reach && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((q, d));
                }
            }
        }
    }
    best.map(|(q, _)| q)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    /// A part with one pin whose connecting end is at `at`.
    fn pin_part(at: Pt) -> Part {
        Part::new(
            vec![Primitive::new(
                PrimitiveKind::Pin,
                vec![at, at + pt(-5.0, 0.0)],
            )],
            None,
        )
    }

    fn wire_part(points: Vec<Pt>) -> Part {
        Part::new(vec![Primitive::new(PrimitiveKind::Wire, points)], None)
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
    fn a_wire_on_a_moving_pin_stretches_with_it() {
        let part = pin_part(pt(0.0, 0.0));
        let wire = wire_part(vec![pt(0.0, 0.0), pt(30.0, 0.0)]);
        let (part_id, wire_id) = (part.id, wire.id);
        let mut page = page(vec![part, wire]);
        let selection = HashSet::from([part_id]);

        let mut follow = Follow::begin(&mut page, &selection);
        assert_eq!(follow.ends, vec![(wire_id, 0)]);
        follow.move_by(&mut page, &selection, pt(0.0, 10.0), 0.5, RGBA::INK);

        // The end moved with the pin and the wire bent to keep right angles.
        let points = points_of(&page, wire_id);
        assert_eq!(points[0], pt(0.0, 10.0));
        assert_eq!(points.last(), Some(&pt(30.0, 0.0)));
        for leg in points.windows(2) {
            let d = leg[1] - leg[0];
            assert!(d.x.abs() < 1e-9 || d.y.abs() < 1e-9, "{points:?}");
        }
    }

    #[test]
    fn unconnected_wires_stay_put() {
        let part = pin_part(pt(0.0, 0.0));
        let wire = wire_part(vec![pt(50.0, 0.0), pt(80.0, 0.0)]);
        let (part_id, wire_id) = (part.id, wire.id);
        let mut page = page(vec![part, wire]);
        let selection = HashSet::from([part_id]);
        let mut follow = Follow::begin(&mut page, &selection);
        follow.move_by(&mut page, &selection, pt(10.0, 0.0), 0.5, RGBA::INK);
        assert!(follow.ends.is_empty());
        assert_eq!(
            points_of(&page, wire_id),
            vec![pt(50.0, 0.0), pt(80.0, 0.0)]
        );
    }

    #[test]
    fn pulling_touching_pins_apart_lays_a_wire() {
        let fixed = pin_part(pt(0.0, 0.0));
        let moving = pin_part(pt(0.0, 0.0));
        let moving_id = moving.id;
        let mut page = page(vec![fixed, moving]);
        let selection = HashSet::from([moving_id]);

        let mut follow = Follow::begin(&mut page, &selection);
        assert_eq!(follow.contacts.len(), 1);
        follow.move_by(&mut page, &selection, pt(20.0, 10.0), 0.5, RGBA::INK);
        let wire = follow.contacts[0].wire.expect("a wire was laid");
        let points = points_of(&page, wire);
        assert_eq!(points.first(), Some(&pt(0.0, 0.0)));
        assert_eq!(points.last(), Some(&pt(20.0, 10.0)));

        // Moving on re-lays the same wire rather than adding another.
        let count = page.parts.len();
        follow.move_by(&mut page, &selection, pt(10.0, 0.0), 0.5, RGBA::INK);
        assert_eq!(page.parts.len(), count);
        assert_eq!(points_of(&page, wire).last(), Some(&pt(30.0, 10.0)));
    }

    #[test]
    fn a_pin_part_way_along_a_wire_gets_a_new_wire_when_moved() {
        let wire = wire_part(vec![pt(-20.0, 0.0), pt(20.0, 0.0)]);
        let part = pin_part(pt(0.0, 0.0));
        let (wire_id, part_id) = (wire.id, part.id);
        let mut page = page(vec![wire, part]);
        let selection = HashSet::from([part_id]);

        let mut follow = Follow::begin(&mut page, &selection);
        assert!(follow.ends.is_empty());
        assert_eq!(follow.contacts.len(), 1);
        follow.move_by(&mut page, &selection, pt(0.0, 20.0), 0.5, RGBA::INK);

        // The original wire stays, and a new one runs from the T to the pin.
        assert_eq!(
            points_of(&page, wire_id),
            vec![pt(-20.0, 0.0), pt(20.0, 0.0)]
        );
        let new_wire = follow.contacts[0].wire.expect("a wire was laid");
        let points = points_of(&page, new_wire);
        assert_eq!(points.first(), Some(&pt(0.0, 0.0)));
        assert_eq!(points.last(), Some(&pt(0.0, 20.0)));
    }

    #[test]
    fn a_bus_that_others_tap_into_stays_put_and_gets_a_new_wire() {
        // A bus runs up from the moving pin; two other pins tap into it.
        let bus = wire_part(vec![pt(0.0, 0.0), pt(0.0, 40.0), pt(-30.0, 40.0)]);
        let tap_a = pin_part(pt(0.0, 10.0));
        let tap_b = pin_part(pt(0.0, 20.0));
        let moving = pin_part(pt(0.0, 0.0));
        let (bus_id, moving_id) = (bus.id, moving.id);
        let mut page = page(vec![bus, tap_a, tap_b, moving]);
        let selection = HashSet::from([moving_id]);

        let mut follow = Follow::begin(&mut page, &selection);
        assert!(follow.ends.is_empty());
        assert_eq!(follow.contacts.len(), 1);
        follow.move_by(&mut page, &selection, pt(20.0, -10.0), 0.5, RGBA::INK);

        assert_eq!(
            points_of(&page, bus_id),
            vec![pt(0.0, 0.0), pt(0.0, 40.0), pt(-30.0, 40.0)]
        );
        let new_wire = follow.contacts[0].wire.expect("a wire was laid");
        let points = points_of(&page, new_wire);
        assert_eq!(points.first(), Some(&pt(0.0, 0.0)));
        assert_eq!(points.last(), Some(&pt(20.0, -10.0)));
        for leg in points.windows(2) {
            let d = leg[1] - leg[0];
            assert!(d.x.abs() < 1e-9 || d.y.abs() < 1e-9, "{points:?}");
        }
    }

    #[test]
    fn a_wire_whose_corner_joins_another_wire_stays_put() {
        let wire = wire_part(vec![pt(0.0, 0.0), pt(0.0, 20.0), pt(30.0, 20.0)]);
        let other = wire_part(vec![pt(-10.0, 20.0), pt(10.0, 20.0)]);
        let moving = pin_part(pt(0.0, 0.0));
        let moving_id = moving.id;
        let mut page = page(vec![wire, other, moving]);
        let follow = Follow::begin(&mut page, &HashSet::from([moving_id]));
        assert!(follow.ends.is_empty());
        assert_eq!(follow.contacts.len(), 1);
    }

    #[test]
    fn a_pin_dropped_just_short_snaps_on() {
        let target = wire_part(vec![pt(100.0, 0.0), pt(100.0, 50.0)]);
        let part = pin_part(pt(0.0, 0.0));
        let part_id = part.id;
        let mut page = page(vec![target, part]);
        let selection = HashSet::from([part_id]);
        let mut follow = Follow::begin(&mut page, &selection);
        follow.move_by(&mut page, &selection, pt(99.0, 0.5), 0.5, RGBA::INK);
        follow.finish(&mut page, &selection, 2.0, 0.5, RGBA::INK);
        let pin = page.parts.iter().find(|p| p.id == part_id).unwrap().items[0].points[0];
        assert!(pin.distance(pt(100.0, 0.0)) < 1e-9, "{pin:?}");
    }

    #[test]
    fn finishing_tidies_the_bent_wire() {
        let part = pin_part(pt(0.0, 0.0));
        let wire = wire_part(vec![pt(0.0, 0.0), pt(30.0, 0.0)]);
        let (part_id, wire_id) = (part.id, wire.id);
        let mut page = page(vec![part, wire]);
        let selection = HashSet::from([part_id]);
        let mut follow = Follow::begin(&mut page, &selection);
        // Moving along the wire leaves it straight, so the extra corners go.
        follow.move_by(&mut page, &selection, pt(-10.0, 0.0), 0.5, RGBA::INK);
        follow.finish(&mut page, &selection, 0.0, 0.5, RGBA::INK);
        assert_eq!(
            points_of(&page, wire_id),
            vec![pt(-10.0, 0.0), pt(30.0, 0.0)]
        );
    }

    #[test]
    fn connection_targets_ignore_excluded_parts() {
        let a = pin_part(pt(0.0, 0.0));
        let a_id = a.id;
        let page = page(vec![a]);
        assert_eq!(
            connection_target(&page, pt(1.0, 0.0), 2.0, &HashSet::new()),
            Some(pt(0.0, 0.0))
        );
        assert_eq!(
            connection_target(&page, pt(1.0, 0.0), 2.0, &HashSet::from([a_id])),
            None
        );
        assert_eq!(
            connection_target(&page, pt(5.0, 0.0), 2.0, &HashSet::new()),
            None
        );
    }
}
