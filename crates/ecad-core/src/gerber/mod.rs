//! Manufacturing export: Gerber X2 copper, mask, paste, silkscreen and outline
//! layers, an Excellon drill file, and the assembly files (positions + BOM).
//!
//! Silkscreen reference text is not drawn into the Gerber: that needs font
//! glyph outlines, which this crate does not have. Footprint outlines are.

mod font;
mod manufacturing;
mod writer;
pub(crate) use self::font::*;
pub use self::manufacturing::*;
pub(crate) use self::writer::*;

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;

use crate::board::{BoardPlacement, CopperLayer, Footprint, FootprintLayer, PadShape};
use crate::board_copper::{BoardCopper, PadSite};
use crate::geometry::Pt;
use crate::model::{Drawing, Primitive, PrimitiveKind};
use crate::primitive::Arc;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, Pad, Track};
    use crate::model::{Page, Part, Size};
    use uuid::Uuid;

    #[test]
    fn dashed_silk_is_split_into_dashes() {
        let mut line = Primitive::new(
            PrimitiveKind::Line,
            vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)],
        );
        line.line_width = 0.5;
        assert_eq!(styled_polylines(&line, 24).len(), 1);
        line.line_style = crate::LineStyle::Dashed;
        // 3 mm dashes with 1.5 mm gaps: 0-3, 4.5-7.5, 9-10.
        assert_eq!(styled_polylines(&line, 24).len(), 3);
    }

    fn sample_drawing() -> Drawing {
        let mut board = Board::default();
        board.placements.push(BoardPlacement {
            id: Uuid::nil(),
            part: Uuid::nil(),
            footprint: "TEST".to_string(),
            offset: Pt::new(10.0, 10.0),
            rotation: 0.0,
            side: None,
            ..BoardPlacement::default()
        });
        board.tracks.push(Track::new(
            CopperLayer::Top,
            0.25,
            vec![Pt::new(0.0, 0.0), Pt::new(5.0, 0.0)],
        ));
        Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: Vec::new(),
                board: Some(board),
                ..Page::default()
            }],
            ..Drawing::default()
        }
    }

    fn sample_footprint() -> Footprint {
        Footprint {
            name: "TEST".to_string(),
            pads: vec![
                Pad {
                    number: 1,
                    center: Pt::new(-1.0, 0.0),
                    size: Size::new(1.0, 0.6),
                    ..Pad::default()
                },
                Pad {
                    number: 2,
                    center: Pt::new(1.0, 0.0),
                    size: Size::new(1.0, 0.6),
                    ..Pad::default()
                },
                // A slotted through-hole pad, its hole offset.
                Pad {
                    number: 3,
                    shape: PadShape::Oval,
                    center: Pt::new(5.0, 0.0),
                    size: Size::new(2.0, 3.0),
                    drill: Some(1.0),
                    slot: Some(Size::new(1.0, 2.0)),
                    drill_offset: Some(Pt::new(0.0, 0.5)),
                    ..Pad::default()
                },
                // A pad with no paste.
                Pad {
                    number: 4,
                    center: Pt::new(-5.0, 0.0),
                    size: Size::new(1.0, 1.0),
                    no_paste: true,
                    ..Pad::default()
                },
                // A mounting hole.
                Pad {
                    shape: PadShape::Circle,
                    center: Pt::new(0.0, 3.0),
                    size: Size::new(3.0, 3.0),
                    drill: Some(3.0),
                    unplated: true,
                    ..Pad::default()
                },
            ],
            ..Footprint::default()
        }
    }

    #[test]
    fn manufacturing_writes_the_expected_files() {
        let drawing = sample_drawing();
        let mut footprints = HashMap::new();
        footprints.insert("TEST".to_string(), sample_footprint());
        let output = manufacturing(&drawing, &footprints, "test").expect("output");
        let names: Vec<&str> = output.files.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"test-F_Cu.gbr"));
        assert!(names.contains(&"test-B_Cu.gbr"));
        assert!(names.contains(&"test-F_Mask.gbr"));
        assert!(names.contains(&"test-Edge_Cuts.gbr"));
        assert!(names.contains(&"test.drl"));
        assert!(names.contains(&"test-bom.csv"));
        assert!(names.contains(&"test-positions.csv"));
        assert!(names.contains(&"test-fabrication.txt"));

        let copper = &output
            .files
            .iter()
            .find(|(n, _)| n == "test-F_Cu.gbr")
            .unwrap()
            .1;
        assert!(copper.contains("%TF.FileFunction,Copper,L1,Top*%"));
        assert!(copper.contains("%FSLAX46Y46*%"));
        assert!(copper.contains("M02*"));
        assert!(copper.contains("D03*") || copper.contains("D01*"));

        let drill = &output
            .files
            .iter()
            .find(|(n, _)| n == "test.drl")
            .unwrap()
            .1;
        assert!(drill.contains("M48"));
        assert!(drill.contains("M30"));
        // The mounting hole goes in a file of its own, and nowhere in copper.
        assert!(!drill.contains("C3.000"));
        let npth = &output
            .files
            .iter()
            .find(|(n, _)| n == "test-NPTH.drl")
            .unwrap()
            .1;
        assert!(npth.contains("T1C3.000") && npth.contains("X10.000Y13.000"));
        // The slot is routed between its ends, about the offset hole.
        assert!(drill.contains("T1C1.000"), "{drill}");
        assert!(drill.contains("X15.000Y10.000G85X15.000Y11.000"), "{drill}");
        // Paste for the two plain pads only.
        let paste = &output
            .files
            .iter()
            .find(|(n, _)| n == "test-F_Paste.gbr")
            .unwrap()
            .1;
        assert_eq!(paste.matches("D03*").count(), 2, "{paste}");
    }

    #[test]
    fn parts_the_footprint_leaves_out_stay_out_of_the_bom_and_positions() {
        let mut drawing = sample_drawing();
        let pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(0.0, 0.0)]);
        let info = crate::model::PartInfo {
            prefix: "R".into(),
            index: Some(1),
            ..crate::model::PartInfo::default()
        };
        let mut part = Part::new(vec![pin], Some(info));
        part.id = Uuid::nil();
        drawing.pages[0].parts.push(part);
        let mut footprint = sample_footprint();
        footprint.attributes.exclude_from_bom = true;
        let footprints = HashMap::from([("TEST".to_string(), footprint)]);
        let output = manufacturing(&drawing, &footprints, "test").expect("output");
        let file = |name: &str| {
            output
                .files
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, text)| text.lines().count())
        };
        // The BOM keeps just its header; the positions still list the part.
        assert_eq!(file("test-bom.csv"), Some(1));
        assert_eq!(file("test-positions.csv"), Some(2));
    }

    #[test]
    fn reference_strokes_are_lines() {
        let strokes = ref_polylines("R1", 1.0, Pt::ORIGIN, false);
        assert!(!strokes.is_empty());
        assert!(strokes.iter().all(|run| run.len() >= 2));
    }
}
