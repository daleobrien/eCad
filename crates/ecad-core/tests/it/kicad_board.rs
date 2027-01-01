//! KiCad board import (K1 of `docs/evals.md`): small boards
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
fn footprints_named_after_the_board_in_the_map_the_placements_and_the_parts() {
    let mut import = import("two_parts.kicad_pcb");
    import.name_footprints_after("My: board");
    assert_eq!(import.footprints.len(), 1);
    let footprint = &import.footprints["My- board R_0603"];
    assert_eq!(footprint.name, "My- board R_0603");
    assert!(board(&import)
        .placements
        .iter()
        .all(|p| p.footprint == "My- board R_0603"));
    let info = part(&import, "R1").info.clone().unwrap();
    assert_eq!(info.footprint, "My- board R_0603");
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
        (x1 - 25.0).abs() < 0.011 && (y1 - 10.0).abs() < 1e-6,
        "{x1} {y1}"
    );
    // The arc's one still: four corners, and it cuts as an arc.
    let bends: Vec<f64> = b.corners().iter().map(|c| c.bend).collect();
    assert!(bends.len() < 6, "{bends:?}");
    assert!(bends.iter().any(|bend| *bend > 0.4), "{bends:?}");
    // The arc's corners are on its circle, round (20, 5) with radius 5.
    for p in b.outline.iter().filter(|p| p.x > 20.0 + 1e-9) {
        assert!((p.distance(Pt::new(20.0, 5.0)) - 5.0).abs() < 1e-6);
    }
    assert!(b.outline.len() > 10);
    // The circle and the footprint's slot (turned a quarter: 1 wide, 2
    // tall, at (5, 5)) are cut in the board.
    assert!(b.keepouts.is_empty());
    assert_eq!(b.cutouts.len(), 2);
    let slot = b
        .cutouts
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

/// Two nets' pads at either end of a board, A's joined by a track with a via
/// at (10, 5), and B's by one with corners at `corners`.
fn two_nets(corners: &[(f64, f64)]) -> BoardImport {
    let mut b = String::new();
    let way: Vec<(f64, f64)> = [&[(5.0, 10.0)], corners, &[(15.0, 10.0)]].concat();
    for w in way.windows(2) {
        let ((x, y), (u, v)) = (w[0], w[1]);
        b += &format!(
            r#"(segment (start {x} {y}) (end {u} {v}) (width 0.25) (layer "F.Cu") (net "B"))"#
        );
    }
    let text = format!(
        r#"(kicad_pcb (version 20260206)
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
        (segment (start 10 5) (end 15 5) (width 0.25) (layer "F.Cu") (net "A"))
        {b})"#
    );
    import_board(&text, "short").unwrap()
}

#[test]
fn a_corner_on_another_nets_copper_is_a_short_not_a_join() {
    use ecad_core::checks::{self, Rule};
    let too_close = |import: &BoardImport| {
        let report = checks::run(&import.drawing, &import.footprints, None);
        let close = report.open.iter().filter(|i| i.rule == Rule::TooClose);
        (close.count(), report.unrouted)
    };
    assert_eq!(too_close(&two_nets(&[(10.0, 8.0)])), (0, 0));
    for corners in [
        // A corner on A's track, on its via's centre and inside its ring,
        // and a run along the track.
        &[(8.0, 5.0)][..],
        &[(10.0, 5.0)],
        &[(10.0, 5.2)],
        &[(7.0, 5.0), (9.0, 5.0)],
    ] {
        let import = two_nets(corners);
        let copper = BoardCopper::new(&import.drawing, &import.footprints);
        let mut nets = std::collections::HashMap::new();
        for (p, pad) in copper.pads.iter().enumerate() {
            let net = *nets.entry(copper.group[p]).or_insert(pad.net);
            assert_eq!(net, pad.net, "{corners:?}");
        }
        let (close, open) = too_close(&import);
        assert!(close > 0, "{corners:?}");
        // Each net is still joined by its own copper.
        assert_eq!(open, 0, "{corners:?}");
    }
}

/// Two nets' pads, A's joined by a track with a corner just inside the square
/// round one of B's, which is 4 mm across and of `shape`.
fn past_a_corner(shape: &str) -> BoardImport {
    let pad = |name: &str, (x, y): (f64, f64), shape: &str, size: f64, net: &str| {
        format!(
            r#"(footprint "Test:{name}" (layer "F.Cu") (at {x} {y})
            (property "Reference" "{name}" (at 0 -2 0) (layer "F.SilkS"))
            (pad "1" thru_hole {shape} (at 0 0) (size {size} {size}) (drill 0.6)
                (layers "*.Cu") (net "{net}")))"#
        )
    };
    let pads = pad("J1", (10.0, 6.0), shape, 4.0, "B")
        + &pad("J2", (3.0, 6.0), "circle", 1.0, "B")
        + &pad("J3", (7.9, 11.9), "circle", 1.0, "A")
        + &pad("J4", (15.9, 3.9), "circle", 1.0, "A");
    let text = format!(
        r#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        {pads}
        (gr_rect (start 0 0) (end 20 14) (layer "Edge.Cuts"))
        (segment (start 3 6) (end 10 6) (width 0.2) (layer "F.Cu") (net "B"))
        (segment (start 7.9 11.9) (end 11.9 7.9) (width 0.2) (layer "F.Cu") (net "A"))
        (segment (start 11.9 7.9) (end 15.9 3.9) (width 0.2) (layer "F.Cu") (net "A")))"#
    );
    import_board(&text, "corner").unwrap()
}

#[test]
fn a_track_past_a_round_pads_corner_isnt_on_it() {
    use ecad_core::checks::{self, Rule};
    let found = |shape: &str| {
        let import = past_a_corner(shape);
        let report = checks::run(&import.drawing, &import.footprints, None);
        let close = report.open.iter().filter(|i| i.rule == Rule::TooClose);
        (close.count() > 0, report.unrouted)
    };
    for round in ["circle", "oval", "roundrect"] {
        let shape = match round {
            "roundrect" => "roundrect (roundrect_rratio 0.5)",
            _ => round,
        };
        assert_eq!(found(shape), (false, 0), "{round}");
    }
    // A square one's corner is copper.
    assert!(found("rect").0);
}

#[test]
fn what_isnt_a_board_ecad_reads_is_refused() {
    let three = r#"(kicad_pcb (version 20221018) (layers (0 "F.Cu" signal) (1 "In1.Cu" signal) (31 "B.Cu" signal)))"#;
    assert!(import_board(three, "x").is_err());
    assert!(import_board("(kicad_sch)", "x").is_err());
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

// Conventions found on the corpus (K2): each was a board whose designer's
// routing came in with connections open.

/// A KiCad 10 board 20 × 12 mm with `body` in it. eCad's y is `12 − y`.
fn board_with(body: &str) -> BoardImport {
    let text = format!(
        r#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 20 12) (layer "Edge.Cuts"))
        {body})"#
    );
    import_board(&text, "k2").unwrap()
}

/// A one-pad footprint `reference` at `at` on net `net`.
fn one_pad(reference: &str, at: (f64, f64), net: &str) -> String {
    format!(
        r#"(footprint "Test:One" (layer "F.Cu") (at {} {})
            (property "Reference" "{reference}" (at 0 -2 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "{net}")))"#,
        at.0, at.1
    )
}

#[test]
fn tracks_side_by_side_and_a_via_ring_over_a_pad_join() {
    let import = board_with(&format!(
        r#"{}{}
        (segment (start 5 5) (end 10 5) (width 0.5) (layer "F.Cu") (net "A"))
        (segment (start 10.2 5.3) (end 14 5.3) (width 0.5) (layer "F.Cu") (net "A"))
        (via (at 14 5.3) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "A"))
        (segment (start 14 5.3) (end 15 6.6) (width 0.25) (layer "B.Cu") (net "A"))
        (via (at 15 6.6) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "A"))"#,
        one_pad("J1", (5.0, 5.0), "A"),
        one_pad("J2", (15.0, 6.0), "A"),
    ));
    // The second track starts 0.3 mm off the first's end, inside its
    // width; the last via's centre is outside J2's pad, its ring on it.
    routed(&import);
}

#[test]
fn pads_stacked_on_one_spot_join() {
    let import = board_with(&format!(
        r#"(footprint "Test:Stack" (layer "F.Cu") (at 5 5)
            (property "Reference" "J1" (at 0 -2 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "A"))
            (pad "2" smd rect (at 0 0) (size 0.6 1.4) (layers "F.Cu") (net "A")))
        {}
        (segment (start 5 5.5) (end 15 5) (width 0.25) (layer "F.Cu") (net "A"))"#,
        one_pad("J2", (15.0, 5.0), "A"),
    ));
    routed(&import);
}

#[test]
fn copper_drawn_with_a_net_is_copper_and_tracks_may_list_mask_layers() {
    let import = board_with(&format!(
        r#"{}{}{}
        (gr_arc (start 5 5) (mid 10 3) (end 15 5) (stroke (width 0.3) (type solid)) (layer "F.Cu") (net "A"))
        (gr_line (start 1 1) (end 2 1) (stroke (width 0.3) (type solid)) (layer "F.Cu"))
        (segment (start 15 5) (end 15 9) (width 0.25) (layers "F.Cu" "F.Mask") (net "A"))"#,
        one_pad("J1", (5.0, 5.0), "A"),
        one_pad("J2", (15.0, 5.0), "A"),
        one_pad("J3", (15.0, 9.0), "A"),
    ));
    routed(&import);
    has_note(&import, "copper drawings came in as tracks");
    has_note(&import, "copper drawings with no net left out");
}

#[test]
fn an_smd_pads_drill_offset_moves_its_copper() {
    let import = board_with(
        r#"(footprint "Test:Offset" (layer "F.Cu") (at 5 5 90)
            (property "Reference" "U1" (at 0 -2 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0 90) (size 3.5 1.7) (drill (offset -0.9 0)) (layers "F.Cu") (net "A")))"#,
    );
    // The offset turns with the pad: at 90° KiCad's (−0.9, 0) is 0.9 mm
    // down the page (y + 0.9), so eCad's y is 12 − 5.9.
    pad_at(&import, "U1", 1, (5.0, 6.1), None);
}

#[test]
fn pads_sharing_a_name_on_two_nets_and_nameless_pads_on_a_net_are_pins() {
    let import = board_with(&format!(
        r#"(footprint "Test:Either" (layer "F.Cu") (at 5 5)
            (property "Reference" "U1" (at 0 -2 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "A"))
            (pad "1" smd rect (at 3 0) (size 1 1) (layers "F.Cu") (net "B"))
            (pad "" smd rect (at 0 3) (size 1 1) (layers "F.Cu") (net "C"))
            (pad "2" smd rect (at 3 3) (size 1 1) (layers "F.Cu") (net "D")))
        {}{}{}"#,
        one_pad("J1", (15.0, 5.0), "A"),
        one_pad("J2", (15.0, 7.0), "B"),
        one_pad("J3", (15.0, 9.0), "C"),
    ));
    // A pin of their own: B's copy of "1" and the nameless pad take the
    // numbers after the footprint's own (1, 2).
    pad_at(&import, "U1", 1, (5.0, 7.0), Some("A"));
    pad_at(&import, "U1", 3, (8.0, 7.0), Some("B"));
    pad_at(&import, "U1", 4, (5.0, 4.0), Some("C"));
    has_note(&import, "pads share a name but not a net");
    has_note(
        &import,
        "pads with no name on a net came in as a pin of their own",
    );
}

#[test]
fn an_unconnected_net_on_two_pins_keeps_them_joined() {
    let import = board_with(
        r#"(footprint "Test:Two" (layer "F.Cu") (at 5 5)
            (property "Reference" "U1" (at 0 -2 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "unconnected-(U1-Pad1)"))
            (pad "10" smd rect (at 3 0) (size 1 1) (layers "F.Cu") (net "unconnected-(U1-Pad1)")))"#,
    );
    pad_at(&import, "U1", 1, (5.0, 7.0), Some("unconnected-(U1-Pad1)"));
    pad_at(&import, "U1", 10, (8.0, 7.0), Some("unconnected-(U1-Pad1)"));
}

#[test]
fn a_custom_pad_is_one_pad_with_its_own_outline() {
    let import = board_with(&format!(
        r#"(footprint "Test:Antenna" (layer "F.Cu") (at 5 5)
            (property "Reference" "AE1" (at 0 -2 0) (layer "F.SilkS"))
            (pad "1" smd custom (at 0 0) (size 0.5 0.5) (layers "F.Cu") (net "A")
                (options (clearance outline) (anchor circle))
                (primitives
                    (gr_line (start 0 0) (end 10 0) (width 0.3))
                    (gr_line (start 10 0) (end 10 4) (width 0.3)))))
        {}"#,
        one_pad("J1", (15.0, 9.5), "A"),
    ));
    // The meander's end overlaps J1, with no track: KiCad joins them.
    routed(&import);
    let copper = BoardCopper::new(&import.drawing, &import.footprints);
    let pads: Vec<_> = copper
        .pads
        .iter()
        .filter(|p| p.reference == "AE1")
        .collect();
    assert_eq!(pads.len(), 1);
    assert!(pads[0].center.distance(Pt::new(5.0, 7.0)) < 1e-6);
    assert!(pads[0].contains(Pt::new(14.95, 4.0)), "along its far leg");
    assert!(
        !pads[0].contains(Pt::new(10.0, 5.0)),
        "not in the box round it"
    );
}

#[test]
fn fills_from_the_file_join_what_they_touch_and_each_other() {
    // Two pours of A side by side, their fills meeting at x = 10, each
    // over one pad. B's pad J3 sits in the first fill (J4, outside, gives
    // B a second pin, so a net): touched, but another net's, so not joined.
    let import = board_with(&format!(
        r#"{}{}{}{}
        (zone (net "A") (net_name "A") (layer "F.Cu")
            (polygon (pts (xy 1 1) (xy 10 1) (xy 10 11) (xy 1 11)))
            (filled_polygon (layer "F.Cu") (pts (xy 1 1) (xy 10 1) (xy 10 11) (xy 1 11))))
        (zone (net "A") (net_name "A") (layer "F.Cu")
            (polygon (pts (xy 10 1) (xy 19 1) (xy 19 11) (xy 10 11)))
            (filled_polygon (layer "F.Cu") (pts (xy 10 1) (xy 19 1) (xy 19 11) (xy 10 11))))"#,
        one_pad("J1", (5.0, 5.0), "A"),
        one_pad("J2", (15.0, 5.0), "A"),
        one_pad("J3", (5.0, 8.0), "B"),
        one_pad("J4", (0.4, 0.4), "B"),
    ));
    assert_eq!(import.fills.len(), 2);
    let copper = BoardCopper::with_fills(&import.drawing, &import.footprints, Some(&import.fills));
    let group = |r: &str| copper.group[copper.pads.iter().position(|p| p.reference == r).unwrap()];
    assert_eq!(group("J1"), group("J2"));
    assert_ne!(group("J1"), group("J3"));
}

/// K3: the project file's rules on the two-part board. `/A` is in
/// Signals (assigned) and Wide (by pattern): it takes Wide's width, which
/// counts more, and Signals' clearance, which Wide doesn't set. GND stays in
/// Default, at the board's width, though eCad would guess it Ground.
#[test]
fn a_project_files_rules_come_in_as_the_boards() {
    let mut import = import("two_parts.kicad_pcb");
    let dir = format!("{}/tests/fixtures/kicad", env!("CARGO_MANIFEST_DIR"));
    let project = std::fs::read_to_string(format!("{dir}/two_parts.kicad_pro")).unwrap();
    let custom = "(version 1)\n(rule \"a\"\n  (constraint clearance (min 1mm)))\n(rule \"b\"\n  (constraint track_width (min 1mm)))\n";
    import.add_rules(&project, Some(custom)).unwrap();

    let board = board(&import);
    assert_eq!(board.fab, ecad_core::rules::Fab::Custom);
    let limits = board.limits();
    assert_eq!(
        (limits.track, limits.gap, limits.pad_gap),
        (0.127, 0.15, 0.15)
    );
    assert_eq!(
        (limits.drill, limits.via_diameter, limits.ring),
        (0.2, 0.45, 0.1)
    );
    assert_eq!((limits.hole_gap, limits.edge), (0.25, 0.3));
    assert_eq!((board.track_width, board.clearance), (0.25, 0.2));

    let drawing = &import.drawing;
    let netlist = Netlist::new(drawing);
    let rules = |name: &str| {
        let net = netlist.nets.iter().find(|n| n.name == name).unwrap();
        let guess = ecad_core::rules::guessed_base(drawing, net);
        let r = ecad_core::rules::net_rules(drawing, board, name, guess);
        (r.class, r.track_width.value, r.clearance.value)
    };
    assert_eq!(rules("/A"), ("Wide + Signals".to_string(), 0.4, 0.18));
    let (_, width, gap) = rules("GND");
    assert_eq!((width, gap), (0.25, 0.2));
    assert!(drawing.net_class("Signals").is_some());

    let notes = import.notes.join("\n");
    for expected in [
        "2 custom rules",
        "1 nets are in more than one net class",
        "1 net class patterns match no net",
        "1 net classes set a via size",
    ] {
        assert!(notes.contains(expected), "no note {expected:?} in\n{notes}");
    }
    // Every rule is met by the designer's routing.
    let report = ecad_core::checks::run(drawing, &import.footprints, Some(&import.fills));
    let rules_broken: Vec<_> = report
        .open
        .iter()
        .filter(|i| {
            use ecad_core::checks::Rule;
            matches!(i.rule, Rule::TooClose | Rule::NarrowForFab)
        })
        .map(|i| i.message.clone())
        .collect();
    assert!(rules_broken.is_empty(), "{rules_broken:?}");
}

/// K5: a KiCad 5 board (`module`s, net classes and minimums in the file,
/// an arc given as centre, start and angle, a fill with no layer of its
/// own).
#[test]
fn a_kicad_5_board_comes_in_with_its_classes_and_routed() {
    let import = import("kicad5.kicad_pcb");
    let b = board(&import);
    assert_eq!(b.layer_count, 2);
    // The outline's corner is an arc, from (17, 0) round to (20, 3).
    assert!(b.outline.len() > 6, "{:?}", b.outline);
    let bounds = (
        b.outline.iter().map(|p| p.x).fold(f64::MIN, f64::max),
        b.outline.iter().map(|p| p.y).fold(f64::MIN, f64::max),
    );
    assert_eq!(bounds, (20.0, 12.0));
    // Pads at KiCad's (5, 5), (5, 7), (5, 9) and (14.2 / 15.8, 6), y flipped.
    pad_at(&import, "J1", 1, (5.0, 7.0), Some("+5V"));
    pad_at(&import, "J1", 2, (5.0, 5.0), Some("/SIG"));
    pad_at(&import, "J1", 3, (5.0, 3.0), Some("GND"));
    pad_at(&import, "J1", 4, (5.0, 1.0), Some("+5V"));
    pad_at(&import, "R1", 1, (14.2, 6.0), Some("/SIG"));
    pad_at(&import, "R1", 2, (15.8, 6.0), Some("GND"));
    assert_eq!(import.footprints.len(), 2);
    // The fill has no layer of its own in KiCad 5: it's the zone's.
    assert_eq!(b.zones.len(), 1);
    assert_eq!(import.fills.len(), 1);
    assert_eq!(import.fills[0].shapes.len(), 1);
    assert_eq!(import.fills[0].layer, CopperLayer::Bottom);
    let copper = BoardCopper::with_fills(&import.drawing, &import.footprints, Some(&import.fills));
    let unrouted = copper.unrouted();
    assert!(unrouted.is_empty(), "unrouted: {unrouted:?}");

    // Net classes: Default is the board's width and gap, Power a class of
    // its own holding +5V, and the minimums are the setup's.
    assert_eq!((b.track_width, b.clearance), (0.25, 0.2));
    let power = import.drawing.net_class("Power").expect("a Power class");
    assert_eq!((power.track_width, power.clearance), (Some(0.5), Some(0.3)));
    assert_eq!(
        import.drawing.net_props("+5V").class.as_deref(),
        Some("Power")
    );
    assert_eq!(import.drawing.net_props("GND").class, None);
    assert_eq!(b.fab, ecad_core::rules::Fab::Custom);
    let limits = b.limits();
    assert_eq!(
        (limits.track, limits.gap, limits.via_diameter),
        (0.15, 0.2, 0.4)
    );
    has_note(&import, "1 net classes set a via size");
}

#[test]
fn copper_laid_since_goes_back_in_the_kicad_board() {
    use ecad_core::kicad::with_copper;
    for (name, netted) in [("two_parts.kicad_pcb", false), ("kicad10.kicad_pcb", true)] {
        let path = format!("{}/tests/fixtures/kicad/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap();
        let mut routed = import(name);
        let copper = BoardCopper::new(&routed.drawing, &routed.footprints);
        let netlist = Netlist::new(&routed.drawing);
        let pad = copper.pads.iter().find(|p| p.net.is_some()).unwrap();
        let net = netlist.nets[pad.net.unwrap()].name.clone();
        let layer = [CopperLayer::Top, CopperLayer::Bottom]
            .into_iter()
            .find(|l| pad.has_layer(*l))
            .unwrap();
        let end = Pt::new(pad.center.x + 0.3, pad.center.y + 0.7);
        let laid = ecad_core::Track::new(layer, 0.21, vec![pad.center, end]);
        let page = &mut routed.drawing.pages[0];
        page.board.as_mut().unwrap().tracks.push(laid.clone());

        let out = with_copper(&text, &routed.drawing, &routed.footprints, &[]).unwrap();
        // Only one line is new, on the pad's net, and it comes back in place.
        let added: Vec<&str> = out.lines().filter(|l| l.contains("(width 0.21)")).collect();
        assert_eq!(added.len(), 1, "{name}: {added:?}");
        assert_eq!(
            added[0].contains(&format!("(net \"{net}\")")),
            netted,
            "{name}: {added:?}"
        );
        let back = import_board(&out, name).unwrap();
        let (was, now) = (board(&routed), board(&back));
        assert_eq!(was.tracks.len(), now.tracks.len());
        assert_eq!(was.vias.len(), now.vias.len());
        assert!(now.tracks.iter().any(|t| {
            t.layer == laid.layer
                && t.points
                    .iter()
                    .zip(&laid.points)
                    .all(|(a, b)| a.distance(*b) < 1e-5)
        }));

        // A part moved since is refused: the file still has it where it was.
        let page = &mut routed.drawing.pages[0];
        page.board.as_mut().unwrap().placements[0].offset.x += 1.0;
        assert!(with_copper(&text, &routed.drawing, &routed.footprints, &[]).is_err());
    }
}

#[test]
fn copper_drawn_in_a_footprint_is_copper_on_no_net_clear_of_its_pads() {
    let smd = |number: u32, x: f64, net: &str| {
        format!(
            "(pad \"{number}\" smd rect (at {x} 0) (size 0.5 0.5) (layers \"F.Cu\") (net \"{net}\"))"
        )
    };
    let placed = |reference: &str, layer: &str, at: (f64, f64), body: &str| {
        format!(
            "(footprint \"Test:{reference}\" (layer \"{layer}\") (at {} {}) (property \"Reference\" \"{reference}\" (at 0 0) (layer \"F.SilkS\")) {body})",
            at.0, at.1
        )
    };
    let line = |from: f64, to: f64, layer: &str| {
        format!("(fp_line (start {from} 0) (end {to} 0) (stroke (width 0.2) (type solid)) (layer \"{layer}\"))")
    };
    let import = board_with(&format!(
        "{}{}{}{}",
        one_pad("R1", (3.0, 3.0), "ANT"),
        // An antenna: a line away from its pad.
        placed("AE1", "F.Cu", (10.0, 10.0), &(smd(1, 0.0, "ANT") + &line(0.0, 5.0, "F.Cu"))),
        // A net tie: all of its drawing is by its pads.
        placed("NT1", "F.Cu", (10.0, 5.0), &(smd(1, 0.0, "A") + &smd(2, 1.0, "B") + &line(0.0, 1.0, "F.Cu"))),
        // A logo with no pads, on the bottom.
        placed("G1", "B.Cu", (5.0, 15.0), "(fp_poly (pts (xy 0 0) (xy 2 0) (xy 2 1) (xy 0 1)) (stroke (width 0) (type solid)) (fill solid) (layer \"B.Cu\"))"),
    ));
    let copper = BoardCopper::new(&import.drawing, &import.footprints);
    let of = |reference: &str| {
        let own = copper.pads.iter().filter(|p| p.reference == reference);
        own.cloned().collect::<Vec<_>>()
    };
    let antenna = of("AE1");
    assert_eq!(antenna.len(), 2);
    let (pad, drawn) = (&antenna[0], &antenna[1]);
    assert!(pad.net.is_some() && drawn.net.is_none() && drawn.number == 0);
    // Its line starts 0.5 mm from the pad's edge and goes on to its end.
    let along = |x: f64| {
        let p = Pt::new(pad.center.x + x, pad.center.y);
        drawn.distance_to_segment(p, p)
    };
    assert!((along(0.25) - 0.5).abs() < 5e-3, "{}", along(0.25));
    assert!(along(1.0) < 1e-9 && along(4.9) < 1e-9 && along(5.2) > 0.05);
    assert_eq!(of("NT1").len(), 2);
    let logo = of("G1");
    assert_eq!(logo.len(), 1);
    assert!(logo[0].bottom && logo[0].net.is_none());
    has_note(&import, "copper drawn in them");
}

#[test]
fn a_pads_own_clearance_comes_in_but_for_a_net_ties() {
    let pad = |name: &str, kind: &str, x: f64, more: &str| {
        let drill = if kind == "smd" { "" } else { "(drill 1)" };
        format!(
            "(pad \"{name}\" {kind} circle (at {x} 0) (size 1 1) {drill} (layers \"*.Cu\") {more})"
        )
    };
    let part = |reference: &str, y: f64, body: &str| {
        format!(
            "(footprint \"Test:{reference}\" (layer \"F.Cu\") (at 5 {y}) (property \"Reference\" \"{reference}\" (at 0 0) (layer \"F.SilkS\")) {body})"
        )
    };
    let body = [
        part(
            "H1",
            2.0,
            &(pad("", "np_thru_hole", 0.0, "(clearance 1.5)")
                + &pad("1", "smd", 3.0, "(clearance 0)")
                + &pad("2", "smd", 6.0, "")),
        ),
        // The footprint's, for its pads with none.
        part(
            "J1",
            5.0,
            &("(clearance 0.3)".to_string()
                + &pad("1", "smd", 0.0, "")
                + &pad("2", "smd", 3.0, "(clearance 0.1)")),
        ),
        // Pads 1 and 2 are joined on purpose, 3 isn't.
        part(
            "NT1",
            8.0,
            &("(clearance 0.4) (net_tie_pad_groups \"1, 2\")".to_string()
                + &pad("1", "smd", 0.0, "")
                + &pad("2", "smd", 1.0, "(clearance 0.6)")
                + &pad("3", "smd", 4.0, "")),
        ),
    ]
    .concat();
    let own = |import: &BoardImport, reference: &str| {
        let copper = BoardCopper::new(&import.drawing, &import.footprints);
        let pads = copper.pads.iter().filter(|p| p.reference == reference);
        pads.map(|p| p.clearance).collect::<Vec<_>>()
    };
    let import = board_with(&body);
    assert_eq!(own(&import, "H1"), [Some(1.5), Some(0.0), None]);
    assert_eq!(own(&import, "J1"), [Some(0.3), Some(0.1)]);
    assert_eq!(own(&import, "NT1"), [None, None, Some(0.4)]);

    // Before KiCad 9 a clearance of 0 was none.
    let old = format!(
        r#"(kicad_pcb (version 20221018)
        (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (44 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 20 12) (layer "Edge.Cuts"))
        {body})"#
    );
    let old = import_board(&old, "old").unwrap();
    assert_eq!(own(&old, "H1"), [Some(1.5), None, None]);

    // A footprint file's too.
    let text = r#"(footprint "Hole" (version 20241229) (clearance 0.2)
        (pad "" np_thru_hole circle (at 0 0) (size 3 3) (drill 3) (layers "*.Cu") (clearance 1.2))
        (pad "1" smd rect (at 5 0) (size 1 1) (layers "F.Cu")))"#;
    let footprint = ecad_core::kicad::import_footprint(text).unwrap();
    let own: Vec<_> = footprint.pads.iter().map(|p| p.clearance).collect();
    assert_eq!(own, [Some(1.2), Some(0.2)]);
}
