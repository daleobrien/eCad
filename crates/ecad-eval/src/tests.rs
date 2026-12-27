//! The eval's smoke test, through the same `board` and `judge` code the
//! binary uses: K1's two-part board (with its project file) and its
//! 4-layer blind-via board, their tracks and vias taken out after import,
//! routed by every router: everything routed, nothing in the gate, and
//! the same copper twice. Then the budgets, the picture and the repeat
//! check, and E2's verdicts, ratios, compare and baseline, from
//! hand-written lines; E3b's splits and E3c's tune; and a results file cut off.

use std::path::PathBuf;

use crate::board::{strip_copper, Ready};
use crate::judge::{judge, judge_drawing, judge_routed};
use crate::result::{mend_results, read_results, Budget, ResultLine};
use crate::routers::{self, route, Way};

fn steps(n: u64) -> Budget {
    Budget {
        steps: Some(n),
        seconds: None,
    }
}

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ecad-core/tests/fixtures/kicad")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn ready(board: &str, project: Option<&str>) -> Ready {
    let text = fixture(board);
    let project = project.map(fixture);
    Ready::from_text(&text, project.as_deref(), None, strip_copper).expect("it imports")
}

fn every_router_routes(board: &Ready, what: &str) {
    assert!(!board.wanted.is_empty(), "{what}: nothing to route");
    for router in routers::ALL {
        let first = route(router, board, &steps(crate::flags::DEFAULT_STEPS));
        // Improve carries on to its budget, where the others end.
        assert!(
            !first.stopped || router == routers::Router::Improve,
            "{what} {}: stopped",
            router.name()
        );
        let judged = judge_routed(board, &first);
        assert_eq!(judged.open, 0, "{what} {}: open", router.name());
        assert_eq!(
            judged.gate,
            0,
            "{what} {}: gate {:?}",
            router.name(),
            judged.gate_by_rule
        );
        let again = judge_routed(
            board,
            &route(router, board, &steps(crate::flags::DEFAULT_STEPS)),
        );
        assert_eq!(
            judged.copper,
            again.copper,
            "{what} {}: other copper the second time",
            router.name()
        );
    }
}

#[test]
fn every_router_routes_the_two_part_board() {
    let board = ready("two_parts.kicad_pcb", Some("two_parts.kicad_pro"));
    every_router_routes(&board, "two_parts");
}

#[test]
fn every_router_routes_the_four_layer_board() {
    let board = ready("four_layer.kicad_pcb", None);
    every_router_routes(&board, "four_layer");
}

#[test]
fn a_router_stops_at_its_budget() {
    let board = ready("two_parts.kicad_pcb", Some("two_parts.kicad_pro"));
    let routed = route(routers::Router::SuggestTopo, &board, &steps(0));
    assert!(routed.stopped);
    assert_eq!(routed.steps, 1);
}

#[test]
fn improve_takes_no_more_steps_than_route_takes_to_finish() {
    let board = ready("two_parts.kicad_pcb", Some("two_parts.kicad_pro"));
    let most = routers::route_steps(&board);
    let all = route(routers::Router::Route, &board, &steps(u64::MAX));
    assert_eq!((all.steps, all.stopped), (most, false));
    // One ask past the last step is the one told no.
    let ours = route(routers::Router::Improve, &board, &steps(u64::MAX));
    assert!(ours.steps <= most + 1, "{} of {most}", ours.steps);
    let few = route(routers::Router::Improve, &board, &steps(3));
    assert!(few.stopped && few.steps <= 4, "{}", few.steps);
}

#[test]
fn a_board_is_judged_the_same_as_the_suggestions_laid_on_it() {
    for name in ["two_parts.kicad_pcb", "four_layer.kicad_pcb"] {
        let board = ready(name, None);
        let routed = route(routers::Router::SuggestTopo, &board, &steps(u64::MAX));
        let by_routes = judge(&board, &routed.suggestions);
        let by_board = judge_drawing(&board, &by_routes.laid);
        assert_eq!(by_board.copper, by_routes.copper, "{name}");
        assert_eq!(
            (by_board.open, by_board.gate, by_board.vias),
            (by_routes.open, by_routes.gate, by_routes.vias)
        );
        assert_eq!(
            (by_board.bends, by_board.sharp),
            (by_routes.bends, by_routes.sharp)
        );
        assert!((by_board.length_mm - by_routes.length_mm).abs() < 1e-9);
        assert!((by_board.worst_detour - by_routes.worst_detour).abs() < 1e-9);
        assert!((by_board.direct_mm - by_routes.direct_mm).abs() < 1e-6);
    }
}

#[test]
fn a_router_is_compared_with_another() {
    let of = |router: &str, open: usize| ResultLine {
        router: router.into(),
        ..scored("a", 9, open, 0, 10.0, 1.0)
    };
    let run = side("run", vec![of("route", 2), of("improve", 0)], steps(5));
    let asked = crate::compare::Asked {
        router: Some("improve".into()),
        base_router: Some("route".into()),
        ..Default::default()
    };
    let report = crate::compare::compare(&run, &run, &asked).unwrap();
    assert!(
        report.text.contains("# run `route` → run `improve`"),
        "{}",
        report.text
    );
    assert!(report.text.contains("### Better (1)"), "{}", report.text);
    assert!(!report.dropped);
}

#[test]
fn a_router_stops_at_its_seconds() {
    let board = ready("two_parts.kicad_pcb", Some("two_parts.kicad_pro"));
    let budget = Budget {
        steps: None,
        seconds: Some(1e-9),
    };
    let routed = route(routers::Router::SuggestTopo, &board, &budget);
    assert!(routed.stopped);
    assert_eq!(budget.args(), ["--seconds", "0.000000001"]);
}

#[test]
fn a_picture_draws_what_is_open() {
    let board = ready("two_parts.kicad_pcb", Some("two_parts.kicad_pro"));
    // Nothing routed: every wanted connection is a red line.
    let judged = judge(&board, &[]);
    assert!(judged.open > 0 && !judged.clean());
    let svg = crate::picture::draw(&(&judged).into(), "two <parts>");
    assert!(svg.starts_with("<svg"), "{svg}");
    assert!(svg.trim_end().ends_with("</svg>"));
    assert!(svg.contains("two &lt;parts&gt;"));
    assert_eq!(svg.matches("<line ").count(), judged.open);
    assert!(crate::picture::Pictures::Failed.wants(&judged));
}

fn line(board: &str, copper: &str, way: &str) -> ResultLine {
    ResultLine {
        board: board.into(),
        router: "route".into(),
        status: "ok".into(),
        copper: copper.into(),
        ways: vec![Way {
            name: "Topological".into(),
            routed: 1,
            clashes: 0,
            copper: way.into(),
        }],
        ..Default::default()
    }
}

#[test]
fn a_repeat_lists_what_differs() {
    let first = [
        line("a", "1", "x"),
        line("b", "2", "y"),
        line("c", "3", "z"),
    ];
    let mut killed = line("c", "", "");
    killed.status = "killed".into();
    let again = [line("a", "1", "x"), line("b", "2", "w"), killed];
    let text = crate::commands::run::repeat_differences(&first, &again, 2);
    assert!(
        text.starts_with("repeat pass 2: 2 compared, 1 differ in copper, 1 in status"),
        "{text}"
    );
    assert!(text.contains("b route: copper 2 then 2, ways differing: Topological"));
    assert!(text.contains("c route: ok then killed"));
    assert!(!text.contains("a route"));
}

#[test]
fn flags_take_switches_and_one_budget() {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let flags =
        crate::flags::Flags::parse(&args(&["--resume", "--seconds", "30", "--jobs", "3"])).unwrap();
    assert!(flags.has("resume"));
    assert_eq!(flags.budget().unwrap().seconds, Some(30.0));
    assert_eq!(
        flags.limit(&flags.budget().unwrap()).unwrap().as_secs_f64(),
        30.0 + crate::flags::GRACE_S
    );
    let limited = crate::flags::Flags::parse(&args(&["--limit", "7"])).unwrap();
    assert_eq!(
        limited.limit(&limited.budget().unwrap()).unwrap().as_secs(),
        7
    );
    let both = crate::flags::Flags::parse(&args(&["--steps", "3", "--seconds", "1"])).unwrap();
    assert!(both.budget().is_err());
    let none = crate::flags::Flags::parse(&[]).unwrap();
    assert_eq!(
        none.budget().unwrap().steps,
        Some(crate::flags::DEFAULT_STEPS)
    );
}

#[test]
fn a_result_line_reads_back_as_written() {
    let line = ResultLine {
        board: "b".into(),
        router: "route".into(),
        status: "ok".into(),
        wanted: 3,
        cpu_s: Some(1.5),
        ..Default::default()
    };
    let text = serde_json::to_string(&line).unwrap();
    assert_eq!(serde_json::from_str::<ResultLine>(&text).unwrap(), line);
}

#[test]
fn a_whole_id_in_boards_names_that_board_alone() {
    let ids: Vec<String> = ["fanpico", "fanpico_31b08e", "minuet", "sizif"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let parts = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        crate::corpus::picked(ids.clone(), &parts(&["fanpico"])),
        ["fanpico"]
    );
    assert_eq!(
        crate::corpus::picked(ids.clone(), &parts(&["fanpi"])),
        ["fanpico", "fanpico_31b08e"]
    );
    assert_eq!(
        crate::corpus::picked(ids, &parts(&["minuet", "siz"])),
        ["minuet", "sizif"]
    );
}

/// A finished line for E2's tests: `open` of `wanted` open, `gate` in
/// the gate (as `TooClose`), `mm` long with `vias`, `cpu` seconds.
fn scored(board: &str, wanted: usize, open: usize, gate: usize, mm: f64, cpu: f64) -> ResultLine {
    ResultLine {
        board: board.into(),
        router: "route".into(),
        status: "ok".into(),
        wanted,
        open,
        gate,
        gate_by_rule: if gate > 0 {
            [("TooClose".to_string(), gate)].into()
        } else {
            Default::default()
        },
        length_mm: mm,
        direct_mm: mm,
        vias: 2,
        cpu_s: Some(cpu),
        ..Default::default()
    }
}

fn side(name: &str, lines: Vec<ResultLine>, budget: Budget) -> crate::compare::Side {
    crate::compare::Side {
        label: name.into(),
        header: crate::result::RunHeader {
            name: name.into(),
            budget,
            ..Default::default()
        },
        lines,
        dir: None,
    }
}

#[test]
fn a_verdict_is_the_first_that_applies() {
    use crate::score::{quality, Verdict};
    let mut killed = scored("a", 5, 0, 3, 1.0, 1.0);
    killed.status = "killed".into();
    assert_eq!(Verdict::of(&killed), Verdict::Failed);
    assert_eq!(
        Verdict::of(&scored("a", 5, 0, 3, 1.0, 1.0)),
        Verdict::BreaksRules
    );
    assert_eq!(
        Verdict::of(&scored("a", 5, 2, 3, 1.0, 1.0)),
        Verdict::BreaksRules
    );
    assert_eq!(Verdict::of(&scored("a", 5, 0, 0, 1.0, 1.0)), Verdict::Clean);
    assert_eq!(Verdict::of(&scored("a", 5, 2, 0, 1.0, 1.0)), Verdict::Open);
    assert!(Verdict::Failed < Verdict::BreaksRules && Verdict::Open < Verdict::Clean);
    let q = quality(&scored("a", 5, 0, 0, 10.0, 1.0)).unwrap();
    assert!((q - (10.0 + 2.0 * ecad_core::tuning::current().cost.via_mm)).abs() < 1e-9);
    assert_eq!(quality(&scored("a", 5, 1, 0, 10.0, 1.0)), None);
}

#[test]
fn ratios_are_geometric_means_with_one_added_to_open() {
    use crate::score::Ratios;
    // 0 → 1 open is 2; 3 → 1 is 0.5: their geometric mean is 1.
    let (a0, a1) = (
        scored("a", 9, 0, 0, 10.0, 0.5),
        scored("a", 9, 1, 0, 10.0, 0.5),
    );
    let (b0, b1) = (
        scored("b", 9, 3, 0, 10.0, 2.0),
        scored("b", 9, 1, 0, 10.0, 8.0),
    );
    // Clean in both: 10 + 3 → 20 + 3 mm (vias 1.5 mm each, 2 of them).
    let (c0, c1) = (
        scored("c", 9, 0, 0, 10.0, 0.1),
        scored("c", 9, 0, 0, 20.0, 0.2),
    );
    let r = Ratios::of(&[(&a0, &a1), (&b0, &b1), (&c0, &c1)]);
    let open = r.open.unwrap();
    assert_eq!(open.over, 3);
    assert!((open.value - 1.0).abs() < 1e-9, "{open:?}");
    let quality = r.quality.unwrap();
    assert_eq!(quality.over, 1);
    assert!((quality.value - 23.0 / 13.0).abs() < 1e-9);
    // Only b takes 1 s or more.
    let time = r.time.unwrap();
    assert_eq!((time.over, time.value), (1, 4.0));
}

#[test]
fn neatness_is_set_beside_only_where_nothing_is_open() {
    let with = |sum: f64, open: usize| ResultLine {
        open,
        neat: Some(crate::result::Neat {
            sum,
            ..Default::default()
        }),
        ..line("a", "x", "y")
    };
    let (was, neater, open) = (with(1.95, 0), with(0.95, 0), with(0.1, 2));
    let r = crate::score::Ratios::of(&[(&was, &neater), (&was, &open)]);
    let neat = r.neat.unwrap();
    assert_eq!((neat.over, r.neater), (1, (1, 0)));
    assert!((neat.value - 0.5).abs() < 1e-9);
}

#[test]
fn a_run_against_itself_is_the_same() {
    let lines = vec![
        scored("a", 9, 0, 0, 10.0, 1.0),
        scored("b", 9, 2, 0, 10.0, 3.0),
        scored("c", 9, 0, 1, 10.0, 3.0),
    ];
    let base = side("base", lines.clone(), steps(5));
    let new = side("new", lines, steps(5));
    let report = crate::compare::compare(&base, &new, &Default::default()).unwrap();
    assert!(
        report.text.contains("**same** on 3 boards"),
        "{}",
        report.text
    );
    assert!(report.text.contains("The same: 3."));
    assert!(!report.text.contains("### Worse") && !report.dropped);
}

#[test]
fn different_budgets_refuse_unless_asked() {
    let base = side("base", vec![scored("a", 9, 0, 0, 10.0, 1.0)], steps(5));
    let new = side("new", vec![scored("a", 9, 0, 0, 10.0, 1.0)], steps(6));
    let refused = crate::compare::compare(&base, &new, &Default::default());
    assert!(refused.is_err());
    let asked = crate::compare::Asked {
        anyway: true,
        ..Default::default()
    };
    let report = crate::compare::compare(&base, &new, &asked).unwrap();
    assert!(report.text.contains("budgets differ"), "{}", report.text);
}

#[test]
fn different_thread_counts_leave_the_times_out() {
    let base = side("base", vec![scored("a", 9, 0, 0, 10.0, 1.0)], steps(5));
    let mut new = side("new", vec![scored("a", 9, 0, 0, 10.0, 1.0)], steps(5));
    let same = crate::compare::compare(&base, &new, &Default::default()).unwrap();
    assert!(!same.text.contains("Times are left out"), "{}", same.text);
    new.header.threads = 1;
    let report = crate::compare::compare(&base, &new, &Default::default()).unwrap();
    assert!(
        report.text.contains("Times are left out"),
        "{}",
        report.text
    );
    assert!(report.text.contains("1 thread each"), "{}", report.text);
}

#[test]
fn a_worse_board_is_listed_when_the_totals_are_better() {
    let base = side(
        "base",
        vec![
            scored("a", 9, 4, 0, 10.0, 1.0),
            scored("b", 9, 4, 0, 10.0, 1.0),
            scored("c", 9, 0, 0, 10.0, 1.0),
            scored("d", 9, 0, 0, 10.0, 1.0),
        ],
        steps(5),
    );
    let new = side(
        "new",
        vec![
            // a and b go clean; c leaves one open; d is ten times as
            // slow (worse only with times shown, which they are: the
            // same machine and jobs).
            scored("a", 9, 0, 0, 10.0, 1.0),
            scored("b", 9, 0, 0, 10.0, 1.0),
            scored("c", 9, 1, 0, 10.0, 1.0),
            scored("d", 9, 0, 0, 10.0, 10.0),
            scored("e", 9, 0, 0, 10.0, 1.0),
        ],
        steps(5),
    );
    let report = crate::compare::compare(&base, &new, &Default::default()).unwrap();
    let t = &report.text;
    assert!(t.contains("**better: 1 more clean, open ratio"), "{t}");
    assert!(t.contains("### Worse (2)"), "{t}");
    assert!(t.contains("`c`: clean → open; open 0 → 1"), "{t}");
    assert!(t.contains("`d`: CPU 1.0 → 10.0 s"));
    assert!(t.contains("### Better (2)"));
    assert!(t.contains("In new only (1): e"));
    assert!(report.dropped);
    // A new gate problem is worse, and the run with it too, first of all.
    let gated = crate::score::Change::of(
        &scored("c", 9, 0, 0, 10.0, 1.0),
        &scored("c", 9, 0, 2, 10.0, 1.0),
        true,
    );
    assert_eq!(
        gated.worse,
        ["clean → breaks rules", "new gate problems: TooClose 0 → 2"]
    );
}

#[test]
fn a_baseline_reads_back_as_the_lines_compare_needs() {
    let mut lines = vec![
        scored("b", 9, 2, 0, 10.1234567, 3.0),
        scored("a", 9, 0, 1, 10.0, 1.0),
    ];
    lines[1].ways = line("a", "1", "x").ways;
    let run = side("run", lines, steps(5));
    let baseline = crate::compare::Baseline::of(&run).unwrap();
    let text = baseline.text().unwrap();
    assert_eq!(text.lines().count(), 7, "{text}");
    let back: crate::compare::Baseline = serde_json::from_str(&text).unwrap();
    assert_eq!(back.results[0].board, "a");
    assert_eq!(back.results[1].length_mm, 10.123);
    let read = side(
        "read",
        back.results.into_iter().map(ResultLine::from).collect(),
        steps(5),
    );
    let report = crate::compare::compare(&run, &read, &Default::default()).unwrap();
    assert!(report.text.contains("The same: 2."), "{}", report.text);
    let seconds = side(
        "s",
        Vec::new(),
        Budget {
            steps: None,
            seconds: Some(30.0),
        },
    );
    assert!(crate::compare::Baseline::of(&seconds).is_err());
}

#[test]
fn a_board_that_finishes_where_it_was_killed_is_better() {
    use crate::score::{run_verdict, Ratios, Totals};
    let mut killed = scored("a", 9, 0, 0, 10.0, 1.0);
    killed.status = "killed".into();
    let finished = scored("a", 9, 2, 1, 10.0, 1.0);
    let (base, new) = (Totals::of([&killed]), Totals::of([&finished]));
    let verdict = run_verdict(&base, &new, &Ratios::of(&[(&killed, &finished)]));
    assert_eq!(verdict, "better: 1 fewer failed, 1 more breaking rules");
}

#[test]
fn the_split_rule_takes_a_quarter_of_each_stratum_by_hash() {
    use crate::split::{fnv1a, quarter, Splits};
    assert_eq!(
        [2, 5, 6, 7, 20, 35, 92].map(quarter),
        [0, 1, 1, 2, 5, 9, 23]
    );
    let stratum =
        |tag: &str, n: usize| -> Vec<String> { (0..n).map(|i| format!("{tag}{i}")).collect() };
    let strata = [stratum("a", 2), stratum("b", 20), stratum("c", 7)];
    let splits = Splits::deal(&strata, "x");
    assert_eq!(splits.held_out.len(), 5 + 2);
    assert_eq!(splits.train.len(), 29 - 7);
    assert_eq!(splits.core.len(), 2 + 10 + 5);
    assert_eq!(splits.quick.len(), 2 + 5 + 5);
    let mut b = strata[1].clone();
    b.sort_by_key(|id| fnv1a(id));
    assert!(b[..5].iter().all(|id| splits.held_out.contains(id)));
    assert!(b[5..15].iter().all(|id| splits.core.contains(id)));
    assert!(!splits.core.contains(&b[15]));
    // The same strata in another order deal the same boards.
    let again = Splits::deal(
        &[strata[2].clone(), strata[0].clone(), strata[1].clone()],
        "x",
    );
    assert_eq!(again, splits);
}

#[test]
fn the_committed_splits_nest_and_core_is_the_baselines_boards() {
    let splits = crate::split::committed();
    let counts = [
        splits.held_out.len(),
        splits.train.len(),
        splits.quick.len(),
        splits.core.len(),
    ];
    assert_eq!(counts, [59, 176, 27, 52]);
    assert!(splits.quick.iter().all(|id| splits.core.contains(id)));
    assert!(splits.core.iter().all(|id| splits.train.contains(id)));
    assert!(splits.held_out.iter().all(|id| !splits.train.contains(id)));
    let baseline: crate::compare::Baseline =
        serde_json::from_str(include_str!("../baseline.json")).unwrap();
    let boards: std::collections::BTreeSet<&str> =
        baseline.results.iter().map(|l| l.board.as_str()).collect();
    assert_eq!(
        boards.into_iter().collect::<Vec<_>>(),
        splits.core.iter().map(String::as_str).collect::<Vec<_>>()
    );
    // With the corpus at hand, it still deals the committed file.
    if let Some(corpus) = std::env::var_os("ECAD_CORPUS").map(PathBuf::from) {
        let ids = crate::corpus::board_ids(&corpus).unwrap();
        let made = crate::split::Splits::deal(&crate::split::strata(&corpus, &ids).unwrap(), "");
        assert_eq!(made.train, splits.train);
        assert_eq!(made.held_out, splits.held_out);
        assert_eq!(made.quick, splits.quick);
        assert_eq!(made.core, splits.core);
    }
}

#[test]
fn a_knob_takes_values_and_refuses_what_tuning_has_not() {
    use crate::tune::{trials, Knob};
    let rounds = Knob::parse("negotiate.rounds=20,40").unwrap();
    let via = Knob::parse("topo.via_cost = 2.0, 4.5").unwrap();
    assert_eq!(rounds.values.len(), 2);
    let one_at_a_time = trials(&[rounds.clone(), via.clone()], false).unwrap();
    let labels: Vec<&str> = one_at_a_time.iter().map(|t| t.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "default",
            "negotiate.rounds=20",
            "negotiate.rounds=40",
            "topo.via_cost=2.0",
            "topo.via_cost=4.5"
        ]
    );
    assert_eq!(
        one_at_a_time[1].settings.as_deref(),
        Some(r#"{"negotiate":{"rounds":20}}"#)
    );
    let grid = trials(&[rounds, via], true).unwrap();
    assert_eq!(grid.len(), 5);
    assert_eq!(grid[4].label, "negotiate.rounds=40+topo.via_cost=4.5");
    let both = ecad_core::tuning::Tuning::from_json(grid[4].settings.as_deref().unwrap()).unwrap();
    assert_eq!((both.negotiate.rounds, both.topo.via_cost), (40, 4.5));
    // Tuning's own names and types decide: a typo or a fraction of a count refuses.
    assert!(trials(&[Knob::parse("negotiate.rouns=20").unwrap()], false).is_err());
    assert!(trials(&[Knob::parse("negotiate.rounds=2.5").unwrap()], false).is_err());
    assert!(Knob::parse("rounds=20").is_err());
    assert!(Knob::parse("negotiate.rounds=many").is_err());
}

#[test]
fn knobs_may_be_given_twice() {
    let args: Vec<String> = [
        "--knob", "a.b=1", "--knob", "c.d=2", "--grid", "--name", "x",
    ]
    .map(String::from)
    .into();
    let flags = crate::flags::Flags::parse(&args).unwrap();
    assert_eq!(flags.get("knob"), Some("a.b=1\nc.d=2"));
    assert!(flags.has("grid"));
    let run = flags.without(&["knob"]).with("name", "x/default");
    assert_eq!(
        (run.get("knob"), run.get("name")),
        (None, Some("x/default"))
    );
}

#[test]
fn a_tune_ranks_by_scorings_order_and_held_out_wants_no_worse() {
    use crate::tune::{held_out_fails, looks, rank, table, Row};
    let default = vec![
        scored("a", 9, 0, 0, 10.0, 3.0),
        scored("b", 9, 2, 0, 10.0, 3.0),
        scored("c", 9, 0, 1, 10.0, 3.0),
    ];
    // Fewer open on b, the same elsewhere.
    let less_open = vec![
        scored("a", 9, 0, 0, 10.0, 3.0),
        scored("b", 9, 1, 0, 10.0, 3.0),
        scored("c", 9, 0, 1, 10.0, 3.0),
    ];
    // c clean now.
    let fixed = vec![
        scored("a", 9, 0, 0, 10.0, 3.0),
        scored("b", 9, 2, 0, 10.0, 3.0),
        scored("c", 9, 0, 0, 10.0, 3.0),
    ];
    // b routed, but breaking a rule: breaking rules decide before open.
    let traded = vec![
        scored("a", 9, 0, 0, 10.0, 3.0),
        scored("b", 9, 0, 1, 10.0, 3.0),
        scored("c", 9, 0, 1, 10.0, 3.0),
    ];
    // Shorter on a, but twice the time.
    let slow = vec![
        scored("a", 9, 0, 0, 9.0, 6.0),
        scored("b", 9, 2, 0, 10.0, 6.0),
        scored("c", 9, 0, 1, 10.0, 6.0),
    ];
    let rows = vec![
        Row::of("default", &default, &default, "route"),
        Row::of("fixed", &default, &fixed, "route"),
        Row::of("traded", &default, &traded, "route"),
        Row::of("slow", &default, &slow, "route"),
        Row::of("less-open", &default, &less_open, "route"),
    ];
    let ranked: Vec<String> = rank(rows.clone()).into_iter().map(|r| r.label).collect();
    // fixed: 1 fewer breaking rules; less-open: open ratio under 1; slow:
    // quality under 1; traded: 1 more breaking rules, whatever it routed.
    assert_eq!(ranked, ["fixed", "less-open", "slow", "default", "traded"]);
    let text = table(&rank(rows.clone()), true);
    assert!(text.contains("**2.000 slower**"), "{text}");
    assert!(held_out_fails(&rows[0]).is_empty());
    assert!(held_out_fails(&rows[1]).is_empty());
    assert!(held_out_fails(&rows[4]).is_empty());
    assert_eq!(held_out_fails(&rows[2]), ["breaking rules 1 → 2"]);
    let slow_fails = held_out_fails(&rows[3]);
    assert_eq!(slow_fails.len(), 1, "{slow_fails:?}");
    assert!(slow_fails[0].starts_with("time ratio"));
    let entry = crate::tune::look_entry(1, "today", "route", "abc1234", &rows[4]);
    assert!(entry.contains("Held-out test: **passes**"), "{entry}");
    assert_eq!(looks(&format!("# Looks\n\nintro\n\n{entry}{entry}")), 2);
}

#[test]
fn a_trace_is_read_at_a_cpu_time() {
    let at = |cpu_s: f64, open: usize| crate::result::Point {
        cpu_s,
        open,
        length_mm: 10.0,
        // What the board came with, and one more to begin with.
        broken: if cpu_s < 2.0 { 10 } else { 9 },
        vias: 0,
    };
    let line = ResultLine {
        trace: vec![at(1.0, 5), at(2.0, 3), at(4.0, 3)],
        ..scored("a", 9, 3, 0, 10.0, 1.0)
    };
    assert_eq!(line.at_cpu(0.5), None);
    assert_eq!(line.at_cpu(1.5).unwrap().open, 5);
    assert_eq!(line.at_cpu(1.5).unwrap().gate, 1);
    assert_eq!(line.at_cpu(3.0).unwrap().gate, 0);
    assert_eq!(line.at_cpu(3.0).unwrap().open, 3);
    // It had nothing left to try, so more time would change nothing.
    assert_eq!(line.at_cpu(9.0).unwrap().open, 3);
    let stopped = ResultLine {
        stopped: true,
        ..line
    };
    assert_eq!(stopped.at_cpu(9.0), None);
    assert_eq!(stopped.at_cpu(4.0).unwrap().open, 3);
}

#[test]
fn what_carries_on_from_route_ends_no_worse_and_repeats() {
    let board = ready("four_layer.kicad_pcb", None);
    use routers::Router::{Breed, BreedNone, Clear, ImproveMore, Thorough};
    for router in [ImproveMore, Clear, Breed, BreedNone, Thorough] {
        let first = route(router, &board, &steps(500));
        let (start, end) = (first.trace[0], *first.trace.last().unwrap());
        assert!(start.cpu_s <= end.cpu_s);
        assert!((end.broken, end.open) <= (start.broken, start.open));
        let judged = judge_routed(&board, &first);
        assert_eq!((judged.open, judged.gate), (end.open, end.broken));
        let again = judge_routed(&board, &route(router, &board, &steps(500)));
        assert_eq!(judged.copper, again.copper, "{}", router.name());
    }
}

/// A run cut off part way through writing a line can be resumed: the file is
/// left with whole lines only, so the next is not added to half of one.
#[test]
fn a_results_file_cut_off_anywhere_can_be_added_to() {
    let line = |board: &str| {
        let line = ResultLine {
            board: board.into(),
            router: "route".into(),
            status: "ok".into(),
            ..Default::default()
        };
        serde_json::to_string(&line).unwrap() + "\n"
    };
    // The second board's name has a letter of two bytes, to be cut in half.
    let (first, second, third) = (line("a"), line("b\u{b5}"), line("c"));
    let both = format!("{first}{second}").into_bytes();
    let dir = std::env::temp_dir().join(format!("ecad-eval-mend-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("results.jsonl");
    assert!(!mend_results(&path).unwrap(), "no file, nothing to mend");
    assert!(!path.exists());

    for cut in 0..=both.len() {
        std::fs::write(&path, &both[..cut]).unwrap();
        let went = mend_results(&path).unwrap();
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str(&third);
        std::fs::write(&path, text).unwrap();

        // A line is kept if all it lacks is its newline.
        let mut kept = Vec::new();
        for (board, end) in [("a", first.len()), ("b\u{b5}", both.len())] {
            if cut + 1 >= end {
                kept.push(board.to_string());
            }
        }
        let partial = ![0, first.len() - 1, first.len(), both.len() - 1, both.len()].contains(&cut);
        assert_eq!(went, partial, "cut at {cut}");
        kept.push("c".to_string());
        let boards: Vec<String> = read_results(&path)
            .unwrap()
            .into_iter()
            .map(|l| l.board)
            .collect();
        assert_eq!(boards, kept, "cut at {cut}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
