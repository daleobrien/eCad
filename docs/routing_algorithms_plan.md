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

*Design agreed 2026-12-13 (Opus 5.5, with a sub-agent reading the code).
The Code session builds exactly this; if something here can't work, stop
and say what and why.*

*Done 2026-12-13, as written. The first fixture is a pocket in a corner of
a one-layer board, walled by rows of net-less pads with a gap at its
corner that fits one track: a short connection crosses the gap outside the
pocket (it can go round the walls' ends), a long one leaves the pocket by
it. The gap needed widening once (the side row starts at y 31.7, not
31.3) before the long connection could route at all. On 36Keys (20
connections to route, pours' fills counted) the best way routes 10 with
rip-up and 10 without: every rip-up twin laid the same copper as its plain
way, so none shows. Route took 3.8 s before and 9.5 s at first (release):
each twin routed its first pass again before trying. Fixed the same day:
the loop is a `Pass` (`Pass::first`, `Pass::retry`), and in Best of all
the plain way is the first pass and its twin carries on from it, so each
way is routed once; Route now takes 5.6 s, the rest being the tries.*

### What changed from the first sketch

The sketch made rip-up a `Sequencer` wrapping another. It can't be one: a
`Sequencer` only returns an order before routing starts
(`engine/stage.rs`, `order()` and `paint()`), and nothing in it sees a
connection fail. So rip-up is a second way of running the routing loop,
beside `suggest_steered`, and every (engine, order) pair gets a rip-up
twin in Best of all.

It only ever takes up routes **it laid itself in the same run**. Copper
already on the board (hand-drawn tracks, routes laid earlier, pinned or
not) is never touched, so there's no need to check fingerprints.

### The loop: `suggest/rip_up.rs`

```rust
/// How far from where a connection got stuck a route is taken to be in
/// its way, millimetres (the same reach `diagnose` looks in).
pub const RIP_REACH: f64 = 3.0;
/// The most routes taken up for one try.
pub const RIP_AT_ONCE: usize = 3;
/// How many times one connection is retried.
pub const RIP_RETRIES: usize = 2;
/// The most routes taken up in one run, all tries together.
pub const RIP_MOST: usize = 50;

/// `wanted` routed in order as [`suggest_steered`] does, except that a
/// connection that fails takes up the routes this run laid in its way,
/// is routed first, and they are laid again after it; that's kept only
/// when all of them route again. The results in `wanted`'s order (none
/// for a connection the board already joins), or `None` when `go_on`
/// stopped it.
pub fn suggest_rip_up(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    steer: Steer<'_>,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Vec<Suggestion>>
```

Exported from `suggest/mod.rs` with the constants.

1. **First pass**, as `suggest_steered`: on a working clone of the
   drawing, with one `Netlist` and one `Pours`, for each connection in
   order: skip it if `joined`; else `plan_connection_along`; on `Ok`,
   `pours.put` it and keep `laid[i] = Some(laying)`; on `Err`, keep
   `failed[i] = why`. Call `go_on()` after each; `false` returns `None`.
2. **Retry queue:** the failed connections, in order. For each, while
   `tries[i] < RIP_RETRIES` and `taken < RIP_MOST`:
   - No `why.at` (for example `Why::plain`): give up on it.
   - **In its way:** the routes in `laid` (not `i`'s own, none of `i`'s
     net) with copper within `RIP_REACH` of `why.at` on any layer, nearest
     first, at most `RIP_AT_ONCE`. A track's distance is the least
     `Geometry::distance_to_segment(at, a, b)` over its segments minus
     half its width; a via's is `at.distance(via.at) - via.diameter / 2`.
     A connection's net comes from `BoardCopper::new(drawing, footprints)`
     built once: the net of the pad at its `from` (`placement`, `pad`).
     None in its way: give up on it.
   - **Try:** keep a copy of the working drawing and `laid`. Take the
     routes away (their track and via ids and route records, as
     `Reroute::take_away` does), route `i`, then each taken route again
     (from its connection's ends, in the order they were laid). Reset
     `Pours` after taking away and after putting back.
   - **Keep** only when `i` and every taken route are laid: update
     `laid`, clear `failed[i]`. **Otherwise** restore the copy;
     `failed[i]` keeps the reason from this try if it got further (has an
     `at`), else the first.
   - `tries[i] += 1`, `taken += ` the number taken; `go_on()` after each
     try.
3. **Results:** one `Suggestion` per connection that wasn't already
   joined, in `wanted`'s order: `Ok(laid[i])` or `Err(failed[i])`. A
   route laid again after being taken up has its new laying.

Why "all of them route again" and not "as many at lower cost": it can't
make the board worse, it can't loop, and the cost comparison is Best of
all's job anyway (the rip-up way is ranked against the plain one).

### In Best of all: `suggest/candidates.rs`

- In `ways`, after each plain (engine, sequencer) way, when `every` is
  true:
  - if the plain way left nothing unrouted, call `each()` once per
    connection in `order` (keeping progress right) and add nothing;
  - else run `suggest_rip_up` with the same order and steer, `go_on` being
    `each`; `None` returns `out` as stopping does now. Score it with
    `score` and keep it unless `same_copper` matches one already kept.
- Name: the plain way's name plus `" · Rip-up"` (for example "Topological
  · Shortest first · Rip-up"; with one engine, "Shortest first · Rip-up").
- `ways_tried(board, engines, every)`: with `every`, each way that `tries`
  counts twice. Compare (`every == false`) has no rip-up ways.
- Progress in `candidates_card.rs` needs no change: it already sizes the
  bar with `ways_tried`. A rip-up way that runs reports at least as many
  steps as it has connections; extra steps from tries only slow the bar.

### Tests: `tests/rip_up.rs`

The Code session builds the boards. The one freedom is the coordinates of
the first fixture: tune them until the plain Shortest first way leaves the
long connection unrouted.

- `rip_up_routes_what_the_order_blocked`: one copper layer
  (`layer_count = 1`), a wall of net-less pads with one gap that fits one
  track. A short connection whose straight way runs through the gap,
  though it could go round, and a long one that can only pass through it.
  Plain Shortest first routes 1 of 2; `suggest_rip_up` routes 2 of 2, and
  the result passes Design Check.
- `rip_up_never_takes_up_copper_already_on_the_board`: the same wall with
  a hand-drawn track of another net through the gap. Rip-up leaves that
  track as it was (same id and points) and the long connection unrouted.
- `rip_up_puts_back_what_it_took_when_the_try_fails`: a board where taking
  the blocker up frees the failed connection but the blocker then can't
  route again; the result equals the first pass's (same copper).
- `rip_up_gives_up_without_a_place`: a failure whose `Why.at` is `None`
  (the test finder in `tests/engine_choice.rs` gives one) is reported as
  in the first pass, with no try.
- `rip_up_stops_when_asked`: `go_on` returning `false` on its third call
  gives `None`.
- `best_of_all_adds_a_rip_up_twin_only_where_something_failed`: on
  `engine_choice.rs`'s clear `board()`, no " · Rip-up" candidate; on the
  first fixture, "… · Rip-up" candidates, ranked above their plain twins.
- `ways_tried_counts_rip_up_ways`: `ways_tried(_, _, true)` is twice
  `ways_tried(_, _, false)`'s count of pairs tried every way; update the
  existing assertions that count ways (`tests/candidates.rs`,
  `tests/engine_choice.rs`) to match.

### Measure

On 36Keys, with the throwaway ignored test (as R10 did): connections
routed by the best way with and without rip-up, and Route's time. Expect
little: R10 found the 10 that fail are blocked by pads (U2 pads 2 and 3,
U1 pad 25), not by routes laid in the same run, and rip-up only takes up
routes. Report it either way.

### Docs

`using.md`: one sentence where Route's ways are described ("A way that
leaves connections unrouted is also tried with rip-up: …"). The `CLAUDE.md`
map: `suggest/rip_up.rs`. Tick R11 here and in `roadmap.md` Stage 10, and
a progress-log entry.

## R12: Cheap trial routing

*Design agreed 2026-12-13 (Opus 5.5, with an Opus sub-agent reading the
code). The Code session builds exactly this; if something here can't work,
stop and say what and why.*

*Done 2026-12-13, as written, with one change: `plan_connection_in` is
`pub`, not `pub(crate)`, as `tests/suggest_trial.rs` is outside the crate.
`suggest_steered` and rip-up's `Run` grow the router through one helper,
`grow`. Every existing test passes unchanged. On 36Keys (20 connections
to route, pours' fills counted) every way lays the same copper as before
and the best (Maze · Shortest first) still routes 10. Route took 5.55 s
before and 5.3 s after (release). Of the 5.2 s left (timed once): the
pours' fills 2.4 s (85 fills), `Map::new` 1.2 s (95 maps),
`BoardCopper::with_fills` in `joined` 0.45 s and in `through_pour`
0.45 s, `Router::new` 0.05 s (35, was one or two per connection),
`CopperIndex::new` in `lay` 0.01 s (50). `Map::new` is under a quarter,
so an incremental map isn't worth a step yet; the fills are nearly half,
so filling the pours less often is the next saving.*

### What the code does now

Every connection routed in a run (`suggest_steered`, rip-up's `Run::route`)
builds a whole new `Router` from the `Drawing`: `Router::new` makes a
`Netlist`, `NetLimits`, `BoardCopper` (union-find over all copper: each
track against every pad, track and via, then an O(pads²) same-number pass)
and a `CopperIndex`. It does it once in `plan_route_with` and again in
`through_pour` (`pour_link.rs`) when the connection's net has a pour, over
the same copper (no fills). Then each engine route builds a `topo::Map`
(`Ready::new`, `engine/stage.rs`), and `End::reaches` one for each pad
that needs a stub: every shape grown into a contour, one polygon overlay
and one triangulation per layer. Each connection also fills the pours
again once a route has been put (`Pours`), and `joined` and `through_pour`
each build a `BoardCopper` with those fills. Best of all's `score` →
`clearance` (`candidates.rs`) calls `net_of_track` / `net_of_via` in its
inner loops, and each of those builds `net_of_group()`, a `HashMap`, again.

### What changed from the first sketch

The sketch said "update the free-space map rather than rebuilding it". A
`Map` can't be kept between routes: its obstacles leave out the start's
own copper (`Start::owns`) and are grown by that start's gaps and width
(`Router::needs` + `half`), so each connection needs its own, and today
one is built per route anyway. An incremental map would need contours
kept per net class and an incremental overlay and triangulation: a step
of its own, worth it only if measuring says so (see Measure). So R12 makes
the **Router** cheap to grow, and leaves `Map` alone.

Nor is the `CopperIndex` grown shape by shape. New shapes appended to it
would come after the keep-outs, not where a new Router files them, and
order matters: `obstacles` (`topo/space.rs`) makes the contours in
`index.shapes` order for the overlay and triangulation, and `clash` and
`anchor_at` keep the first of equally near shapes. Filing the index again
from the grown copper costs far less than the `Map` each route builds
anyway, and files exactly as a new Router would. Nothing in a run takes
back one route at a time (rip-up's try keeps a clone), so there's no
`undo`.

### The Router grows: `route/mod.rs`

- `Router` derives `Clone` (every field's type already does).
- `pub fn lay(&mut self, laying: &Laying, pad: usize)`, `pad` being the
  connection's `from` pad (an index into `copper.pads`):
  - Appends the laying's tracks to `copper.tracks` and its vias to
    `copper.vias`, in order. `put` adds them to the board the same way, so
    each has the index it would have in a Router built from the drawing
    with the laying put (`Item::Track { track, .. }` and `Item::Via(v)`
    index these vectors).
  - `copper.group` is one `Vec` over pads, then tracks, then vias
    (`track_base`, `start_at`, `net_of_via`). So the new tracks' groups are
    **inserted** at `track_base() + ` the old track count, before the vias',
    and the new vias' groups pushed at the end. Each is `copper.group[pad]`.
    Groups aren't merged with the `to` pad's: `Start::owns` also owns by
    net, every laying is on a net (`Ready::new` refuses a start with none,
    `through_pour` needs the pad's net), and `nets` (group → net) needs no
    change since no group is new. A pour laying's stub from the far pad
    takes the `from` pad's group too: it's the same net. Only
    `Router::guide` (pads not yet joined) would see the difference, and no
    run calls it.
  - Files the index again: `self.index = CopperIndex::new(&self.copper,
    self.limits.widest_gap())`.

### The loops use one Router: `suggest/mod.rs`, `suggest/pour_link.rs`, `suggest/rip_up.rs`

- `pub fn plan_route_in(router: &Router, drawing: &Drawing, netlist:
  &Netlist, request: Request, steer: Steer<'_>) -> Result<Laying, Why>`:
  `plan_route_with` without `Router::new` (it still takes `setup` and
  `style_of` from the drawing); `plan_route_with` becomes `Router::new`
  (`Why::plain("There's no board")` when `None`, as now) + `plan_route_in`.
- `pub(crate) fn plan_connection_in(router: &Router, drawing, footprints,
  netlist, pours: &mut Pours, request, steer) -> Result<Laying, Why>`: the
  same split for `plan_connection_along`, and `through_pour` takes the
  `&Router` rather than building one. `End::reaches` still builds its
  Maps; the fills' `BoardCopper` is unchanged.
- `suggest_steered` builds one `Router` after cloning the drawing (with
  `None`, no board, each connection's result is `Why::plain("There's no
  board")`, as now) and, after each `pours.put(&mut drawing, laying)`,
  calls `router.lay(laying, pad)` with `pad` from `end_pads(router.copper(),
  request.from, request.to).0`. That's always `Some` for a laying, since
  each `End` is a pad's centre; if it's `None`, build the Router again
  with `Router::new` rather than guess. The `Drawing` is still updated:
  the pours, `joined` and the suggestions need it.
- Rip-up's `Run` holds the Router (an `Option`, as above) beside its
  drawing, and `Run::route` uses it the same way. `Pass::first` takes
  `nets` from `router.copper()` rather than its own `BoardCopper::new`
  (pads don't change). `Pass::retry` takes routes up from the middle of
  the run: after `take_away` it builds the Router again from the drawing
  (one `Router::new` per try, not per route), and on a failed try it puts
  back a clone of the Router kept beside `kept_drawing`.
- `clearance` builds `net_of_group()` once and looks tracks and vias up
  in it (`copper.group[copper.track_base() + t]`, and `+ tracks.len() + v`
  for vias).

### Tests

- `route/tests.rs`: `a_laid_route_is_in_the_way_of_the_next`: a router
  with a via of another net already in it; `lay` a laying with a track and
  a via from a pad. `in_the_way` for a start on another net across the new
  track finds it, and for a start on the pad's net doesn't; `start_at` on
  the old via still gives its own net (its group kept its place after the
  new tracks went in).
- `tests/suggest_trial.rs` (new), on small boards with two connections
  where the second must go round the first; the layings compared by their
  copper (tracks' layer, width and points; vias' place and size), since
  each laying has new ids:
  - `a_grown_router_plans_like_a_new_one`: `plan_route_in` with a Router
    grown by the first laying gives the same copper as `plan_route_with`
    on the drawing with the first put;
  - `a_grown_router_joins_through_a_pour_like_a_new_one`: the same with
    `plan_connection_in` / `plan_connection_along` on a net with a pour
    (as in `tests/pour_link.rs`), the first laying being stubs to it.
- Every existing test passes unchanged: `candidates.rs`, `rip_up.rs`,
  `maze_engine.rs`, `pour_link.rs`, `engine_choice.rs`, `src/suggest/tests.rs`
  and the rest. If one changes, stop and say which and how.

### Measure

On 36Keys, with a throwaway ignored test in release (as R10 and R11 did):
Route's time before (5.6 s) and after, and what Best of all's best way
routes (10 of 20 before; it must not change, nor its copper). Also time,
once, how Route splits between `Router::new`, `CopperIndex::new` (in
`lay`), `Map::new`, the pours' fills and `joined` after the change. If
`Map::new` is more than half of what's left, say so in the progress log:
that's the case for an incremental map, as a later step, not R12. If the
fills are, say that too.

### Docs

`file-formats.md` doesn't change (nothing saved). The `CLAUDE.md` map:
`route/` gains "grown as a run lays routes (`Router::lay`)". Tick R12 here
and in `roadmap.md` Stage 10, and a progress-log entry.

## R13: PathFinder (negotiated congestion)

*Design agreed 2026-12-13 (Opus 5.5, with a sub-agent reading the code).
The Code session builds exactly this; if something here can't work, stop
and say what and why.*

### What the code does now

Every way of routing many connections lays them one at a time.
`suggest_steered` (`suggest/mod.rs`) and rip-up's `Pass` (`suggest/rip_up.rs`)
skip a connection the board already `joined`, route it with
`plan_connection_in` (the engine's route, or through a pour when that
costs less), `put` it and grow the one `Router` (R12). A route laid first
is copper in the way of every later one. Rip-up undoes that only when a
failure has an `at` with this run's routes within 3 mm of it.

Maze (R10) searches a grid of cells per connection: a `Window` 5 mm round
the two ends (then the whole board), at `MAZE_PITCH` (0.1 mm) or coarser
past `MAZE_CELLS` per layer. Its blocked cells depend on the connection:
`blocked` leaves its own net's copper open (`start.owns`) and grows other
copper by `router.needs(start, shape) + half`. So a grid of blocked cells
can't be shared between connections of different nets or widths. Its
search keeps nothing between connections. The way it finds is threaded
onto the topological `Map` (`thread_layers`, else `thread`) and pulled
tight by `BandShaper`, so the copper laid is exact even though the grid
judges gaps to half a pitch.

`RouteEngine` routes one connection (`route`). `engines()` is both the
Engine chooser's list (`engine_row.rs`) and what every one-connection tool
uses (the Route tool, Sketch, Paint, Nudge, Re-route, re-flow). Best of
all (`candidates_every` → `ways`) runs each (engine, sequencer) pair once
as a `Pass`, and again with rip-up where it left something unrouted.
`ways_tried(_, _, true)` counts each pair twice; the app sizes the
progress bar as connections × that (`candidates_card.rs`), and
`routing_job.rs` clamps the steps done to the total.

On 36Keys (20 connections to route) the best way routes 10. The 10 left are
blocked by pads too close together, not by each other's routes.

### What changed from the first sketch

- **No `route_many` on `RouteEngine`, and PathFinder isn't in `engines()`.**
  `engines()` feeds the Engine chooser and every one-connection tool,
  where PathFinder means nothing: its `route` could only be Maze's. A
  `route_many` default would have to move `joined`, `Pours`, the grown
  `Router` and `go_on` from `suggest/` into `engine/`, which already
  depends on `suggest` for `Request` and `Why`. And Best of all runs every
  engine with every sequencer, while PathFinder decides its own order by
  negotiating. So PathFinder is a **third routing loop**, beside
  `suggest_steered` and rip-up's `Pass`: `suggest_negotiated`, run once in
  Best of all. "How to add an engine" step 3 changes to match (see Docs).
- **R12 isn't used for the rounds, only for laying.** A trial in a round
  is a path's marks added to or taken off a grid, far cheaper than
  `Router::lay` (which files the copper index again). The rounds never
  change the board. Once they end, the ways are laid one by one with one
  `Router` grown as R12 does.
- **One lattice, but blocked cells per connection.** Congestion (marks and
  history) is one whole-board grid per layer, shared by every connection.
  Blocked cells stay per connection, as Maze's `blocked` makes them (own
  net open, clearance by class, plus its half width), on that
  connection's window cut from the same lattice. They are made in round
  1 and kept (made again only when a window widens, below): the board's
  copper doesn't change during the rounds.
- **Overlaps left don't mean "lay only the clean ones".** The clean ones
  are laid first; then each that still fought gets one try, threaded onto
  the exact map round what's laid. That can only add legal routes. Those
  that fail are unrouted, with where they fought as the `Why`'s `at`.
  On the second test board below this lays 1 of 2, where the sketch
  would lay none.
- **The round kept is the one with the fewest fights**, not the last.
  Once the present factor stops rising, it stops after 6 rounds without
  fewer fights.
- **A way that keeps fighting gets more room.** Maze's window, 5 mm round
  the two ends, is wide enough for one connection alone, but the one
  that gives way in a fight may have to go further round. Every 2
  rounds, the window of each way still fighting doubles its margin, up
  to the whole board.
- **It runs only where it can help:** when no way before it routed
  everything without clashes. It has no rip-up twin.

### Shared grid code: `engine/maze.rs`

Maze's search is split so PathFinder calls the same code. Maze must lay
exactly the same copper afterwards (every existing test unchanged, and the
36Keys check under Measure).

- `Window` gains two constructors and nothing else changes in it:

  ```rust
  /// The whole board's box as `round` makes it with no margin: the
  /// lattice every connection's part is cut from.
  pub(crate) fn board(outline: &[Pt]) -> Option<Window>
  /// The cells of `self` whose centres are inside the box round `a` and
  /// `b` grown by `margin` (`None`: all of them), as a window on the same
  /// lattice, and the column and row of its first cell in `self`.
  pub(crate) fn part(&self, a: Pt, b: Pt, margin: Option<f64>) -> (Window, (usize, usize))
  ```

  `board` is `round(outline[0], outline[0], outline, None)`. `part` keeps
  `pitch`, sets `origin = self.at((i0, j0))`, and clips to `self`. Also
  `pub(crate) fn nx(&self)`, `ny`, `cells` and `cell` (now private) for
  PathFinder's index sums.
- `blocked` keeps its signature and becomes a wrapper:
  `blocked_for(job, map.start(), map.half(), window, layer)`, with
  `pub(crate) fn blocked_for(job: &Job, start: Start, half: f64, window:
  &Window, layer: CopperLayer) -> Vec<bool>` holding today's body. The
  rounds have no `Map`.
- A via's fit without a map: `Map::via_fits`'s body moves to
  `pub(crate) fn via_fits(router: &Router, start: Start, via_radius: f64,
  outline: &[Pt], p: Pt) -> bool` in `topo/search.rs`, exported from
  `topo` as `pub(crate)`; `Map::via_fits` calls it.
- The A\* moves out of `MazeFinder::search` into:

  ```rust
  /// What a grid step costs on top of Maze's own: factors of 1 or more,
  /// so the estimate never overestimates.
  pub(crate) trait Toll {
      /// On a step onto `cell` (an index into the window's cells) on
      /// stack layer `k`.
      fn step(&self, k: usize, cell: usize) -> f64;
      /// On a via at `cell`.
      fn via(&self, cell: usize) -> f64;
  }

  /// The cheapest way across `window` from `from` to `to` (each a point
  /// and its layers as a bitmask), on cells `shut` leaves open (one Vec
  /// per stack layer), with a via where `fits(cell, centre)` says one
  /// fits; each step's cost times `toll`'s. The way's states, start
  /// first (`k * window.cells() + cell`), or why there's none.
  pub(crate) fn find_path(
      job: &Job,
      window: &Window,
      shut: &[Vec<bool>],
      fits: &mut dyn FnMut(usize, Pt) -> bool,
      ends: ((Pt, u32), (Pt, u32)),
      prefer: bool,
      toll: Option<&dyn Toll>,
  ) -> Result<Vec<usize>, NoWay>

  /// `path` as runs, layer by layer, from `from` to `to`, straightened.
  pub(crate) fn runs_of(window: &Window, stack: &[CopperLayer], path: &[usize], from: Pt, to: Pt) -> Vec<Run>

  /// The corridor on `map` that follows `runs`: threaded layer by layer,
  /// or the whole way at once if that fails (Maze's fallback).
  pub(crate) fn follow(job: &Job, map: &Map, runs: &[Run], from: (Pt, u32), to: (Pt, u32)) -> Result<Plan, NoWay>
  ```

  A step costs `pitch * length * face * prefer * toll.step(k, next)`, plus
  `BEND_COST` (not tolled); a via `VIA_COST * toll.via(at)`. With `None`
  every factor is 1, so Maze's costs are bit for bit as now.
  `MazeFinder::search` becomes `blocked` per layer, `find_path` (its
  `fits` the per-search `Vec<u8>` cache over `map.via_fits`, as now), and
  `runs_of`; `MazeFinder::find`'s threading tail becomes `follow`.
- `engine/stage.rs`: `Ready::new`'s first part becomes
  `pub(crate) struct Aim { start, net, width, half, from, to }` and
  `Aim::new(job, request) -> Result<Aim, Why>`; `Ready` keeps its fields
  (the tests read them) and `Ready::new` is `Aim::new` plus `Map::new`.
  The end of `Staged::route` (the `Ends`, the style, the shaper) becomes
  `Ready::shape(&self, job, request, plan: &Plan, shaper: &dyn Shaper) -> Laying`.
- `pub(crate) fn lay_runs(job: &Job, request: Request, runs: &[Run]) ->
  Result<Laying, Why>` in `engine/maze.rs`: `Ready::new`, then `follow`
  (a `NoWay` through `diagnose`, as `Staged::route` does), then
  `ready.shape(job, request, &plan, &BandShaper)`.

### The rounds: `engine/negotiate.rs` (new)

**Constants:**

| Name | Value | What |
|---|---|---|
| `pub const NEGOTIATE_ROUNDS: usize` | `30` | the most rounds |
| `const NEGOTIATE_STALL: usize` | `6` | rounds without fewer fights, once the present factor is at its cap, before it stops |
| `const NEGOTIATE_WIDEN: usize` | `2` | every this many rounds, a way still fighting has its window's margin doubled |
| `const PRESENT_FIRST: f64` | `0.5` | the present factor in round 2 (round 1 is 0) |
| `const PRESENT_GROWTH: f64` | `1.5` | the present factor's growth each round after |
| `const PRESENT_MOST: f64` | `100.0` | its cap, so costs stay well inside `f32` |
| `const HISTORY_STEP: f64` | `0.5` | added to a cell's history each round it's over-used |

These are starting values. The tests below and 36Keys may need others;
change them only after measuring, and put the values used in the note.

**What it holds** (all private):

- `Crowd`: `board: Window` (from `Window::board`), `marks: Vec<u16>` and
  `history: Vec<f32>`, both indexed by board state
  `k * board.cells() + cell`. On 36Keys (109 × 76 mm, 4 layers, 0.1 mm)
  that's 830,000 cells a layer, 20 MB for both.
- `Lane`, one per connection: its `Aim`; its `Area` (`window` and `at`
  from `board.part(from, to, Some(MAZE_MARGIN))`, `shut` from
  `blocked_for` per layer, `fits: Vec<u8>` cached across rounds; and
  its `margin`, `MAZE_MARGIN` at first, `None` once it is the whole board); its
  `reach` and `via_reach` (below); `path: Vec<usize>` (board states) and
  `marked: Vec<u32>` (board states, sorted, each once).
- `Price<'a> { crowd, area, present }` implements `Toll`. It turns a
  window cell into a board state with the area's `at`, then:
  - `step`: `(1 + history[s]) * (1 + present * marks[s])`;
  - `via`: the same with the largest history and the largest marks of
    that cell over every layer.

**Marks.** A path marks every board state within `reach` of each of its
cells, on that cell's layer, and within `via_reach` of a via's cell on
every layer (a via is two path states on one cell). Stamp with a disc of
cell offsets made once per radius (cells whose centre is within it). With
`gap` the largest `limits.gap_between(Some(a), Some(b))` over the run's
nets `a ≠ b` (0 with one net) and `wide` the largest half width in the
run:

- `reach = half + gap + wide`;
- `via_reach = setup.via.0 / 2 + gap.max(limits.fab.via_gap) + wide`.

So a centreline inside another net's marks is too close to it. That's
exact (to the grid) when every track has one width, and errs safe by
`wide - half` when classes differ. A via's own size counts only as
`wide`; threading checks vias exactly, so a via the grid let through and
the map doesn't is moved by `follow`'s fallback. Accepted.

`marks` counts lanes. Same-net copper may touch, so before a lane is
routed or checked, the marks of **every lane of its net** are taken off,
and put back after. What's left at a state is other nets only.

**A fight.** A lane fights when a state on its path has marks left (its
net's off). `Fight { at: Pt, nets: Vec<usize> }`: the centre of the first
such state, and the nets of the lanes whose `marked` holds any such state
(`binary_search`), sorted, each once.

**API:**

```rust
/// What the rounds found for one connection.
pub enum Settled {
    /// A way on the grid, layer by layer, and where it still shares room
    /// with other nets' ways, if it does.
    Way { runs: Vec<Run>, fight: Option<Fight> },
    /// No way on the grid even with the board to itself.
    None(Why),
}

pub struct Rounds {
    /// One for each request, in order.
    pub settled: Vec<Settled>,
    /// How many rounds ran.
    pub rounds: usize,
    /// How many ways still fought in the round kept.
    pub fighting: usize,
}

/// Every one of `requests` routed on Maze's grid at once, with negotiated
/// congestion: ways may share room at a price that grows each round
/// where they do, until none does or the rounds run out. `go_on` is
/// called after each search; `None` when it stopped the work.
pub fn negotiate(job: &Job, requests: &[Request], go_on: &mut dyn FnMut() -> bool) -> Option<Rounds>
```

Exported from `engine/mod.rs` with `NEGOTIATE_ROUNDS`, `Settled`, `Fight`
and `Rounds`.

**The loop:**

1. **Round 1**, present 0, history 0, in `requests` order. Each lane:
   `Aim::new` (an `Err` is `Settled::None` at once); its area; take its
   net's marks off; `find_path` with `Price` (factors are all 1 here);
   turn the path's window states into board states (the area's `at`);
   stamp it; put its net's marks back. "No way found on the grid" in its
   area (not the "too close" reasons, which come back at once as Maze's
   do): try once more with the whole board (`board.part(.., None)`, the
   area kept if found). Still none: `Settled::None(diagnose(router,
   start, half, no))`, and the lane is out of the rounds. `go_on()` after
   each lane.
2. **After each round:** work out each lane's fight. If the number
   fighting is below the fewest so far, or equal (the later wins), keep a
   copy of every lane's path and fight. If none fights, stop. Else add
   `HISTORY_STEP` to the history at every over-used state (a fighting
   lane's path states with other nets' marks). After every
   `NEGOTIATE_WIDEN`th round, each lane still fighting doubles its margin
   (5, 10, 20 mm, …; `None` once its part is the whole board) and its
   area is made again; its path stays valid, as the new part holds the
   old.
3. **Round r ≥ 2**: present `(PRESENT_FIRST * PRESENT_GROWTH^(r-2)).min(PRESENT_MOST)`.
   Only the lanes that fought are routed again, in `requests` order,
   as in round 1 (their own old marks taken off with their net's). The
   lane it fought with usually fights too, so both move. If
   a search fails now (it shouldn't: every factor is finite), the lane
   keeps its old path. `go_on()` after each.
4. **Stop** when none fights, after `NEGOTIATE_ROUNDS`, or when the
   present factor has been at `PRESENT_MOST` (from round 16) for
   `NEGOTIATE_STALL` rounds without the fewest fighting falling (so a
   hopeless board stops after about 22 rounds). The result
   is the kept round: its paths as runs (`runs_of` on the board window,
   the path being board states), each with its fight.

Everything is in a fixed order and nothing is random, so a run repeats
exactly.

**Cost and memory.** Areas are made in round 1, and again only when
widened. A search holds about `area cells × layers × 10` bytes while it
runs (as Maze's do: 33 MB on the whole of 36Keys). A lane's area is
`cells × (layers + 1)` bytes, kept to the end: on 36Keys up to a few
hundred thousand cells for a 5 mm area, 4 MB for the whole board.

### The run: `suggest/negotiate.rs` (new)

```rust
/// What PathFinder made of the connections asked for.
pub struct Negotiated {
    /// One for each connection the board didn't already join, in
    /// `wanted`'s order.
    pub suggestions: Vec<Suggestion>,
    /// How many rounds it took (1 when nothing fought).
    pub rounds: usize,
    /// How many still fought in the round kept.
    pub fighting: usize,
}

/// `wanted` routed together by PathFinder on Maze's grid
/// ([`crate::engine::negotiate`]), then laid one by one: the ways that
/// didn't fight first, then the rest, each threaded onto the map round
/// what's laid. `go_on` is called after each search and each laying;
/// `None` when it stopped the work.
pub fn suggest_negotiated(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Negotiated>
```

Exported from `suggest/mod.rs` with `Negotiated`.

1. One `Netlist`, a working clone of the drawing, one `Router` (`None`:
   every connection is `Why::plain("There's no board")`, as now), one
   `Pours`.
2. Leave out each connection `joined` already joins. The rest become
   `Request`s (no layers, no width, as `suggest_steered` makes them).
3. The `Job` as `plan_route_in` builds it: its setup and `style_of` move
   into a private helper both share. `engine::negotiate(&job, &requests,
   go_on)?`.
4. **Laying.** The `Way`s with no fight, in order, then those with one,
   in order. For each: `joined` again (an earlier laying of its net may
   join it now; then it's left out, as `suggest_steered` does), else
   `direct = lay_found(&router, &drawing, &netlist, request, &runs)` and
   `result = plan_connection_with(&router, &drawing, footprints, &netlist,
   &mut pours, request, direct)`. On `Ok`, `pours.put` and `grow` (R12).
   An `Err` for a way that fought becomes
   `Why { reason, at: Some(fight.at), fix: None }` with
   `reason = format!("Needs the room {} takes here (no way found in {} rounds)", names, rounds)`,
   `names` the fight's nets by `router.net_name`, joined with " and ", at
   most 3. A way that didn't fight keeps `lay_found`'s `Why`.
   `go_on()` after each.
5. `Settled::None` keeps its `Why`. Results in `wanted`'s order.

Two small splits, so the laying goes through the same code as every other
way:

- `suggest/mod.rs`: `pub(crate) fn lay_found(router: &Router, drawing:
  &Drawing, netlist: &Netlist, request: Request, runs: &[Run]) ->
  Result<Laying, Why>`: `plan_route_in`'s setup and style, then
  `engine::lay_runs`.
- `suggest/pour_link.rs`: `pub(crate) fn plan_connection_with(router,
  drawing, footprints, netlist, pours, request, direct: Result<Laying,
  Why>) -> Result<Laying, Why>`: `plan_connection_in` after its first
  line, so a pour still wins where it costs less.
  `plan_connection_in` is `plan_route_in` then `plan_connection_with`.

The rounds treat a pour's net like any other, so a connection that ends
up going through its pour held grid room it didn't need. Accepted: it
only frees room when laid.

### In Best of all: `suggest/candidates.rs`

- `pub const PATHFINDER_SHARE: usize = 3`: how many ways' worth of steps
  PathFinder counts for the progress (round 1, the laying, and as many
  again for later rounds). Exported from `suggest/mod.rs`.
- In `ways`, after every (engine, sequencer) way, when `every`:
  - if a kept candidate routed everything with no clashes
    (`routed == suggestions.len() && clashes == 0`), or there are more
    than 200 connections, call `each()` `PATHFINDER_SHARE × n` times
    (`n = wanted.len()`) and add nothing;
  - else run `suggest_negotiated` on `ShortestFirst.order(board, wanted)`,
    `go_on` being `each` counted; `None` returns `out` as stopping does
    now. Score it as `"PathFinder"` and `keep` it (it's dropped if it
    lays the same copper as a way already kept). Then call `each()` until
    it has been called `PATHFINDER_SHARE × n` times in all.
- No rip-up twin: the laying already gives the ways that fought a try
  after the clean ones, and R11 found rip-up twins lay their plain way's
  copper on 36Keys.
- `ways_tried(_, _, true)` adds `PATHFINDER_SHARE`; with `false` it's as
  now. Compare has no PathFinder way.
- More than `PATHFINDER_SHARE × n` steps (many rounds) fill the bar early;
  `routing_job.rs` clamps to the total, so nothing breaks.

**The app doesn't change.** Route's card sizes its bar with `ways_tried`,
lists candidates by name, and lays the one chosen as any other.
PathFinder isn't in `engines()`, so the Engine chooser and every
one-connection tool are as before.

### Tests

The boards are R11's, unchanged. If PathFinder doesn't settle
`crowded()` within its rounds, tune the constants (and say so), not the
board.

The walled boards of `tests/rip_up.rs` move to `tests/common/mod.rs`
(with `#![allow(dead_code)]`, since each test file uses only some):
`TOP_ROW`, `SIDE_ROW`, `GAP`, `pin`, `part`, `placement`, `pad`, `row`,
`walled`, `crowded`, `both_inside`, `clear`, `wanted`, `plain`, `routed`,
`board_of`, `errors`, `copper`. `tests/rip_up.rs` uses `mod common;` and
its tests don't change but for the count below.

In `engine/tests.rs`:

| Test | Checks |
|---|---|
| `a_part_of_the_board_lattice_shares_its_cells` | for a part, `part.at((i, j)) == board.at((i + i0, j + j0))` at its corners; `part(.., None)` is the board |
| `a_toll_sends_the_grid_search_round` | `across()` on one layer with no copper between the ends: `find_path` with no toll keeps within 0.5 mm of y = 0; with a toll of 50 on cells with x 9–11 and \|y\| < 3, its path passes \|y\| ≥ 3 at x = 10 |
| `marks_reach_clearance_plus_both_half_widths` | a path along a row marks a cell `reach − 0.05` from it and not one `reach + 0.05` away |

In `tests/negotiate.rs` (new):

- `pathfinder_routes_what_the_order_blocked`: `crowded()`. Plain Shortest
  first routes 1 of 2; `suggest_negotiated` routes 2 of 2, `fighting ==
  0`, `rounds >= 2`, and Design Check has no errors. Both want the gap
  in round 1; one ends up giving way (the long one can go round the
  short one's far pad), rather than one failing.
- `pathfinder_lays_one_and_says_where_the_other_fought`: `both_inside()`
  (room for one). 1 of 2 routed; the other's `Why.at` is within 1.5 mm of
  `GAP`, its reason contains "rounds", `fighting == 2`.
- `pathfinder_settles_in_one_round_on_a_clear_board`: `clear()`. 1 of 1
  routed, `rounds == 1`, `fighting == 0`.
- `pathfinder_says_why_when_there_is_no_way`: `maze_engine.rs`'s board
  with the keep-out across it (its builder copied into `tests/common`).
  `Err` with a reason, not the fight's (no "rounds"), and `rounds == 1`.
- `pathfinder_is_the_same_twice`: `crowded()` twice, same `copper`.
- `pathfinder_stops_when_asked`: `go_on` false on its third call gives
  `None`, called 3 times.
- `best_of_all_adds_pathfinder_only_where_nothing_routed_everything`:
  `candidates_every` with `[&TOPOLOGICAL]`. On `clear()` and on
  `crowded()` (its rip-up twin routes both) no "PathFinder" candidate; on
  `both_inside()`, a "PathFinder" candidate, or one with the same
  `copper` as `suggest_negotiated`'s (`keep` drops a copy).

Counts that change: in `tests/rip_up.rs`'s `ways_tried_counts_rip_up_ways`,
`2 * pairs + PATHFINDER_SHARE` and `2 * ways_tried(false) +
PATHFINDER_SHARE`; in `tests/engine_choice.rs`, the failing-engine test
compares with `ways_tried(&board, &[&TEST], true) - PATHFINDER_SHARE`.
Every other existing test passes unchanged, Maze's included. If one
doesn't, stop and say which and how.

### Measure

On 36Keys, with a throwaway ignored test in release
(`tests/negotiate_36keys.rs`, as R10–R12 did), deleted after:

- **Before any change**, save Maze · Shortest first's `copper` to a file
  in the scratch folder; after the split it must be the same.
- `suggest_negotiated` on the 20, Shortest first order: how many it
  routes, `rounds`, `fighting`, and its time split once: making the areas,
  the searches of each round (how many, how long), the laying. Also how
  many lanes were widened, and to what margin.
- Route (`candidates_every` with `[&TOPOLOGICAL, &MAZE]`): its time
  before (5.3 s) and after, and the best way's count (10 of 20; it must
  not drop).

Expect PathFinder to route 10 too: the 10 left are blocked by pads, and
negotiation only shares room between this run's routes. It earns its
place on boards where routes block each other, as in the test boards.
Say so either way. If it adds more than 3 s to Route, first raise
`PRESENT_GROWTH` (the cap, and so the stall rule, come sooner) or lower
`NEGOTIATE_STALL`, then `NEGOTIATE_ROUNDS`, before anything else, and say
what helped.

### Docs

`using.md`: one sentence where Route's ways are described ("When no way
routes everything, Route also tries PathFinder: every connection routed
at once, sharing room at a price that rises until they settle; it shows
as one more way."). "How to add an engine" step 3 becomes: "If it routes
many connections together: a loop in `suggest/` beside
`suggest_steered`, rip-up's `Pass` and `suggest_negotiated`, run as a
way in `candidates.rs`'s `ways`". The `CLAUDE.md` map: `engine/` gains
`negotiate.rs` (PathFinder's rounds on Maze's grid), `suggest/` gains
`negotiate` (the PathFinder run and its laying). `file-formats.md`
doesn't change. Tick R13 here and in `roadmap.md` Stage 10, and a
progress-log entry.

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
