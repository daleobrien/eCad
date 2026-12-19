//! KiCad corpus check (K2 of `docs/routing_evals_plan.md`): every
//! `boards/*/board.kicad_pcb` under `ECAD_CORPUS` imports, its designer's
//! routing (with KiCad's own fills) leaves nothing unrouted, its nets
//! are KiCad's, and its `unrouted.kicad_pcb` comes in with the same parts
//! and pads and no tracks or vias (bar copper drawn as shapes, which it
//! keeps). Ignored, and skipped when `ECAD_CORPUS` isn't set; run it in
//! release:
//!
//! `ECAD_CORPUS=~/Code/pcb-corpus cargo test --release -p ecad-core --test kicad_corpus -- --ignored --nocapture`
//!
//! `ECAD_CORPUS_ONLY=<part of a board's name>` checks just the boards
//! whose names hold it (and prints every open connection), and
//! `ECAD_CORPUS_SKIP=<part>,<part>` skips those. A failing board is
//! printed as soon as it's checked.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ecad_core::kicad::{import_board, parse, BoardImport, SExpr};
use ecad_core::{Board, BoardCopper, Netlist};

/// Boards left out, with the reason. Empty: every board passes.
const LEFT_OUT: &[(&str, &str)] = &[
    (
        "Hydra-Designs__project-hydra-meshtastic-pcb__meshtastic-diy",
        KICAD_5,
    ),
    ("JaninaWibker__jdkbd__jade", KICAD_5),
    ("Miceuz__i2c-moisture-sensor__i2c-moist-sensor", KICAD_5),
    ("Miceuz__rs485-moist-sensor__rs485-moist-sensor", KICAD_5),
    ("RespiraWorks__Ventilator__pressure_XGZP6897A", KICAD_5),
    ("openeew__openeew-sensor__pcb", KICAD_5),
];

const KICAD_5: &str = "a KiCad 5 file (modules), K5";

/// KiCad's own pads on each net, read straight from the file: by net
/// name, the pads with that net and the pins (reference, pad name) they
/// are.
fn kicad_pads(root: &SExpr) -> BTreeMap<String, (usize, BTreeSet<(String, String)>)> {
    let mut nets: BTreeMap<String, (usize, BTreeSet<_>)> = BTreeMap::new();
    for footprint in root.children("footprint") {
        let reference = footprint_reference(footprint);
        for pad in footprint.children("pad") {
            let Some(net) = pad.child("net") else {
                continue;
            };
            // KiCad 6 to 9: (net 3 "/SDA"); KiCad 10: (net "/SDA").
            let name = net
                .atom(2)
                .or_else(|| net.atom(1).filter(|a| a.parse::<i64>().is_err()));
            if let Some(name) = name.filter(|n| !n.is_empty()) {
                let entry = nets.entry(name.to_string()).or_default();
                entry.0 += 1;
                let number = pad.atom(1).unwrap_or("").to_string();
                entry.1.insert((reference.clone(), number));
            }
        }
    }
    nets
}

/// A footprint's reference: KiCad 7+'s `property`, KiCad 6's `fp_text`.
fn footprint_reference(footprint: &SExpr) -> String {
    footprint
        .children("property")
        .into_iter()
        .chain(footprint.children("fp_text"))
        .find(|p| p.atom(1) == Some("Reference") || p.atom(1) == Some("reference"))
        .and_then(|p| p.atom(2))
        .unwrap_or("")
        .to_string()
}

/// eCad's pins on each net, by net name: (reference, pin number).
fn ecad_pins(import: &BoardImport, copper: &BoardCopper) -> BTreeMap<String, usize> {
    let netlist = Netlist::new(&import.drawing);
    let mut nets: BTreeMap<String, BTreeSet<(String, i32)>> = BTreeMap::new();
    for pad in &copper.pads {
        if let Some(net) = pad.net {
            nets.entry(netlist.nets[net].name.clone())
                .or_default()
                .insert((pad.reference.clone(), pad.number));
        }
    }
    nets.into_iter().map(|(n, pins)| (n, pins.len())).collect()
}

/// Placed parts and their pads: (reference, pad count), in order.
fn parts_and_pads(import: &BoardImport) -> Vec<(String, usize)> {
    let copper = BoardCopper::new(&import.drawing, &import.footprints);
    let mut by_part: BTreeMap<String, usize> = BTreeMap::new();
    for pad in &copper.pads {
        *by_part.entry(pad.reference.clone()).or_insert(0) += 1;
    }
    by_part.into_iter().collect()
}

fn board_of(import: &BoardImport) -> &Board {
    let page = import.drawing.board_page_index().expect("a board page");
    import.drawing.pages[page].board.as_ref().unwrap()
}

struct Checked {
    name: String,
    problems: Vec<String>,
    time: Duration,
}

/// Check one board's folder; each problem is one line.
fn check(dir: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    let read = |file: &str| std::fs::read_to_string(dir.join(file));
    let Ok(text) = read("board.kicad_pcb") else {
        return vec!["no board.kicad_pcb".to_string()];
    };
    // 1. It imports.
    let import = match import_board(&text, "board") {
        Ok(import) => import,
        Err(e) => return vec![format!("doesn't import: {e:#}")],
    };

    // 2. The designer's routing leaves nothing unrouted, with the pours
    //    as KiCad filled them (eCad's own fill is another question).
    let copper = BoardCopper::with_fills(&import.drawing, &import.footprints, Some(&import.fills));
    let unrouted = copper.unrouted();
    if !unrouted.is_empty() {
        let netlist = Netlist::new(&import.drawing);
        let mut nets: Vec<&str> = unrouted
            .iter()
            .map(|l| netlist.nets[l.net].name.as_str())
            .collect();
        nets.dedup();
        if std::env::var("ECAD_CORPUS_ONLY").is_ok() {
            for line in &unrouted {
                let (a, b) = (&copper.pads[line.pads.0], &copper.pads[line.pads.1]);
                eprintln!(
                    "  {}: {}.{} {:?} at {:.3?} to {}.{} {:?} at {:.3?}",
                    netlist.nets[line.net].name,
                    a.reference,
                    a.number,
                    a.layers,
                    (a.center.x, a.center.y),
                    b.reference,
                    b.number,
                    b.layers,
                    (b.center.x, b.center.y),
                );
            }
            for note in &import.notes {
                eprintln!("  note: {note}");
            }
        }
        let first = &unrouted[0];
        let (a, b) = (&copper.pads[first.pads.0], &copper.pads[first.pads.1]);
        problems.push(format!(
            "{} unrouted on {} nets ({}); first {}.{} at {:.3?} to {}.{} at {:.3?}",
            unrouted.len(),
            nets.len(),
            nets.iter().take(4).copied().collect::<Vec<_>>().join(", "),
            a.reference,
            a.number,
            (a.center.x, a.center.y),
            b.reference,
            b.number,
            (b.center.x, b.center.y),
        ));
    }

    // 3. Nets are KiCad's: every net KiCad has on two pins or more, on as
    //    many pins, and no others. (A net on one pin, if over several
    //    pads, needs no label: the pads join as one pin. Pins, not pads,
    //    since a custom pad comes in as a pad per shape.)
    let root = parse(&text).unwrap();
    let kicad: BTreeMap<String, usize> = kicad_pads(&root)
        .into_iter()
        .filter(|(_, (_, pins))| pins.len() >= 2)
        .map(|(net, (_, pins))| (net, pins.len()))
        .collect();
    let ecad = ecad_pins(&import, &copper);
    if kicad != ecad {
        let mut differ: Vec<String> = kicad
            .keys()
            .chain(ecad.keys())
            .filter(|n| kicad.get(*n) != ecad.get(*n))
            .map(|n| {
                format!(
                    "{n} {}/{}",
                    kicad.get(n).copied().unwrap_or(0),
                    ecad.get(n).copied().unwrap_or(0)
                )
            })
            .collect();
        differ.sort();
        differ.dedup();
        problems.push(format!(
            "nets differ (KiCad/eCad pins) on {}: {}",
            differ.len(),
            differ.into_iter().take(6).collect::<Vec<_>>().join(", ")
        ));
    }

    // 4. The unrouted board has the same parts and pads and no copper.
    match read("unrouted.kicad_pcb").map(|t| import_board(&t, "unrouted")) {
        Err(e) => problems.push(format!("no unrouted.kicad_pcb: {e}")),
        Ok(Err(e)) => problems.push(format!("unrouted doesn't import: {e:#}")),
        Ok(Ok(bare)) => {
            if parts_and_pads(&bare) != parts_and_pads(&import) {
                problems.push("unrouted has other parts or pads".to_string());
            }
            // The corpus takes out segments, arcs and vias; copper drawn
            // as shapes stays, so tracks from those are in both.
            // (A board with no closed outline is a box round what's on it,
            // so the two can sit apart: lined up by their first part.)
            let (routed, bare) = (board_of(&import), board_of(&bare));
            let apart = match (routed.placements.first(), bare.placements.first()) {
                (Some(r), Some(b)) => r.offset - b.offset,
                _ => ecad_core::Pt::ORIGIN,
            };
            let own = bare
                .tracks
                .iter()
                .filter(|t| {
                    !routed.tracks.iter().any(|r| {
                        r.layer == t.layer
                            && r.points.len() == t.points.len()
                            && r.points
                                .iter()
                                .zip(&t.points)
                                .all(|(a, b)| a.distance(*b + apart) < 1e-3)
                    })
                })
                .count();
            if own + bare.vias.len() > 0 {
                problems.push(format!(
                    "unrouted has {own} tracks, {} vias",
                    bare.vias.len()
                ));
            }
        }
    }
    problems
}

#[test]
#[ignore = "reads the corpus at ECAD_CORPUS; run in release"]
fn every_corpus_board_imports_and_its_routing_joins_up() {
    let Ok(corpus) = std::env::var("ECAD_CORPUS") else {
        eprintln!("ECAD_CORPUS isn't set; nothing to check");
        return;
    };
    let only = std::env::var("ECAD_CORPUS_ONLY").ok();
    let skip = std::env::var("ECAD_CORPUS_SKIP").unwrap_or_default();
    let skip: Vec<&str> = skip.split(',').filter(|s| !s.is_empty()).collect();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(Path::new(&corpus).join("boards"))
        .expect("ECAD_CORPUS has a boards folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("board.kicad_pcb").exists())
        .filter(|p| {
            only.as_ref()
                .is_none_or(|o| p.to_string_lossy().contains(o))
        })
        .filter(|p| !skip.iter().any(|s| p.to_string_lossy().contains(s)))
        .collect();
    dirs.sort();

    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let start = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(dir) = dirs.get(i) else { break };
                let begun = Instant::now();
                let problems = std::panic::catch_unwind(|| check(dir))
                    .unwrap_or_else(|_| vec!["panicked".to_string()]);
                let name = dir.file_name().unwrap().to_string_lossy().into_owned();
                let time = begun.elapsed();
                if !problems.is_empty() && !LEFT_OUT.iter().any(|(n, _)| *n == name) {
                    eprintln!("{name} ({time:.1?}): {}", problems.join("; "));
                }
                results.lock().unwrap().push(Checked {
                    name,
                    problems,
                    time,
                });
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by(|a, b| a.name.cmp(&b.name));

    let mut failed = 0;
    for r in &results {
        let left_out = LEFT_OUT.iter().find(|(n, _)| *n == r.name);
        if r.problems.is_empty() {
            if left_out.is_some() {
                eprintln!("{}: passes now; take it off LEFT_OUT", r.name);
                failed += 1;
            }
            continue;
        }
        match left_out {
            Some((_, why)) => eprintln!("{}: left out ({why})", r.name),
            None => failed += 1,
        }
    }
    let slowest = results.iter().max_by_key(|r| r.time);
    eprintln!(
        "{} boards, {} pass, {} left out, {failed} fail, in {:.1?} (slowest {} {:.1?})",
        results.len(),
        results.iter().filter(|r| r.problems.is_empty()).count(),
        results
            .iter()
            .filter(|r| !r.problems.is_empty() && LEFT_OUT.iter().any(|(n, _)| *n == r.name))
            .count(),
        start.elapsed(),
        slowest.map_or("", |r| r.name.as_str()),
        slowest.map_or(Duration::ZERO, |r| r.time),
    );
    assert_eq!(failed, 0, "{failed} corpus boards fail");
}
