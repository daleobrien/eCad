//! What a picked PCB pad, or a schematic wire, net label or pin, connects
//! to, to light it up on the board and the schematic: the net (its wires,
//! labels and pins), the board's pads on it, and the tracks and vias joined
//! to them.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board::Board;
use crate::board_copper::BoardCopper;
use crate::footprint::Footprint;
use crate::model::{Drawing, Part, PrimitiveKind};
use crate::netlist::{ItemRef, Netlist};

/// A pad: its placement's id and its index in the placement's footprint.
pub type PadRef = (Uuid, usize);

/// Everything connected to one pad.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetHighlight {
    /// The net's index in the drawing's [`Netlist`], when the pin is wired.
    pub net: Option<usize>,
    /// The net's name, or the pin's name for a pin on no net.
    pub name: String,
    /// On the schematic: the net's wires, labels and pins (just the pin, if
    /// it's on no net).
    pub items: HashSet<ItemRef>,
    /// On the board: every pad on the net, the selected one included.
    pub pads: HashSet<PadRef>,
    /// Tracks and vias joined by copper to those pads.
    pub copper: HashSet<Uuid>,
}

impl NetHighlight {
    /// What `pad` connects to. `None` if there's no such pad. A mechanical
    /// pad (number 0) connects to nothing but itself.
    pub fn of_pad(
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
        pad: PadRef,
    ) -> Option<NetHighlight> {
        let board = board_of(drawing)?;
        let placement = board.placements.iter().find(|p| p.id == pad.0)?;
        let number = footprints
            .get(&placement.footprint)?
            .pads
            .get(pad.1)?
            .number;
        if number == 0 {
            return Some(NetHighlight {
                pads: HashSet::from([pad]),
                ..NetHighlight::default()
            });
        }
        let parts = parts_of(drawing);
        let group = placement
            .group
            .or_else(|| {
                parts
                    .get(&placement.part)
                    .map(|part| crate::units::group_id(part))
            })
            .unwrap_or(placement.part);
        // The pin may be on any unit of the physical part.
        let pin = parts
            .values()
            .filter(|part| crate::units::group_id(part) == group)
            .find_map(|part| {
                part.items
                    .iter()
                    .position(|i| i.kind == PrimitiveKind::Pin && i.number == number)
                    .map(|item| ItemRef {
                        part: part.id,
                        item,
                    })
            });
        let mut found = light(drawing, footprints, &parts, pin, Some((group, number)));
        found.pads.insert(pad);
        Some(found)
    }

    /// What a schematic wire, net label or pin connects to. `None` for
    /// anything else.
    pub fn of_item(
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
        item: ItemRef,
    ) -> Option<NetHighlight> {
        let parts = parts_of(drawing);
        let kind = parts.get(&item.part)?.items.get(item.item)?.kind;
        if !matches!(
            kind,
            PrimitiveKind::Wire | PrimitiveKind::NetLabel | PrimitiveKind::Pin
        ) {
            return None;
        }
        Some(light(drawing, footprints, &parts, Some(item), None))
    }
}

/// The drawing's board, if it has one.
fn board_of(drawing: &Drawing) -> Option<&Board> {
    drawing
        .board_page_index()
        .and_then(|i| drawing.pages[i].board.as_ref())
}

/// Every part on every page, by id.
fn parts_of(drawing: &Drawing) -> HashMap<Uuid, &Part> {
    drawing
        .pages
        .iter()
        .flat_map(|page| page.parts.iter())
        .map(|part| (part.id, part))
        .collect()
}

/// Everything joined to `start`'s net (or to `start` alone, for a pin on
/// no net), plus the board's pads for `also` (a part's pin number).
fn light(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    parts: &HashMap<Uuid, &Part>,
    start: Option<ItemRef>,
    also: Option<(Uuid, i32)>,
) -> NetHighlight {
    let mut found = NetHighlight::default();
    if let Some(start) = start {
        let netlist = Netlist::new(drawing);
        found.net = netlist.net_of.get(&start).copied();
        match found.net.and_then(|n| netlist.nets.get(n)) {
            Some(net) => {
                found.name = net.name.clone();
                found
                    .items
                    .extend(net.wires.iter().chain(&net.labels).chain(&net.pins));
            }
            None => {
                found.name = parts[&start.part].items[start.item].text.clone();
                found.items.insert(start);
            }
        }
    }

    // The pins lit up, as (physical part, pin number), and the pads that match.
    let mut pins: HashSet<(Uuid, i32)> = found
        .items
        .iter()
        .filter_map(|r| {
            let part = parts.get(&r.part)?;
            let item = part.items.get(r.item)?;
            (item.kind == PrimitiveKind::Pin).then_some((crate::units::group_id(part), item.number))
        })
        .collect();
    pins.extend(also);
    if let Some(board) = board_of(drawing) {
        found
            .pads
            .extend(pads_on(drawing, board, footprints, &pins));
        found.copper = joined_copper(drawing, footprints, board, &found.pads, &pins);
    }
    found
}

/// Every pad whose (physical part, number) is in `pins`.
fn pads_on(
    drawing: &Drawing,
    board: &Board,
    footprints: &HashMap<String, Footprint>,
    pins: &HashSet<(Uuid, i32)>,
) -> Vec<PadRef> {
    let parts = parts_of(drawing);
    board
        .placements
        .iter()
        .filter_map(|p| Some((p, footprints.get(&p.footprint)?)))
        .flat_map(|(p, footprint)| {
            let group = p
                .group
                .or_else(|| parts.get(&p.part).map(|part| crate::units::group_id(part)))
                .unwrap_or(p.part);
            footprint
                .pads
                .iter()
                .enumerate()
                .filter(move |(_, pad)| pad.number != 0 && pins.contains(&(group, pad.number)))
                .map(move |(i, _)| (p.id, i))
        })
        .collect()
}

/// The tracks and vias in the same copper as any of `pads`.
fn joined_copper(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    board: &Board,
    pads: &HashSet<PadRef>,
    pins: &HashSet<(Uuid, i32)>,
) -> HashSet<Uuid> {
    let copper = BoardCopper::new(drawing, footprints);
    let lit: HashSet<Uuid> = pads.iter().map(|(placement, _)| *placement).collect();
    let part_of: HashMap<Uuid, Uuid> = board
        .placements
        .iter()
        .map(|p| {
            let group = p
                .group
                .or_else(|| {
                    drawing
                        .pages
                        .iter()
                        .flat_map(|page| page.parts.iter())
                        .find(|part| part.id == p.part)
                        .map(crate::units::group_id)
                })
                .unwrap_or(p.part);
            (p.id, group)
        })
        .collect();
    let groups: HashSet<usize> = copper
        .pads
        .iter()
        .enumerate()
        .filter(|(_, site)| {
            lit.contains(&site.placement)
                && part_of
                    .get(&site.placement)
                    .is_some_and(|part| pins.contains(&(*part, site.number)))
        })
        .filter_map(|(i, _)| copper.group.get(i).copied())
        .collect();
    let tracks = copper.tracks.iter().enumerate().filter_map(|(i, t)| {
        let group = copper.group.get(copper.pads.len() + i)?;
        groups.contains(group).then_some(t.id)
    });
    let vias = copper.vias.iter().enumerate().filter_map(|(i, v)| {
        let group = copper
            .group
            .get(copper.pads.len() + copper.tracks.len() + i)?;
        groups.contains(group).then_some(v.id)
    });
    tracks.chain(vias).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{BoardPlacement, CopperLayer, Track};
    use crate::footprint::Pad;
    use crate::geometry::Pt;
    use crate::model::{Page, PartInfo, Primitive, Size};

    fn pin(number: i32, at: Pt) -> Primitive {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
        pin.number = number;
        pin.radius = 10.0;
        pin
    }

    fn part(prefix: &str, pins: Vec<Primitive>) -> Part {
        let info = PartInfo {
            prefix: prefix.into(),
            index: Some(1),
            footprint: "R".into(),
            ..PartInfo::default()
        };
        Part::new(pins, Some(info))
    }

    fn placement(part: &Part, x: f64) -> BoardPlacement {
        BoardPlacement {
            id: Uuid::new_v4(),
            part: part.id,
            footprint: "R".into(),
            offset: Pt::new(x, 10.0),
            rotation: 0.0,
            side: None,
            ..BoardPlacement::default()
        }
    }

    /// R1 pin 1 wired to C1 pin 1 on the schematic; R1 pin 2 open. On the
    /// board, a track from R1's pad 1 to C1's pad 1.
    fn drawing() -> (Drawing, HashMap<String, Footprint>, [Uuid; 2], Uuid, Uuid) {
        let r1 = part(
            "R",
            vec![pin(1, Pt::new(0.0, 0.0)), pin(2, Pt::new(0.0, 20.0))],
        );
        let c1 = part("C", vec![pin(1, Pt::new(50.0, 0.0))]);
        let wire = Part::new(
            vec![Primitive::new(
                PrimitiveKind::Wire,
                vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)],
            )],
            None,
        );
        let wire_id = wire.id;
        let (pr, pc) = (placement(&r1, 10.0), placement(&c1, 30.0));
        let ids = [pr.id, pc.id];
        let track = Track::new(
            CopperLayer::Top,
            0.25,
            vec![Pt::new(9.0, 10.0), Pt::new(29.0, 10.0)],
        );
        let track_id = track.id;
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = vec![r1, c1, wire];
        drawing.pages.push(Page {
            board: Some(Board {
                placements: vec![pr, pc],
                tracks: vec![track],
                ..Board::default()
            }),
            ..Page::new("Board")
        });
        let pad = |number, at| Pad {
            number,
            center: at,
            size: Size::new(1.0, 1.0),
            ..Pad::default()
        };
        let footprint = Footprint {
            name: "R".into(),
            // Pad 2 sits clear of the track.
            pads: vec![pad(1, Pt::new(-1.0, 0.0)), pad(2, Pt::new(0.0, 3.0))],
            ..Footprint::default()
        };
        let footprints = HashMap::from([("R".to_string(), footprint)]);
        (drawing, footprints, ids, wire_id, track_id)
    }

    #[test]
    fn a_wired_pad_lights_its_net_its_pads_and_their_copper() {
        let (drawing, footprints, [r1, c1], wire, track) = drawing();
        let lit = NetHighlight::of_pad(&drawing, &footprints, (r1, 0)).unwrap();
        assert!(lit.net.is_some());
        // Both pads on the net, but not R1's other pad.
        assert_eq!(lit.pads, HashSet::from([(r1, 0), (c1, 0)]));
        // The wire and both pins on the schematic.
        assert!(lit.items.iter().any(|r| r.part == wire));
        assert_eq!(lit.items.len(), 3, "{:?}", lit.items);
        // The track between them.
        assert_eq!(lit.copper, HashSet::from([track]));
    }

    #[test]
    fn an_open_pad_lights_just_its_pin_and_itself() {
        let (drawing, footprints, [r1, _], _, _) = drawing();
        let lit = NetHighlight::of_pad(&drawing, &footprints, (r1, 1)).unwrap();
        assert_eq!(lit.net, None);
        assert_eq!(lit.pads, HashSet::from([(r1, 1)]));
        assert_eq!(lit.items.len(), 1);
        assert!(lit.copper.is_empty());
        assert_eq!(NetHighlight::of_pad(&drawing, &footprints, (r1, 9)), None);
    }

    #[test]
    fn a_pad_finds_its_pin_on_another_unit() {
        let group = Uuid::new_v4();
        let mut a = part("U", vec![pin(1, Pt::new(0.0, 0.0))]);
        a.unit = Some(crate::model::Unit {
            group,
            number: 1,
            count: 2,
            name: String::new(),
        });
        let mut b = part("U", vec![pin(2, Pt::new(50.0, 0.0))]);
        b.unit = Some(crate::model::Unit {
            group,
            number: 2,
            count: 2,
            name: String::new(),
        });
        let mut placed = placement(&a, 10.0);
        placed.group = Some(group);
        let placement_id = placed.id;
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = vec![a, b.clone()];
        drawing.pages.push(Page {
            board: Some(Board {
                placements: vec![placed],
                ..Board::default()
            }),
            ..Page::new("Board")
        });
        let pad = |number, at| Pad {
            number,
            center: at,
            size: Size::new(1.0, 1.0),
            ..Pad::default()
        };
        let footprint = Footprint {
            name: "R".into(),
            pads: vec![pad(1, Pt::new(-1.0, 0.0)), pad(2, Pt::new(0.0, 3.0))],
            ..Footprint::default()
        };
        let footprints = HashMap::from([("R".to_string(), footprint)]);
        let lit = NetHighlight::of_pad(&drawing, &footprints, (placement_id, 1)).unwrap();
        assert!(lit.items.iter().any(|item| item.part == b.id));
        assert!(lit.pads.contains(&(placement_id, 1)));
    }

    #[test]
    fn a_wire_lights_the_same_net_as_its_pads() {
        let (drawing, footprints, [r1, _], wire, _) = drawing();
        let item = ItemRef {
            part: wire,
            item: 0,
        };
        let from_wire = NetHighlight::of_item(&drawing, &footprints, item).unwrap();
        let from_pad = NetHighlight::of_pad(&drawing, &footprints, (r1, 0)).unwrap();
        assert_eq!(from_wire, from_pad);
        // Nothing to light for an item that isn't there.
        let missing = ItemRef {
            part: wire,
            item: 5,
        };
        assert_eq!(NetHighlight::of_item(&drawing, &footprints, missing), None);
    }
}
