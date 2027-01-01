//! Design Check before and after copper is pushed aside ([`crate::shove`]):
//! for what the router can't see, and that no pads come apart.

use std::collections::{HashMap, HashSet};

use crate::board::{Track, Via};
use crate::board_copper::BoardCopper;
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::request::Why;
use crate::shove::Shoved;

/// Whether `shoved` and the new copper (`tracks` and `vias`) put on the
/// board in `drawing` add no Design Check error and leave every pad joined
/// to those it was joined to; else why not, at the first new error.
pub fn check_shove(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    shoved: &Shoved,
    (tracks, vias): (&[Track], &[Via]),
) -> Result<(), Why> {
    let Some(page) = drawing.board_page_index() else {
        return Ok(());
    };
    let before = super::run(drawing, footprints, None);
    let known: HashSet<&str> = before
        .open
        .iter()
        .filter(|issue| issue.is_error())
        .map(|issue| issue.key.as_str())
        .collect();
    let mut after = drawing.clone();
    if let Some(board) = after.pages[page].board.as_mut() {
        board.apply_shove(shoved);
        board.tracks.extend(tracks.iter().cloned());
        board.vias.extend(vias.iter().cloned());
    }
    let report = super::run(&after, footprints, None);
    if let Some(issue) = report
        .open
        .iter()
        .find(|issue| issue.is_error() && !known.contains(issue.key.as_str()))
    {
        let at = match issue.place {
            super::Place::Board { at, .. } => Some(at),
            super::Place::Sheet { .. } => None,
        };
        return Err(Why {
            reason: format!("Pushing aside would break a rule: {}", issue.message),
            at,
            fix: None,
        });
    }
    // No pads joined before come apart: moved copper may join a moved
    // route's pads, or hand-drawn copper's.
    let was = BoardCopper::new(drawing, footprints);
    let copper = BoardCopper::new(&after, footprints);
    let mut first_of: HashMap<usize, usize> = HashMap::new();
    for p in 0..was.pads.len().min(copper.pads.len()) {
        let q = *first_of.entry(was.group[p]).or_insert(p);
        if copper.group[p] != copper.group[q] {
            let netlist = crate::netlist::Netlist::new(&after);
            let net = copper.pads[p]
                .net
                .and_then(|n| netlist.nets.get(n))
                .map_or_else(|| "its net".to_string(), |n| n.name.clone());
            return Err(Why {
                reason: format!("Pushing aside would break the connection on {net}"),
                at: Some(copper.pads[p].center),
                fix: None,
            });
        }
    }
    Ok(())
}
