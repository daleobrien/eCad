//! The numbers of one via or track that the PCB details can edit: a via's
//! position, pad diameter and drill, and a track's width and corners. (A
//! track's layer is picked with buttons, so it is not here.)
//!
//! [`CopperField::value`] shows a field as text and [`CopperField::apply`]
//! sets it from what was typed, refusing values that make no sense (a drill
//! as wide as its pad, a track with no width).

use uuid::Uuid;

use crate::board::{Board, Track, Via};

/// One editable number of a via or track, in board millimetres.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CopperField {
    /// A via's centre.
    X,
    Y,
    /// A via's pad diameter and drilled hole.
    Diameter,
    Drill,
    /// A track's width.
    Width,
    /// One coordinate of a track's `n`th corner (0 is its start).
    CornerX(usize),
    CornerY(usize),
    /// The width of a track's `n`th piece alone (it becomes a track of its
    /// own).
    PieceWidth(usize),
}

impl CopperField {
    pub const VIA: [CopperField; 4] = [
        CopperField::X,
        CopperField::Y,
        CopperField::Diameter,
        CopperField::Drill,
    ];

    /// The fields shown for `track`: its width, then each corner.
    pub fn for_track(track: &Track) -> Vec<CopperField> {
        std::iter::once(CopperField::Width)
            .chain(
                (0..track.points.len())
                    .flat_map(|i| [CopperField::CornerX(i), CopperField::CornerY(i)]),
            )
            .collect()
    }

    pub fn label(self) -> String {
        match self {
            CopperField::X => "X".to_string(),
            CopperField::Y => "Y".to_string(),
            CopperField::Diameter => "Diameter".to_string(),
            CopperField::Drill => "Drill".to_string(),
            CopperField::Width => "Width".to_string(),
            CopperField::CornerX(i) => format!("Corner {} X", i + 1),
            CopperField::CornerY(i) => format!("Corner {} Y", i + 1),
            CopperField::PieceWidth(_) => "Piece width".to_string(),
        }
    }

    /// The field's value for the via or track `id`, as shown.
    pub fn value(self, board: &Board, id: Uuid) -> Option<String> {
        let number = if let Some(via) = board.vias.iter().find(|v| v.id == id) {
            match self {
                CopperField::X => via.at.x,
                CopperField::Y => via.at.y,
                CopperField::Diameter => via.diameter,
                CopperField::Drill => via.drill,
                _ => return None,
            }
        } else {
            let track = board.tracks.iter().find(|t| t.id == id)?;
            match self {
                CopperField::Width | CopperField::PieceWidth(_) => track.width,
                CopperField::CornerX(i) => track.points.get(i)?.x,
                CopperField::CornerY(i) => track.points.get(i)?.y,
                _ => return None,
            }
        };
        Some(mm(number))
    }

    /// Set the field of via or track `id` from `text` (a number, with or
    /// without "mm"). Returns whether anything changed.
    pub fn apply(self, board: &mut Board, id: Uuid, text: &str) -> bool {
        let Some(v) = parse_mm(text) else {
            return false;
        };
        if let Some(via) = board.vias.iter_mut().find(|v| v.id == id) {
            return set_via(via, self, v);
        }
        if let CopperField::PieceWidth(index) = self {
            return board.set_piece_width(id, index, v);
        }
        let Some(track) = board.tracks.iter_mut().find(|t| t.id == id) else {
            return false;
        };
        let slot = match self {
            CopperField::Width if v > 0.0 => &mut track.width,
            CopperField::CornerX(i) => match track.points.get_mut(i) {
                Some(p) => &mut p.x,
                None => return false,
            },
            CopperField::CornerY(i) => match track.points.get_mut(i) {
                Some(p) => &mut p.y,
                None => return false,
            },
            _ => return false,
        };
        replace(slot, v)
    }
}

fn set_via(via: &mut Via, field: CopperField, v: f64) -> bool {
    let slot = match field {
        CopperField::X => &mut via.at.x,
        CopperField::Y => &mut via.at.y,
        // The hole must fit inside the pad, with copper left round it.
        CopperField::Diameter if v > via.drill => &mut via.diameter,
        CopperField::Drill if v > 0.0 && v < via.diameter => &mut via.drill,
        _ => return false,
    };
    replace(slot, v)
}

/// Put `v` in `slot`, saying whether it was different.
fn replace(slot: &mut f64, v: f64) -> bool {
    let changed = (*slot - v).abs() > 1e-9;
    *slot = v;
    changed
}

/// A number of millimetres typed by the user: "0.6", " 0.6 mm".
pub(crate) fn parse_mm(text: &str) -> Option<f64> {
    let text = text.trim();
    let number = text.strip_suffix("mm").unwrap_or(text).trim();
    number.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Millimetres to three places, without trailing zeros: 0.6, 12.25, 3.
pub(crate) fn mm(v: f64) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::CopperLayer;
    use crate::geometry::Pt;

    fn board() -> (Board, Uuid, Uuid) {
        let via = Via {
            id: Uuid::new_v4(),
            at: Pt::new(10.0, 5.0),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        };
        let track = Track::new(
            CopperLayer::Top,
            0.25,
            vec![Pt::new(0.0, 0.0), Pt::new(5.0, 0.0)],
        );
        let ids = (via.id, track.id);
        let board = Board {
            vias: vec![via],
            tracks: vec![track],
            ..Board::default()
        };
        (board, ids.0, ids.1)
    }

    #[test]
    fn a_via_shows_and_takes_its_numbers() {
        let (mut board, via, _) = board();
        assert_eq!(CopperField::X.value(&board, via).as_deref(), Some("10"));
        assert_eq!(
            CopperField::Drill.value(&board, via).as_deref(),
            Some("0.3")
        );
        assert!(CopperField::X.apply(&mut board, via, " 12.5 mm"));
        assert_eq!(board.vias[0].at, Pt::new(12.5, 5.0));
        assert!(!CopperField::X.apply(&mut board, via, "12.5"));
        assert!(!CopperField::Width.apply(&mut board, via, "1"));
    }

    #[test]
    fn a_drill_must_fit_inside_its_pad() {
        let (mut board, via, _) = board();
        assert!(!CopperField::Drill.apply(&mut board, via, "0.6"));
        assert!(!CopperField::Drill.apply(&mut board, via, "0"));
        assert!(!CopperField::Diameter.apply(&mut board, via, "0.2"));
        assert!(CopperField::Diameter.apply(&mut board, via, "0.8"));
        assert!(CopperField::Drill.apply(&mut board, via, "0.4"));
        assert_eq!((board.vias[0].diameter, board.vias[0].drill), (0.8, 0.4));
    }

    #[test]
    fn a_track_edits_its_width_and_corners() {
        let (mut board, _, track) = board();
        let fields = CopperField::for_track(&board.tracks[0]);
        assert_eq!(fields.len(), 5);
        assert_eq!(fields[3].label(), "Corner 2 X");
        assert!(CopperField::CornerX(1).apply(&mut board, track, "7"));
        assert_eq!(board.tracks[0].points[1], Pt::new(7.0, 0.0));
        assert!(!CopperField::Width.apply(&mut board, track, "-1"));
        assert!(!CopperField::CornerY(9).apply(&mut board, track, "1"));
        assert!(!CopperField::Width.apply(&mut board, track, "wide"));
        assert_eq!(
            CopperField::Width.value(&board, track).as_deref(),
            Some("0.25")
        );
    }
}
