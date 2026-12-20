//! The eval's smoke test, through the same `board` and `judge` code the
//! binary uses: K1's two-part board (with its project file) and its
//! 4-layer blind-via board, their tracks and vias taken out after import,
//! routed by every router: everything routed, nothing in the gate, and
//! the same copper twice. Then the budgets, the picture and the repeat
//! check, from hand-written lines.

use std::path::PathBuf;

use crate::board::{strip_copper, Ready};
use crate::judge::judge;
use crate::result::{Budget, ResultLine};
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
        let first = route(router, board, &steps(crate::DEFAULT_STEPS));
        assert!(!first.stopped, "{what} {}: stopped", router.name());
        let judged = judge(board, &first.suggestions);
        assert_eq!(judged.open, 0, "{what} {}: open", router.name());
        assert_eq!(
            judged.gate,
            0,
            "{what} {}: gate {:?}",
            router.name(),
            judged.gate_by_rule
        );
        let again = judge(
            board,
            &route(router, board, &steps(crate::DEFAULT_STEPS)).suggestions,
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
    let svg = crate::picture::draw(&judged, "two <parts>");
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
    let text = crate::repeat_differences(&first, &again, 2);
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
        crate::Flags::parse(&args(&["--resume", "--seconds", "30", "--jobs", "3"])).unwrap();
    assert!(flags.has("resume"));
    assert_eq!(flags.budget().unwrap().seconds, Some(30.0));
    assert_eq!(
        flags.limit(&flags.budget().unwrap()).unwrap().as_secs_f64(),
        30.0 + crate::GRACE_S
    );
    let limited = crate::Flags::parse(&args(&["--limit", "7"])).unwrap();
    assert_eq!(
        limited.limit(&limited.budget().unwrap()).unwrap().as_secs(),
        7
    );
    let both = crate::Flags::parse(&args(&["--steps", "3", "--seconds", "1"])).unwrap();
    assert!(both.budget().is_err());
    let none = crate::Flags::parse(&[]).unwrap();
    assert_eq!(none.budget().unwrap().steps, Some(crate::DEFAULT_STEPS));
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
        crate::picked(ids.clone(), &parts(&["fanpico"])),
        ["fanpico"]
    );
    assert_eq!(
        crate::picked(ids.clone(), &parts(&["fanpi"])),
        ["fanpico", "fanpico_31b08e"]
    );
    assert_eq!(
        crate::picked(ids, &parts(&["minuet", "siz"])),
        ["minuet", "sizif"]
    );
}
