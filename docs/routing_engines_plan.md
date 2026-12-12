# Routing engines plan (R): pluggable routers

Make the board router pluggable, so other ways of routing can be tried,
compared side by side, and kept or dropped without touching the tools that
use them (Route, Tab, Suggest, Sketch, Paint, Nudge, Re-route, Compare).

This plan covers two things only:

- **A: an engine trait and registry.** A named engine the app can pick.
- **B: swappable stages.** The built-in engines are assembled from smaller
  parts (finding a way, shaping it into copper, choosing the order of many
  connections), so a new algorithm replaces one stage, not the whole router.

New algorithms (grid maze, PathFinder, push and shove, MCTS with A\*) come
later; see [Later: algorithms this must make room for](#later-algorithms-this-must-make-room-for).
One deliberately small grid engine is built here (R4), only to prove the
seams and serve as a template.

Phases are **R1–R7**. Each is one commit-sized step that leaves
`make check` passing and behaviour unchanged unless the step says otherwise.

## How routing works now

Every board-routing tool funnels into one function:

```
suggest::route_along(router, setup, style_of, request, steer) -> Result<Laying, Why>
  1. map    = topo::Map::new(router, start, half, via_diameter, outline, stack)
  2. plan   = map.search_along(router, from, to, steer)      // A* over triangles → topo::Plan
             .map_err(|no| suggest::diagnose(router, start, half, no))
  3. laying = laid::lay(router, &map, &plan, (style, width), ends, via)
             // pulls each leg tight (band), puts vias, records a LaidRoute
```

Callers (all in `crates/ecad-core/src/suggest/`):

| Function | File | Reaches `route_along` via |
|---|---|---|
| `plan_route` | `mod.rs` | `plan_along` |
| `route_with` (tests) | `mod.rs` | directly |
| `plan_connection_along` | `pour_link.rs` | `plan_along` (and a pour path) |
| `suggest_steered` / `suggest_each` | `mod.rs` | `plan_connection_along` |
| `candidates_each` | `candidates.rs` | `suggest_steered`, three orders |
| `sketch_each` | `sketch.rs` | `plan_along` |
| `nudge_with`, `paint_with` | `nudge.rs`, `paint.rs` | `relay` → `route_along` |
| `route_pair` / `lead` | `pair.rs` | `plan_along`, `route_along` |
| `reroute` | `reroute.rs` | `plan_connection` (no steer) |

App call sites (`crates/ecad-app/src/sheet_view/`):

- `route_lay.rs`: `plan_route` (Route tool, line ~65) and `plan_connection` (Tab, line ~173)
- `suggesting.rs`: `suggest_each`, `sketch_each` (~213)
- `candidates_card.rs`: `candidates_each` (~51)
- `track_routing.rs`: `reroute` (~83)
- `nudge_drag.rs`, `guide.rs` (paint), `lengths_view.rs` (`pair`)

All of them run inside `SheetView::run_routing` (`routing_job.rs`) on a
background thread, so whatever the app hands the core must be `Send`.

Two facts make this easy to open up:

1. **`Steer` is already threaded through every one of those functions.**
   It's `#[derive(Copy, Clone, Debug, Default)]` in `topo/guide.rs`.
   Carrying the chosen engine on it reaches every tool with no signature
   changes.
2. **Everything laid goes through `laid::lay` from a `topo::Plan`.** The
   `LaidRoute` record it writes is what re-flow (`laid/board.rs`,
   `reflow_one`) uses when parts move. As long as every engine ends in a
   `Plan` laid by `lay`, re-flow, pinning and fingerprints keep working for
   free. **Rule for every engine in this plan: produce a `topo::Plan`.**
   An engine that finds a polyline its own way turns it into a `Plan` with
   `thread` (R3).

## Design

New module `crates/ecad-core/src/engine/`:

```
engine/
  mod.rs       // RouteEngine trait (A), Job, registry, DEFAULT
  stage.rs     // Finder, Shaper, Sequencer traits (B), Staged engine
  topo.rs      // TopoFinder (today's A*), BandShaper (today's lay)
  order.rs     // ShortestFirst, LongestFirst, BottomFirst sequencers
  thread.rs    // polyline → topo::Plan (R3)
  grid.rs      // GridFinder, the example engine (R4)
  tests.rs
```

### A: the engine

```rust
/// What an engine routes with: the board's copper and rules, its setup,
/// and the style each net's tracks are laid in.
pub struct Job<'a> {
    pub router: &'a Router,
    pub setup: &'a Setup,
    pub style_of: &'a dyn Fn(usize) -> Style,
}

/// A way of routing. One connection at a time; engines that route many
/// together override `route_many` (later: PathFinder, MCTS).
pub trait RouteEngine: Sync + Send {
    /// Stable id, kebab-case: "topo", "grid". Kept in settings, never in files.
    fn id(&self) -> &'static str;
    /// Shown in the chooser: "Topological", "Grid (example)".
    fn name(&self) -> &'static str;
    /// One line for the tooltip.
    fn about(&self) -> &'static str;
    /// What it honours (a tool whose need isn't met falls back to DEFAULT
    /// and says so).
    fn can(&self) -> Can { Can::default() }
    /// The route `request` asks for, or why there's none.
    fn route(&self, job: &Job, request: Request, steer: Steer<'_>) -> Result<Laying, Why>;
}

#[derive(Copy, Clone, Debug, Default)]
pub struct Can {
    pub steer: bool,   // honours Steer.guide and Steer.paint (Sketch, Paint, Nudge)
    pub vias: bool,    // changes layer
}

/// Every engine, in chooser order; the first is the default.
pub fn engines() -> &'static [&'static dyn RouteEngine];
pub fn by_id(id: &str) -> &'static dyn RouteEngine;   // unknown id → default
pub fn default_engine() -> &'static dyn RouteEngine;
```

Registry: a `static ENGINES: [&dyn RouteEngine; N]` of unit-struct engines.
Adding an engine = a new file + one line in that array. No dynamic loading.

`Steer` gains one field (in `topo/guide.rs`):

```rust
pub struct Steer<'a> {
    pub guide: Option<&'a Guide>,
    pub paint: Option<&'a LayerPaint>,
    /// The engine to route with; `None` is the default engine.
    pub engine: Option<&'static dyn RouteEngine>,
}
```

`&'static dyn RouteEngine` is `Copy`, so `Steer` stays `Copy`. It is not
`Debug` or `Default`-derivable as-is: make `RouteEngine` require
`std::fmt::Debug` (unit structs derive it) or write `Debug` for `Steer` by
hand printing the engine's `id()`. `Default` still works (`None`).
Struct literals of `Steer { guide, paint }` elsewhere
(e.g. `candidates.rs`) need `..Default::default()` or the new field.

### B: the stages

```rust
/// Finds a way from one end to the other: a corridor of legs, vias between.
pub trait Finder: Sync + Send {
    fn find(&self, job: &Job, map: &Map, from: (Pt, u32), to: (Pt, u32), steer: Steer<'_>)
        -> Result<Plan, NoWay>;
}

/// Turns a found way into copper on the board.
pub trait Shaper: Sync + Send {
    fn shape(&self, job: &Job, map: &Map, plan: &Plan, style_width: (Style, f64),
             ends: Ends) -> Laying;
}

/// Chooses the order many connections are routed in, and how each is steered.
pub trait Sequencer: Sync + Send {
    fn name(&self) -> &'static str;               // "Shortest first"
    fn applies(&self, layers: usize) -> bool { true }  // "Bottom first" needs 2+
    fn order(&self, board: &Board, wanted: &[(End, End)]) -> Vec<(End, End)>;
    /// A layer to steer every track onto, if any ("Bottom first"); the
    /// caller holds it and builds the `Steer`.
    fn paint(&self, board: &Board) -> Option<LayerPaint> { None }
}

/// An engine made of stages: the map is always topo::Map.
pub struct Staged {
    pub id: &'static str, pub name: &'static str, pub about: &'static str,
    pub can: Can,
    pub finder: &'static dyn Finder,
    pub shaper: &'static dyn Shaper,
}
impl RouteEngine for Staged { /* body of today's route_along, using finder and shaper */ }
```

The map stays `topo::Map` for every staged engine in this plan. It is
what `lay`, `diagnose` and re-flow understand. A finder that wants its own
representation (a grid) builds it internally and hands back a `Plan` via
`thread`.

`Sequencer::paint` returns an owned `LayerPaint` because `Steer` only
borrows one: "Bottom first" builds a paint covering the whole board, the
caller keeps it alive and builds the `Steer` from it.

## Phases

### Recommended model per phase

| Phase | Model | Why |
|---|---|---|
| R1 | Sonnet | Moves one function body verbatim and adds a field to `Steer`. The work is mechanical, and the existing tests catch any slip. |
| R2 | Sonnet | Splits code into traits and moves the Compare orders. The steps are fully specified, and candidate names and results must stay the same. |
| R3 | Sonnet | One small function built on an existing search, plus two tests copied from existing ones. |
| R4 | Sonnet; Opus if stuck | Grid A\* is standard work. The risky part is reading `Router::step` correctly so the grid respects spacing and keep-outs. If the Design Check or keep-out tests still fail after two attempts, switch to Opus. |
| R5 | Opus | Changes cut across about ten app files and several core signatures. It also involves GPUI closures that must be `Send`, the fallback rules and a hand check in the running app. This phase needs the most judgement. |
| R6 | Sonnet | A loop over (engine, order) pairs and one toggle row, following the existing Compare card. |
| R7 | Haiku | Docs only, with the content set out in the phase. |

Run each phase in a fresh session started from this file. Tell the session
which phase to do, and have it stop when that phase's checks pass.

Conventions for every phase (read before starting):

- Run checks with the repo's nightly: `export PATH="/opt/homebrew/opt/rustup/bin:$PATH"; make check`.
  Homebrew's stable cargo shadows it otherwise and clippy flags files you
  didn't touch.
- `make check` = `cargo fmt`, `clippy -D warnings`, all tests. It must pass
  at the end of each phase.
- Don't commit unless the user asks. Never push.
- Gortex hooks block `grep`/`cat` on indexed symbol names; use the Gortex
  MCP tools, or add `\b` to the pattern.
- Comments and docs in the project's plain style: say what a thing is for,
  in short sentences, millimetres for distances.
- No saved-format change anywhere in this plan (engine choice is an app
  setting), so no `DRAWING_REVISION` bump and no fixture.
- At the end of each phase, add a dated entry to `docs/rust-port-plan.md`'s
  progress log and tick the phase below with a short italic note of what
  was actually done.

### R1: the engine trait, today's router as the only engine

*Recommended model: Sonnet.*

*Done 2026-12-11: `engine/mod.rs` and `engine/topo.rs` as planned; `RouteEngine` requires `Debug`, so `Steer` still derives `Debug`. `Why::plain` became `pub(crate)` too, for the moved body. The three tests pass, and so does every existing test unchanged.*

- [x] Create `engine/mod.rs` with `Job`, `RouteEngine`, `Can`, `engines()`,
  `by_id`, `default_engine`. Add `pub mod engine;` to `lib.rs`.
- [x] Create `engine/topo.rs` with `pub struct Topological;` implementing
  `RouteEngine` (`id` "topo", `name` "Topological", `about` "Finds a way
  through the free space between copper, then pulls it tight",
  `can` steer + vias). Its `route` is the **body of today's `route_along`
  moved verbatim** (layers at the ends, start, width, `Map::new`,
  `search_along`, `diagnose`, `lay`).
  `pad_ref` and `layers_at` are private in `suggest/mod.rs`; make them
  `pub(crate)`.
- [x] Add `engine` to `Steer` as above; fix `Debug` and every struct literal.
- [x] `suggest::route_along` becomes:
  ```rust
  let job = Job { router, setup, style_of: &style_of };
  steer.engine.unwrap_or_else(engine::default_engine).route(&job, request, steer)
  ```
  Keep its signature, so no caller changes.
- [x] Tests (`crates/ecad-core/src/engine/tests.rs`, `#[cfg(test)] mod tests;`):
  - `the_registry_starts_with_the_topological_engine`: `engines()[0].id() == "topo"`, `by_id("nope").id() == "topo"`.
  - `ids_are_unique`.
  - `naming_the_default_engine_routes_the_same_as_naming_none`: build a
    board with `test_copper.rs` helpers (see `suggest/tests.rs`
    `a_clear_board_gives_a_route_to_lay` for the pattern), route once with
    `Steer::default()` and once with `engine: Some(by_id("topo"))`; the
    `Laying`s' tracks are equal.
- [x] Done when: every existing test passes unchanged (especially
  `suggest/tests.rs`, `laid/tests.rs`, `tests/keepouts.rs`) and `make check`
  is clean.

### R2: stages, and today's router rebuilt from them

*Recommended model: Sonnet.*

*Done 2026-12-11: as planned. `Staged` derives `Debug` through small `Debug` impls on `dyn Finder` and `dyn Shaper`; the sequencers take `&Board` and `Sequencer::paint` returns an owned `LayerPaint`. Candidate names, order and results are unchanged, and every existing test passes.*

- [x] `engine/stage.rs`: `Finder`, `Shaper`, `Sequencer`, `Staged` as in
  the design.
- [x] `engine/topo.rs`: `pub struct TopoFinder;` (calls
  `map.search_along`) and `pub struct BandShaper;` (calls `laid::lay`
  with `job.setup.via`). Replace the `Topological` unit struct with
  `pub static TOPOLOGICAL: Staged = Staged { id: "topo", …, finder: &TopoFinder, shaper: &BandShaper }`.
  `Staged::route` does: ends' layers, start, net, width, map, `finder.find`,
  `diagnose` on error, `shaper.shape`.
- [x] `engine/order.rs`: move the three ways out of `suggest/candidates.rs`
  (`ways`, and the `match name` block in `candidates_each`) into
  `ShortestFirst`, `LongestFirst`, `BottomFirst` sequencers, plus
  `pub fn sequencers() -> &'static [&'static dyn Sequencer]`.
  `candidates_each` loops over `sequencers()` filtered by `applies(layers)`
  instead of `ways(...)`. Candidate names must stay exactly
  "Shortest first", "Longest first", "Bottom first".
- [x] Tests:
  - `a_staged_engine_uses_its_finder`: a test-only `Finder` that always
    returns `Err(NoWay { reason: "test finder".into(), near: None })`,
    wrapped in a test `Staged`; routing gives `Why.reason == "test finder"`.
  - `the_sequencers_order_by_length`: `ShortestFirst` and `LongestFirst`
    on three made-up `(End, End)` pairs.
  - `bottom_first_only_on_two_or_more_layers`.
- [x] Done when: all existing candidates tests pass with the same names and
  results, and `make check` is clean.

### R3: threading a polyline into a plan

*Recommended model: Sonnet.*

*Done 2026-12-11: as planned. `Staged::route`'s set-up (layers, start, net, width, map) moved into a `pub(crate) Ready::new` in `engine/stage.rs`, which the tests share; behaviour is unchanged.*

So a finder that works on its own representation can still hand back a
`Plan` that `lay` and re-flow understand.

- [x] `engine/thread.rs`:
  ```rust
  /// The corridor on `map` that follows `line` (board millimetres, on the
  /// layers given at each end), found by the topological search held
  /// within `slack` of it; or why there's none.
  pub fn thread(job: &Job, map: &Map, line: &[Pt], from: (Pt, u32), to: (Pt, u32), slack: f64)
      -> Result<Plan, NoWay>
  ```
  Implement with `map.search_along(job.router, from, to, Steer::guided(&Guide::new(line.to_vec(), slack)))`.
  Use `slack` around 0.05 mm by default (`pub const THREAD_SLACK: f64`).
  `Guide` is in `topo/guide.rs`; `Guide::factor` caps the cost, so the
  search can still leave the line where the line is blocked. That's
  intended: the result is always a legal corridor.
- [x] Tests:
  - `a_line_round_the_left_of_a_pad_threads_round_the_left`: a board with
    one obstacle between two pads (copy the setup from
    `a_guide_picks_which_side_of_a_wall_the_route_passes` in
    `suggest/tests.rs`). Thread a 3-point line passing left; the laid
    track's middle point is left of the obstacle. Do the same for the right.
  - `a_straight_line_on_a_clear_board_threads_straight`.

### R4: an example engine, "Grid (example)"

*Recommended model: Sonnet (Opus if the spacing tests won't pass).*

*Done 2026-12-11: as planned. `Router::step` is open for a grid edge only when it returns `Clear` with the straight way `[b]` (a detour it finds round copper counts as closed). Spacing and keep-out tests are in `tests/grid_engine.rs`; the `CLAUDE.md` map entry is left for R7.*

A deliberately simple second engine. It proves the seams end to end and is
the template for later algorithms. It isn't meant to be good.

- [x] `engine/grid.rs`: `pub struct GridFinder;` implementing `Finder`:
  - One layer only: the first layer set in both `from.1` and `to.1`
    (bitmasks, `crate::board::layer_bit`). If they share none, return
    `NoWay { reason: "The grid engine routes on one layer".into(), near: None }`.
  - A square grid over the board outline's bounds, pitch
    `GRID_PITCH = 0.25` mm, capped at 400×400 cells (coarsen the pitch to
    fit). Snap `from`/`to` to their nearest cells.
  - Octile A\* (8 neighbours, diagonal cost √2, octile-distance heuristic).
    An edge between two cells is open when
    `job.router.step(start, layer, half, a, b)` says the whole segment
    fits. Read `Router::step` and its `Step` type in `route/mod.rs` to see
    how a blocked step is reported. Get `start` and `half` the same way
    `Staged::route` does; pass them in through the `Job` or the `Map`
    (`Map` has `start()` and `half()` accessors used by `lay`).
  - First and last segments: from the exact `from` point to its cell and
    from the last cell to `to`.
  - Simplify the cell path (drop points that are collinear with their
    neighbours), then `thread(...)` it into a `Plan`.
  - A node limit (`GRID_SEARCH_LIMIT = 200_000`); past it,
    `NoWay { reason: "No way found on the grid", near: Some((last_best, layer)) }`.
- [x] `pub static GRID: Staged = Staged { id: "grid", name: "Grid (example)",
  about: "Searches a 0.25 mm grid on one layer, then follows that path",
  can: Can { steer: false, vias: false }, finder: &GridFinder, shaper: &BandShaper }`.
  Register it second in `engines()`.
- [x] Tests:
  - `the_grid_engine_routes_a_clear_board`.
  - `the_grid_engine_goes_round_an_obstacle` and the result passes Design
    Check: no `Rule` spacing problems from `checks::board_problems` after
    `suggest::put`.
  - `the_grid_engine_says_why_with_no_shared_layer`.
  - `the_grid_engine_respects_keep_outs`: copy the setup in
    `tests/keepouts.rs` that checks the router goes round a keep-out.

### R5: choosing the engine in the app

*Recommended model: Opus.*

*Done 2026-12-11: the **Engine** row is in the Connections card (`sheet_view/engine_row.rs`), the choice kept in `engine.txt` in the app's state folder (`route_engine.rs`). `SheetView::route_engine()` returns the engine itself rather than an `Option`. Core: `plan_route_with` (the old private `plan_along`, made public), `Steer::with_engine`, `engine::steerable`, and `_using` variants taking `engine: Option<&'static dyn RouteEngine>`: `sketch_using`, `candidates_using`, `reroute_using`, `nudge_using`, `paint_layer_using`, `pair::route_pairs_using`; a pair's partner now keeps the engine when steered along its first track. Pairs, like Sketch, Paint and Nudge, fall back to the default engine when the chosen one can't steer (the partner is steered along the first track); vias aren't required. The Route tool's "New router" ghost asks the chosen engine's finder too (`RouteEngine::finder`, which a `Staged` engine gives; an engine without stages falls back to the topological one), and its note names the engine. Tests in `tests/engine_choice.rs`; the hand check only launched the app and closed it.*

- [x] `SheetView` state (`sheet_view/mod.rs`, `state.rs`):
  `route_engine: &'static str`, initialised from the app settings if a
  settings store exists for such things (look for how other per-user
  choices are kept; if there is none, a field defaulting to `"topo"` is
  enough; don't save it into the drawing).
- [x] A helper `fn steer_engine(&self) -> Option<&'static dyn RouteEngine>`
  returning `Some(engine::by_id(self.route_engine))`.
- [x] Pass the engine at every app call site listed in
  [How routing works now](#how-routing-works-now). The core functions that
  take no `Steer` today need one way in:
  - `plan_route` → add `plan_route_with(drawing, footprints, netlist, request, steer)`
    (or make `plan_along` public) and call it from `route_lay.rs`.
  - `plan_connection` → call `plan_connection_along` with the steer.
  - `suggest_each` → call `suggest_steered`.
  - `sketch_each`, `nudge_with`, `paint_with`, `reroute`, `pair`: they
    build their own `Steer`; add the engine to it. Where a function takes no
    steer at all, add an `engine: Option<&'static dyn RouteEngine>`
    parameter and set `steer.engine` inside.
  Capture the engine (`&'static`, so `Send`) into each `run_routing`
  closure.
- [x] Tools that need what the engine can't do fall back to the default
  engine and say so in their status line: Sketch, Paint and Nudge need
  `can.steer`; when it's false they use `default_engine()` and say
  "Sketch uses the Topological engine". Keep the wording in that style.
- [x] The chooser: in the right panel where routing is set up (find where
  `route_layer` is chosen; `board_route.rs` and `layers_panel.rs` use it),
  add an **Engine** row with `chooser`/`Choice` (see `keepout_tool.rs`'s
  Layer chooser for the pattern), one choice per `engines()`, tooltip
  `about()`. Changing it clears any ghost from the Route tool and
  Suggest (`topo_preview.rs`, `suggesting.rs` state).
- [x] Add a "Routing Engine" submenu to the Tools menu (`main.rs`) only if
  the panel row can't be reached while routing; otherwise skip it.
- [x] Check by hand: run the app, open a sample board, route one
  connection with each engine, Suggest a few, Sketch with Grid chosen
  (falls back, says so). Report what was seen.
  *Done 2026-12-11 on a copy of the 36Keys board: Topological re-routed
  sw13 (U2.10 → SW13.2, top to bottom by vias); Grid refused it with "The
  grid engine routes on one layer". Suggest gave 1 of 14 with Topological
  and 0 of 14 with Grid, each in its own words. With Grid chosen, Sketch
  said "Sketch uses the Topological engine." Switching the engine updated
  Route all's caption and cleared the old status note.*

### R6: comparing engines

*Recommended model: Sonnet.*

- [x] `candidates_each` gains `engines: &[&'static dyn RouteEngine]`.
  A way is an `(engine, sequencer)` pair. With one engine, ways and names
  are as today. With more, each name is
  `"{engine.name()} · {sequencer.name()}"` and the order is engine first,
  then sequencer.
- [x] To keep runs short, with more than one engine only `ShortestFirst`
  runs for engines other than the first. Say so in the doc comment.
- [x] `same_copper` dedupe keeps working across engines (two engines laying
  the same copper show once).
- [x] App: the Compare card (`candidates_card.rs`) gets an
  **Engines** toggle row: "This engine" / "All engines". Default
  "This engine".
- [x] Tests: `comparing_two_engines_names_each_way_by_engine`, and
  `one_engine_keeps_todays_names`.

  *Done: `candidates_among(drawing, footprints, wanted, engines, each, done)`
  in `suggest/candidates.rs`; `candidates_using` and `candidates_each` are
  thin wrappers. A steered way (Bottom first) is skipped for an engine
  that can't steer. In the app a **Compare engines** row ("This engine" /
  "All engines", `compare_all_engines` on `SheetView`, not kept) sits
  under the Engine row, so it can be set before Compare runs. Tests use a
  wide-track wrapper engine for different copper, because Grid lays the
  same copper as Topological on every small board tried.*

### R7: docs

*Recommended model: Haiku.*

*Done 2026-12-11: docs only, no code. `using.md` has the "Routing engines" bullets after New router (the guide has no sub-headings in the PCB part, so these are bold-lead bullets). The `pcb_plan.md` pointer is a paragraph under "Suggested order and testing". `roadmap.md` has Stage 8 with R1–R7 ticked, and names this plan in its opening. `CLAUDE.md` has the `engine/` entry and the plan in the `docs/` line. The progress-log entry is in `rust-port-plan.md`.*

- [x] `docs/using.md`: a short "Routing engines" section: what the chooser
  does, that Compare can run every engine, that Sketch/Paint/Nudge use the
  Topological engine when the chosen one can't be steered, and that the
  Grid engine is an example.
- [x] `docs/pcb_plan.md`: a line under Phase 5 or after Phase 9 pointing
  here. (Placed under "Suggested order and testing" instead.)
- [x] `docs/roadmap.md`: a "Stage 8: routing engines" with R1–R7 as one
  item, ticked.
- [x] `CLAUDE.md` folder map: `engine/` under `ecad-core/src` (trait,
  stages, registry, `thread`, the example grid engine).
- [x] `docs/rust-port-plan.md`: dated progress entry.

### R8: best of all

*Done 2026-12-12.* Compare picks a winner instead of leaving every
candidate to be judged by eye.

- [x] `suggest/cost.rs`: `Figures` → `Cost` (gates: clashes, then
  unrouted; then `quality`, a ratio over the connections' straight length
  charging vias, bends and sharp bends as track, plus the worst detour,
  less a little for room to spare). Weights are constants at the top.
  `bends` counts turns between pieces on one layer, across tracks too.
- [x] `Candidate` gains `clashes` (copper closer than the rule, from the
  margin pass), `direct`, `bends`, `sharp`, `worst_detour`; `cost()`,
  `cost_note()`; `best_first` ranks a list.
- [x] `candidates_every`: every engine with every sequencer that applies
  (a steered one only for engines that steer); `ways_tried` counts them
  for progress.
- [x] App: the Compare engines row gains **Best of all**
  (`CompareWith` replaces `compare_all_engines`). Finished lists show best
  first with **Best: overall**; with Best of all the best is shown as
  ghosts when the run ends. Nothing is laid without Accept all.
- [x] Tests: `cost.rs` unit tests (bends, gates, via weight),
  `the_ways_are_ranked_clean_and_complete_first`,
  `best_of_all_runs_every_engine_every_way_and_ranks_them`.

### R9: one Route button

*Done 2026-12-12.* The Connections card had Route all, Suggest, Compare,
a route button per row, the Engine row and the Compare engines row: too
many ways to do one thing.

- [x] Rows pick connections (click, Shift/Cmd-click for more, Esc or
  Select none); double-click still starts routing by hand. Picks go
  ahead of the board's selection in `wanted_connections`.
- [x] **Route** ("Route N selected" / "Route all N") always runs
  `candidates_every` with every engine, the chosen first; the best is
  shown as ghosts, the top three listed (Show all for the rest), ↑ ↓
  step through them, Return or **Lay route n** lays, Esc or Dismiss puts
  them away. `CompareWith` and the Compare engines row are gone.
- [x] **Fix faulty** is Route all's repair half on its own
  (`fix_faulty`): faulty tracks laid again, narrow ones widened.
- [x] The Engine row moves into an **Advanced** fold; the view toggles
  sit on a **Show** row. Suggest and Compare buttons are gone from the
  card (Suggest stays in a pad's routing and Cmd-K).

Next: rip up the best run's worst nets (unrouted, biggest detours) and
route them again with the other engines, keeping a change only when the
cost improves; run the ways on threads at once.

## How to add an engine (the template R4 leaves behind)

1. New file `engine/<name>.rs`.
2. If it finds a way between two points: implement `Finder`, return a
   `Plan` (use `thread` if you found a polyline), and declare
   `pub static <NAME>: Staged = Staged { … shaper: &BandShaper }`.
3. If it routes many connections together: implement `RouteEngine`
   directly (and, once it exists, `route_many`).
4. Add it to `ENGINES` in `engine/mod.rs`.
5. Tests in `engine/tests.rs`: a clear board, round an obstacle, Design
   Check clean, keep-outs respected, a reason when it fails.

## Later: algorithms this must make room for

Not built in this plan. Listed so R1–R7 don't close doors.

- **Grid maze, done properly**: multi-layer with via cost, finer pitch
  near pads. A `Finder`.
- **PathFinder (negotiated congestion)**: routes all connections, then
  rips up and re-routes with costs rising where copper is over-used. Needs
  a `route_many(&self, job, wanted, each)` on `RouteEngine` with a default
  that loops `route` like `suggest_steered` does. Add that method when this
  engine is built, not before.
- **Push and shove**: moves existing tracks aside. It edits copper other
  than the route being laid, so it doesn't fit `Laying` as it stands
  (`Laying.more` holds extra records but not moves of existing tracks).
  It needs its own result type; out of scope for these traits.
- **MCTS with A\***: Monte Carlo Tree Search over the decisions of a
  many-connection run (which connection next, which layer, which side of
  an obstacle via a `Guide`), with A\* (`TopoFinder` or a grid finder)
  routing each connection inside a rollout, scored like `candidates::score`
  (routed count first, then length, vias, margin). It fits as either a
  `Sequencer` that explores orders, or a whole-board engine via
  `route_many`. What it will need, so keep these possible:
  - **Cheap trial routing.** `suggest_steered` clones the whole `Drawing`
    and calls `pours.put` after each route. Rollouts need something
    lighter: adding a laid route's copper to the `Router`'s copper index
    and taking it out again. Don't make that harder (e.g. don't hide
    `Router::from_parts` or `CopperIndex` behind the engine).
  - **A time budget and Stop.** The `each` callback that `candidates_each`
    and `suggest_each` take already lets the app stop a run; keep passing
    it through.
  - **Deterministic runs.** A seeded RNG (seed in the `Job` or the engine)
    so a run can be repeated and tested.
  - **Scoring in one place.** `candidates::score` is private; make it
    `pub(crate)` when MCTS needs it.
