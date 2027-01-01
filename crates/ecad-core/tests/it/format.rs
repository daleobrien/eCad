//! The file format over time: a saved file from each version and revision
//! (`tests/fixtures`) opens and saves again unchanged, and fields this app
//! doesn't know — from a newer eCad — are kept when saving.

use ecad_core::document::{
    inspect, load_drawing_noted, read_drawing, write_drawing, DRAWING_REVISION, DRAWING_VERSION,
};
use ecad_core::model::{Drawing, Part, Primitive};
use ecad_core::net_props::BaseClass;
use ecad_core::net_tints::NetColours;
use ecad_core::{gzip, PrimitiveKind, Pt};
use serde_json::{json, Value};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).unwrap()
}

/// The JSON of a saved file.
fn saved_json(bytes: &[u8]) -> Value {
    serde_json::from_slice(&gzip::unwrap(bytes).unwrap()).unwrap()
}

/// Open a file, save it, and open that: the same drawing both times, and
/// the save is at the current version and revision.
fn round_trips(name: &str) -> ecad_core::Drawing {
    let drawing = read_drawing(&fixture(name)).unwrap();
    let saved = write_drawing(&drawing).unwrap();
    let info = inspect(&saved).unwrap();
    assert_eq!(
        (info.version, info.revision),
        (DRAWING_VERSION, DRAWING_REVISION)
    );
    assert_eq!(read_drawing(&saved).unwrap(), drawing, "{name}");
    drawing
}

#[test]
fn a_version_one_swift_drawing_opens() {
    let drawing = round_trips("drawing-v1.json");
    let wire = &drawing.pages[0].parts[0].items[0];
    assert_eq!(wire.kind, PrimitiveKind::Wire);
    assert_eq!(wire.line_width, 0.5);
    // The old in-body version number isn't kept as a field.
    assert!(drawing.extra.is_empty());
}

#[test]
fn a_version_two_drawing_from_before_revisions_opens() {
    let drawing = round_trips("drawing-v2.json");
    assert_eq!(inspect(&fixture("drawing-v2.json")).unwrap().revision, 0);
    let info = drawing.pages[0].parts[0].info.as_ref().unwrap();
    assert_eq!(info.reference(), "U1");
    assert!(drawing.nets.is_empty() && !drawing.hop_overs);
}

#[test]
fn revision_one_keeps_net_properties_units_and_currents() {
    let drawing = round_trips("drawing-v2-r1.json");
    assert!(drawing.hop_overs);
    assert_eq!(drawing.net_props("+3V3").current, Some(0.5));
    assert_eq!(drawing.net_classes[0].name, "Motor");
    assert_eq!(drawing.net_colours, NetColours::ByClass);
    let part = &drawing.pages[0].parts[0];
    assert_eq!(part.unit.as_ref().unwrap().number, 1);
    assert_eq!(part.items[0].current, Some(0.015));
    assert_eq!(part.info.as_ref().unwrap().field("current"), Some("15 mA"));
}

#[test]
fn revision_two_keeps_waivers() {
    let drawing = round_trips("drawing-v2-r2.json");
    let waiver = drawing.waiver("unconnected:U1-2").unwrap();
    assert_eq!(waiver.reason, "Spare input, tied low in firmware");
}

#[test]
fn revision_three_keeps_pour_outlines_and_settings() {
    let drawing = round_trips("drawing-v2-r3.json");
    let board = drawing.pages[0].board.as_ref().unwrap();
    let (ground, power) = (&board.zones[0], &board.zones[1]);
    assert!(ground.outline.is_empty() && ground.priority.is_none());
    assert_eq!(power.outline.len(), 4);
    assert_eq!(power.priority, Some(3));
    assert_eq!((power.gap, power.spoke), (Some(0.4), Some(0.35)));
    assert!(power.keep_islands);
}

#[test]
fn revision_four_keeps_laid_wires() {
    let drawing = round_trips("drawing-v2-r4.json");
    let wire = drawing.pages[0].parts.last().unwrap();
    assert_eq!(wire.items[0].kind, PrimitiveKind::Wire);
    assert!(wire.items[0].laid);
}

#[test]
fn revision_five_keeps_laid_routes_and_class_styles() {
    let drawing = round_trips("drawing-v2-r5.json");
    let board = drawing.pages[0].board.as_ref().unwrap();
    let route = &board.routes[0];
    assert_eq!(route.legs.len(), 2);
    assert_eq!(route.legs[0].wraps.len(), 2);
    assert_eq!(route.tracks.len(), 2);
    assert_eq!(route.vias.len(), 1);
    assert!(route.from_pad.is_some());
    assert_eq!(
        ecad_core::rules::class_style(&drawing, "Clock"),
        ecad_core::band::Style::AnyAngle
    );
}

#[test]
fn revision_six_keeps_buses() {
    let drawing = round_trips("drawing-v2-r6.json");
    let netlist = ecad_core::netlist::Netlist::new(&drawing);
    let buses = ecad_core::bus::buses(&drawing, &netlist);
    assert_eq!(buses.len(), 1);
    assert_eq!(buses[0].members.len(), 8);
    assert_eq!(buses[0].used(), ["D3"]);
}

#[test]
fn revision_seven_keeps_interface_ports() {
    let drawing = round_trips("drawing-v2-r7.json");
    let info = drawing.pages[0].parts[0].info.as_ref().unwrap();
    let port = &info.ports[0];
    assert_eq!((port.name.as_str(), port.kind.as_str()), ("I2C1", "I2C"));
    assert_eq!(port.pins[0].role, "SDA");
    assert_eq!(port.pins[1].pin, 2);
}

#[test]
fn a_library_part_keeps_its_ports_at_part_revision_two() {
    use ecad_core::document::{read_part, write_part};
    let drawing = read_drawing(&fixture("drawing-v2-r7.json")).unwrap();
    let part = drawing.pages[0].parts[0].clone();
    let saved = write_part(&part).unwrap();
    assert_eq!(read_part(&saved).unwrap().info, part.info);
}

#[test]
fn revision_eight_keeps_what_parts_know() {
    use ecad_core::knowledge::What;
    let drawing = round_trips("drawing-v2-r8.json");
    let facts = &drawing.pages[0].parts[0].info.as_ref().unwrap().facts;
    assert_eq!(facts.len(), 4);
    assert_eq!(
        facts[0].what,
        What::Decoupling {
            farads: 1e-7,
            within: Some(2.0)
        }
    );
    assert_eq!(facts[0].source, "Datasheet 8.1");
    assert_eq!(facts[1].what, What::PullUp { ohms: Some(1e4) });
    assert_eq!(facts[1].source, "");
    assert_eq!(
        facts[2].what,
        What::Rated {
            min: Some(-0.3),
            max: 3.6
        }
    );
    assert_eq!(facts[3].pins, [1]);
}

#[test]
fn a_library_part_keeps_its_facts_at_part_revision_three() {
    use ecad_core::document::{read_part, write_part};
    let drawing = read_drawing(&fixture("drawing-v2-r8.json")).unwrap();
    let part = drawing.pages[0].parts[0].clone();
    let saved = write_part(&part).unwrap();
    assert_eq!(read_part(&saved).unwrap().info, part.info);
}

#[test]
fn revision_nine_keeps_load_capacitors() {
    use ecad_core::knowledge::What;
    let drawing = round_trips("drawing-v2-r9.json");
    let facts = &drawing.pages[0].parts[0].info.as_ref().unwrap().facts;
    assert_eq!(facts[4].what, What::Load { farads: 1.2e-11 });
    assert_eq!(facts[4].pins, [2, 3]);
    assert_eq!(facts[4].source, "Crystal 6.3");
}

#[test]
fn revision_ten_keeps_a_pairs_gap() {
    let drawing = round_trips("drawing-v2-r10.json");
    let dp = drawing.net_props("USB_DP");
    assert_eq!(dp.pair_with.as_deref(), Some("USB_DM"));
    assert_eq!(dp.pair_gap, Some(0.15));
    assert_eq!(drawing.net_props("USB_DM").pair_gap, None);
}

#[test]
fn revision_eleven_keeps_a_nets_shortest_length() {
    let drawing = round_trips("drawing-v2-r11.json");
    let dq = drawing.net_props("DQ0");
    assert_eq!(dq.length, Some(60.0));
    assert_eq!(dq.min_length, Some(45.0));
}

#[test]
fn revision_twelve_keeps_teardrops_on() {
    let drawing = round_trips("drawing-v2-r12.json");
    let page = drawing.board_page_index().unwrap();
    assert!(drawing.pages[page].board.as_ref().unwrap().teardrops);
    // Off is left out of the file.
    let off = serde_json::to_string(&ecad_core::Board::default()).unwrap();
    assert!(!off.contains("teardrops"));
}

#[test]
fn revision_thirteen_keeps_a_blind_vias_span() {
    use ecad_core::board::ViaKind;
    use ecad_core::CopperLayer;
    let drawing = round_trips("drawing-v2-r13.json");
    let page = drawing.board_page_index().unwrap();
    let vias = &drawing.pages[page].board.as_ref().unwrap().vias;
    assert_eq!(vias[0].span, None);
    assert_eq!(
        vias[1].span,
        Some([CopperLayer::Top, CopperLayer::Inner(1)])
    );
    assert_eq!(vias[1].kind(), ViaKind::Blind);
}

#[test]
fn revision_fourteen_keeps_blocks_and_their_copies() {
    let drawing = round_trips("drawing-v2-r14.json");
    let block = &drawing.blocks[0];
    assert_eq!(block.name, "Pull-up");
    assert_eq!(block.parts.len(), 1);
    let layout = block.layout.as_ref().unwrap();
    assert_eq!((layout.placements.len(), layout.tracks.len()), (1, 1));
    assert_eq!(layout.placements[0].part, block.parts[0].id);
    let member = drawing.pages[0].parts.last().unwrap().block.unwrap();
    assert_eq!(member.block, block.id);
    assert_eq!(member.from, block.parts[0].id);
    assert_eq!(member.offset, ecad_core::Pt::new(10.0, 30.0));
    // A part of no block, and a drawing with none, say nothing of them.
    assert!(drawing.pages[0].parts[0].block.is_none());
    let none = serde_json::to_string(&ecad_core::Drawing::default()).unwrap();
    assert!(!none.contains("blocks"));
}

#[test]
fn revision_fifteen_keeps_a_blocks_settings_and_choices() {
    let drawing = round_trips("drawing-v2-r15.json");
    let block = &drawing.blocks[0];
    let output = &block.settings[0];
    assert_eq!(output.name, "Output");
    assert_eq!(output.choices.len(), 2);
    assert_eq!(output.choices[1].values[&block.parts[0].id], "4k7");
    let copy = drawing.pages[0].parts.last().unwrap().block.unwrap().copy;
    assert_eq!(ecad_core::blocks::chosen_index(block, copy, 0), 1);
}

#[test]
fn revision_sixteen_keeps_which_copies_are_folded() {
    let drawing = round_trips("drawing-v2-r16.json");
    let block = &drawing.blocks[0];
    let copy = drawing.pages[0].parts.last().unwrap().block.unwrap().copy;
    assert!(block.folded.contains(&copy));
    assert!(ecad_core::blocks::is_folded(&drawing, block.id, copy));
}

#[test]
fn revision_seventeen_keeps_variants_and_the_one_chosen() {
    use ecad_core::variants;
    let drawing = round_trips("drawing-v2-r17.json");
    assert_eq!(drawing.variants.len(), 2);
    assert_eq!(drawing.variant.as_deref(), Some("Lite"));
    let parts = &drawing.pages[0].parts;
    // U1's units are one part: off in Lite. R2 takes 4k7.
    assert!(!variants::fitted(&drawing, &parts[0]));
    assert_eq!(variants::value(&drawing, parts.last().unwrap()), "4k7");
    assert!(variants::fitted(&drawing, parts.last().unwrap()));
}

#[test]
fn swappable_pins_and_swaps_to_review_load_at_revision_eighteen() {
    use ecad_core::swaps;
    let drawing = round_trips("drawing-v2-r18.json");
    let r2 = drawing.pages[0].parts.last().unwrap();
    assert_eq!(r2.info.as_ref().unwrap().swaps, vec![vec![1, 2]]);
    assert!(swaps::has_own_sets(&drawing, r2.id));
    assert_eq!(drawing.swapped.len(), 1);
    assert_eq!(drawing.swapped[0].pins, [1, 2]);
    assert_eq!(drawing.swapped[0].text, "R2: pins 1 and 2 swapped");
}

#[test]
fn a_locked_placement_loads_at_revision_nineteen() {
    let drawing = round_trips("drawing-v2-r19.json");
    let board = drawing.pages[0].board.as_ref().unwrap();
    let placement = board.placements.last().unwrap();
    assert!(placement.locked);
    assert_eq!(placement.footprint, "R_0805");
}

#[test]
fn keep_outs_load_at_revision_twenty() {
    use ecad_core::CopperLayer;
    let drawing = round_trips("drawing-v2-r20.json");
    let board = drawing.pages[0].board.as_ref().unwrap();
    let [antenna, hole] = board.keepouts.as_slice() else {
        panic!("{:?}", board.keepouts);
    };
    assert_eq!(antenna.name, "Antenna");
    assert_eq!(antenna.layer, None);
    assert!(antenna.tracks && antenna.vias && antenna.pours && !antenna.parts);
    assert_eq!(antenna.outline.len(), 4);
    assert_eq!(hole.layer, Some(CopperLayer::Bottom));
    assert!(!hole.tracks && hole.vias && !hole.pours && hole.parts);
    // An older board has none.
    let older = read_drawing(&fixture("drawing-v2-r19.json")).unwrap();
    assert!(older.pages[0].board.as_ref().unwrap().keepouts.is_empty());
}

#[test]
fn a_via_keeps_its_net_at_revision_twenty_one() {
    let drawing = round_trips("drawing-v2-r21.json");
    let board = drawing.pages[0].board.as_ref().unwrap();
    let nets: Vec<Option<&str>> = board.vias.iter().map(|v| v.net.as_deref()).collect();
    assert_eq!(nets, vec![Some("GND"), None]);
    // An older board's vias have none.
    let older = read_drawing(&fixture("drawing-v2-r20.json")).unwrap();
    let older = older.pages[0].board.as_ref().unwrap();
    assert!(older.vias.iter().all(|v| v.net.is_none()));
}

#[test]
fn a_library_part_keeps_its_load_capacitors_at_part_revision_four() {
    use ecad_core::document::{read_part, write_part, PART_REVISION};
    let drawing = read_drawing(&fixture("drawing-v2-r9.json")).unwrap();
    let part = drawing.pages[0].parts[0].clone();
    let saved = write_part(&part).unwrap();
    assert_eq!(inspect(&saved).unwrap().revision, PART_REVISION);
    assert_eq!(PART_REVISION, 5);
    assert_eq!(read_part(&saved).unwrap().info, part.info);
}

#[test]
fn fields_from_a_newer_ecad_are_kept_when_saving() {
    let mut file = saved_json(&fixture("drawing-v2-r1.json"));
    file["revision"] = json!(99);
    let body = &mut file["body"];
    body["future_drawing"] = json!({"buses": ["D[0..7]"]});
    body["pages"][0]["future_page"] = json!(true);
    body["pages"][0]["parts"][0]["future_part"] = json!(1);
    body["pages"][0]["parts"][0]["info"]["future_info"] = json!("x");
    body["pages"][0]["parts"][0]["items"][0]["future_item"] = json!([1, 2]);
    let bytes = serde_json::to_vec(&file).unwrap();

    let drawing = read_drawing(&bytes).unwrap();
    let saved = saved_json(&write_drawing(&drawing).unwrap());
    let body = &saved["body"];
    assert_eq!(body["future_drawing"], json!({"buses": ["D[0..7]"]}));
    assert_eq!(body["pages"][0]["future_page"], json!(true));
    assert_eq!(body["pages"][0]["parts"][0]["future_part"], json!(1));
    assert_eq!(
        body["pages"][0]["parts"][0]["info"]["future_info"],
        json!("x")
    );
    assert_eq!(
        body["pages"][0]["parts"][0]["items"][0]["future_item"],
        json!([1, 2])
    );
    // What this app knows is still read as usual.
    assert_eq!(drawing.net_props("+3V3").current, Some(0.5));
}

#[test]
fn a_newer_revision_opens_with_a_note() {
    let dir = std::env::temp_dir().join(format!("ecad-format-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let current = dir.join("current.ecad");
    std::fs::write(&current, fixture("drawing-v2-r1.json")).unwrap();
    let (_, note) = load_drawing_noted(&current).unwrap();
    assert_eq!(note, None);

    let mut file = saved_json(&fixture("drawing-v2-r1.json"));
    file["version"] = json!(DRAWING_VERSION);
    file["revision"] = json!(DRAWING_REVISION + 1);
    let newer = dir.join("newer.ecad");
    std::fs::write(&newer, serde_json::to_vec(&file).unwrap()).unwrap();
    let (drawing, note) = load_drawing_noted(&newer).unwrap();
    assert!(note.unwrap().contains("newer eCad"));
    assert!(drawing.hop_overs);
    // An older version's revisions count apart: a version 2 file from its
    // last revision is no newer.
    let mut older = saved_json(&fixture("drawing-v2-r22.json"));
    older["revision"] = json!(22);
    let path = dir.join("older.ecad");
    std::fs::write(&path, serde_json::to_vec(&older).unwrap()).unwrap();
    assert_eq!(load_drawing_noted(&path).unwrap().1, None);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn footprint_revision_one_keeps_pad_notches() {
    use ecad_core::document::{read_footprint, write_footprint, FOOTPRINT_REVISION};
    let footprint = read_footprint(&fixture("footprint-v3-r1.json")).unwrap();
    let cuts = &footprint.pads[0].cuts;
    assert_eq!(cuts.len(), 1);
    assert_eq!(cuts[0].radius, 1.8);
    assert_eq!(cuts[0].at, ecad_core::Pt::new(1.725, 2.2));
    let saved = write_footprint(&footprint).unwrap();
    assert_eq!(inspect(&saved).unwrap().revision, FOOTPRINT_REVISION);
    assert_eq!(read_footprint(&saved).unwrap(), footprint);
    // A pad without notches doesn't write them.
    assert!(saved_json(&saved)["body"]["pads"][1].get("cuts").is_none());
}

#[test]
fn footprint_revision_two_keeps_a_pads_polygon() {
    use ecad_core::document::{read_footprint, write_footprint};
    let footprint = read_footprint(&fixture("footprint-v3-r2.json")).unwrap();
    assert_eq!(footprint.pads[0].polygon.len(), 5);
    assert_eq!(
        footprint.pads[0].polygon[3],
        ecad_core::Pt::new(0.0, -0.4),
        "from the pad's centre"
    );
    let saved = write_footprint(&footprint).unwrap();
    assert_eq!(read_footprint(&saved).unwrap(), footprint);
    // A plain pad doesn't write one, and one from before has none.
    assert!(saved_json(&saved)["body"]["pads"][2]
        .get("polygon")
        .is_none());
    let older = read_footprint(&fixture("footprint-v3-r1.json")).unwrap();
    assert!(older.pads.iter().all(|pad| pad.polygon.is_empty()));
}

#[test]
fn revision_five_of_version_three_keeps_its_footprints_polygon_pads() {
    let corners = |drawing: &ecad_core::Drawing| drawing.footprints["R_0805"].pads[0].polygon.len();
    assert_eq!(corners(&round_trips("drawing-v3-r5.json")), 4);
    assert_eq!(
        corners(&read_drawing(&fixture("drawing-v3-r4.json")).unwrap()),
        0
    );
}

#[test]
fn the_view_keeps_how_the_board_is_shown_and_the_open_cards() {
    use ecad_core::layer_view::LayerGroup;
    use ecad_core::model::{BoardShow, Cards, PourShade, ViewState};
    let mut drawing = read_drawing(&fixture("drawing-v2-r5.json")).unwrap();
    let board = BoardShow {
        bundle: false,
        congestion: true,
        router_ghost: true,
        pour_shade: PourShade::Faint,
        pour_hatched: true,
        from_below: true,
        active_layer: Some(ecad_core::BoardLayer::Copper(
            ecad_core::CopperLayer::Bottom,
        )),
        stitch_pitch: 2.5,
    };
    let cards = Cards {
        layers: true,
        layer_groups_folded: Some(vec![LayerGroup::Inner]),
        connections: false,
        connections_all: true,
        ..Cards::default()
    };
    drawing.view = Some(ViewState {
        board,
        cards: cards.clone(),
        ..ViewState::default()
    });
    let saved = write_drawing(&drawing).unwrap();
    let json = saved_json(&saved);
    assert_eq!(json["body"]["view"]["board"]["pour_shade"], json!("faint"));
    assert_eq!(json["body"]["view"]["board"]["pour_hatched"], json!(true));
    assert_eq!(
        json["body"]["view"]["cards"]["layer_groups_folded"],
        json!(["inner"])
    );
    let view = read_drawing(&saved).unwrap().view.unwrap();
    assert_eq!((view.board, view.cards), (board, cards));
    // A view saved before it shows the board as the app always did.
    let older: ViewState = serde_json::from_value(json!({"page": 0})).unwrap();
    assert!(older.board.bundle && !older.board.congestion);
    assert_eq!(older.board.pour_shade, PourShade::SeeThrough);
    assert!(!older.board.pour_hatched);
    assert_eq!(older.board.stitch_pitch, 5.0);
    assert_eq!(older.cards, Cards::default());
    assert!(older.cards.connections && older.cards.layer_groups_folded.is_none());
}

#[test]
fn the_text_form_reads_back_the_same_and_is_stable() {
    use ecad_core::document::write_drawing_text;
    let drawing = read_drawing(&fixture("drawing-v2-r22.json")).unwrap();
    let text = write_drawing_text(&drawing).unwrap();
    // Readable text, the envelope first.
    let shown = String::from_utf8(text.clone()).unwrap();
    assert!(
        shown.starts_with("{\n  \"format\": \"ecad.drawing\",\n  \"version\": "),
        "{}",
        &shown[..80]
    );
    assert_eq!(inspect(&text).unwrap().revision, DRAWING_REVISION);
    // Points on one line each.
    assert!(
        shown.contains("\"offset\": [10.0, 5.0]"),
        "points not inline"
    );
    // The same drawing back, and the same text again.
    let back = read_drawing(&text).unwrap();
    assert_eq!(back, drawing);
    assert_eq!(write_drawing_text(&back).unwrap(), text);
}

#[test]
fn a_saved_text_file_is_known_as_one() {
    use ecad_core::document::{is_text_file, save_drawing_as};
    let drawing = read_drawing(&fixture("drawing-v2-r22.json")).unwrap();
    let dir = std::env::temp_dir().join(format!("ecad-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.ecad");
    save_drawing_as(&drawing, &path, true).unwrap();
    assert!(is_text_file(&path));
    save_drawing_as(&drawing, &path, false).unwrap();
    assert!(!is_text_file(&path));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_drawing_keeps_its_footprints_at_revision_twenty_two() {
    let drawing = round_trips("drawing-v2-r22.json");
    let kept = &drawing.footprints["R_0805"];
    assert_eq!(kept.name, "R_0805");
    assert_eq!(kept.pads.len(), 2);
    // An older drawing keeps none of its own.
    let older = read_drawing(&fixture("drawing-v2-r21.json")).unwrap();
    assert!(older.footprints.is_empty());
}

#[test]
fn version_three_saves_each_shape_copies_share_once() {
    let drawing = round_trips("drawing-v3.json");
    let file = saved_json(&write_drawing(&drawing).unwrap());
    assert_eq!(file["version"], json!(3));
    let body = &file["body"];
    assert_eq!(body["shapes"].as_object().unwrap().len(), 2);
    // The three switches: drawn from one shape, as drawn, turned 30
    // degrees, and turned and flipped; each keeps its own reference.
    let parts = drawing.pages[0]
        .parts
        .iter()
        .filter(|p| p.info.as_ref().is_some_and(|info| info.prefix == "SW"));
    let references: Vec<String> = parts.map(|p| p.items[3].text.clone()).collect();
    assert_eq!(references, ["SW1", "SW2", "SW3"]);
    let saved: Vec<&Value> = body["pages"][0]["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["info"]["prefix"] == "SW")
        .collect();
    assert!(saved
        .iter()
        .all(|p| p.get("items").is_none() && p.get("shape").is_some()));
    assert_eq!(saved[1]["shape"]["rotation"], json!(30.0));
    // A version 2 drawing opens as it was: every part has its items.
    let older = read_drawing(&fixture("drawing-v2-r22.json")).unwrap();
    assert!(older.pages[0].parts.iter().all(|p| !p.items.is_empty()));
}

#[test]
fn revision_one_of_version_three_keeps_which_nets_may_narrow_at_pads() {
    let drawing = round_trips("drawing-v3-r1.json");
    assert_eq!(drawing.net_props("+3V3").narrow_ends, Some(false));
    assert_eq!(drawing.net_classes[0].narrow_ends, Some(true));
    let ground = drawing.class_rules[&BaseClass::Ground];
    assert_eq!(ground.narrow_ends, Some(false));
    // Said nowhere in an older drawing.
    let older = read_drawing(&fixture("drawing-v3.json")).unwrap();
    assert!(older.nets.values().all(|net| net.narrow_ends.is_none()));
    assert!(older.class_rules.values().all(|c| c.narrow_ends.is_none()));
}

#[test]
fn revision_two_of_version_three_keeps_vias_out_of_pads() {
    let in_pads = |drawing: &ecad_core::model::Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.as_ref().unwrap().vias_in_pads
    };
    assert!(!in_pads(&round_trips("drawing-v3-r2.json")));
    // An older drawing's vias may go in pads, as they always could.
    assert!(in_pads(
        &read_drawing(&fixture("drawing-v3-r1.json")).unwrap()
    ));
}

#[test]
fn revision_three_of_version_three_keeps_the_other_layers_in_grey() {
    use ecad_core::LayerMode;
    let mode = |drawing: &ecad_core::Drawing| {
        let view = drawing.view.clone().unwrap_or_default();
        LayerMode::from_saved(view.layer_mode, view.layer_grey)
    };
    let drawing = round_trips("drawing-v3-r3.json");
    assert_eq!(mode(&drawing), LayerMode::Grey);
    // Saved as dimmed too: an app from before knows no other word for it.
    let saved = saved_json(&write_drawing(&drawing).unwrap());
    assert_eq!(saved["body"]["view"]["layer_mode"], json!("dim"));
    assert_eq!(saved["body"]["view"]["layer_grey"], json!(true));
    // Each mode comes back as it was, and only grey says so.
    for kept in [
        LayerMode::Show,
        LayerMode::Dim,
        LayerMode::Grey,
        LayerMode::Hide,
    ] {
        let (mode, grey) = kept.to_saved();
        assert_eq!(LayerMode::from_saved(mode, grey), kept);
        assert_eq!(grey, kept == LayerMode::Grey);
        assert_ne!(mode, LayerMode::Grey);
    }
    let older = read_drawing(&fixture("drawing-v3-r2.json")).unwrap();
    assert_eq!(mode(&older), LayerMode::Show);
}

#[test]
fn revision_four_of_version_three_keeps_corners_rounded() {
    let rounded = |drawing: &ecad_core::model::Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.as_ref().unwrap().round_corners
    };
    assert!(rounded(&round_trips("drawing-v3-r4.json")));
    assert!(!rounded(
        &read_drawing(&fixture("drawing-v3-r3.json")).unwrap()
    ));
    // Sharp is left out of the file.
    let sharp = serde_json::to_string(&ecad_core::Board::default()).unwrap();
    assert!(!sharp.contains("round_corners"));
}

#[test]
fn drawing_version_three_revision_six_keeps_square_tracks() {
    use ecad_core::band::Style;
    use ecad_core::rules::class_style;
    let drawing = round_trips("drawing-v3-r6.json");
    assert_eq!(class_style(&drawing, "Ground"), Style::Square);
    assert_eq!(class_style(&drawing, "Clock"), Style::AnyAngle);
    let before = read_drawing(&fixture("drawing-v3-r5.json")).unwrap();
    assert_eq!(class_style(&before, "Ground"), Style::Diagonal);
}

#[test]
fn drawing_version_three_revision_seven_keeps_the_gap_to_a_bare_hole() {
    let limits = |drawing: &Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.as_ref().unwrap().fab_limits
    };
    let now = limits(&round_trips("drawing-v3-r7.json"));
    assert_eq!((now.bare_hole, now.to_bare_hole()), (Some(0.3), 0.3));
    // Not given, it's a plated hole's, and left out of the file.
    let before = limits(&read_drawing(&fixture("drawing-v3-r6.json")).unwrap());
    assert_eq!((before.bare_hole, before.to_bare_hole()), (None, 0.28));
    assert!(!serde_json::to_string(&before)
        .unwrap()
        .contains("bare_hole"));
}

#[test]
fn drawing_version_three_revision_eight_keeps_the_gap_to_a_plated_hole() {
    let limits = |drawing: &Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.as_ref().unwrap().fab_limits
    };
    let now = limits(&round_trips("drawing-v3-r8.json"));
    assert_eq!(now.plated_hole, Some(0.25));
    // Not given, there's none, and it's left out of the file.
    let before = limits(&read_drawing(&fixture("drawing-v3-r7.json")).unwrap());
    assert_eq!(before.plated_hole, None);
    assert!(!serde_json::to_string(&before)
        .unwrap()
        .contains("plated_hole"));
}

#[test]
fn drawing_version_three_revision_nine_keeps_a_pads_own_clearance() {
    let own = |drawing: &Drawing| {
        let pads = &drawing.footprints["R_0805"].pads;
        pads.iter().map(|p| p.clearance).collect::<Vec<_>>()
    };
    assert_eq!(own(&round_trips("drawing-v3-r9.json")), [None, Some(0.5)]);
    let older = read_drawing(&fixture("drawing-v3-r8.json")).unwrap();
    assert_eq!(own(&older), [None, None]);
}

#[test]
fn version_three_revision_ten_keeps_a_parts_hidden_labels() {
    let hidden = |drawing: &Drawing| {
        let board = drawing.pages[0].board.as_ref().unwrap();
        let placement = board.placements.last().unwrap();
        (placement.hide_reference, placement.hide_value)
    };
    assert_eq!(hidden(&round_trips("drawing-v3-r10.json")), (true, true));
    let older = read_drawing(&fixture("drawing-v3-r9.json")).unwrap();
    assert_eq!(hidden(&older), (false, false));
}

#[test]
fn version_three_revision_eleven_keeps_parts_not_to_pair() {
    use ecad_core::swaps;
    let drawing = round_trips("drawing-v3-r11.json");
    let [a, b] = drawing.unpaired[0];
    assert!(!swaps::is_paired(&drawing, b, a));
    let older = read_drawing(&fixture("drawing-v3-r10.json")).unwrap();
    assert!(older.unpaired.is_empty());
}

#[test]
fn version_three_revision_twelve_keeps_the_boards_text() {
    let texts = |drawing: &Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.as_ref().unwrap().texts.clone()
    };
    let drawing = round_trips("drawing-v3-r12.json");
    let [straight, bent] = &texts(&drawing)[..] else {
        panic!("two texts");
    };
    assert_eq!((straight.text.as_str(), straight.size), ("eCad v1.2", 1.5));
    assert!(straight.is_straight() && !straight.back);
    assert_eq!((bent.radius, bent.back), (-6.0, true));
    // What's usual isn't written, and a board from before has none.
    let saved = serde_json::to_value(straight).unwrap();
    for usual in ["rotation", "radius", "back"] {
        assert!(saved.get(usual).is_none(), "{usual}");
    }
    let older = read_drawing(&fixture("drawing-v3-r11.json")).unwrap();
    assert!(texts(&older).is_empty());
}

#[test]
fn version_three_revision_thirteen_reads_copper_in_micrometres() {
    let board = |drawing: &Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.clone().unwrap()
    };
    // Kept as written until it's changed.
    let microns = board(&round_trips("drawing-v3-r13.json"));
    assert_eq!(microns.copper_weight, "70 µm");
    assert_eq!(microns.copper_ounces(), 2.0);
    let older = read_drawing(&fixture("drawing-v3-r12.json")).unwrap();
    assert_eq!(board(&older).copper_ounces(), 1.0);
}

#[test]
fn version_three_revision_fourteen_keeps_a_pours_least_neck() {
    let zones = |drawing: &ecad_core::Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.clone().unwrap().zones
    };
    let new = zones(&round_trips("drawing-v3-r14.json"));
    assert_eq!((new[0].neck, new[1].neck), (None, Some(0.2)));
    let older = read_drawing(&fixture("drawing-v3-r13.json")).unwrap();
    assert!(zones(&older).iter().all(|z| z.neck.is_none()));
}

#[test]
fn drawing_version_three_revision_fifteen_keeps_tracks_with_arcs() {
    use ecad_core::band::Style;
    use ecad_core::rules::class_style;
    let drawing = round_trips("drawing-v3-r15.json");
    assert_eq!(class_style(&drawing, "Motor"), Style::Arcs);
    let before = read_drawing(&fixture("drawing-v3-r14.json")).unwrap();
    assert_eq!(class_style(&before, "Motor"), Style::Diagonal);
}

#[test]
fn drawing_version_three_revision_sixteen_keeps_tracks_expanded() {
    let by = |drawing: &ecad_core::model::Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.as_ref().unwrap().expand_tracks
    };
    assert_eq!(by(&round_trips("drawing-v3-r16.json")), 1.0);
    let before = read_drawing(&fixture("drawing-v3-r15.json")).unwrap();
    assert_eq!(by(&before), 0.0);
    // As drawn is left out of the file.
    let plain = serde_json::to_string(&ecad_core::Board::default()).unwrap();
    assert!(!plain.contains("expand_tracks"));
}

#[test]
fn drawing_version_three_revision_seventeen_keeps_cutouts_and_curves() {
    let board = |drawing: &ecad_core::model::Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.clone().unwrap()
    };
    let new = board(&round_trips("drawing-v3-r17.json"));
    assert_eq!(new.cutouts[0].name, "Display");
    // The curves are its own: the straight sides are what they flatten to.
    assert_eq!(new.corners(), new.shape);
    assert_eq!(new.corners().len(), 5);
    assert_eq!(new.cutouts[0].corners().len(), 2);
    assert!(!new.area().contains(Pt::new(20.0, 24.0)));
    // The same again is the same file.
    let mut again = new.clone();
    again.set_corners(new.corners());
    assert_eq!(again.shape, new.shape);

    let before = board(&read_drawing(&fixture("drawing-v3-r16.json")).unwrap());
    assert!(before.cutouts.is_empty() && before.shape.is_empty());
    // Neither is written when there's none.
    let plain = serde_json::to_string(&ecad_core::Board::default()).unwrap();
    assert!(!plain.contains("cutouts") && !plain.contains("shape"));
}

#[test]
fn footprint_revision_three_keeps_a_pads_own_clearance() {
    use ecad_core::document::{read_footprint, write_footprint};
    let footprint = read_footprint(&fixture("footprint-v3-r3.json")).unwrap();
    assert_eq!(footprint.pads[2].clearance, Some(1.5));
    let saved = write_footprint(&footprint).unwrap();
    assert_eq!(read_footprint(&saved).unwrap(), footprint);
    // A pad without one doesn't write it, and one from before has none.
    assert!(saved_json(&saved)["body"]["pads"][0]
        .get("clearance")
        .is_none());
    let older = read_footprint(&fixture("footprint-v3-r2.json")).unwrap();
    assert!(older.pads.iter().all(|pad| pad.clearance.is_none()));
}

#[test]
fn a_view_from_before_the_routing_options_has_them_open() {
    use ecad_core::model::Cards;
    let cards: Cards = serde_json::from_str(r#"{"connections": false}"#).unwrap();
    assert!(cards.routing_options && !cards.connections);
    let shut = Cards {
        routing_options: false,
        ..Cards::default()
    };
    let text = serde_json::to_string(&shut).unwrap();
    assert_eq!(serde_json::from_str::<Cards>(&text).unwrap(), shut);
}

#[test]
fn a_coordinate_loads_as_it_was_saved_to_the_last_digit() {
    // Copper that only just meets can part over the last digit.
    let mut random = ecad_core::random::Random(1);
    let points: Vec<Pt> = (0..2000)
        .map(|_| Pt::new(random.unit() * 300.0, random.unit() * 300.0))
        .chain([Pt::new(18.999281, 28.798408000000002)])
        .collect();
    let mut drawing = Drawing::new_drawing();
    let wire = Primitive::new(PrimitiveKind::Wire, points.clone());
    drawing.pages[0].parts.push(Part::new(vec![wire], None));
    let again = read_drawing(&write_drawing(&drawing).unwrap()).unwrap();
    assert_eq!(again.pages[0].parts[0].items[0].points, points);
}
