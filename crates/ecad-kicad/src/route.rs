//! A KiCad board's open connections routed as the app's Route button does, and
//! the copper that adds. What's on the board already is never moved: nothing
//! is pushed aside, and a result that changed any of it is refused.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use ecad_core::connections::{Connections, End};
use ecad_core::engine::engines;
use ecad_core::geometry::Pt;
use ecad_core::kicad::{added_copper, import_board_file, BoardImport};
use ecad_core::pour::fill_board;
use ecad_core::suggest::{
    best_first, candidates_every, lay, lay_best_again, suggestions_with_fewer_turns,
};
use ecad_core::BoardCopper;
use serde::Serialize;

/// What's printed. Lengths are whole nanometres, in the board's own
/// coordinates (y down), as KiCad's API has them.
#[derive(Debug, PartialEq, Serialize)]
pub struct Reply {
    /// Connections open before routing, and after with the pours refilled.
    pub open_before: usize,
    pub open_after: usize,
    /// Whether the time ran out before every way was tried.
    pub stopped: bool,
    /// What of the board eCad couldn't read exactly.
    pub notes: Vec<String>,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Track {
    pub start: [i64; 2],
    pub end: [i64; 2],
    pub width: i64,
    /// KiCad's name for it: `F.Cu`.
    pub layer: String,
    pub net: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Via {
    pub at: [i64; 2],
    pub diameter: i64,
    pub drill: i64,
    pub layers: [String; 2],
    pub blind: bool,
    pub net: Option<String>,
}

/// The board at `path` routed for about `time` at most.
pub fn route_file(path: &Path, time: Duration) -> Result<Reply> {
    route(&import_board_file(path)?, time)
}

/// `board`'s open connections routed for about `time` at most.
pub fn route(board: &BoardImport, time: Duration) -> Result<Reply> {
    let footprints = &board.footprints;
    let fill = fill_board(&board.drawing, footprints);
    let copper = BoardCopper::with_fills(&board.drawing, footprints, Some(&fill));
    let wanted: Vec<(End, End)> = Connections::new(&copper)
        .list
        .into_iter()
        .map(|c| (c.from, c.to))
        .collect();

    let mut until = Instant::now() + time;
    let mut stopped = false;
    let mut drawing = board.drawing.clone();
    if !wanted.is_empty() {
        let mut found = candidates_every(
            &drawing,
            footprints,
            &wanted,
            engines(),
            None,
            &mut || {
                stopped |= Instant::now() >= until;
                !stopped
            },
            &mut |_| {},
        );
        // Stopped, it hasn't got to its last stage, which makes room for
        // what's left: that has a tenth as long again.
        if stopped {
            until = Instant::now() + time / 10;
            let again = lay_best_again(
                &drawing,
                footprints,
                &wanted,
                engines(),
                &found,
                &mut || Instant::now() < until,
            );
            found.extend(again);
        }
        if let Some(&best) = best_first(&found).first() {
            let best = found.swap_remove(best).suggestions;
            let best = suggestions_with_fewer_turns(&drawing, footprints, best);
            lay(&mut drawing, &best);
        }
    }

    let fill = fill_board(&drawing, footprints);
    let added = added_copper(board, &drawing, footprints, &fill)?;
    if added.gone > 0 {
        bail!(
            "routing changed {} of the board's own tracks and vias, so nothing was added",
            added.gone
        );
    }
    let copper = BoardCopper::with_fills(&drawing, footprints, Some(&fill));
    Ok(Reply {
        open_before: wanted.len(),
        open_after: Connections::new(&copper).list.len(),
        stopped,
        notes: board.notes.clone(),
        tracks: added
            .tracks
            .into_iter()
            .map(|t| Track {
                start: point(t.start),
                end: point(t.end),
                width: nanometres(t.width),
                layer: t.layer,
                net: t.net,
            })
            .filter(|t| t.start != t.end)
            .collect(),
        vias: added
            .vias
            .into_iter()
            .map(|v| Via {
                at: point(v.at),
                diameter: nanometres(v.diameter),
                drill: nanometres(v.drill),
                layers: v.layers,
                blind: v.blind,
                net: v.net,
            })
            .collect(),
    })
}

fn nanometres(mm: f64) -> i64 {
    (mm * 1e6).round() as i64
}

fn point(p: Pt) -> [i64; 2] {
    [nanometres(p.x), nanometres(p.y)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_core::kicad::import_board;

    /// Two pads of `SIG` 10 mm apart, a third joined to the first by a
    /// track, and a wall of `GND` track between that stops short of the edge.
    const BOARD: &str = r#"(kicad_pcb (version 20240108) (generator "pcbnew")
        (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (44 "Edge.Cuts" user))
        (net 0 "") (net 1 "SIG") (net 2 "GND")
        (gr_rect (start 100 100) (end 120 110) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
        (footprint "P:A" (layer "F.Cu") (at 105 105)
            (property "Reference" "J1" (at 0 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 1 "SIG"))
            (pad "2" smd rect (at -3 0) (size 1 1) (layers "F.Cu") (net 1 "SIG")))
        (footprint "P:B" (layer "F.Cu") (at 115 105)
            (property "Reference" "J2" (at 0 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 1 "SIG")))
        (footprint "P:C" (layer "F.Cu") (at 110 102)
            (property "Reference" "J3" (at 0 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 2 "GND")))
        (segment (start 102 105) (end 105 105) (width 0.25) (layer "F.Cu") (net 1))
        (segment (start 110 102) (end 110 107) (width 0.25) (layer "F.Cu") (net 2))
    )"#;

    #[test]
    fn only_what_is_open_is_routed_and_in_the_boards_own_coordinates() {
        let board = import_board(BOARD, "board").unwrap();
        let reply = route(&board, Duration::from_secs(20)).unwrap();
        assert_eq!((reply.open_before, reply.open_after), (1, 0));
        assert!(!reply.tracks.is_empty());
        for track in &reply.tracks {
            assert_eq!(track.net.as_deref(), Some("SIG"));
            for [x, y] in [track.start, track.end] {
                assert!((100_000_000..=120_000_000).contains(&x), "{x}");
                assert!((100_000_000..=110_000_000).contains(&y), "{y}");
            }
        }
        // The new copper reaches the far pad, and the near one or the pad
        // its own track joins it to.
        let ends: Vec<[i64; 2]> = reply.tracks.iter().flat_map(|t| [t.start, t.end]).collect();
        let near = |x: i64| {
            ends.iter()
                .any(|e| (e[0] - x).abs() <= 500_000 && (e[1] - 105_000_000).abs() <= 500_000)
        };
        assert!(near(115_000_000));
        assert!(near(105_000_000) || near(102_000_000));
    }

    #[test]
    fn a_board_with_nothing_open_adds_nothing() {
        let joined = BOARD.replace(
            r#"(segment (start 110 102) (end 110 107) (width 0.25) (layer "F.Cu") (net 2))"#,
            r#"(segment (start 105 105) (end 115 105) (width 0.25) (layer "F.Cu") (net 1))"#,
        );
        let board = import_board(&joined, "board").unwrap();
        let reply = route(&board, Duration::from_secs(20)).unwrap();
        assert_eq!((reply.open_before, reply.open_after), (0, 0));
        assert!(reply.tracks.is_empty() && reply.vias.is_empty());
    }
}
