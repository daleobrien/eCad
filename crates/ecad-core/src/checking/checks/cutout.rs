//! Design Check's rules for holes cut in the board
//! ([`crate::board_edge::Cutout`]): inside the board and apart, wide enough to
//! mill, and none left as the keep-out an older eCad imported it as. Copper in
//! one or too near it is checked as at the board's own edge.

use crate::board::Board;
use crate::board_edge::{meet, Cutout};
use crate::findings::{Fix, Problem, Rule};
use crate::geometry::{polygon_contains, Pt};
use crate::keepout::Keepout;

/// The name importing a KiCad board gave the keep-out it made of a hole.
const IMPORTED: &str = "Cut-out";

/// What's wrong with `board`'s holes.
pub(super) fn problems(board: &Board) -> Vec<Problem> {
    let problem = |rule: Rule, message: String, at: Pt, about: uuid::Uuid| Problem {
        tracks: Vec::new(),
        error: rule != Rule::NarrowCutout,
        message,
        at,
        rule,
        fix: None,
        key: rule.key(about),
    };
    let mut out = Vec::new();
    let holes: Vec<&Cutout> = board.cutouts.iter().filter(|c| c.is_area()).collect();
    for (i, hole) in holes.iter().enumerate() {
        let title = capital(hole.title());
        let first = hole.outline[0];
        let outside = || (!polygon_contains(&board.outline, first)).then_some(first);
        if let Some(at) = meet(&hole.outline, &board.outline).or_else(outside) {
            let message = format!("{title} isn't inside the board");
            out.push(problem(Rule::CutoutClash, message, at, hole.id));
        }
        for other in &holes[i + 1..] {
            let within = |a: &Cutout, b: &Cutout| {
                polygon_contains(&a.outline, b.outline[0]).then_some(b.outline[0])
            };
            let met = meet(&hole.outline, &other.outline)
                .or_else(|| within(hole, other))
                .or_else(|| within(other, hole));
            if let Some(at) = met {
                let message = format!("{title} overlaps {}", other.title());
                out.push(problem(Rule::CutoutClash, message, at, other.id));
            }
        }
        let wide = hole.narrowest();
        if let Some(least) = board.fab.least_cut().filter(|least| wide < least - 1e-3) {
            let message = format!(
                "{title} is {wide:.2} mm wide; {} cuts no narrower than {least:.1} mm",
                board.fab.name()
            );
            out.push(problem(Rule::NarrowCutout, message, first, hole.id));
        }
    }
    for keepout in board.keepouts.iter().filter(|k| was_hole(k)) {
        out.push(Problem {
            error: false,
            fix: Some(Fix::CutKeepout(keepout.id)),
            ..problem(
                Rule::HoleNotCut,
                "A keep-out named “Cut-out” won't be cut out of the board".into(),
                keepout.bounds().center(),
                keepout.id,
            )
        });
    }
    out
}

/// Whether `keepout` is as importing a hole made it.
fn was_hole(keepout: &Keepout) -> bool {
    keepout.is_area()
        && keepout.name == IMPORTED
        && keepout.layer.is_none()
        && keepout.tracks
        && keepout.vias
        && keepout.pours
        && keepout.parts
}

fn capital(text: String) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}
