# Routing algorithms plan (R10–R16)

The routing engines plan (R1–R9, done) made routing pluggable. Every
engine implements `RouteEngine`, staged engines are built from a `Finder`,
a `Shaper` and a `Sequencer`, and Route tries every engine every way and
ranks the results (`suggest::cost`). This plan adds the algorithms that
plan made room for.

Today there are two engines:

- **Topological**: free space split into triangles (`topo::Map`), an A\*
  search for a corridor with vias, and a rubber band pulled through it. It
  is the default, and it routes 11 of the 14 connections on 36Keys that
  still need a track. The 3 it misses have too little room: they need
  0.65–0.90 mm and have 0.29–0.54 mm.
- **Grid (example)**: a template, not meant to be good. It stays on one
  layer with no vias, so it fails any connection that changes layer. It
  searches the whole board at a fixed pitch (at most 400 × 400 cells, about
  0.27 mm on 36Keys), and checks every step with `Router::step`, which is
  slow. Because Route runs every engine every way, it costs time on every
  run and adds only failure reasons.

## Order and why

| Step | What | Why this place |
|---|---|---|
| R10 | **Maze**: the grid engine done properly | A second real way of finding, unlike Topological's triangles, so Best of all has a real alternative. It replaces Grid (example). |
| R11 | **Rip-up and retry** | The cheapest real gain on crowded boards. It works with any engine. |
| R12 | **Cheap trial routing** | PathFinder and MCTS route thousands of times; they can't clone the drawing each time. |
| R13 | **PathFinder** (negotiated congestion) | The standard whole-board method for dense boards. It needs R12, and is easiest on R10's grid. |
| R14 | **Bus routing** for bundles | Lays a bundle (U1 ⇄ U2 on 36Keys has 17 connections) as parallel tracks together. |
| R15 | **MCTS with A\*** | Searches orders, layers and sides of obstacles. The strongest and the costliest. It needs R12. |
| R16 | **Push and shove** | Moves existing tracks and vias aside. It needs a new kind of result, so it comes last. |

R10 and R11 stand on their own and can be done in either order. R13 and R15
need R12.

## Claude modes per step

Start each step in a fresh session from this file. Tell it the step, and
have it stop when that step's checks pass.

Where the design is the hard part, a step has two sessions: **Design**, in
plan mode, agrees the design and writes it into the step below (what to
build, names, tests) without editing code; **Code** then builds it from
that. Where one model does both, one session in plan mode is enough.

| Step | Design (plan mode) | Code | Why |
|---|---|---|---|
| R10 Maze | Opus 5.5, high | Sonnet 5.5, high; Opus 5.5 if the spacing or via tests still fail after two tries | A grid A\* is standard work, and the old grid engine was built this way. The risks are the blocked cells taken from the copper index and joining layers with vias. |
| R11 Rip-up and retry | Opus 5.5, high | Opus 5.5, high | What to take up, when to stop and which result to keep are judgement calls that keep coming up while coding. A bad rule loops or makes things worse. |
| R12 Cheap trial routing | Opus 5.5, high | Opus 5.5, high | Touches `Router` and `CopperIndex`, which every engine uses. Copper added and taken away must leave the index exactly as it was. |
| R13 PathFinder | Opus 5.5, high | Opus 5.5, high | Tuning the present, history and base costs decides whether it settles at all; that takes repeated measuring. |
| R14 Bus routing | none | Sonnet 5.5, medium | Mostly reuses Sketch (`suggest::sketch` routes a bundle along a stroke); the new part, a stroke from the bundle's trunk, is small. |
| R15 MCTS with A\* | Opus 5.5, high | Opus 5.5, high | A research-grade search whose design shifts as it's measured: rollouts, a seeded RNG, a time budget and scoring have to fit the existing Stop and progress. |
| R16 Push and shove | Opus 5.5, high | Opus 5.5, high | The largest step: a new result type that moves other copper, undo, click routing and Design Check all change. |
| Docs, any step | none | Haiku 5.5, low | When the code is done and only `using.md`, the progress log and the `CLAUDE.md` map are left. |

In short: Opus 5.5 for anything that changes shared routing code or needs
tuning by experiment; Sonnet 5.5 for code the design already pins down;
Haiku 5.5 for docs. Every step starts at the effort shown. Raise it (to
xhigh for Opus) only when a step gets stuck: tests still failing after two
tries, or PathFinder not settling. Do that before changing the design.

## Conventions for every step

- Run checks with the repo's nightly:
  `export PATH="/opt/homebrew/opt/rustup/bin:$PATH"; make check`.
  Homebrew's stable cargo shadows it otherwise.
- `make check` (`cargo fmt`, `clippy -D warnings`, all tests) must pass at
  the end of each step.
- Don't commit unless the user asks. Never push.
- Gortex hooks block `grep` on indexed symbol names: use the Gortex MCP
  tools, or add `\b` to the pattern.
- Plain style in comments and docs: say what a thing is for, in short
  sentences, millimetres for distances.
- No saved-format change in this plan: the engine choice is an app setting
  (`route_engine.rs`), so no `DRAWING_REVISION` bump and no fixture.
- Try each engine on 36Keys (`/Users/dale/Documents/36Keys.ecad`) with a
  throwaway, ignored test that loads it (see how R9's fix did it), and say
  how many connections it routes. Delete the throwaway test after.
- At the end of each step: a dated entry in the progress log in
  `rust-port-plan.md`, the step ticked below with a short italic note of
  what was actually done, `using.md` updated if anything shows in the app,
  and the `CLAUDE.md` map updated for new files.

## R10: Maze, the grid engine done properly

Replaces Grid (example). An A\* search over (cell, layer) on a 0.1 mm grid,
cells blocked from the `CopperIndex`, vias where `Map::via_fits` says one
fits. Designed 2026-12-13; everything below is decided, so build it as
written.

*Done 2026-12-13, as written. One fix on the way: opening the board's
cells row by row must work out the columns directly, as a zero-height box
lost rows to rounding. The cells are blocked one layer after another, not
on threads (a `Job` can't be shared between threads). On 36Keys, with the
pours' fills counted, 20 connections still need a track (not 14: the
board has changed since the plan was written). Maze routes 10 of them,
Shortest first or Longest first, as Topological does; Grid routed none.
Preferred direction also routes 10 (15 vias against 14), so it stays off.
Route (every engine every way) took 3.0 s with Grid and takes 3.9 s with
Maze, release build. The ones neither routes are blocked by pads too close
together, which Route's reasons name.*

**Files.** New `engine/maze.rs`; `engine/grid.rs` goes. `engine/thread.rs`
gains `Run` and `thread_layers` (`thread` stays as it is). `topo/search.rs`
gains `Map::search_on_along`, and `search_on` becomes a call to it with
`Steer::default()`. `OUTER` in `topo/search.rs` becomes `pub(crate)` and
`topo/mod.rs` adds `pub(crate) use search::OUTER;`. `tests/grid_engine.rs`
becomes `tests/maze_engine.rs`. In `engine/mod.rs`, `mod maze;` replaces
`mod grid;`, and:

```rust
pub use maze::{MazeFinder, MAZE, MAZE_CELLS, MAZE_MARGIN, MAZE_PITCH, MAZE_SEARCH_LIMIT};
pub use thread::{thread, thread_layers, Run, THREAD_SLACK};
static ENGINES: [&dyn RouteEngine; 2] = [&TOPOLOGICAL, &MAZE];
```

Callers of `GRID` change to `MAZE`: `engine/tests.rs`,
`tests/engine_choice.rs` (names "Grid (example) · …" become "Maze · …") and
`ecad-app/src/route_engine.rs`.

**Constants** in `engine/maze.rs`:

| Name | Value | What |
|---|---|---|
| `pub const MAZE_PITCH: f64` | `0.1` | the finest pitch, mm |
| `pub const MAZE_CELLS: usize` | `1_000_000` | about the most cells per layer |
| `pub const MAZE_MARGIN: f64` | `5.0` | the margin round the two ends, mm |
| `pub const MAZE_SEARCH_LIMIT: usize` | `2_000_000` | the most states looked at in one try, all layers |
| `const BEND_COST: f64` | `0.2` | mm added at each change of direction, any angle |
| `const AGAINST: f64` | `1.2` | a straight step against the layer's preferred direction; a diagonal step costs half as much more (1.1) |

- [x] **Search area.** `pub(crate) struct Window { origin: Pt, pitch: f64,
  nx: usize, ny: usize }` and
  `pub(crate) fn round(a: Pt, b: Pt, outline: &[Pt], margin: Option<f64>) -> Option<Window>`:
  with `Some(m)`, the box round `a` and `b` grown by `m` and clipped to the
  outline's bounding box; with `None`, the whole bounding box; `None` if
  the outline is empty or has no extent. Grid's helpers carry over: `at`,
  `index`, `snap`, `near` (the 3 × 3 cells, nearest first), `octile`.
  The finder tries `Some(MAZE_MARGIN)` first. If that finds no way and its
  window is smaller than the whole box, it tries once more with `None`.
  A start or end too close to other copper is returned at once, without
  the second try.
- [x] **Pitch.** `MAZE_PITCH.max((w * h / MAZE_CELLS as f64).sqrt())`;
  `nx = (w / pitch).ceil() as usize + 1`, `ny` likewise. A 5 mm box is
  always at 0.1 mm; only a large whole-board try is coarser.
- [x] **Blocked cells, once per layer per try.**
  `pub(crate) fn blocked(job: &Job, map: &Map, window: &Window, layer: CopperLayer) -> Vec<bool>`
  (true is blocked), with `half = map.half()` and `start = map.start()`:
  1. The board: every cell starts blocked; for each row, the outline's
     crossings at the row's centre (even-odd) open the cells whose centres
     are inside.
  2. The board edge: cells whose centre is nearer than
     `limits.fab.edge + half` to an outline edge are blocked (test only the
     cells in the edge's bounding box grown by that).
  3. Copper: for each shape in
     `index.near(layer_bit(layer), window_rect.inset(half + limits.widest_gap()))`,
     skip it if `start.owns(shape)` (the connection's own net is open);
     else with `grow = router.needs(start, shape) + half`, block each cell
     whose centre `c` is inside `shape.bounds.inset(grow)` and has
     `shape.distance_to_segment(c, c) < grow - 1e-6`. Keep-outs need
     nothing more: their distance is 0 inside and `needs` gives
     `KEEPOUT_ROOM`, as in `topo::space::obstacles`.

  Only cell centres are tested, with no extra margin: a gap can be misjudged
  by up to half a pitch. That's accepted, because threading lays the exact
  copper on the topological map, and a misjudged gap makes threading fail
  and fall back (below). After this, a step is a lookup and never a call
  to `Router::step`.
- [x] **A\* over (cell, layer).** State `s = layer_index * cells + cell`, in
  flat vectors: `cost: Vec<f32>` (infinite at first), `parent: Vec<u32>`
  (`u32::MAX` for none), `closed: Vec<bool>`, `came: Vec<u8>` (the
  direction it came in by, 0–7; `VIA = 8`; `START = 9`). About 40 MB at
  4 layers of 1,000,000 cells, dropped after each try. The heap gives the
  smallest estimate first, and on a tie the larger cost so far.
  - Starts: on each stack layer in `from.1`, the free cells of
    `near(snap(from.0))`, costing `from.0.distance(centre) * face(layer)`.
    None: `NoWay { reason: "The start is too close to another net's copper", near: Some((from.0, the first layer in from.1)) }`.
  - Goals: the free cells of `near(snap(to.0))` on the layers in `to.1`.
    None: "The end is too close to another net's copper", likewise.
  - A step to one of the 8 neighbours: inside the window and free on the
    layer; a diagonal step also needs both cells beside it free (no corner
    cutting). It costs `pitch * (1 or √2) * face(layer) * prefer`, plus
    `BEND_COST` if `came` is a direction (0–7) and differs from this one.
    `face` is `topo::OUTER` (1.2) on the top or bottom of a board with
    inner layers, else 1, as in topo.
  - A via: if the board has more than one layer, `came != VIA`, and
    `map.via_fits(job.router, centre)` (cached per cell in a `Vec<u8>`:
    0 not asked, 1 fits, 2 doesn't). It goes to every other layer the cell
    is free on, for `topo::VIA_COST` more, with `came = VIA`. Vias are
    through vias, as `via_fits` checks every layer.
  - Estimate: `octile(cell, goal cell)`, plus `VIA_COST` if the layer isn't
    in `to.1`. It never overestimates.
  - The bend is judged from the direction stored per state, not part of
    the state, so a way can be slightly worse than the best. Accepted.
- [x] **Preferred direction.** `pub struct MazeFinder { pub prefer: bool }`;
  `MAZE` has `prefer: false`. With `prefer`, the top layer (stack index 0)
  runs across (x), the bottom down (y), and inner layers alternate by stack
  index (even across, odd down); `prefer` is `AGAINST` for steps against
  that, 1.1 for diagonal steps, else 1. Measure it on 36Keys; turn it on
  in `MAZE` only if it routes more there.
- [x] **From a path to a `Plan`.** Walk the parents back from the goal to a
  start. Split the cells into runs where the layer changes (a via is one
  cell on two layers); the via point is that cell's centre, the last point
  of one run and the first of the next. Put `from.0` before the first run
  and `to.0` after the last. Drop points in the middle of straight runs
  (Grid's `collinear`). In `engine/thread.rs`:

  ```rust
  /// One layer's piece of a found way: a polyline on `layer` from where it
  /// starts (an end or a via) to where it stops (a via or an end).
  #[derive(Clone, Debug, PartialEq)]
  pub struct Run {
      pub layer: CopperLayer,
      pub line: Vec<Pt>,
  }

  /// The corridor on `map` that follows `runs`, one leg per run, joined by
  /// a via where one run ends and the next starts; each leg held within
  /// `slack` of its run, on its run's layer. Or why there's none.
  pub fn thread_layers(job: &Job, map: &Map, runs: &[Run], slack: f64) -> Result<Plan, NoWay>
  ```

  Each run: `let guide = Guide::new(run.line.clone(), slack);` then
  `map.search_on_along(job.router, first, last, run.layer, Steer::guided(&guide))?`;
  the legs make `Plan { legs }`. No runs, or a run of fewer than 2 points:
  `NoWay { reason: "Nothing to thread".into(), near: None }`. In
  `topo/search.rs`:

  ```rust
  /// A corridor from `from` to `to` on `layer` alone, without vias,
  /// steered by `steer`.
  pub fn search_on_along(
      &self,
      router: &Router,
      from: Pt,
      to: Pt,
      layer: CopperLayer,
      steer: Steer<'_>,
  ) -> Result<Leg, NoWay>
  ```

  It is `self.find(router, (from, bit), (to, bit), false, steer)` and the
  last leg popped, as `search_on` does today.

  If `thread_layers` fails, Maze tries once
  `thread(job, map, &every_point, from, to, THREAD_SLACK)` (the whole way
  flattened; topo may put vias where it likes) and returns its result.
- [x] **Reasons and limits.** "The start is too close to another net's
  copper" and "The end is too close to another net's copper" (as topo
  says them); "No way found on the grid" when the search runs out of cells
  or passes `MAZE_SEARCH_LIMIT`, with `near` the looked-at state whose
  centre is nearest `to.0`, and its layer, so `diagnose` can name the
  bottleneck; "The board has no outline" when `Window::round` gives none.
- [x] **Registry.**

  ```rust
  /// Searches a fine grid on every layer, then follows that path.
  pub static MAZE: Staged = Staged {
      id: "maze",
      name: "Maze",
      about: "Searches a fine grid on every layer, vias included",
      can: Can { steer: false, vias: true },
      finder: &MazeFinder { prefer: false },
      shaper: &BandShaper,
  };
  ```

  It takes Grid's place in `ENGINES`. `route_engine::id_in` reads a first
  line of `"grid"` as `"maze"` before `by_id`, which stays as it is. Maze
  can't be steered, so Route runs it Shortest first and Longest first, not
  Bottom first.
- [x] **Tests.** In `tests/maze_engine.rs`, built on `grid_engine.rs`'s
  board (pads at (10, 25) and (30, 25), outline 0–40 × 10–40):

  | Test | Checks |
  |---|---|
  | `maze_routes_a_clear_board` | a route, no vias, shorter than 1.2 × the straight line |
  | `maze_goes_round_an_obstacle_with_no_spacing_problems` | from Grid's test: swings round, no `TooClose` |
  | `maze_respects_keep_outs` | from Grid's test: no `InKeepout` |
  | `maze_takes_a_via_to_change_layer` | stack `[Top, Bottom]`, R2 placed with `side: Some(CopperLayer::Bottom)` so its pad is on the bottom alone: exactly one via, tracks on both layers, no `TooClose` |
  | `maze_says_why_when_there_is_no_way` | one layer, a keep-out the board's full height between the pads: `route_along` is `Err` |
  | `maze_grows_its_search_to_the_whole_board` | a keep-out wall x 19–21 from y 10 to 35 blocks the 5 mm box (y 20–30); the route found passes y > 30 |

  In `engine/tests.rs`:

  | Test | Checks |
  |---|---|
  | `maze_blocked_cells_follow_clearance_plus_half_width` | a cell centre `needs + half − 0.05` from another net's pad is blocked, at `+ 0.05` it's open; cells on the route's own pad are open |
  | `maze_no_way_names_the_grid_and_where` | `MazeFinder.find` gives "No way found on the grid" with `near` set |
  | `thread_layers_joins_runs_with_vias` | runs on Top then Bottom meeting at p give 2 legs and `plan.vias() == [p]` |

  Existing tests change with it: `engines()[1].id() == "maze"`,
  `by_id("maze").can().vias`, `steerable(&MAZE).id() == "topo"`, and in
  `route_engine.rs`, `id_in("grid\n") == "maze"`.
- [x] **Measure** with a throwaway ignored test, `tests/maze_36keys.rs`,
  deleted after. Load `document::read_drawing(&fs::read("/Users/dale/Documents/36Keys.ecad")?)`
  and each placement's footprint with
  `footprints::find(Path::new("../../Library"), name)`; the wanted
  connections are `Connections::new(&copper).list` (as `derived.rs` builds
  them), the 14 that still need a track. **Before deleting `grid.rs`**,
  time `candidates_every(.., &[&TOPOLOGICAL, &GRID], ..)` (Route today).
  After: time `candidates_every(.., &[&TOPOLOGICAL, &MAZE], ..)`, and count
  what Maze alone routes (`candidates_using(.., Some(&MAZE), ..)`, each
  way) with `prefer` off and on. Run it with
  `cargo test -p ecad-core --test maze_36keys -- --ignored --nocapture`.
  Put the counts and seconds in the progress log and this step's note.
- [x] **Docs.** `using.md`'s Grid (example) line (about line 1287) describes
  Maze; `engine/maze.rs` in the `CLAUDE.md` map, `grid.rs` out.

## R11: Rip-up and retry

A `Sequencer` that wraps another and keeps going when a connection fails.

- [ ] Route in the wrapped order. When a connection fails, find the laid
  routes in its way: those whose copper is near where `diagnose` says it
  got stuck (`Why.at`), at most 3.
- [ ] Take them up, route the failed connection first, then lay the ones
  taken up again. Keep the result only if more connections are routed, or
  as many at a lower `suggest::cost`; otherwise put back what was there.
- [ ] Never take up a route the user pinned (hand-edited routes, see
  `laid/` fingerprints) or a hand-drawn track.
- [ ] Limits: each connection is retried at most twice, and a run takes up
  at most 50 routes in all, so it can't loop.
- [ ] Shows in Best of all as its own way (for example "Topological ·
  Shortest first · Rip-up"). `ways_tried` counts it.
- [ ] Tests: a board where routing in the wrong order blocks a connection
  is fully routed with rip-up; a pinned route is never taken up; the run
  stops within its limits.

## R12: Cheap trial routing

- [ ] Add a laid route's copper to the `Router`'s copper index and take it
  away again without cloning the `Drawing` (`Router::with_laid` /
  `without_laid`, or a scoped guard that takes it away when dropped).
- [ ] Update the free-space map for that copper rather than rebuilding it.
  This is the one item left from the PCB plan's Phase 4: the map is still
  rebuilt rather than updated as things move.
- [ ] `suggest_steered` uses it, so Route gets faster for everyone. Measure
  Route all on 36Keys before and after.
- [ ] Tests: adding then taking away leaves the index and map exactly as
  before; results are the same as before for the existing suggestion
  tests.

## R13: PathFinder (negotiated congestion)

- [ ] Add `route_many(&self, job, wanted, each)` to `RouteEngine`, with a
  default that loops `route` the way `suggest_steered` does.
- [ ] A `Negotiated` engine on R10's grid: route every connection while
  letting copper overlap at a price; each cell's cost is base × (1 +
  history) × (1 + present use). Then route every connection again with the
  history raised where cells are over-used. Repeat until nothing overlaps
  or 30 rounds pass.
- [ ] If overlaps are left, lay only the connections that don't overlap and
  report the rest as unrouted, with where they fought.
- [ ] Uses R12 for every trial; Stop and progress work as now (`each`).
- [ ] Shows in Best of all as one way.
- [ ] Tests: two connections that each want the same gap end up sharing it
  in turn rather than one failing; a board with no room stops after its
  round limit with the reason.

## R14: Bus routing for bundles

- [ ] For a bundle (`connections::Bundle`), make a stroke from its trunk
  (`Bundle.trunk`) and route its connections along it with `suggest::sketch`,
  so they run side by side.
- [ ] Offered as a way in Best of all when the connections being routed
  include a bundle of 3 or more; elsewhere it's the same as the engine it
  wraps.
- [ ] Tests: a bundle of 4 between two headers is laid as 4 roughly parallel
  tracks with no clashes; a bundle with no room says why.

## R15: MCTS with A\*

- [ ] A `Sequencer` that explores decisions with Monte Carlo Tree Search:
  which connection next, which layer, which side of an obstacle (as a
  `topo::Guide`). Each rollout routes with A\* (Topological's or Maze's
  finder) on R12's cheap copper.
- [ ] Scores with `suggest::cost` (clashes, then unrouted, then length,
  vias, bends and detours); make anything it needs `pub(crate)`.
- [ ] A seeded RNG (seed in the `Job`), so a run can be repeated and tested.
- [ ] A time budget (default 10 s), and it stops with the best so far when
  the user presses Stop.
- [ ] Tests: with a fixed seed, the same result twice; on a board where
  order matters, it beats Shortest first; Stop returns the best so far.

## R16: Push and shove

- [ ] A result type for routes that move other copper:
  `Shoved { laying: Laying, moved: Vec<(Uuid, Track)>, moved_vias: Vec<(Uuid, Via)> }`.
  `suggest::put` applies it as one undo.
- [ ] When the new track's way is blocked by another net's track or via,
  push that copper aside along its own way, keeping its clearances, and
  push what that runs into in turn, at most 3 deep. Pads and pinned routes
  never move.
- [ ] Used by click routing (the Route tool) first, then offered to Route.
- [ ] Design Check runs after a shove. Anything that would break a rule
  means no shove, and the reason is shown.
- [ ] Tests: a track pushes a neighbour aside and both pass Design Check; a
  via is pushed; a pad is never moved; a shove that would break a rule is
  refused.
- [ ] On 36Keys, check whether the connection beside U1.25's GND via routes
  once the via can be pushed.

## Other algorithms, not planned yet

- **Line probe (Hightower):** fast and makes few bends. A quick first
  try before Maze.
- **Escape routing (fan-out):** gets fine-pitch pads (BGA, QFN) out to
  vias in a regular pattern before anything else is routed. Wanted when a
  board has such a part.
- **River routing:** lays a set of connections that never cross, in order.
  A special case of R14.

## How to add an engine

1. New file `engine/<name>.rs`.
2. If it finds a way between two points: implement `Finder`, return a
   `Plan` (use `thread` for a polyline on one layer, or
   `thread_layers(job, map, &runs, slack)` for one that changes layer), and
   declare
   `pub static <NAME>: Staged = Staged { …, shaper: &BandShaper }`.
3. If it routes many connections together: implement `RouteEngine`
   directly, with `route_many` (after R13).
4. If it decides the order or steering of many connections: implement
   `Sequencer` and add it to `sequencers()` so Route tries it.
5. Add it to `ENGINES` in `engine/mod.rs`.
6. Tests: a clear board, round an obstacle, Design Check clean, keep-outs
   respected, a reason when it fails.
