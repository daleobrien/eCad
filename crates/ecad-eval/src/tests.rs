//! The eval's smoke test, through the same `board` and `judge` code the
//! binary uses: K1's two-part board (with its project file) and its
//! 4-layer blind-via board, their tracks and vias taken out after import,
//! routed by every router: everything routed, nothing in the gate, and
//! the same copper twice.

use std::path::PathBuf;

use crate::board::{strip_copper, Ready};
use crate::judge::judge;
use crate::routers::{self, route};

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
        let first = route(router, board, crate::DEFAULT_STEPS);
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
            &route(router, board, crate::DEFAULT_STEPS).suggestions,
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
    let routed = route(routers::Router::SuggestTopo, &board, 0);
    assert!(routed.stopped);
    assert_eq!(routed.steps, 1);
}

#[test]
fn a_result_line_reads_back_as_written() {
    let line = crate::result::ResultLine {
        board: "b".into(),
        router: "route".into(),
        status: "ok".into(),
        wanted: 3,
        cpu_s: Some(1.5),
        ..Default::default()
    };
    let text = serde_json::to_string(&line).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::result::ResultLine>(&text).unwrap(),
        line
    );
}
