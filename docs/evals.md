# Routing evals

How routing is measured: real KiCad boards imported, routed by each
router and judged, so a change to routing is kept or dropped on numbers
from many boards, not one. The code is `crates/ecad-eval` (binary
`ecad-eval`) and the importer in `ecad-core/src/kicad/board/`.

The step names used in module docs and the progress log come from the
plan this page replaced: **K1–K5** built the KiCad board import, **E1**
the runner, **E2** compare and the baseline, **E3** tuning (E3a the
settings struct, E3b the splits, E3c the search), **E1c** the runs on
EC2, **E4** the small cases with known answers. What each step did, and its numbers, is in the progress log in
[`rust-port-plan.md`](rust-port-plan.md).

## The boards

- **[punkfab/pcb-corpus](https://github.com/punkfab/pcb-corpus):** 235
  boards (178 two-layer, 57 four-layer), each as the designer routed it
  (`board.kicad_pcb`) and stripped (`unrouted.kicad_pcb`), with its rules
  (`board.kicad_pro`, `board.kicad_dru`). Split easy / medium / hard by
  connections (under 40, 40–149, 150+). 77 pass KiCad's DRC under their
  own rules. TraceMaker at 30 s connects 94.5% of connections and routes
  20% of boards clean (`baselines/tracemaker-30s.json`).
- **[PCBench](https://github.com/PCBench/PCBench)**, later: 164 KiCad 5
  boards with FreeRouting, PcbRouter and RL/MCTS results. The importer
  reads KiCad 5 already; point `ECAD_CORPUS` at it if its layout matches.

Clone the corpus outside the repo and set `ECAD_CORPUS`. Boards keep
their own licences (GPL-3.0, CERN-OHL-S, CC-BY-SA), so no board geometry
is ever committed: `evals/` is git-ignored, and `baseline.json` holds
numbers and names only. Corpus checks are ignored tests that skip without
`ECAD_CORPUS`, so `make check` never needs it.

## KiCad board import (K1–K5)

`kicad::board::import_board(text, name)` gives a `BoardImport`: the
drawing, its footprints by name, and `notes` for whatever didn't come in
exactly. KiCad 5 to 10. File ▸ Import ▸ KiCad Board… is the same import
in the app. No saved field was added.

- **Coordinates:** KiCad is y-down, eCad's board y-up: `(x, y)` →
  `(x, −y)`, then moved so the outline's lower left is the origin.
  Angles keep their sign. A footprint's things are at
  `at + R(θ) · local`. Pad and text angles in a board file are absolute:
  a pad's own angle is its `ψ − θ`.
- **Bottom footprints:** KiCad flips about the footprint's x axis; eCad's
  bottom placement mirrors x. So the library form is mirrored in y (y and
  angles negated, `back` swapped) and placed with `rotation = θ + 180°`.
- **One footprint per distinct pad set** (to 1 µm); a different one gets
  `R_0603~2`. Pads with no copper layer (paste windows) are dropped.
  Custom pads keep their own outline (`Pad::polygon`, `kicad/custom_pad.rs`),
  centred on KiCad's anchor; one in pieces is a pad per piece. Other shapes
  eCad lacks (trapezoid, chamfered) come in as their (round) rectangle.
- **Copper drawn in a footprint** (`fp_line`, `fp_poly`…, `kicad/artwork.rs`) is
  a pad of number 0 on no net for each piece, left out within 0.5 mm of the
  footprint's own pads: net ties and bridged jumpers are all within it. A
  logo with no pads is a part of its own.
- **Pad numbers:** kept when all are whole numbers ≥ 1; otherwise
  numbered in natural order with the KiCad name as the pin name.
- **Nets** keep KiCad's names. A pad's net is read directly in KiCad 10
  (no net table) or through the table before. Copper's net is worked out
  from what it touches, as everywhere in eCad; vias keep theirs.
- **The stand-in schematic:** a box part per footprint with pads, a short
  wire and net label per pin on a net, about 50 parts a page; the board
  on its own first page. `auto_place` off.
- **Copper:** outline from `Edge.Cuts` loops (the largest is the outline,
  loops inside are cut-outs), tracks, arcs as short lines, vias (blind
  ones keep their span), zones per layer, rule areas as keepouts. The
  file's fills come back as `BoardImport::fills` for the corpus check.
- **Rules (`add_rules`):** the project's minimums become the board's fab
  limits (`Fab::Custom`); `Default` gives track width and clearance;
  each other class becomes a `NetClass`, nets assigned by name, patterns
  (`*`, `?`) and lists, KiCad 8+ priorities honoured. KiCad 5 reads the
  same from the board file. `BoardImport::relaxed` lists the eCad rules
  whose KiCad check the project sets to warning or ignore.
- **Corpus checks** (`tests/kicad_corpus.rs`, ignored): every board
  imports, the designer's routing leaves nothing unrouted with KiCad's
  fills (235 of 235), and the 77 clean boards meet their own rules
  (`ALLOWED`, `DIFFERENCES` say what's excused and why).
  `ECAD_CORPUS_ONLY` and `ECAD_CORPUS_SKIP` pick boards.

## Running (E1)

```
ecad-eval run --name <name> [--routers r,…] [--boards part,…]
              [--split train|held-out|quick|core|all] [--steps N | --seconds S]
              [--jobs N] [--threads N] [--settings file.json]
              [--extra drawing.ecad] [--repeat 2] [--resume]
              [--pictures failed|all] [--keep] [--at-cpu <times> --cpu-of <run>]
```

Writes `evals/<name>/` (`ECAD_EVAL_DIR` moves it): `run.json` (commit,
dirty, corpus commit, routers, budget, jobs, threads, settings, machine),
`results.jsonl` (a line per board × router, written as each ends, so
`--resume` carries on), `notes/`, `svg/`.

- **One child process per board × router** (`ecad-eval one`), `--jobs` at
  once (default half the cores), each with `ECAD_THREADS` from
  `--threads` (default cores ÷ jobs), which Route's ways and PathFinder's
  searches run on, and Improve makes its tries ahead on; the copper and steps
  don't depend on it. CPU time does: with more than one, Improve's counts tries
  made ahead and dropped, so compare its CPU (and `--at-cpu`) at `--threads 1`. That gives each result its own peak
  memory and CPU time, a hard kill (`killed`), and survives a crash
  (`crashed`) or panic (`panicked`).
- **A board made ready:** import and rules (`import_failed` on error),
  eCad's own fill (timed), what's wanted (every connection, as Route with
  nothing selected), and the problems it starts with, which aren't held
  against the router.
- **Routers** (`routers.rs`), one call each: `route` (the Route button:
  `candidates_every`, Topological and Maze, best by `best_first`),
  `suggest-topo`, `suggest-maze`, `pathfinder`, and `improve`
  (`suggest::improve`: pins swapped and routes laid again, kept when the
  whole board scores better). A new engine or way is a new line there.
- **Maze with a demand map:** `maze-perfect` and `maze-hand`, each also
  `-others` and `-left` (`maps.rs`, D1 of
  [`demand_map_plan.md`](demand_map_plan.md)), run only when named.
- **`designed`** (N1 of [`neat_plan.md`](neat_plan.md)), run only when named:
  the board as its designer routed it, to set neatness beside.
- **From [`breeding_plan.md`](breeding_plan.md)**, run only when named:
  `improve-more` (Route, then Improve from its best way with four times the
  steps), `clear` (the same, also clearing room for what's open), `breed`
  (Route, then a population of its ways crossed and changed), `breed-none`
  (the same, never crossed), `thorough` (what the app's Route button does set to
  stop after Combine: Route, Improve if that leaves more than `breed.open` open, then breeding, five times `improve`'s steps in all; `breed.seed` in `--settings` picks the run of
  chance, and `variety` in the line says how unlike the boards ended) and `cross-trials` (Route, its ways then crossed in pairs; the trials are in
  the line's `crossing`).
- **Traces:** Improve and those that carry on from Route write the best
  board they had at each CPU time (`trace`). `compare … --at-cpu 2 --cpu-of
  <run>` reads both sides at twice the CPU `improve` took on each board in
  that run, for routers whose steps cost unlike amounts. `run … --at-cpu
  2.05 --cpu-of <run>` stops them there, a little past where they're read;
  stopped by the clock, a run doesn't repeat exactly.
- **Improve's steps:** a budget is only a most, and Route ends well under
  it on all but the largest boards. So `improve` is also held to the steps
  Route takes to finish that board (`route_steps`): what it gains comes
  from what it does, not from doing more. Some of Route's steps route
  nothing (a way skipped still counts), so look at the time ratio too.
  Corpus boards come with no swap sets, so there only the ends of plain
  resistors, capacitors and inductors, and matching gates, can swap;
  `--extra` a drawing with sets of its own to try pin swaps.
- **Budget:** `--steps` (default; about one connection routed per step,
  so runs compare across machines) or `--seconds` (only to set beside
  TraceMaker's 30 s, never to keep or drop a change). Stopped by its
  budget, a router keeps what it found (`stopped`). A `route` run stopped by
  its budget then has a tenth as many steps again for its last stage, the best
  ways laid again (`lay_best_again`), as the app's Route always gets to it.
  Fills aren't in the
  budget. A child is killed at its budget plus 5 minutes.
- **Judging:** lay the routes on a copy (Improve's board is taken as it
  left it, its pins swapped, and only its new copper measured), refill, count what's open, run
  Design Check for new problems only. The **gate** is what a fab or
  KiCad's DRC would fail (TooClose, copper near a hole in it, NarrowForFab, NearEdge, hole gap,
  via and keepout problems; the `GATE` list). Not in it: NarrowForNet,
  Unrouted (that's `open`), the stand-in schematic's rules, and the
  board's `relaxed` rules (counted apart). Then length, direct length,
  vias, bends, sharp bends, worst detour and a copper hash.
- **Determinism:** `--repeat 2` routes everything twice in separate
  processes and lists copper that differs; each difference is a leaked
  order to fix in `ecad-core` with a test.
- `--extra <drawing.ecad>` adds an eCad drawing (36Keys, say) as a board,
  its laid copper taken away.

## Scoring

**A board's verdict** for one router, first that applies: not `ok` →
**failed**; `gate > 0` → **breaks rules**; `open == 0` → **clean**; else
**open**, with routed / wanted.

**Quality** on a clean board: `q = length_mm + VIA_MM × vias`.

**Totals per router:** boards clean, breaking rules, open, failed;
connections routed of all; the same per split and stackup; route and
CPU time (median, 90th percentile, total) and the largest peak memory.

**Against a baseline**, on boards in both: the **open ratio** (geometric
mean of `(open_new + 1) / (open_base + 1)`), the **quality ratio**
(geometric mean of `q_new / q_base` on boards clean in both), and the
**time ratio** (CPU, boards taking 1 s or more).

**Better means, in this order:** fewer failed, fewer breaking rules, more
clean, a lower open ratio, a lower quality ratio. Time is a limit, not a
score: a time ratio over 1.25 is called out whatever else changed.

**Pads sharing a way into their pour** (`suggest::sharing`) are on each line
as `shared`. Quality doesn't count them, so a run with fewer can read a little
longer. `{"cost":{"shared_pour":0}}` in `--settings` routes without the charge.

**Neatness** (`ecad_core::neat`, N1 of [`neat_plan.md`](neat_plan.md)) is on
each line, with the free play its routes have, and `compare` gives its ratio
over boards with nothing open in either. Lower is neater. It isn't part of
better or worse. `run --keep` also writes each routed board to `boards/`; then
`ecad-eval neat <run>` measures them again without routing, and `--slide <n>`
writes them as run `<n>` with their free pieces slid at random, or
`--neaten <n>` laid more neatly. That tries a change to the neatening in a
minute on a run made with it off, and gives the boards the run would have.
`--bundle <n>` lays their routes again in bundles (N5), as the app's Neater
does; its settings are `bundle` in `--settings`. Only the neatness on its lines
is new: the length and bends are still the first run's.
To route without the neatening at the end of a run (N2), give `--settings` a
file with `{"neat":{"rounds":0}}`.

## Compare and the baseline (E2)

`ecad-eval compare <base> <new> [--router r [--base-router r]] [--md file]
[--fail-on-worse]`, each a run folder or `baseline.json`. `--base-router`
sets one router against another, in one run or two: `compare x x --router
improve --base-router route`. Totals and ratios with a one-line
verdict; then every board that got worse, in red, whatever the totals
did; then those that got better. Different budgets or settings refuse
(`--anyway`); different machines or thread counts hide the times.

`crates/ecad-eval/baseline.json` is a `core` run at the default steps
budget, written by `ecad-eval baseline <run>` and committed with the
routing change it measures.

### Measuring a routing change

1. While working: `run --split quick`, then `compare` against
   `baseline.json`.
2. Before keeping: the same on `--split core`; look at every worse
   board's picture and fix it or explain it in the progress log. A change
   that reaches far (an engine's search, a cost every route pays) also
   gets a `train` run on EC2 against a `train` run of the commit before.
3. Kept: `ecad-eval baseline` on the `core` run, committed with the
   change.

Prices and limits live in `ecad_core::tuning::Tuning`, read through
`tuning::current()`; a new one goes there with its default. Try a value
with `--settings` rather than editing the default.

## Beside Freerouting, judged by KiCad

```
ecad-eval run --name <run> --split core --routers route,thorough --keep --settings <no pin swaps>
scripts/kicad_judge.py freeroute --out <dir>
ecad-eval kicad <run> --out <dir>
scripts/kicad_judge.py judge --out <dir> [--joined]
```

- **`ecad-eval kicad`** puts the copper of a run's kept boards back in the
  corpus's own `unrouted.kicad_pcb` (`kicad::with_copper`), nothing else in it
  changed. Pins swapped are refused, so route with
  `{"improve":{"swaps":0},"breed":{"swaps":0.0}}`.
- **`scripts/kicad_judge.py`** (its doc says what it needs) routes with
  Freerouting by way of KiCad's Specctra export and session import, and judges
  every board, the designer's too, with KiCad's pours and DRC. What the unrouted
  board breaks already isn't counted. `--joined` counts a part's pads of one
  number as joined inside it, as eCad does, for every router.
- **2026-12-30**, `core`, Freerouting 2.6.0, KiCad 10.0.9, M3 Pro, 6 boards at once
  on a thread each; eCad at 1,000 steps, Freerouting at its defaults with 20
  minutes. The 51 boards all routed (Freerouting couldn't read KiCad's export of
  `trackball_634db4`), with `--joined`:

| | Nothing open | Clean | Open of 6,871 | Boards with a short or spacing fault | Vias | Median time | In all |
|---|---|---|---|---|---|---|---|
| Route | 17 | 9 | 406 | 9 | 5,281 | 4 s | 12 min |
| Thorough | 20 | 9 | 366 | 17 | 4,739 | 40 s | 68 min |
| Freerouting | 13 | 4 | 742 | 9 | 4,620 | 59 s | 289 min |
| Designer | 50 | 28 | 1 | 5 | 8,851 | | |

- **The table is from before copper drawn in footprints came in** (the same day), which
  changes three boards: Route then leaves 410 open and tracks no longer cross it.
- **Before eCad knew both hole rules and closed its hair-thin gaps** (the same day):
  Route 15 with nothing open, 5 clean, 381 open; Thorough 17, 5 and 359. Without
  `--joined`, then: nothing open on 11, 11 and 13 (Freerouting); open 594, 576 and 746 of 7,143.
- **eCad's judge is still kinder than KiCad's:** Route has 39 of the 52 boards clean by
  it. What it misses: pads and pieces of a pour KiCad has cut off; thermal spokes
  missing (24 boards; Freerouting 25); a
  copper polygon drawn on the board, which eCad takes as a pour (`minuet`).
- **Not told to either:** a board's custom rules. KiCad's export may leave
  others out for Freerouting (track widths, the board's edge), so some of its faults are the export's.
- **Vias with the board's least ring, and the gap to a plated hole** (later the same
  day; `core`, Route, 5,000 steps): `annular_width` 313 → 0 (and 42 by a hair → 0),
  `hole_clearance` 191 → 181, what's left being in Left for later.
  KiCad's open 272 → 276, eCad's 62 → 62: the 4 are ground pads KiCad's pour leaves
  cut off, on the two boards whose vias grew.
- **Pads' own clearances kept** (later still; the same run and judge): `hole_clearance`
  181 → 15 (`ghoul` 144 → 1, `ESP-Hiro` 21 → 0, `carrier` 1 → 0), `clearance` 214 → 185.
  KiCad's open 276 → 267, eCad's 62 → 58. The copper differs on 10 of the 52 boards.
- KiCad's DRC can count a few faults differently from one run to the next.

## Splits and tuning (E3)

`crates/ecad-eval/splits.json`, made by `ecad-eval split` and committed
before any tuning (`split --check` deals again and compares). Strata:
easy / medium / hard × two / four layers; within each, ids by lowest
FNV-1a hash.

| Split | Boards | For |
|---|---|---|
| `held-out` | 59 | the final test of a value kept on train; every look logged |
| `train` | 176 | judging a change that reaches far |
| `quick` | 27 (inside `core`) | runs while working |
| `core` | 52 | the baseline |

Changing the splits takes a progress-log entry saying why.

`ecad-eval tune --name <n> --router r --knob group.field=v1,v2,… [--grid]
[--split quick|train|held-out] [--train <n>]` runs the default and each
value (or each mix with `--grid`) under `evals/<n>/`, resumably, and
ranks them in `evals/<n>/tune.md` by Scoring's order.

1. Tune on `quick`; the best two or three go to `train`.
2. The one value kept on train is run once on `held-out`. Kept only if
   held-out is no worse (no more failed or breaking rules, no fewer
   clean, open and quality ratios at most 1) and its time ratio is under
   1.25.
3. Every held-out look is appended to `crates/ecad-eval/tuning.md`
   (numbered; "kept" filled in by hand). After ten looks, ask whether to
   draw a fresh held-out (PCBench's boards, say).
4. Kept: the value becomes `Tuning::default()`'s, for every router that
   reads it (each gets its train run first), and the baseline is run and
   committed again.

One knob at a time keeps each change explainable; a search over many at
once waits until it's known which knobs matter.

## Small cases with known answers (E4)

The corpus says a change is worse; the cases say at what. Each is a board
of a few nets with its answer: how few connections must stay open, how few
vias it takes, why, and a **witness**, copper that shows it, judged by the
same judge as a router's. They need no corpus and take about 10 seconds.

```
ecad-eval cases [--name n] [--only part,…] [--held-out] [--list]
                [--routers r,…] [--steps N | --seconds S] [--jobs N]
                [--pictures failed|all] [--settings file.json]
```

It writes `evals/<name>/` (`cases` by default, written over each time) as
`run` does, so `compare` sets two runs side by side, and the tables as
`cases.md`. `--pictures all` draws the witnesses too. Times are only worth
comparing with `--jobs 1`.

- **A grade**, first that applies: failed (panicked), broke (a rule), missed
  (more open than need be), right. `×1.05` is the median length, with vias
  weighed as in Scoring, against the witness's, on boards routed whole;
  under 1 is shorter. **Beyond** means a router did better than the case
  says is possible: the case is wrong.
- **Drawn cases** (`crates/ecad-eval/cases/<family>.txt`; how they're
  written is in `src/cases/text.rs`): `gap` (clearance), `order` (the
  shortest net first shuts another in), `crossing` (vias), `edge` (boards
  that aren't rectangles, and tracks along the edge), `impossible` (leave
  it open, break nothing). All have one set of rules, so a track needs an
  opening of 0.65 mm exactly.
- **Planted boards** (`src/cases/planted.rs`): copper laid at random, pads
  put at its ends, the copper taken away. 5, 10, 20 and 40 nets; `dense` on
  two layers, `flat` on one, `packed` on one and fuller. Their witness only
  shows the board routes: it winds, so expect to be well under ×1.
- **Seeds:** 1–3 while working; `--held-out` is 101–103, for a last look.
- **`make check`** routes the drawn cases with every router and fails on
  one that does worse than `cases/known.txt`, the list of failures known.
  Take a line out when a change puts it right.

The corpus still decides what's kept: a change that helps only the cases
is tuned to toys.

Next: gaps swept from too narrow to wide and each case turned, mirrored and
its nets reordered; more families (cycles, room for one via, escapes,
nets of three pads and more); cases joined on one board; real patterns
(fan-out, connector to connector, a key matrix, a small BGA); a shrinker
that takes parts off a failing corpus board while it still fails (redrawn
by hand to be committed: no corpus geometry is); published switchboxes.

## On EC2 (E1c)

`scripts/aws/eval_ec2.sh` (or `make eval-ec2 NAME= ARGS= HOURS= TYPE=
RESUME=1 YES=1`) runs `ecad-eval run` on one spot box and pulls the
results into `evals/<name>/` every 5 minutes. It prints the type, zone,
price and cost for `--hours` and asks before launching.

- **Where:** Melbourne (`ap-southeast-4`) first, Sydney
  (`ap-southeast-2`) as the other lane; each has a 128-vCPU spot quota,
  so a comparison's two runs go one per region at once, same `TYPE`, with
  the before-run from a `git worktree` of the earlier commit.
- **What:** `c8g.24xlarge` (Graviton4, 96 vCPUs, about $0.55 an hour
  spot), Ubuntu arm64, only `ecad-eval` built (no GPUI). Jobs default to
  every core on the box. A `core` run at 64 jobs is at most about 100
  minutes and a dollar or two.
- **Never left running:** a deadman (`--hours` plus one) shuts the box
  down if the laptop goes; on exit, Ctrl-C or failure the script pulls,
  terminates, cancels the spot request, deletes an ephemeral key and
  defers the security group (`make eval-ec2-sweep` deletes those left).
- **Spot taken back:** `--resume --name <name>` launches again with the
  pulled lines and runs `ecad-eval run --resume`. A last line cut short,
  by the box going or a pull part way through a write, is routed again.
- **Several runs on one box:** `--script <file>` runs that script there
  instead, for runs that need another's CPU times first
  (`breeding_g4.sh`). Its runs' names start with `--name`; `--resume`
  works if the script passes it on. `ecad-eval` writes to the `evals/`
  beside the source it was built from, and only `~/ecad/evals` is brought
  home: a script that builds other versions elsewhere links their `evals`
  to it. Give all the versions' boards to one queue, not a queue each, or
  most cores stand idle behind one slow board. Try a script on one board first.
- **Compare like with like:** a Graviton core is slower than the
  laptop's and Linux's `libm` can move copper in the last bit, so compare
  EC2 runs with EC2 runs of the same type. A steps budget compares across
  machines, but not every copper hash does.

## Left for later

- **KiCad's last 15 `hole_clearance` faults** on `core` are custom rules, vias on
  net ties' drawn copper and one odd pad's hole (`BLDCM-MCU`).
- **A bare hole's pad wider than its hole:** KiCad measures the pad's own clearance from
  the pad's edge, eCad from the hole's (3 `clearance` faults on `ghoul`, by `OLED1`).
- **Design Check doesn't measure rings:** new vias have the board's least, but one
  narrower that's drawn, or came with the board, isn't called out.
- **eCad's judge brought into line with KiCad's DRC**: see Beside Freerouting.
  The 22 boards with custom rules are judged without them, and flagged (`custom_rules`).
- **PCBench** as more boards and more baselines.
- **eCad's fill against KiCad's**, starting with the boards slow to fill
  (one with 1,231 pours took 12 minutes).
- **Placement:** move parts, then route and judge the same way.
- **The importer:** plain `.kicad_dru` rules, via sizes and diff-pair sizes per class,
  regular-expression class patterns, `PadSite::rotation` for off-quarter pads on the bottom.
- **A spade panic** ("Failed to locate position") while the map is built,
  seen on `transistorfet__computie__k30-SBC` and
  `flypie__Ace-2019__acez180` with `topo.via_cost=2.0`, and with the usual
  settings on `kit-dev-coldfire-xilinx_5213`, part way through improving it
  (`clear`). Improve in the app could meet it too.
- **`baseline.json`** is from before PathFinder's ways shared vias; write it
  again from the next full run of `core`.
