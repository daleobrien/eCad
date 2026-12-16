//! A probe: load a drawing (a copy!) and print what's needed.
//! Run: cargo run -q -- <copy.ecad>

use std::collections::HashMap;

use ecad_core::board_copper::BoardCopper;
use ecad_core::connections::Connections;
use ecad_core::document::{load_drawing, load_footprint};
use ecad_core::netlist::Netlist;

fn main() {
    let path = std::env::args().nth(1).expect("a drawing to probe");
    let drawing = load_drawing(&path).expect("drawing loads");

    // Every library footprint, by name.
    let mut footprints = HashMap::new();
    for entry in std::fs::read_dir("/Users/dale/Code/eCad/Library/Footprints").unwrap() {
        if let Ok(f) = load_footprint(entry.unwrap().path()) {
            footprints.insert(f.name.clone(), f);
        }
    }

    let netlist = Netlist::new(&drawing);
    let copper = BoardCopper::new(&drawing, &footprints);
    let routability = Connections::new(&copper).routability();

    print!("{}", netlist.text(&drawing, "probe"));
    println!(
        "{} pads on the board, {} crossings, {:.1} mm of ratsnest",
        copper.pads.len(),
        routability.crossings,
        routability.length
    );
}
