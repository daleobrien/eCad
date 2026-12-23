//! The edits of the schematic: fields, nets and classes, numbering, and
//! Design Check's fixes, each against core's own call; and that a key made
//! for one problem never fixes another.

mod common;

use std::collections::HashSet;
use std::path::Path;

use common::Board;
use ecad_api::reply::*;
use ecad_api::ErrorCode;
use ecad_core::annotate::{self, AnnotateMode};
use ecad_core::model::{Part, Primitive, PrimitiveKind};
use ecad_core::part_edit::InspectorField;
use ecad_core::units::group_id;
use ecad_core::{document, Drawing};
use serde_json::{json, Value};
use uuid::Uuid;

/// The newest format fixture: U1 (one unit of two), R2, three switches, and
/// nets and classes of its own; with U1's other unit placed too.
fn sampler() -> Drawing {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ecad-core/tests/fixtures");
    let mut drawing = document::load_drawing(fixtures.join("drawing-v3.json")).unwrap();
    let parts = &mut drawing.pages[0].parts;
    let mut second = parts.iter().find(|p| p.unit.is_some()).unwrap().clone();
    second.id = Uuid::new_v4();
    let unit = second.unit.as_mut().unwrap();
    (unit.number, unit.name) = (2, "B".into());
    parts.push(second);
    drawing
}

/// The drawing of session `board`, after `edit` of its drawing by core.
fn assert_as_core(board: &mut Board, before: &str, edit: impl FnOnce(&mut Drawing)) {
    let mut wanted = document::read_drawing(before.as_bytes()).unwrap();
    edit(&mut wanted);
    let wanted = document::write_drawing_text(&wanted).unwrap();
    let wanted = String::from_utf8(wanted).unwrap();
    // Read and written once more, as `wanted` was: a place can lose a last
    // digit in the shapes copies share.
    let got = document::read_drawing(board.text().as_bytes()).unwrap();
    let got = String::from_utf8(document::write_drawing_text(&got).unwrap()).unwrap();
    let differ = got
        .lines()
        .zip(wanted.lines())
        .find(|(got, wanted)| got != wanted);
    assert_eq!(differ, None);
    assert_eq!(got.len(), wanted.len());
}

/// The physical part called `reference`.
fn group(drawing: &Drawing, reference: &str) -> Uuid {
    let mut parts = drawing.pages.iter().flat_map(|p| &p.parts);
    let called = |p: &&Part| {
        let info = p.info.as_ref();
        info.is_some_and(|i| i.reference() == reference)
    };
    group_id(parts.find(called).unwrap())
}

fn part(board: &mut Board, reference: &str) -> PartRow {
    let list: PartList = board.on("parts", json!({}));
    let mut parts = list.parts.into_iter();
    let found = parts.find(|p| p.reference == reference);
    found.unwrap_or_else(|| panic!("no {reference}"))
}

fn net(board: &mut Board, name: &str) -> NetInfo {
    board.on("net", json!({"name": name}))
}

#[test]
fn a_field_is_set_on_every_unit_of_every_part_named() {
    let mut board = Board::of("field", &sampler());
    let before = board.text();
    let args = json!({"parts": ["R2", "U1B"], "field": "value", "value": " 22k "});
    let edited: Edited = board.edit("set_field", args.clone());
    assert!(edited.notes.is_empty() && edited.board.is_none());
    assert_as_core(&mut board, &before, |drawing| {
        let groups = HashSet::from([group(drawing, "R2"), group(drawing, "U1")]);
        assert!(drawing.set_info_field(&groups, InspectorField::Value, "22k"));
    });
    assert_eq!(part(&mut board, "U1A").value, "22k");
    assert_eq!(part(&mut board, "U1B").value, "22k");
    board.no_op("set_field", args);

    for field in ["name", "manufacturer", "description", "datasheet"] {
        let args = json!({"parts": ["R2"], "field": field, "value": "words"});
        let _: Edited = board.edit("set_field", args);
    }
}

#[test]
fn a_reference_is_read_and_a_shared_one_noted() {
    let mut board = Board::of("reference", &sampler());
    let set = |parts: &[&str], value| json!({"parts": parts, "field": "reference", "value": value});
    let edited: Edited = board.edit("set_field", set(&["SW1"], "SW9"));
    assert!(edited.notes.is_empty());
    let edited: Edited = board.edit("set_field", set(&["SW9"], "SW2"));
    assert_eq!(edited.notes, ["another part is SW2 too"]);
    // Now the reference names two parts: an id is wanted.
    let why = board.no_edit("set_field", set(&["SW2"], "SW1"), ErrorCode::BadArgument);
    assert!(why.contains("use the id"), "{why}");
    let id = part(&mut board, "SW2").id;
    let _: Edited = board.edit("set_field", set(&[&id], "SW?"));
    assert_eq!(part(&mut board, "SW?").id, id);

    let bad = ErrorCode::BadArgument;
    board.no_edit("set_field", set(&["SW3", "R2"], "SW4"), bad);
    board.no_edit("set_field", set(&["SW3"], "12"), bad);
    // A unit's reference isn't a part's.
    board.no_op("set_field", set(&["U1A"], "U1"));
}

#[test]
fn a_footprint_changes_on_the_board_too_and_a_missing_one_is_noted() {
    let mut board = Board::new("footprint", "crossed.kicad_pcb");
    let was = part(&mut board, "R1").footprint;
    let set = |value: &str| json!({"parts": ["R1"], "field": "footprint", "value": value});
    let edited: Edited = board.edit("set_field", set("NOPE-1"));
    assert_eq!(edited.notes.len(), 1);
    assert!(edited.notes[0].contains("NOPE-1"));
    let drawing = board.drawing("nope.ecad");
    let page = drawing.board_page_index().unwrap();
    let placements = &drawing.pages[page].board.as_ref().unwrap().placements;
    assert!(placements.iter().any(|p| p.footprint == "NOPE-1"));
    let edited: Edited = board.edit("set_field", set(&was));
    assert!(edited.notes.is_empty(), "{:?}", edited.notes);
    board.no_op("set_field", set(&was));
}

#[test]
fn a_part_takes_fields_of_its_own() {
    let mut board = Board::of("own", &sampler());
    let before = board.text();
    let set = |name, value| json!({"parts": ["U1", "R2"], "own_field": name, "value": value});
    let _: Edited = board.edit("set_field", set("Tolerance", "1%"));
    assert_as_core(&mut board, &before, |drawing| {
        for reference in ["U1", "R2"] {
            let group = group(drawing, reference);
            drawing.change_info(group, |info| info.set_field("Tolerance", "1%"));
        }
    });
    board.no_op("set_field", set("Tolerance", "1%"));
    let _: Edited = board.edit("set_field", set("Tolerance", ""));
    assert_eq!(board.text(), before);
    let bad = ErrorCode::BadArgument;
    board.no_edit("set_field", set(" ", "1"), bad);
    board.no_edit("set_field", json!({"parts": ["R2"], "value": "1"}), bad);
    let both = json!({"parts": ["R2"], "field": "value", "own_field": "x", "value": "1"});
    board.no_edit("set_field", both, bad);
    let none = json!({"parts": ["R99"], "field": "value", "value": "1"});
    board.no_edit("set_field", none, ErrorCode::NotFound);
}

#[test]
fn a_nets_properties_are_set_and_cleared() {
    let mut board = Board::new("net", "crossed.kicad_pcb");
    let mut set = |property: &str, value: Value| {
        let args = json!({"net": "GND", "property": property, "value": value});
        let _: Edited = board.edit("set_net_property", args.clone());
        board.no_op("set_net_property", args);
        let now = net(&mut board, "GND");
        let clear = json!({"net": "GND", "property": property, "clear": true});
        let _: Edited = board.edit("set_net_property", clear.clone());
        board.no_op("set_net_property", clear);
        now
    };
    assert_eq!(set("current", json!("500 mA")).current, Some(0.5));
    assert_eq!(set("voltage", json!(3.3)).voltage, Some(3.3));
    assert_eq!(set("priority", json!("first")).priority, NetPriority::First);
    assert_eq!(set("pair_gap", json!(0.2)).pair_gap, Some(0.2));
    assert_eq!(set("max_length", json!("60 mm")).max_length, Some(60.0));
    assert_eq!(set("min_length", json!(40)).min_length, Some(40.0));
    let paired = set("pair_with", json!("/A"));
    assert_eq!(paired.pair_with.as_deref(), Some("/A"));
    assert_eq!(
        set("track_width", json!(0.8)).track_width.unwrap().value,
        0.8
    );
    assert_eq!(set("clearance", json!(0.4)).clearance.unwrap().value, 0.4);
    assert_eq!(set("class", json!("power")).class, "Power");
    // Narrow ends: allowed until it says not.
    assert_eq!(set("narrow_ends", json!("no")).narrow_to, None);
    let width = set("track_width", json!(0.8));
    assert!(width.narrow_to.unwrap() < 0.8);
}

#[test]
fn a_class_says_whether_its_tracks_may_be_narrow_at_pads() {
    let mut board = Board::of("class-narrow", &sampler());
    let before = board.text();
    for class in ["Motor", "Signal"] {
        let args = json!({"class": class, "property": "narrow_ends", "value": "no"});
        let _: Edited = board.edit("set_net_property", args.clone());
        board.no_op("set_net_property", args);
        let clear = json!({"class": class, "property": "narrow_ends", "clear": true});
        let _: Edited = board.edit("set_net_property", clear);
    }
    assert_eq!(board.text(), before);
    let bad = json!({"class": "Motor", "property": "narrow_ends", "value": 0.2});
    board.no_edit("set_net_property", bad, ErrorCode::BadArgument);
}

#[test]
fn a_classs_width_and_clearance_are_set_and_cleared() {
    let mut board = Board::of("class", &sampler());
    let before = board.text();
    let args = |class, property: &str, value| json!({"class": class, "property": property, "value": value});
    // One of its own, and a built-in one.
    for class in ["Motor", "Signal"] {
        let _: Edited = board.edit("set_net_property", args(class, "clearance", 0.6));
        board.no_op("set_net_property", args(class, "clearance", 0.6));
        let clear = json!({"class": class, "property": "clearance", "clear": true});
        let _: Edited = board.edit("set_net_property", clear);
    }
    assert_eq!(board.text(), before);
    let _: Edited = board.edit("set_net_property", args("Motor", "track_width", 1.5));
    let motor = board.drawing("motor.ecad").net_classes[0].track_width;
    assert_eq!(motor, Some(1.5));
    let bad = args("Motor", "current", 1.0);
    board.no_edit("set_net_property", bad, ErrorCode::BadArgument);
    let none = args("Nope", "clearance", 1.0);
    board.no_edit("set_net_property", none, ErrorCode::NotFound);
}

#[test]
fn a_net_property_that_makes_no_sense_is_refused() {
    let mut board = Board::new("net-refused", "crossed.kicad_pcb");
    let set =
        |net, property, value: Value| json!({"net": net, "property": property, "value": value});
    let (bad, none) = (ErrorCode::BadArgument, ErrorCode::NotFound);
    for (args, code) in [
        (set("GND", "current", json!("lots")), bad),
        (set("GND", "current", json!("none")), bad),
        (set("GND", "current", json!(-1)), bad),
        (set("GND", "class", json!(3)), bad),
        (set("GND", "class", json!("Nope")), none),
        (set("GND", "priority", json!("urgent")), bad),
        (set("GND", "pair_with", json!("GND")), bad),
        (set("GND", "pair_with", json!("nope")), none),
        (set("nope", "current", json!(1)), none),
        (json!({"net": "GND", "property": "current"}), bad),
        (
            json!({"net": "GND", "property": "current", "value": 1, "clear": true}),
            bad,
        ),
        (json!({"property": "clearance", "value": 1}), bad),
        (
            json!({"net": "GND", "class": "Signal", "property": "clearance", "value": 1}),
            bad,
        ),
    ] {
        board.no_edit("set_net_property", args, code);
    }
}

#[test]
fn a_net_with_a_made_up_name_is_refused() {
    let mut drawing = sampler();
    let switches = ["SW1", "SW2"].map(|reference| group(&drawing, reference));
    let parts = &mut drawing.pages[0].parts;
    let pin = |id| {
        let part = parts.iter().find(|p| p.id == id).unwrap();
        let pin = part.items.iter().find(|i| i.kind == PrimitiveKind::Pin);
        pin.unwrap().points[0]
    };
    let ends = switches.map(pin).to_vec();
    let wire = Primitive::new(PrimitiveKind::Wire, ends);
    parts.push(Part::new(vec![wire], None));
    let mut board = Board::of("made-up", &drawing);
    let nets: NetList = board.on("nets", json!({}));
    let made_up = nets.nets.iter().find(|n| !n.named).unwrap();
    let args = json!({"net": made_up.name, "property": "current", "value": 1});
    let why = board.no_edit("set_net_property", args, ErrorCode::BadArgument);
    assert!(why.contains("made-up name"), "{why}");
}

/// [`sampler`] with SW1 and SW3 having no number.
fn unnumbered() -> Drawing {
    let mut drawing = sampler();
    for reference in ["SW1", "SW3"] {
        let groups = HashSet::from([group(&drawing, reference)]);
        assert!(drawing.set_info_field(&groups, InspectorField::Reference, "SW?"));
    }
    drawing
}

#[test]
fn parts_are_numbered_filling_gaps_or_afresh() {
    let mut board = Board::of("annotate", &unnumbered());
    for (mode, args) in [
        (AnnotateMode::FillGaps, json!({})),
        (AnnotateMode::Renumber, json!({"mode": "renumber"})),
    ] {
        let before = board.text();
        let done: Annotated = board.edit("annotate", args.clone());
        let mut plan = Vec::new();
        assert_as_core(&mut board, &before, |drawing| {
            plan = annotate::plan(drawing, mode);
            annotate::apply(drawing, &plan);
        });
        let told = |r: &Renamed| (r.from.clone(), r.to.clone());
        let ours = |r: &annotate::Renaming| (r.from.clone(), r.to.clone());
        assert_eq!(
            done.renamed.iter().map(told).collect::<Vec<_>>(),
            plan.iter().map(ours).collect::<Vec<_>>()
        );
        let nothing = board.no_op("annotate", args);
        assert_eq!(nothing["renamed"], json!([]));
    }
}

/// The problems with a fix, by [`CheckProblem::fix`]'s label.
fn fixes(board: &mut Board, label: &str) -> Vec<CheckProblem> {
    let report: CheckReport = board.on("check", json!({}));
    let mut problems = report.problems;
    assert!(problems
        .iter()
        .all(|p| p.fix.is_some() == p.fix_key.is_some()));
    problems.retain(|p| p.fix.as_ref().is_some_and(|f| f.contains(label)));
    problems
}

#[test]
fn a_pin_is_marked_not_connected_once() {
    let mut board = Board::of("no-connect", &sampler());
    let found = fixes(&mut board, "not connected");
    assert!(!found.is_empty());
    let key = json!({"fix_key": found[0].fix_key});
    let _: Edited = board.edit("apply_fix", key.clone());
    let left = fixes(&mut board, "not connected");
    assert_eq!(left.len(), found.len() - 1);
    // The problem has gone, so its fix has too.
    board.no_edit("apply_fix", key, ErrorCode::NotFound);
    board.no_edit("apply_fix", json!({"fix_key": "x"}), ErrorCode::BadArgument);
}

#[test]
fn a_fix_key_from_before_a_renumber_never_fixes_another_part() {
    let mut board = Board::of("stale-fix", &sampler());
    let of = |found: &[CheckProblem], reference: &str| {
        let name = format!(":{reference}-");
        let mut keys = found.iter().filter(|p| p.key.contains(&name));
        keys.next().and_then(|p| p.fix_key.clone())
    };
    let old = of(&fixes(&mut board, "not connected"), "SW1").unwrap();
    // SW1 and SW2 trade names: the same pin name is another part's now.
    for (from, to) in [("SW1", "SW9"), ("SW2", "SW1"), ("SW9", "SW2")] {
        let args = json!({"parts": [from], "field": "reference", "value": to});
        let _: Edited = board.edit("set_field", args);
    }
    let new = of(&fixes(&mut board, "not connected"), "SW1").unwrap();
    assert_eq!(
        old.rsplit_once('#').unwrap().0,
        new.rsplit_once('#').unwrap().0
    );
    let why = board.no_edit("apply_fix", json!({"fix_key": old}), ErrorCode::Conflict);
    assert!(why.contains("check"), "{why}");
    let _: Edited = board.edit("apply_fix", json!({"fix_key": new}));
}

#[test]
fn the_annotate_fix_numbers_every_part_with_no_number() {
    let mut board = Board::of("fix-annotate", &unnumbered());
    let found = fixes(&mut board, "nnotate");
    let key = json!({"fix_key": found[0].fix_key});
    let edited: Edited = board.edit("apply_fix", key);
    assert_eq!(edited.notes, ["SW? is now SW1", "SW? is now SW3"]);
}

#[test]
fn a_track_too_thin_for_its_net_is_widened() {
    let mut board = Board::new("widen", "crossed.kicad_pcb");
    let job = board.routed(json!({}));
    let _: Laid = board.ok("lay", json!({"job": job.job}));
    let args = json!({"net": "GND", "property": "track_width", "value": 0.6});
    let _: Edited = board.edit("set_net_property", args);
    let found = fixes(&mut board, "iden");
    assert!(!found.is_empty());
    let mut left = found.len();
    for problem in found {
        let edited: Edited = board.edit("apply_fix", json!({"fix_key": problem.fix_key}));
        assert_eq!(edited.board.unwrap().unrouted, 0);
        left -= 1;
        assert_eq!(fixes(&mut board, "iden").len(), left);
    }
    let list: CopperList = board.on("copper", json!({"nets": ["GND"]}));
    assert!(list.tracks.iter().all(|t| t.width >= 0.6));
}

#[test]
fn every_unit_shows_the_parts_one_placement() {
    let mut drawing = sampler();
    let first = drawing.pages[0].parts.iter().find(|p| p.unit.is_some());
    let first = first.unwrap();
    let (part_id, group) = (first.id, group_id(first));
    let board = drawing.pages[0].board.as_mut().unwrap();
    board.placements.push(ecad_core::BoardPlacement {
        id: Uuid::new_v4(),
        part: part_id,
        group: Some(group),
        footprint: "SOIC-8".into(),
        rotation: 90f64.to_radians(),
        ..ecad_core::BoardPlacement::default()
    });
    let mut board = Board::of("units", &drawing);
    let (a, b) = (part(&mut board, "U1A"), part(&mut board, "U1B"));
    assert_eq!(a.placement, b.placement);
    assert!((a.placement.unwrap().rotation - 90.0).abs() < 1e-9);
    // Named by either unit, it's the one part.
    let twice = json!({"parts": ["U1A", "U1B"]});
    board.no_edit("rotate_part", twice, ErrorCode::BadArgument);
}
