//! Pins left open on purpose. A pin marked not connected has a ✕ on its free
//! end, and the design check doesn't report it as unconnected (it warns if
//! the pin is wired after all).

use uuid::Uuid;

use crate::geometry::Pt;
use crate::model::{Page, Primitive, PrimitiveKind};

/// Half the width of the ✕, in millimetres.
pub const HALF: f64 = 1.5;

/// The two strokes of the ✕ on `pin`'s free end, if it is marked.
pub fn marker(pin: &Primitive) -> Option<[(Pt, Pt); 2]> {
    if pin.kind != PrimitiveKind::Pin || pin.no_connect != Some(true) {
        return None;
    }
    let c = *pin.points.first()?;
    Some([
        (c + Pt::new(-HALF, -HALF), c + Pt::new(HALF, HALF)),
        (c + Pt::new(-HALF, HALF), c + Pt::new(HALF, -HALF)),
    ])
}

/// The pin on `page` whose free end is nearest `p`, within `reach`, as
/// (part, item).
pub fn pin_end_at(page: &Page, p: Pt, reach: f64) -> Option<(Uuid, usize)> {
    page.parts
        .iter()
        .flat_map(|part| {
            part.items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.kind == PrimitiveKind::Pin && !item.is_hidden())
                .filter_map(move |(i, item)| {
                    let d = item.points.first()?.distance(p);
                    (d <= reach).then_some((d, part.id, i))
                })
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, part, item)| (part, item))
}

/// Mark pin `item` of part `part` not connected, or clear the mark if it has
/// one. Returns whether there was such a pin.
pub fn toggle(page: &mut Page, part: Uuid, item: usize) -> bool {
    let Some(pin) = page
        .parts
        .iter_mut()
        .find(|p| p.id == part)
        .and_then(|p| p.items.get_mut(item))
        .filter(|pin| pin.kind == PrimitiveKind::Pin)
    else {
        return false;
    };
    pin.no_connect = if pin.no_connect == Some(true) {
        None
    } else {
        Some(true)
    };
    true
}

/// Carry the marks on `old`'s pins over to the pins of `new` with the same
/// numbers, for a part redrawn from its library definition.
pub fn keep_marks(old: &[Primitive], new: &mut [Primitive]) {
    let open: Vec<i32> = old
        .iter()
        .filter(|item| marker(item).is_some())
        .map(|item| item.number)
        .collect();
    for item in new {
        if item.kind == PrimitiveKind::Pin && open.contains(&item.number) {
            item.no_connect = Some(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Part;

    fn page() -> (Page, Uuid) {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(10.0, 20.0)]);
        pin.radius = 10.0;
        let line = Primitive::new(
            PrimitiveKind::Line,
            vec![Pt::new(10.0, 20.0), Pt::new(30.0, 20.0)],
        );
        let part = Part::new(vec![line, pin], None);
        let id = part.id;
        (
            Page {
                parts: vec![part],
                ..Page::new("Sheet 1")
            },
            id,
        )
    }

    #[test]
    fn a_click_by_a_pin_end_finds_that_pin() {
        let (page, id) = page();
        assert_eq!(pin_end_at(&page, Pt::new(11.0, 21.0), 2.0), Some((id, 1)));
        // Its far end (into the part) and other drawing don't count.
        assert_eq!(pin_end_at(&page, Pt::new(20.0, 20.0), 2.0), None);
    }

    #[test]
    fn marking_twice_clears_the_mark_and_only_pins_are_marked() {
        let (mut page, id) = page();
        assert!(marker(&page.parts[0].items[1]).is_none());
        assert!(toggle(&mut page, id, 1));
        let strokes = marker(&page.parts[0].items[1]).unwrap();
        assert_eq!(strokes[0], (Pt::new(8.5, 18.5), Pt::new(11.5, 21.5)));
        assert!(toggle(&mut page, id, 1));
        assert_eq!(page.parts[0].items[1].no_connect, None);
        assert!(!toggle(&mut page, id, 0));
        assert!(!toggle(&mut page, Uuid::new_v4(), 1));
    }

    #[test]
    fn a_redrawn_part_keeps_its_marks_by_pin_number() {
        let pin = |number| {
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(0.0, 0.0)]);
            pin.number = number;
            pin
        };
        let mut old = vec![pin(1), pin(2)];
        old[1].no_connect = Some(true);
        let mut new = vec![pin(2), pin(3)];
        keep_marks(&old, &mut new);
        assert_eq!(new[0].no_connect, Some(true));
        assert_eq!(new[1].no_connect, None);
    }
}
