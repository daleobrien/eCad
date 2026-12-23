//! The cases' own tests (E4): every witness holds, the drawn cases do no
//! worse than `cases/known.txt` says, a seed makes the same board, and
//! the reader and the grades.

use std::collections::HashMap;

use super::grade::Grade;
use super::run::{route_case, witness_line};
use super::{planted, text, Case};
use crate::result::{Budget, ResultLine};
use crate::routers;

const KNOWN: &str = include_str!("../../cases/known.txt");

fn budget() -> Budget {
    Budget {
        steps: Some(crate::flags::DEFAULT_STEPS),
        seconds: None,
    }
}

/// How bad a grade is, by its word.
fn badness(word: &str) -> usize {
    ["right", "missed", "broke", "failed", "beyond"]
        .iter()
        .position(|w| *w == word)
        .unwrap_or_else(|| panic!("no grade {word:?}"))
}

#[test]
fn the_drawn_cases_do_no_worse_than_is_known() {
    let known: HashMap<(&str, &str), &str> = KNOWN
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let words: Vec<&str> = l.split(' ').collect();
            let [router, case, grade] = words[..] else {
                panic!("known.txt: {l:?}");
            };
            ((router, case), grade)
        })
        .collect();
    let cases = text::drawn().expect("the cases read");
    for (router, case) in known.keys() {
        assert!(
            routers::Router::by_name(router).is_some() && cases.iter().any(|c| c.id == *case),
            "known.txt: no {router} {case}"
        );
    }
    let mut worse = Vec::new();
    for case in &cases {
        let ready = case.ready();
        let judged = case.witness(&ready).expect("the witness holds");
        let witness = witness_line(case, &ready, &judged);
        for router in routers::ALL {
            let line = route_case(case, &ready, router, &budget(), None);
            let grade = Grade::of(case, &witness, &line).word();
            let was = known.get(&(router.name(), case.id.as_str()));
            if badness(grade) > badness(was.unwrap_or(&"right")) {
                worse.push(format!("{} {} {grade}", router.name(), case.id));
            }
        }
    }
    assert!(worse.is_empty(), "worse than known.txt:\n{worse:#?}");
}

#[test]
fn planted_boards_route_by_their_witness_and_repeat() {
    let boards = |seed| planted::planted(&[seed]);
    let (first, again) = (boards(1), boards(1));
    assert_eq!(first.len(), planted::SIZES.len() * 3);
    // A track's own id is random, and nothing's judged by it.
    let shape = |case: &Case| {
        let tracks: Vec<_> = case.tracks.iter().map(|t| (t.layer, &t.points)).collect();
        format!("{:?}{:?}{tracks:?}", case.outline, case.nets)
    };
    for (case, again) in first.iter().zip(&again) {
        assert_eq!(shape(case), shape(again), "{}", case.id);
        let ready = case.ready();
        let nets = case.nets.len();
        assert_eq!(ready.wanted.len(), nets, "{}", case.id);
        case.witness(&ready).expect("the witness holds");
    }
    assert_ne!(shape(&first[0]), shape(&boards(2)[0]));
}

const ONE: &str = "case: one
layers: 2
pitch: 1
why: Nothing is in the way.
board:
~~.....
~~.##..
A..##.a
way A: 0,2 2,2 via 6,2
";

#[test]
fn a_drawn_case_reads() {
    let case = text::parse("try", ONE).expect("it reads").remove(0);
    assert_eq!((case.id.as_str(), case.family()), ("try.one", "try"));
    // The outline is an L, and the block one wall.
    assert_eq!(case.outline.len(), 6);
    assert_eq!(case.walls.len(), 1);
    assert_eq!((case.walls[0].size.0, case.walls[0].size.1), (2.0, 2.0));
    assert!(case.walls[0].top && case.walls[0].bottom);
    let (net, pads) = &case.nets[0];
    assert_eq!((net.as_str(), pads.len()), ("A", 2));
    assert!(!pads[0].through && pads[1].through);
    assert_eq!((pads[1].at.x, pads[1].at.y), (6.5, 0.5));
    assert_eq!((case.tracks.len(), case.drilled.len()), (2, 1));
}

#[test]
fn a_case_drawn_wrong_is_refused() {
    let broken = |from: &str, to: &str| {
        let error = text::parse("try", &ONE.replace(from, to)).expect_err("it's wrong");
        format!("{error:#}")
    };
    assert!(broken("~~.##..", "~~.##.").contains("across"));
    assert!(broken("~~.##..", "~~.~#..").contains("hole"));
    assert!(broken("A..##.a", "...##.a").contains("one pad"));
    assert!(broken("why: Nothing is in the way.\n", "").contains("no why"));
    assert!(broken("way A", "way B").contains("no such net"));
    // The way goes through the block's corner on the bottom: a false witness.
    let case = text::parse("try", &ONE.replace("via 6,2", "via 6,1.5")).expect("it reads");
    assert!(case[0].witness(&case[0].ready()).is_err());
}

#[test]
fn a_line_is_graded_against_the_answer() {
    let mut case = text::parse("try", ONE).expect("it reads").remove(0);
    let line = |open, gate, vias, length_mm| ResultLine {
        status: "ok".into(),
        wanted: 2,
        open,
        gate,
        vias,
        length_mm,
        ..ResultLine::default()
    };
    let witness = line(0, 0, 0, 10.0);
    let grade = |case: &Case, line: ResultLine| Grade::of(case, &witness, &line);
    assert_eq!(grade(&case, line(0, 0, 0, 11.0)), Grade::Right(Some(1.1)));
    assert_eq!(grade(&case, line(1, 0, 0, 5.0)), Grade::Missed(1));
    assert_eq!(grade(&case, line(0, 1, 0, 11.0)), Grade::Broke);
    assert_eq!(grade(&case, ResultLine::default()), Grade::Failed);
    case.vias = Some(2);
    assert_eq!(grade(&case, line(0, 0, 1, 11.0)), Grade::Beyond);
    case.open = 1;
    assert_eq!(grade(&case, line(1, 0, 0, 5.0)), Grade::Right(None));
    assert_eq!(grade(&case, line(2, 0, 0, 0.0)), Grade::Missed(1));
    assert_eq!(grade(&case, line(0, 0, 0, 11.0)), Grade::Beyond);
}
