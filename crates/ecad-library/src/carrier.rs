//! Drawings built from the library's parts alone: for the tests that use the
//! library as someone drawing a board would, and for the example boards
//! (`ecad-examples`). They panic on a part or pin that isn't there.

use crate::library_folder;
use ecad_core::board::{Board, BoardPlacement};
use ecad_core::geometry::Pt;
use ecad_core::model::{Drawing, NetStyle, Page, Part, Primitive, PrimitiveKind, Size};
use ecad_core::primitive::Transform;
use ecad_core::{document, interface, no_connect, pin_net};

/// A part of the board.
#[derive(Clone, Default)]
pub struct Item {
    /// Its file in the library, without the ending.
    pub path: &'static str,
    pub index: i32,
    /// Given to it in place of the one it has, unless empty.
    pub value: &'static str,
    /// Where it goes on the sheet, and on the board.
    pub sheet: Pt,
    pub board: Pt,
    /// Labels on all its pins in place of ground and supply symbols, which
    /// need more room than there is between pins.
    pub labels: bool,
    /// Quarter turns on the board.
    pub turns: u8,
    /// Quarter turns anticlockwise on the sheet.
    pub sheet_turns: u8,
}

/// `items` on a sheet and a board of `size`, with `ports` joined and the pins
/// of each of `nets` on it, a pin given by its name, or as `#1` by its
/// number. The pins left over are marked not connected.
pub fn carrier(
    sheet: Size,
    size: Size,
    items: &[Item],
    ports: &[[(&str, &str); 2]],
    nets: &[(&str, &[(&str, &str)])],
) -> Drawing {
    wired(sheet, size, items, ports, nets, &[])
}

/// [`carrier`], with `wires` drawn on the sheet through the points given.
pub fn wired(
    sheet: Size,
    size: Size,
    items: &[Item],
    ports: &[[(&str, &str); 2]],
    nets: &[(&str, &[(&str, &str)])],
    wires: &[&[(f64, f64)]],
) -> Drawing {
    let mut drawing = Drawing::new_drawing();
    drawing.sheet_size = sheet;
    let mut board = Board {
        outline: Board::rectangle(size, Pt::ORIGIN),
        ..Board::default()
    };
    let mut references = Vec::new();
    let mut labelled = Vec::new();
    for item in items {
        let file = library_folder().join(format!("{}.ecadpart", item.path));
        let mut part = document::load_part(file).unwrap();
        part.id = uuid::Uuid::new_v4();
        let turn = f64::from(item.sheet_turns) * std::f64::consts::FRAC_PI_2;
        part.rotate(turn, Pt::ORIGIN);
        part.move_by(item.sheet);
        let info = part.info.as_mut().unwrap();
        info.index = Some(item.index);
        if !item.value.is_empty() {
            info.value = item.value.to_string();
        }
        references.push(info.reference());
        let info = info.clone();
        for shown in &mut part.items {
            if let Some(field) = shown.field {
                shown.text = info.text_for(field);
            }
        }
        if item.labels {
            labelled.push(info.reference());
        }
        board.placements.push(BoardPlacement {
            id: uuid::Uuid::new_v4(),
            part: part.id,
            footprint: info.footprint.clone(),
            offset: item.board,
            rotation: f64::from(item.turns) * std::f64::consts::FRAC_PI_2,
            ..BoardPlacement::default()
        });
        drawing.pages[0].parts.push(part);
    }
    let mut page = Page::new("Board");
    page.board = Some(board);
    drawing.pages.push(page);

    for pair in ports {
        let placed = interface::ports(&drawing);
        let [a, b] = pair.map(|(reference, port)| {
            let is_it = |p: &&interface::Placed| p.reference == reference && p.port.name == port;
            placed.iter().find(is_it).unwrap()
        });
        let done = interface::connect(&mut drawing, a, b).unwrap();
        assert!(done.joined > 0, "{pair:?}: {:?}", done.problems);
    }
    let pins = |drawing: &Drawing, reference: &str| {
        let is_it = |p: &&Part| p.info.as_ref().is_some_and(|i| i.reference() == reference);
        let part = drawing.pages[0].parts.iter().find(is_it).unwrap();
        let pins = part.items.iter().enumerate();
        let pins = pins.filter(|(_, i)| i.kind == PrimitiveKind::Pin);
        let pins: Vec<_> = pins
            .map(|(n, i)| (part.id, n, i.text.clone(), format!("#{}", i.number)))
            .collect();
        pins
    };
    for (net, on) in nets {
        for (reference, name) in *on {
            let mut found = false;
            for (part, item, text, number) in pins(&drawing, reference) {
                if text == *name || number == *name {
                    let style = match *net {
                        _ if labelled.iter().any(|r| r == reference) => NetStyle::Label,
                        // Its supply is a pin that takes 5 V or gives it, so
                        // it takes a symbol to say it's fed.
                        net if net.ends_with("5V") => NetStyle::PowerBar,
                        _ => pin_net::label_style(&drawing, net),
                    };
                    found = pin_net::connect_pin(&mut drawing.pages[0], part, item, net, style);
                    assert!(found, "{reference} {name}");
                }
            }
            assert!(found, "{reference} has no {name}");
        }
    }
    for wire in wires {
        let points = wire.iter().map(|&(x, y)| Pt::new(x, y)).collect();
        let wire = Primitive::new(PrimitiveKind::Wire, points);
        drawing.pages[0].parts.push(Part::new(vec![wire], None));
    }
    let netlist = ecad_core::netlist::Netlist::new(&drawing);
    for reference in references {
        for (part, item, ..) in pins(&drawing, &reference) {
            let pin = ecad_core::netlist::ItemRef { part, item };
            if !netlist.net_of.contains_key(&pin) {
                no_connect::toggle(&mut drawing.pages[0], part, item);
            }
        }
    }
    drawing
}
