//! Keeps wiring clean after edits, by the rules shared with the board's
//! tracks (see `path_tidy`): wires that meet end to end (with nothing else
//! connected there) become one wire, overlapping straight pieces and
//! duplicates join, corners in the middle of straight runs go, and a wire
//! that doubles back or loops loses the part that leads nowhere (unless a
//! pin, net label or other wire meets it).

use std::collections::HashMap;

use uuid::Uuid;

use crate::geometry::Pt;
use crate::model::{Page, PrimitiveKind};
use crate::netlist::{Netlist, TOLERANCE};
use crate::path_tidy::{collinear_union, covers, cut_strays, join_ends, Anchor};

impl Page {
    fn is_wire_part(&self, i: usize) -> bool {
        let p = &self.parts[i];
        p.items.len() == 1 && p.items[0].kind == PrimitiveKind::Wire && p.items[0].points.len() >= 2
    }

    /// True if a pin, net label or wire other than `a` or `b` connects at `p`.
    fn has_other_connection(&self, p: Pt, a: Uuid, b: Uuid) -> bool {
        for part in &self.parts {
            if part.id == a || part.id == b {
                continue;
            }
            for item in &part.items {
                match item.kind {
                    // A wire end on a bus is an entry, not a loose end.
                    PrimitiveKind::Wire | PrimitiveKind::Bus => {
                        if Netlist::is_on(p, &item.points) {
                            return true;
                        }
                    }
                    PrimitiveKind::Pin | PrimitiveKind::NetLabel => {
                        if let Some(q) = item.points.first() {
                            if q.distance(p) < TOLERANCE {
                                return true;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        false
    }

    /// True if a pin, net label or wire other than `id` connects at `p`.
    pub fn is_connected(&self, p: Pt, excluding: Uuid) -> bool {
        self.has_other_connection(p, excluding, excluding)
    }

    /// Slide segment `i` of a wire by `offset`. The neighbouring segments
    /// stretch to follow; a connected end keeps its place with a short leg.
    pub fn dragging_segment(
        points: &[Pt],
        index: usize,
        offset: Pt,
        keep_start: bool,
        keep_end: bool,
    ) -> Vec<Pt> {
        if index + 1 >= points.len() {
            return points.to_vec();
        }
        let a = points[index];
        let b = points[index + 1];
        let d = Self::segment_offset(a, b, offset);
        let mut moved = points.to_vec();
        moved[index] += d;
        moved[index + 1] += d;
        if index + 1 == points.len() - 1 && keep_end {
            moved.push(b);
        }
        if index == 0 && keep_start {
            moved.insert(0, a);
        }
        moved
    }

    /// The part of `offset` a segment from `a` to `b` moves by: across only,
    /// for horizontal and vertical segments.
    pub fn segment_offset(a: Pt, b: Pt, offset: Pt) -> Pt {
        let horizontal = (a.y - b.y).abs() < TOLERANCE;
        let vertical = (a.x - b.x).abs() < TOLERANCE;
        if horizontal && !vertical {
            Pt::new(0.0, offset.y)
        } else if vertical && !horizontal {
            Pt::new(offset.x, 0.0)
        } else {
            offset
        }
    }

    /// Move one end of a wire by `d`, keeping its last leg horizontal or
    /// vertical. A straight two-point wire gets a bend in the middle.
    pub fn moving_end(points: &[Pt], at_start: bool, d: Pt) -> Vec<Pt> {
        let mut p = points.to_vec();
        if p.len() < 2 {
            return p;
        }
        if p.len() == 2 {
            let mid = Pt::new((p[0].x + p[1].x) / 2.0, (p[0].y + p[1].y) / 2.0);
            p = vec![p[0], mid, mid, p[1]];
        }
        let v = if at_start { 0 } else { p.len() - 1 };
        let n = if at_start { 1 } else { p.len() - 2 };
        let horizontal = (p[v].y - p[n].y).abs() < TOLERANCE;
        let vertical = (p[v].x - p[n].x).abs() < TOLERANCE;
        p[v] += d;
        if horizontal && !vertical {
            p[n].y += d.y;
        } else if vertical && !horizontal {
            p[n].x += d.x;
        }
        p
    }

    /// Tidy every wire on the page. Returns which wire each removed wire was
    /// merged into, so a selection can follow it.
    pub fn tidy_wires(&mut self) -> HashMap<Uuid, Uuid> {
        let mut merged_into: HashMap<Uuid, Uuid> = HashMap::new();
        // Each wire on its own: straight runs, and loops or pieces doubling
        // back that lead nowhere.
        for i in 0..self.parts.len() {
            if self.is_wire_part(i) {
                let anchors = self.wire_anchors(i);
                let tidied = cut_strays(&self.parts[i].items[0].points, &anchors);
                if tidied.len() >= 2 {
                    self.parts[i].items[0].points = tidied;
                }
            }
        }

        let mut changed = true;
        while changed {
            changed = false;
            let wires: Vec<usize> = (0..self.parts.len())
                .filter(|&i| self.is_wire_part(i))
                .collect();
            'search: for &a in &wires {
                for &b in &wires {
                    if b == a {
                        continue;
                    }
                    let pa = self.parts[a].items[0].points.clone();
                    let pb = self.parts[b].items[0].points.clone();
                    let id_a = self.parts[a].id;
                    let id_b = self.parts[b].id;

                    let joined: Option<Vec<Pt>> = if covers(&pa, &pb) {
                        Some(pa.clone()) // b is a duplicate or part of a
                    } else if let Some(union) = collinear_union(&pa, &pb) {
                        Some(union) // overlapping straight pieces
                    } else {
                        self.join_wire_ends(&pa, &pb, id_a, id_b) // end to end
                    };
                    let Some(points) = joined else { continue };

                    self.parts[a].items[0].points = points;
                    self.parts[a].items[0].simplify_wire();
                    merged_into.insert(id_b, id_a);
                    self.parts.remove(b);
                    changed = true;
                    break 'search;
                }
            }
        }

        // Follow chains (c merged into b, b into a) to the surviving wire.
        let mut result: HashMap<Uuid, Uuid> = HashMap::new();
        for &id in merged_into.keys() {
            let mut target = id;
            while let Some(next) = merged_into.get(&target) {
                target = *next;
            }
            result.insert(id, target);
        }
        result
    }

    /// Join `a` and `b` where an end of one meets an end of the other, if
    /// nothing else connects at that point.
    fn join_wire_ends(&self, a: &[Pt], b: &[Pt], id_a: Uuid, id_b: Uuid) -> Option<Vec<Pt>> {
        let (meet, joined) = join_ends(a, b)?;
        (!self.has_other_connection(meet, id_a, id_b)).then_some(joined)
    }

    /// What wire `i` connects to besides itself: pins, net labels and the
    /// other wires' corners.
    fn wire_anchors(&self, i: usize) -> Vec<Anchor> {
        let mut anchors = Vec::new();
        for (j, part) in self.parts.iter().enumerate() {
            for item in &part.items {
                match item.kind {
                    PrimitiveKind::Wire if j != i => anchors.push(Anchor::path(&item.points, 0.0)),
                    PrimitiveKind::Bus => anchors.push(Anchor::path(&item.points, 0.0)),
                    PrimitiveKind::Pin | PrimitiveKind::NetLabel => {
                        anchors.extend(item.points.first().map(|&p| Anchor::point(p)));
                    }
                    _ => {}
                }
            }
        }
        anchors
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Part, Primitive};

    fn wire(points: Vec<Pt>) -> Part {
        Part::new(vec![Primitive::new(PrimitiveKind::Wire, points)], None)
    }

    #[test]
    fn wires_end_to_end_merge() {
        let mut page = Page {
            name: "1".into(),
            parts: vec![
                wire(vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)]),
                wire(vec![Pt::new(50.0, 0.0), Pt::new(100.0, 0.0)]),
            ],
            board: None,
            ..Page::default()
        };
        let _ = page.tidy_wires();
        assert_eq!(page.parts.len(), 1);
        assert_eq!(
            page.parts[0].items[0].points,
            vec![Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)]
        );
    }
}
