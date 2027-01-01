//! The rules a fab would fail that routed copper breaks, as Design Check
//! finds them: what Route's ways ([`super::Candidate::clashes`]) and
//! Improve's boards ([`super::improve::BoardScore`]) are ranked by first.
//! Before a way is ranked, its routes at fault are taken up
//! ([`take_up_faulty`]), so a few clashes don't sink a way that routes far
//! more than the others.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::{lay, Suggestion, Why};
use crate::board::Board;
use crate::board_copper::{BoardCopper, Problem};
use crate::checks::Rule;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::rules::NetLimits;

/// The rules counted: what a fab would fail that a route can break.
const FAILS: [Rule; 5] = [
    Rule::TooClose,
    Rule::NarrowForFab,
    Rule::TrackOffBoard,
    Rule::NearEdge,
    Rule::InKeepout,
];

/// The most times the routes breaking a rule are taken up off one board.
pub(super) const CLEARINGS: usize = 3;

/// The [`FAILS`] broken on `board`, whose copper is `copper`.
pub(super) fn breaks(
    board: &Board,
    copper: &BoardCopper,
    limits: &NetLimits,
    footprints: &HashMap<String, Footprint>,
) -> Vec<Problem> {
    let mut problems = copper.problems(board, limits, |_| String::new());
    problems.extend(crate::dfm::near_edge(board, copper, limits.fab.edge));
    problems.extend(crate::checks::keepout::problems(board, copper, footprints));
    problems.retain(|p| FAILS.contains(&p.rule));
    problems
}

/// The tracks and vias a problem is about: its key names them, vias too.
pub(super) fn about(p: &Problem) -> Vec<Uuid> {
    let named = p.key.split(':').filter_map(|part| part.parse().ok());
    p.tracks.iter().copied().chain(named).collect()
}

/// The keys of the [`breaks`] on `drawing`'s board, its pours not looked at.
pub(super) fn keys(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> HashSet<String> {
    let found = breaks_of(drawing, footprints);
    found.into_iter().map(|p| p.key).collect()
}

/// `suggestions` laid on a copy of `drawing`, and how many rules that
/// breaks that aren't among `had` (the [`keys`] of `drawing`'s own). The
/// routes at fault are taken up first, and say so in `suggestions`: of each
/// rule's routes the one laid last, unless another is going already. A
/// route that pushed copper aside stays, as taking it up can't put that
/// copper back; what only it could put right is still counted.
pub(super) fn take_up_faulty(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    had: &HashSet<String>,
    suggestions: &mut [Suggestion],
) -> (Drawing, usize) {
    let mut clearings = 0;
    loop {
        let mut laid = drawing.clone();
        lay(&mut laid, suggestions);
        let mut new = breaks_of(&laid, footprints);
        new.retain(|p| !had.contains(&p.key));
        let up = if clearings < CLEARINGS {
            at_fault(&new, suggestions)
        } else {
            Vec::new()
        };
        if up.is_empty() {
            let keys: HashSet<&str> = new.iter().map(|p| p.key.as_str()).collect();
            return (laid, keys.len());
        }
        for (i, at) in up {
            suggestions[i].result = Err(Why {
                at: Some(at),
                ..Why::plain("The way found breaks a rule Design Check would report")
            });
        }
        // Taking one up can show another: copper it joined to its net is
        // on none now.
        clearings += 1;
    }
}

/// Which of `suggestions` to take up so that none of `problems` is left,
/// and where each went wrong.
fn at_fault(problems: &[Problem], suggestions: &[Suggestion]) -> Vec<(usize, Pt)> {
    // The suggestion that laid each track and via.
    let mut by: HashMap<Uuid, usize> = HashMap::new();
    for (i, s) in suggestions.iter().enumerate() {
        let Ok(laying) = &s.result else { continue };
        if laying.shoved.is_empty() {
            by.extend(laying.tracks.iter().map(|t| (t.id, i)));
            by.extend(laying.vias.iter().map(|v| (v.id, i)));
        }
    }
    let mut up: Vec<(usize, Pt)> = Vec::new();
    for problem in problems {
        let of: Vec<usize> = about(problem)
            .iter()
            .filter_map(|id| by.get(id).copied())
            .collect();
        if up.iter().any(|(i, _)| of.contains(i)) {
            continue;
        }
        if let Some(&last) = of.iter().max() {
            up.push((last, problem.at));
        }
    }
    up
}

/// The [`breaks`] on `drawing`'s board, its pours not looked at.
fn breaks_of(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<Problem> {
    let board = drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref());
    let Some(board) = board else {
        return Vec::new();
    };
    let limits = NetLimits::new(drawing, &Netlist::new(drawing), board);
    let copper = BoardCopper::new(drawing, footprints);
    breaks(board, &copper, &limits, footprints)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::board::{CopperLayer, Track, Via, Zone};
    use crate::connections::Connections;
    use crate::kicad::import_board;
    use crate::suggest::candidates::{best_first, Judge};
    use crate::suggest::suggest;
    use crate::trim::clear_tracks_and_vias;

    /// A board with two connections to route and no tracks.
    pub fn bare() -> (Drawing, HashMap<String, Footprint>) {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/kicad/crossed.kicad_pcb"
        );
        let text = std::fs::read_to_string(path).expect("the fixture");
        let import = import_board(&text, "crossed").expect("it imports");
        let mut drawing = import.drawing;
        clear_tracks_and_vias(&mut drawing);
        (drawing, import.footprints)
    }

    pub fn board(drawing: &mut Drawing) -> &mut Board {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.as_mut().unwrap()
    }

    #[test]
    fn a_gap_short_by_less_than_design_check_minds_isnt_counted() {
        // Two tracks alone on a big board, `short` nearer than they may be.
        let short = |short: f64| {
            let (mut drawing, _) = bare();
            let limits = NetLimits::new(
                &drawing,
                &Netlist::new(&drawing),
                board(&mut drawing.clone()),
            );
            let apart = limits.gap_between(None, None) + 0.2 - short;
            let on = board(&mut drawing);
            on.placements.clear();
            on.outline = [(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (0.0, 50.0)]
                .map(|(x, y)| Pt::new(x, y))
                .to_vec();
            for y in [20.0, 20.0 + apart] {
                let points = vec![Pt::new(10.0, y), Pt::new(30.0, y)];
                on.tracks.push(Track::new(CopperLayer::Top, 0.2, points));
            }
            keys(&drawing, &HashMap::new()).len()
        };
        assert_eq!(short(0.0), 0);
        assert_eq!(short(0.0009), 0);
        assert_eq!(short(0.002), 1);
    }

    #[test]
    fn a_route_with_via_holes_too_close_is_taken_up_but_not_for_what_was_there() {
        let (mut drawing, footprints) = bare();
        let wanted: Vec<_> =
            Connections::pairs(&Connections::new(&BoardCopper::new(&drawing, &footprints)).list);
        let mut found = suggest(&drawing, &footprints, &wanted);
        let clean = Judge::new(&drawing, &footprints).score("", found.clone());
        assert_eq!(clean.clashes, 0);

        // Two vias on a route's track, one's hole in the other's.
        let laying = found[0].result.as_mut().expect("a way");
        let (a, b) = (laying.tracks[0].points[0], laying.tracks[0].points[1]);
        let via = |at: Pt| Via {
            id: uuid::Uuid::new_v4(),
            at,
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        };
        let middle = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        laying.vias = vec![via(middle), via(Pt::new(middle.x + 0.1, middle.y))];
        let doubled = Judge::new(&drawing, &footprints).score("", found.clone());
        assert_eq!(doubled.clashes, 0);
        assert_eq!(doubled.routed, clean.routed - 1);
        let why = doubled.suggestions[0].result.as_ref().unwrap_err();
        assert!(why.at.is_some_and(|at| at.distance(middle) < 0.2));

        // Two such on the board to begin with aren't the way's doing.
        let on = board(&mut drawing);
        let far = on.outline_bounds();
        for step in [0.0, 0.1] {
            on.vias
                .push(via(Pt::new(far.max_x() - 1.5 - step, far.max_y() - 1.5)));
        }
        let had = keys(&drawing, &footprints);
        assert!(!had.is_empty());
        let way = Judge::new(&drawing, &footprints).score("", clean.suggestions);
        assert_eq!(way.clashes, 0);
    }

    #[test]
    fn of_two_routes_that_clash_the_last_laid_is_taken_up_unless_it_pushed() {
        // Each connection routed as if the other weren't there: they cross.
        let (drawing, footprints) = bare();
        let wanted: Vec<_> =
            Connections::pairs(&Connections::new(&BoardCopper::new(&drawing, &footprints)).list);
        let found: Vec<Suggestion> = wanted
            .iter()
            .flat_map(|w| suggest(&drawing, &footprints, std::slice::from_ref(w)))
            .collect();
        assert_eq!(found.len(), 2);
        let way = Judge::new(&drawing, &footprints).score("", found.clone());
        assert_eq!((way.clashes, way.routed), (0, 1));
        assert!(way.suggestions[0].result.is_ok());
        assert_eq!(
            way.length,
            way.suggestions[0].result.as_ref().unwrap().length()
        );

        // One that pushed copper aside stays, and the other goes.
        let mut pushed = found.clone();
        let track = Track::new(CopperLayer::Top, 0.2, vec![Pt::ORIGIN, Pt::new(1.0, 0.0)]);
        let laying = pushed[1].result.as_mut().unwrap();
        laying.shoved.tracks.push(track.clone());
        let way = Judge::new(&drawing, &footprints).score("", pushed.clone());
        assert_eq!((way.clashes, way.routed), (0, 1));
        assert!(way.suggestions[1].result.is_ok());

        // Where both did, the clash is counted.
        let laying = pushed[0].result.as_mut().unwrap();
        laying.shoved.tracks.push(track);
        let way = Judge::new(&drawing, &footprints).score("", pushed);
        assert!(way.clashes > 0);
        assert_eq!(way.routed, 2);
    }

    /// `way`, of one route on [`bare`]'s board, with that laid on the top as
    /// a wall from one edge of the board to the other.
    pub fn walled(drawing: &mut Drawing, way: &[Suggestion]) -> Vec<Suggestion> {
        let on = board(drawing);
        let bounds = on.outline_bounds();
        let edge = on.limits().edge + 0.15;
        let mut cut = way.to_vec();
        let (from, to) = (cut[0].from.at, cut[0].to.at);
        let laying = cut[0].result.as_mut().expect("a way");
        let (low, high) = (bounds.min_y() + edge, bounds.max_y() - edge);
        let middle = (from.x + to.x) / 2.0;
        // Out sideways first, clear of the pad beside it.
        let out = from.x + (middle - from.x) / 2.0;
        let back = to.x + (middle - to.x) / 2.0;
        laying.vias.clear();
        laying.tracks.truncate(1);
        laying.tracks[0].layer = CopperLayer::Top;
        laying.tracks[0].points = vec![
            from,
            Pt::new(out, from.y),
            Pt::new(out, low),
            Pt::new(middle, low),
            Pt::new(middle, high),
            Pt::new(back, high),
            Pt::new(back, to.y),
            to,
        ];
        cut
    }

    #[test]
    fn a_way_that_cuts_a_pour_ranks_below_one_that_doesnt() {
        // GND joined by a pour on top, /A to route.
        let (mut drawing, footprints) = bare();
        let on = board(&mut drawing);
        on.zones.push(Zone::new("GND", CopperLayer::Top));
        let copper = BoardCopper::new(&drawing, &footprints);
        let list = Connections::new(&copper).list;
        let wanted = Connections::pairs(&list);
        assert_eq!(wanted.len(), 1);
        let round = suggest(&drawing, &footprints, &wanted);

        // The same, but by way of a wall from one edge to the other.
        let cut = walled(&mut drawing, &round);

        let mut judge = Judge::new(&drawing, &footprints);
        let mut round = judge.score("round", round);
        let cut = judge.score("cut", cut);
        assert_eq!((round.clashes, round.routed, round.open), (0, 1, 0));
        assert_eq!((cut.clashes, cut.routed), (0, 1));
        assert!(cut.open > 0);
        assert!(cut.cost_note().contains("left open"));
        // However long the other is.
        round.length = 1000.0;
        assert_eq!(best_first(&[cut, round]), [1, 0]);
    }
}
