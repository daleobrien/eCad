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
| R14 | **Bus routing** for bundles | Lays a bundle of connections between two parts as parallel tracks along one spine. (36Keys' only bundle, U1 ⇄ U2, turned out not to be one: see R14.) |
| R15 | **MCTS with A\*** | Searches the order and engine of the connections round a stuck one (see R15: not layers or sides). It needs R12. |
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
| R14 Bus routing | Opus 5.5, high (done; revised for offset lines) | Sonnet 5.5, medium | The design pins down the spine, the offset lanes, the fans and the fallback; the code reuses `route_along`, `band::finish`, the laid-route record and R12's loop. |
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

*Done 2026-12-13, as written but for the laying, which holds the
others' room (below): laid as first designed, `crowded()` settled in
round 10 but its short way, pulled tight while the long one wasn't laid
yet, closed the gap the rounds had left. Other small changes: the
board's grid way held half a pitch wider either side (exactly as wide,
the long one still couldn't be threaded past it, its room 0.1 mm);
`Window::pitch` and `engine::board_pitch`; `Router::lay` split into
`add` and `refile`; the marks tests on a 0.1 mm grid use the nearest
cell to each "± 0.05" distance; `walled_off()` in `tests/common` has
`maze_engine.rs`'s 40 × 30 mm outline, as `suggest_negotiated` reads the
board's own. No constant tuned: `crowded()` settles in round 10
(`fights` 2 nine times, then 0), `both_inside()` stops by the stall
rule. 36Keys has changed since the design: 14 connections, 3 joined
already, so 11 to route. PathFinder routes 8, as Maze · Shortest first
does (the 3 left are blocked by pads), in 2 rounds (2 ways fought in
round 1, 2 searches in round 2, none widened), 0.65 s: round 1 0.17 s
(making areas 0.02 s), round 2 under 1 ms, the laying 0.34 s, the rest
setting up (`joined`, the pours' ways). Two keys (0.25 mm and 0.5 mm
tracks, 0.2 mm gaps), 830,000 cells a layer on 4 layers at 0.1 mm: the
crowd is 21.6 MB. It is Route's best: 99.5 mm, 12 vias, score 1.64,
against Maze · Shortest first's 102.6 mm, 10 vias, 1.66. Route took
4.2 s before and 4.9–5.0 s after (release); Maze lays the same copper
as before. Where a way routes everything (the 8, alone), PathFinder
would score 1.63 against the best way's 1.65 (scored without the
margin): a small gain, so it stays off there.*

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
- **One lattice, but blocked cells per connection.** Congestion is one
  whole-board grid per layer: history shared by every connection, marks
  one set per kind of lane (below).
  Blocked cells stay per connection, as Maze's `blocked` makes them (own
  net open, clearance by class, plus its half width), on that
  connection's window cut from the same lattice. They are made in round
  1 and kept (made again only when a window widens, below): the board's
  copper doesn't change during the rounds.
- **Overlaps left don't mean "lay only the clean ones".** The clean ones
  are laid first; then each that still fought gets a try, threaded onto
  the exact map round what's laid (then Maze's own, below). That can only add legal routes. Those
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
  everything without clashes (why, under Best of all). It has no rip-up
  twin.
- **Marks are exact per class.** Each kind of lane (its half width, its
  net's gap, its pair partner) reads its own marks, stamped for it, so
  mixed classes lose no gap that fits. Vias are marked by their real size.
- **A connection that goes through its pour leaves the rounds.** Pour or
  not is decided in round 1, as `plan_connection_in` decides it; a pour
  lane holds only its stubs' room.
- **A way that won't lay gets Maze's own try** round what's laid, so when
  the rounds never settle, PathFinder is at worst the clean ways plus a
  Maze pass over the rest. Route's pick is never worse than Maze ·
  Shortest first, as that way is still among those it picks from.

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
| `const MARK_KEYS: usize` | `8` | the most kinds of lane given their own marks (below) |

They are tuned only as "Tuning" below says, and the values used go in
the note.

**What it holds** (all private):

- `Key { half: f64, gap: f64, partner: Option<usize> }`: a kind of lane.
  `half` its half width, `gap` its net's `limits.gap(Some(net))`,
  `partner` its differential pair's other net
  (`NetLimits::partner(net) -> Option<usize>`, new, from `pair_gap`'s
  keys). Lanes with equal keys share marks.
- `Crowd`: `board: Window` (from `Window::board`); `keys: Vec<Key>`, in
  the order first met in `asks`; per key `marks: Vec<u8>` (board states,
  `k * board.cells() + cell`) and `via_marks: Vec<u8>` (board cells: a via
  goes through every layer); one `history: Vec<f32>` (board states), shared
  by every key. Counts saturate at 255 (`saturating_add`/`_sub`; a
  `debug_assert` that they never get there).
- `Lane`, one per connection: its `Aim`; its key's index; its `Area`
  (`window` and `at` from `board.part(from, to, Some(MAZE_MARGIN))`,
  `shut` from `blocked_for` per layer, `fits: Vec<u8>` cached across
  rounds; and its `margin`, `MAZE_MARGIN` at first, `None` once it is the
  whole board); `path: Vec<usize>` (board states); `marked: Vec<(Vec<u32>,
  Vec<u32>)>` (per key, the states it stamped in `marks` and the cells in
  `via_marks`, each sorted, each once); and
  `fixed: bool` (a pour lane, below: stamped once, never routed again).
- `Price<'a> { crowd, area, key, present }` implements `Toll`. It turns a
  window cell into a board state with the area's `at`, then:
  - `step`: `(1 + history[s]) * (1 + present * marks[key][s])`;
  - `via`: `(1 + h) * (1 + present * via_marks[key][cell])`, `h` the
    largest history of that cell over every layer.

**Marks, exact per key.** A clash between copper of nets `a` and `b` is
what `Router::needs` says: closer than `g = limits.gap_between(Some(a),
Some(b))` (a pair's own gap, else the larger of the two nets'), or
`gv = g.max(limits.fab.via_gap)` when either piece is a via. A lane
stamps its copper into **every key's** marks with the radius that key's
lanes need from it. For a key `K` (asking) and a lane of net `m`, half
`hm` (stamping), with `g = K.partner == Some(m) ? pair gap : K.gap.max(limits.gap(Some(m)))`,
`r = setup.via.0 / 2`:

| Stamped | into | radius, from the cell's centre |
|---|---|---|
| a path state (track) | `marks[K]`, its layer | `K.half + g + hm` |
| a via's cell | `marks[K]`, every layer | `K.half + gv + r` |
| a path state (track) | `via_marks[K]` | `r + gv + hm` |
| a via's cell | `via_marks[K]` | `r + gv + r` |

A via is two path states on one cell. Stamp with a disc of cell offsets
made once per radius (cells whose centre is strictly within it). So a
lane's centreline (or via) in its own key's marks is too close to the
lane that stamped them, and outside them is clear, to the grid's half
pitch, whatever the two classes. Threading checks everything again
exactly.

The keys are known before round 1 (every lane's `Aim` first). More than
`MARK_KEYS` (a board of many classes and pairs): the first seven, in
`asks` order, are kept, and every later kind shares an eighth with the
largest half and the largest gap among them, no partner. Those lanes err
safe, by at most their key's width over their own; every lane of the
first seven is exact.

Same-net copper may touch, so before a lane is routed or checked, the
marks of **every lane of its net** are taken off (from every key), and
put back after. What's left is other nets only.

**A fight.** A lane fights when a state on its path has marks left in
its key (its net's off), or a via's cell has `via_marks` left.
`Fight { at: Pt, nets: Vec<usize> }`: the centre of the first such
state, and the nets of the lanes whose `marked[key]` holds any such state
or cell (`binary_search`), sorted, each once. A fixed lane is never checked: it
can't move, so the lane that meets it fights, and pays to cross it.

**API:**

```rust
/// One connection to route, and another way to make it that the rounds
/// can't move (through its pour: what it costs, as `pour_link::cost`
/// counts, and its copper), if there is one.
pub struct Ask {
    pub request: Request,
    pub pour: Option<(f64, Laying)>,
}

/// What the rounds found for one connection.
pub enum Settled {
    /// A way on the grid, layer by layer, and where it still shares room
    /// with other nets' ways, if it does.
    Way { runs: Vec<Run>, fight: Option<Fight> },
    /// Its pour costs no more than its way on the grid: made through the
    /// pour, its stubs' room held from round 1 on.
    Pour,
    /// No way on the grid even with the board to itself, and no pour.
    None(Why),
}

pub struct Rounds {
    /// One for each ask, in order.
    pub settled: Vec<Settled>,
    /// How many rounds ran.
    pub rounds: usize,
    /// How many ways still fought in the round kept.
    pub fighting: usize,
    /// How many fought after each round, first to last: for the tests and
    /// for tuning.
    pub fights: Vec<usize>,
}

/// Every one of `asks` routed on Maze's grid at once, with negotiated
/// congestion: ways may share room at a price that grows each round
/// where they do, until none does or the rounds run out. `go_on` is
/// called after each search; `None` when it stopped the work.
pub fn negotiate(job: &Job, asks: &[Ask], go_on: &mut dyn FnMut() -> bool) -> Option<Rounds>
```

Exported from `engine/mod.rs` with `NEGOTIATE_ROUNDS`, `Ask`, `Settled`,
`Fight` and `Rounds`.

**The loop:**

1. **Before round 1**, each lane's `Aim::new` (an `Err` is
   `Settled::None` at once, unless it has a pour: then it is `Pour`,
   stamped in round 1 as below) and its key; then the crowd, with every
   key. **Round 1**, present 0, history 0, in `asks` order. Each lane:
   its area; take its net's marks off; `find_path`
   with `Price` (factors are all 1 here); turn the path's window states
   into board states (the area's `at`); stamp it; put its net's marks
   back. "No way found on the grid" in its area (not the "too close"
   reasons, which come back at once as Maze's do): try once more with the
   whole board (`board.part(.., None)`, the area kept if found). Still
   none and no pour: `Settled::None(diagnose(router, start, half, no))`,
   and the lane is out of the rounds. `go_on()` after each lane.
   **A lane with a pour**, once searched: its grid estimate is its path's
   length (the straightened runs, millimetres) plus `VIA_COST` per layer
   change, the terms `pour_link::cost` counts. If the pour's cost is no
   more, or no way was found: its path's marks come off, its pour's
   tracks (each by its own half width, as segments: cells within the
   radius of the segment) and vias (by their own radius) are stamped
   instead, it is `fixed`, and it is `Settled::Pour`. Else its pour is
   forgotten and it is a lane like any other.
2. **After each round:** work out each lane's fight, and push how many
   fight to `fights`. If that's below the fewest so far, or equal (the
   later wins), keep a copy of every lane's path and fight. If none
   fights, stop. Else add `HISTORY_STEP` to the history at every
   over-used state (a fighting lane's path states with marks left in its
   key; a via's cell with `via_marks` left adds to that cell on every
   layer). After every `NEGOTIATE_WIDEN`th round, each lane still
   fighting doubles its margin (5, 10, 20 mm, …; `None` once its part is
   the whole board) and its area is made again; its path stays valid, as
   the new part holds the old.
3. **Round r ≥ 2**: present `(PRESENT_FIRST * PRESENT_GROWTH^(r-2)).min(PRESENT_MOST)`.
   Only the lanes that fought are routed again, in `asks` order, as in
   round 1 (their own old marks taken off with their net's). The lane it
   fought with usually fights too, so both move. If a search fails now
   (it shouldn't: every factor is finite), the lane keeps its old path.
   `go_on()` after each.
4. **Stop** after round r when none fights; or r is `NEGOTIATE_ROUNDS`;
   or the present factor was at `PRESENT_MOST` in each of the last
   `NEGOTIATE_STALL` rounds and none of them lowered the fewest fighting.
   With the values above the cap is reached in round 16 (0.5 × 1.5¹⁴ ≈
   146), so a board that never improves stops after round 21. The result
   is the kept round: its paths as runs (`runs_of` on the board window,
   the path being board states), each with its fight.

Everything is in a fixed order and nothing is random, so a run repeats
exactly.

**It always ends.** At most `NEGOTIATE_ROUNDS` rounds; in each at most
one search per lane (two in round 1); each search closes at most
`MAZE_SEARCH_LIMIT` states, as Maze's do; a lane's margin doubles at
most until it is the whole board (6 times on 36Keys); every price is
finite (history at most 0.5 × 30 = 15, present at most 100, marks at most
255). So it ends after at most `n × (NEGOTIATE_ROUNDS + 1)` searches,
whether or not it settles; the laying after adds at most two tries per
connection.

**What is kept if it never settles:** the round with the fewest
fighting. The laying then lays the ways that didn't fight, then gives
each that did its negotiated way and, failing that, Maze's own route
round what's laid (below). So at worst it is the clean ways plus a Maze
pass over the rest, in Shortest first order.

**Never worse for Route.** PathFinder is one more candidate. Route lays
the best of all by `Cost::compare` (clashes, then unrouted, then
quality), Maze · Shortest first among them (when Maze is in `engines()`,
as it is), and `keep` drops only a candidate with exactly the same
copper as one kept. So adding PathFinder can never make Route's pick
worse. Its own candidate may score below another way's; then it is
ranked below it, as any way is. The tests and Measure compare it with
Maze · Shortest first and say which routed more.

### Why it settles on `crowded()`

`crowded()` (in `tests/common`, below) is one layer, tracks 0.25 mm,
gaps 0.2 mm, so every key is the same and `reach` = 0.125 + 0.2 + 0.125
= 0.45 mm. Its short connection, S, runs from (25.25, 26.85) above the
top row to (33.25, 34.85) right of the side row; its long one, L, from
(15, 40) inside the pocket, out by the gap (29.25, 30.85), to (45, 18).
S's straight way passes the gap's mouth, hugging the last top pad's and
the first side pad's outer corners; L's runs from the gap up to the
right, so they cross there, nearly square on. Each crosses at least
2 × 0.45 = 0.9 mm of the other's marks (call it `c`).

One must give way, round one of the other's pads (a crossing can't be
undone on one layer). Measured from the fixture's coordinates, with
straight runs between pad corners:

- L round S's far pad (33.25, 34.85): down the side row's right side,
  under that pad, up to (45, 18). About 10 mm more. On its way round the
  first side pad's corner it runs beside S's hugging path for about
  1.7 mm, inside S's marks, until S steps out 0.45 mm (about 0.5 mm more
  for S).
- L round S's near pad: about 11 mm more, and along the top row inside
  S's marks for several millimetres. Never cheaper.
- S round L's far pad (45, 18): about 32 mm more (rip-up's way, which lays
  L first). Its window reaches there once widened twice (after round 4).

In round r a step on a crossing costs `X_r = (1 + h)(1 + p) − 1` times
its base, `h = 0.5 (r − 1)` the history on the crossing (over-used every
round so far), `p = 0.5 × 1.5^(r−2)` the present factor. The way round has
no history yet, so pays only `p` on its 1.7 mm. In each round S is routed
before L (shortest first), against L's old way. So:

- S keeps crossing while `c × X_r ≤ 32`;
- L gives way when `c × X_r > 10 + 1.7 p`.

| r | h | p | X_r | L gives way when c > | S holds while c ≤ |
|---|---|---|---|---|---|
| 5 | 2.0 | 1.69 | 7.1 | 1.82 | 4.5 |
| 6 | 2.5 | 2.53 | 11.4 | 1.26 | 2.8 |
| 7 | 3.0 | 3.80 | 18.2 | 0.91 | 1.76 |
| 8 | 3.5 | 5.70 | 29.2 | 0.68 | 1.10 |

The windows join up from 0.68 mm to 4.5 mm, and `c` is at least 0.9
(about 0.9 to 1.3 for a near-square crossing of a 0.9 mm band), so
L gives way in some round from 5 to 8 while S still holds: at `c` = 0.9,
round 8. In the round after, S (which now fights L's way round the
corner: 1.7 mm at `p` ≥ 2.5 and history 0.5, 7 mm or more) steps out
for 0.5 mm, and L stays round: crossing now costs more than when it
left (same history, higher present), and its way round is clear. None fights: it settles in round 6 to 9 (9 at `c` = 0.9).
Present alone would never do it: L's way round shares more of S's room (1.7 mm) than the crossing
does (0.9 mm), so it is the history on the crossing that tips it. That
is why `HISTORY_STEP` is the first thing tuned.

`pathfinder_routes_what_the_order_blocked` pins this: settled
(`fighting == 0`), `rounds` from 3 to 12 (6 to 9 expected; 12 leaves
room for the estimates above), and S's route under 1.3 × its straight
distance (L gave way, not S).

### Tuning

Done only if a test below fails on the rounds, or Measure's time rule
says so; in this order, one change at a time, each kept only if it
passes all four checks:

1. `crowded()` settles: `fighting == 0`, `rounds <= 12`;
2. `both_inside()` stops by the stall rule: `fighting == 2`, `rounds`
   as the rule gives (21 with the values above), below `NEGOTIATE_ROUNDS`;
3. `clear()` takes 1 round;
4. 36Keys (Measure): routed no fewer than before, Route no more than 3 s
   slower.

What to look at: `fights` round by round; on `crowded()` also the
round L's way leaves the crossing. The changes, in order:

1. `HISTORY_STEP` 0.5 → 1.0 (the lever the arithmetic says settles it);
2. `PRESENT_GROWTH` 1.5 → 2.0 (the cap sooner: round 10, so a stuck
   board stops after round 15; `both_inside`'s count follows);
3. `NEGOTIATE_WIDEN` 2 → 1;
4. 1 and 2 together.

Limits: `HISTORY_STEP` ≤ 1.0, `PRESENT_GROWTH` ≤ 2.0, `PRESENT_MOST`
and `NEGOTIATE_ROUNDS` don't change, at most these four tries. If
`crowded()` still doesn't settle, stop and say so with its `fights`; do
not change the board or the tests' bounds.

For time (Route more than 3 s slower on 36Keys), in order, each kept
only if checks 1–3 still pass: `PRESENT_GROWTH` 1.5 → 2.0;
`NEGOTIATE_STALL` 6 → 4; `NEGOTIATE_ROUNDS` 30 → 20. Still too slow:
stop and say so with the time split.

**Cost and memory.** Areas are made in round 1, and again only when
widened. A search holds about `area cells × layers × 10` bytes while it
runs (as Maze's do: 33 MB on the whole of 36Keys). A lane's area is
`cells × (layers + 1)` bytes, kept to the end: on 36Keys up to a few
hundred thousand cells for a 5 mm area, 4 MB for the whole board. The
crowd on 36Keys (109 × 76 mm, 4 layers, 0.1 mm: 828,000 cells a layer,
3.3 million states): history 13 MB; per key 3.3 MB of marks and 0.8 MB of
via marks. 36Keys has 2 or 3 keys (signal, power, Ground; Measure says
which): about 25 MB. With `MARK_KEYS` keys, 46 MB at most. A lane's
`marked` is its band, about `length × 2 × reach / pitch²` states per key
(9,000 for 100 mm), 4 bytes each. Stamping a path into every key is
path cells × disc cells × keys: well under a search's cost.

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
/// ([`crate::engine::negotiate`]), then laid one by one: those joined
/// through a pour first, then the ways that didn't fight, then the rest,
/// each threaded onto the map round what's laid, and failing that routed
/// by Maze round it. `go_on` is called after each search and each laying;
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
3. Each becomes an `Ask`, its `pour` from `pour_way` (below): `None` on a
   board without pours, as `plan_connection_in` skips them.
4. The `Job` as `plan_route_in` builds it: its setup and `style_of` move
   into a private helper both share. `engine::negotiate(&job, &asks,
   go_on)?`.
5. **Laying**, with `maze = Steer { engine: Some(&MAZE), ..Steer::default() }`.
   First the `Pour`s, in order, each by `plan_connection_in(.., request,
   maze)`: on the board as it was, so it decides as round 1 did (pour, or
   direct if that turns out to cost less when laid exactly). Then the
   `Way`s with no fight, in order, then those with one, in order. For
   each: `joined` again (an earlier laying of its net may join it now;
   then it's left out, as `suggest_steered` does), else `direct =
   lay_found(&router, &drawing, &netlist, request, &runs)` and `result =
   plan_connection_with(&router, &drawing, footprints, &netlist, &mut
   pours, request, direct)`. An `Err` gets one more try:
   `plan_connection_in(.., request, maze)`, Maze's own route round what's
   laid. On `Ok`, `pours.put` and `grow` (R12). If both fail, a way that
   fought gets `Why { reason, at: Some(fight.at), fix: None }` with
   `reason = format!("Needs the room {} takes here (no way found in {} rounds)", names, rounds)`,
   `names` the fight's nets by `router.net_name`, joined with " and ", at
   most 3; a way that didn't fight keeps the last try's `Why`. `go_on()`
   after each laying.
6. `Settled::None` keeps its `Why`. Results in `wanted`'s order.

### Laying holds the others' room

Each way is pulled tight as it's laid. Laid while the ways after it
aren't on the board yet, it takes back the room the rounds left them: on
`crowded()` the short way, laid first, snaps back onto the pads' corners
across the gap's mouth, and the long one can't get out (in either order).
So the laying holds the others' room:

- Before the first laying, every `Way`'s grid runs become copper on its
  net in a working `Router` (`Router::add` for each, then one
  `Router::refile`): a track per run at its net's width, a via where one
  run meets the next, each half the board grid's pitch wider either side
  (the grid judges gaps to half a pitch, and the copper laid may stray
  that far).
- Each lane is laid round the working router as designed (its threaded
  way, pour or Maze's own try). Its own held copper is left in: it's on
  its own net, so `Start::owns` ignores it.
- After each lane (laid, failed or found joined), the working router is
  made again: the real router, grown with what's been laid, plus the
  held copper of the lanes still to lay.
- The held copper never reaches the drawing or the suggestions.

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
  And `pub(crate) fn pour_way(router, drawing, footprints, netlist,
  pours, request) -> Option<(f64, Laying)>`: `None` without zones, else
  `through_pour` on `pours.of`'s fills; `plan_connection_with` uses it.

**Pours: decided in round 1, then out of the rounds.** A connection on a
net with a pour is joined through it when its stubs cost no more than
its way across, as `plan_connection_in` decides. The rounds make the
same choice, with round 1's grid way (its own, ignoring the others) as
the way across: a pour lane then holds only its stubs' room, from round
1, and is never routed again. Why this, and not keeping such lanes in
the rounds and reserving only their stubs: a lane that goes by its pour
doesn't need to move, so routing it every round only costs time and
holds room for a track never laid; and deciding once, before anything is
laid, is the choice `suggest_steered` makes for its first connection.
The grid way is a little longer than the copper pulled tight, so a near
tie leans to the pour; the laying decides again exactly, and a pour lane
laid direct after all is laid first, so later ways thread round it. The
fills are the board's before the run (`Pours::of`), as the stubs are
worked out from those.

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

**Not run when a way already routes everything clean.** Route picks by
`Cost::compare`: clashes, then unrouted, then quality (length, vias,
bends, worst detour, over the straight length). Once a way has no
clashes and nothing unrouted, PathFinder can only win on quality. Its
quality differs from Maze · Shortest first's only where lanes fought in
round 1 (elsewhere each lane's way is Maze's own shortest, laid the same
way), and there it trades one connection's detour for another's, which
is what Best of all's other orders and rip-up twins already try. Its
cost doesn't shrink to match: always at least one more Maze pass (round
1 and the laying), about as much as one of Route's five ways, plus a
search per fighting lane each round. So Route stays as fast as now on
boards that route, and PathFinder spends its time only where it can
change the gates. Measure records what it would have gained (below), so
a later step can revisit this with a number.

**The app doesn't change.** Route's card sizes its bar with `ways_tried`,
lists candidates by name, and lays the one chosen as any other.
PathFinder isn't in `engines()`, so the Engine chooser and every
one-connection tool are as before.

### Tests

The boards are R11's, unchanged. If PathFinder doesn't settle
`crowded()` within its rounds, tune as "Tuning" says (and say so), not
the board.

The walled boards of `tests/rip_up.rs` move to `tests/common/mod.rs`
(with `#![allow(dead_code)]`, since each test file uses only some):
`TOP_ROW`, `SIDE_ROW`, `GAP`, `pin`, `part`, `placement`, `pad`, `row`,
`walled`, `crowded`, `both_inside`, `clear`, `wanted`, `plain`, `routed`,
`board_of`, `errors`, `copper`. `tests/rip_up.rs` uses `mod common;` and
its tests don't change but for the count below. `tests/pour_link.rs`'s
`footprints` and `board` are copied into `tests/common` too, as
`pour_footprints` and `pour_board` (`pour_link.rs` keeps its own).

In `engine/tests.rs`:

| Test | Checks |
|---|---|
| `a_part_of_the_board_lattice_shares_its_cells` | for a part, `part.at((i, j)) == board.at((i + i0, j + j0))` at its corners; `part(.., None)` is the board |
| `a_toll_sends_the_grid_search_round` | `across()` on one layer with no copper between the ends: `find_path` with no toll keeps within 0.5 mm of y = 0; with a toll of 50 on cells with x 9–11 and \|y\| < 3, its path passes \|y\| ≥ 3 at x = 10 |
| `marks_reach_clearance_plus_both_half_widths` | a path along a row marks a cell `reach − 0.05` from it and not one `reach + 0.05` away |
| `marks_are_exact_for_each_kind_of_lane` | nets A and B narrow (half 0.15, gap 0.2), C wide (half 0.4, gap 0.3): A's path, stamped, marks B's key at 0.5 − 0.05 and not 0.5 + 0.05, C's at 0.85 ± 0.05 likewise; with A and B a pair of gap 0.1, B's key (partner A) at 0.4 ± 0.05 |
| `a_via_marks_by_its_own_size` | with `setup.via.0` 0.6 and `fab.via_gap` 0.3 over a 0.2 mm gap: a via's cell marks a track key at `half + 0.3 + 0.3` ± 0.05 and `via_marks` at `0.3 + 0.3 + 0.3` ± 0.05; a track marks `via_marks` at `0.3 + 0.3 + half` ± 0.05 |

In `tests/negotiate.rs` (new):

- `pathfinder_routes_what_the_order_blocked`: `crowded()`. Plain Shortest
  first routes 1 of 2; `suggest_negotiated` routes 2 of 2, `fighting ==
  0`, `3 <= rounds <= 12`, `fights[0] == 2` and `fights` ends in 0, and
  Design Check has no errors. The short connection's tracks are under
  1.3 × its straight distance: the long one gave way, round the short
  one's pad, as "Why it settles" works out.
- `pathfinder_lays_one_and_says_where_the_other_fought`: `both_inside()`
  (room for one). 1 of 2 routed; the other's `Why.at` is within 1.5 mm of
  `GAP`, its reason contains "rounds", `fighting == 2`, and `rounds < NEGOTIATE_ROUNDS`
  (the stall rule stopped it, not the round limit; no exact round, as
  that rests on estimates and moves if the constants are tuned).
- `pathfinder_routes_no_fewer_than_maze_shortest_first`: on `crowded()`,
  `both_inside()` and `clear()`, `suggest_negotiated` routes at least as
  many as `plain` with `Steer { engine: Some(&MAZE), .. }`.
- `pathfinder_joins_through_the_pour_as_suggest_does`: `pour_board` with
  two far pads on the pour's net (as `two_far_pads_go_down_to_the_pour_by_short_stubs`):
  the same `copper` as `plain` with Maze, no track across, `rounds == 1`.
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
- Its keys (how many, each half and gap) and the crowd's memory.
- PathFinder against Maze · Shortest first: how many each routes. If
  PathFinder routes fewer, say so (Route's pick is unaffected, being the
  best of both).
- What PathFinder would gain where a way routes everything: run
  `candidates_every` (`[&TOPOLOGICAL, &MAZE]`) on just the connections
  the best way routed (all route), and `suggest_negotiated` on those;
  score PathFinder's as a candidate and give both qualities. Note only;
  it doesn't change this step.
- Route (`candidates_every` with `[&TOPOLOGICAL, &MAZE]`): its time
  before (5.3 s) and after, and the best way's count (10 of 20; it must
  not drop).

Expect PathFinder to route 10 too: the 10 left are blocked by pads, and
negotiation only shares room between this run's routes. It earns its
place on boards where routes block each other, as in the test boards.
Say so either way. If it adds more than 3 s to Route, tune for time as
"Tuning" says, and say what helped.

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

*Design agreed 2026-12-13 (Opus 5.5, a sub-agent reading the code). The
Code session builds exactly this; if something here can't work, stop and
say what and why.*

*Revised 2026-12-13 for offset lines, after the first Code attempt found
that a guide per lane can't keep a lane on its line (see "What the first
Code attempt found").*

*Done 2026-12-13, as revised, with no change to the design. First
attempt (guide per lane) failed `four_connections_are_laid_as_a_bus` and
was replaced; offset lines pass every test in the design, 8 in
`tests/bus.rs`, the new unit tests and `lay_points_records_as_lay_does`.
Measured in release. 36Keys: no bus bundle, no Bus way, Route took
4.5 s (R13: 4.9 s), best way PathFinder routing 8, as before. The
16-pin board (`headers` in order, wall 16 pads long, Topological and
Maze): `suggest_bus` laid all 16 as lanes of one bus in 5 ms, every fan
straight (none needed the engine), the lanes 0.45 mm apart at the wall,
length 528.7 mm, 0 vias, score 1.50. Best of all ranks it third of four:
Maze · Shortest first 406.6 mm, 6 vias, 1.07; Topological · Shortest
first 432.2 mm, 0 vias, 1.16; Bus; Topological · Bottom first 2.97. As
expected it is longer than the best, for neat side-by-side lanes. Small
deviations: none in what's built; the spine's pads-in-the-way search
is one map per layer as written.*

### What the code does now

A bundle (`connections/bundles.rs`) is two or more connections between
the same two footprints, found by their placements alone. Its `trunk` is
a straight line between the two footprints' pad centres, each pulled
towards the other by its pads' spread plus 1 mm (at most a third of the
way). It is only drawn: the bundled ratsnest and the Connections card's
row ("U1 ⇄ U2 · 13 connections"), which picks its members, so Route
routes just them.

Sketch (`suggest/sketch.rs`) routes connections along a hand-drawn
stroke: in order across the stroke from one side, each kept within
`1.0 + 0.8 × i` mm of it by a `topo::Guide`, round the ones before. Each
builds a new `Router` (`plan_route_with`), with no `joined`, no pours and
every layer open. A pair (`suggest/pair.rs`) first finds one route wide
enough for both tracks and the gap, with the partner's pads counted as
the first net's (`merged`), then lays the partner along it.

Best of all (`candidates.rs`, `ways`) runs each (engine, sequencer) way
and its rip-up twin, then PathFinder where nothing routed everything
clean. `ways_tried(_, _, true)` sizes the progress bar.

**36Keys** (measured for this design): 17 connections before pours,
one bundle, U1 ⇄ U2 with 13. U1 and U2 are one module placed on both
faces (a reversible board): its connections join each pin to its twin
on the other face, 0 to 16 mm long, and the trunk is 0.41 mm long, from
(10.42, 40.70) to (10.35, 40.30). That is not a bus. The order table's
"17 connections" came from an older 36Keys and the wrong reading.

### What the first Code attempt found

It built the first design exactly. Built and passing, and kept as they
are: `connections::bundles_of`; in `suggest/bus.rs` `BUS_LEAST`,
`BUS_TRUNK_LEAST`, `BUS_SPARE`, `END_STEPS`, `Bused`, `bus_bundles`,
`side`, `in_lanes` and the run's first steps (members, lanes, nets,
widths, layers); `BUS_SHARE` and the Bus way in `candidates.rs`; the
`headers` board; 6 of the 7 tests in `tests/bus.rs`; the unit tests.
Only `four_connections_are_laid_as_a_bus` failed, for two reasons:

- **A guide per lane doesn't keep a lane on its line.** `Map::search_along`
  uses a guide only to choose which triangles the corridor goes through.
  `band::pull` then pulls the lane tight inside that corridor, whatever
  its line. In open space the triangles are large, so a lane runs
  straight; and the first lane laid still hugs the inside of each bend,
  leaving no room for the lanes inside it. On `headers(&[1, 2, 3, 4],
  true)` the tracks crossed x = 22.5 at y = 7.2, 15.8, 16.2 and 17.6:
  pin 1 alone above the wall, pin 4 1.44 mm from its neighbour.
- **Merged pads took the long way.** With the lanes' pads counted as one
  net, the spine went below the wall (about 22 mm) rather than above
  (about 17 mm); without the merge it went above. A\* over triangles
  picks a corridor by its own costs, not by the pulled length, so which
  side wins can flip with small changes.

So the lanes' middles are no longer searched. Each is the spine offset
sideways, laid as it is and checked for clearance; only the short fans
at each end are routed. The spine is measured on each side of what's in
its way, and the pads aren't merged.

### What changed from the first sketch

- **The spine is found, not the trunk.** The trunk is a straight line
  that ignores everything in its way. A guide along it either drags
  every track into what lies on it or, past the guide's cap
  (`MOST`, 25×), lets each find its own way round, so they scatter. The
  spine is a corridor wide enough for the whole bus, found on one layer
  between the trunk's ends, round other copper.
- **Its own loop, not `sketch`.** `sketch` routes from one side across,
  so the bus sits beside the stroke rather than on it; it makes a
  `Router` per connection (no R12), has no `joined`, no pours and no
  `go_on`, and lets any track change layer, so tracks can cross. The bus
  loop, `suggest_bus`, reuses `route_along`, `band::finish`, `joined`,
  `grow` and R12's loop. Each lane's middle is the spine offset sideways
  to where that lane belongs, laid as copper just as it is: no search
  can pull it off its line.
- **One layer, no via rows.** A bus never changes layer. A topological
  corridor through a via is a via's width, not n tracks', and a row of n
  staggered vias is a fan-out planner of its own (escape routing, under
  "Other algorithms"). Connections that must cross the others leave the
  bus and are routed plainly, vias allowed.
- **Order decides who is on the bus.** Tracks on one layer can't cross,
  so only connections in the same order across the trunk at both ends
  can be lanes: the longest such run. The rest are routed plainly.
- **A way only where there's a bus.** One "Bus" way in Best of all, run
  once (not per engine), kept only when it laid a bus. "Elsewhere it's
  the same as the engine it wraps" would only add a duplicate.
- **"A bundle with no room says why"**: with no room for the spine the
  bundle is routed plainly, and each connection that fails says why as
  the plain loop does (with its `at`). The bus adds no reasons of its
  own: the plain loop's are the ones that can be acted on.
- **Not on 36Keys.** Its only bundle has a 0.41 mm trunk, below
  `BUS_TRUNK_LEAST`. Measure checks that and times the bus on a test
  board.

### Bundles from ends: `connections/bundles.rs`

`find` and `bundle` take `&[(&End, &End)]` instead of `&[Connection]`
(they never read the net). `Connections::from_list` passes
`list.iter().map(|c| (&c.from, &c.to))`. New, exported from
`connections`:

```rust
/// The bundles among `wanted`, as the Connections list finds them, each
/// member an index into `wanted`, most members first.
pub fn bundles_of(wanted: &[(End, End)]) -> Vec<Bundle>
```

### The bus: `suggest/bus.rs`

| Name | Value | What |
|---|---|---|
| `pub const BUS_LEAST: usize` | `3` | the fewest lanes that make a bus |
| `pub const BUS_TRUNK_LEAST: f64` | `5.0` | the shortest trunk, millimetres; below it the fans are most of each track |
| `const BUS_SPARE: f64` | `0.05` | room beyond what the bus needs, as `pair`'s `SPARE` |
| `const END_STEPS: [f64; 5]` | `[0.0, 0.1, 0.2, 0.3, 0.4]` | where a spine end is tried: these fractions of the way from a trunk end to the trunk's middle |
| `const MIDDLE_LEAST: f64` | `1.0` | the shortest lane middle worth laying, millimetres, once its ends are cut back |
| `const SIDE_CLEAR: f64` | `1.0` | how far beyond the room of the copper in the spine's way its side guides pass, millimetres |

```rust
/// What routing as a bus made of the connections asked for.
pub struct Bused {
    /// One for each connection the board didn't already join, in
    /// `wanted`'s order.
    pub suggestions: Vec<Suggestion>,
    /// How many bundles were laid as a bus (a spine found and at least
    /// one lane laid on it).
    pub buses: usize,
    /// How many connections were laid as lanes of a bus.
    pub on_bus: usize,
}

/// The bundles among `wanted` worth laying as a bus: at least
/// `BUS_LEAST` members and a trunk at least `BUS_TRUNK_LEAST` long.
pub fn bus_bundles(wanted: &[(End, End)]) -> Vec<Bundle>

/// `wanted` routed with each bundle `bus_bundles` finds laid first as a
/// bus: its lanes side by side on one layer, each the spine found for
/// all of them offset sideways, with a short fan to each pad. Then the
/// rest in `wanted`'s order as `suggest_steered` routes them, by
/// `engine`: connections in no bus, those out of order, and lanes that
/// couldn't be laid on the bus. `go_on` is called after each connection;
/// `None` when it stopped the work.
pub fn suggest_bus(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engine: &'static dyn RouteEngine,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Bused>
```

Exported from `suggest/mod.rs` with `Bused`, `BUS_LEAST` and
`BUS_TRUNK_LEAST`. Helpers, `pub(super)` for `suggest/tests.rs`:

```rust
/// Which side of the line from `trunk.0` to `trunk.1` `p` is, and how
/// far: positive to the left going along it.
pub(super) fn side(trunk: (Pt, Pt), p: Pt) -> f64

/// Members by (near side, far side): the lanes, in near-side order, and
/// the rest, in their given order.
pub(super) fn in_lanes(sides: &[(f64, f64)]) -> (Vec<usize>, Vec<usize>)

/// Each lane's place across the bus, millimetres to the left of the
/// spine (right when negative), lanes in near-side order, and the
/// spine's half width: lane `k` is `widths[k]` wide and `gaps[k]` from
/// lane `k + 1`.
pub(super) fn places(widths: &[f64], gaps: &[f64]) -> (Vec<f64>, f64)

/// `line` moved `by` millimetres to its left going along it (right when
/// negative), its corners mitred; `None` where that can't be done.
pub(super) fn offset(line: &[Pt], by: f64) -> Option<Vec<Pt>>

/// `line` with `from_start` millimetres cut off its start and
/// `from_end` off its end, measured along it; `None` when less than
/// `least` would be left.
pub(super) fn trim(line: &[Pt], from_start: f64, from_end: f64, least: f64) -> Option<Vec<Pt>>

/// How far each lane's middle is cut back at one end of the bus, so its
/// fan can leave towards its pad clear of its neighbours: `ends[k]` is
/// lane `k`'s line's end there, `pads[k]` its pad, `into` the way into
/// the bus from that end (a unit vector), `step` the largest spacing of
/// neighbouring lanes.
pub(super) fn staggers(ends: &[Pt], pads: &[Pt], into: Pt, step: f64) -> Vec<f64>
```

`in_lanes`: sort the indices by near side (ties by index). Over that
order, `best[i]` = 1 + the largest `best[j]` for an earlier `j` with a
far side strictly less, the first such `j` on ties (`prev[i] = j`);
1 with none. The lanes end at the first `i` with the largest `best`,
followed back by `prev`. O(n²) is fine for a bundle.

`places`: centres `p[0] = 0`, `p[k + 1] = p[k] + widths[k] / 2 +
gaps[k] + widths[k + 1] / 2`. The bus's edges are `left = −widths[0] /
2` and `right = p[n − 1] + widths[n − 1] / 2`, its middle `c = (left +
right) / 2`. Each place is `p[k] − c`; the half width is `(right − left)
/ 2 + BUS_SPARE`. Near-side order is ascending `side`, right to left
going along the trunk, so the places ascend too: lane 0 is the
rightmost. Mixed widths come out right: each pair of neighbours is its
own widths and gap apart.

`offset`, in steps:

1. Drop each point within 1e-9 mm of the one before. Fewer than 2 left:
   `None`.
2. A line for each piece `a → b`: its direction `d` (a unit vector) and
   a point `a + n × by`, `n = (−d.y, d.x)` its left normal.
3. Join each line to the next: where their directions' cross product is
   under 1e-9 and their dot product positive (straight on), at the next
   line's point; where the dot product is under −0.5 (a turn sharper
   than 120°), return `None`; else where the two lines cross (the
   mitre). The offset points are the first line's point, the joins, and
   the last piece's end plus its `n × by`.
4. The first offset piece whose way is not the way of its line (dot
   product of the two under 1e-9) has collapsed: an inner lane at a bend
   sharper than that piece is long. If it's the first or the last line,
   return `None`; else drop that line and go back to step 3.
5. The offset points.

A collapsed piece dropped means that lane cuts the corner, inside the
lanes beyond it. A lane is never shorter at its ends: its first and
last points are square to the spine's ends.

`trim`: walk `from_start` along the line from its start, putting a point
where that distance ends and dropping the corners before it; the same
from the end. `None` when the line's length is less than `from_start +
from_end + least`.

`staggers`: `n = (−into.y, into.x)`, the left normal as `offset` takes
it. Lane `k`'s place across is `dot(ends[k], n)`, its pad's side
`s[k] = dot(pads[k] − ends[k], n)`. For a pad to the left (`s[k] > 0`),
the stagger is `step` × the number of lanes `j` with `s[j] > 0` and a
place across less than lane `k`'s; else `step` × the number with
`s[j] <= 0` and a place across greater. So among the lanes whose pads
lie to one side, the further a lane is to that side the later it starts,
one `step` per lane, and each fan turns off behind its outer
neighbour's start, never beside its line. Two fans leaving at the same
angle φ from straight back (0° to 90°) are then `step × (sin φ + cos φ)`
apart, never less than `step`; fans to pads further out spread wider.

**The run:**

1. As `suggest_steered`: one `Netlist`, a working clone of the drawing,
   one `Router` (`None`: every connection is `Why::plain("There's no
   board")`), one `Pours`, and the `setup`. `result: Vec<Option<Result<
   Laying, Why>>>` over `wanted`, `None` for joined; `loose: Vec<bool>`,
   true for every connection at first.
2. For each of `bus_bundles(wanted)`, in order:
   - Its members not `joined` now (a joined one is left out, as
     `suggest_steered` does, and is no longer loose).
   - Each member's near end is the one on `bundle.ends[0]`. Its sides:
     `side(bundle.trunk, near.at)` and `side(bundle.trunk, far.at)`.
     `in_lanes` gives the lanes. Fewer than `BUS_LEAST`: the bundle is
     left loose.
   - Each lane's net: `router.start_at(near.at, CopperLayer::Top).net`,
     else the pad's net from `end_pads`. Its width `w[k]`:
     `limits.width(net)`, else `setup.track_width`. `gaps[k] =
     limits.gap_between(nets[k], nets[k + 1])`. `(place, half) =
     places(&w, &gaps)`; `step` is the largest `place[k + 1] − place[k]`.
     `layers` is the AND of every lane's `end_layers` (both ends).
   - The bus's `style`: the first lane's net's, by `style_of(&drawing,
     &netlist)` (`Style::default()` with no net), when every lane's is
     the same; else `Style::AnyAngle`.
   - `spine(real, setup, layers, bundle.trunk, half, style)` (below).
     `None`: the bundle is left loose. Else `(layer, spine)`, and
     `on_layer = Setup { stack: vec![layer], ..setup.clone() }`.
   - **Lines.** `line[k] = offset(&spine, place[k])`. `None`: lane `k`
     is out (it stays loose and is routed plainly in step 3).
   - **Ends cut back.** Over the lanes still in: at the near end
     `staggers(first points of their lines, their near.at, unit(spine[1]
     − spine[0]), step)`; at the far end `staggers(last points, far.at,
     unit(spine[m − 2] − spine[m − 1]), step)`, `m = spine.len()`.
     `middle[k] = trim(&line[k], near stagger, far stagger,
     MIDDLE_LEAST)`. `None`: out.
   - **Middles first.** `trial = Router::from_parts(real.copper().clone(),
     real.limits().clone(), real.names().to_vec())`, a scratch copy for
     this bundle. For each lane still in, in near-side order: `pad =
     end_pads(trial.copper(), near.at, far.at).0` (`None`: out); `start
     = trial.start_at(near.at, layer)`; clear when `trial.in_the_way(
     start, layer, w[k] / 2, m[0], &m[1..], m[last])` is `None`. Clear:
     `trial.add(&[Track::new(layer, w[k], middle[k].clone())], &[], pad)`
     and `trial.refile()`. Not clear: out.
   - **Fans, straight first.** Each lane still in has two fans: from
     near.at to its middle's first point, and from far.at to its last.
     Pass 1, lanes in near-side order, the near fan then the far: `start
     = trial.start_at(pad point, layer)`; `way = finish(&trial, start,
     (layer, w[k] / 2), vec![pad point, end], style).0`; clear when
     `trial.in_the_way(start, layer, w[k] / 2, pad point, &way[1..],
     end)` is `None`. Clear: keep `way`, and add it to `trial` (a
     `Track` as above, `pad` that end's pad, then `refile`). Pass 2, the
     same order, each fan pass 1 didn't lay: `route_along(&trial,
     &on_layer, |_| style, Request { from: pad point, from_layers:
     Some(layer_bit(layer)), to: end, to_layers: Some(layer_bit(layer)),
     width: Some(w[k]) }, Steer::default().with_engine(Some(engine)))`.
     `Ok`: keep `pair::stroke(&laying)` and add its tracks to `trial`.
     `Err`: the lane is out (what it put in `trial` stays: it's a
     scratch copy).
   - **Laying.** For each lane, in near-side order: if it's still in and
     not `joined` now, its points are the near fan, the middle and the
     far fan reversed, each point equal to the one before dropped.
     `laying = lay_points(real, real.start_at(near.at, layer), (layer,
     style, w[k]), Ends { from: near.at, from_pad: pad_ref(copper,
     near.at, layer_bit(layer)), to: far.at, to_pad: pad_ref(copper,
     far.at, layer_bit(layer)) }, points)`, `real` the grown router as
     it is now (borrow it again for each lane: `grow` changes it).
     Then `pours.put`, `grow` (the request from near.at to far.at), the
     result kept, not loose, `on_bus += 1`. Call `go_on()` after each
     lane, laid or not; `false` returns `None`.
   - `buses += 1` if any lane was laid.
3. The loose ones, in `wanted`'s order, as `suggest_steered` routes each
   (`joined`, `plan_connection_in` with `Steer::default().with_engine(
   Some(engine))`, `put`, `grow`). A lane that left the bus gets the
   plain loop's result, `Why` and all. `go_on()` after each.
4. The results in `wanted`'s order, joined ones left out.

Why offset lines: a searched lane is pulled tight inside its corridor,
so only copper can hold it off the short way. An offset line is placed,
not found. Offsets of one spine are parallel by construction: on every
straight piece neighbours are their spacing apart, round a bend the
inner lanes are shorter and the outer longer, and no lane takes
another's room whatever the order. The spine is in the bus's style, so
the lanes are too: offsets of level, upright and 45° pieces are level,
upright and 45° pieces, and the mitres at 45° and 90° turns are 1.08
and 1.41 × the offset from the spine's corner. The spine keeps `half`
clear of other copper, which is the outermost lane's edge plus
`BUS_SPARE`, so a line is clear along its straight pieces; the check
against `trial` catches the rest (an outer mitre near other copper, a
net class that needs a bigger gap than the spine kept).

Why the middles before any fan: they are the bus. In `trial` before any
fan, a fan the engine routes goes round every middle, never across the
line a later lane needs. Straight fans before routed ones: a straight
fan takes the least room, so trying all of them first leaves the engine
the most room for the awkward ones. Why a scratch `trial` and not the
grown router: a lane that loses a fan leaves the bus, and a `Router`
can't take copper out again. Only lanes laid whole go into the grown
router, so the plain loop sees just the copper on the board.

Why the ends are cut back: a fan can reach a lane's end only from
behind or from its outer side. Were every lane cut square, a middle
lane's fan would have to come in straight from behind between its
neighbours' fans, with no room to turn. Staggered, each fan turns off
towards its pad where the lanes beyond it haven't started yet.

**The spine:**

```rust
/// The bus's centreline between `trunk`'s ends: on each copper layer in
/// `layers` (a bitmask; every lane's pads are on it), a corridor `half`
/// wide either side found on that layer alone, round all other copper,
/// pulled tight and given `style`; tried straight and past each side of
/// the first copper in the way; the shortest. `None` when no layer has
/// room.
fn spine(
    router: &Router,
    setup: &Setup,
    layers: u32,
    trunk: (Pt, Pt),
    half: f64,
    style: Style,
) -> Option<(CopperLayer, Vec<Pt>)>
```

For each layer of `setup.stack` in `layers`:

- `open = Start::default()` (no group, no net: every pad is in the way,
  the lanes' own too, with the default gap).
- `map = Map::new(router, open, half, setup.via.0, &setup.outline,
  &[layer])`.
- Each end: the first of `trunk.0 + (middle − trunk.0) × t` for `t` in
  `END_STEPS` (`middle` the trunk's middle) where
  `map.layer(layer)?.faces_at(p)` isn't empty (the test `find` makes of
  a start); likewise from `trunk.1`. None free: skip this layer. Call
  them `a` and `b`.
- The tries: `map.search_on(router, a, b, layer)`. And when
  `router.in_the_way(open, layer, half, a, &[b], b)` gives a clash: the
  clashing shape's `bounds` (`router.index().shapes[clash.shape]`), `c`
  their centre and `r` half their diagonal; `u` the left normal of the
  unit vector from `a` to `b`; for `sign` in `[1.0, −1.0]`, `w = c + u ×
  sign × (r + clash.needs + half + SIDE_CLEAR)` and
  `map.search_on_along(router, a, b, layer, Steer::guided(&Guide::new(
  vec![a, w, b], half)))`.
- Each try that's `Ok(leg)`: `line = finish(router, open, (layer,
  half), band::pull(&leg), style).0`, and its `band::length`.

The shortest of every try on every layer, with its layer; the first on
ties (layers in stack order; straight, left, right). Its points run from
the `trunk.0` end to the `trunk.1` end, as `side` and the lanes go.

Why the pads aren't merged any more: the spine's ends are in free space
(`END_STEPS`), away from the pads, so it needn't pass among them; the
fans reach the pads. With the lanes' pads in its way, no lane's middle
can run over another lane's pad. Why each side is tried and measured:
A\* picks a corridor by its own costs, not the pulled length, and the
first attempt's spine took the 22 mm side. A guide past each side of
what's in the way chooses the side; pulling each corridor tight and
measuring it chooses the shorter for certain where one piece of copper
is in the way, and the straight search still competes where there are
more.

**Pairs, stops, the grown Router.** A pair in a bus is two lanes, their
own gap apart (`places` takes `gap_between`); matching lengths stays
Tune's job. Every lane laid goes into the one grown `Router` (R12); the
bus makes one scratch copy (`trial`) per bundle, and `spine` one map per
layer. `go_on` stops it between connections, as every loop does.

**Changes to the code already built.** `spine` loses its `nets`
argument and the merged copy, takes `style`, and makes the tries above.
The committed `offset` (each point along the mean of the normals,
capped at 2 × |by|) is replaced by the one above, which returns an
`Option`. The lane loop (a `Guide` per lane, `route_along` with
`steerable`, `plan_connection_with`) is replaced by the steps from
**Lines** to **Laying**; `places`, `trim` and `staggers` are new.
`pitch`, `width` and `gap` as single numbers go: `places` and `step`
replace them. The imports follow (`plan_connection_with` and
`steerable` go; `finish`, `Track`, `Style`, `pad_ref`, `pair::stroke`
and `lay_points` come in).

### A lane's record: `laid/record.rs`

```rust
/// `points` laid as one track on `layer`, `width` wide in `style`, from
/// `ends.from` to `ends.to`, with the record to re-flow it by: each
/// inner corner's wrap as `lay` finds them. For copper placed rather
/// than found: a bus's lanes.
pub fn lay_points(
    router: &Router,
    start: Start,
    (layer, style, width): (CopperLayer, Style, f64),
    ends: Ends,
    points: Vec<Pt>,
) -> Laying
```

Exported from `laid` beside `lay`. As `lay` does for one leg: for each
inner point `q`, `anchor_at(router, start, (layer, width / 2.0), q)`
gives `Wrap { around, offset: q − centre }`; one `LaidLeg { layer, wraps
}`; one `Track::new(layer, width, points)`; no vias. The `LaidRoute`:
a new id, `style`, `width`, `from`, `from_pad`, `to`, `to_pad` from
`ends`, that one leg, the track's id, no vias, `fingerprint(&tracks,
&[])`, `extra` default; `more` empty. `router` is the grown router
without the lane: anchors must be copper on the board (a `trial`
track's id would never be found there). Each lane is laid after the
lanes before it, so its corners can wrap them.

**What a re-flow does to a lane.** A lane is a normal route: `put` keeps
its record, a hand edit pins it (its fingerprint), and moving either
header re-flows it (`carried_by`: its ends are on their pads). It isn't
pinned. `reflow` lays it again through its wraps: a corner at room from
other copper stays with it (a wall pad for the inner lane, the
neighbouring lane's track for the others, within `ON_ROOM`), and the
rest are fixed points (`Anchor::Board`). Then `tighten` takes out every
corner whose shortcut is clear, and the result is given its style. So a
small move keeps the lanes much as they were, but each is re-flowed on
its own, and a corner that only held a lane in its place can be pulled
out. A re-flow that clashes is found afresh, as for any route, so
Design Check stays clean. To make it a bus again, Route the bundle
again. That's accepted for this step: keeping the bus through a re-flow
means moving every lane together.

### In Best of all: `suggest/candidates.rs`

- `pub const BUS_SHARE: usize = 1`, exported from `suggest/mod.rs`.
- In `ways`, when `every`, after the (engine, sequencer) ways and before
  PathFinder: if `bus_bundles(wanted)` isn't empty, run `suggest_bus` on
  `ShortestFirst.order(board, wanted)` with `engines.first()` (else
  `default_engine()`), `go_on` being `each` counted; `None` returns
  `out`. When `buses > 0`, `keep(score(.., "Bus", found.suggestions))`.
  Then call `each()` until it has been called `BUS_SHARE × n` times in
  all (`n = wanted.len()`).
- `ways_tried(_, _, true)` adds `BUS_SHARE` (with `PATHFINDER_SHARE`);
  with `false` it's as now. Compare has no Bus way.
- PathFinder's "a way routed everything clean" counts the Bus way too.
- No rip-up twin: R11 found twins lay their plain way's copper.

Best of all ranks by cost (clashes, unrouted, then length, vias, bends,
detours), which doesn't reward tidiness. So "Bus" wins where it routes
more, or as many as cheaply, and else ranks below; it is still listed,
and the user can step to it and lay it.

**The app doesn't change.** Pick a bundle's row in the Connections card
and press Route: Route routes its members, and "Bus" is among the ways
listed. The bar is sized by `ways_tried`; `routing_job.rs` clamps extra
steps (a lane routed again).

### Tests

Boards in `tests/common/mod.rs` (built): `pub fn headers(far: &[i32],
wall: bool) -> (Drawing, HashMap<String, Footprint>)`: a two-layer
board of the default size and rules (tracks 0.25 mm, gaps 0.2 mm, so
the pitch is 0.45 mm), parts J1 and J2 each with `far.len()` pins,
footprint "HDR": SMD pads 1.0 mm square in a column 2.54 mm apart (pin
`k` at (0, 2.54 × (k − 1))). J1 at (10, 10), J2 at (35, 10). J1 pin `k`
is wired to J2 pin `far[k − 1]`. With `wall`, a `row("WALL", Pt::new(0.0,
1.0), 8)` of no-net pads at (22.5, 8): a column from y 8 to 15 across
the first three pins' straight lines. The one freedom: move the wall
(not the headers) if the bus can't pass it.

In `tests/bus.rs`:

- `four_connections_are_laid_as_a_bus`: `headers(&[1, 2, 3, 4], true)`.
  4 of 4 routed, `buses == 1`, `on_bus == 4`; every track on the top, no
  vias; each laying one track, its record one leg on the top; Design
  Check has no errors; at x = 22.5 the four tracks cross clear of the
  wall (y < 7.55 or y > 15.45, all on the same side), in pin order, each
  next to the last by between 0.45 − 0.01 and 0.45 × √2 + 0.01 mm. The
  upper bound was 2 × 0.45: a searched lane could lean towards its
  neighbour, an offset line can't, so the step is the pitch where the
  lanes cross level and √2 × the pitch where they cross on a 45° piece.
- `a_connection_out_of_order_leaves_the_bus`:
  `headers(&[1, 2, 4, 3], false)`. `on_bus == 3`, `buses == 1`; 4 of 4
  routed (the one left routed plainly, a via allowed); no Design Check
  errors. Unchanged.
- `a_bus_with_no_room_is_routed_plainly_and_says_why`: unchanged (the
  built board: one layer, a wall right across at x = 22.5 with a gap
  1.3 mm across). `buses == 0`; the same `copper` as `plain`; 2 routed;
  each failure has a `Why.at` within 2 mm of the gap.
- `small_short_or_crossed_bundles_are_not_buses`: unchanged.
- `the_bus_is_the_same_twice`: unchanged.
- `the_bus_stops_when_asked`: unchanged (`go_on` false on its second
  call, after the second lane, gives `None`, called twice).
- `best_of_all_adds_a_bus_way_only_for_a_bundle`: unchanged.
- `bus_lanes_are_routes_that_reflow` (new): the first board's bus laid
  on the drawing (`laid`); the board's routes are the four lanes'
  records, each `intact`. J2's placement moved 1 mm down (its `offset`
  plus (0, 1)), `reflow_routes(&moved, &footprints, &{J2's id})` gives
  one `Reflowed` for each lane.

In `suggest/tests.rs`:

- `lanes_are_the_longest_run_in_order_at_both_ends`: unchanged.
- `offset_moves_a_line_to_its_left`: `offset` of (0, 0), (10, 0),
  (10, 10) by 1 is `Some` of (0, 1), (9, 1), (9, 10); by −1, (0, −1),
  (11, −1), (11, 10).
- `offset_drops_a_piece_that_collapses` (new): (0, 0), (10, 0), (11, 1),
  (11, 3) by 2 is `Some` of (0, 2), (9, 2), (9, 3) (the short diagonal
  collapsed and dropped); (0, 0), (10, 0), (5, 5) by 1 (a 135° turn) is
  `None`.
- `trim_cuts_a_line_back_along_it` (new): (0, 0), (10, 0), (10, 10)
  cut by 2 and 3 with `least` 1 is `Some` of (2, 0), (10, 0), (10, 7);
  by 15 and 6 is `None`.
- `staggers_start_outer_lanes_later` (new): ends (0, 0), (0, 1), (0, 2),
  `into` (1, 0), `step` 0.5. Every pad at (−5, −10): [1.0, 0.5, 0.0].
  Every pad at (−5, 10): [0.0, 0.5, 1.0]. Pads (−5, −10), (−5, −10),
  (−5, 10): [0.5, 0.0, 0.0].
- `places_centre_the_bus_on_the_spine` (new): widths [0.25, 0.25, 0.25],
  gaps [0.2, 0.2] give places [−0.45, 0, 0.45] and half 0.625; widths
  [0.25, 0.5, 0.25] give [−0.575, 0, 0.575] and half 0.75.
- `side_is_positive_to_the_left_going_along`: unchanged.

In `laid/tests.rs`:

- `lay_points_records_as_lay_does` (new): `laid((10.0, -0.3),
  Style::AnyAngle)`, then `lay_points` on the same router with
  `map(&r).start()`, the laying's layer, style and width, its route's
  ends and its one track's points: the same `legs` as `lay` recorded,
  one track with those points, and `intact` on `board_with` it.

In `connections/tests.rs`: `bundles_of_ends_are_the_lists_bundles`
(built).

Counts that change: `tests/rip_up.rs`'s `ways_tried_counts_rip_up_ways`
adds `BUS_SHARE` to both sums; `tests/engine_choice.rs`'s failing-engine
test also subtracts `BUS_SHARE` (both built). Every other test passes
unchanged. If one doesn't, stop and say which and how.

### Measure

With a throwaway ignored test in release (as R10–R13 did), deleted after:

- **36Keys:** `bus_bundles` on Route's connections is empty (U1 ⇄ U2's
  trunk is 0.41 mm); Route's best way, its copper and its time are as
  before, but for `BUS_SHARE` more steps on the bar. If it isn't empty,
  say which bundle and what the bus made of it.
- **A bus board:** `headers` with 16 pins wired in order and the wall
  made 16 pads long. `candidates_every` with `[&TOPOLOGICAL, &MAZE]`:
  the best way's routed, length, vias and score, and the Bus way's, and
  where Bus ranks; `suggest_bus` alone: `on_bus`, how many fans needed
  the engine, the spacing of the lanes at the wall, and its time.
  Expect Bus to route all 16 side by side, perhaps a little longer than
  the best; say so either way.

### Docs

`using.md`: one sentence where Route's ways are described ("When the
connections include a bundle of 3 or more between two parts, Route also
tries Bus: the bundle laid as tracks side by side on one layer along one
spine, the rest routed as usual; pick a bundle's row to route just it.").
"How to add an engine" step 3 adds `suggest_bus` to the loops it lists.
The `CLAUDE.md` map: `suggest/` gains `bus` (a bundle laid as a bus:
a spine, each lane's middle the spine offset sideways, fans to the
pads, the rest plainly); `connections/` gains "bundles from ends
(`bundles_of`)"; `laid/` gains `lay_points` (copper placed rather than
found, with its record). `file-formats.md` doesn't change (a lane's
record is a `LaidRoute` as any). Tick R14 here and in `roadmap.md`
Stage 10, and a progress-log entry.

## R15: MCTS with A\*

*Design agreed 2026-12-13 (Opus 5.5, a sub-agent reading the code). The
Code session builds exactly this; if something here can't work, stop and
say what and why.*

*Done 2026-12-13, as written. Every test in the design passes (8 in
`tests/mcts.rs`, the two unit tests); only the two `ways_tried` counts
changed. Small additions: `pick` treats 0 visits as 1, selection stops
if `pick` finds nothing (it can't), a budget of 0 returns the best way as
given, and the Best of all test runs the search on `ShortestFirst`'s
order, as `ways` does. No constant tuned. Measured in release. 36Keys:
the best way (PathFinder, 8 of 11, 101.7 mm, 10 vias, score 1.66) left
the 3 pad-blocked connections and no way routed any, so Tree search
didn't run; Route took 4.5 s before and 4.5–4.6 s after, the same
candidates and copper. Searched anyway (budget 44): knot 5 (the 3 stuck
and 2 routes near them), 9 rollouts, 45 routings, not exhausted, 1.4 s:
8 of 11, 102.7 mm, 9 vias, score 1.65 against 1.65 on the same figures,
no Design Check errors: no gain. `crowded()` and `crowded_and_far()`
from plain Shortest first (both engines, budget 4 × n): 2 of 2 (86.6 mm)
and 3 of 3 (93.6 mm), 0 vias, the copper of Best of all's best (the
rip-up twin), where Shortest first routes 1 and 2; 3–4 ms. On
`both_inside()` Best of all runs Tree search (Shortest first routes the
short one, Longest first the long), which lays Shortest first's copper
and is dropped as a copy; the run takes 0.3 s.*

### What the code does now

Best of all (`candidates_every` → `ways`, `suggest/candidates.rs`) runs,
in order: each (engine, sequencer) way as a `Pass` and its rip-up twin
where it left something unrouted; Bus where there's a bundle; PathFinder
when no kept way routed everything with no clashes (and at most
`PATHFINDER_MOST`, 200, connections). Each way is a candidate, scored by
`score`: `Figures` from its layings (length, vias, `bends`, straight
length, worst detour), then the drawing cloned with every laying put, a
`BoardCopper` and `clearance` (each new track against every other net's
tracks, pads and vias) for clashes and margin. `Cost::compare` ranks by
clashes, then unrouted, then quality. `keep` drops a candidate that lays
the same copper (by geometry, `same_copper`) as one kept.

A `Sequencer` (`engine/stage.rs`) only gives an order (`order`) and a
layer to paint (`paint`) before routing starts; nothing in it sees a
connection's result. Maze can't be steered (`can.steer` is false,
`engine/maze.rs`), so Best of all runs Bottom first only with
Topological (`tries`). A `Guide` only weighs the corridor search
(`topo/guide.rs`, `Steer::factor`): it picks which side of copper the
corridor passes, and `band::pull` then pulls the track tight inside it
(R14's first attempt).

Every loop routes a connection the same way: `joined` (a `BoardCopper`
with the pours' fills), else `plan_connection_in` with the one `Router`,
then `Pours::put` and `grow` (`Router::lay`: `add`, then `refile`, which
files the whole copper again). `Router` is `Clone`. `Pours` isn't, and
fills again after every `put`. Rip-up's try (`Pass::retry`) takes up at
most 3 routes this run laid within `RIP_REACH` (3 mm) of the failed
connection's `Why.at`, routes it, lays them again in the order they were
first laid, and keeps that only when all route.

A routing costs about 70 ms on 36Keys: Route's 4.5 s less PathFinder's
0.65 s, over 5 ways × 11 connections. Most of it is the pours' fills
and the `Map` (R12's split). So a rollout that routes the whole board
again costs a whole way.

Nothing in `ecad-core` is random. Each laying gets new `Uuid`s, but the
copper repeats exactly (`pathfinder_is_the_same_twice`,
`the_bus_is_the_same_twice`).

Stop (`routing_job.rs`): the job is forgotten and its `apply` never
runs; candidates already handed to `done` stay in the card's list.

**36Keys:** 14 connections, 3 joined already, 11 to route. The best way
(PathFinder, score 1.64) routes 8, as Maze · Shortest first does; the 3
left are blocked by pads (U2 pads 2 and 3, U1 pad 25: they need 0.65 to
0.90 mm and have 0.29 to 0.54). Rip-up's twins laid their plain ways'
copper (R11).

### What changed from the first sketch

- **Not a `Sequencer`.** A sequencer gives one order before routing and
  never sees a result, so it can't search. Tree search is a fifth routing
  loop, `suggest_mcts`, run once in Best of all after PathFinder, as R11,
  R13 and R14 did.
- **It searches a knot, not the board.** At about 70 ms a routing, a
  rollout of all 11 connections on 36Keys costs as much as one way:
  4 rollouts in 3 s, too few to search anything. So the search takes the
  best way so far, keeps its routes that aren't involved, and searches
  only the **knot**: the connections it left unrouted (at most 3) and the
  routes it laid in their way (within 3 mm of where each got stuck,
  nearest first), at most 5 in all. A rollout routes at most those 5. It
  is rip-up's idea widened into a search: many orders, either engine per
  connection, and the best score kept, where rip-up makes one try and
  keeps it only if every route comes back.
- **Decisions: order and engine, not layers or sides.** Each step of the
  tree is "route this connection of the knot next, with this engine".
  Layers are left to the engines: each already picks layers and vias by
  its own A\* costs, and the only way to force one is painting the whole
  route onto it, which Bottom first already tries and Maze can't do.
  Sides of obstacles are left out: a `Guide` does choose the side, but
  knowing which obstacle needs a probe route per connection first, which
  doubles the cost, and Maze can't be guided. Changing the order and
  the engine already moves routes to other sides.
- **No random numbers, no seed.** Rollouts finish the knot in a fixed
  order with the first engine, and ties in the tree go to the first
  child, so a run repeats exactly with nothing to seed. A seed in `Job`
  would put a search setting on every one-connection route (`Job` is what
  every engine routes one connection with). Random rollouts would add
  noise that a few dozen rollouts can't average out.
- **A budget of routings, not 10 s.** A time budget makes Route's result
  depend on the machine. The budget is a number of routings:
  `MCTS_SHARE` (4) per connection, at most `MCTS_MOST_ROUTINGS` (64).
  Each is one progress step, so the bar is right, and Route grows by at
  most 4 ways' worth, 64 routings (about 4.5 s at 36Keys' 70 ms).
- **Stop drops the search, as it does every way.** A stopped job is
  forgotten and never applied (`routing_job.rs`); a candidate handed over
  after Stop would race the card. "Best so far" is what it returns when
  the budget runs out.
- **Rollouts are scored without `clearance`.** `score` clones the drawing
  and checks every new track against all copper: too dear per rollout.
  Every rollout is laid by the router, which keeps the gaps, so a rollout
  is scored on `Figures` with no clashes and no margin (margin only ever
  moves quality by at most 0.01). The result kept is scored by `score`,
  as every way is.
- **It runs only where the order decided something:** no way routed
  everything cleanly, and some connection the best way left unrouted was
  routed by another way. On 36Keys every way is expected to leave the
  same 3 pad-blocked connections, so it shouldn't run there at all
  (Measure checks).

### Is it worth it

On 36Keys, no. Its 3 failures are blocked by pads, not by routes laid in
the same run; no order or engine frees them, and the gate should keep the
search from running. Route's time there is unchanged.

On `crowded()` (below) it routes 2 of 2 where Shortest first routes 1,
but Best of all's rip-up twin already does that: its first rollout is
rip-up's try. None of the boards in the repo is expected to show a gain
over Best of all. A gain needs a knot that rip-up's one try can't undo:
blockers that must be laid again in another order than they were first
laid, a connection one engine routes and the other doesn't once the knot
is cleared, or a try where a blocker can't come back but more routes
fit without it (rip-up then puts everything back; tree search keeps the
better score). Those are boards denser than 36Keys.

It is built anyway because it costs nothing where it can't help (the
gate), changes no shared routing code, and gives Best of all a search
for the boards that need one. Measure says plainly if it gains nothing.

### Best of all's shares: `suggest/candidates.rs`

```rust
/// How many ways' worth of steps Tree search counts for the progress in
/// Best of all; also its budget: this many routings per connection.
pub const MCTS_SHARE: usize = 4;

/// The most routings Tree search makes in Best of all, however many
/// connections there are.
const MCTS_MOST_ROUTINGS: usize = 64;
```

`MCTS_SHARE` is exported from `suggest/mod.rs` with the other shares.

`score`'s figures move into a helper both use:

```rust
/// The figures of `suggestions` as a way's: routed, length, vias,
/// bends, straight length and worst detour; no clashes and no margin
/// (`score` adds those).
pub(crate) fn figures_of(suggestions: &[Suggestion]) -> Figures
```

`score` becomes `figures_of` plus `clearance`, with every number as now
(the `+ 0.0` on the length kept). Every existing test passes unchanged.

### The search: `suggest/mcts.rs` (new)

| Name | Value | What |
|---|---|---|
| `pub const MCTS_KNOT: usize` | `5` | the most connections laid again |
| `const MCTS_STUCK: usize` | `3` | of those, the most the best way left unrouted |
| `const MCTS_REACH: f64` | `RIP_REACH` (3.0) | how near where one got stuck a route is in its way, millimetres |
| `const MCTS_C: f64` | `0.7` | how much the tree tries less-visited steps (UCT's constant; about 1/√2, Kocsis and Szepesvári's for rewards from 0 to 1) |

```rust
/// What tree search made of the connections asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Searched {
    /// One for each connection not joined, in `wanted`'s order: the best
    /// rollout's, or the best way's as given when nothing was searched.
    pub suggestions: Vec<Suggestion>,
    /// How many connections it laid again.
    pub knot: usize,
    /// How many rollouts ran (0: nothing to search).
    pub rollouts: usize,
    /// How many connections it routed, all rollouts together.
    pub routings: usize,
    /// Whether every order and engine of the knot was tried.
    pub exhausted: bool,
}

/// `wanted` routed again round its knot: `tried` are ways already
/// routed, best first. The connections the best left unrouted and the
/// routes it laid in their way are laid again in the order, and each by
/// the engine of `engines`, that a Monte Carlo tree search picks; the
/// best's other routes are kept as they are. At most about `budget`
/// connections are routed (the last rollout finishes). `go_on` is called
/// after each; `None` when it stopped the work.
pub fn suggest_mcts(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    tried: &[&[Suggestion]],
    engines: &[&'static dyn RouteEngine],
    budget: usize,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Searched>
```

Exported from `suggest/mod.rs` with `Searched` and `MCTS_KNOT`. In
`suggest/rip_up.rs`, `net_of` and `distance` become `pub(super)`.

**Setting up.**

1. Nothing to search (`Searched` with `tried[0]`'s suggestions, or none
   when `tried` is empty, `knot` and `rollouts` 0, `exhausted` true) when
   `tried` is empty, the drawing has no board, or the knot below is
   empty. An empty `engines` is `[default_engine()]`.
2. Each of `wanted`, in the best way (`tried[0]`): the suggestion whose
   `from` and `to` equal it (`End` is `PartialEq`, and every loop clones
   its suggestions' ends from `wanted`), giving **laid** (`Ok`),
   **failed** (`Err`) or **absent** (that run found it joined).
3. `nets`: `net_of(router.copper(), w)` for each, from `Router::new` on
   `drawing` (pads don't change).
4. **Stuck:** the failed ones that another of `tried` routed, then the
   other failed ones, each group in `wanted`'s order; the first
   `MCTS_STUCK`.
5. **In their way:** each laid connection `j`, of a net none of the
   stuck shares (a stuck one with no net shares none), whose laying is
   within `MCTS_REACH` of a stuck one's `Why.at` (`distance(at, laying)`,
   the least over the stuck). Nearest first, ties by index, until the
   knot holds `MCTS_KNOT`. The **knot** is the stuck, then these, in
   that order.
6. **Base:** a clone of `drawing` with every laid connection not in the
   knot `put`, in `wanted`'s order, and `Router::new` on it (`None`:
   nothing to search). These coexisted on the best way's board, so
   leaving the knot's out only frees room.
7. **Kept as they were:** failed connections not in the knot keep the
   best way's `Why`, not routed again (every way failed them).
   **Loose:** absent ones that `joined` doesn't find joined on `drawing`
   itself (once, at the start): joined in the best way by its own
   routes, so perhaps not here. Absent ones joined on `drawing` stay out
   for good: copper only grows.

**A state** is the base with some layings on it:

```rust
struct State {
    drawing: Drawing,
    router: Option<Router>,
    pours: Pours,
}
```

Made from the base by cloning its drawing and router, a new `Pours`, and
for each laying on a node's path, in order: `pours.put` and `grow` (the
request from its connection's ends). That is the router a run grows (R12:
`grow` is `lay`, and `refile` files the whole copper again, so laid one
by one or replayed, the router is the same). Replaying costs a drawing
and router clone and a `refile` per laying, a few milliseconds, far
less than one routing. `State::route(i, engine)`: `None` if `joined`;
else `plan_connection_in` with `Steer::default().with_engine(Some(engine))`,
then on `Ok` `pours.put` and `grow`, and `Some(result)`, as rip-up's
`Run::route` does. Each `route` that returns `Some` is a routing: add
one to `routings` and call `go_on()`; `false` returns `None`.

**The tree.** An arena, `Vec<Node>`, the root first:

```rust
struct Node {
    /// The knot connection routed here and its engine (indices into the
    /// knot and `engines`); none at the root.
    step: Option<(usize, usize)>,
    /// What routing it gave; `None` when it was joined already.
    result: Option<Result<Laying, Why>>,
    parent: Option<usize>,
    children: Vec<usize>,
    /// Steps not yet tried from here, in order.
    untried: Vec<(usize, usize)>,
    visits: u32,
    total: f64,
    /// Every way on from here has been tried.
    exhausted: bool,
}
```

A node's `untried` is every knot connection not on its path, in knot
order, each with every engine in `engines`' order. A node whose path
holds the whole knot has none, and is exhausted.

**Each iteration**, while `routings < budget` and the root isn't
exhausted:

1. **Select:** from the root, while the node has no `untried`, go to its
   child `pick` chooses.
2. **Expand:** make the node's state; take its first `untried` step
   `(c, e)`; `route(knot[c], engines[e])` gives the new child's
   `result`.
3. **Roll out** from the child's state: the knot connections not on its
   path, in knot order, each `route(_, engines[0])`; then each loose one
   the same way (`route` skips one joined now).
4. **Score:** the rollout's suggestions in `wanted`'s order: the best's
   laying for each connection in the base, its `Why` for each kept as it
   was, and the path's and rollout's results for the knot and the loose
   (a joined one left out, as every loop does). Its cost is
   `figures_of(&suggestions).cost()`. If `Cost::compare` puts it before
   the best rollout so far (the first is kept on ties), it becomes the
   best.
5. **Back up:** `r = reward(done, s, cost.quality)`, `s` = the knot's
   size plus the loose count, `done` = those not `Err`. Add 1 to `visits`
   and `r` to `total` on the child and every node above it.
6. **Exhausted:** a child whose path holds the whole knot is exhausted;
   then each node up from it whose `untried` is empty and every child
   exhausted is too.

```rust
/// Which child to go down to: the largest `total / visits + MCTS_C *
/// sqrt(ln(parent) / visits)` among those not exhausted (each `(visits,
/// total, exhausted)`), the first on ties; `None` when all are exhausted.
pub(super) fn pick(children: &[(u32, f64, bool)], parent: u32) -> Option<usize>

/// A rollout's reward, from 0 to 1: `done` of the `of` connections
/// searched made, and the whole result's `quality`. One more done always
/// earns more than any quality: `(done + 1 / (1 + quality.max(0))) /
/// (of + 1)`.
pub(super) fn reward(done: usize, of: usize, quality: f64) -> f64
```

Every child has been visited once when made, so `visits` is never 0.
Selection can't stop at an exhausted node (it would have been marked), so
it always ends at a node with an untried step, and every iteration routes
at least one connection: the loop ends within `budget` iterations. The
last rollout may run past `budget` by at most the knot's size plus the
loose count.

**Results.** `Searched` with the best rollout's suggestions, `knot`,
`rollouts` (iterations), `routings`, and `exhausted` (the root's).

Why the stuck first: the first step tried at the root is the first stuck
connection with the first engine, and its rollout lays the blockers
after it. That is rip-up's try (`one_rollout_lays_what_rip_up_lays`
pins it on `crowded()`), so where rip-up's one try works, the first
rollout finds it, whatever `MCTS_C` is. Why `reward` is scaled by the
knot and not the board: with `s` 5, one more connection done is worth
0.17, the same size as the exploration term after a few visits, so the
tree leans towards what routes more; scaled by 11 or 200 connections it
would only explore. Why exhausted children are skipped: their every
leaf has been scored (and the best kept), so visiting again routes
nothing new.

**Cost and memory.** Each iteration: one state (a drawing and router
clone, a `refile` per laying on the path, at most 4) and at most 5
routings plus the loose. The tree holds at most `budget` nodes, each a
`Laying`: under a megabyte. Nothing per node is a board.

**Pours, joined, pairs.** A knot connection on a net with a pour is
routed by `plan_connection_in`, so through its pour where that costs
less, as everywhere. `joined` is checked before each routing, so a
connection an earlier route of its net (or a pour) joins is left out.
A pair's two nets are two connections, as in every loop but Pair's.

### In Best of all: `suggest/candidates.rs`

- In `ways`, when `every`, after PathFinder:

  ```rust
  // Tree search, only where no way routed everything cleanly and the
  // order decided something: a connection the best way left unrouted,
  // another way routed.
  ```

  With `share = MCTS_SHARE * wanted.len()` and `made` counting `each()`
  as PathFinder's does: if no kept candidate routed everything with no
  clashes (worked out again: PathFinder may have), `wanted.len() <=
  PATHFINDER_MOST`, and `order_mattered(&out)`, run `suggest_mcts` on
  `ShortestFirst.order(board, wanted)` with `tried` the kept candidates'
  suggestions in `best_first` order, `engines`, and `budget =
  share.min(MCTS_MOST_ROUTINGS)`. `None` returns `out`. When `rollouts >
  0`, `keep(score(.., "Tree search", found.suggestions))` (`tried`
  borrows `out`, so it ends before `keep`). Then call `each()` until it
  has been called `share` times in all.
- `fn order_mattered(out: &[Candidate]) -> bool`: the best (by
  `best_first`) has an `Err` suggestion whose `from` and `to` another
  candidate routed (`Ok`).
- `ways_tried(_, _, true)` adds `MCTS_SHARE` (with `BUS_SHARE` and
  `PATHFINDER_SHARE`); with `false` it's as now. Compare has no Tree
  search way.
- No rip-up twin: it is rip-up widened.
- More steps than `share` (the last rollout running past the budget)
  fill the bar early; `routing_job.rs` clamps.

**Never worse for Route.** It is one more candidate; Route lays the best
by `Cost::compare` and `keep` drops a copy. Its result can score below
the way it started from (laying the knot again round the base isn't
always possible as before), and then it ranks below it.

**The app doesn't change.** Route's card sizes its bar with
`ways_tried`, lists "Tree search" by name and lays it as any other.

### Tuning

Not expected: the tests don't depend on `MCTS_C` (on `crowded()` the
first rollout wins; `both_inside()` is searched whole). For time only:
if Measure finds Tree search runs on 36Keys and adds more than 3 s,
`MCTS_MOST_ROUTINGS` 64 → 32, and say so.

### Tests

Boards in `tests/common/mod.rs`: `walled(short, long)` becomes
`walled_with(&[short, long])`, which takes any number of connections
(connection `k` is R`2k + 1` to R`2k + 2`, its wire at y = 20k, as now
for two); `walled` calls it, so every existing board is the same. New:
`crowded_and_far()`: `crowded()`'s two connections and a third from
(5, 5) to (12, 5), far from the walls, so Shortest first lays it first
and it is nowhere near the gap.

In `tests/mcts.rs` (new), `best` being `plain(.., Steer::default())`
(Topological, Shortest first) unless said:

- `one_rollout_lays_what_rip_up_lays`: `crowded()`, `engines`
  `[&TOPOLOGICAL]`, `budget` 1. `rollouts == 1`, `routings == 2`,
  `knot == 2`; 2 of 2 routed, the same `copper` as `suggest_rip_up`
  with `Steer::default()`; Design Check has no errors with them put.
- `tree_search_leaves_the_rest_as_they_were`: `crowded_and_far()`,
  `[&TOPOLOGICAL]`, `budget` 12. `best` routes 2 of 3; tree search 3 of
  3, `knot == 2`; the far connection's laying has the same track ids and
  points as in `best`; no Design Check errors.
- `tree_search_tries_every_way_when_the_budget_allows`: `both_inside()`
  (room for one), `[&TOPOLOGICAL, &MAZE]`, `budget` 100. `knot == 2`,
  `exhausted`, `routings == 16` (4 first steps with a rollout of 1
  each, then 8 second steps), `rollouts == 12`, 1 of 2 routed.
- `tree_search_keeps_to_its_budget`: `both_inside()`, `[&TOPOLOGICAL,
  &MAZE]`, `budget` 5: `routings == 6` (the third rollout finishes),
  `rollouts == 3`, not `exhausted`.
- `tree_search_has_nothing_to_do_where_everything_routed`: `clear()`.
  `knot == 0`, `rollouts == 0`, `routings == 0`, the same `copper` as
  `best`, `go_on` never called.
- `tree_search_is_the_same_twice`: `crowded_and_far()` and
  `both_inside()`, each twice with `[&TOPOLOGICAL, &MAZE]` and budget 12:
  the same `copper`, `rollouts` and `routings`.
- `tree_search_stops_when_asked`: `crowded()`, `go_on` false on its
  second call gives `None`, called twice.
- `best_of_all_adds_tree_search_only_where_the_order_decided`:
  `candidates_every` with `[&TOPOLOGICAL]`. On `clear()` and `crowded()`
  (its rip-up twin routes both) no "Tree search" candidate. On
  `both_inside()` (Shortest first routes the short one, Longest first the
  long one): `suggest_mcts` run as `ways` runs it (on `wanted`, `tried`
  the candidates other than "Tree search" in `best_first` order, budget
  `MCTS_SHARE * 2`) has `rollouts > 0`, and some candidate has its
  `copper` (it is "Tree search", or `keep` dropped it as a copy).

In `suggest/tests.rs`:

- `uct_picks_by_score_and_skips_what_is_done`: `pick(&[(5, 4.0, false),
  (1, 0.5, false), (4, 3.9, true)], 10)` is `Some(1)` (1.27 against
  1.56); `pick(&[(50, 40.0, false), (50, 30.0, false)], 100)` is
  `Some(0)`; `pick(&[(2, 1.0, false), (2, 1.0, false)], 4)` is `Some(0)`;
  all exhausted is `None`.
- `a_rollout_that_routes_more_always_earns_more`: `reward(2, 3, 9.0) >
  reward(1, 3, 0.0)`; `reward(1, 3, 1.5) > reward(1, 3, 1.6)`; each from
  0 to 1.

Counts that change: `tests/rip_up.rs`'s `ways_tried_counts_rip_up_ways`
adds `MCTS_SHARE` to both sums; `tests/engine_choice.rs`'s failing-engine
test also subtracts `MCTS_SHARE`. Every other test passes unchanged
(`figures_of` keeps `score`'s numbers). If one doesn't, stop and say
which and how.

### Measure

With a throwaway ignored test in release (as R10–R14 did), deleted after:

- **36Keys**, `candidates_every` with `[&TOPOLOGICAL, &MAZE]`: whether
  Tree search ran (which connections the best way left, and whether
  another way routed any). Route's time before (4.5 s) and after; the
  best way, its count (8) and copper as before. If it ran: its knot, its
  rollouts and routings, routed, length, vias and score against the
  best's, and its time.
- **36Keys, searched anyway:** `suggest_mcts` with `tried` Best of all's
  candidates best first, both engines, budget 44 (`MCTS_SHARE` × 11):
  the knot (which connections), `rollouts`, `routings`, `exhausted`,
  routed, length, vias, score against the best's, and its time. Expect
  the same 8 routed: the gain there is nil. Say so either way.
- **`crowded()` and `crowded_and_far()`:** `suggest_mcts` from plain
  Shortest first, both engines, budget `MCTS_SHARE` × n: routed, length,
  vias and score, against Best of all's best (the rip-up twin) and
  against plain Shortest first; its time.
- **`both_inside()`:** Best of all with both engines: whether Tree search
  ran, was kept or dropped as a copy, and where it ranks; its time.

### Docs

`using.md`: one sentence where Route's ways are described ("When one way
leaves a connection unrouted that another routed, Route also tries Tree
search: the stuck connections and the routes in their way laid again in
many orders, each by either engine, the best kept; it shows as one more
way."). "How to add an engine" step 3 adds `suggest_mcts` to the loops
it lists. The `CLAUDE.md` map: `suggest/` gains `mcts` (tree search: the
best way's stuck connections and the routes in their way laid again in
the order, and by the engine, a small Monte Carlo tree search picks).
`file-formats.md` doesn't change (nothing saved). Tick R15 here and in
`roadmap.md` Stage 10, and a progress-log entry.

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
3. If it routes many connections together: a loop in `suggest/` beside
   `suggest_steered`, rip-up's `Pass`, `suggest_negotiated`,
   `suggest_bus` and `suggest_mcts`, run as a
   way in `candidates.rs`'s `ways`.
4. If it decides the order or steering of many connections: implement
   `Sequencer` and add it to `sequencers()` so Route tries it.
5. Add it to `ENGINES` in `engine/mod.rs`.
6. Tests: a clear board, round an obstacle, Design Check clean, keep-outs
   respected, a reason when it fails.
