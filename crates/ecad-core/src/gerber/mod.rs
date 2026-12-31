//! Manufacturing export: Gerber X2 copper, mask, paste, silkscreen and outline
//! layers, an Excellon drill file, and the assembly files (positions + BOM,
//! with LCSC numbers from `lcsc.rs`).
//!
//! Silkscreen text (the footprints' own, as the board view shows it, and the
//! user's own, `board_text.rs`) is
//! drawn with a stroke font (`font.rs`), mirrored on the bottom face. Its
//! curves, circles, arcs and the corners of round-cornered pads are true
//! arcs (`path.rs`), as are a board's rounded track corners. None of it is
//! printed where the solder mask is open, on bare copper.

mod font;
mod glyphs;
mod lcsc;
mod manufacturing;
mod path;
mod writer;
pub use self::font::{bent_strokes, silk_strokes, text_width};
pub use self::manufacturing::*;
pub(crate) use self::path::*;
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
    use crate::arc_path::{ArcPath, Piece};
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
    fn footprint_silk_text_lands_on_its_face() {
        let draws = |bottom: bool, text: bool| {
            let mut drawing = sample_drawing();
            let board = drawing.pages[0].board.as_mut().expect("board");
            if bottom {
                board.placements[0].side = Some(CopperLayer::Bottom);
            }
            let mut footprint = sample_footprint();
            if text {
                footprint.texts.push(crate::FootprintText {
                    kind: crate::FootprintTextKind::User,
                    text: "AB".into(),
                    at: Pt::new(0.0, -4.0),
                    rotation: 0.0,
                    size: 1.0,
                    layer: FootprintLayer::Silk,
                    back: false,
                    hidden: false,
                });
            }
            let footprints = HashMap::from([("TEST".to_string(), footprint)]);
            let output = manufacturing(&drawing, &footprints, "test").expect("output");
            let count = |name: &str| {
                output
                    .files
                    .iter()
                    .find(|(n, _)| n == name)
                    .map_or(0, |(_, t)| t.matches("D01*").count())
            };
            (count("test-F_SilkS.gbr"), count("test-B_SilkS.gbr"))
        };
        let (top, _) = draws(false, false);
        let (top_text, bottom_text) = draws(false, true);
        assert!(top_text > top);
        assert_eq!(bottom_text, 0);
        // On a part on the bottom, the text goes on the bottom silkscreen.
        let (top_flipped, bottom_flipped) = draws(true, true);
        assert_eq!(top_flipped, 0);
        assert!(bottom_flipped > 0);
    }

    #[test]
    fn hidden_labels_are_left_off_the_silkscreen() {
        use crate::FootprintTextKind::{Reference, User, Value};
        // Strokes drawn with these texts in the footprint, and labels hidden.
        let draws = |kinds: &[crate::FootprintTextKind], reference: bool, value: bool| {
            let mut drawing = sample_drawing();
            drawing.pages[0].parts.push(Part {
                id: Uuid::nil(),
                info: Some(crate::model::PartInfo {
                    prefix: "R".into(),
                    index: Some(1),
                    value: "10k".into(),
                    ..Default::default()
                }),
                ..Part::default()
            });
            let placement = &mut drawing.pages[0].board.as_mut().expect("board").placements[0];
            placement.hide_reference = reference;
            placement.hide_value = value;
            let mut footprint = sample_footprint();
            for (i, kind) in kinds.iter().enumerate() {
                footprint.texts.push(crate::FootprintText {
                    kind: *kind,
                    text: "AB".into(),
                    at: Pt::new(0.0, -4.0 - 2.0 * i as f64),
                    rotation: 0.0,
                    size: 1.0,
                    layer: FootprintLayer::Silk,
                    back: false,
                    hidden: false,
                });
            }
            let footprints = HashMap::from([("TEST".to_string(), footprint)]);
            let output = manufacturing(&drawing, &footprints, "test").expect("output");
            let silk = output.files.iter().find(|(n, _)| n == "test-F_SilkS.gbr");
            silk.map_or(0, |(_, t)| t.matches("D01*").count())
        };
        // The reference printed where the footprint places none goes too.
        let bare = draws(&[], true, false);
        assert!(bare < draws(&[], false, false));
        // One the footprint places isn't printed elsewhere instead.
        assert_eq!(draws(&[Reference], true, false), bare);
        assert!(draws(&[Value], true, false) > bare);
        assert_eq!(draws(&[Value], true, true), bare);
        // The footprint's own words stay.
        assert!(draws(&[User], true, true) > bare);
    }

    #[test]
    fn the_boards_own_text_is_made() {
        use crate::board_text::BoardText;
        let mut text = BoardText::new("eCad", Pt::new(20.0, 20.0));
        let silk = |text: &BoardText| {
            let mut drawing = sample_drawing();
            let board = drawing.pages[0].board.as_mut().unwrap();
            board.texts.push(text.clone());
            let output = manufacturing(&drawing, &HashMap::new(), "test").expect("output");
            ["test-F_SilkS.gbr", "test-B_SilkS.gbr"].map(|name| {
                let file = output.files.iter().find(|(n, _)| n == name);
                file.map(|(_, text)| text.clone()).unwrap_or_default()
            })
        };
        // Drawn as on screen, straight or curved, on the face it's on.
        for (radius, back) in [(0.0, false), (5.0, false), (-5.0, true)] {
            (text.radius, text.back) = (radius, back);
            let [top, bottom] = silk(&text);
            let (on, off) = if back { (bottom, top) } else { (top, bottom) };
            assert!(!off.contains("D01*"));
            assert_eq!(on.matches("D02*").count(), text.strokes().len());
            for path in text.strokes() {
                let start = path.start;
                let micro = |v: f64| (v * 1e6).round() as i64;
                let move_to = format!("X{}Y{}D02*", micro(start.x), micro(start.y));
                assert!(on.contains(&move_to), "{move_to}");
            }
        }
        // A note isn't printed.
        text.layer = FootprintLayer::User;
        assert!(silk(&text).iter().all(|file| !file.contains("D01*")));
    }

    #[test]
    fn silk_strokes_read_upright_and_mirror_about_their_centre() {
        let c = Pt::new(10.0, 20.0);
        let plain = super::silk_strokes("L", 2.0, c, false);
        let mirrored = super::silk_strokes("L", 2.0, c, true);
        let pts = |runs: &Vec<ArcPath>| runs.iter().flat_map(ArcPath::flat).collect::<Vec<_>>();
        // An L's upright is at its left, its foot at the bottom (board y
        // goes up).
        let left = pts(&plain)
            .into_iter()
            .fold(f64::INFINITY, |x, p| x.min(p.x));
        let low = pts(&plain)
            .into_iter()
            .fold(f64::INFINITY, |y, p| y.min(p.y));
        assert!(left < c.x && low < c.y);
        // Mirrored, every point is the plain one turned about the centre.
        for (a, b) in pts(&plain).iter().zip(pts(&mirrored)) {
            assert!((a.x + b.x - 2.0 * c.x).abs() < 1e-9);
            assert!((a.y - b.y).abs() < 1e-9);
        }
    }

    #[test]
    fn silk_is_cleared_where_the_mask_is_open() {
        let line = Primitive::new(
            PrimitiveKind::Line,
            vec![Pt::new(-6.0, 0.0), Pt::new(6.0, 0.0)],
        );
        let mut footprint = sample_footprint();
        footprint.graphics.push(crate::board::FootprintGraphic {
            layer: FootprintLayer::Silk,
            item: line,
            back: false,
        });
        // Covered by the mask, so printed on.
        footprint.pads[3].no_mask = true;
        // A notch in the middle of a pad, which is a hole in its opening.
        footprint.pads[1].cuts = vec![crate::footprint::PadCut {
            at: Pt::ORIGIN,
            radius: 0.2,
        }];
        let footprints = HashMap::from([("TEST".to_string(), footprint)]);
        let output = manufacturing(&sample_drawing(), &footprints, "test").expect("output");
        let file = |name: &str| &output.files.iter().find(|(n, _)| n == name).unwrap().1;
        let (drawn, cleared) = file("test-F_SilkS.gbr")
            .split_once("%LPC*%")
            .expect("pads cleared");
        assert!(drawn.contains("X4000000Y10000000D02*"), "{drawn}");
        // Pads 1 and 3 and the mounting hole flashed, pad 2 a region.
        assert_eq!(cleared.matches("D03*").count(), 3, "{cleared}");
        assert_eq!(cleared.matches("G36*").count(), 1, "{cleared}");
        assert!(cleared.contains("X9000000Y10000000D03*"));
        assert!(!cleared.contains("X5000000Y10000000D03*"));
        // Nothing is drawn again once clearing starts.
        assert!(cleared.ends_with("%LPD*%\nM02*\n"), "{cleared}");
        assert_eq!(cleared.matches("%LPD*%").count(), 1);
        // Cleared 0.1 mm further out than the mask's opening, on every side.
        assert!(file("test-F_SilkS.gbr").contains("R,1.300000X0.900000"));
        assert!(!file("test-F_SilkS.gbr").contains("R,1.100000X0.700000"));
        assert!(file("test-F_Mask.gbr").contains("R,1.100000X0.700000"));
    }

    /// Follows the drawn arcs in `text`: each one's start, end, centre and
    /// whether it turns anticlockwise, in millimetres.
    fn arcs(text: &str) -> Vec<(Pt, Pt, Pt, bool)> {
        let number = |line: &str, letter: char| -> f64 {
            let rest = &line[line.find(letter).expect("a number") + 1..];
            let end = rest
                .find(|c: char| c != '-' && !c.is_ascii_digit())
                .unwrap_or(rest.len());
            rest[..end].parse::<f64>().expect("a number") / 1e6
        };
        let (mut at, mut motion, mut out) = (Pt::ORIGIN, "G01*", Vec::new());
        for line in text.lines() {
            if matches!(line, "G01*" | "G02*" | "G03*") {
                motion = line;
            }
            if !line.starts_with('X') {
                continue;
            }
            let to = Pt::new(number(line, 'X'), number(line, 'Y'));
            if line.ends_with("D01*") {
                assert_eq!(line.contains('I'), motion != "G01*", "{line}");
                if motion != "G01*" {
                    let center = at + Pt::new(number(line, 'I'), number(line, 'J'));
                    out.push((at, to, center, motion == "G03*"));
                }
            }
            at = to;
        }
        out
    }

    #[test]
    fn silk_arcs_are_true_arcs_and_turn_over_on_the_bottom() {
        let arc = Primitive::new(
            PrimitiveKind::Arc2pt,
            vec![Pt::ORIGIN, Pt::new(2.0, 0.0), Pt::new(0.0, 2.0)],
        );
        let circle = Primitive::new(
            PrimitiveKind::Circle2pt,
            vec![Pt::ORIGIN, Pt::new(1.0, 0.0)],
        );
        for bottom in [false, true] {
            let mut drawing = sample_drawing();
            let placement = {
                let board = drawing.pages[0].board.as_mut().expect("board");
                board.placements[0].rotation = 0.3;
                if bottom {
                    board.placements[0].side = Some(CopperLayer::Bottom);
                }
                board.placements[0].clone()
            };
            let mut footprint = sample_footprint();
            for item in [&arc, &circle] {
                footprint.graphics.push(crate::board::FootprintGraphic {
                    layer: FootprintLayer::Silk,
                    item: item.clone(),
                    back: false,
                });
            }
            let footprints = HashMap::from([("TEST".to_string(), footprint)]);
            let output = manufacturing(&drawing, &footprints, "test").expect("output");
            let name = if bottom {
                "test-B_SilkS.gbr"
            } else {
                "test-F_SilkS.gbr"
            };
            let text = &output.files.iter().find(|(n, _)| n == name).unwrap().1;
            assert!(text.find("G75*") < text.find("G03*").or(text.find("G02*")));
            // What's drawn, before the pads are cleared from it.
            let drawn = arcs(text.split("%LPC*%").next().unwrap());
            // The arc, and the circle in two halves.
            assert_eq!(drawn.len(), 3, "{text}");
            let near = |a: Pt, b: Pt| a.distance(b) < 2e-6;
            let (from, to, center, anticlockwise) = drawn[0];
            assert!(near(from, placement.world(Pt::new(2.0, 0.0))));
            assert!(near(to, placement.world(Pt::new(0.0, 2.0))));
            assert!(near(center, placement.world(Pt::ORIGIN)));
            assert_eq!(anticlockwise, !bottom);
            assert!(near(drawn[1].0, drawn[2].1) && near(drawn[1].1, drawn[2].0));
        }
    }

    #[test]
    fn silk_text_is_written_with_true_arcs() {
        let paths = silk_strokes("8", 1.0, Pt::new(5.0, 5.0), false);
        let mut silk = GerberWriter::new("Legend,Top", false);
        for path in &paths {
            silk.stroke(path, 0.1);
        }
        let drawn = arcs(&silk.text());
        assert!(!drawn.is_empty());
        for (from, to, center, _) in drawn {
            // The centre survives the file's rounding: as far from both ends.
            assert!((from.distance(center) - to.distance(center)).abs() < 1e-5);
        }
    }

    #[test]
    fn a_dashed_circle_stays_in_dashes_and_a_huge_arc_in_lines() {
        let mut circle = Primitive::new(
            PrimitiveKind::Circle2pt,
            vec![Pt::ORIGIN, Pt::new(5.0, 0.0)],
        );
        circle.line_width = 0.2;
        circle.line_style = crate::LineStyle::Dashed;
        assert!(silk_paths(&circle).len() > 2);
        let mut wide = Primitive::new(
            PrimitiveKind::Arc2pt,
            vec![Pt::ORIGIN, Pt::new(20_000.0, 0.0), Pt::new(20_000.0, 2.0)],
        );
        wide.line_width = 0.2;
        let paths = silk_paths(&wide);
        let straight = |p: &Piece| matches!(p, Piece::Line(_));
        assert!(paths[0].pieces.iter().all(straight));
    }

    #[test]
    fn filled_silk_is_filled() {
        let mut dot = Primitive::new(
            PrimitiveKind::Circle2pt,
            vec![Pt::new(-3.0, 2.0), Pt::new(-2.5, 2.0)],
        );
        let mut bar = Primitive::new(
            PrimitiveKind::Rectangle,
            vec![Pt::new(4.0, 4.0), Pt::new(5.0, 4.0), Pt::new(5.0, 5.0)],
        );
        let regions = |items: [&Primitive; 2]| {
            let mut footprint = sample_footprint();
            footprint.graphics = items
                .into_iter()
                .map(|item| crate::footprint::FootprintGraphic {
                    layer: FootprintLayer::Silk,
                    item: item.clone(),
                    back: false,
                })
                .collect();
            let footprints = HashMap::from([("TEST".to_string(), footprint)]);
            let output = manufacturing(&sample_drawing(), &footprints, "test").unwrap();
            let silk = output.files.iter().find(|(n, _)| n == "test-F_SilkS.gbr");
            silk.unwrap().1.matches("G36*").count()
        };
        assert_eq!(regions([&dot, &bar]), 0);
        dot.filled = true;
        bar.filled = true;
        assert_eq!(regions([&dot, &bar]), 2);
    }

    #[test]
    fn a_rounded_pad_has_four_quarter_turns() {
        let corners = |radius: f64| {
            let mut g = GerberWriter::new("Test", false);
            g.fill(&rounded_path(Pt::new(3.0, 4.0), 2.0, 1.0, radius, 0.4));
            // Straight again after it.
            g.line(&[Pt::ORIGIN, Pt::new(1.0, 0.0)], 0.1);
            arcs(&g.text())
        };
        let rounded = corners(0.25);
        assert_eq!(rounded.len(), 4);
        for (from, to, center, anticlockwise) in rounded {
            assert!(anticlockwise);
            assert!((from.distance(center) - 0.25).abs() < 2e-6);
            assert!((to.distance(center) - 0.25).abs() < 2e-6);
        }
        // Square corners, as when paste shrinks by more than the radius,
        // aren't arcs of nothing, which would read as whole circles.
        assert!(corners(0.0).is_empty());
        assert!(corners(-0.1).is_empty());
    }
}
