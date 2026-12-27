//! Route drops PathFinder after its first round when it can't route as many
//! as another way did. On its own, as it changes the tuning for its whole
//! process: PathFinder's searches give up at once, so it finds nothing.

mod common;

use common::*;
use ecad_core::engine::{RouteEngine, TOPOLOGICAL};
use ecad_core::net_props::{BaseClass, ClassPick};
use ecad_core::shove::Pushable;
use ecad_core::suggest::{candidates_every, suggest_negotiated, ways_tried};
use ecad_core::tuning::{self, Tuning};

#[test]
fn pathfinder_is_dropped_when_it_routes_fewer_than_another_way() {
    let mut tuning = Tuning::default();
    tuning.maze.search_limit = 1;
    tuning::set(tuning).unwrap();

    let (mut drawing, footprints) = both_inside();
    // One that may have narrow ends might be routed by them: it's kept.
    drawing.set_class_narrow_ends(ClassPick::Base(BaseClass::Signal), Some(false));
    let wanted = wanted(&drawing, &footprints);
    let alone = suggest_negotiated(&drawing, &footprints, &wanted, None, &mut || true).unwrap();
    assert_eq!(routed(&alone.suggestions), 0);

    let engines: [&'static dyn RouteEngine; 1] = [&TOPOLOGICAL];
    let every = |push: Option<&Pushable>| {
        let mut steps = 0;
        let found = candidates_every(
            &drawing,
            &footprints,
            &wanted,
            &engines,
            push,
            &mut || {
                steps += 1;
                true
            },
            &mut |_| {},
        );
        let best = found.iter().map(|c| (c.clashes, c.open)).min();
        assert_eq!(best, Some((0, 1)));
        (steps, found.iter().any(|c| c.name == "PathFinder"))
    };
    // Its steps are counted all the same, so progress gets to the end.
    let all = ways_tried(board_of(&drawing), &engines, true) * wanted.len();
    // Laying the best way again may take more than its share.
    let (steps, kept) = every(None);
    assert!(steps >= all && !kept, "{steps} of {all}");
    // Pushing might route what its rounds can't: it's kept.
    // With it, Tree search leaves no steps over for what mending takes past
    // its share, so there may be more.
    let (steps, kept) = every(Some(&Pushable::default()));
    assert!(steps >= all && kept, "{steps} of {all}");
}
