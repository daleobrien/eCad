# eCad — Rust + GPUI port and progress log

The port from Swift to Rust and GPUI is finished, and the Swift sources are
no longer in the repository. This page keeps the decisions that still hold
and the dated progress log, which carries on for all work since. What's done
and what's left is in [`roadmap.md`](roadmap.md); how the files look is in
[`file-formats.md`](file-formats.md). The port's phases (0–9, named in the
early log entries) and the other finished plans the log names are in git
history.

## Decisions

- **`ecad-core` has no UI.** The model, geometry, netlist, checks and formats
  are there and unit-tested; `ecad-app` owns windows, drawing and input.
- **The file format is our own.** It isn't bound to what Swift's `Codable`
  wrote; version 1, the Swift app's camelCase files, is migrated on load.
- **Nightly toolchain.** GPUI tracks recent nightly; `rust-toolchain.toml`
  names the one day's in use.
- **GPUI is pinned to an exact version** (in `Cargo.toml`): its API is
  pre-1.0, and minor releases rename things.

## Progress log

Entries up to 2026-12-19 are in
[`progress-log-2026-12-19.md`](progress-log-2026-12-19.md), and from then to
2027-01-01, before this refactor's, in
[`progress-log-2027-01-01.md`](progress-log-2027-01-01.md).

### 2027-01-01 — F1: core's tests in one program, and today's behaviour recorded

- `ecad-core/tests/*.rs` are modules of `tests/it/main.rs`, so core's tests link
  3 programs, not 54. `pathfinder_early.rs` and `pathfinder_left_out.rs` stay
  apart, as each sets `tuning`. `tests/common` and `tests/fixtures` haven't moved.
  The same 1292 tests by name before and after, 3 of them ignored.
- `sheet_view/input_tests.rs`: 51 tests of what takes an event, for F4: Esc and
  Return through `on_key`, presses through `on_mouse_down` and
  `board_mouse_down`, and moves. `ExamplesPicker::new` is `pub(super)` for them;
  nothing else in the app changed.
- Routing to compare with: `evals/refactor-before-cases` (310 lines) and
  `evals/refactor-before` (`quick`, 81 lines, `ac54ada`; the plan, now in git history,
  has the commands). One was killed by the clock and won't repeat
  (`UzixLS__zx-sizif-128__sizif128` `improve`). The cases run twice gave the
  same copper.
- `cargo build -p ecad-app` (debug) after adding a comment line near the top of a
  file: `ecad-core/src/geometry.rs` 3.6 s, `suggest/mod.rs` 3.4–4.2 s,
  `ecad-app`'s `sheet_view/input.rs` 2.0 s (a comment at the end, which moves no
  line: 3.2 s, 3.0 s, 1.5 s). Rough: the machine was shared (load about 4), each
  was tried twice, and an edit to code may cost more than a comment.
- No saved field. No change in what eCad does.

### 2027-01-01 — F2a: layers in `ecad-core`, held by a test

- `tests/it/layers.rs`: `LAYERS` puts each of core's 115 modules in one of seven
  layers (Base, Data, Reading, Finish, Routing, Checks, Jobs), and the test fails
  on a module left out, a name that's no module, a link to a later layer that
  isn't in `EXCEPTIONS`, and an exception no longer needed. It says the file,
  line and both layers.
- It reads the source from `lib.rs` down, without comments, text or
  `#[cfg(test)]` code: `crate::…`, groups over several lines, `super::…` that
  climbs to the top, and names `lib.rs` passes on (`crate::Drawing` is `model`).
  A path it can't follow fails too. Methods called on a value aren't seen.
- 33 links, 50 references, go the wrong way, and are the exceptions. The
  plan has the count for each step.
- No saved field. No app or core code changed. Tests: 8 of the reader and the
  rules on small sources, and the one of the crate itself.

### 2027-01-01 — F2b: saved types in the Data layer

- Types saved in a drawing are now in the layer that saves them, moved as they
  were: `Style` in `track_style.rs`; `LaidRoute`, `LaidLeg`, `Wrap`, `Anchor`,
  `PadRef`, `fingerprint`, `Board::routed_tracks` and
  `Board::forget_pinned_routes` in `laid_route.rs`; `Fab`, `FabLimits` and the
  rest of `rules/fab.rs` in `fab.rs`; `Fact` and `What` in `model/fact.rs`;
  `NetColours` in `model/net_colours.rs`; `Swapped` in `model/swapped.rs`.
- What works with them stays where it was: `Style::ways` in `band`,
  `Fact::describe` in `knowledge`, making and laying records in `laid`. Each old
  path (`band::Style`, `rules::Fab`…) still works by `pub use`, so the
  app, server and eval didn't change.
- `tests/it/layers.rs`: the 9 exceptions for F2b are gone, 24 left; `fab`,
  `laid_route` and `track_style` are in Data.
- No saved field, and no change to what's written. Tests: no new ones;
  `laid/tests.rs` names its own imports. The routing cases' copper is the same
  as before.

### 2027-01-01 — F2c: what a check finds, in the Reading layer

- `findings/` holds `Problem` (was in `board_copper`), `Rule` and `Fix` (were in
  `checks`), moved as they were, so `board_copper`, `copper_index`, `lengths` and
  `knowledge` report problems without using `checks`. `checks::Rule`,
  `checks::Fix` and `board_copper::Problem` still work by `pub use`, so the app,
  server and eval didn't change.
- `Board::via_problems` is in `board_copper.rs`, still a method. The keep-outs'
  check is `checks/keepout.rs`, the `Keepout` type staying in `keepout.rs`:
  `keepout::problems` is now `checks::keepout::problems`, and its two callers
  (`checks`, `suggest/breaks.rs`) say so. `layer_bit` is in `board.rs`.
- `tests/it/layers.rs`: the 8 exceptions for F2c are gone, 16 left; `findings` is
  in Reading.
- No saved field. Problems' keys, messages and fix hashes are the same, so
  waivers still hold. Tests: no new ones; the two of `Fix` alone are in
  `findings/tests.rs`.

### 2027-01-01 — F2d: shapes and silkscreen in earlier layers

- `outlines.rs` and `cutout.rs` were `pour`'s, and are in Base, moved as they
  were: `footprint`, `pad_polygon`, `topo` and `kicad` use them with no `pour`.
  `outlines` also has what's asked of a closed line: `ring_area`, `ring_holds`,
  `piece_area` and `piece_contains`.
- `poured.rs` (Reading) holds `Fill`, so `board_copper` takes a pour's copper
  without using `pour`, which fills it. `outline_of` is in `board.rs`.
- `silk/` (Data) holds the stroke font (`font.rs`, and `glyphs.rs`, not a byte
  changed), `silk_pen`, `SILK_MARGIN`, and what flattens a footprint's drawing
  (`drawing.rs`: `styled_polylines`, `silk_paths`, `silk_fill`), all from
  `gerber` but `silk_pen`, from `reference_spot`.
- `pour::Fill`, `pour::piece_contains`, `pour::outline_of`,
  `gerber::silk_strokes`, `gerber::styled_polylines` and the other public
  paths still work by `pub use`, so the app, server, eval and examples didn't
  change. `ecad-font` is now given `silk/glyphs.rs` (`docs/adding-fonts.md`).
- `tests/it/layers.rs`: the 7 exceptions for F2d are gone, 9 left.
- No saved field. The manufacturing files, PDF and first SVG page of the four
  `Samples` are the same, byte for byte. Tests: no new ones;
  `dashed_silk_is_split_into_dashes` is in `silk/drawing.rs`.

### 2027-01-01 — F2e, first half: no link in core goes the wrong way

- `clearance/` (Reading) holds `Router` and `Start`, from `route`: the board's
  copper and rules, what's in the way of a track or via, and the gap each needs.
  `corners`, `own_pad`, `square_entry`, `teardrop` and `trim` use it with no
  `route`. `Router`'s fields are still private.
- `route` keeps a second `impl Router`: `step`, `guide`, `lay` and `too_near`,
  which ask by `copper()`, `index()` and `limits()`. `route::Router` and
  `route::Start` still work by `pub use`.
- `check_shove` is in `checks/shoved.rs`, as `checks::check_shove`: `shove` can't
  pass on what a later layer has, so its three callers (`suggest/push.rs`,
  the app's `shove_route.rs`, `tests/it/shove.rs`) say so.
- `TOLERANCE` is in `geometry.rs`, and a bus's `WIDTH`, `name_centre` and
  `name_box` in `primitive/bus.rs`; `netlist` and `bus` still have them by
  `pub use`.
- `tests/it/layers.rs`: the last 9 exceptions are gone. The list is kept, empty,
  and still works. Routing won't be a crate of its own: a rebuild after an
  edit in core takes 3–4 s as it is.
- No saved field. Tests: no new ones; 10 of `route/tests.rs` are in
  `clearance/tests.rs`, and one of `bus.rs` in `primitive/bus.rs`.

### 2027-01-01 — F2e, second half: a folder for each of core's layers

- `crates/ecad-core/src` has `base/`, `data/`, `reading/`, `finish/`, `routing/`,
  `checking/` and `jobs/`, with every module moved into its layer's. Each has a
  `mod.rs` saying what it holds and which layers it may use. Checks' is
  `checking/`, as `checks` is a module in it.
- The folders are private, and `lib.rs` passes on all that's in them
  (`pub use base::*`), so `crate::geometry` and `ecad_core::geometry` are as they
  were, and a module private to the crate still is. In the moved files only six
  lines changed, in four files of `suggest/improve/`, from `pub(in crate::suggest…)` to `pub(in crate::jobs::suggest…)`:
  Rust reads those before it knows what's passed on.
- `tests/it/layers.rs`: a module's layer is the folder it's in, so the table of
  modules is now only the order of the layers. It follows `crate::base::x` and
  `super::x` within a folder, and fails on a folder that's no layer, a name in two
  layers, a whole folder being used, and anything but modules in a layer's `mod.rs`.
- Paths in `CLAUDE.md`, the docs and the skills say the folder.
- No saved field. Tests: `reads_through_the_folders` and
  `says_what_is_in_no_one_layer` are new.

### 2027-01-01 — F3, first half: the editor's three groups guard their fields

- `state_groups.rs` is gone. `sheet_view/state/` has a file for each group:
  `file.rs` (`DrawingFile`), `routing.rs` (`Routing`) and `board_view.rs`
  (`BoardView`, the `pcb` field). Their fields are private, so only their own
  methods change them.
- Fields that change together do so in one method. Of a file: `opened`, `saved`,
  `saved_at`, `reloaded`, `put_aside` and `put_back`. Of routing: `begin_job`,
  `stop`, `dismiss_suggestions`, `choose_engine`, `take_up_sketch`, `time_note`.
  Of the board: `press`, `put_down`, `look_away`, `unpick_all`, `begin_drag`,
  `drag_recorded`, `end_drag`, `toggle_solo`.
- `SheetView` lost the methods that only touched a group, such as
  `stop_routing` (now `routing.stop()`), `would_lose_changes` and
  `dismiss_candidates`.
- What has a type and file of its own (the candidates, Improve, the route going,
  the ghosts of a nudge and a reflow, Arrange's settings) is handed out whole.
- No saved field. Tests: no new ones; they use the same methods, and a few
  kept for tests (`test_engine`, `forget_press`).

### 2027-01-01 — F3, second half: the rest of the editor's fields in groups

- `SheetView` has 46 fields, from 91. New in `sheet_view/state/`, their fields
  private: `Schematic` (what's picked, pointed at and dragged, and the wiring that
  follows), `Typing` (the field typed into, and the caret), `Ink`, `Panels` (with the
  palettes), `Menus`, `Looks` (colour themes and shades), `PageViews` and `Previews`
  (Annotate, Find and Replace, a pin table). `Hand` in `tool.rs` is the tool and Pan.
- What one card or bar alone keeps is a struct in its own file, private to it:
  `DesignCheck`, `ConnectionsCard`, `Stitching`, `PinMenu`, `SwapMenu`, `ThemeMenus`,
  `MessageBar`, `MiniToolbar`, `Copying`, `RecentCommands`, `Toolbars`, `WindowState`
  and three notes. `Timeline` has the branches, and `LibraryEdit` whether closing it asks.
- Fields that change together do so in one method, such as `schematic.look_at`,
  `schematic.clear`, `hand.step_back`, `panels.open` and `panels.drag_to`.
  `DraftSettings` is gone, into `Ink`.
- Text a browser is composing is only kept in the web app and tests, so its lint
  `allow` is gone.
- No saved field. Tests: no new ones; they use the same methods, and a few kept for
  tests (`pan_with_tool`, `dock_all`, `test_offer`).

### 2027-01-01 — F4, the app's half: what takes a click or a key, in short lists

- `on_key`, `on_mouse_move`, `press`, `board_mouse_down` and `board_mouse_move` were
  each one long list of "if this is going on, it takes the event". Each part is now a
  method that says whether it took it, and the function is the list of them, in the
  same order. Where a part does something and lets the event go on, a comment says so.
- New files: `keys.rs` (`on_key`, its `KeyPress`, and a part for each thing that takes
  keys) and `sheet_drag.rs` (`drag_on_sheet`, what a move does to each `Drag`).
  `BoardPress` in `board_input.rs` is what the parts of a press on the board share.
- No change to what a click, a move or a key does.
- No saved field. Tests: 26 more in `input_tests.rs`, passing before the split and
  after: the Route tool's keys, ⌘ with a fix, candidates or Improve, Tab, Page Up and
  Down, ⌥⌘F, V, the board's and the sheet's other keys, each board tool's press and move,
  double-clicks and Shift on the board, a keep-out's corner, a via on the selected
  track, and each kind of drag.

### 2027-01-01 — F4, core's half: making files, checking facts and reading KiCad, a part at a time

- `manufacturing` is the list of files in order, and `Job` has a method for each
  kind: copper, mask, paste, silkscreen (`Silk`, its two faces), edge, drill,
  positions, parts list, fabrication notes. `Assembled` is a part as the positions
  and the parts list both need it.
- `knowledge::problems` goes through the parts with facts (`Knower`) and their pins
  (`KnownPin`), which has a method for each kind of fact: `capacitor`, `pull`,
  `rated` and `supply`. `Sheets` is what they ask of the whole schematic.
- `import_schematic` hands each item to `Import`, with a method for each kind.
- The longest of the new functions is 63 lines.
- Nothing that comes out changed: compared before and after on 80 drawings (the
  samples, the format fixtures and the example boards), as they are and altered to
  reach every kind of file and fact, and on 87 KiCad schematics.
- No saved field. Tests: no new ones.

### 2027-01-01 — F5: CLAUDE.md is rules and layout

- `CLAUDE.md` is 66 lines, from 152: the rules, a line or two per crate and folder, core's layers and where the editor's state lives. The source map is each module's `//!` doc (`git grep -m1 '^//!' -- '*.rs'`).
- Notes that were only there moved into their files' `//!` docs, with "words used in the app" lines in `sheet_view/mod.rs`, `routing/mod.rs` and `jobs/suggest/mod.rs`. Only doc comments changed in `.rs` files.
- `ecad-finish-step` no longer asks for a map to be added to: `CLAUDE.md` changes for a new crate, layer or rule.
- This log's entries from 2026-12-20 to before F1 moved to `progress-log-2027-01-01.md`, as they were.
- No saved field. Tests: `make check`'s, by `check.sh`.

### 2027-01-01 — The refactor plan is finished (F1–F5)

- The finished code routes as it did: `quick` on `route`, `pathfinder` and `improve`, 80 of 81 lines comparable, no copper, status or way differs from the run before F2 (`evals/refactor-before`, `evals/f4`). The other, sizif128's `improve`, was killed by its time limit in both.
- The plan is deleted. Left over, in the roadmap's Later: the library panel, which cards are open and the viewport still have fields all of `SheetView` can change.
- Docs only. No saved field and no tests.

### 2027-01-01 — Arrow keys bring the wires along, and typing leaves a fix shown

- Nudging parts on the sheet left their wires behind. `SheetView::nudge_selection` (`follow.rs`) stretches the wiring as a drag does, but never snaps the part to a connection close by: it lands where it's put. Each press is one undo step, and an arrow during a drag does nothing.
- Return in a title, or anything else typed, put away a Design Check fix shown as a ghost. `commit_edit` now shows it again from a new report (`offer_fix_again`), unless the problem has gone. Any other change still puts it away.
- No saved field. Tests: 4 more in `input_tests.rs`.

### 2027-01-01 — The layer button's test passes on Linux

- `the_layer_button_takes_the_mouse` clicked where the button is on a Mac. Linux has a menu button before it, so the click missed, and the failed job held back the release and the website. The test now allows for that button.
- Only the test changed. No saved field.

### 2027-01-01 — Neatness counts how centred a pad's exit is

- The neatness score only asked whether a track leaves its pad along an axis. `neat::off_middle` also says how far from the middle of the pad's side it crosses, worth up to half a mark at the very end of a side. A side over 3 mm has room for a track anywhere, so it isn't asked.
- The designers' boards on `core` read 0.268 for exits, from 0.251.
- Found while planning better exits: what Maze finds only says which side of things a route goes. The route is pulled tight and drawn again at 45° (`band::diagonal`), so a price on exits in Maze's search would be lost. Exits are to be put right where tracks are drawn and laid neatly.
- No saved field. Tests: `neat/tests.rs`.

### 2027-01-01 — Tracks go straight out of their pads

- A 45° route of one bend leaves one of its two pads on a slant. `neaten/exits.rs::square_exits`, part of the neatening every run ends with, takes it straight out first and on the slant a little later: no longer, for one gentle bend more, where there's room and the board reads neater by more than `neat.exit_bend_mm` (4 mm of track, as Neater prices a bend). They're gone over in rounds, as in a row one often has room only once the next has moved.
- A board's score no longer counts a bend that's only there for that (`exits::square_bends`, in `BoardScore::bends`). Otherwise a run would find such a board worse, and the next run would find taking them out a gain. The eval's own count of bends still has them.
- Measured with Improve, 1,000 steps, M3 Pro, `core` (`exits-before` against `exits-after`): exits 0.409 → 0.361, neatness ratio 0.962 over all 52. Clean 28 → 29, open 476 → 473, no rules broken, quality ratio 1.000, 3.9% more corners. On the 24 boards with nothing open in either or the designer's, exits are 0.416 → 0.363, and the designers' 0.268.
- Times weren't compared, as other jobs were running.
- Left on a slant: mostly those whose next piece runs along a row of pads, into the one beside.
- No saved field. Tests: `neaten/tests.rs`, and one in `improve/tests.rs` changed.

### 2027-01-01 — Neater takes tracks straight out across a row of pads

- In a row of pads, a track that goes on along the row can't go straight out that way: the next pad is there. `square_exits` can now take it out across the row, as a person would, which is longer by about 0.6 of how far it goes. Only Neater does it, out of the 1% of length it may spend (`bundle.longer`).
- Measured by laying 30 `core` boards again in bundles (`exits-b2` against `exits-b3`): exits 0.352 → 0.310, neatness ratio 0.963, none less neat, for 0.4% more track and 2.8% more corners. Not yet picked blind.
- No saved field. Tests: `neaten/tests.rs`.

### 2027-01-01 — Square exits as a track is drawn, tried and left out

- `band::diagonal::redraw` tries straight then slant first, which squares a route's start and not its end. Slant first on a route's last stretch, where it has more than one, would square the end too.
- Measured with Improve, 1,000 steps, M3 Pro, `quick` (`exits-after` against `exits-redraw`): exits 0.362 both, open 257 → 276, eight boards worse and three better, neatness ratio 0.996. It changes what's left for the next route, and the neatening at the end squares as many without that. The code wasn't kept.
- Docs only.

### 2027-01-01 — A direction for each layer, tried and left out

- Maze can be made to run across on the top and down on the bottom (`MazeFinder::prefer`), and nothing turns it on. With a switch for every search on its grid (Maze, PathFinder, the push), 1,000 steps on `quick`, M3 Pro, `dir-off` against `maze.against` of 1.05, 1.1 and 1.2.
- No neater: neatness ratio 1.003, 1.025 and 1.016 for `improve`, 1.019, 1.022 and 1.002 for `route`. Pad exits were worse at every value with `improve`. No rules broken. The neatness score has no term for a layer running mostly one way, and no pictures were looked at.
- `improve` left fewer open at 1.2 (257 → 241), 16 of them on `Z280-SBC` alone, and more at 1.05 (264); `route` 164, 154 and 164. That's in the roadmap's Later. The code wasn't kept.
- Docs only.

### 2027-01-01 — Neatening keeps square exits, and makes no dips

- Pictures of the last two steps showed a track that left its pad straight put on a slant for some other gain, and one given a small dip (down, along and up again) where its slant was moved up to its next bend.
- No move of the neatening or of Neater may now do either (`Round::spoils`, and `ends_and_dips` for routes laid again). A dip is a step aside that turns back at once with its slant and its floor both under 2 mm (`exits::dips`). It's asked of the whole track, not just by its pads, as a later slide could bring one back.
- Measured with Improve, 1,000 steps, M3 Pro, `core` (`exits-before`, `exits-after`, `exits-rules-core`): exits 0.409, 0.361, 0.356; dips 610, 632, 512; neatness ratio to the first 0.962 and then 0.971, with short pieces (`calm`) 0.245 → 0.266; 9 boards less neat than the first, from 5. Clean 28, 29, 29; open 476, 473, 474 (`xilinx_5213` is back to 55); no rules broken, quality ratio 1.000.
- Neater on 30 boards: neatness ratio 0.882 → 0.903 (`exits-b3`, `exits-b5`), exits the same.
- No saved field. Tests: `exits.rs`, `neaten/tests.rs`.

### 2027-01-01 — Square exits picked blind, 9 of 10

- Ten unlabelled pairs, `exits-before` against `exits-rules-core`, always-on neatening only: boards by chance from `core` (not those already seen, nor any with other vias or open connections), each cropped to the 16 mm where the tracks differ most, sides by a coin toss. The new one was picked in 9. That's the change at its strongest, not a typical patch of board.
- The one lost is `oasis__pcb`: a short wide track between two pads, where going straight out of the upper one put the slant at the lower one.
- Docs only.

### 2027-01-01 — A price for running alone, tried and left out

- The widest gap to designers' boards is track with none beside it (`alone`: 0.81, theirs 0.65). So a step in Maze's and PathFinder's searches cost 1.05, 1.15 or 1.3 times as much with no other net's track within 0.3 mm of as near as it may go. PathFinder counted the lanes it was settling too. The topological engine and the push had no such price.
- On `quick`, 1,000 steps, M3 Pro, `beside-off` against the three. Plain Maze did as asked: `alone` 0.771 → 0.754, 0.733, 0.703, neatness ratio 0.978, 0.989, 0.971, and open 496 → 454, 452, 459.
- It didn't last through the rest. Neatness ratio for `improve` 1.034, 0.991, 1.011 (`alone` 0.808 → 0.812, 0.793, 0.807) and for `route` 1.002, 1.001, 0.987.
- Open for `improve` 257 → 262, 253, 257 and for `route` 164 → 163, 155, 173: more at 1.05 and 1.3, in one or the other. At 1.15 fewer in both, and no board worse with `route` (clean 19 → 22), but as 1.05 and 1.3 either side don't agree it may be chance. That's in the roadmap's Later. No rules broken in any. The code wasn't kept.
- Docs only.

### 2027-01-01 — The board's edge: holes and curves saved (O1)

- First step of `docs/outline-plan.md`. A board can save holes cut in it (`Board::cutouts`, `board_edge::Cutout`) and an edge's curves (`shape`, `board_edge::Corner`: a corner and how its side bends). Nothing makes or shows them yet.
- `outline` stays as straight sides, within 0.01 mm of the curves. The curves count only while they flatten to it (`corners_of`), as an older eCad may have changed `outline` alone.
- `board_shape::BoardShape` is the outline and the holes, with `contains`, `sides` and `distance_to_edge`. Everything that went by `board.outline` as the edge now goes by `Board::area`: the routers (`Setup::outline`, `Map`, `FreeSpace`, `Router::clear_of_edge`), pours, rounded corners, teardrops, expanded tracks, nudges and the checks. The plan had a new item in the copper index instead. This way a hole's edge is the board's edge, and a pad nearer one than the fab likes can still be reached, as at the outline.
- `quick`, `route` and `improve` at 150 steps: the same copper on every board as before.
- **Saved:** drawing version 3, revision 17. Tests: `board_shape.rs`, `board_edge.rs`, `format.rs`.

### 2027-01-01 — A price for running alone, tried for fewer open and left out

- The last entry's 1.15 on `core`, 1,000 steps, M3 Pro (`beside-core-off`, `beside-core-1.15`). The bar was set before the results: at least 3% fewer open with both Improve and Route, fewer too on the 25 boards not in `quick` (which had suggested it), more boards better than worse by more than chance (1 in 20), no rules broken and no less neat by over 1%.
- It missed the first three. Open for `improve` 474 → 466 (1.7% fewer; 9 boards better, 5 worse) and for `route` 227 → 225 (0.9%; 6 and 3). On the 25 new boards `improve` 217 → 213, but `route` 63 → 70. Either count of boards would come up by chance about 1 time in 4 or 5.
- No rules broken, clean 29 → 32 and 36 → 38, neatness ratio 0.983 and 0.993. So it does no harm, and too little good. Taken off the roadmap's Later.
- Docs only.

### 2027-01-01 — Holes in a board are cut, and kept clear of (O2)

- A hole in an imported KiCad board was only a keep-out: the edge Gerber left it out, so the board would have been made without it, and copper could run to within 0.01 mm of it. 58 of the corpus's 235 boards have one.
- KiCad import makes cut-outs (`Board::cutouts`), and the edge Gerber draws each after the outline, arcs as arcs (`Board::edge_paths`). The board, the eval's pictures and the examples' show them.
- Routes, vias, pours and the finishes keep the fab's edge gap from one. It's also an obstacle in `BoardCopper::keepouts` (`Cutout::keepout`), so a track drawn by hand can't cross one. New parts are placed clear of them (`auto_place`); nudges keep pads, not parts, out of them.
- Design Check: a track across one (`BoardShape::leaves`) or a via in one is an error, as is a cut-out that crosses the outline or another (`checks/cutout.rs`). It warns of one too narrow to mill (`Fab::least_cut`: JLCPCB 1 mm, PCBWay 0.8 mm), and of an older import's keep-out named "Cut-out", with the fix *Make it a cut-out* (`Fix::CutKeepout`).
- Imported holes are within 0.01 mm of their curves, not 0.05 mm, as a round hole's straight sides cut inside it and let copper that much too near. The outline is still within 0.05 mm: that's O5's, with its own measure.
- `quick`, `route` and `improve` at 150 steps: the same copper as before O1 on all 40 runs of boards with no hole; 6 of the 14 with one changed.
- KiCad's DRC on `core`'s 15 boards with a hole, Route at 400 steps, `--joined`, before against after: `copper_edge_clearance` 183 → 4 (and 6 → 15 short by under 0.005 mm), open 99 → 91, clean 2 → 4. The 4 left are on `Little_Big_Scroll_6_-_PCB` and weren't looked into. `clearance` 31 → 40 is `ghoul`, 9 by `OLED1`'s bare pads, whose clearance KiCad measures from the pad and eCad from the hole (in `evals.md`).
- No saved field beyond O1's. Tests: `tests/it/cutouts.rs`, `kicad_board.rs`, `board_edge.rs`, `board_shape.rs`, `kicad/board/outline.rs`.

### 2027-01-01 — Cut-outs drawn in the app (O3)

- **Edit ▸ Draw Cut-out** (and ⌘K) draws a hole by its corners, or a round one by pressing and dragging from its middle (`cutout_tool.rs`; `Tool::Outline`'s `of` is a pour, keep-out or cut-out).
- One is picked by a click in it or on its edge, and has its turn in clicking through (`BoardPick::Edge`). Its card names it, its corners drag, a drag from inside moves it, and Delete takes it away. *Make it a cut-out* is on a keep-out's card.
- The outline and a hole are one thing to the app: `edge_edit::EdgeId`, picked as `BoardView::edge`. Every change goes through `Board::set_edge`, which refuses one that makes a loop cross or touch itself and says where; the outline's corners had no such check before.
- No new saved field. Tests: `edge_edit.rs`, `input_tests.rs`. Seen in the app: a round hole and a slot drawn on the macro pad.

### 2027-01-01 — Corners added and taken away (O4)

- With the board's edge or a cut-out picked, a faint handle in the middle of each side of 30 px or more makes a corner when dragged (`edge_edit::with_corner_added`, `middles`). A corner clicked is picked (`BoardView::edge_corner`), and Delete takes it away (`without_corner`). Esc puts the corner down before the edge.
- New cards for the edge picked (`edge_card.rs`): **Board edge** or **Cut-out** with its size, **Corner n** with its place to type (`edge_edit::EdgeField`), and **Corners**, the track's list shared (`corner_list`), which stops at 200.
- All of it goes through `Board::set_edge`, so a loop can't be made to cross itself or have too few corners, and the bar along the bottom says why.
- No new saved field. Tests: `edge_edit.rs`, `input_tests.rs`. Seen in the app: a corner pulled out of the macro pad's bottom side, and its cards.

### 2027-01-01 — Curved edges (O5)

- A side of the board's edge or a cut-out can be picked, made **Straight** or an **Arc** with a radius, and an arc bent by the handle in its middle. **Round** puts an arc on a corner, or on every corner from the edge's own card, and a round hole has its **Diameter** to type. In core: `edge_curve` (`with_side_bent`, `with_radius`, `with_corner_rounded`, `with_all_rounded`), `edge_edit::EdgePart`, and new `EdgeField`s.
- Changing the board's width or height moves its sides and keeps rounded corners as round as they were (`edge_curve::resized`).
- KiCad import keeps arcs as arcs, so the edge Gerber cuts them as arcs. Joining pieces into loops is now `edge_join`, for the DXF too. An outline is within 0.01 mm of its curves, from 0.05 mm.
- `quick`, `route` and `improve` at 150 steps: the same copper on 42 of 54 runs, the rest all boards with curved edges or holes. Open 4,873 → 4,875, no rules broken, length 27.00 → 26.99 m.
- Time of Route on the curviest boards, before and after in turn, on a shared M3 Pro, so only to be read as a pair. Of six at 150 steps: `ghoul` (328 arcs) 18% faster, `LAEMP-Prism` and `reflow-hot-plate` the same. The other three, repeated at full length: `Little_Big_Scroll` 2% faster, `Pi5_M2_Hat` 3% slower, and `trackball` 10 to 12% slower, 0.02 s. At 150 steps the last two were 7 and 8% slower, as most of what's added is once a run, not in the search.
- So the plan's limit of 5% is passed by one board, by 0.02 s. No coarser edge was made for routing: its straight sides would cut inside a round hole and let copper too near, which O2 had just put right.
- No new saved field. Tests: `edge_curve.rs`, `edge_join.rs`, `edge_edit.rs`, `kicad_board.rs`, `input_tests.rs`. Seen in the app: the macro pad's corners all rounded, and its bottom side made an arc and bent by its handle.

### 2027-01-01 — A board's outline from a DXF (O6)

- **File ▸ Import ▸ Board Outline (DXF)…**, and the command *Import Board Outline (DXF)…* (`sheet_view/dxf_import.rs`), puts a drawing's edge in place of the outline and cut-outs as one undo, its lower left where the old one's was. It asks which layer, and mm or inches, only where the file leaves that open, and says what was left out and what is now off the board.
- Our own reader, `dxf` in core (`Dxf::read`, `layers`, `edge`, and `dxf::place`): text DXF's lines, arcs, circles, polylines with their bends, ellipses, splines and blocks, turned, mirrored, stretched or in rows. Arcs stay arcs. Binary DXF and DWG are refused, as is a file with over 30,000 pieces or a block in itself.
- Joining is the KiCad importer's (`edge_join`), but the ends that are the same go first (`join_fine`), as a curve may be cut into lines shorter than the 0.01 mm two ends join at. KiCad imports don't use that, and all 235 of the corpus's edges are unchanged. A loop or line drawn twice counts once.
- Checked against KiCad 10's DXF export of 64 corpus boards, half in inches: 63 have the area, holes and arcs the KiCad import reads from the same board. The last, `jade`, differs only in 5 holes of no area, left out. FreeCAD, LibreCAD, Fusion and Inkscape aren't on this machine, so their files weren't tried; KiCad's have no polylines, splines, ellipses or blocks, which only our own tests cover.
- No saved field. Tests: `dxf/tests.rs`, `dxf_import/tests.rs`. Seen in the app: a drawing of our own with two layers and no units brought in on the macro pad, both questions asked. The web build type-checks; it wasn't tried in a browser.

### 2027-01-01 — The server's commands for the edge, and the outline plan closed (O7)

- `ecad-api`: `set_outline`, `add_cutout`, `set_cutout` and `import_outline` (45 commands), and `delete` takes cut-outs (`editing/edge.rs`). `info` gives the outline's corners and the cut-outs with their ids. A hole is a circle, a slot or corners, with `round` to round them. An import that needs a layer or units is refused, saying what there is and how big each would be. The spec was regenerated.
- In core, shared with the app: `edge_edit::slot`, `Dxf::only_layer`, and `edge_edit::off_board`, which now says only what the change left off the board, not what was off it already. That holds for the app's DXF import too. `Board::delete_items` takes cut-outs.
- Example recipes can say `round` and `slot`. A new one, **Strap Light**, has rounded corners and a slot for a strap at each end.
- Its Gerbers and drill file looked at in KiCad's GerbView 10: the rounded edge and both slots are there as arcs, and the pours keep back from them. Not looked at in a fab's preview.
- `outline-plan.md` is deleted; what's left is under Later in the roadmap.
- No saved field. Tests: `ecad-api/tests/edge.rs`, `edge_edit.rs`, `placement_edit.rs`, `recipe.rs`.

### 2027-01-01 — The bare board in STEP

- **File ▸ Export ▸ Board (STEP)…**, the command *Export Board (STEP)…* (`SheetView::export_step`), and the server's `export` with `kind` `step`: the board as a solid for a mechanical CAD, with its outline, cut-outs, thickness, and its pads' holes and slots. No parts, copper, silkscreen or vias.
- Our own writer, `step` in core (`step::board`): AP214, no new dependency. Curves are true arcs and cylinders. Holes that meet each other or the board's edge are joined as polygons (`step::cut`), so curves there are short straight sides, and a note says so. A cut-out that splits the board gives a solid for each piece.
- Read by OpenCASCADE 7.9, KiCad 10's own copy, for the 36 example boards: each has the volume its edge Gerber and drill files give, less the vias, to 0.001 %. So does a board made awkward on purpose, in two pieces with overlapping holes. That caught a misspelt entity, which the reader drops without a word, so a test now holds the names. Its own validity check passes them all, but it mends what it reads and passed a file broken on purpose, so that says little. Fusion, FreeCAD and SolidWorks aren't on this machine and weren't tried.
- No saved field. Tests: `step/tests.rs`, `ecad-api/tests/api.rs`.

### 2027-01-02 — JST SH with 2 and 3 pins

- `Connectors/JST SH/JST SH 2P` and `3P`, with the footprints `JST SH 2P side` and `JST SH 3P side` (SM02B-SRSS-TB and SM03B-SRSS-TB): surface mount, 1 mm apart, the plug going in from the side. Made from the lists, the same as Qwiic's 4P with fewer pins.
- The pads' sizes and places were compared with KiCad's footprints for the same two connectors, not with JST's drawing again.
- No saved field. The library's own tests cover them.

### 2027-01-02 — Opening a drawing from a link

- `https://ecad.do.id.au/?open=owner/repo/board.ecad` opens a drawing from a public GitHub repo's main branch in the web version, for a README to link to its board.
- The link is read in core (`github_file::GithubFile`), which makes the address itself, so that a link can only lead to `raw.githubusercontent.com`. The file is fetched as the examples are, with the same limits on size and time.
- It's kept in the browser as a file picked from the computer is: under a name that isn't taken, or the same one if the same file is there already. So it never replaces a drawing, and loading the page again goes on with it. One that can't be read isn't kept.
- `?open=` is taken off the address when it's read, so a drawing that crashes eCad isn't fetched again by **Reload**.
- No saved field. Tests: `github_file.rs`. Tried in the desktop app's built-in browser (Chromium): the macro pad opened, and was still there after loading again; with that copy edited, the link opened a second one beside it; a private repo and another site's address were each refused, with the drawing left as it was.

### 2027-01-02 — A KiCad plugin that routes (prototype)

- New crate `ecad-kicad`: `ecad-kicad route <board.kicad_pcb>` routes the open connections as Route does (`candidates_every`, nothing pushed) and prints the tracks and vias to add as JSON. It refuses a result that changed any of the board's own tracks or vias.
- Its `plugin/` is a thin Python plugin for KiCad's IPC API: **Route with eCad** adds them to the open board as one undo step. If the board changed meanwhile, nothing is added. Python because that's what KiCad's API has a library for. `make kicad-plugin` packs the two; `docs/kicad-plugin.md` says how to use it.
- In core, `kicad::added_copper` is the copper a routed import adds, in KiCad's coordinates; `with_copper` now writes what it gives.
- No saved field. Tests: `ecad-kicad/src/route.rs`, `main.rs`.

### 2027-01-02 — A board exported to KiCad

- **File ▸ Export ▸ KiCad Board…**, the command *Export KiCad Board…* (`SheetView::export_kicad_board`), and the server's `export` with `kind` `kicad_board`: any board as a `.kicad_pcb` for KiCad 9 or later. The spec was regenerated.
- `kicad::export_board` in core (`kicad/board/write.rs`) is the importer the other way round. Pours are written filled, each piece's holes cut open in one line (`in_one_line`); notched and polygon pads are custom pads; rounded corners are arcs. Where pours meet, each gets a priority of its own, in the order eCad fills them.
- The rules go in a `.kicad_pro` beside it (`kicad/board/project.rs`): the fab's minimums, and each net in a class with the width and gap its rules come to, whether from its class, current, voltage or by hand. The app keeps a project that's there already, and says so (`file_dialogs::export_kicad_board`); on the web the two are zipped.
- KiCad has one least gap from holes, so the least eCad asks is written. It was the net's gap where **Bare hole to copper** isn't set, as pours kept only that; since settled, in the entry below.
- KiCad 10.0.6 opened all 36 example boards. By their own rules its DRC finds 17 errors in all, and no shorts: 12 are a USB-C socket's pads 0.19 mm from its own pegs, 2 a pour 0.008 mm too near a curved edge (`strap-light`), and 3 the one below. All 43 connections it calls open are on nets with pads of one number, which eCad takes as joined inside the part.
- Filled again by KiCad (`--refill-zones`) under the exported rules, the four boards tried have no errors.
- Those 3 are wrong: on `stepper-board` it has the ground pour touching U1's pad 26. The fill in the file keeps clear of it, and so does KiCad's own Gerber of it; with that hole cut open from another corner, the DRC is happy too. Why isn't known.
- Fills need `(filled_areas_thickness no)`. Without it KiCad takes them for an old kind, and makes them 0.05 mm fatter with only a line in its log to say so. A test holds it.
- Renders of two sample boards were compared with eCad's by eye, and of one with turned, bottom and curved text. Seen in the app: the menu, the save dialog, the note, and both files saved. The message about a project kept is only tested, not seen. Not tried in KiCad 9, in KiCad's own window, or on the web.
- No saved field. Tests: `tests/it/kicad_export.rs` (11 KiCad fixtures out and back, and the rules), `write.rs`, `file_dialogs.rs`, `ecad-api/tests/api.rs`.

### 2027-01-02 — Pours keep a bare hole's gap as tracks do

- Where **Bare hole to copper** isn't set, pours kept only their net's gap from an unplated hole (0.2 mm), not the plated hole's that tracks keep and `docs/using.md` gives (0.28 mm at JLCPCB). `pour/fill.rs` now asks `FabLimits::to_bare_hole()`. It was left over from when the field was added, with pours out of that task, not decided.
- Design Check has no rule for a pour's own gaps: pours are filled by the rules each time. A test holds the pour and Design Check's rule for a track to the same gap from the same holes.
- The 36 example boards: all 988 pairs of a bare hole and a pour near it were under 0.28 mm and now none is. Nothing came unrouted, and Design Check says what it did.
- The KiCad project's `min_hole_clearance` is that gap too (`kicad/board/project.rs`), 0.28 mm on all 36, or less where the smaller via's ring is thin, as KiCad asks it of vias' holes (0.275 mm on four layers at JLCPCB).
- KiCad's DRC on the 36 goes from 17 errors to 45, none of them a pour by a bare hole. The 28 more are pads 0.25 to 0.26 mm from their own part's pegs: 12 on the USB-C sockets and 16 on `sensor-box`'s U6. eCad leaves those to the footprint.
- No saved field. Tests: `pour/tests.rs`, `tests/it/kicad_export.rs`.

### 2027-01-02 — The XIAO nRF54L15 part warns about the Sense

- `XIAO-nRF54L15-SMD`'s description said it was for the Sense too. It now says that on the Sense D11 and D12 are shared with the motion sensor and have 4.7k pull-ups (Seeed's V1.2 schematic), so with the sensor powered a key wired to 3.3 V there always reads as pressed.
- Only the description changed. `XIAO-nRF54L15`, the one with header pins, has no D11 or D12 and is as it was. Drawings keep the description they were saved with.
- No saved field. No new tests.

### 2027-01-02 — Four more checks: sizes, bare holes, mask and spokes

- Design Check had the fab's least hole, via and ring but checked nothing against them. `checking/sizes.rs` does (rules `small-hole`, `small-via`, `thin-ring`, errors). A via's least ring is the fab's own (`Board::least_via_ring`: 0.05 mm at JLCPCB, 0.15 at PCBWay), and a plated hole inside a bigger pad of its number counts as a via.
- `checking/pad_gaps.rs` warns of pads by bare holes (`pad-by-hole`) and thin mask between pads (`thin-mask`). A fault within a footprint is one warning for it. The mask's numbers are each fab's own (`Fab::mask_bridge`, from their pages on 2 January 2027), none for a custom fab: that would take a saved field.
- `checking/pour_joins.rs` warns where one spoke is all that joins a part to a supply pour (`weak-join`). Warning of every pad with one spoke gave 113 on the 36 example boards, nearly all pins of chips with several; by part it's 11, most a regulator's ground pin.
- The 36 example boards: 6 `pad-by-hole` (the USB-C socket's pads, 0.19 mm from its pegs), 11 `weak-join`, none of the rest. Nine boards were mended: a short track to a via, or into the pour, at each weak join, and the USB-C warning accepted, as the footprint is as GCT draws it (`draw.rs`'s `AS_DRAWN` does so for a recipe). `two-wheel-robot`'s motor supply pin is narrower than its net wants, so its short track's width is accepted too. `people-sensor` has changes of its own under way and still has its two warnings, so `ecad-examples check` fails on it until then.
- The 235 corpus boards, under their own rules: 49 size errors. Of the 77 their designers left clean in KiCad, two have any, and both have custom rules (`.kicad_dru`), which eCad doesn't read.
- On the biggest corpus board the spokes take 0.5 s of Design Check's 2; on the next nine, 53 ms at most.
- JLCPCB's page gives a bare hole 0.2 mm to a track. Pads are held to that; tracks and pours still keep the plated hole's 0.28 mm, as `FabLimits::to_bare_hole` has it.
- No saved field. Tests: `tests/it/fab_checks.rs`, and `ecad-examples`' own.
