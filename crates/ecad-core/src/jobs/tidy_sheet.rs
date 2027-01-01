//! Tools ▸ Tidy Sheet: a plan for tidying a sheet, previewed before
//! anything changes, then applied as one undo.
//!
//! - **Straighten wires:** a wire joined only at its two ends is laid again
//!   ([`crate::wire_route`]) where that takes fewer corners.
//! - **Supply symbols:** ground symbols point down and power symbols up.
//! - **On the grid:** a part whose pins are off the grid moves onto it,
//!   its wiring following as when dragged.
//! - **Labels:** a part's labels that run into wires or other drawing move
//!   clear ([`crate::label_place`]).

use std::collections::HashSet;

use uuid::Uuid;

use crate::follow::Follow;
use crate::geometry::{Geometry, Pt};
use crate::model::{NetStyle, Page, Part, PrimitiveKind, RGBA};
use crate::netlist::{Netlist, TOLERANCE};
use crate::GRID_PITCH;

/// Which tidyings to make.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Which {
    pub wires: bool,
    pub supplies: bool,
    pub grid: bool,
    pub labels: bool,
}

impl Default for Which {
    fn default() -> Self {
        Self {
            wires: true,
            supplies: true,
            grid: true,
            labels: true,
        }
    }
}

/// What tidying the sheet would change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Wires laid again, by part, with their new corners.
    pub wires: Vec<(Uuid, Vec<Pt>)>,
    /// How many corners straightening takes out.
    pub corners_saved: usize,
    /// Supply symbols turned: (part, item, new angle).
    pub supplies: Vec<(Uuid, usize, f64)>,
    /// Parts moved onto the grid, by how far.
    pub grid: Vec<(Uuid, Pt)>,
    /// Parts whose labels move clear of what's in their way.
    pub labels: Vec<Uuid>,
}

/// What tidying `page` would change.
pub fn plan(page: &Page) -> Plan {
    let mut plan = Plan::default();
    for part in &page.parts {
        if let Some(points) = lone_wire(part) {
            let corners = points.len().saturating_sub(2);
            if corners == 0 || touched_between(page, part.id, points) {
                continue;
            }
            let (from, to) = (points[0], points[points.len() - 1]);
            if let Some(way) = crate::wire_route::lay(page, from, to, &[part.id]) {
                let fewer = way.len().saturating_sub(2);
                if fewer < corners {
                    plan.corners_saved += corners - fewer;
                    plan.wires.push((part.id, way));
                }
            }
        }
        for (i, item) in part.items.iter().enumerate() {
            if item.kind != PrimitiveKind::NetLabel {
                continue;
            }
            if let Some(want) = item.net_style.and_then(supply_angle) {
                let off = Geometry::normalize(item.angle - want);
                if off.min(Geometry::TWO_PI - off) > 1e-6 {
                    plan.supplies.push((part.id, i, want));
                }
            }
        }
        if let Some(off) = off_grid(part) {
            plan.grid.push((part.id, off));
        }
        if crate::label_place::crowded(page, part.id) {
            plan.labels.push(part.id);
        }
    }
    plan
}

/// Make the tidyings `which` from `plan` on `page`. Wires drawn by
/// following parts take `width` and `color`. Returns whether anything
/// changed.
pub fn apply(page: &mut Page, plan: &Plan, which: Which, width: f64, color: RGBA) -> bool {
    let mut changed = false;
    if which.wires {
        for (id, way) in &plan.wires {
            if let Some(part) = page.parts.iter_mut().find(|p| p.id == *id) {
                part.items[0].points = way.clone();
                changed = true;
            }
        }
    }
    if which.supplies {
        for (id, item, angle) in &plan.supplies {
            if let Some(label) = page
                .parts
                .iter_mut()
                .find(|p| p.id == *id)
                .and_then(|p| p.items.get_mut(*item))
            {
                label.angle = *angle;
                changed = true;
            }
        }
    }
    if which.grid {
        // Each part with its own wiring following, as when dragged.
        for (id, off) in &plan.grid {
            let one: HashSet<Uuid> = HashSet::from([*id]);
            let mut follow = Follow::begin(page, &one);
            follow.move_by(page, &one, *off, width, color);
            follow.finish(page, &one, 0.0, width, color);
            changed = true;
        }
    }
    if which.labels {
        // After the moves, so the labels go clear of where things are now.
        for id in &plan.labels {
            changed |= crate::label_place::tidy(page, *id);
        }
    }
    if changed {
        let _ = page.tidy_wires();
    }
    changed
}

/// Which way a supply symbol of `style` should point: ground down (no
/// turn), power up (a half turn).
fn supply_angle(style: NetStyle) -> Option<f64> {
    match style {
        NetStyle::Ground | NetStyle::SignalGround | NetStyle::Chassis => Some(0.0),
        NetStyle::PowerBar | NetStyle::PowerArrow => Some(std::f64::consts::PI),
        _ => None,
    }
}

/// The corners of `part`, if it's a lone wire.
fn lone_wire(part: &Part) -> Option<&[Pt]> {
    (part.items.len() == 1
        && part.items[0].kind == PrimitiveKind::Wire
        && part.items[0].points.len() >= 2)
        .then_some(part.items[0].points.as_slice())
}

/// Whether a pin, label or other wire touches wire `id` anywhere but its
/// ends: straightening it would cut that off.
fn touched_between(page: &Page, id: Uuid, points: &[Pt]) -> bool {
    let (first, last) = (points[0], points[points.len() - 1]);
    let between = |q: Pt| {
        q.distance(first) > TOLERANCE && q.distance(last) > TOLERANCE && Netlist::is_on(q, points)
    };
    page.parts
        .iter()
        .filter(|p| p.id != id)
        .flat_map(|p| p.items.iter())
        .any(|item| match item.kind {
            PrimitiveKind::Pin | PrimitiveKind::NetLabel => {
                item.points.first().is_some_and(|&q| between(q))
            }
            PrimitiveKind::Wire => {
                item.points.iter().any(|&q| between(q))
                    || points.iter().any(|&q| {
                        q.distance(first) > TOLERANCE
                            && q.distance(last) > TOLERANCE
                            && Netlist::is_on(q, &item.points)
                    })
            }
            _ => false,
        })
}

/// How far `part` must move to put its first pin on the grid, if it's off.
fn off_grid(part: &Part) -> Option<Pt> {
    let pin = part
        .items
        .iter()
        .find(|item| item.kind == PrimitiveKind::Pin)?;
    let at = *pin.points.first()?;
    let off = at.snapped(GRID_PITCH) - at;
    (off.length() > TOLERANCE).then_some(off)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Primitive;

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    fn page(parts: Vec<Part>) -> Page {
        Page {
            name: "1".into(),
            parts,
            ..Page::default()
        }
    }

    fn wire(points: Vec<Pt>) -> Part {
        Part::new(vec![Primitive::new(PrimitiveKind::Wire, points)], None)
    }

    /// A one-pin part whose pin ends at `end`, its line running right.
    fn pinned(end: Pt) -> Part {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![end]);
        pin.radius = 20.0;
        Part::new(vec![pin], None)
    }

    #[test]
    fn a_wire_with_needless_corners_is_straightened() {
        // A dog-leg between two points level with each other.
        let w = wire(vec![
            pt(0.0, 0.0),
            pt(0.0, 30.0),
            pt(50.0, 30.0),
            pt(50.0, 0.0),
        ]);
        let id = w.id;
        let mut p = page(vec![w]);
        let tidy = plan(&p);
        assert_eq!(tidy.corners_saved, 2);
        assert!(apply(&mut p, &tidy, Which::default(), 0.5, RGBA::INK));
        let points = &p.parts.iter().find(|x| x.id == id).unwrap().items[0].points;
        assert_eq!(points, &vec![pt(0.0, 0.0), pt(50.0, 0.0)]);
    }

    #[test]
    fn a_wire_joined_along_its_length_is_left_alone() {
        let w = wire(vec![
            pt(0.0, 0.0),
            pt(0.0, 30.0),
            pt(50.0, 30.0),
            pt(50.0, 0.0),
        ]);
        // Another wire tees into its top run.
        let tee = wire(vec![pt(20.0, 30.0), pt(20.0, 60.0)]);
        let tidy = plan(&page(vec![w, tee]));
        assert!(tidy.wires.is_empty());
    }

    #[test]
    fn supply_symbols_point_the_right_way() {
        let mut ground = Primitive::new(PrimitiveKind::NetLabel, vec![pt(0.0, 0.0)]);
        ground.net_style = Some(NetStyle::Ground);
        ground.angle = std::f64::consts::PI;
        let mut power = Primitive::new(PrimitiveKind::NetLabel, vec![pt(50.0, 0.0)]);
        power.net_style = Some(NetStyle::PowerBar);
        power.angle = 0.0;
        let mut plain = Primitive::new(PrimitiveKind::NetLabel, vec![pt(90.0, 0.0)]);
        plain.angle = 1.0;
        let mut p = page(vec![
            Part::new(vec![ground], None),
            Part::new(vec![power], None),
            Part::new(vec![plain], None),
        ]);
        let tidy = plan(&p);
        assert_eq!(tidy.supplies.len(), 2);
        apply(&mut p, &tidy, Which::default(), 0.5, RGBA::INK);
        assert_eq!(p.parts[0].items[0].angle, 0.0);
        assert_eq!(p.parts[1].items[0].angle, std::f64::consts::PI);
        assert_eq!(p.parts[2].items[0].angle, 1.0);
    }

    #[test]
    fn a_part_off_the_grid_moves_on_and_its_wire_follows() {
        let part = pinned(pt(3.0, 0.0));
        let id = part.id;
        let w = wire(vec![pt(3.0, 0.0), pt(-50.0, 0.0)]);
        let mut p = page(vec![part, w]);
        let tidy = plan(&p);
        assert_eq!(tidy.grid, vec![(id, pt(-3.0, 0.0))]);
        let only = Which {
            wires: false,
            supplies: false,
            grid: true,
            labels: false,
        };
        assert!(apply(&mut p, &tidy, only, 0.5, RGBA::INK));
        let pin = p.parts.iter().find(|x| x.id == id).unwrap().items[0].points[0];
        assert_eq!(pin, pt(0.0, 0.0));
        // The wire still reaches the pin.
        let joined = p
            .parts
            .iter()
            .filter(|x| x.items[0].kind == PrimitiveKind::Wire)
            .any(|x| x.items[0].points.iter().any(|q| q.distance(pin) < 1e-6));
        assert!(joined);
    }

    #[test]
    fn nothing_to_tidy_on_a_tidy_sheet() {
        let p = page(vec![
            wire(vec![pt(0.0, 0.0), pt(50.0, 0.0)]),
            pinned(pt(0.0, 0.0)),
        ]);
        assert_eq!(plan(&p), Plan::default());
    }
}
