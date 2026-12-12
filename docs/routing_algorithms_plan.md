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

Replaces Grid (example). New file `engine/maze.rs`; `engine/grid.rs` goes.

- [ ] **Search area:** a box round the connection's two ends, with a 5 mm
  margin, clipped to the board. If no way is found, try again once with
  the whole board.
- [ ] **Pitch:** 0.1 mm, coarsened only to keep within about 1,000,000 cells
  per layer. Snap each end to its nearest free cell; the first and last
  pieces run from the exact pad centre to that cell, as Grid does now.
- [ ] **Blocked cells, once per layer:** mark every cell within clearance +
  half the track width of other nets' copper, keep-outs and the board
  edge, from the `CopperIndex` the `Router` holds. After that, a step is a
  bitmap lookup and not a call to `Router::step`. Cells on the
  connection's own net are open.
- [ ] **Layers and vias:** A\* over (cell, layer). Moving between layers at a
  cell is a via, allowed where `Map::via_fits` says one fits (read it in
  `topo/search.rs`) and costing `topo::VIA_COST`. The ends start and stop
  on their pads' layers (`from.1` and `to.1`, bitmasks).
- [ ] **Costs:** octile distance; a bend costs 0.2 mm; an optional
  preferred direction per layer (across on the top, down on the bottom,
  alternating inside) adds 20 % to steps against it. Off by default.
  Measure it on 36Keys before turning it on.
- [ ] **Threading:** `engine::thread` takes one layer's polyline. Add
  `thread_layers(job, map, &[(Pt, CopperLayer)], from, to, slack)`, which
  threads each layer's run and joins them with vias, or extend `thread` to
  take layers. Keep `thread` for one layer as it is.
- [ ] **Limits:** stop after `MAZE_SEARCH_LIMIT = 2_000_000` cells; then
  `NoWay { reason: "No way found on the grid", near: Some((best cell, layer)) }`
  so `diagnose` can explain it.
- [ ] **Registry:** `pub static MAZE: Staged` with id `"maze"`, name
  `"Maze"`, about "Searches a fine grid on every layer, vias included", and
  `can: Can { steer: false, vias: true }`. It takes Grid's place in
  `ENGINES`. `route_engine.rs` reads a kept `"grid"` as `"maze"`.
- [ ] **Tests** (`tests/maze_engine.rs`, carried over from
  `tests/grid_engine.rs`): a clear board; round an obstacle with Design
  Check clean; keep-outs respected; **a connection that must change layer
  takes a via**; a reason when there's no way; and the search area grows
  when the box round the ends is blocked.
- [ ] **Measure:** on 36Keys, how many of the 14 it routes, and how long
  Route takes now compared with before.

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
   `Plan` (use `thread`, or `thread_layers` after R10, if you found a
   polyline), and declare
   `pub static <NAME>: Staged = Staged { …, shaper: &BandShaper }`.
3. If it routes many connections together: implement `RouteEngine`
   directly, with `route_many` (after R13).
4. If it decides the order or steering of many connections: implement
   `Sequencer` and add it to `sequencers()` so Route tries it.
5. Add it to `ENGINES` in `engine/mod.rs`.
6. Tests: a clear board, round an obstacle, Design Check clean, keep-outs
   respected, a reason when it fails.
