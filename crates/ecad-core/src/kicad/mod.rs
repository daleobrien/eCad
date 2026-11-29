//! KiCad import.
//!
//! A small S-expression reader for KiCad 6+ files, plus a `.kicad_mod`
//! footprint converter (KiCad is y-down millimetres; eCad is y-up). The symbol
//! library and schematic importers build on the same parser.

mod footprint;
mod schematic;
mod sexpr;
mod symbol;
pub use self::footprint::*;
pub use self::schematic::*;
pub use self::sexpr::*;
pub use self::symbol::*;

use std::collections::HashMap;

use anyhow::{bail, Result};

use crate::board::{Footprint, Pad, PadShape};
use crate::geometry::Pt;
use crate::line_style::LineStyle;
use crate::model::{
    Drawing, LabelField, NetStyle, Page, Part, PartField, PartInfo, PinType, Primitive,
    PrimitiveKind, Size, TitleBlock,
};

/// eCad units per KiCad millimetre (2.54 mm = ten 100-mil grid steps).
const SCALE: f64 = 10.0 / 2.54;

fn round(p: Pt) -> Pt {
    Pt::new((p.x * 1e6).round() / 1e6, (p.y * 1e6).round() / 1e6)
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            origin: Pt::ORIGIN,
            rotation: 0.0,
            mirror_x: false,
            mirror_y: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_types_become_line_styles() {
        let root = parse("(fp_line (stroke (width 0.12) (type dash)))").unwrap();
        assert_eq!(stroke_style(&root), LineStyle::Dashed);
        let root = parse("(fp_line (stroke (width 0.12) (type dash_dot)))").unwrap();
        assert_eq!(stroke_style(&root), LineStyle::DashDot);
        let root = parse("(fp_line (stroke (width 0.12)))").unwrap();
        assert_eq!(stroke_style(&root), LineStyle::Solid);
    }

    #[test]
    fn parses_lists_and_atoms() {
        let e = parse(r#"(a "hello world" (b 1 2))"#).unwrap();
        assert_eq!(e.head(), Some("a"));
        assert_eq!(e.atom(1), Some("hello world"));
        assert_eq!(e.child("b").and_then(|b| b.number(2)), Some(2.0));
    }

    #[test]
    fn imports_a_footprint() {
        let text = r#"(footprint "Test:0603" (layer "F.Cu") (descr "chip")
            (pad "1" smd rect (at -0.8 0) (size 0.8 0.9) (layers "F.Cu"))
            (pad "2" smd rect (at 0.8 0) (size 0.8 0.9))
            (fp_line (start -1 -0.5) (end 1 -0.5) (layer "F.SilkS") (stroke (width 0.12)))
            (fp_line (start 1 0.5) (end -1 0.5) (layer "F.Fab"))
        )"#;
        let fp = import_footprint(text).unwrap();
        assert_eq!(fp.name, "0603");
        assert_eq!(fp.description, "chip");
        assert_eq!(fp.pads.len(), 2);
        assert_eq!(fp.pads[0].number, 1);
        assert!((fp.pads[0].center.x + 0.8).abs() < 1e-9);
        // y is flipped: KiCad 0 stays 0 here; the size is carried through.
        assert_eq!(fp.pads[0].size, Size::new(0.8, 0.9));
        // Only the F.SilkS line becomes silkscreen.
        assert_eq!(fp.silk.len(), 1);
    }

    #[test]
    fn back_pads_and_bare_holes_keep_their_face_and_drill() {
        let text = r#"(footprint "Test:Socket"
            (pad "1" smd rect (at -3 0) (size 2.6 2.6) (layers "F.Cu" "F.Paste" "F.Mask"))
            (pad "1" smd rect (at 3 0) (size 2.6 2.6) (layers "B.Cu" "B.Paste" "B.Mask"))
            (pad "" np_thru_hole circle (at 0 0) (size 3 3) (drill 3) (layers "*.Cu" "*.Mask"))
            (pad "2" thru_hole circle (at 0 5) (size 1.7 1.7) (drill 1) (layers "*.Cu" "*.Mask"))
        )"#;
        let fp = import_footprint(text).unwrap();
        let faces: Vec<(bool, bool, Option<f64>)> = fp
            .pads
            .iter()
            .map(|p| (p.back, p.unplated, p.drill))
            .collect();
        assert_eq!(
            faces,
            vec![
                (false, false, None),
                (true, false, None),
                (false, true, Some(3.0)),
                (false, false, Some(1.0)),
            ]
        );
    }

    #[test]
    fn rejects_a_non_footprint() {
        assert!(import_footprint("(kicad_sch (version 20211123))").is_err());
    }

    #[test]
    fn imports_symbols() {
        let text = r#"(kicad_symbol_lib (version 20211014)
          (symbol "Device:R"
            (property "Reference" "R" (at 0 0 0))
            (property "Value" "R" (at 0 0 0))
            (symbol "R_0_1"
              (rectangle (start -1 -2) (end 1 2) (stroke (width 0.2)) (fill (type none))))
            (symbol "R_1_1"
              (pin passive line (at -3 0 0) (length 2) (name "~" (effects)) (number "1" (effects)))
              (pin passive line (at 3 0 180) (length 2) (name "~" (effects)) (number "2" (effects))))
          )
        )"#;
        let parts = import_symbols(text).unwrap();
        assert_eq!(parts.len(), 1);
        let part = &parts[0].part;
        assert!(part.items.iter().any(|i| i.kind == PrimitiveKind::Pin));
        assert!(part
            .items
            .iter()
            .any(|i| i.kind == PrimitiveKind::Rectangle));
        assert_eq!(part.info.as_ref().unwrap().prefix, "R");
    }

    #[test]
    fn imports_a_schematic() {
        let text = r#"(kicad_sch (version 20211123) (paper "A4")
          (lib_symbols (symbol "Device:R"
            (property "Reference" "R" (at 0 0 0))
            (property "Value" "R" (at 0 0 0))
            (symbol "R_0_1"
              (rectangle (start -1 -2) (end 1 2) (stroke (width 0.2)) (fill (type none))))
            (symbol "R_1_1"
              (pin passive line (at -3 0 0) (length 2) (name "~" (effects)) (number "1" (effects)))
              (pin passive line (at 3 0 180) (length 2) (name "~" (effects)) (number "2" (effects))))))
          (symbol (lib_id "Device:R") (at 100 100 0) (unit 1)
            (property "Reference" "R1" (at 100 95 0))
            (property "Value" "10k" (at 100 105 0)))
          (wire (pts (xy 90 100) (xy 110 100)))
          (label "NET" (at 100 90 0))
        )"#;
        let result = import_schematic(text, "test").unwrap();
        let page = &result.drawing.pages[0];
        assert!(page.parts.iter().any(|p| p
            .info
            .as_ref()
            .map(|i| i.reference() == "R1")
            .unwrap_or(false)));
        assert!(page
            .parts
            .iter()
            .any(|p| p.items.iter().any(|i| i.kind == PrimitiveKind::Wire)));
        assert!(page.parts.iter().any(|p| p
            .items
            .iter()
            .any(|i| i.kind == PrimitiveKind::NetLabel && i.text == "NET")));
        assert!(result.drawing.title_block.is_none());
    }

    #[test]
    fn imports_a_through_hole_pad() {
        let text =
            r#"(footprint "TH" (pad "1" thru_hole oval (at 0 0 90) (size 1.6 1.0) (drill 0.8)))"#;
        let fp = import_footprint(text).unwrap();
        assert_eq!(fp.pads.len(), 1);
        assert_eq!(fp.pads[0].shape, PadShape::Oval);
        assert_eq!(fp.pads[0].drill, Some(0.8));
        assert!((fp.pads[0].rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn rejects_an_unclosed_list() {
        assert!(parse("(a (b)").is_err());
    }
}
