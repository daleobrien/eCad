//! Boards written as KiCad ones (`kicad::export_board`) and read back by the
//! importer, whose conventions `kicad_board.rs` checks: every pad, track,
//! via, hole and pour must be where it was and on the net it was.

use std::collections::BTreeMap;

use ecad_core::kicad::{export_board, import_board, BoardImport};
use ecad_core::net_props::{BaseClass, NetProps};
use ecad_core::rules::{guessed_base, net_rules, FabLimits};
use ecad_core::{Board, BoardCopper, CopperLayer, Netlist, Pt, Track};

fn fixture(name: &str) -> BoardImport {
    let path = format!("{}/tests/fixtures/kicad/{name}", env!("CARGO_MANIFEST_DIR"));
    import_board(&std::fs::read_to_string(path).unwrap(), name).unwrap()
}

fn board(import: &BoardImport) -> &Board {
    import.drawing.pages[0].board.as_ref().unwrap()
}

fn board_mut(import: &mut BoardImport) -> &mut Board {
    import.drawing.pages[0].board.as_mut().unwrap()
}

/// `import` written and read again.
fn again(import: &BoardImport) -> BoardImport {
    let made = export_board(&import.drawing, &import.footprints).unwrap();
    import_board(&made.text, "again").unwrap_or_else(|e| panic!("{e:#}\n{}", made.text))
}

fn micron(p: Pt) -> (i64, i64) {
    ((p.x * 1e3).round() as i64, (p.y * 1e3).round() as i64)
}

/// Every pad by where it is and what it is, with its net, and how many alike.
fn pads(import: &BoardImport) -> BTreeMap<String, usize> {
    let copper = BoardCopper::new(&import.drawing, &import.footprints);
    let netlist = Netlist::new(&import.drawing);
    let mut out = BTreeMap::new();
    for pad in &copper.pads {
        // A net of one pad is no net to a schematic, so it has no name to keep.
        let net = pad.net.map(|n| &netlist.nets[n]);
        let net = net.filter(|n| n.pins.len() > 1).map(|n| n.name.as_str());
        let corners = pad.corners.map(|c| {
            let mut c = c.map(micron);
            c.sort();
            c
        });
        let about = format!(
            "{}.{} {:?} hole {:?} {:?} {:?} {corners:?} {:?} layers {:x} bottom {} drill {:?} {net:?}",
            pad.reference,
            pad.number,
            micron(pad.center),
            micron(pad.hole),
            pad.shape,
            pad.polygon.len(),
            pad.unplated,
            pad.layers,
            pad.bottom,
            pad.drill,
        );
        *out.entry(about).or_default() += 1;
    }
    out
}

/// Every straight piece of track, and every via.
fn copper(board: &Board) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for track in &board.tracks {
        for (a, b) in track.segments() {
            let (a, b) = (micron(a), micron(b));
            out.push(format!(
                "{:?} {:?} {:?} {}",
                track.layer,
                a.min(b),
                a.max(b),
                track.width
            ));
        }
    }
    for via in &board.vias {
        out.push(format!(
            "via {:?} {} {} {:?}",
            micron(via.at),
            via.diameter,
            via.drill,
            via.span
        ));
    }
    out.sort();
    out
}

/// The corners of the outline and then of each hole, with their bends.
/// Either way round, and from any corner.
fn edges(board: &Board) -> Vec<Vec<((i64, i64), i64)>> {
    let holes = board.cutouts.iter().map(|c| c.corners());
    let mut out: Vec<_> = std::iter::once(board.corners())
        .chain(holes)
        .map(|corners| {
            let bend = |b: f64| (b.abs() * 1e3).round() as i64;
            let mut ring: Vec<_> = corners.iter().map(|c| (micron(c.at), 0)).collect();
            ring.sort();
            let mut bends: Vec<_> = corners.iter().map(|c| ((0, 0), bend(c.bend))).collect();
            bends.sort();
            ring.extend(bends);
            ring
        })
        .collect();
    // The holes in any order.
    out[1..].sort();
    out
}

#[test]
fn a_board_comes_back_as_it_was() {
    for name in [
        "bga.kicad_pcb",
        "bottom.kicad_pcb",
        "crossed.kicad_pcb",
        "four_layer.kicad_pcb",
        "kicad5.kicad_pcb",
        "kicad10.kicad_pcb",
        "ladder.kicad_pcb",
        "outline.kicad_pcb",
        "stitching.kicad_pcb",
        "two_parts.kicad_pcb",
        "zones.kicad_pcb",
    ] {
        let was = fixture(name);
        let now = again(&was);
        assert_eq!(pads(&was), pads(&now), "{name}");
        let (a, b) = (board(&was), board(&now));
        assert_eq!(copper(a), copper(b), "{name}");
        assert_eq!(a.layer_count, b.layer_count, "{name}");
        assert_eq!(a.thickness, b.thickness, "{name}");
        assert_eq!(edges(a), edges(b), "{name}");
        let keepouts = |b: &Board| -> Vec<_> {
            let all = b.keepouts.iter();
            all.map(|k| {
                let at: Vec<_> = k.outline.iter().map(|p| micron(*p)).collect();
                (
                    k.name.clone(),
                    at,
                    k.layer,
                    [k.tracks, k.vias, k.pours, k.parts],
                )
            })
            .collect()
        };
        assert_eq!(keepouts(a), keepouts(b), "{name}");
        // As joined up as it was, going by the fill in the file.
        let open = |import: &BoardImport, fills| {
            BoardCopper::with_fills(&import.drawing, &import.footprints, Some(fills))
                .unrouted()
                .len()
        };
        let own = ecad_core::pour::fill_board(&was.drawing, &was.footprints);
        assert_eq!(open(&was, &own), open(&now, &now.fills), "{name}");
    }
}

#[test]
fn a_pour_is_written_as_ecad_fills_it() {
    let was = fixture("zones.kicad_pcb");
    let own = ecad_core::pour::fill_board(&was.drawing, &was.footprints);
    let now = again(&was);
    assert_eq!(own.len(), now.fills.len());
    // Or KiCad takes the fills for an old kind, drawn with a thick line, and
    // changes them.
    let text = export_board(&was.drawing, &was.footprints).unwrap().text;
    let count = |what: &str| text.matches(what).count();
    assert_eq!(count("(filled_areas_thickness no)"), count("\t(zone "));
    for (a, b) in own.iter().zip(&now.fills) {
        assert_eq!(a.layer, b.layer);
        assert_eq!(a.shapes.len(), b.shapes.len());
        // In the same places, looked at every half millimetre.
        let r = board(&now).outline_bounds();
        for i in 0..(r.w * 2.0) as i32 {
            for j in 0..(r.h * 2.0) as i32 {
                let p = Pt::new(0.137 + i as f64 / 2.0, 0.211 + j as f64 / 2.0);
                assert_eq!(a.contains(p), b.contains(p), "{p:?}");
            }
        }
    }
}

#[test]
fn a_part_keeps_its_labels_on_either_side() {
    let mut was = fixture("two_parts.kicad_pcb");
    board_mut(&mut was).placements[0].side = Some(CopperLayer::Bottom);
    board_mut(&mut was).placements[0].rotation = 0.7;
    board_mut(&mut was).placements[0].hide_reference = true;
    let now = again(&was);
    assert_eq!(pads(&was), pads(&now));
    let references = |import: &BoardImport| {
        let parts = import.drawing.pages.iter().flat_map(|p| &p.parts);
        let mut out: Vec<(String, String)> = parts
            .filter_map(|p| p.info.as_ref())
            .map(|i| (i.reference(), i.value.clone()))
            .collect();
        out.sort();
        out
    };
    assert_eq!(references(&was), references(&now));
}

#[test]
fn rounded_corners_are_written_as_arcs() {
    let mut was = fixture("ladder.kicad_pcb");
    let at = [(1.0, 1.0), (4.0, 1.0), (4.0, 4.0)].map(|(x, y)| Pt::new(x, y));
    let bent = Track::new(CopperLayer::Top, 0.25, at.to_vec());
    board_mut(&mut was).tracks = vec![bent];
    let arcs = |import: &BoardImport| {
        let made = export_board(&import.drawing, &import.footprints).unwrap();
        made.text.matches("\t(arc ").count()
    };
    assert_eq!(arcs(&was), 0);
    board_mut(&mut was).round_corners = true;
    assert_eq!(arcs(&was), 1);
}

/// Each named net's width and gap, as worked out on the board.
fn rules(import: &BoardImport) -> BTreeMap<String, (f64, f64)> {
    let netlist = Netlist::new(&import.drawing);
    let named = netlist.nets.iter().filter(|net| net.is_named);
    named
        .map(|net| {
            let guess = guessed_base(&import.drawing, net);
            let rules = net_rules(&import.drawing, board(import), &net.name, guess);
            let both = (rules.track_width.value, rules.clearance.value);
            (net.name.clone(), both)
        })
        .collect()
}

#[test]
fn the_rules_come_back_from_the_project_file() {
    let mut was = fixture("crossed.kicad_pcb");
    let names: Vec<String> = rules(&was).into_keys().collect();
    assert!(names.len() >= 2, "{names:?}");
    let board = board_mut(&mut was);
    board.fab = ecad_core::rules::Fab::Custom;
    board.fab_limits = FabLimits {
        track: 0.13,
        gap: 0.14,
        pad_gap: 0.14,
        via_gap: 0.14,
        hole_track: 0.14,
        bare_hole: Some(0.3),
        plated_hole: None,
        drill: 0.25,
        via_diameter: 0.5,
        ring: 0.12,
        hole_gap: 0.4,
        edge: 0.35,
    };
    (board.track_width, board.clearance) = (0.22, 0.17);
    // One in a class of its own, and one with a width and gap by hand.
    let class = was.drawing.add_net_class(BaseClass::Signal);
    was.drawing.net_classes[0].track_width = Some(0.6);
    let set = |drawing: &mut ecad_core::Drawing, name: &str, props: NetProps| {
        drawing.set_net_props(name, props);
    };
    let (one, other) = (&names[0], &names[1]);
    let by_class = NetProps {
        class: Some(class.clone()),
        ..NetProps::default()
    };
    set(&mut was.drawing, one, by_class);
    let by_hand = NetProps {
        class: Some(class),
        track_width: Some(0.8),
        clearance: Some(0.5),
        ..NetProps::default()
    };
    set(&mut was.drawing, other, by_hand);
    assert_eq!(rules(&was)[one], (0.6, 0.17));
    assert_eq!(rules(&was)[other], (0.8, 0.5));

    let made = export_board(&was.drawing, &was.footprints).unwrap();
    // The app and the server write the same file, so neither takes the
    // other's for somebody else's: every build's keys are in order.
    for line in ["bus_width", "clearance", "name", "track_width"].windows(2) {
        let at = |key: &str| made.project.find(&format!("\"{key}\"")).unwrap();
        assert!(at(line[0]) < at(line[1]), "{line:?}");
    }
    let mut now = import_board(&made.text, "again").unwrap();
    now.add_rules(&made.project, None).unwrap();
    assert_eq!(rules(&was), rules(&now));
    let (a, b) = (self::board(&was).limits(), self::board(&now).limits());
    // KiCad's one gap from holes is for plated ones too.
    let b = FabLimits {
        plated_hole: None,
        ..b
    };
    assert_eq!(a, b);
    assert_eq!(self::board(&now).track_width, 0.22);
    assert_eq!(self::board(&now).clearance, 0.17);
}

#[test]
fn the_gap_from_holes_is_a_bare_ones_unless_a_vias_ring_is_thinner() {
    let gap = |layers: u32, typed: Option<f64>| {
        let mut was = fixture("crossed.kicad_pcb");
        let board = board_mut(&mut was);
        board.fab = ecad_core::rules::Fab::Jlcpcb;
        board.layer_count = layers;
        board.clearance = 0.2;
        if typed.is_some() {
            board.fab_limits = FabLimits {
                bare_hole: typed,
                ..board.limits()
            };
            board.fab = ecad_core::rules::Fab::Custom;
        }
        let made = export_board(&was.drawing, &was.footprints).unwrap();
        let project: serde_json::Value = serde_json::from_str(&made.project).unwrap();
        project["board"]["design_settings"]["rules"]["min_hole_clearance"]
            .as_f64()
            .unwrap()
    };
    // Not typed, it's the plated holes' 0.28 mm, as tracks and pours keep.
    assert_eq!(gap(2, None), 0.28);
    // The smaller via four layers allow has a 0.075 mm ring, 0.2 mm from a track.
    assert_eq!(gap(4, None), 0.275);
    assert_eq!(gap(2, Some(0.4)), 0.4);
}

#[test]
fn a_part_with_no_footprint_is_left_out_and_said() {
    let was = fixture("two_parts.kicad_pcb");
    let made = export_board(&was.drawing, &Default::default()).unwrap();
    assert!(!made.text.contains("(footprint "));
    assert!(made.notes.iter().any(|n| n.contains("parts are left out")));
}

#[test]
fn a_drawing_with_no_board_is_refused() {
    assert!(export_board(&Default::default(), &Default::default()).is_err());
}
