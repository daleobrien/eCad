# eCad

Rust/GPUI schematic + PCB editor (port of a removed Swift app). `make check`
must pass with no warnings: `cargo fmt`, `clippy -D warnings`, tests.

## Rules

- Follow the stage order in `docs/roadmap.md`. Open: `docs/refactor_plan.md` (F).
  Finished plans are deleted; leftovers go in the roadmap's Later list.
- Routing changes are measured with the eval, as `docs/evals.md` says.
- Add an entry per step to the progress log in `docs/rust-port-plan.md`.
- A new saved field: update `docs/file-formats.md`, bump the format revision,
  add a fixture in `crates/ecad-core/tests/fixtures` and a test in `tests/it/format.rs`.
- Panels follow `docs/panel-design.md`.
- User-facing changes go in `docs/using.md` (parts library: `docs/library.md`).
- Every module starts with a `//!` doc saying what it holds; keep it accurate
  and write one for new files. That is the source map, not this file.
- Ignore `build/`, `eCad.app` (from `make app`).

## Layout

- `crates/ecad-core/` — UI-free: model (`model/`), geometry, file formats
  (`document.rs`; shapes copies share, saved once, in `part_store.rs`;
  `file_mark.rs` tells a file changed by something else),
  netlist, board and copper, routing, checks, exports. Tested (`tests/it/`
  is one program of modules). In `src/`, a folder a layer, in order: `base/`, `data/`,
  `reading/`, `finish/`, `routing/`, `checking/`, `jobs/`. A module uses its own layer and
  those before it (`tests/it/layers.rs`), and is named without the folder: `crate::pour`
  is `finish/pour/`. Names of core's files below leave the folder out too.
- `crates/ecad-app/` — the GPUI app (binary `ecad`). `main.rs` has actions
  and keys; `windows.rs` opens each file in a window of its own and places it; `sheet_view/` is the editor (one `SheetView`, split by
  feature; `state/` has its fields in groups, a file each, changed only by their methods (`schematic` and `pcb` what's picked and dragged, `typing`, `ink`, `panels`, `menus`, `routing`, …), and what one card alone keeps is in that card's file; `tool.rs` is the tool in hand, `history.rs` has `edit`, the way to
  make a change as one undo step, `leaving.rs` saves or asks before a drawing is left, `canvas_scene.rs` gathers what's drawn); `render/` paints; `toolbar/` is pure and tested. Small `*.rs`
  files at the top keep UI choices in the state folder (`*.txt`). `fonts.rs`
  has the fonts built in (`docs/adding-fonts.md`), `problems.rs` what went wrong with no window to say so (`sheet_view/messages.rs` has the bar), `prompt.rs` the questions
  asked in the window where the system has no dialog.
- `crates/ecad-eval/` — the routing eval (binary `ecad-eval`): KiCad corpus
  boards routed by each router and judged, a JSON line each (a file per
  command in `src/commands/`); `compare`
  sets two runs side by side (`score.rs`, `compare.rs`) and `baseline`
  writes `baseline.json` (`docs/evals.md`, E1–E3); `split`
  deals the boards into `splits.json` (held-out, train, quick, core;
  `split.rs`), which `run --split` runs; `tune` tries a knob's values
  (`tune.rs`), its looks at held-out in `tuning.md`; `cases` routes small
  boards with known answers (`src/cases/`, E4; drawn in `cases/*.txt`,
  failures known in `cases/known.txt`), no corpus needed; `maps.rs` makes
  the demand maps the `maze-…` routers give Maze (D1); `designed` lays the designer's own copper, `neat` measures a run's kept boards again (N1), and `kicad` writes them as KiCad boards, for `scripts/kicad_judge.py` to judge beside Freerouting's; `cross-trials`,
  `improve-more`, `clear`, `breed`, `breed-none` and `thorough` are from breeding boards (G1, G2, G5).
- `crates/ecad-library/` — makes most of `Library/` from `lists/`: chips and headers from
  `parts.txt` and `packages.txt`, boards and modules from `boards.txt` and `board_packages.txt`, everything else
  (sockets, parts on legs, sensors) from `everyday.txt` and `everyday_packages.txt`: after changing a list,
  `cargo run -p ecad-library -- build` (a test fails otherwise). `package.rs` draws
  footprints, `board.rs` whole boards', `part.rs` symbols, `symbol.rs` those drawn line by line in `symbols.txt`, `header.rs` pin headers. `tests/sample.rs` checks `Samples/xiao-weather`; `carrier.rs` puts parts on a sheet and a board from code. Never edit a file it makes.
- `crates/ecad-examples/` — makes and checks the example boards, kept in a repo of their own
  (`docs/examples.md`): `draw` from `recipes/*.txt` (read by `recipe.rs`; `sheet.rs` lays out the sheet, `place.rs` places the parts, `joints.rs` squares off sharp joints once it's routed), `build` their pictures and `index.json`, `check`; and `cover`, the README's picture (`make cover`, `cover.rs`).
  `Samples/` has copies of those built into the app. The app gets them with `examples.rs`
  and shows them with `sheet_view/examples_picker.rs`; the list is read by `ecad-core`'s `examples.rs`.
- `crates/ecad-api/` — eCad with no window (used as in `docs/server.md`):
  `Api::call(Command)`; the command list in `command.rs` makes the enum,
  the replies and the OpenAPI spec (`spec.rs`). After changing a command
  or reply: `cargo run -p ecad-server -- spec` (a test fails otherwise).
  `session.rs` changes a drawing (`change`, `step`), `routing.rs` has the
  route jobs and laying, `editing/` the edits (`edit_args.rs` their
  arguments; `copper.rs` the ids and keys they take), `stepping.rs` undo
  and redo.
- `crates/ecad-server/` — the server's binary: `spec`; `mcp` (`mcp/`,
  JSON-RPC over stdio; `waits.rs` is `job_wait` on its own threads,
  `large.rs` replies too big to send); `http` (`http/`, axum: `guard.rs` checks,
  `handler.rs` routes); `call` (`cli.rs`, for CI). `options.rs` takes
  `--root` and `--library`; `run.rs` runs a command by name for all three.
- `web/` — the page eCad runs in as WebAssembly; `make web` builds it into
  `build/web`, `make serve-web` serves it. There, use
  `web_time::Instant`, not `std`'s; share work out with `threads::Team`
  (`ecad-core`), never `std::thread`, and take a lock the page's thread also
  takes with `threads::lock`. `ecad-package serve` sends the headers threads need, and `_headers` does on
  Cloudflare; `make deploy-web` publishes `build/site` (`web/wrangler.jsonc`). In
  `ecad-app`, `workers.rs`, `allocator.rs`, `hypot.rs` and `web_page.rs` (the page's
  files, dialogs and crashes, with `web/files.js`) are only for the web. Read and write files
  with `ecad_core::disk`, and ask for them with `file_dialogs.rs`, never `std::fs`
  or GPUI's prompts: a browser has neither.
- `.pipe/` — the Linux jobs our own machines on AWS run for a push to main or a
  pull request (`src/main.rs`): core tests on x86 and ARM, and `make web`.
  Its own workspace, on stable Rust. `.github/workflows/build.yml` runs as well,
  and puts the Linux and Mac packages (`make linux`, `make macos`) of each push to main
  on the GitHub release `latest`, and the web app at ecad.do.id.au.
- `crates/ecad-font/` — makes the silkscreen's stroke font, `ecad-core/src/data/silk/glyphs.rs`,
  from NewStroke, fitting arcs to it (`fit_arcs.rs`); `silk/font.rs` lays text out.
- `scripts/record_routing.swift` films the app clearing and routing 36Keys (`make record-routing`).
- `scripts/aws/` — `eval_ec2.sh` runs `ecad-eval run` on an EC2 spot box
  (Melbourne first) and pulls the results home (E1c); `lib/` from sarm.
- `crates/ecad-package/` — packs a Linux build for `make linux` (`linux.rs`), with the
  `.desktop` file, file types and `install.sh` in `Resources/linux/`; and for the web, `library` packs `Library/` into one file,
  `site` names the site's files after their contents and `serve` serves the build here.
- `Library/` — parts (`.ecadpart`), footprints in folders in `Library/Footprints`, found by name alone (`footprints.rs`), so no two share one; what isn't ours is in
  `LICENSES.md`. `ecad-core/tests/it/starter_library.rs` checks them all. `library_update.rs`
  (`ecad-app`) brings the user's own library up to date from it, as `starter_library/` (`ecad-core`) works out.
- `Resources/` — macOS bundle `Info.plist` and icon (`eCad.icns`, drawn from
  `eCad-icon.svg`, and `eCad-icon-small.svg` for 16 and 32 px).

## Names that don't say where they live

- Routing: `topo/` (the new router's map), `engine/` (engines: Topological,
  Maze, PathFinder in `negotiate.rs`, Best of all in `best.rs`; `neck.rs` narrow ends at tight pads, `small_via.rs` the board's smallest via where nothing else gets through (when the Route card's Vias says so: `Board::small_vias`, never saved), `memory.rs` searches that found no way, remembered so they aren't made again, `overlap.rs` a via in pads overlapping on opposite faces, `share.rs` a route ended at its net's via to save one,
  `cost.rs` what a routing costs, `along.rs` a route by a given way),
  `request/` (one connection asked for, and `why.rs`, why it can't be routed), `suggest/`
  (Suggest, Compare's `candidates`, whose ways run at once in `crew.rs`, hard connections tried ahead on idle threads in `run_ahead.rs`, Sketch, Paint, rip-up, bus, tree search,
  push fallback, `mend.rs` what a way left open, or cut from a pour, routed after it (last, taking up its own routes), `rematch.rs` routes laid again to match changed options, `shared_pour.rs` pads that share a via into their pour,
  `job.rs` the jobs the Route and Improve buttons and the server run, `improve/`
  swaps and reroutes tried over and over, kept when the whole board scores
  better, its tries made ahead on other threads by `ahead.rs`; `shorten.rs` in it is Shorten Tracks, without the swaps;
  `thorough.rs` the Route button's run: Route, Improve, then breeding (`population.rs`), held to a `scope.rs`;
  `swap_all.rs` Swap all, `turns.rs` the last pass, needless turns taken out of what a run hands over, after `spare.rs` takes off copper the board can do without (a pour joins it) and before `neaten.rs` slides pieces and flips bends to look better for nothing (N2; `neaten/bundle.rs` lays routes again in bundles, for Looks: neater, N5), `worth.rs` which suggested swaps leave the whole board better),
  `laid/` (routes laid, reflow; `settle` after a move; the record saved is `laid_route.rs`), `shove/` (push and shove; its Design Check is `checks/shoved.rs`),
  `band/` (rubber band; the saved choice of 45°, arcs and so on is `track_style.rs`; `arcs.rs` makes room for arcs at its bends, which `corners.rs` draws), `clearance/` (the `Router`: the board's copper and rules, and what's in the way), `route/` (click routing: the steps and laying a `Router` does), `copper_index/` (`rows.rs` which cells of a grid are near copper, `marks.rs` what copper differs between two boards).
- A new via's size: `Board::new_via` in `fab.rs` (who makes the board, and the least they'll make).
- Routing's prices and limits: `tuning.rs` (`tuning::current()`, E3a);
  `ecad-eval --settings` changes them for a run.
- Copper's room cut out of a layer's free space or a pour, keeping what a route didn't change: `cutout.rs`.
- A pour's corners rounded and thin places dropped: `pour/rounding.rs`; its edges made smoother to look at, not while routing: `pour/smooth.rs`; the thin necks that stay because they join something: `pour/necks.rs`; its dead copper: `pour/dead.rs`.
- Where a reference goes when its footprint places none: `reference_spot.rs`, for the board view, the Gerbers and the examples' pictures.
- Tracks expanded into free space, for looks: `expand.rs` (the app works it out with the pours, in `sheet_view/pours.rs`).
- How neat tracks look: `neat.rs` (N1), its weights in `tuning.rs`; `suggest/improve/play.rs` is what could move for nothing.
- LCSC numbers in the BOM: `gerber/lcsc.rs`, its dated table `gerber/lcsc.txt`.
- Library search: `part_search.rs` (what a part is found by, and plain passives offered with the value typed), shown by `sheet_view/library_search.rs`.
- Copying parts from one drawing to another: `clip.rs` (the text on the clipboard, and what pasting it changes), used by `sheet_view/clipboard.rs`.
- Edits the app and the server share: `placement_edit.rs` (move, turn, flip,
  delete by id), `part_edit.rs` (a part's fields), `draw_track.rs` (a drawn
  track), `net_props.rs` (nets and classes). `own_pad.rs` takes a track that goes round a pad of its own net into it, for the finish (`square_entry.rs`) and a run's last pass (`turns.rs`). `net_trade.rs` is two pins trading nets on the sheet, for a pin swap (`swaps.rs`), and `part_change.rs` a part changed for another in its place (chosen in `sheet_view/part_picker.rs`). `corners.rs` rounds tracks' corners (after `square_entry.rs` has them meet pads and vias square) and
  `teardrop.rs` adds teardrops and fills sharp wedges (found by `wedge.rs`, which Design Check's acid traps use too), both worked out, never saved; `arc_path.rs` is a path with true arcs. `pad_polygon.rs` adds up and grows polygon pads' outlines
  (KiCad's custom pads, read by `kicad/custom_pad.rs`; copper a footprint only draws is `kicad/artwork.rs`). `random.rs` is chance
  that repeats, from a seed. `track_electrical.rs` is a track's resistance, impedance and the rest
  (shown by `sheet_view/electrical_card.rs`). `fast_hash.rs` is the quick map routing looks things up in. `fnv.rs` hashes fingerprints
  saved in files and the keys the server hands out.
- Schematic stage names: blocks and variants (S6), `text_form.rs` (S8),
  `dc.rs` live values (S9), `knowledge.rs` (datasheet facts),
  `interface.rs` (ports).
- App: the Route activity's buttons are in `sheet_view/route_actions.rs` (the Actions card); the Route button and its choices are `sheet_view/route_button.rs`
  (kept by `route_choice.rs`); its runs are `candidates_card.rs` and `improve_card.rs`.
- App: clicking again in one place on the board, through all that's there, is `sheet_view/click_through.rs`.
- App: the handle that turns a footprint to any angle is `sheet_view/turn_drag.rs`.
- App: which pins can swap is chosen in the Pins card (`sheet_view/pins.rs`), in the column `sheet_view/swap_column.rs` draws; the swaps found are `swap_card.rs`.
- The user's own text on the board, printed on it: `board_text.rs` (not `draft.rs`, a footprint being drawn, never made), its tool and details `sheet_view/board_text.rs`.
- App: the kind of text the Aa buttons place is `text_shape.rs`, picked in their menu, `sheet_view/text_menu.rs`. The toolbar's layer button and its menu are `sheet_view/layer_menu.rs`.
- App: the menus are `menus.rs`, and `sheet_view/menu_button.rs` where there's no menu
  bar; text a browser sends is `sheet_view/text_input.rs`.
- App: Cmd-K is `commands_index.rs` + `sheet_view/command_palette.rs` (`overlay.rs` is what it shares with the examples);
  activities and floating palettes are `activity.rs`, `palettes.rs`,
  `sheet_view/activity_bar.rs`, `sheet_view/palette_view.rs`.
- App: the board's colour themes are `board_theme.rs`, and the schematic's `sheet_theme.rs`, both picked in
  `sheet_view/theme_menu.rs`, shown on `render/theme_sample.rs` and `render/sheet_sample.rs`. The Layers
  activity's cards are `view_card.rs`, `layers_panel.rs` and `board_card.rs`;
  Pours' are `pours_panel.rs` and `pour_card.rs`.
