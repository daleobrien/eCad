//! KiCad import, and boards exported to it (`board/write.rs`).
//!
//! A small S-expression reader for KiCad 6+ files, plus a `.kicad_mod`
//! footprint converter (KiCad is y-down millimetres; eCad is y-up). The symbol
//! library, schematic and board (`board/`) importers build on the same parser.

mod artwork;
mod board;
mod custom_pad;
mod footprint;
mod footprint_graphics;
mod schematic;
mod sexpr;
mod symbol;
pub use self::board::{
    added_copper, export_board, import_board, import_board_file, with_copper, AddedCopper,
    AddedTrack, AddedVia, BoardExport, BoardImport,
};
pub use self::footprint::*;
pub use self::schematic::*;
pub use self::sexpr::*;
pub use self::symbol::*;

use std::collections::HashMap;

use anyhow::{bail, Result};
use uuid::Uuid;

use crate::board::{Footprint, Pad, PadShape};
use crate::geometry::{Pt, Rect};
use crate::line_style::LineStyle;
use crate::model::{
    unit_letter, Drawing, LabelField, NetStyle, Page, Part, PartField, PartInfo, PinType,
    Primitive, PrimitiveKind, Size, TitleBlock, Unit,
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
        // The F.SilkS line is silkscreen; the F.Fab one goes on the fab layer.
        assert_eq!(fp.silk().count(), 1);
        assert_eq!(
            fp.graphics_on(crate::board::FootprintLayer::Fab, false)
                .count(),
            1
        );
    }

    /// A trimmed copy of a KiCad 5 reversible key-switch socket.
    const SOCKET: &str = r#"(module Kailh_socket_PG1350_reversible (layer F.Cu) (tedit 5DD510DD)
          (descr "Kailh \"Choc\" PG1350 keyswitch reversible socket mount")
          (attr smd)
          (fp_text reference REF** (at 4.445 -1.905) (layer F.SilkS)
            (effects (font (size 1 1) (thickness 0.15))))
          (fp_text value Kailh_socket_PG1350_reversible (at 0 8.89) (layer F.Fab) hide
            (effects (font (size 1 1) (thickness 0.15))))
          (fp_text user %R (at -4.445 -1.905) (layer B.SilkS)
            (effects (font (size 1 1) (thickness 0.15)) (justify mirror)))
          (fp_line (start -2.6 -3.1) (end 2.6 -3.1) (layer Eco2.User) (width 0.15))
          (fp_line (start -7 -6) (end -7 -7) (layer F.SilkS) (width 0.15))
          (fp_line (start -7 -7) (end -6 -7) (layer B.SilkS) (width 0.15))
          (fp_line (start -7.5 -7.5) (end 7.5 -7.5) (layer B.Fab) (width 0.15))
          (fp_arc (start 2.5 6.7) (end 2 6.7) (angle 90) (layer F.SilkS) (width 0.15))
          (pad 1 smd rect (at 3.275 5.95) (size 2.6 2.6) (layers B.Cu B.Paste B.Mask))
          (pad "" np_thru_hole circle (at 0 0) (size 3.429 3.429) (drill 3.429) (layers *.Cu *.Mask))
        )"#;

    #[test]
    fn a_kicad_5_footprint_keeps_its_layers_text_and_arcs() {
        use crate::board::{FootprintLayer as L, FootprintTextKind as K};
        let fp = import_footprint(SOCKET).unwrap();
        assert_eq!(fp.name, "Kailh_socket_PG1350_reversible");
        assert!(fp.attributes.is_default());
        // Each face's silkscreen, the back fab outline and the user drawing.
        assert_eq!(fp.graphics_on(L::Silk, false).count(), 2);
        assert_eq!(fp.graphics_on(L::Silk, true).count(), 1);
        assert_eq!(fp.graphics_on(L::Fab, true).count(), 1);
        assert_eq!(fp.graphics_on(L::User, false).count(), 1);
        // The old-style arc: centre (2.5, 6.7), from (2, 6.7), a quarter turn
        // that ends at (2.5, 6.2) on KiCad's page (y flipped here).
        let arc = fp
            .silk()
            .find(|p| p.kind == PrimitiveKind::Arc3pt)
            .expect("the arc");
        let end = arc.points[2];
        assert!(
            (end.x - 2.5).abs() < 1e-9 && (end.y + 6.2).abs() < 1e-9,
            "{end:?}"
        );
        // The reference on the front silk, the value hidden on the fab layer,
        // and a reference on the back silk.
        let texts: Vec<(K, L, bool, bool)> = fp
            .texts
            .iter()
            .map(|t| (t.kind, t.layer, t.back, t.hidden))
            .collect();
        assert_eq!(
            texts,
            vec![
                (K::Reference, L::Silk, false, false),
                (K::Value, L::Fab, false, true),
                (K::User, L::Silk, true, false),
            ]
        );
        assert!((fp.texts[0].at.y - 1.905).abs() < 1e-9);
        // The pads: a back one with paste and mask, and a bare hole.
        assert!(fp.pads[0].back && !fp.pads[0].no_paste && !fp.pads[0].no_mask);
        assert!(fp.pads[1].unplated && fp.pads[1].drill == Some(3.429));
    }

    #[test]
    fn newer_footprints_keep_properties_attributes_and_pad_details() {
        let text = r#"(footprint "Test:Header" (version 20240108)
            (attr through_hole exclude_from_bom dnp)
            (property "Reference" "REF**" (at 0 -2 90) (layer "F.SilkS")
              (effects (font (size 0.8 0.8))))
            (property "Value" "X" (at 0 2) (layer "F.Fab") (hide yes))
            (property "Datasheet" "" (at 0 0) (layer "F.Fab") (hide yes))
            (fp_rect (start -1 -1) (end 1 1) (layer "F.CrtYd") (fill none))
            (fp_arc (start -1 0) (mid 0 1) (end 1 0) (layer "F.SilkS"))
            (pad "1" thru_hole oval (at 0 0) (size 1.7 2.5) (drill oval 1 1.8 (offset 0 0.2))
              (layers "*.Cu" "*.Mask") (solder_mask_margin 0.05))
            (pad "2" smd roundrect (at 3 0) (size 1 0.6) (layers "F.Cu" "F.Mask")
              (roundrect_rratio 0.15))
            (pad "3" smd custom (at 6 0) (size 0.5 0.5) (layers "F.Cu" "F.Paste" "F.Mask")
              (primitives (gr_poly (pts (xy -1 -0.25) (xy 2 -0.25) (xy 2 0.25) (xy -1 0.25)))))
        )"#;
        let fp = import_footprint(text).unwrap();
        let a = &fp.attributes;
        assert!(a.through_hole && a.exclude_from_bom && a.not_fitted && !a.board_only);
        // The datasheet property isn't kept; the value is hidden.
        assert_eq!(fp.texts.len(), 2);
        assert!(fp.texts[1].hidden && !fp.texts[0].hidden);
        assert!((fp.texts[0].rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert!((fp.texts[0].size - 0.8).abs() < 1e-9);
        assert_eq!(
            fp.graphics_on(crate::board::FootprintLayer::Courtyard, false)
                .count(),
            1
        );
        assert_eq!(
            fp.silk().next().map(|p| p.kind),
            Some(PrimitiveKind::Arc3pt)
        );
        // A slot, offset in the pad, with its own mask margin. KiCad's
        // offset moves the copper off the hole, which stays at the pad's
        // `at` (0.2 down the page is 0.2 down in eCad's y-up).
        let slot = &fp.pads[0];
        assert_eq!(
            (slot.drill, slot.slot),
            (Some(1.0), Some(Size::new(1.0, 1.8)))
        );
        assert_eq!(slot.center, Pt::new(0.0, -0.2));
        assert_eq!(slot.drill_offset, Some(Pt::new(0.0, 0.2)));
        assert_eq!(slot.hole_center(), Pt::ORIGIN);
        assert_eq!(slot.mask_margin, Some(0.05));
        // A rounded pad without paste.
        let round = &fp.pads[1];
        assert_eq!(round.roundrect_ratio, Some(0.15));
        assert!(round.no_paste && !round.no_mask);
        // The custom pad covers its shapes: x from 5 to 8.
        let custom = &fp.pads[2];
        assert_eq!(custom.shape, PadShape::Rect);
        assert!((custom.center.x - 6.5).abs() < 1e-9 && (custom.size.0 - 3.0).abs() < 1e-9);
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
    fn paste_windows_are_not_pads() {
        // KiCad's library draws an exposed pad's paste as pads named ""
        // on paste alone; only the copper pad is a pad.
        let text = r#"(footprint "Test:QFN"
            (pad "9" smd rect (at 0 0) (size 2 2) (layers "F.Cu" "F.Mask"))
            (pad "" smd rect (at -0.5 -0.5) (size 0.8 0.8) (layers "F.Paste"))
            (pad "" smd rect (at 0.5 0.5) (size 0.8 0.8) (layers "F.Paste"))
            (pad "" np_thru_hole circle (at 3 0) (size 1 1) (drill 1) (layers "*.Mask"))
        )"#;
        let fp = import_footprint(text).unwrap();
        let numbers: Vec<i32> = fp.pads.iter().map(|p| p.number).collect();
        assert_eq!(numbers, vec![9, 0]);
        assert!(fp.pads[1].unplated);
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
    fn imports_a_multi_unit_symbol_as_one_part() {
        let text = r#"(kicad_symbol_lib (version 20211014)
          (symbol "Amp:Dual"
            (property "Reference" "U" (at 0 0 0))
            (property "Value" "Dual" (at 0 0 0))
            (symbol "Dual_1_1"
              (pin input line (at -5 0 0) (length 2) (name "IN" (effects)) (number "1" (effects))))
            (symbol "Dual_2_1"
              (pin output line (at 5 0 180) (length 2) (name "OUT" (effects)) (number "2" (effects)))))
        )"#;
        let parts = import_symbols(text).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].filename, "Amp-Dual");
        let part = &parts[0].part;
        assert_eq!(part.unit_count(), 2);
        assert_eq!(part.unit_name(1), "A");
        assert_eq!(part.unit_name(2), "B");
        let number = |unit: usize| {
            part.unit_items(unit)
                .iter()
                .find(|item| item.kind == PrimitiveKind::Pin)
                .map(|pin| pin.number)
        };
        assert_eq!(number(1), Some(1));
        assert_eq!(number(2), Some(2));
        assert!(part
            .info
            .as_ref()
            .unwrap()
            .fields
            .iter()
            .all(|field| field.name != "Unit"));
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
    fn units_of_one_symbol_share_a_reference_and_group() {
        let text = r#"(kicad_sch (version 20211123) (paper "A4")
          (lib_symbols (symbol "Amp:Dual"
            (property "Reference" "U" (at 0 0 0))
            (property "Value" "Dual" (at 0 0 0))
            (symbol "Dual_1_1"
              (pin input line (at -5 0 0) (length 2) (name "IN" (effects)) (number "1" (effects))))
            (symbol "Dual_2_1"
              (pin output line (at 5 0 180) (length 2) (name "OUT" (effects)) (number "2" (effects))))))
          (symbol (lib_id "Amp:Dual") (at 100 100 0) (unit 1)
            (property "Reference" "U1" (at 100 95 0))
            (property "Value" "Dual" (at 100 105 0)))
          (symbol (lib_id "Amp:Dual") (at 150 100 0) (unit 2)
            (property "Reference" "U1" (at 150 95 0))
            (property "Value" "Dual" (at 150 105 0)))
        )"#;
        let result = import_schematic(text, "test").unwrap();
        let units: Vec<&Part> = result.drawing.pages[0]
            .parts
            .iter()
            .filter(|part| part.unit.is_some())
            .collect();
        assert_eq!(units.len(), 2);
        let first = units[0].unit.as_ref().unwrap();
        let second = units[1].unit.as_ref().unwrap();
        assert_eq!(first.group, second.group);
        assert_eq!((first.number, second.number), (1, 2));
        assert_eq!(units[0].reference_text(), "U1A");
        assert_eq!(units[1].reference_text(), "U1B");
        let issues = crate::design_check::DesignCheck::run(&result.drawing);
        assert!(
            !issues
                .iter()
                .any(|issue| issue.message.contains("used 2 times")),
            "{issues:?}"
        );
    }

    #[test]
    fn unannotated_units_are_not_joined_up() {
        // Two dual parts, neither annotated: their units can't be told apart
        // by reference, so each stays its own part until annotated.
        let unit = |at: i32, unit: i32| {
            format!(
                r#"(symbol (lib_id "Amp:Dual") (at {at} 100 0) (unit {unit})
            (property "Reference" "U?" (at {at} 95 0))
            (property "Value" "Dual" (at {at} 105 0)))"#
            )
        };
        let text = format!(
            r#"(kicad_sch (version 20211123) (paper "A4")
          (lib_symbols (symbol "Amp:Dual"
            (property "Reference" "U" (at 0 0 0))
            (property "Value" "Dual" (at 0 0 0))
            (symbol "Dual_1_1"
              (pin input line (at -5 0 0) (length 2) (name "IN" (effects)) (number "1" (effects))))
            (symbol "Dual_2_1"
              (pin output line (at 5 0 180) (length 2) (name "OUT" (effects)) (number "2" (effects))))))
          {} {} {} {}
        )"#,
            unit(50, 1),
            unit(100, 2),
            unit(150, 1),
            unit(200, 2)
        );
        let result = import_schematic(&text, "test").unwrap();
        let groups: std::collections::HashSet<Uuid> = result.drawing.pages[0]
            .parts
            .iter()
            .filter_map(|part| part.unit.as_ref().map(|unit| unit.group))
            .collect();
        assert_eq!(groups.len(), 4);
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
