//! Pads with an outline of their own (KiCad's custom pads): a solder
//! jumper's interlocking halves on a board, kept apart, routed, poured
//! round and exported by their real shape.

mod common;

use common::{board_of, errors, wanted};
use ecad_core::board::{PadShape, Zone};
use ecad_core::engine::{RouteEngine, MAZE, TOPOLOGICAL};
use ecad_core::gerber::manufacturing;
use ecad_core::kicad::{import_board, import_footprint, BoardImport};
use ecad_core::suggest::{best_first, candidates_every};
use ecad_core::{BoardCopper, CopperLayer, Netlist, PadSite, Pt};

/// The jumper's gap: 0.216 mm along it, so less square across its slopes.
const GAP: f64 = 0.216 * std::f64::consts::FRAC_1_SQRT_2;

/// The jumper's two pads as KiCad writes them, turned `angle` degrees on
/// the board: a pointed half, and one notched to take the point.
fn halves(layer: &str, angle: f64) -> String {
    // KiCad keeps a bottom footprint flipped about its x axis.
    let up = if layer == "B.Cu" { -1.0 } else { 1.0 };
    let pad = |name: &str, at: f64, size: &str, net: &str, points: &[(f64, f64)]| {
        let corner = |(x, y): &(f64, f64)| format!("(xy {x} {}) ", y * up);
        let points: String = points.iter().map(corner).collect();
        format!(
            r#"(pad "{name}" smd custom (at 0 {} {angle}) (size {size}) (layers "{layer}") (net "{net}")
                (clearance 0.1) (options (clearance outline) (anchor rect))
                (primitives (gr_poly (pts {points}) (width 0) (fill yes))))"#,
            at * up
        )
    };
    let point = [
        (0.6, -0.4),
        (-0.6, -0.4),
        (-0.6, -0.2),
        (0.0, 0.4),
        (0.6, -0.2),
    ];
    let notch = [
        (0.6, 0.0),
        (-0.6, 0.0),
        (-0.6, -1.0),
        (0.0, -0.4),
        (0.6, -1.0),
    ];
    pad("1", -0.508, "0.1 0.1", "A", &point) + &pad("2", 0.508, "1.2 0.5", "B", &notch)
}

/// A 20 by 12 mm board with the jumper in the middle and a pad
/// for each half to connect to.
fn board(layer: &str, angle: f64) -> BoardImport {
    let one = |name: &str, x: f64, net: &str| {
        format!(
            r#"(footprint "Test:One" (layer "F.Cu") (at {x} 6)
                (property "Reference" "{name}" (at 0 -2 0) (layer "F.SilkS"))
                (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "{net}")))"#
        )
    };
    let text = format!(
        r#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 20 12) (layer "Edge.Cuts"))
        (footprint "Test:Jumper" (layer "{layer}") (at 10 6 {angle})
            (property "Reference" "JP1" (at 0 -2 0) (layer "F.SilkS"))
            {}) {} {})"#,
        halves(layer, angle),
        one("J1", 3.0, "A"),
        one("J2", 17.0, "B"),
    );
    import_board(&text, "jumper").unwrap()
}

fn half(copper: &BoardCopper, number: i32) -> &PadSite {
    let found = |p: &&PadSite| p.reference == "JP1" && p.number == number;
    copper.pads.iter().find(found).unwrap()
}

/// How far `outline` is from `pad`'s copper.
fn apart(pad: &PadSite, outline: &[Pt]) -> f64 {
    (0..outline.len())
        .map(|i| pad.distance_to_segment(outline[i], outline[(i + 1) % outline.len()]))
        .fold(f64::MAX, f64::min)
}

#[test]
fn a_solder_jumpers_halves_stay_apart_and_route() {
    for (layer, angle) in [("F.Cu", 0.0), ("F.Cu", 30.0), ("B.Cu", 0.0), ("B.Cu", 90.0)] {
        let case = format!("{layer} at {angle}");
        let import = board(layer, angle);
        let copper = BoardCopper::new(&import.drawing, &import.footprints);
        let (a, b) = (half(&copper, 1), half(&copper, 2));
        assert!(a.contains(a.center) && b.contains(b.center), "{case}");
        let gap = apart(a, b.edges().unwrap());
        assert!((gap - GAP).abs() < 1e-6, "{case}: {gap}");
        // The pointed half is on the side of the footprint KiCad has it.
        let kicad = Pt::new(0.0, 0.508).rotated(angle.to_radians(), Pt::ORIGIN);
        let kicad = if layer == "B.Cu" && angle == 0.0 {
            Pt::new(0.0, -0.508)
        } else {
            kicad
        };
        if angle < 90.0 {
            assert!(
                a.center.distance(Pt::new(10.0, 6.0) + kicad) < 1e-6,
                "{case}"
            );
        }

        let wanted = wanted(&import.drawing, &import.footprints);
        assert_eq!(wanted.len(), 2, "{case}");
        let engines: [&'static dyn RouteEngine; 2] = [&TOPOLOGICAL, &MAZE];
        let found = candidates_every(
            &import.drawing,
            &import.footprints,
            &wanted,
            &engines,
            None,
            &mut || true,
            &mut |_| {},
        );
        let best = &found[best_first(&found)[0]];
        assert_eq!(best.suggestions.len(), 2, "{case}: both connections");
    }
}

#[test]
fn a_pour_and_the_gerbers_follow_a_pads_outline() {
    let mut import = board("F.Cu", 0.0);
    let page = import.drawing.board_page_index().unwrap();
    let board = import.drawing.pages[page].board.as_mut().unwrap();
    board.zones.push(Zone::new("B", CopperLayer::Top));
    let fills = ecad_core::pour::fill_board(&import.drawing, &import.footprints);
    let copper = BoardCopper::with_fills(&import.drawing, &import.footprints, Some(&fills));
    let a = half(&copper, 1);
    let nearest = fills[0]
        .shapes
        .iter()
        .flatten()
        .map(|contour| apart(a, contour))
        .fold(f64::MAX, f64::min);
    // As near as the pad's own clearance lets it, nearer than its net's.
    let gap = a.clearance.expect("the jumper's own clearance");
    assert!(gap < board_of(&import.drawing).clearance);
    assert!(nearest > gap - 1e-3, "the fill is {nearest} mm from pad 1");
    // Joined to its own half through the spokes.
    let netlist = Netlist::new(&import.drawing);
    let open: Vec<&str> = copper
        .unrouted()
        .iter()
        .map(|l| netlist.nets[l.net].name.as_str())
        .collect();
    assert_eq!(open, ["A"]);
    assert_eq!(
        errors(&import.drawing, &import.footprints),
        Vec::<String>::new()
    );

    let made = manufacturing(&import.drawing, &import.footprints, "t").unwrap();
    let file = |name: &str| &made.files.iter().find(|(n, _)| n == name).unwrap().1;
    // The point of pad 1: 0.4 mm below its centre, at (10, 6.108).
    assert!(file("t-F_Cu.gbr").contains("X10000000Y6108000D0"));
    assert!(!file("t-F_Cu.gbr").contains("R,1.2"), "not as its box");
}

#[test]
fn a_custom_pads_shapes_add_up_to_one_outline() {
    let pads = |primitives: &str| {
        let text = format!(
            r#"(footprint "Test:Shapes" (pad "1" smd custom (at 2 0) (size 1 1) (layers "F.Cu")
                (options (clearance outline) (anchor rect)) (primitives {primitives})))"#
        );
        import_footprint(&text).unwrap().pads
    };
    // A plain rectangle is one, centred on itself.
    let plain = pads("(gr_rect (start -0.5 -0.5) (end 2.5 0.5) (width 0) (fill yes))");
    assert_eq!(plain.len(), 1);
    assert!(plain[0].polygon.is_empty());
    assert_eq!((plain[0].center, plain[0].size.0), (Pt::new(3.0, 0.0), 3.0));

    // A ring joined to the anchor by a line keeps its hole.
    let ring = pads(
        "(gr_circle (center 4 0) (end 5 0) (width 0.2) (fill none))
         (gr_line (start 0 0) (end 3 0) (width 0.2))",
    );
    assert_eq!(ring.len(), 1);
    assert_eq!(ring[0].center, Pt::new(2.0, 0.0));
    assert!(ring[0].contains(Pt::new(7.05, 0.02)) && !ring[0].contains(Pt::new(6.3, 0.2)));

    // Its curve is close to KiCad's, whose edge is 1.1 mm out (looked at on
    // the half away from the line).
    for k in 0..90 {
        let turn = (k as f64 / 90.0 - 0.5) * std::f64::consts::PI;
        let at = |out: f64| Pt::new(6.0, 0.0) + Pt::new(out, 0.0).rotated(turn, Pt::ORIGIN);
        assert!(
            ring[0].contains(at(1.09)) && !ring[0].contains(at(1.11)),
            "{k}"
        );
    }

    // Copper in two pieces is two pads of one number, each centred on
    // its own copper.
    let apart = pads(
        "(gr_poly (pts (xy 3 0) (xy 5 0) (xy 5 2)) (width 0) (fill yes))
         (gr_line (start 0 0) (end 0 1) (width 0.4))",
    );
    assert_eq!(apart.len(), 2);
    assert!(apart.iter().all(|p| p.number == 1 && p.contains(p.center)));
}

#[test]
fn a_polygon_pad_resizes_and_becomes_a_plain_shape_where_it_is() {
    let text = format!("(footprint \"Test:Jumper\" {})", halves("F.Cu", 0.0));
    let mut pad = import_footprint(&text).unwrap().pads.remove(1);
    let was = pad.bounds();
    let mut wide = pad.clone();
    wide.resize(ecad_core::model::Size::new(2.4, pad.size.1));
    assert!((wide.bounds().w - 2.4).abs() < 1e-9);
    pad.set_shape(PadShape::Rect);
    assert!(pad.polygon.is_empty());
    let now = pad.bounds();
    assert!(was.center().distance(now.center()) < 1e-9 && (was.h - now.h).abs() < 1e-9);
}
