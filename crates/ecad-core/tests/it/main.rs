//! Core's tests, one module to a file, linked as one program. The modules
//! share the process: a test that sets what can be set only once
//! (`tuning::set`) has a file of its own in `tests/`, as the
//! `pathfinder_…` ones do. `tests/common` has the boards they share.

#[path = "../common/mod.rs"]
mod common;

mod behind_library;
mod blind_vias;
mod blocks;
mod bus;
mod calc;
mod candidates;
mod corners;
mod cost;
mod cutouts;
mod dc;
mod dfm;
mod diff;
mod doubled_vias;
mod draw_track;
mod drawing_footprints;
mod engine_choice;
mod expand;
mod fab_checks;
mod format;
mod keepouts;
mod kicad_board;
mod kicad_corpus;
mod kicad_export;
mod layers;
mod maze_engine;
mod mcts;
mod moved_glue;
mod narrow_ends;
mod negotiate;
mod net_trade;
mod nudges;
mod pad_notch;
mod part_store;
mod polygon_pads;
mod pour_link;
mod push_route;
mod rematch;
mod reroute_hole;
mod return_paths;
mod rip_up;
mod schematic;
mod settle;
mod shared_pour;
mod shove;
mod sketch_pair;
mod small_vias;
mod spare_copper;
mod square;
mod stacked_pads;
mod starter_library;
mod suggest_trial;
mod swaps;
mod teardrops;
mod trim_overlaps;
mod tune_lengths;
mod variants;
