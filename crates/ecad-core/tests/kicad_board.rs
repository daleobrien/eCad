//! KiCad board import (K1 of `docs/routing_evals_plan.md`): small boards
//! written by hand in `fixtures/kicad/`, each checking one convention, with
//! pad positions worked out from KiCad's own rule (`at + R(θ) · local`, on
//! KiCad's y-down page, then y flipped and moved so the outline's lower left
//! corner is the origin), not from the importer. One ignored test reads any
//! board named by `ECAD_KICAD_BOARD`.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};

use ecad_core::kicad::{import_board, BoardImport};
use ecad_core::model::{Part, PinType, PrimitiveKind};
use ecad_core::{Board, BoardCopper, CopperLayer, Netlist, Pt};

fn import(name: &str) -> BoardImport {
    let path = format!("{}/tests/fixtures/kicad/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    import_board(&text, name).unwrap()
}

fn board(import: &BoardImport) -> &Board {
    assert_eq!(import.drawing.board_page_index(), Some(0));
    import.drawing.pages[0].board.as_ref().unwrap()
}

/// Every copper pad: (reference, pad number) → (centre, net name).
fn pads(import: &BoardImport) -> HashMap<(String, i32), (Pt, Option<String>)> {
    let copper = BoardCopper::new(&import.drawing, &import.footprints);
    let netlist = Netlist::new(&import.drawing);
    copper
        .pads
        .iter()
        .filter(|p| !p.unplated)
        .map(|p| {
            let net = p.net.map(|n| netlist.nets[n].name.clone());
            ((p.reference.clone(), p.number), (p.center, net))
        })
        .collect()
}

/// Check pad `reference`.`number` is at `at` on net `net`.
fn pad_at(import: &BoardImport, reference: &str, number: i32, at: (f64, f64), net: Option<&str>) {
    let all = pads(import);
    let Some((centre, on)) = all.get(&(reference.to_string(), number)) else {
        panic!(
            "no pad {reference}.{number} in {:?}",
            all.keys().collect::<Vec<_>>()
        );
    };
    assert!(
        centre.distance(Pt::new(at.0, at.1)) < 1e-6,
        "{reference}.{number} at {centre:?}, not {at:?}"
    );
    assert_eq!(on.as_deref(), net, "{reference}.{number}'s net");
}

fn routed(import: &BoardImport) {
    let copper = BoardCopper::new(&import.drawing, &import.footprints);
    let unrouted = copper.unrouted();
    assert!(unrouted.is_empty(), "unrouted: {unrouted:?}");
}

fn part<'a>(import: &'a BoardImport, reference: &str) -> &'a Part {
    import
        .drawing
        .pages
        .iter()
        .flat_map(|p| p.parts.iter())
        .find(|p| p.info.as_ref().is_some_and(|i| i.reference() == reference))
        .unwrap_or_else(|| panic!("no part {reference}"))
}

fn pins(part: &Part) -> Vec<(i32, String)> {
    let mut pins: Vec<(i32, String)> = part
        .items
        .iter()
        .filter(|i| i.kind == PrimitiveKind::Pin)
        .map(|i| (i.number, i.text.clone()))
        .collect();
    pins.sort();
    pins
}

fn has_note(import: &BoardImport, words: &str) {
    assert!(
        import.notes.iter().any(|n| n.contains(words)),
        "no note on {words:?} in {:?}",
        import.notes
    );
}

#[test]
fn two_parts_a_track_and_vias_come_in_routed() {
    let import = import("two_parts.kicad_pcb");
    assert!(import.notes.is_empty(), "{:?}", import.notes);
    let b = board(&import);
    assert_eq!(b.layer_count, 2);
    assert!(!b.auto_place);
    assert_eq!((b.vias.len(), b.tracks.len()), (2, 7));
    for corner in [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)] {
        assert!(
            b.outline.contains(&Pt::new(corner.0, corner.1)),
            "{:?}",
            b.outline
        );
    }
    // R1 unturned at (105, 105); R2 a quarter turn at (115, 105), which
    // puts its pad 1 at (115, 105.8) on KiCad's page.
    pad_at(&import, "R1", 1, (4.2, 5.0), Some("/A"));
    pad_at(&import, "R1", 2, (5.8, 5.0), Some("GND"));
    pad_at(&import, "R2", 1, (15.0, 4.2), Some("/A"));
    pad_at(&import, "R2", 2, (15.0, 5.8), Some("GND"));
    routed(&import);
    // One footprint serves both: R2's pads, less its turn, match R1's.
    assert_eq!(import.footprints.len(), 1);
    assert!(import.footprints.contains_key("R_0603"));
    let r2 = b.placements.iter().find(|p| p.offset.x > 10.0).unwrap();
    assert!((r2.rotation - FRAC_PI_2).abs() < 1e-9 && r2.side.is_none());
    // The stand-in part, and the board's page before the parts'.
    let info = part(&import, "R1").info.clone().unwrap();
    assert_eq!((info.prefix.as_str(), info.index), ("R", Some(1)));
    assert_eq!(
        (info.value.as_str(), info.footprint.as_str()),
        ("10k", "R_0603")
    );
    assert_eq!(import.drawing.pages[1].name, "Parts 1");
    assert_eq!(b.thickness, 1.6);
}

#[test]
fn a_bottom_part_mirrors_back_and_lands_where_kicad_has_it() {
    let import = import("bottom.kicad_pcb");
    // U1 is on the bottom, a quarter turn, at (110, 105): its pads at
    // (109.5, 104), (110.5, 106) and the hole at (112, 105).
    pad_at(&import, "U1", 1, (9.5, 6.0), Some("/X"));
    pad_at(&import, "U1", 2, (10.5, 4.0), Some("/X"));
    pad_at(&import, "U1", 3, (12.0, 5.0), Some("/X"));
    routed(&import);

    // Pad 1 is at 60° on the board (the file's angle is the board's), so
    // its corners are its centre ± (0.5, 0.25) turned 60°.
    let copper = BoardCopper::new(&import.drawing, &import.footprints);
    let pad = copper.pads.iter().find(|p| p.number == 1).unwrap();
    let corners = pad.corners.unwrap();
    for (dx, dy) in [(0.5, 0.25), (-0.5, 0.25), (-0.5, -0.25), (0.5, -0.25)] {
        let want = pad.center + Pt::new(dx, dy).rotated(PI / 3.0, Pt::ORIGIN);
        assert!(
            corners.iter().any(|c| c.distance(want) < 1e-6),
            "{want:?} not in {corners:?}"
        );
    }
    assert!(pad.bottom);

    // The footprint is in its top form: pads on its front, pad 1 turned
    // 30° on its own, the silkscreen on the front.
    let footprint = &import.footprints["Pair"];
    let one = footprint.pads.iter().find(|p| p.number == 1).unwrap();
    assert!(!one.back);
    assert!(
        one.center.distance(Pt::new(1.0, -0.5)) < 1e-9,
        "{:?}",
        one.center
    );
    assert!((one.rotation - PI / 6.0).abs() < 1e-9, "{}", one.rotation);
    assert!(footprint.graphics.iter().all(|g| !g.back));
    assert!(footprint.texts.iter().all(|t| !t.back));
    let placement = &board(&import).placements[0];
    assert_eq!(placement.side, Some(CopperLayer::Bottom));
    assert!((placement.rotation - 3.0 * FRAC_PI_2).abs() < 1e-9);
}

#[test]
fn ball_names_are_numbered_in_natural_order_and_keep_their_names() {
    let import = import("bga.kicad_pcb");
    // A1, A2, A10, B1, EP: 1 to 5. The two EP pieces share pin 5.
    let u1 = part(&import, "U1");
    assert_eq!(
        pins(u1),
        vec![
            (1, "A1".to_string()),
            (2, "A2".to_string()),
            (3, "A10".to_string()),
            (4, "B1".to_string()),
            (5, "EP".to_string()),
        ]
    );
    let types: HashMap<i32, (Option<PinType>, Option<bool>)> = u1
        .items
        .iter()
        .filter(|i| i.kind == PrimitiveKind::Pin)
        .map(|i| (i.number, (i.pin_type, i.no_connect)))
        .collect();
    assert_eq!(types[&1].0, Some(PinType::Bidirectional));
    assert_eq!(types[&2].0, Some(PinType::Input));
    assert_eq!(types[&3].1, Some(true));
    pad_at(&import, "U1", 1, (9.0, 11.0), Some("/S"));
    pad_at(&import, "U1", 4, (9.0, 9.0), Some("/S"));
    pad_at(&import, "U1", 3, (11.0, 11.0), None);
    // A pad named 0 would be mechanical in eCad, so J1 is numbered afresh.
    assert_eq!(
        pins(part(&import, "J1")),
        vec![(1, "0".to_string()), (2, "1".to_string())]
    );
    pad_at(&import, "J1", 1, (20.0, 11.0), Some("/T"));
    routed(&import);
    // The paste window is gone; the bare hole stays, numbered 0.
    let footprint = &import.footprints["Tiny"];
    assert_eq!(footprint.pads.len(), 7);
    assert_eq!(footprint.pads.iter().filter(|p| p.number == 0).count(), 1);
    has_note(&import, "no copper");
}

#[test]
fn an_arc_outline_with_cut_outs_in_and_out_of_footprints() {
    let import = import("outline.kicad_pcb");
    let b = board(&import);
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in &b.outline {
        (x0, x1, y0, y1) = (x0.min(p.x), x1.max(p.x), y0.min(p.y), y1.max(p.y));
    }
    assert!(x0.abs() < 1e-9 && y0.abs() < 1e-9, "{x0} {y0}");
    assert!(
        (x1 - 25.0).abs() < 1e-6 && (y1 - 10.0).abs() < 1e-6,
        "{x1} {y1}"
    );
    // The arc's corners are on its circle, round (20, 5) with radius 5.
    for p in b.outline.iter().filter(|p| p.x > 20.0 + 1e-9) {
        assert!((p.distance(Pt::new(20.0, 5.0)) - 5.0).abs() < 1e-6);
    }
    assert!(b.outline.len() > 10);
    // The circle and the footprint's slot (turned a quarter: 1 wide, 2
    // tall, at (5, 5)) are cut-outs keeping everything out.
    assert_eq!(b.keepouts.len(), 2);
    for k in &b.keepouts {
        assert!(k.layer.is_none() && k.tracks && k.vias && k.pours && k.parts);
    }
    let slot = b
        .keepouts
        .iter()
        .find(|k| k.outline.len() == 4)
        .expect("the slot");
    for p in &slot.outline {
        assert!(
            (p.x - 4.5).abs() < 1e-9 || (p.x - 5.5).abs() < 1e-9,
            "{p:?}"
        );
        assert!(
            (p.y - 4.0).abs() < 1e-9 || (p.y - 6.0).abs() < 1e-9,
            "{p:?}"
        );
    }
    // The line off on its own closes nothing.
    has_note(&import, "don't close");
    // H1 has only a bare hole: a part with no pins, and its placement.
    assert!(pins(part(&import, "H1")).is_empty());
    assert_eq!(b.placements.len(), 1);
}

#[test]
fn zones_become_pours_per_layer_and_rule_areas_keep_outs() {
    let import = import("zones.kicad_pcb");
    let b = board(&import);
    let layers: Vec<CopperLayer> = b.zones.iter().map(|z| z.layer).collect();
    assert_eq!(layers, vec![CopperLayer::Top, CopperLayer::Bottom]);
    for z in &b.zones {
        assert_eq!(z.net, "GND");
        assert_eq!(
            (z.priority, z.gap, z.spoke),
            (Some(2), Some(0.5), Some(0.4))
        );
        assert!(z.keep_islands);
        assert_eq!(z.outline.len(), 4);
        assert!(z.outline.contains(&Pt::new(1.0, 9.0)));
    }
    let antenna = b.keepouts.iter().find(|k| k.name == "Antenna").unwrap();
    assert_eq!(antenna.layer, Some(CopperLayer::Top));
    assert!(antenna.tracks && !antenna.vias && antenna.pours && !antenna.parts);
    let every = b.keepouts.iter().find(|k| k.name.is_empty()).unwrap();
    assert_eq!(every.layer, None);
    assert!(!every.tracks && every.vias && !every.pours && every.parts);
    has_note(&import, "no net");
    // The pour joins the two pads.
    pad_at(&import, "TP1", 1, (5.0, 5.0), Some("GND"));
    routed(&import);
}

#[test]
fn four_layers_and_a_blind_via() {
    let import = import("four_layer.kicad_pcb");
    let b = board(&import);
    assert_eq!(b.layer_count, 4);
    assert_eq!(
        b.vias[0].span,
        Some([CopperLayer::Top, CopperLayer::Inner(1)])
    );
    assert!(b.tracks.iter().any(|t| t.layer == CopperLayer::Inner(1)));
    routed(&import);
}

#[test]
fn a_kicad_10_board_names_its_nets_and_has_arcs() {
    let import = import("kicad10.kicad_pcb");
    pad_at(&import, "C1", 1, (9.5, 5.0), Some("GND"));
    pad_at(&import, "C1", 2, (10.5, 5.0), Some("+3V3"));
    pad_at(&import, "J1", 1, (16.0, 6.27), Some("GND"));
    // The ground track crosses C1's pad 1 with neither end on it: joined,
    // as KiCad joins a track over a pad's centre.
    routed(&import);
    let b = board(&import);
    assert_eq!(b.thickness, 1.2);
    let arc = b
        .tracks
        .iter()
        .find(|t| t.points.len() > 2)
        .expect("the arc");
    assert_eq!(arc.layer, CopperLayer::Top);
    let c1 = part(&import, "C1").info.clone().unwrap();
    assert_eq!(c1.value, "10µF");
    assert!(c1
        .fields
        .iter()
        .any(|f| f.name == "MPN" && f.value == "GRM155"));
    assert!(c1.fields.iter().all(|f| !f.name.starts_with("ki_")));
    // C1's "~" pin names are no names; J1's are its pin functions, and a
    // power input named GND is a ground.
    assert_eq!(
        pins(part(&import, "C1")),
        vec![(1, String::new()), (2, String::new())]
    );
    let j1 = part(&import, "J1");
    assert_eq!(
        pins(j1),
        vec![(1, "GND".to_string()), (2, "VCC".to_string())]
    );
    assert_eq!(
        j1.items
            .iter()
            .find(|i| i.kind == PrimitiveKind::Pin && i.number == 1)
            .and_then(|i| i.pin_type),
        Some(PinType::Ground)
    );
    has_note(&import, "no copper");
    has_note(&import, "track arcs");
}

#[test]
fn stitching_vias_keep_their_nets_and_join_through_the_pours() {
    let import = import("stitching.kicad_pcb");
    let b = board(&import);
    assert!(b.vias.iter().all(|v| v.net.as_deref() == Some("GND")));
    // TP1's track reaches the first via only by overlapping it (no corner
    // inside it); the bottom pour joins that to the stitching via, which
    // no pad or track reaches, and the top pour joins that to TP2.
    let fills = ecad_core::pour::fill_board(&import.drawing, &import.footprints);
    let copper = BoardCopper::with_fills(&import.drawing, &import.footprints, Some(&fills));
    assert!(copper.unrouted().is_empty(), "{:?}", copper.unrouted());
    // Unfilled, a pour joins only pads, so TP1 and TP2 are apart.
    assert_eq!(
        BoardCopper::new(&import.drawing, &import.footprints)
            .unrouted()
            .len(),
        1
    );
}

#[test]
fn a_via_overlapping_another_nets_track_is_a_short_not_a_join() {
    let text = r#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (footprint "Test:Two" (layer "F.Cu") (at 5 5)
            (property "Reference" "J1" (at 0 -2 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "A"))
            (pad "2" smd rect (at 0 5) (size 1 1) (layers "F.Cu") (net "B")))
        (footprint "Test:Two" (layer "F.Cu") (at 15 5)
            (property "Reference" "J2" (at 0 -2 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "A"))
            (pad "2" smd rect (at 0 5) (size 1 1) (layers "F.Cu") (net "B")))
        (gr_rect (start 0 0) (end 20 12) (layer "Edge.Cuts"))
        (segment (start 5 5) (end 10 5) (width 0.25) (layer "F.Cu") (net "A"))
        (via (at 10 5) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "A"))
        (segment (start 5 10) (end 10.4 10) (width 0.25) (layer "F.Cu") (net "B"))
        (segment (start 10.4 10) (end 10.4 3) (width 0.25) (layer "F.Cu") (net "B")))"#;
    let import = import_board(text, "short").unwrap();
    let copper = BoardCopper::new(&import.drawing, &import.footprints);
    // The via's ring overlaps B's track 0.4 mm from its centre: copper
    // touching, but on A, so it stays apart (and Design Check has a short).
    let via = copper.track_base() + copper.tracks.len();
    let b_track = copper.track_base() + 2;
    assert_ne!(copper.group[via], copper.group[b_track]);
}

#[test]
fn what_isnt_a_board_ecad_reads_is_refused() {
    let three = r#"(kicad_pcb (version 20221018) (layers (0 "F.Cu" signal) (1 "In1.Cu" signal) (31 "B.Cu" signal)))"#;
    assert!(import_board(three, "x").is_err());
    assert!(import_board("(kicad_sch)", "x").is_err());
    let kicad5 = r#"(kicad_pcb (version 20171130) (layers (0 F.Cu signal) (31 B.Cu signal)) (module R_0603 (layer F.Cu)))"#;
    assert!(import_board(kicad5, "x").is_err());
}

#[test]
fn utf8_text_comes_through_whole() {
    let root = ecad_core::kicad::parse(r#"(a "10µF Ω" "x\"y")"#).unwrap();
    assert_eq!(root.atom(1), Some("10µF Ω"));
    assert_eq!(root.atom(2), Some("x\"y"));
}

#[test]
#[ignore = "reads the board named by ECAD_KICAD_BOARD"]
fn a_board_from_anywhere_imports_and_its_routing_joins_up() {
    let Ok(path) = std::env::var("ECAD_KICAD_BOARD") else {
        eprintln!("ECAD_KICAD_BOARD isn't set; nothing to read");
        return;
    };
    let text = std::fs::read_to_string(&path).unwrap();
    let start = std::time::Instant::now();
    let import = import_board(&text, "board").unwrap();
    let imported = start.elapsed();
    // Filled, so a via into a plane joins it as KiCad's fill does.
    let fills = ecad_core::pour::fill_board(&import.drawing, &import.footprints);
    let copper = BoardCopper::with_fills(&import.drawing, &import.footprints, Some(&fills));
    let unrouted = copper.unrouted();
    let netlist = Netlist::new(&import.drawing);
    eprintln!(
        "{} footprints, {} pads, {} nets, {} tracks, {} vias, {} zones; \
         imported in {imported:?}, filled and joined in {:?}",
        import.footprints.len(),
        copper.pads.len(),
        netlist.nets.len(),
        copper.tracks.len(),
        copper.vias.len(),
        board(&import).zones.len(),
        start.elapsed() - imported,
    );
    for note in &import.notes {
        eprintln!("note: {note}");
    }
    for line in unrouted.iter().take(20) {
        let (a, b) = (&copper.pads[line.pads.0], &copper.pads[line.pads.1]);
        eprintln!(
            "unrouted on {}: {}.{} at {:?} to {}.{} at {:?}",
            netlist.nets[line.net].name,
            a.reference,
            a.number,
            a.center,
            b.reference,
            b.number,
            b.center
        );
    }
    assert!(
        unrouted.is_empty(),
        "{} connections unrouted",
        unrouted.len()
    );
}
