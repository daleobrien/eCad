//! What moved from the app into core for the server (A2 of
//! `docs/server_plan.md`), on the two-part KiCad board: the footprint
//! cache, the worked-out copper, the cost drills, an SVG page as exported,
//! and reading a board file with its project's rules.

use std::path::{Path, PathBuf};

use ecad_core::connections::Connections;
use ecad_core::derived::Derived;
use ecad_core::{cost, footprints, kicad, BoardCopper, Drawing, Svg};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/kicad")
        .join(name)
}

/// The board read as the app's import reads it, its footprints in the
/// drawing.
fn board() -> Drawing {
    let imported = kicad::import_board_file(&fixture("two_parts.kicad_pcb")).unwrap();
    let mut drawing = imported.drawing;
    drawing.footprints = imported.footprints.into_iter().collect();
    drawing
}

#[test]
fn a_board_file_reads_with_its_project_rules_and_names() {
    let path = fixture("two_parts.kicad_pcb");
    let from_file = kicad::import_board_file(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut by_hand = kicad::import_board(&text, "two_parts").unwrap();
    let project = std::fs::read_to_string(path.with_extension("kicad_pro")).unwrap();
    by_hand.add_rules(&project, None).unwrap();
    by_hand.name_footprints_after("two_parts");
    // Each import makes its own ids, so the rules and names are compared.
    let rules = |drawing: &Drawing| {
        let page = drawing.board_page_index().unwrap();
        let board = drawing.pages[page].board.as_ref().unwrap();
        (
            board.track_width,
            board.clearance,
            board.fab_limits,
            board
                .placements
                .iter()
                .map(|p| p.footprint.clone())
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(rules(&from_file.drawing), rules(&by_hand.drawing));
    assert_eq!(from_file.notes, by_hand.notes);
    let plain = kicad::import_board(&text, "two_parts").unwrap();
    assert_ne!(
        rules(&from_file.drawing),
        rules(&plain.drawing),
        "the project's rules or the names made no difference"
    );
    let mut names: Vec<&String> = from_file.footprints.keys().collect();
    names.sort();
    assert!(
        names.iter().all(|n| n.starts_with("two_parts ")),
        "{names:?}"
    );
    assert!(kicad::import_board_file(Path::new("no-such.kicad_pcb")).is_err());
}

#[test]
fn the_cache_looks_up_once_and_keeps_what_the_board_uses() {
    let drawing = board();
    let mut cache = footprints::Cache::new();
    assert!(footprints::refresh(&mut cache, &drawing, None));
    assert!(!footprints::refresh(&mut cache, &drawing, None));
    let found = footprints::found(&cache);
    assert_eq!(found.len(), footprints::used_names(&drawing).len());
    // The drawing already holds exactly these.
    assert_eq!(footprints::keep(&drawing, &cache), None);
    let mut bare = drawing.clone();
    bare.footprints.clear();
    let kept = footprints::keep(&bare, &cache).expect("copies to keep");
    assert_eq!(kept, drawing.footprints);
}

#[test]
fn worked_out_copper_is_the_copper_and_its_connections() {
    let drawing = board();
    let found = footprints::for_board(&drawing, None);
    let derived = Derived::work_out(&drawing, found.clone(), None);
    let copper = BoardCopper::new(&drawing, &found);
    assert_eq!(
        derived.connections.list.len(),
        Connections::new(&copper).list.len()
    );
    let drills = cost::plated_drills(derived.copper.as_ref().unwrap());
    let by_hand: Vec<f64> = copper
        .pads
        .iter()
        .filter(|p| !p.unplated)
        .filter_map(|p| p.drill)
        .collect();
    assert_eq!(drills, by_hand);
}

#[test]
fn an_svg_page_is_the_page_as_exported() {
    let mut drawing = board();
    drawing.hop_overs = true;
    let page = &drawing.pages[0];
    let by_hand = Svg::page(
        drawing.sheet_size,
        &ecad_core::hops::with_hops(page),
        drawing.title_block.as_ref(),
        0,
        drawing.pages.len(),
        &drawing.off_page_nets(),
    );
    assert_eq!(Svg::drawing_page(&drawing, 0), Some(by_hand));
    assert_eq!(Svg::drawing_page(&drawing, drawing.pages.len()), None);
}
