# PCB routing plan

How to grow eCad's PCB from "draw a track corner by corner" into routing a
person *guides* rather than draws. The aim isn't to copy KiCad or Altium but
to question the habits they share, and build on what eCad already has: a
schematic and board that stay in step live.

The order to work in, across this plan and its partner, is in
[`roadmap.md`](roadmap.md).

Tick items off as they land; the progress log in `rust-port-plan.md` records
the details.

## What's there now

- **Model:** `Track` (layer, width, points) and `Via` (position, diameter,
  drill). The board has one `track_width` and one `clearance`. A `Zone` is a
  net and a layer, with no shape of its own.
- **Routing:** click to drop corners, straight then 45° (`route45`); **L**
  changes layer, **V** drops a via. Routes snap to pads, track corners, vias
  and anywhere along a track; a route back onto its own track replaces the
  stretch it bypasses (`Board::replace_stretch`).
- **Editing:** tidy-up after edits (`tracktidy`, sharing `path_tidy` with
  wires); drag a corner or piece, delete, split, a width per piece
  (`track_edit`).
- **Schematic ↔ board, live:** parts with footprints appear on the board as
  they're added (`auto_place`), footprint changes and deletions follow,
  selection is linked both ways, and nets come straight from the schematic
  (`BoardCopper`), with the ratsnest and clearance problems in Design Check.
- **Output:** Gerber export.

## Principles: what to do differently

Most PCB tools inherit a 1980s model: the board is a drawing, tracks are
lines you place one corner at a time, rules live in a separate dialog,
checking is a batch step at the end, and the autorouter is an all-or-nothing
button you mostly don't trust. Each of those can be challenged.

1. **Intent first, geometry second.** You say *what* should connect, *how
   much it matters* and *roughly which way it should go*; the tool works out
   the exact copper. Every result stays editable and can be solved again.
2. **Rules live with the schematic.** Whether a net carries 2 A, 48 V, a
   clock or a USB pair is a fact about the circuit, so it's set on the
   schematic's wires, net labels and pins, and the board's rules follow
   from it live. Track width comes from current (IPC-2152) and clearance
   from voltage (IPC-2221); numbers are only typed where you want to
   override them.
3. **Correct by construction.** Copper that breaks a rule can't be placed.
   Design Check becomes a status light and a list of what's *unfinished*,
   not a hunt for mistakes.
4. **Topology before geometry.** A route is stored as *which way it passes
   each obstacle, on which layer*, not only as fixed corners. The exact
   shape is worked out from that, so when a part moves, its tracks flow
   with it, as schematic wires already follow their parts (`follow`).
   Corners you want kept exactly are pinned.
5. **One engine for every way of routing.** Clicking a route, sketching a
   path, re-flowing after a move and autorouting are the same solver with
   different amounts of guidance. The autorouter isn't a separate program
   whose output you then clean up.
6. **Suggestions, not surprises.** The tool proposes routes as ghosts
   (like Arrange's previews) that you accept, tweak or reject. It never
   silently rewrites what you've done, and it can always say *why* it
   couldn't route something.
7. **Placement and routing together.** Routability shows while you place
   (congestion, crossing counts), and routing can propose small changes
   back up the chain, such as swapping two equivalent pins, which update the
   schematic live.

## Prior art, and where it falls short

- **Guided routing already exists in high-end tools.** Altium's ActiveRoute
  routes selected connections along a Route Guide you draw. Cadence Allegro
  has bundles, flow planning and scribble routing, and Siemens has sketch
  routing. All are bolted onto a geometric router, cost a lot, and are
  modes you switch into rather than the main way of working.
- **Topological (any-angle, rubber-band) routing** (TopoR, and the open
  Rust "GridLess" for KiCad) works out which side of each obstacle a route
  passes before drawing exact shapes. It typically gives fewer vias and
  shorter tracks, and maps naturally onto guided routing and re-flow.
  Its weak spots are power nets routed as point-to-point links rather than
  trunks, and loose control of 45° style.
- **Grid A\* with rip-up and reroute** (Freerouting, the Rust core of
  KiCadRoutingTools) is well understood and reliable at completing boards,
  but produces mechanical-looking results that need cleanup.
- **AI layout** (Quilter, DeepPCB, Flux) is cloud-based and batch. Quilter
  places and routes together and returns several candidates to compare;
  DeepPCB uses reinforcement learning; Flux finishes routing after you've
  done the critical nets by hand. Good ideas to borrow: parallel candidates
  and physics-based scoring. Not a fit for a local, interactive app's core.

**Decision:** build a topological core (a constrained Delaunay triangulation
of the free space on each layer, with routes as paths through it), and turn
the result into copper with a rubber-band step that honours clearances and a
chosen style. Keep grid A\* as a fallback for dense fan-out if the
topological search struggles there. Crates to evaluate: `spade` for
triangulation and `i_overlay` for polygon operations (pours, clearance
shapes).

## Phase 1: intent and rules on the schematic

- [x] **Net properties** set in the schematic, on a wire, net label or pin,
  and shown in the net's details on both sides:
  - current, voltage and kind (signal, power, ground, clock, high-speed);
  - "pair with" another net for differential pairs;
  - priority (route first), and "keep short" or a target length.
- [x] **Derived rules:** track width from current and copper weight,
  clearance from voltage, via size from width. Every derived value shows
  where it came from and can be overridden.
- [x] **Net classes** still exist, but as named bundles of properties
  rather than the only way in. Power nets get a sensible class by default.
- [x] **Fab profile:** pick a manufacturer preset (or "custom") that sets
  the board's minimums: width, clearance, annular ring, drill, hole gap and
  edge distance. Changing it re-checks everything live.
- **Code:** `ecad-core::net_props` (stored on the schematic and saved with
  it), `ecad-core::rules` (derives the numbers), and a Rules card in the PCB
  panel. Document in `file-formats.md`.

## Phase 2: connections, not airwires

- [x] **Connections list** in the PCB panel: every connection still to
  make, grouped by net, with its status (unrouted, suggested, routed,
  pinned), length, and the rule it's under. Click one to see it, double-
  click to route it. (Done as bundles and loose connections with length;
  status and rule come with P3's routing.)
- [x] **Bundled ratsnest:** related connections (a bus, a connector's pins)
  are drawn as one thick flow line with a count, rather than a spider's web
  of straight lines. A count of crossings and a congestion heat map show how
  routable the placement is.
- [x] **Live routability while placing:** dragging a part shows the
  crossing count and congestion change as you go.
- **Code:** `ecad-core::connections` (built from `BoardCopper`), and the
  panel and drawing in the app.

## Phase 3: the copper index and correct-by-construction routing

- [x] **Spatial index:** the copper on each layer (pads, tracks, vias,
  pours, board edge) in a grid of buckets, each shape grown by the clearance
  that applies to its net pair. Design Check uses it too. (Pads, tracks and
  vias so far; pours and the board edge join with P7.)
- [x] **Net-aware click routing,** improved: starting on copper picks up its
  net and its width; a guide line points to the nearest unconnected pad;
  landing on the same net's copper finishes; other nets' copper is refused
  with the reason shown.
- [x] **Walkaround from day one:** segments bend round obstacles as the
  cursor moves rather than turning red or stopping short. (Round one
  obstacle at a time for now; a step that can't get round turns red with
  the reason.)
- [x] Design Check becomes **status, not a hunt:** a light in the toolbar
  with "2 unrouted, 0 problems", and the list in the Check tab.
- **Code:** `ecad-core::copper_index`, `ecad-core::route`, and
  `sheet_view/route.rs` to move routing out of `board.rs`.

## Phase 4: the topological engine

- [ ] **Free-space map:** a constrained Delaunay triangulation of each
  layer, with pads, keep-outs and the board edge as obstacles, and via sites
  linking layers. It's updated incrementally as things move.
  *Keep-outs (`ecad_core::keepout`, Board `keepouts`, r20) are obstacles
  in it now: through the copper index as `Item::Keepout`, so the click
  router and Suggest see them too; via sites check them in `via_fits`.
  Still rebuilt rather than updated incrementally.*
- [x] **Routes as topology:** a route is a sequence of "passes this side of
  that" steps and layer changes. Copper is made from it by the rubber-band
  step: the shortest path in that class that keeps every clearance.
- [x] **Styles:** the rubber-band output can be any-angle with arcs, or
  snapped to 45°, chosen per board or per net class. Style becomes a finish,
  not something you draw by hand.
- [x] **Re-flow:** moving a part, or changing a rule, re-solves the
  geometry of the routes that touch it, keeping their topology. Pinned
  corners stay put.
- [x] Existing tracks are kept as pinned routes, so nothing already drawn
  changes until you let it.
- **Code:** `ecad-core::topo` (triangulation and search), `ecad-core::band`
  (rubber band and styles). Heavy on unit tests with small hand-built
  boards, plus a few larger benchmark boards.
- **Spike (done):** `topo` triangulates each layer's free space with
  `spade` (obstacles grown by their gap plus half the track and merged with
  `i_overlay`, so the centre line may go anywhere free), and A* searches
  free triangles across layers, with vias where one fits on every layer.
  `band` pulls each leg tight with the funnel algorithm, then redraws it at
  45° where that stays clear. The map is built once per route, not yet
  updated as things move; the search's cost is the distance between the
  middles of the sides crossed, so its corridor is near-shortest, not
  shortest. Connections ▸ New router ghosts it while routing.
- **Laying (P4 part 1, done):** Tab while routing and the Connections
  card's Route buttons lay the router's tracks, in each net class's style
  (45° or any angle), and keep a record of the obstacles each wraps, as
  `Board.routes`, beside the plain tracks. Re-flow in the core lays a
  route again by those obstacles; following parts live while dragging is
  part 2.
- **Re-flow (P4 part 2, done):** moving footprints (drag, nudge, turn or
  flip) lays the routes they carry again, by the obstacles each wraps, as
  ghosts on a background thread during a drag and for real when it ends.
  Still to do: re-flow when a rule changes, updating the free-space map
  as things move rather than building it per route, and arcs for the
  any-angle style.

## Phase 5: guided routing

The main way of working once Phase 4 is in.

- [x] **Sketch a path:** drag a rough stroke across several connections
  (or with some selected). The stroke picks which side of each obstacle
  they pass, and the engine lays them as a neat bundle along it, in pin
  order. Nothing is drawn corner by corner.
- [x] **Waypoints and nudges:** drag any route to make it pass a point, or
  over a part to the other side of it; the topology changes and the copper
  follows.
- [x] **Layer painting:** brush an area to say "this bundle goes on the
  bottom here", and the engine adds the vias.
- [x] **Suggestions:** for selected connections (or all), the engine shows
  ghost routes to accept with **Return**, accept one by one, or dismiss.
  When it can't route something it says why, with a fix to try ("3 tracks
  need 1.2 mm between U3 and J1; there's 0.8 mm. Move J1 1 mm right?").
- **Code:** `sheet_view/guide.rs` for strokes and ghosts; the engine does
  the rest.
- **Sketching (P5 part 2, done):** a stroke is a `topo::Guide`: the search
  costs each millimetre more the further it strays beyond the guide's
  slack (1.5× per mm, at most 25×), so the corridor passes each obstacle
  on the stroke's side, and the rubber band pulls it tight within that.
  `suggest::sketch` routes the connections the stroke crosses in order
  across it, each from its end nearer the stroke's start, round the ones
  before and with a little more slack each, so they lie side by side.
- **Nudges (P5 part 3, done):** dragging a laid route's track lays it
  again (`suggest::nudge`) guided by its own centre line bent out through
  the pointer, with 0.5 mm slack: it passes the obstacles on the side the
  bent line does, so a drag over a part takes it round the other side,
  and the new bends are recorded, so re-flow keeps the new way. A point
  in open board is pulled out again: waypoints are topological, not
  fixed corners. A grab within 1 mm of a corner moves that corner, so the
  bent line doesn't double back past what it was dragged over.
- **Layer painting (P5 part 4, done):** a brush (`topo::LayerPaint`, a
  path and a reach) makes each millimetre on any other layer inside it
  cost 30 times as much, so the search takes vias to be on the painted
  layer there. Guide and paint together are a `topo::Steer`; a steered
  step's cost is averaged along it, every 0.5 mm, so a long step across a
  small painted area still counts it. `suggest::paint_layer` lays each
  route through the area on another layer again, guided by its own
  centre line. The paint isn't saved: each route's record keeps its
  layers, so re-flow keeps them.

## Phase 6: routing that reaches back into the schematic

- [x] **Pin and part swaps:** pins marked swappable in the schematic (a
  resistor's two ends, an MCU's GPIOs, a connector's spare pins, gates in a
  package) can be swapped by the engine to untangle crossings. Each swap is
  offered as a suggestion, and accepting it updates the schematic live, as
  one undo.
  *`PartInfo.swaps` (sets of pin numbers; a plain two-pin R, C or L
  swaps anyway) and gates found from units with the same pin names
  (`ecad-core::swaps`). `suggest` tries each swap of pads nothing is on
  yet and keeps those leaving fewer ratsnest crossings, or as few and
  half a millimetre shorter; the Connections card lists them. `apply`
  renumbers the schematic's pins (a gate swap trades unit numbers too) and
  notes it in `Drawing.swapped`. Swaps are judged on the ratsnest, not by
  routing.*
- [x] **Placement nudges:** suggested small moves or rotations of parts
  that cut crossings or vias, shown as ghosts.
  *`ecad-core::nudges`: each part with nothing routed to it is tried
  turned (±90°, 180°) and moved 1 or 2 mm each of eight ways, kept on the
  board, clear of other parts' keep-outs on its face and of other nets'
  tracks and vias, and scored on the ratsnest (`connections::Score`,
  shared with swaps); each part's best that leaves fewer crossings, or as
  few and 1 mm shorter, is listed in the Connections card, shown as a
  ghost when picked. Vias aren't counted: they come with routing.*
- [x] **Candidates:** for a region or the whole board, the engine produces
  two or three distinct results (different layer use, different order) to
  compare side by side, scored on length, vias, and rule margins.
  *`suggest::candidates_each`: the connections Suggest would route
  (selected footprints' or all), laid shortest first, longest first and,
  on two or more layers, steered onto the bottom (a `LayerPaint` over the
  board, through `suggest_steered`); ways laying the same copper are
  dropped. Each is scored on routed count, length, vias and its least
  room beyond the gap to other nets. The Connections card's **Compare**
  lists them; one is shown at a time as Suggest's ghosts rather than side
  by side, and laid with Accept all.*

## Phase 7: copper pours that are always right

- [x] **Model:** a zone gets an outline (drawn like the board outline), and
  a net. Its priority follows from the net's kind (ground under power under
  signal), with an override.
- [x] **Always live:** pours refill as you work; there's no Refill button.
  The fill is the outline, minus other nets grown by their clearance, minus
  the edge margin, with thermal spokes to same-net pads and islands removed.
- [x] **Stitching and fencing vias** placed automatically for ground pours,
  as suggestions.
- [x] Gerber exports the fills; connectivity and Design Check count pours as
  copper.
- **Code:** `ecad-core::pour` with `i_overlay`.

## Phase 8: high-speed and finishing

- [x] **Differential pairs** from "pair with" in the schematic, routed and
  sketched as one, with their own gap rule.
  *Pairs are found from "pair with" and Design Check warns of a routed
  pair whose lengths differ by more than 0.5 mm (`ecad-core::lengths`).
  **Route pair** routes them as one (`suggest::pair`): the first track
  found and pulled tight as if wide enough for both, then laid at its own
  width, its partner kept along it. A pair's **Pair gap**
  (`NetProps.pair_gap`, either net's) is the gap between its two nets,
  over their clearances, for routing, spacing checks and pours
  (`NetLimits::gap_between`). **Sketch** routes a pair in its bundle as
  one the same way, the first steered by the stroke.*
- [x] **Length targets and matching** from the schematic properties, with
  tuning meanders added by the engine and shown as a progress bar per net.
  *Each net's routed length against its longest (`length`) and shortest
  (`min_length`), as a bar per net in the Connections card; a net past
  its longest is an error (`TooLong`), a routed net short of its
  shortest a warning (`TooShort`). Meanders (`tune.rs`): square bumps on
  the longest straight pieces, centred, clear of corners, either side,
  lower where tall ones won't fit. **Match lengths** brings a routed
  pair's shorter net up to the other; **Lengthen** brings a net up to its
  shortest, never past its longest.*
- [x] **Teardrops** at pads and vias, as a finish.
  *`ecad-core::teardrop`: a four-cornered wedge at each track end on a
  pad or via of its net, across most of the pad and out to the track's
  width a pad radius past its edge, left out where it would come too near
  other copper. Worked out from the copper when the board's `teardrops` is
  on: drawn, exported, kept clear of by pours; never saved as copper.*
- [x] **Blind and buried vias** on boards with four or more layers.
  *`Via.span`: the two layers it joins (none for through). It's on those
  layers only for connectivity, the copper index (so spacing and the
  router's map), pours, teardrops and Gerber copper, and drilled from a
  file per span. Set per via in its details (**From**, **To**); Design
  Check flags one that doesn't fit the board (`ViaSpan`). The router
  still places through vias.*
- [x] **Return paths:** warn when a high-speed track crosses a split in the
  plane beneath it.
  *`return_path`: tracks of High-speed and Clock nets and differential
  pairs, followed in 0.1 mm steps over the pours of other nets on the
  layers either side; moving from one piece of copper to another is a
  split, more than 3 mm off beside it is running off the edge. Design
  Check's `ReturnPath` warning, where it happens.*

## Phase 9: manufacturing feedback

- [x] **DFM checks** from the fab profile: acid traps, slivers, silkscreen on
  pads, copper too near the edge.
  *`ecad_core::dfm::problems`, in Design Check as warnings (rules
  AcidTrap, Sliver, SilkOnPad, NearEdge): track ends and bends meeting
  under 90° on a layer; pour pieces whose 2·area/perimeter is under the
  fab's narrowest track; footprint silk lines (placed as the Gerbers place
  them) over pads on their face, one problem per footprint and pad owner;
  tracks, pads and vias nearer the outline than `FabLimits::edge`. The
  references eCad draws on the silkscreen aren't checked; T-junctions
  (a track ending mid-way along another) aren't counted as acid traps.*
- [x] **Cost and lead-time hints** for the board as it stands (layer count,
  smallest via, board size), so the trade-off of adding a layer is visible
  while routing.
  *`ecad_core::cost`: `Features::of` (layers, outline size, smallest
  plated drill of vias and pads, finest track, blind/buried vias, copper
  weight), `estimate` (relative cost from layer factors ×0.9…×7 and more,
  area past 100 × 100 mm, drills under 0.3/0.2 mm, tracks under 0.127 mm,
  blind vias ×2, thick copper ×1.4; making days by layers plus extras),
  `Hints` (now, two layers more, two fewer). The board's Cost and lead
  time card and a line in the Connections card. A rough guide in the
  shape of prototype price lists, not a fab's actual prices.*

## Conventions challenged, in short

| Usual habit | eCad's approach |
| --- | --- |
| Tracks are drawn corner by corner | You guide, the engine draws (Phases 3–5) |
| Rules typed in a separate dialog | Set on the schematic, derived from physics (Phase 1) |
| Check the design at the end | Bad copper can't be placed; Check shows what's unfinished (Phase 3) |
| Moving a part breaks its tracks | Tracks re-flow, keeping their route (Phase 4) |
| 45° is how you draw | Style is a finish chosen per net class (Phase 4) |
| Autorouter is a separate batch tool | Same engine as hand routing, gives suggestions (Phase 5) |
| Ratsnest is a spider's web | Bundled flows, crossing count, congestion (Phase 2) |
| Pin swaps are a back-annotation chore | Suggested by the router, schematic updates live (Phase 6) |
| Press Refill to update pours | Pours are always right (Phase 7) |
| One result or nothing | Candidates to compare, and reasons when it fails (Phases 5–6) |

## Suggested order and testing

1. **Phases 1 → 2 → 3:** intent, connections and correct-by-construction
   click routing. Useful straight away, and everything later builds on the
   rules and the copper index.
2. **Phase 4:** the topological engine. The biggest piece of work, and the
   one that makes eCad different. Spike it first on a small board to prove
   the triangulation, search and rubber band before committing.
3. **Phases 5 and 7:** guided routing and live pours.
4. **Phases 6, 8 and 9** as boards need them.

Each phase lives in small core modules with unit tests on hand-built boards,
and the engine also gets a few benchmark boards (with route completion, via
count and length tracked over time). Each phase gets a progress-log entry
and an update to `using.md`.

Routing engines are pluggable: the router is a `RouteEngine` behind one
registry, and a new algorithm is a file under `engine/` plus one line in the
registry. See [`routing_engines_plan.md`](routing_engines_plan.md) (R).

**Open decisions:**

- Whether tracks store their net. The plan keeps working nets out from the
  copper, as now; the copper index keeps that fast.
- How routes are saved once they're topology: save both the topology and
  the last solved copper, so files open instantly and other tools (Gerber,
  KiCad export) see plain tracks.

## Sources

- Altium ActiveRoute: <https://www.altium.com/documentation/altium-designer/activeroute-pcb>
- Cadence Allegro flow planning and bundles: <https://www.ema-eda.com/how-to-page/how-to-plan-routing-on-a-pcb-with-allegro-x/>
- Siemens sketch routing: <https://blogs.sw.siemens.com/electronic-systems-design/?p=6112>
- TopoR: <https://en.wikipedia.org/wiki/TopoR>
- GridLess (Rust, topological, for KiCad): <https://forum.kicad.info/t/gridless-a-gridless-topor-style-autorouter-for-kicad-10/72497>
- KiCadRoutingTools (Rust A\* core): <https://github.com/atomic14/KiCadRoutingTools>
- Freerouting: <https://github.com/freerouting/freerouting>
- Quilter, DeepPCB and Flux compared: <https://www.quilter.ai/blog/the-2026-guide-to-autonomous-pcb-design-quilter-vs-deeppcb-vs-flux-ai>
- DeepPCB's own comparison: <https://deeppcb.ai/deeppcb-vs-quilter-open-source-routing-compared-2026/>
