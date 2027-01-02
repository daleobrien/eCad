# Roadmap

One order for the work: the schematic (S), the board (P), the routing
engines and algorithms (R), the window (U), the KiCad import and routing
evals (K, E), the part store (L), the server (A), the demand map (D),
breeding boards (G), the web (W), the starter library (M), neat
tracks (N), choosing tries (T), refactoring (F) and the board's outline (O).
Stages 1 to 13 are done and their plans deleted (they are in git history, as
are those since: D, F, G, M, N, O, T and W); none is open. What's left over is
under [Later](#later). What each step
did is in the progress log in [`rust-port-plan.md`](rust-port-plan.md), and
how the evals work is in [`evals.md`](evals.md). S and P depended on each
other, so this order followed the dependencies and reached a usable board
early.

Phase numbers refer to the plans: **S2** is schematic Phase 2, **P4** is PCB
Phase 4. While a plan is open, tick items off in it; this page only says when.

## Why this order

- **Net properties are one job.** S2 and P1 are the same work: properties set
  on the schematic, rules worked out on the board. Almost everything on the
  board side needs them.
- **Some steps reach across both plans.** Pin and gate swaps (P6, S6) need
  multi-unit parts (S1) and the routing engine (P4). Differential pairs and
  buses on the board (P8) come from "pair with" and interfaces (S4). Blocks
  that carry their board layout (S6) need the board side settled first.
- **Live checking is one idea on both sides.** S7 and P3 both turn Check
  into a live status, so building them together gives one shared design.

## Stage 1: foundations

- [x] **S1:** PDF and printing, multi-unit parts (gates), annotate on demand,
  hop-overs, find and replace, pin tables.
- [x] **S2 + P1:** net properties on the schematic and the rules derived from
  them on the board, with net classes and the fab profile.
- [x] **File format growth:** decide how the format takes on net properties,
  gates, buses and blocks (versioning, migration, what's optional), so later
  stages don't each need their own migration. Not the whole of S8.

## Stage 2: live checks and everyday routing

- [x] **P2:** the connections list, bundled ratsnest and routability while
  placing.
- [x] **P3 + S7 together:** the copper index, net-aware routing that can't
  break rules, and live checks with plain reasons and fixes, on the board and
  the schematic alike.

## Stage 3: a real board

- [x] **P7:** copper pours that are always right.
- [x] **S3:** connect by intent (pin to pin, by name, tidy the sheet).

**Milestone:** a real two-layer board can be designed and ordered with
rules, ground pours and manufacturing files. Fabricate one here and let what
it teaches shape the stages after.

## Stage 4: the routing engine

- [x] **P4 spike:** prove the triangulation, search and rubber band on a
  small board before committing. (Connections ▸ New router ghosts it
  while routing.)
- [x] **P4:** the topological engine, re-flow and styles. (Tab and the
  Connections card's Route buttons lay tracks; they follow their parts.
  Re-flow on rule changes and an incrementally updated map are left.)
- [x] **P5:** guided routing (sketching, waypoints, layer painting,
  suggestions and reasons). (Painting isn't saved with the board; routes
  keep the layers it gave them.)

This is the riskiest stage. It comes after the milestone so a usable app
never waits on it, and existing tracks stay as pinned routes throughout.

## Stage 5: meaning

- [x] **S4:** buses and interfaces matched by role. (Interfaces' board
  rules, pairing and lengths, come with P8.)
- [x] **S5:** parts that know their datasheets, with checks and fixes from
  that knowledge. (The AI helper that reads a datasheet is left for later.)
- [x] **P8:** differential pairs, length targets, teardrops, blind and
  buried vias, return-path warnings.

## Stage 6: reuse and feedback

- [x] **S6:** blocks (with their layout), parametric blocks, hierarchy you
  fold or open, variants.
- [x] **P6:** pin and gate swaps updating the schematic, placement nudges,
  candidates to compare.

## Stage 7: as wanted

- [x] **S8:** a text form of the drawing, visual diff, history timeline.
- [x] **S9:** live values and calculators on the sheet. (The optional
  ngspice run is left for if it's wanted.)
- [x] **P9:** DFM checks, cost and lead-time hints.

## Stage 8: routing engines

- [x] **R1–R7:** pluggable routing engines. A `RouteEngine` trait built from
  stages (finding a way, shaping it into copper, ordering connections);
  today's router as the Topological engine; a Grid (example) engine as a
  template; the Engine row to choose one in the app; Compare engines to try
  each one side by side.
- [x] **R8:** Best of all: every engine every way, ranked by a cost
  (clashes, then unrouted, then length, vias, bends and detours), the best
  shown to accept.
- [x] **R9:** one Route button: pick nets in the Connections card (or
  none for all), Route tries every engine every way and shows the best as
  ghosts with the runners-up; Fix faulty on its own; Engine row in
  Advanced.

## Stage 9: the window

- [x] **U1–U8:** focus (schematic or board) decides what's offered;
  activities in a left panel that tear off into floating palettes and park
  when focus doesn't suit them; Properties shows only the selection; Cmd-K
  for every action; a mini-toolbar by the selection.

## Stage 10: routing algorithms

- [x] **R10:** Maze, the grid engine done properly: every layer, vias, a
  fine grid round each connection. Replaces Grid (example).
- [x] **R11:** rip-up and retry: a connection left unrouted takes up the
  routes laid before it in the same run, routes first, and they're laid
  again; kept only when all of them route. Best of all's " · Rip-up" ways.
- [x] **R12:** cheap trial routing: a run builds one router and grows it
  with each route it lays, rather than making one for every connection.
- [x] **R13:** PathFinder (negotiated congestion): every connection
  routed at once on Maze's grid, sharing room at a rising price until they
  settle; a "PathFinder" way in Best of all when no way routes everything.
- [x] **R14:** bus routing for bundles: a bundle of 3 or more laid as
  lanes side by side on one layer along one spine; a "Bus" way in Best of
  all where there's a bundle.
- [x] **R15:** MCTS with A\*: the best way's stuck connections and the
  routes in their way laid again in the order, and by the engine, a
  small Monte Carlo tree search picks; a "Tree search" way in Best of all
  where one way left unrouted a connection another routed.
- [x] **R16:** push and shove.

## Stage 11: routing evals

- [x] **K1–K5:** KiCad board import: a `.kicad_pcb` as a drawing with a
  stand-in schematic, checked on a corpus of real boards, with the board's
  own rules; in the app as File ▸ Import ▸ KiCad Board….
- [x] **E1–E3:** the eval: every engine on every corpus board, runs
  compared board by board, settings tuned on a held-out split. (Built and
  in use; tuning carries on as routing changes. See
  [`evals.md`](evals.md).)
- [x] **E4:** small cases with known answers, drawn and planted, routed
  and graded by family with no corpus. (First step; what's next is in
  [`evals.md`](evals.md).)

## Stage 12: the part store

- [x] **L1–L4:** a drawing that keeps the footprints its board uses, so
  it opens whole without the library; each part's shape saved once,
  linked or not, copies saving only what makes them different; footprints
  and copies behind the library marked and updated. (Done; the plan is
  deleted. The format is in `file-formats.md`, the marks in `library.md`.)

## Stage 13: the server

- [x] **A1–A7:** eCad with no window: one API over `ecad-core`, defined
  once as Rust types with a generated OpenAPI spec, reached over MCP,
  HTTP and the command line. Read-only commands first, then routing
  jobs, then edits (moving what edits need out of `SheetView` into core).

(Done; the plan is deleted. How to use it is in [`server.md`](server.md).)

## Stage 14: a learned demand map (an experiment)

- [x] **D1–D5:** a very small model that predicts where copper will be
  wanted, so Maze leaves room for the nets to come. Each step has a gate
  and stops the work if it fails; D1 needs no model. (Stopped at D1: even
  a perfect map doesn't help Maze enough, as the way found is pulled tight back
  into the room it left.) The plan is deleted; the numbers are in the progress log.

## Stage 15: breeding boards (an experiment)

- [x] **G1–G5:** a genetic algorithm over whole routed boards: nets taken
  from one of Route's ways into another, and the routers mend the rest.
  Each step has a gate and stops the work if it fails; G1 only asks whether
  boards can be crossed. (G1 to G3 are done: given twice Improve's CPU,
  crossing leaves fewer open than the same search without it. G4, the verdict, passed on `core`, a sample of `train` and `held-out`, at three times Improve's CPU. G5 put it in the app, now the Route button's Combine; a new baseline is left, under Later.) The plan is deleted; the numbers are in
  the progress log.

## Stage 16: eCad on the web

- [x] **W1–W6:** the same app in a browser, as WebAssembly on GPUI's web
  backend, published as a static site at [ecad.do.id.au](https://ecad.do.id.au)
  by each push to main. It keeps its files in the browser and routes on web
  workers. Done 2027-01-01 and its plan deleted; what wasn't tried is under
  Later.

## Stage 17: a starter library for home projects

- [x] **M1–M6:** the library eCad ships with, grown from 54 parts to
  234: passives by value, maker boards (XIAO, Pico, ESP32, Arduino), power,
  connectors and everyday chips. First the faults in today's library, and
  updates that reach people who already have eCad. Then LCSC numbers for
  ordering, and a sample board made only from it (`Samples/`). Done
  2026-12-28 and its plan deleted.

## Stage 18: neat tracks

- [x] **N1–N5:** routed tracks that look cared for where it costs nothing:
  neighbours that turn together, bends in line, even gaps. First a measure of
  neatness, checked against designers' boards; then bends slid and flipped;
  then groups of tracks; then neatness between whole boards, as a choice. Each
  step has a gate and stops the work if it fails. (N1, the measure, is done, its
  gate only just passed; N2, bends slid and flipped, is done; N3, groups, and
  N4's tie-break missed their gates and are left out; N5, routes laid again in
  bundles, is a choice, off to begin with.) Done 2026-12-29 and its plan
  deleted; the numbers are in the progress log.

## Stage 19: choosing tries (an experiment)

- [x] **T1–T5:** Combine choosing better what to try next, by a simple rule or
  a small random forest, as most tries are thrown away. Left out: a perfect
  choice would help a lot, but the forest was hardly better than a rule, and
  the rule gained nothing dependable in whole runs. T5 was stopped with about
  half its boards run. The numbers are in the progress log
  ([`rust-port-plan.md`](rust-port-plan.md)); the plan, code and scripts are
  on the branch `try-ranking`.

## Stage 20: refactoring

- [x] **F1–F5:** the same app, easier to change: a folder per layer in
  `ecad-core`, in an order held by a test, where 54 modules had each needed all
  the others; `SheetView`'s state in groups that guard their fields; the
  longest functions split; `CLAUDE.md` cut to its rules. Done 2027-01-01 and
  its plan deleted; the routed copper, the files exported and the saved format
  are as they were.

## Stage 21: the board's outline

- [x] **O1, O2:** an imported KiCad board's holes are cut, and kept clear of.
- [x] **O3:** holes drawn in the app.
- [x] **O4:** corners added and taken away.
- [x] **O5:** curved edges, kept as arcs from KiCad to the Gerbers.
- [x] **O6:** an outline brought in from a DXF.
- [x] **O7:** the server's commands for the edge, and an example board with a
  rounded edge and slots. Done 2027-01-01 and its plan deleted.

## Later

Left over from the finished plans, each to be planned when wanted:

- **Schematic:** an interface's nets get their pairing and length rules
  together on the board (a USB pair, an SPI bus kept short); an AI helper
  that reads a datasheet and proposes part knowledge to confirm; design
  review mode (comments pinned to parts, nets or areas, walked through
  and resolved); a full SPICE run (ngspice) on a selected block.
- **Window:** palettes as separate OS windows; user-made activities (pin
  any card into a custom palette); a bottom dock for wide tables; the
  activity bar's order customisable. Five checks by hand of U1–U7 were
  never ticked: every activity opens and works, tear off and route from a
  floating palette, parking when focus changes, Cmd-K's actions, the
  Properties table's buttons. From the port: a toolbar you can customise
  (reorder, add, remove).
- **Server:** routing a file in one `call` (`route` with a `path` and a file
  to write); the app as a client of a running server (two windows, or
  another machine); live updates pushed to clients when a drawing changes
  (server-sent events, MCP resource notifications); a web front end on the
  HTTP API; `ecad-eval` run through the server instead of its own child
  processes.
- **Board:** editing its thickness, copper, mask colour and finish, which the details only show.
- **3D:** parts in the STEP export, as boxes from a height saved with each footprint, or as
  models of their own; a 3D view; the STEP tried in Fusion, FreeCAD and SolidWorks.
- **Outline:** DXF export, and a DXF onto the silkscreen or copper; DXFs from
  FreeCAD, LibreCAD, Fusion and Inkscape tried, as only KiCad's and our own
  have been; plated cut-outs and castellated edges; curved pours and keep-outs,
  and adding corners to them; V-scores, tabs and panels; more than one board in
  a drawing; a narrowest cut for a custom fab, which has none to go by; a board
  with slots looked at in a fab's own preview.
- **Library:** boards and parts left out for want of a maker's drawing or
  pinout that could be read (30-pin ESP32 DevKit V1, ESP32-C3 SuperMini,
  NodeMCU-32S, Arduino Pro Mini, relay and MP1584 modules, Grove socket); the
  toggle switch's exact footprint; where the unused `KiCadAntenna` footprint
  came from; keep-outs a footprint can hold (antennas, the microSD's contacts);
  boards held against their 1:1 prints; the sample made as a real board; LCSC numbers for more than JLCPCB's basic and
  preferred parts; the relay's and audio jack's contacts tried with a meter.
  Everything shipped stays MIT-compatible: nothing converted from KiCad's,
  Espressif's or Seeed's OPL libraries (CC-BY-SA), or SparkFun's (CC-BY).
  Adding a row of numbered pins along a side in one go.
  Footprints imported from KiCad before format v3 lack the layers and pad
  details dropped then, until they're imported again.
- **Examples** (`docs/examples.md`): each made as a real board and marked built; programs for them; words on a board's silkscreen, to name its terminals.
- **Platforms:** Linux tried on real desktops (it's built, packed and tested in CI:
  the title bar on GNOME with Wayland, scaling, file dialogs, graphics drivers,
  ⌘ and ⌥ in hints), and for ARM; Finder previews (Quick Look and
  thumbnails); PNG export.
- **Web:** twenty minutes of use and ten Route runs in each of Chrome, Safari and
  Firefox, as only the desktop app's built-in browser (Chromium) has had them;
  in those, a real download, file picker and paste, and composing Chinese or
  Japanese; a real phone and tablet. Not planned: accounts, drawings kept on a
  server, sharing a drawing that isn't on GitHub by link, working together on a drawing.
- **Neat tracks:** an allowance, a little quality given up for the neater of two
  whole boards (N4's other half; each must be neatened before it's judged, and
  it may choose only what's handed over); a Neaten action on tracks drawn by
  hand; symmetry, and copying one part's routes to its
  twin.
- **A direction for each layer:** tried for looks and left out, but Improve left fewer
  connections open with it on `quick` (257 → 241 at `maze.against` 1.2, nearly all on one
  board): worth a run on `core` for that. The switch is `evals/dir-off/prefer.patch`.
- **Breeding boards:** a new baseline (G5; see Left for later in
  [`evals.md`](evals.md)); Route first against Improve first on bigger boards,
  and stopping after Improve, neither of which was measured.
- **Routing evals:** see Left for later in [`evals.md`](evals.md).
- **Refactoring:** three parts of `SheetView`'s state still have fields any of
  it can change: the library panel, which cards are open, and the viewport.

## Keeping this page current

When a stage is done, note it in the progress log in `rust-port-plan.md`.
If doing a stage changes the plan (the milestone board is meant to), update
the order here and say why.
