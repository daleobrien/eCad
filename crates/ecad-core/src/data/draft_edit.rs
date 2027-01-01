//! The numbers of one draft pad or drawing that the PCB details can edit: a
//! pad's number, centre, size and hole, and a drawing's line width. (Shapes,
//! faces and layers are picked with buttons.)

use uuid::Uuid;

use crate::board::Board;
use crate::copper_edit::{mm, parse_mm};
use crate::draft::{BoardDraft, DraftItem};

/// One editable value of a draft.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DraftField {
    /// A pad's number.
    Number,
    /// A pad's centre.
    X,
    Y,
    /// A pad's size.
    Width,
    Height,
    /// A through-hole pad's hole.
    Drill,
    /// A pad's turn, in degrees anticlockwise.
    Rotation,
    /// A drawing's line width.
    LineWidth,
}

/// Give `pad` a new size; whether that changed it.
fn resized(pad: &mut crate::footprint::Pad, size: crate::model::Size) -> bool {
    let changed = pad.size != size;
    if changed {
        pad.resize(size);
    }
    changed
}

impl DraftField {
    /// The fields shown for `draft`.
    pub fn for_draft(draft: &BoardDraft) -> Vec<DraftField> {
        match &draft.item {
            DraftItem::Pad(pad) => {
                let mut fields = vec![
                    DraftField::Number,
                    DraftField::X,
                    DraftField::Y,
                    DraftField::Width,
                    DraftField::Height,
                ];
                if pad.unplated {
                    fields.retain(|f| *f != DraftField::Number);
                }
                if pad.drill.is_some() {
                    fields.push(DraftField::Drill);
                }
                fields.push(DraftField::Rotation);
                fields
            }
            DraftItem::Graphic(_) => vec![DraftField::LineWidth],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DraftField::Number => "Number",
            DraftField::X => "X",
            DraftField::Y => "Y",
            DraftField::Width => "Width",
            DraftField::Height => "Height",
            DraftField::Drill => "Hole",
            DraftField::Rotation => "Rotation",
            DraftField::LineWidth => "Line width",
        }
    }

    /// The field's value for draft `id`, as shown.
    pub fn value(self, board: &Board, id: Uuid) -> Option<String> {
        let draft = board.drafts.iter().find(|d| d.id == id)?;
        let number = match (&draft.item, self) {
            (DraftItem::Pad(pad), DraftField::Number) => return Some(pad.number.to_string()),
            (DraftItem::Pad(pad), DraftField::X) => pad.center.x,
            (DraftItem::Pad(pad), DraftField::Y) => pad.center.y,
            (DraftItem::Pad(pad), DraftField::Width) => pad.size.0,
            (DraftItem::Pad(pad), DraftField::Height) => pad.size.1,
            (DraftItem::Pad(pad), DraftField::Drill) => pad.drill?,
            (DraftItem::Pad(pad), DraftField::Rotation) => {
                let degrees = pad.rotation.to_degrees().rem_euclid(360.0);
                return Some(mm(degrees));
            }
            (DraftItem::Graphic(g), DraftField::LineWidth) => g.item.line_width,
            _ => return None,
        };
        Some(mm(number))
    }

    /// Set the field of draft `id` from `text`. Refuses sizes that make no
    /// sense (nothing wide, a hole as wide as its pad). Returns whether
    /// anything changed.
    pub fn apply(self, board: &mut Board, id: Uuid, text: &str) -> bool {
        let Some(draft) = board.drafts.iter_mut().find(|d| d.id == id) else {
            return false;
        };
        match &mut draft.item {
            DraftItem::Pad(pad) => {
                if self == DraftField::Number {
                    let Ok(n) = text.trim().parse::<i32>() else {
                        return false;
                    };
                    let changed = pad.number != n && n > 0;
                    if changed {
                        pad.number = n;
                    }
                    return changed;
                }
                let Some(v) = parse_mm(text) else {
                    return false;
                };
                // A bare hole's size is its hole.
                let bare = pad.unplated;
                let narrowest = pad.size.0.min(pad.size.1);
                let fits = |hole: f64, w: f64, h: f64| bare || hole < w.min(h);
                let drill = pad.drill.unwrap_or(0.0);
                match self {
                    DraftField::Rotation => {
                        let turn = v.rem_euclid(360.0).to_radians();
                        replace(&mut pad.rotation, turn)
                    }
                    DraftField::X => replace(&mut pad.center.x, v),
                    DraftField::Y => replace(&mut pad.center.y, v),
                    DraftField::Width if v > 0.0 && fits(drill, v, pad.size.1) => {
                        resized(pad, crate::model::Size::new(v, pad.size.1))
                    }
                    DraftField::Height if v > 0.0 && fits(drill, pad.size.0, v) => {
                        resized(pad, crate::model::Size::new(pad.size.0, v))
                    }
                    DraftField::Drill if v > 0.0 && (bare || v < narrowest) => {
                        let changed = pad.drill != Some(v);
                        pad.drill = Some(v);
                        if bare {
                            pad.size = crate::model::Size::new(v, v);
                        }
                        changed
                    }
                    _ => false,
                }
            }
            DraftItem::Graphic(g) => match (self, parse_mm(text)) {
                (DraftField::LineWidth, Some(v)) if v > 0.0 => replace(&mut g.item.line_width, v),
                _ => false,
            },
        }
    }
}

/// Put `v` in `slot`, saying whether it was different.
fn replace(slot: &mut f64, v: f64) -> bool {
    let changed = (*slot - v).abs() > 1e-9;
    *slot = v;
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::PadKind;
    use crate::geometry::Pt;

    #[test]
    fn a_draft_pads_numbers_edit_and_refuse_nonsense() {
        let mut board = Board::default();
        let draft = BoardDraft::pad(PadKind::ThroughHole.pad(Pt::new(1.0, 2.0), 1));
        let id = draft.id;
        board.drafts.push(draft);
        assert_eq!(
            DraftField::for_draft(&board.drafts[0]),
            vec![
                DraftField::Number,
                DraftField::X,
                DraftField::Y,
                DraftField::Width,
                DraftField::Height,
                DraftField::Drill,
                DraftField::Rotation,
            ]
        );
        assert!(DraftField::Rotation.apply(&mut board, id, "450"));
        assert_eq!(
            DraftField::Rotation.value(&board, id).as_deref(),
            Some("90")
        );
        assert_eq!(DraftField::X.value(&board, id).as_deref(), Some("1"));
        assert!(DraftField::Number.apply(&mut board, id, "7"));
        assert!(DraftField::Width.apply(&mut board, id, "2 mm"));
        // The 1 mm hole has to stay inside the pad.
        assert!(!DraftField::Height.apply(&mut board, id, "0.8"));
        assert!(!DraftField::Drill.apply(&mut board, id, "1.7"));
        assert!(DraftField::Drill.apply(&mut board, id, "0.8"));
        assert_eq!(DraftField::Number.value(&board, id).as_deref(), Some("7"));
        assert_eq!(DraftField::Drill.value(&board, id).as_deref(), Some("0.8"));
        assert!(!DraftField::LineWidth.apply(&mut board, id, "0.2"));
    }
}
