//! Route runs PathFinder second, not last, with many connections. On its
//! own, as it changes the tuning for its whole process: two are many.

mod common;

use common::*;
use ecad_core::engine::{RouteEngine, TOPOLOGICAL};
use ecad_core::shove::Pushable;
use ecad_core::suggest::{candidates_every_from, ways_tried, Candidate, Resume};
use ecad_core::tuning::{self, Tuning};

#[test]
fn with_many_connections_pathfinder_comes_second() {
    let mut tuning = Tuning::default();
    tuning.best.pathfinder_last = 1;
    tuning::set(tuning).unwrap();

    let (drawing, footprints) = both_inside();
    let wanted = wanted(&drawing, &footprints);
    assert!(wanted.len() > 1);
    let engines: [&'static dyn RouteEngine; 1] = [&TOPOLOGICAL];
    // Pushing might route what its rounds can't, so it's never dropped.
    let push = Pushable::default();
    let run = |from: &Resume, most: usize| {
        let (mut steps, mut stages) = (0, from.stages);
        let found = candidates_every_from(
            &drawing,
            &footprints,
            &wanted,
            &engines,
            Some(&push),
            from,
            &mut || {
                steps += 1;
                steps <= most
            },
            &mut |_| {},
            &mut |n| stages = n,
            &mut |_| {},
        );
        (Resume { found, stages }, steps)
    };
    let (whole, steps) = run(&Resume::default(), usize::MAX);
    let first = |c: &Candidate| c.name.starts_with("Shortest first");
    let at = whole.found.iter().position(|c| c.name == "PathFinder");
    let at = at.expect("PathFinder's way is kept");
    assert!(at > 0 && whole.found[..at].iter().all(first));
    // Progress gets to its end. Rip-up and PathFinder may count more than
    // their share.
    let all = ways_tried(board_of(&drawing), &engines, true) * wanted.len();
    assert!(steps >= all, "{steps} of {all}");

    // Stopped in the first way, or in PathFinder, and carried on, it finds
    // the same ways.
    let ways = |r: &Resume| -> Vec<_> {
        let way = |c: &Candidate| (c.name.clone(), copper(&c.suggestions));
        r.found.iter().map(way).collect()
    };
    for (most, before) in [(1, 0), (steps / 3, 1)] {
        let (part, _) = run(&Resume::default(), most);
        assert_eq!(part.stages, before);
        let (rest, _) = run(&part, usize::MAX);
        assert_eq!(rest.stages, whole.stages, "stopped after {most}");
        assert_eq!(ways(&rest), ways(&whole), "stopped after {most}");
    }
}
