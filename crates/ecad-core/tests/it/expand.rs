//! Tracks expanded on the sample boards: whatever they grow to keeps every
//! net's gap from every other's copper, and is in the Gerbers.

use std::collections::HashMap;
use std::path::PathBuf;

use ecad_core::document::load_drawing;
use ecad_core::expand::{self, FILL, WIDE};
use ecad_core::footprint::Footprint;
use ecad_core::geometry::{segment_distance, Pt};
use ecad_core::gerber::manufacturing;
use ecad_core::model::Drawing;
use ecad_core::pour::fill_board;
use ecad_core::rules::NetLimits;
use ecad_core::{footprints, BoardCopper, Netlist};

fn sample(name: &str, by: f64) -> (Drawing, HashMap<String, Footprint>) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = root.join(format!("Samples/{name}/{name}.ecad"));
    let mut drawing = load_drawing(file).unwrap();
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap().expand_tracks = by;
    let footprints = footprints::for_board(&drawing, Some(&root.join("Library")));
    (drawing, footprints)
}

fn sides(points: &[Pt]) -> Vec<(Pt, Pt)> {
    let n = points.len();
    (0..n).map(|i| (points[i], points[(i + 1) % n])).collect()
}

/// Every side of what's added to `name`'s tracks, measured against all that
/// isn't on its net.
fn keeps_every_gap(name: &str, by: f64) {
    let (drawing, footprints) = sample(name, by);
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_ref().unwrap();
    let fills = fill_board(&drawing, &footprints);
    let limits = NetLimits::new(&drawing, &Netlist::new(&drawing), board);
    let copper = BoardCopper::with_fills(&drawing, &footprints, Some(&fills));
    let made = ecad_core::corners::for_board(board, &copper, &limits);
    let copper = made.map_or(copper, |f| f.copper);
    let nets = copper.net_of_group();
    let grown = expand::for_drawing(&drawing, &footprints, &fills);
    assert!(!grown.is_empty());
    let edges = |shapes: &[Vec<Vec<Pt>>]| -> Vec<(Pt, Pt)> {
        shapes.iter().flatten().flat_map(|c| sides(c)).collect()
    };
    let all: Vec<_> = grown.iter().map(|g| edges(&g.shapes)).collect();
    for (i, own) in grown.iter().enumerate() {
        let gap = |other| limits.gap_between(own.net, other);
        for &(a, b) in &all[i] {
            let clear = |apart: f64, least: f64, what: &str| {
                assert!(apart >= least, "{name}: {what} {apart} at {a:?}");
            };
            for (t, track) in copper.tracks.iter().enumerate() {
                let net = copper.net_of_track(t);
                if track.layer == own.layer && net != own.net {
                    for w in track.points.windows(2) {
                        let apart = segment_distance(a, b, w[0], w[1]) - track.width / 2.0;
                        clear(apart, gap(net), "track");
                    }
                }
            }
            for (p, pad) in copper.pads.iter().enumerate() {
                let net = nets.get(&copper.group[p]).copied();
                if (pad.unplated || pad.has_layer(own.layer)) && (net.is_none() || net != own.net) {
                    let least = limits.gap_by_pad(own.net, net, pad.clearance);
                    clear(pad.exact_distance_to_segment(a, b), least, "pad");
                }
            }
            for (v, via) in copper.vias.iter().enumerate() {
                let net = copper.net_of_via(v);
                if via.on(own.layer) && net != own.net {
                    let apart = segment_distance(a, b, via.at, via.at) - via.diameter / 2.0;
                    clear(apart, gap(net).max(limits.fab.via_gap), "via");
                }
            }
            for (p, q) in sides(&board.outline) {
                clear(segment_distance(a, b, p, q), limits.fab.edge, "edge");
            }
            for fill in &fills {
                if fill.layer == own.layer && fill.net != own.net {
                    for (p, q) in edges(&fill.shapes) {
                        clear(segment_distance(a, b, p, q), gap(fill.net), "pour");
                    }
                }
            }
            for (j, other) in grown.iter().enumerate().take(i) {
                if other.layer == own.layer && other.net != own.net {
                    for &(p, q) in &all[j] {
                        clear(segment_distance(a, b, p, q), gap(other.net), "expanded");
                    }
                }
            }
        }
    }
}

#[test]
fn wide_tracks_keep_every_gap() {
    keeps_every_gap("xiao-weather", WIDE);
}

#[test]
fn wide_tracks_keep_every_gap_among_pours() {
    keeps_every_gap("breadboard-supply", WIDE);
}

#[test]
fn tracks_that_fill_keep_every_gap() {
    keeps_every_gap("breadboard-supply", FILL);
}

#[test]
fn the_gerbers_have_them_and_nothing_else_changes() {
    let files = |by: f64| {
        let (drawing, footprints) = sample("xiao-weather", by);
        manufacturing(&drawing, &footprints, "t").unwrap().files
    };
    let (plain, wide) = (files(0.0), files(WIDE));
    let regions = |text: &str| text.matches("G36").count();
    for ((name, before), (_, after)) in plain.iter().zip(&wide) {
        if name == "t-F_Cu.gbr" {
            assert!(regions(after) > regions(before));
        } else if !name.ends_with("_Cu.gbr") {
            assert_eq!(before, after, "{name}");
        }
    }
    let (drawing, footprints) = sample("xiao-weather", 0.0);
    assert!(expand::for_drawing(&drawing, &footprints, &[]).is_empty());
}
