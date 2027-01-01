//! Drawing a new footprint on the PCB. Pads and lines drawn loose on the
//! board are *drafts*: they belong to no placement. Selecting some and
//! saving them makes a footprint of them, the way grouping schematic drawing
//! and making a part does.
//!
//! A draft is in board millimetres, y up. A draft pad's `back` and a
//! drawing's `back` mean the board's bottom face.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::board::Board;
use crate::footprint::{
    Footprint, FootprintAttributes, FootprintGraphic, FootprintLayer, FootprintText,
    FootprintTextKind, Pad, PadShape,
};
use crate::geometry::{Pt, Rect};
use crate::model::Size;
use crate::primitive::{Extent, Transform};

/// One loose pad or line on the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardDraft {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub item: DraftItem,
}

/// What a draft is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DraftItem {
    Pad(Pad),
    Graphic(FootprintGraphic),
}

/// The kinds of pad the toolbar places.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PadKind {
    /// A surface-mount pad: 1 × 0.6 mm.
    Smd,
    /// A through-hole pad: 1.7 mm round with a 1 mm hole.
    ThroughHole,
    /// A bare 3 mm mounting hole.
    Hole,
}

impl PadKind {
    /// A new pad of this kind centred on `at`, numbered `number` (a bare
    /// hole is always 0).
    pub fn pad(self, at: Pt, number: i32) -> Pad {
        match self {
            PadKind::Smd => Pad {
                number,
                shape: PadShape::RoundRect,
                center: at,
                size: Size::new(1.0, 0.6),
                ..Pad::default()
            },
            PadKind::ThroughHole => Pad {
                number,
                shape: PadShape::Circle,
                center: at,
                size: Size::new(1.7, 1.7),
                drill: Some(1.0),
                ..Pad::default()
            },
            PadKind::Hole => Pad {
                number: 0,
                shape: PadShape::Circle,
                center: at,
                size: Size::new(3.0, 3.0),
                drill: Some(3.0),
                unplated: true,
                ..Pad::default()
            },
        }
    }

    /// The kind of an existing pad.
    pub fn of(pad: &Pad) -> PadKind {
        match (pad.drill, pad.unplated) {
            (Some(_), true) => PadKind::Hole,
            (Some(_), false) => PadKind::ThroughHole,
            (None, _) => PadKind::Smd,
        }
    }
}

/// A grid of pads: `columns` across and `rows` down, `pitch` apart.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PadGrid {
    pub columns: usize,
    pub rows: usize,
    pub pitch: f64,
}

impl Default for PadGrid {
    /// A 1 × 4 row on 2.54 mm, like a pin header.
    fn default() -> Self {
        Self {
            columns: 4,
            rows: 1,
            pitch: 2.54,
        }
    }
}

impl PadGrid {
    /// The grid's pads of `kind`, the first centred on `origin`, numbered
    /// from `first` along each row, rows going down.
    pub fn pads(&self, kind: PadKind, origin: Pt, first: i32) -> Vec<Pad> {
        let mut pads = Vec::new();
        let mut number = first;
        for row in 0..self.rows.max(1) {
            for column in 0..self.columns.max(1) {
                let at = Pt::new(
                    origin.x + column as f64 * self.pitch,
                    origin.y - row as f64 * self.pitch,
                );
                pads.push(kind.pad(at, number));
                if kind != PadKind::Hole {
                    number += 1;
                }
            }
        }
        pads
    }
}

impl BoardDraft {
    pub fn pad(pad: Pad) -> BoardDraft {
        BoardDraft {
            id: Uuid::new_v4(),
            item: DraftItem::Pad(pad),
        }
    }

    pub fn graphic(graphic: FootprintGraphic) -> BoardDraft {
        BoardDraft {
            id: Uuid::new_v4(),
            item: DraftItem::Graphic(graphic),
        }
    }

    /// The area it covers, in board millimetres.
    pub fn bounds(&self) -> Rect {
        match &self.item {
            DraftItem::Pad(pad) => pad.bounds(),
            DraftItem::Graphic(graphic) => graphic.item.bounds(),
        }
    }

    /// How far `p` is from it: 0 on a pad, the distance to the line for a
    /// drawing.
    pub fn distance_to(&self, p: Pt) -> f64 {
        match &self.item {
            DraftItem::Pad(pad) if pad.contains(p) => 0.0,
            DraftItem::Pad(pad) => pad.center.distance(p) - pad.size.0.min(pad.size.1) / 2.0,
            DraftItem::Graphic(graphic) => graphic.item.distance_to(p),
        }
    }

    pub fn move_by(&mut self, d: Pt) {
        match &mut self.item {
            DraftItem::Pad(pad) => pad.center += d,
            DraftItem::Graphic(graphic) => graphic.item.move_by(d),
        }
    }

    /// Turn by `angle` radians anticlockwise about `about`. A pad turns its
    /// own shape too.
    pub fn rotate(&mut self, angle: f64, about: Pt) {
        match &mut self.item {
            DraftItem::Pad(pad) => {
                pad.center = pad.center.rotated(angle, about);
                pad.rotation = (pad.rotation + angle).rem_euclid(std::f64::consts::TAU);
            }
            DraftItem::Graphic(graphic) => graphic.item.rotate(angle, about),
        }
    }
}

impl Board {
    /// The number for the next pad: one more than the highest draft pad.
    pub fn next_pad_number(&self) -> i32 {
        self.drafts
            .iter()
            .filter_map(|d| match &d.item {
                DraftItem::Pad(pad) => Some(pad.number),
                DraftItem::Graphic(_) => None,
            })
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Turn the drafts and texts with these `ids` a quarter turn
    /// anticlockwise about the middle of the lot; a text alone turns about
    /// the middle of its words. Returns whether any turned.
    pub fn rotate_drafts(&mut self, ids: &HashSet<Uuid>) -> bool {
        let texts: Vec<_> = self.texts.iter().filter(|t| ids.contains(&t.id)).collect();
        let area = self
            .drafts
            .iter()
            .filter(|d| ids.contains(&d.id))
            .map(|d| d.bounds())
            .reduce(|a, b| a.union(b));
        let about = match (area, texts.as_slice()) {
            (None, []) => return false,
            (None, [text]) => text.at,
            _ => {
                let all = texts.iter().map(|t| t.bounds()).chain(area);
                all.reduce(|a, b| a.union(b))
                    .map_or(Pt::ORIGIN, |a| a.center())
            }
        };
        for draft in self.drafts.iter_mut().filter(|d| ids.contains(&d.id)) {
            draft.rotate(std::f64::consts::FRAC_PI_2, about);
        }
        for text in self.texts.iter_mut().filter(|t| ids.contains(&t.id)) {
            text.rotate(std::f64::consts::FRAC_PI_2, about);
        }
        true
    }

    /// The footprint `name` made of the drafts with these `ids`, if any are
    /// drafts. Its origin is the middle of its pads (of everything, without
    /// pads), and it gets a reference above its top edge on the silkscreen.
    pub fn footprint_of(&self, ids: &HashSet<Uuid>, name: &str) -> Option<Footprint> {
        let drafts: Vec<&BoardDraft> = self.drafts.iter().filter(|d| ids.contains(&d.id)).collect();
        if drafts.is_empty() {
            return None;
        }
        let pads_area = drafts
            .iter()
            .filter(|d| matches!(d.item, DraftItem::Pad(_)))
            .map(|d| d.bounds())
            .reduce(|a, b| a.union(b));
        let all = drafts
            .iter()
            .map(|d| d.bounds())
            .reduce(|a, b| a.union(b))?;
        let middle = pads_area.unwrap_or(all).center();
        let to_origin = Pt::new(-middle.x, -middle.y);

        let mut footprint = Footprint {
            name: name.to_string(),
            ..Footprint::default()
        };
        for draft in drafts {
            let mut moved = draft.clone();
            moved.move_by(to_origin);
            match moved.item {
                DraftItem::Pad(pad) => footprint.pads.push(pad),
                DraftItem::Graphic(graphic) => footprint.graphics.push(graphic),
            }
        }
        footprint.pads.sort_by_key(|pad| pad.number);
        let top = all.max_y() - middle.y;
        footprint.texts.push(FootprintText {
            kind: FootprintTextKind::Reference,
            text: "REF**".to_string(),
            at: Pt::new(0.0, top + 1.0),
            rotation: 0.0,
            size: 1.0,
            layer: FootprintLayer::Silk,
            back: false,
            hidden: false,
        });
        footprint.attributes = FootprintAttributes {
            through_hole: footprint
                .pads
                .iter()
                .any(|p| p.drill.is_some() && !p.unplated),
            ..FootprintAttributes::default()
        };
        Some(footprint)
    }
}

/// A footprint laid out as drafts with its origin at `at` (board
/// millimetres), for editing: its pads and drawing, each loose.
pub fn drafts_of(footprint: &Footprint, at: Pt) -> Vec<BoardDraft> {
    let pads = footprint.pads.iter().cloned().map(BoardDraft::pad);
    let graphics = footprint.graphics.iter().cloned().map(BoardDraft::graphic);
    pads.chain(graphics)
        .map(|mut draft| {
            draft.move_by(at);
            draft
        })
        .collect()
}

impl Board {
    /// `original` with its pads and drawing replaced by every draft on the
    /// board, taken back from `at` (where [`drafts_of`] laid it out). Its
    /// name, description, text and attributes stay as they were.
    pub fn footprint_at(&self, at: Pt, original: &Footprint) -> Footprint {
        let mut footprint = Footprint {
            pads: Vec::new(),
            graphics: Vec::new(),
            ..original.clone()
        };
        let back = Pt::new(-at.x, -at.y);
        for draft in &self.drafts {
            let mut moved = draft.clone();
            moved.move_by(back);
            match moved.item {
                DraftItem::Pad(pad) => footprint.pads.push(pad),
                DraftItem::Graphic(graphic) => footprint.graphics.push(graphic),
            }
        }
        footprint
    }
}

/// The default line width for drawing on `layer`, in millimetres.
pub fn line_width(layer: FootprintLayer) -> f64 {
    match layer {
        FootprintLayer::Silk => 0.12,
        FootprintLayer::Fab => 0.1,
        FootprintLayer::Courtyard => 0.05,
        FootprintLayer::User => 0.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Primitive, PrimitiveKind};

    #[test]
    fn a_grid_numbers_along_each_row_going_down() {
        let grid = PadGrid {
            columns: 2,
            rows: 2,
            pitch: 2.54,
        };
        let pads = grid.pads(PadKind::ThroughHole, Pt::new(0.0, 0.0), 1);
        let got: Vec<(i32, Pt)> = pads.iter().map(|p| (p.number, p.center)).collect();
        assert_eq!(
            got,
            vec![
                (1, Pt::new(0.0, 0.0)),
                (2, Pt::new(2.54, 0.0)),
                (3, Pt::new(0.0, -2.54)),
                (4, Pt::new(2.54, -2.54)),
            ]
        );
        // Bare holes aren't numbered.
        let holes = grid.pads(PadKind::Hole, Pt::new(0.0, 0.0), 1);
        assert!(holes.iter().all(|p| p.number == 0 && p.unplated));
    }

    #[test]
    fn selected_drafts_make_a_footprint_about_their_pads() {
        let mut board = Board::default();
        let a = BoardDraft::pad(PadKind::Smd.pad(Pt::new(10.0, 20.0), 1));
        let b = BoardDraft::pad(PadKind::Smd.pad(Pt::new(12.0, 20.0), 2));
        let line = BoardDraft::graphic(FootprintGraphic {
            layer: FootprintLayer::Silk,
            back: false,
            item: Primitive::new(
                PrimitiveKind::Line,
                vec![Pt::new(9.0, 21.0), Pt::new(13.0, 21.0)],
            ),
        });
        let stray = BoardDraft::pad(PadKind::Hole.pad(Pt::new(40.0, 40.0), 0));
        let ids = HashSet::from([a.id, b.id, line.id]);
        board.drafts = vec![a, b, line, stray];
        assert_eq!(board.next_pad_number(), 3);

        let footprint = board.footprint_of(&ids, "TEST").unwrap();
        assert_eq!(footprint.name, "TEST");
        assert_eq!(footprint.pads.len(), 2);
        // The pads sit either side of the origin.
        assert_eq!(footprint.pads[0].center, Pt::new(-1.0, 0.0));
        assert_eq!(footprint.pads[1].center, Pt::new(1.0, 0.0));
        assert_eq!(footprint.silk().count(), 1);
        // A reference above the top edge, and an SMD part.
        assert_eq!(footprint.texts[0].kind, FootprintTextKind::Reference);
        assert!(footprint.texts[0].at.y > 1.0);
        assert!(!footprint.attributes.through_hole);
        assert!(board.footprint_of(&HashSet::new(), "X").is_none());
    }

    #[test]
    fn drafts_turn_about_their_middle_and_pads_turn_their_shape() {
        let mut board = Board::default();
        let a = BoardDraft::pad(PadKind::Smd.pad(Pt::new(0.0, 0.0), 1));
        let b = BoardDraft::pad(PadKind::Smd.pad(Pt::new(2.0, 0.0), 2));
        let ids = HashSet::from([a.id, b.id]);
        board.drafts = vec![a, b];
        assert!(board.rotate_drafts(&ids));
        let pad = |i: usize| match &board.drafts[i].item {
            DraftItem::Pad(p) => p.clone(),
            DraftItem::Graphic(_) => unreachable!(),
        };
        // About (1, 0): the row stands up, and each pad turns a quarter.
        assert!(pad(0).center.distance(Pt::new(1.0, -1.0)) < 1e-9);
        assert!(pad(1).center.distance(Pt::new(1.0, 1.0)) < 1e-9);
        assert!((pad(0).rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert!(!board.rotate_drafts(&HashSet::new()));
    }

    #[test]
    fn a_footprint_opened_as_drafts_saves_back_the_same() {
        let original = Footprint {
            name: "R".into(),
            description: "a resistor".into(),
            pads: vec![
                PadKind::Smd.pad(Pt::new(-1.0, 0.0), 1),
                PadKind::Smd.pad(Pt::new(1.0, 0.0), 2),
            ],
            graphics: vec![FootprintGraphic {
                layer: FootprintLayer::Fab,
                back: true,
                item: Primitive::new(
                    PrimitiveKind::Line,
                    vec![Pt::new(-2.0, 1.0), Pt::new(2.0, 1.0)],
                ),
            }],
            ..Footprint::default()
        };
        let at = Pt::new(40.0, 25.0);
        let board = Board {
            drafts: drafts_of(&original, at),
            ..Board::default()
        };
        assert_eq!(board.drafts.len(), 3);
        assert_eq!(board.drafts[0].bounds().center(), Pt::new(39.0, 25.0));
        assert_eq!(board.footprint_at(at, &original), original);
    }

    #[test]
    fn drafts_move_and_are_hit_where_they_are() {
        let mut pad = BoardDraft::pad(PadKind::ThroughHole.pad(Pt::new(0.0, 0.0), 1));
        assert_eq!(pad.distance_to(Pt::new(0.5, 0.0)), 0.0);
        pad.move_by(Pt::new(5.0, 0.0));
        assert!(pad.distance_to(Pt::new(0.0, 0.0)) > 3.0);
        assert_eq!(
            PadKind::of(match &pad.item {
                DraftItem::Pad(p) => p,
                DraftItem::Graphic(_) => unreachable!(),
            }),
            PadKind::ThroughHole
        );
    }
}
