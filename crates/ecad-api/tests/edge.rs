//! The edits of the board's edge: its outline and cut-outs as `info` gives
//! them, each edit one undo step, both taken from a DXF, and what's refused.

mod common;

use common::Board;
use ecad_api::reply::*;
use ecad_api::ErrorCode;
use ecad_core::edge_curve::as_circle;
use serde_json::json;

/// Two parts, R1 and R2, ten millimetres apart.
fn board(name: &str) -> Board {
    Board::new(name, "crossed.kicad_pcb")
}

fn shape(board: &mut Board) -> BoardInfo {
    board.on::<Info>("info", json!({})).board.unwrap()
}

/// A rectangle's corners, as the commands take them.
fn rectangle(x: f64, y: f64, w: f64, h: f64) -> serde_json::Value {
    json!([[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}

#[test]
fn an_outline_set_is_the_one_read_back() {
    let mut board = board("outline");
    let was = shape(&mut board);
    assert_eq!(was.outline.len(), 4);
    assert!(was.cutouts.is_empty());

    let wide = rectangle(-50.0, -50.0, 200.0, 200.0);
    let edited: Edited = board.edit("set_outline", json!({"corners": wide, "round": 5}));
    assert!(edited.notes.is_empty(), "{:?}", edited.notes);
    let now = shape(&mut board);
    // Each corner is an arc between two now.
    assert_eq!(now.outline.len(), 8);
    assert_eq!(now.outline.iter().filter(|c| c.len() == 3).count(), 4);
    assert!((now.width - 200.0).abs() < 1e-6 && (now.height - 200.0).abs() < 1e-6);
    // What `info` gives goes straight back.
    board.no_op("set_outline", json!({"corners": now.outline}));

    let away = json!({"corners": rectangle(-50.0, -50.0, 5.0, 5.0)});
    let edited: Edited = board.edit("set_outline", away);
    assert!(edited.notes[0].contains("off the board: 2 parts"));
}

#[test]
fn an_edge_that_cannot_be_is_refused() {
    let mut board = board("outline-refused");
    let bad = ErrorCode::BadArgument;
    for args in [
        json!({"corners": []}),
        json!({"corners": [[0, 0], [9, 0]]}),
        json!({"corners": [[0, 0], [9, 9], [9, 0], [0, 9]]}),
        json!({"corners": [[0, 0], [9, 0], [9]]}),
        json!({"corners": [[0, 0], [9, 0], [9, 9, 0, 0]]}),
        json!({"corners": [[0, 0], [9, 0], [90000, 9]]}),
        json!({"corners": [[0, 0, 90], [9000, 0], [0, 9]]}),
        json!({"corners": [[0, 0, 1e9], [9, 0], [9, 9]]}),
        json!({"corners": rectangle(0.0, 0.0, 9.0, 9.0), "round": 5}),
        json!({"corners": rectangle(0.0, 0.0, 9.0, 9.0), "round": -1}),
        json!({"corners": vec![[0, 0]; 1001]}),
    ] {
        board.no_edit("set_outline", args, bad);
    }
    for shape in [
        json!({"circle": {"at": [5, 5], "diameter": 0}}),
        json!({"slot": {"from": [5, 5], "to": [9, 5], "width": -1}}),
        json!({"corners": {"corners": [[0, 0], [9, 9], [9, 0], [0, 9]]}}),
    ] {
        board.no_edit("add_cutout", json!({"shape": shape}), bad);
    }
    let stale = json!({"corners": rectangle(0.0, 0.0, 9.0, 9.0), "base_revision": 99});
    board.no_edit("set_outline", stale, ErrorCode::Conflict);
}

#[test]
fn cut_outs_are_made_changed_and_deleted() {
    let mut board = board("cutouts");
    let slot = json!({"slot": {"from": [2, 2], "to": [6, 2], "width": 2}});
    let made: AddedCutout = board.edit("add_cutout", json!({"shape": slot, "name": " Strap "}));
    // Redone, it's the one the reply named.
    let cutouts = shape(&mut board).cutouts;
    assert_eq!(cutouts.len(), 1);
    assert_eq!(cutouts[0].id, made.cutout);
    assert_eq!(cutouts[0].name.as_deref(), Some("Strap"));

    let circle = json!({"circle": {"at": [5, 5], "diameter": 3}});
    let id = made.cutout.clone();
    let _: Edited = board.edit("set_cutout", json!({"id": id, "shape": circle}));
    let _: Edited = board.edit("set_cutout", json!({"id": id, "name": ""}));
    let drawing = board.drawing("circle.ecad");
    let page = drawing.board_page_index().unwrap();
    let cutout = &drawing.pages[page].board.as_ref().unwrap().cutouts[0];
    let (_, radius) = as_circle(&cutout.corners()).unwrap();
    assert!((radius - 1.5).abs() < 1e-9);
    assert!(cutout.name.is_empty());

    board.no_op("set_cutout", json!({"id": id, "shape": circle}));
    board.no_edit("set_cutout", json!({"id": id}), ErrorCode::BadArgument);
    let other = json!({"id": uuid::Uuid::new_v4().to_string(), "name": "A"});
    board.no_edit("set_cutout", other, ErrorCode::NotFound);

    let deleted: DeletedItems = board.edit("delete", json!({"ids": [id]}));
    assert_eq!((deleted.cutouts, deleted.tracks), (1, 0));
    assert!(shape(&mut board).cutouts.is_empty());
}

#[test]
fn a_hole_under_a_part_is_said() {
    let mut board = board("under");
    let drawing = board.saved();
    let page = drawing.board_page_index().unwrap();
    let at = drawing.pages[page].board.as_ref().unwrap().placements[0].offset;
    let shape = json!({"circle": {"at": [at.x, at.y], "diameter": 2}});
    let made: AddedCutout = board.edit("add_cutout", json!({"shape": shape}));
    assert_eq!(made.edit.notes, ["Now off the board: 1 part."]);
}

/// A DXF of closed rectangles, each on a layer: its name and size.
fn dxf(units: Option<u32>, rectangles: &[(&str, f64, f64)]) -> String {
    let mut out = String::new();
    if let Some(units) = units {
        out += &format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{units}\n0\nENDSEC\n");
    }
    out += "0\nSECTION\n2\nENTITIES\n";
    for (layer, w, h) in rectangles {
        out += &format!("0\nLWPOLYLINE\n8\n{layer}\n90\n4\n70\n1\n");
        for (x, y) in [(0.0, 0.0), (*w, 0.0), (*w, *h), (0.0, *h)] {
            out += &format!("10\n{x}\n20\n{y}\n");
        }
    }
    out + "0\nENDSEC\n0\nEOF\n"
}

#[test]
fn an_outline_comes_from_a_dxf() {
    let mut board = board("dxf");
    let put = |board: &Board, text: String| {
        std::fs::write(board.root.join("case.dxf"), text).unwrap();
    };
    put(&board, dxf(Some(4), &[("PCB", 60.0, 40.0)]));
    let _: Edited = board.edit("import_outline", json!({"path": "case.dxf"}));
    let now = shape(&mut board);
    assert!((now.width - 60.0).abs() < 1e-6 && (now.height - 40.0).abs() < 1e-6);

    // No units, and two layers: each is asked for, with what there is.
    put(&board, dxf(None, &[("PCB", 2.0, 1.0), ("Case", 3.0, 2.0)]));
    let bad = ErrorCode::BadArgument;
    let why = board.no_edit("import_outline", json!({"path": "case.dxf"}), bad);
    assert!(why.contains("\"PCB\" (2.00 × 1.00)"), "{why}");
    let args = json!({"path": "case.dxf", "layer": "PCB"});
    let why = board.no_edit("import_outline", args, bad);
    assert!(why.contains("in inches 50.80 × 25.40 mm"), "{why}");
    let args = json!({"path": "case.dxf", "layer": "Lid"});
    board.no_edit("import_outline", args, ErrorCode::NotFound);
    let args = json!({"path": "case.dxf", "layer": "PCB", "units": "inches"});
    let _: Edited = board.edit("import_outline", args);
    assert!((shape(&mut board).width - 50.8).abs() < 1e-6);

    put(&board, "not a drawing".into());
    let args = json!({"path": "case.dxf"});
    board.no_edit("import_outline", args, ErrorCode::Failed);
    let args = json!({"path": "none.dxf"});
    board.no_edit("import_outline", args, ErrorCode::NotFound);
    let args = json!({"path": "../case.dxf"});
    board.no_edit("import_outline", args, ErrorCode::OutsideRoot);
}
