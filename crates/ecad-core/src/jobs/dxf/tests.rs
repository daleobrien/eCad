use super::*;
use crate::board_edge::WITHIN;
use crate::edge_curve::{area, as_circle};
use crate::keepout::Keepout;
use std::f64::consts::PI;

/// A DXF with `header` and the sections given, each a list of `code value`
/// pairs with commas between.
fn dxf(units: &str, sections: &[(&str, &str)]) -> Vec<u8> {
    let mut out = String::from("0\nSECTION\n2\nHEADER\n");
    if !units.is_empty() {
        out += &format!("9\n$INSUNITS\n70\n{units}\n");
    }
    out += "0\nENDSEC\n";
    for (name, tags) in sections {
        out += &format!("0\nSECTION\n2\n{name}\n");
        for tag in tags.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            let (code, value) = tag.split_once(' ').unwrap_or((tag, ""));
            out += &format!("  {code}\n{value}\n");
        }
        out += "0\nENDSEC\n";
    }
    (out + "0\nEOF\n").into_bytes()
}

fn drawn(units: &str, entities: &str) -> Dxf {
    Dxf::read(&dxf(units, &[("ENTITIES", entities)])).unwrap()
}

fn line(layer: &str, a: (f64, f64), b: (f64, f64)) -> String {
    format!(
        "0 LINE,8 {layer},10 {},20 {},11 {},21 {},",
        a.0, a.1, b.0, b.1
    )
}

/// A rectangle of four lines, in no order and not all the same way round.
fn rectangle(layer: &str, x: f64, y: f64, w: f64, h: f64) -> String {
    let (r, t) = (x + w, y + h);
    line(layer, (x, y), (r, y))
        + &line(layer, (x, t), (x, y))
        + &line(layer, (x, t), (r, t))
        + &line(layer, (r, t), (r, y))
}

fn read(units: &str, entities: &str) -> (Edge, Vec<String>) {
    let file = drawn(units, entities);
    file.edge(None, file.unit.unwrap()).unwrap()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn lines_and_a_circle_make_a_board_with_a_hole() {
    let hole = "0 CIRCLE,8 0,10 20,20 10,40 3,";
    let (edge, notes) = read("4", &(rectangle("0", 0.0, 0.0, 40.0, 20.0) + hole));
    assert_eq!(edge.outline.len(), 4);
    assert!(close(area(&edge.outline), 800.0));
    let (centre, radius) = as_circle(&edge.cutouts[0]).unwrap();
    assert!(centre.distance(Pt::new(20.0, 10.0)) < 1e-9 && close(radius, 3.0));
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn inches_and_other_units_are_made_millimetres() {
    for (code, drawn, width) in [
        ("1", 2.0, 50.8),
        ("4", 40.0, 40.0),
        ("5", 4.0, 40.0),
        ("9", 2000.0, 50.8),
    ] {
        let (edge, _) = read(code, &rectangle("0", 0.0, 0.0, drawn, drawn));
        assert!(close(bounds(&edge.outline).w, width), "{code}");
    }
    assert_eq!(drawn("0", &rectangle("0", 0.0, 0.0, 2.0, 1.0)).unit, None);
    assert_eq!(drawn("", &rectangle("0", 0.0, 0.0, 2.0, 1.0)).unit, None);
}

#[test]
fn arcs_stay_arcs_round_a_slot() {
    // A slot's two ends, one past 0 degrees.
    let slot = line("0", (0.0, 0.0), (10.0, 0.0))
        + &line("0", (0.0, 4.0), (10.0, 4.0))
        + "0 ARC,8 0,10 10,20 2,40 2,50 270,51 90,"
        + "0 ARC,8 0,10 0,20 2,40 2,50 90,51 270,";
    let (edge, _) = read("4", &slot);
    assert_eq!(edge.outline.len(), 4);
    assert!((area(&edge.outline) - 40.0 - 4.0 * PI).abs() < 4.0 * PI * WITHIN);
}

#[test]
fn a_polylines_bends_are_kept_new_and_old() {
    // A square with a half circle on its right.
    let new = "0 LWPOLYLINE,8 0,90 4,70 1,10 0,20 0,10 10,20 0,42 1,10 10,20 10,10 0,20 10,";
    let old = "0 POLYLINE,8 0,66 1,70 1,0 VERTEX,8 0,10 0,20 0,0 VERTEX,8 0,10 10,20 0,42 1,\
               0 VERTEX,8 0,10 10,20 10,0 VERTEX,8 0,10 0,20 10,0 SEQEND,";
    for shape in [new, old] {
        let (edge, _) = read("4", shape);
        assert_eq!(edge.outline.len(), 4);
        let off = area(&edge.outline) - 100.0 - 12.5 * PI;
        assert!(off.abs() < 5.0 * PI * WITHIN, "{shape}");
    }
}

#[test]
fn ellipses_and_splines_are_within_a_hundredth() {
    // In inches, whose hundredth of a millimetre is a smaller number.
    for (units, mm) in [("4", 1.0), ("1", 25.4)] {
        let (edge, _) = read(
            units,
            "0 ELLIPSE,8 0,10 5,20 5,11 2,21 0,40 0.5,41 0,42 6.283185307,",
        );
        let (a, b) = (2.0 * mm, mm);
        let centre = Pt::new(5.0 * mm, 5.0 * mm);
        for (p, q) in crate::board_shape::ring_sides(&flat(&edge.outline)) {
            let m = (p + q) * 0.5 - centre;
            let scale = (m.x / a).hypot(m.y / b);
            assert!(m.length() * (1.0 / scale - 1.0).abs() <= WITHIN, "{m:?}");
        }
    }
    // A quarter circle as a rational spline, closed by two lines.
    let spline = "0 SPLINE,8 0,71 2,72 6,73 3,40 0,40 0,40 0,40 1,40 1,40 1,\
                  10 30,20 0,10 30,20 30,10 0,20 30,41 1,41 0.70710678118,41 1,";
    let shape = line("0", (0.0, 0.0), (30.0, 0.0)) + &line("0", (0.0, 30.0), (0.0, 0.0)) + spline;
    let (edge, _) = read("4", &shape);
    let round = edge.outline.iter().filter(|c| c.at.length() > 1.0);
    assert!(round.clone().count() > 10);
    assert!(round.clone().all(|c| (c.at.length() - 30.0).abs() < 1e-6));
    assert!((area(&edge.outline) - 225.0 * PI).abs() < 30.0 * PI / 2.0 * WITHIN);
}

#[test]
fn blocks_go_where_they_are_placed() {
    let blocks = "0 BLOCK,2 HOLE,10 1,20 1,0 CIRCLE,8 0,10 1,20 1,40 0.5,0 ENDBLK,\
                  0 BLOCK,2 PAIR,10 0,20 0,0 INSERT,2 HOLE,8 0,10 5,20 0,0 ENDBLK,";
    let entities = rectangle("EDGE", 0.0, 0.0, 40.0, 40.0)
        // Turned a quarter, twice the size, and two rows of it.
        + "0 INSERT,2 PAIR,8 EDGE,10 20,20 10,41 2,42 2,50 90,71 2,45 6,";
    let file = dxf("4", &[("BLOCKS", blocks), ("ENTITIES", &entities)]);
    let file = Dxf::read(&file).unwrap();
    let (edge, _) = file.edge(Some("EDGE"), Unit::Millimetres).unwrap();
    let mut holes: Vec<(Pt, f64)> = edge.cutouts.iter().filter_map(|c| as_circle(c)).collect();
    holes.sort_by(|a, b| b.0.x.total_cmp(&a.0.x));
    assert_eq!(holes.len(), 2);
    for (hole, at) in holes.iter().zip([Pt::new(20.0, 20.0), Pt::new(14.0, 20.0)]) {
        assert!(hole.0.distance(at) < 1e-9 && close(hole.1, 1.0), "{hole:?}");
    }
}

#[test]
fn a_block_stretched_or_mirrored_keeps_its_shape() {
    let half = "0 ARC,8 0,10 0,20 0,40 5,50 0,51 180,";
    let block = format!(
        "0 BLOCK,2 D,10 0,20 0,{half}{}0 ENDBLK,",
        line("0", (-5.0, 0.0), (5.0, 0.0))
    );
    for (scale, size, sharp) in [
        ("41 1,42 -1", 12.5 * PI, false),
        ("41 2,42 1", 25.0 * PI, true),
    ] {
        let entities = format!("0 INSERT,2 D,8 0,10 0,20 0,{scale},");
        let file = Dxf::read(&dxf("4", &[("BLOCKS", &block), ("ENTITIES", &entities)])).unwrap();
        let (edge, _) = file.edge(None, Unit::Millimetres).unwrap();
        assert!((area(&edge.outline) - size).abs() < 0.3, "{scale}");
        assert_eq!(edge.outline.iter().all(|c| c.bend == 0.0), sharp);
        assert_eq!(bounds(&edge.outline).y < -4.9, scale.ends_with("-1"));
    }
    // A circle seen from behind is the other side of the middle.
    let behind = rectangle("0", -10.0, 0.0, 10.0, 10.0) + "0 CIRCLE,8 0,10 5,20 5,40 1,230 -1,";
    let (edge, _) = read("4", &behind);
    assert_eq!(as_circle(&edge.cutouts[0]).unwrap().0, Pt::new(-5.0, 5.0));
}

#[test]
fn what_is_left_out_is_said() {
    let entities = rectangle("0", 0.0, 0.0, 40.0, 20.0)
        + "0 CIRCLE,8 0,10 90,20 10,40 3,"
        + "0 CIRCLE,8 0,10 10,20 10,40 3,0 CIRCLE,8 0,10 10,20 10,40 1,"
        + &line("0", (1.0, 1.0), (2.0, 1.0))
        + "0 TEXT,8 0,10 1,20 1,1 Hello,0 DIMENSION,8 0,0 LINE,8 0,67 1,10 0,20 0,11 1,21 1,";
    let (edge, notes) = read("4", &entities);
    assert_eq!(edge.cutouts.len(), 1);
    assert_eq!(
        notes,
        [
            "Left out: 1 line that closes no loop, 1 loop outside the edge, \
          1 loop that cuts nothing more, 1 dimension, 1 text."
        ]
    );
}

#[test]
fn drawn_twice_is_cut_once_and_holes_that_cross_are_kept() {
    let circle = "0 CIRCLE,8 0,10 10,20 10,40 3,";
    let twice = rectangle("0", 0.0, 0.0, 40.0, 20.0)
        + "0 LWPOLYLINE,8 0,70 1,10 0,20 0,10 40,20 0,10 40,20 20,10 0,20 20,"
        + &line("0", (40.0, 0.0), (0.0, 0.0))
        + circle
        + circle
        + "0 CIRCLE,8 0,10 14,20 10,40 3,";
    let (edge, notes) = read("4", &twice);
    assert!(close(area(&edge.outline), 800.0));
    assert_eq!(edge.cutouts.len(), 2);
    assert_eq!(notes, ["Left out: 2 loops that cut nothing more."]);
}

#[test]
fn lines_shorter_than_the_reach_join_in_order() {
    // A curve cut so fine that each line's ends are near all of the next's.
    let n = 2000;
    let at = |k: usize| {
        let p = Pt::polar(2.0, k as f64 * 2.0 * PI / n as f64);
        (p.x, p.y)
    };
    let fine: String = (0..n).map(|k| line("0", at(k), at(k + 1))).collect();
    let (edge, notes) = read("4", &fine);
    assert!((area(&edge.outline) - 4.0 * PI).abs() < 0.01 && notes.is_empty());
}

#[test]
fn layers_are_told_apart_and_hidden_ones_left_out() {
    let tables = "0 TABLE,2 LAYER,0 LAYER,2 Off,70 0,62 -7,0 LAYER,2 Edge,70 0,62 7,0 ENDTAB,";
    let entities = rectangle("Edge", 0.0, 0.0, 40.0, 20.0)
        + &rectangle("Box", -5.0, -5.0, 50.0, 30.0)
        + &rectangle("Off", -50.0, -50.0, 150.0, 130.0)
        + &line("Marks", (0.0, 0.0), (1.0, 1.0));
    let file = Dxf::read(&dxf("4", &[("TABLES", tables), ("ENTITIES", &entities)])).unwrap();
    let layers = file.layers();
    let names: Vec<&str> = layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Box", "Edge"]);
    assert_eq!(layers[1].size, (40.0, 20.0));
    let (edge, notes) = file.edge(Some("Edge"), Unit::Millimetres).unwrap();
    assert!(close(area(&edge.outline), 800.0));
    assert_eq!(
        notes,
        ["Left out: 5 on other layers, 4 things on hidden layers."]
    );
}

#[test]
fn what_is_no_edge_is_refused_and_says_why() {
    let why = |bytes: &[u8]| Dxf::read(bytes).unwrap_err().to_string();
    assert!(why(b"AutoCAD Binary DXF\r\n\x1a\0").contains("binary"));
    assert!(why(b"AC1032\0\0").contains("DWG"));
    assert!(why(b"hello\nthere\n").contains("isn't a DXF"));
    assert!(why(b"").contains("isn't a DXF"));
    assert!(why(&dxf("4", &[("ENTITIES", "0 TEXT,1 Hi,")])).contains("no lines"));
    let endless = "0 BLOCK,2 A,10 0,20 0,0 INSERT,2 A,0 ENDBLK,";
    let looped = dxf("4", &[("BLOCKS", endless), ("ENTITIES", "0 INSERT,2 A,")]);
    assert!(why(&looped).contains("holds itself"));
    // Two of itself at each depth would be a million things.
    let twice = "0 BLOCK,2 A,10 0,20 0,0 INSERT,2 A,70 200,71 200,0 ENDBLK,";
    let many = dxf("4", &[("BLOCKS", twice), ("ENTITIES", "0 INSERT,2 A,")]);
    assert!(why(&many).contains("too much"));
    let open = drawn("4", &line("0", (0.0, 0.0), (9.0, 0.0)));
    let refused = open.edge(None, Unit::Millimetres).unwrap_err();
    assert!(refused.to_string().contains("closes a loop"));
    let bow = "0 LWPOLYLINE,8 0,70 1,10 0,20 0,10 9,20 9,10 9,20 0,10 0,20 9,";
    assert!(drawn("4", bow).edge(None, Unit::Millimetres).is_err());
    let vast = drawn("6", &rectangle("0", 0.0, 0.0, 40.0, 20.0));
    let refused = vast.edge(None, vast.unit.unwrap()).unwrap_err();
    assert!(refused.to_string().contains("too big"));
}

#[test]
fn it_goes_where_the_old_edge_was_and_says_what_is_off_it() {
    let mut board = Board::default();
    board.outline = vec![
        Pt::new(3.0, 4.0),
        Pt::new(103.0, 4.0),
        Pt::new(103.0, 84.0),
        Pt::new(3.0, 84.0),
    ];
    board.cutouts = vec![Cutout::new(vec![
        Pt::new(50.0, 50.0),
        Pt::new(60.0, 50.0),
        Pt::new(60.0, 60.0),
    ])];
    board.vias = [10.0, 90.0]
        .map(|x| crate::Via {
            id: uuid::Uuid::new_v4(),
            at: Pt::new(x, 10.0),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        })
        .to_vec();
    board.keepouts = vec![Keepout::new(board.outline.clone())];
    let hole = "0 CIRCLE,8 0,10 220,20 110,40 3,";
    let (edge, _) = read("4", &(rectangle("0", 200.0, 100.0, 40.0, 20.0) + hole));
    let notes = place(&mut board, &edge);
    assert_eq!(board.outline_bounds(), Rect::new(3.0, 4.0, 40.0, 20.0));
    assert_eq!(board.cutouts.len(), 1);
    let (centre, _) = as_circle(&board.cutouts[0].corners()).unwrap();
    assert!(centre.distance(Pt::new(23.0, 14.0)) < 1e-5);
    assert_eq!((board.vias.len(), board.keepouts.len()), (2, 1));
    assert_eq!(notes, ["Now off the board: 1 via."]);
}
