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
[`progress-log-2026-12-19.md`](progress-log-2026-12-19.md).

### 2026-12-20 — E1b: the eval's children, budgets, pictures and repeats

- `ecad-eval run` now routes in children (`pool::run`), `--jobs` at once (default half the cores): each `ecad-eval one --child` prints `stage <name>` lines and its result line; the parent kills one at `--limit`, or its seconds budget (20 minutes for steps) plus 5 minutes' grace (`killed`, with the stage), writes `crashed` with the exit status and stderr tail for one that dies without a line, and holds each child's stdin so they stop when `run` does. `peak_mb` is `ru_maxrss` in MiB. `--seconds` (wall time) is the other budget (`result::Budget` holds one or the other). `picture::draw` makes `svg/<board>.<router>.svg` (`--pictures failed|all`): open connections as red lines, gate problems as red rings. `--resume` keeps every line written; `--repeat N` writes `results.<k>.jsonl` per pass and `repeat.txt` (copper differences apart from status ones), with a copper hash per way (`Way.copper`); `--extra` takes `.ecad` drawings (`board::Ready::from_ecad`, copper stripped). Biggest boards first.
- A leak fixed in `ecad-core`: `BoardCopper::unrouted_of` took nets from a `HashMap` into one union-find, so where copper shorts two nets one net's ratsnest hid the other's connections, differently each run; now net by net, in order, each from its own groups.
- Done without a full corpus run (it takes days at 10 jobs); E2 does it. Repeats after the fix: 98 pairs on the biggest boards at 600 steps, 20 small at 5,000, and a 36Keys scratch copy on every router: no copper differs. The biggest 30 boards at 600 steps, clean / breaking rules / open / killed: `route` 2/3/18/6, `suggest-topo` 3/3/18/5, `suggest-maze` 3/3/18/5, `pathfinder` 1/1/25/3; routed 3,891, 5,098, 5,327 and 537 connections; peak 540, 229, 190 and 592 MiB. Slowest fills 175 s (sizif128, and as long to refill) and 150 s (Junco). Details, and the boards always killed, in `routing_evals_plan.md` under E1b. No saved field.
- Tests: `board_copper::a_short_doesnt_hide_another_nets_connection`; in `crates/ecad-eval/src/tests.rs`, `a_router_stops_at_its_seconds`, `a_picture_draws_what_is_open`, `a_repeat_lists_what_differs`, `flags_take_switches_and_one_budget`. Kill, crash (SIGABRT), resume and no-orphans tried by hand; K2/K3 pass on all 235 boards.

### 2026-12-20 — E1c: the routing eval on EC2 spot

- `scripts/aws/eval_ec2.sh` (with `make eval-ec2 NAME= ARGS= HOURS= TYPE= RESUME=1 YES=1` and `make eval-ec2-sweep`): rents one spot box, Melbourne first then Sydney (`c8g.24xlarge` by default, 96 vCPUs, the biggest Graviton under the 128-vCPU spot quota), uploads the working tree, runs `setup/eval.sh` (packages, rustup, the corpus at the laptop's corpus commit, `cargo build --release -p ecad-eval`), starts `ecad-eval run` under nohup with `--jobs $(nproc)` unless asked otherwise, pulls `evals/<name>/` home every 5 minutes, and on every exit pulls once more and terminates; a deadman of `--hours` + 1 kills the box if the laptop goes. `--resume` carries a run on after spot takes the box. `lib/` is sarm's (region, pricing, key pair, security group, launch loop, upload), renamed.
- `ecad-eval`'s `run.json` takes `ECAD_EVAL_COMMIT`, `ECAD_EVAL_DIRTY` and `ECAD_EVAL_MACHINE` (a tree with no `.git`; Graviton's `/proc/cpuinfo` has no model name), then `lscpu`.
- `make help` lists targets with digits in their names.
- Tried on EC2: 5 small boards on `c8g.4xlarge`, every copper hash the same as the laptop's; 30 small with `--repeat 2`, no differences; Ctrl-C mid-run (found the start's ssh never returning, and the watchdog's sleep left behind: fixed); 120 small × 4 routers on `c8g.24xlarge` at 96 jobs in 252 s. Nothing left running after. Details in `routing_evals_plan.md` under E1c. No saved field.

### 2026-12-20 — E1c test 2, and the box sized to the jobs

- E1c's test 2 on `c8g.24xlarge`: E1b's biggest boards (32, `--boards` matching parts of ids) at 600 steps, `--repeat 2`, 64 jobs, 256 lines. The box was terminated from outside at 214 lines; `make eval-ec2 ... RESUME=1` ran only the 42 left. No copper or status differs between passes, every copper hash matches the laptop's 117 pairs, and the kills per router are the same; a job's route time is 1.19x the M3 Pro's. About $3. Details in `routing_evals_plan.md` under E1c.
- `scripts/aws/eval_ec2.sh` picks the instance type when `--type` isn't given (`pick_type`): the smallest c8g with a vCPU per job at once (16 to 96 vCPUs), the jobs being `--jobs` capped at what's left to run. No saved field.

### 2026-12-20 — Eval runs in the repo, git-ignored

- `ecad-eval run` writes `evals/<name>/` at the repo's root (`main::evals_dir`; `ECAD_EVAL_DIR` moves it), not cargo's `target/eval/`, which `~/.cargo/config.toml`'s `target-dir` had put in `~/Code/.target_dir`. `/evals/` is in `.gitignore`: the pictures are the corpus boards' geometry, under their licences. `eval_ec2.sh` pulls into the same folder. Earlier runs moved there. No saved field.

### 2026-12-20 — E1c test 3 cut to `core`, 52 boards

- Plan only (`routing_evals_plan.md`, E1c test 3, E2, E3b): the first baseline run is `core`, not all 235 boards. `core` is 10 boards per stratum (easy / medium / hard × two / four layers; both of easy four-layer), the next by FNV-1a 64 of the id after the quarter E3b's held-out will take, so 52 boards, 21% of the connections, `quick` inside it and held-out never seen. About 5 hours and $5 at most on EC2, against most of a day and $17. `baseline.json` will be a `core` run; `train` runs confirm far-reaching changes. Test 3's session writes `crates/ecad-eval/core.txt` and first makes `--boards` take a whole id as that board only (three of `core`'s names match a second board). No code or saved field.

### 2026-12-20 — E1c test 3 on one box at 64 jobs; regions as two lanes

- Plan only (`routing_evals_plan.md`, E1c and E2): the `core` baseline runs on one Melbourne `c8g.24xlarge` with `--jobs 64` and `TYPE` given (`pick_type` would pick a 64-vCPU box for 64 jobs). No child passes 25 minutes, so it is four rounds, at most about 100 minutes, not the 5 hours first written. 64 and not 96 because the kill is wall time and big boards' children use more than a core. Sydney has its own 128-vCPU spot quota, so a comparison's two runs (before and after a change) go one per region at once, each whole; one run isn't split across boxes. No code or saved field.

### 2026-12-20 — `core` list; `--boards` takes a whole id as one board

- `crates/ecad-eval/core.txt`: the 52 ids of `core` (`routing_evals_plan.md`, E3b), one a line, made from the corpus manifest by the plan's rule (six strata, FNV-1a 64 order, skip the held-out quarter, take 10). `ecad-eval run --boards` now names a board alone when an entry is its whole id (`picked` in `main.rs`); other entries still match every id holding them. Before, three of `core`'s names (`fanpico`, `minuet`, `sizif128`) each took a second board; now `--boards $(paste -sd, crates/ecad-eval/core.txt)` gives exactly 52, which `eval_ec2.sh`'s `pick_type` count already assumed. Test `a_whole_id_in_boards_names_that_board_alone`. No saved field.

### 2026-12-20 — E1c test 3: the `core` run on EC2

- `make eval-ec2 NAME=core TYPE=c8g.24xlarge HOURS=3 ARGS='--boards <core.txt> --jobs 64 --pictures failed'` in Melbourne at b96e958: 52 boards × 4 routers at 5,000 steps, 208 lines. The eval took 26 minutes, the box 29, about $0.25 of spot; no interruption, nothing left running. Clean / breaking rules / open / killed: `route` 6 / 10 / 29 / 7 (4,147 connections routed, peak 336 MiB); `suggest-topo` 5 / 8 / 37 / 2 (5,225, 261 MiB); `suggest-maze` 7 / 9 / 34 / 2 (5,401, 261 MiB); `pathfinder` 6 / 26 / 18 / 2 (5,596, 852 MiB). On the 45 boards all four finished, `route` routes 86.5%, `pathfinder` 84.9%, `suggest-maze` 83.7%, `suggest-topo` 82.1%. 13 kills, all at the 1,500 s limit in routing: one medium board (`Mitayi-Pico-RP2040-r0.4`, 126 connections) and `sizif128` for every router, five hard boards for `route` alone; no easy board, and the hard ones are not all killed. Details and the odd medium board in `routing_evals_plan.md` under E1c. No code or saved field.

### 2026-12-20 — Routing runs work the board out once per route put

- A profile of `GuitarPedalSTM32` (samply, `ecad-eval one`) showed about 6% of `suggest-topo`'s time in the route search and half in `suggest::joined`, which filled the pours and built the whole `BoardCopper` (and its `Netlist`) afresh for every connection; `pour_link::through_pour` built the same copper again. `Pours` now keeps the board's copper beside its fills (`Pours::with_copper`), cleared with them by `Pours::put`, and the schematic's `Netlist` for the whole run, since routes put don't change it. `joined`, `pour_way` and `reroute::pour_pad` take the copper from it. `BoardCopper::with_netlist` and `pour::fill_board_with` take a netlist already made; `with_fills` and `fill_board` are unchanged for other callers. The copper laid is the same: old against new on six corpus boards × four routers gave the same `copper` hash and `open` in all 24; CPU 1,040 s → 854 s (1.22×, from 1.1× to 1.8× a run). What's left per route put is the refill and one copper build; the topological map's rebuild is next. No saved field. Existing tests (`pour_link`, `suggest_trial`, `negotiate`, `engine_choice`) cover it.

### 2026-12-20 — A refill fills only the pours a route comes near

- `pour::fill::fill_zone` took every other net's pad, track, via and teardrop on its layer from its area, so its boolean overlay grew with the whole board. It now keeps only the contours whose box meets the area's box (`bounds`, `meets`); the rest can't reach it. Its inputs (area, what it keeps clear of, spokes, anchors) are gathered first (`Inputs`) and filled by `fill_from`; `FillMemo` keeps each pour's last inputs and fill, and a pour whose inputs are the same as last time keeps its fill. `Pours` holds a `FillMemo` for the whole run and passes it to `fill_board_with` (now with a `memo` argument; `fill_board` and `fill_zones` pass none). Old against new on the same six boards × four routers: the same `copper` hash and `open` in all 24; CPU 989 s → 625 s against the code before the last entry (1.58×, from 1.2× to 2.8× a run). Where a ground pour covers the board most routes still refill it; the topological map's rebuild (a third of what's left on `GuitarPedalSTM32`) is next. No saved field. Existing pour tests (`pour::tests`, `pour::stitch`, `pour_link`, `keepouts`) cover the fills.

### 2026-12-20 — Maps made from the same copper share their free space

- Routing a connection made a `topo::Map` across (`engine::stage::Ready::new`) and, on a net with a pour, one at each end (`pour_link::End::reaches`); each built every layer's `FreeSpace` (the board less other nets' copper, an overlay and a constrained Delaunay triangulation) afresh. They are mostly the same: a route's own net is left out of each, so the two ends and the route across see the same obstacles. `FreeSpace::new` now gathers what it's made from (`SpaceKey`: the layer, the board's outline, the edge strips and obstacles) and takes the space from the router's `SpaceMemo`, the last eight worked out, when one was made from exactly the same; `FreeSpace::build` works out the rest. A `Router` holds the memo, shared by its clones (`Router::spaces`). Old against new on the same six boards × four routers: the same `copper` hash and `open` in all 24; CPU 986 s → 495 s against the code before these three entries (1.99×, from 1.5× to 3.9× a run). On `GuitarPedalSTM32` what's left is refilling (a third), the pour joins in `BoardCopper` (`touching`, `piece_contains`, a fifth) and maps (a fifth). No saved field. Existing tests (`topo::tests`, `band::tests`, `laid::tests`, `suggest_trial`, `engine_choice`) cover the maps.

### 2026-12-20 — Asking of a pour's piece looks only near the question

- `pour::piece_contains` copied the whole piece into new vectors before each even-odd test; it now tests the points as they are (`pour::ring_holds`, the same arithmetic as `outlines::shape_contains`). `BoardCopper::touching` asked every contour and every edge of a piece about each pad, track and via near it, and a ground pour's piece covers the board with a hole for every pad. It now files the piece once (`FiledPiece`): each contour's box, grown by `RING_SLACK` (1 nm, far more than the test's rounding, so a point outside is outside the contour), and its edges by the 1 mm squares they cover (`EDGE_CELL`); only contours whose box holds a point, and edges in the squares a piece of copper covers, are asked. The answers are the same. Old against new on the same six boards × four routers: the same `copper` hash and `open` in all 24; CPU 980 s → 452 s against the code before these four entries (2.17×). No saved field. Existing tests (`pour_link`, `pour::tests`, `checks::tests`, `kicad_board`) cover the pour joins.

### 2026-12-20 — PathFinder's searches run on every core, its ways unchanged

- `engine::negotiate::negotiate` searched each lane in turn. Round 1's searches are now all made at once (`in_parallel`, a thread per core taking the next search as it finishes one) and taken in turn: present and history are 0 then, so every step costs 1 whatever is marked and no search depends on another. A later round first searches each fighting lane at once with the others, on the crowd as the round found it less the lane's own net's marks (`Own`, which `Price` takes off; `lift` always takes them off for its search); then, in turn, keeps that search unless a way of another net moved earlier in the round has a mark in its window (`Area::meets`), and searches again if one did. So the ways are those of one search at a time. `Job::style_of` is now `Sync` (and the closures given to `route_with` and `route_along`), so a job can be shared by threads. On the six boards PathFinder alone, one run at a time: the same `copper` hash in all six; wall time 39.2 s → 32.3 s (1.21×), CPU 43.7 s → 61.9 s (searches made again are spent twice). The eval measures CPU and runs many boards at once, so there this costs more than it saves; it helps one routing run in the app. No saved field. `tests/negotiate.rs` passes as before.

### 2026-12-20 — E2: compare two eval runs, and `baseline.json`

- `ecad-eval compare <base> <new> [--router r] [--md file] [--fail-on-worse] [--anyway] [--corpus dir]` (`compare.rs`): each side is a run under `evals/`, a run folder, or a `baseline.json`. Per router, on the boards in both: a one-line verdict (better or worse by the first that differs of fewer breaking rules, more clean, open ratio, quality ratio), the totals base and new (clean, breaking rules, open, failed, routed, CPU median / p90 / total, peak MiB) for all boards and a row per corpus split and stackup (`splits.json`, `groups.json`, with `--corpus` or `ECAD_CORPUS`), the three ratios, then each board worse (red on a terminal) and better (green), with both lines' numbers and the picture, the count the same, and boards in one run only. A time ratio over 1.25 is said first. Different budgets or settings refuse unless `--anyway`; a different machine or job count leaves the times out. `--fail-on-worse` exits 1 when a board's verdict dropped.
- `score.rs`: `Verdict` (failed, breaks rules, open, clean), `quality` (length + `VIA_MM` per via, clean boards only), `Totals`, `Ratios` (geometric means of `(open+1)` ratios, quality ratios on boards clean in both, CPU ratios on boards of 1 s or more), `Change` (a board's reasons worse or better: verdict, open, a gate rule that rose, quality past 1.02, CPU over 1.5× and 2 s more) and `run_verdict`.
- `ecad-eval baseline <run> [--out file]` writes `crates/ecad-eval/baseline.json`: the run's header (the corpus path left out) and a line per board × router with the verdict and what compare needs, no geometry, sorted, one line each so it diffs per board. A seconds budget refuses.
- Checked on test 3's run: `compare core core` is all the same, with totals matching its table, and the corpus rows give 12 / 20 / 20 boards. Against test 2's 600-step run it refuses for the budgets and, with `--anyway`, lists `byrantech__laptop__keyboard` worse (open 31 → 35). Tests in `tests.rs`: `a_verdict_is_the_first_that_applies`, `ratios_are_geometric_means_with_one_added_to_open`, `a_run_against_itself_is_the_same`, `different_budgets_refuse_unless_asked`, `a_worse_board_is_listed_when_the_totals_are_better`, `a_baseline_reads_back_as_the_lines_compare_needs`. No saved field.

### 2026-12-20 — `baseline.json` from a `core` run after the speedups

- `make eval-ec2 NAME=core2` as test 3 (52 `core` boards × 4 routers, 5,000 steps, 64 jobs on a Melbourne `c8g.24xlarge`) at 8792d4e: 208 lines, 28 minutes of the box, about $0.25; terminated, spot request cancelled, its security group queued for the next sweep. Against test 3 (`compare core core2`): the same copper hash on all 195 lines finished in both, CPU time ratio 0.49 (`route`), 0.29 (`suggest-topo`), 0.41 (`suggest-maze`), 0.47 (`pathfinder`). Kills 13 → 5 (`sizif128` for every router, `ghoul` for `route`); `Mitayi-Pico-RP2040-r0.4` now finishes for all four. Clean / breaking rules / open / failed: `route` 6 / 11 / 33 / 2 (5,378 of 6,272 routed); `suggest-topo` 5 / 8 / 38 / 1 (5,296 of 6,643); `suggest-maze` 7 / 9 / 35 / 1 (5,484); `pathfinder` 6 / 27 / 18 / 1 (5,691). PathFinder's peak memory went from 852 to 4,066 MiB on `Z280-SBC`, and 2 to 5 times on its other big boards: its searches now run a thread per core, each with its own state.
- `run_verdict` now decides first on fewer boards failed: a board killed before that finishes breaking a rule was called worse ("1 more breaking rules"). Test `a_board_that_finishes_where_it_was_killed_is_better`. `ecad-eval baseline core2` wrote `crates/ecad-eval/baseline.json` (208 lines, no geometry, no machine paths); compared with `core2` it is all the same. No saved field.

### 2026-12-20 — PathFinder's threads are capped under the eval

- Since PathFinder's searches went on every core, the `core2` run (64 children at once on a 96-core c8g.24xlarge) showed its peak memory 2–5× what it was on big boards: `Z280-SBC` 852 → 4,066 MiB, `kit-dev-coldfire` 511 → 2,343, `zx-multisound` 669 → 2,189. Each child spawned 96 threads and each thread holds a search's state for its lane's window (about 65 MiB a thread on `Z280-SBC`, from 1, 3 and 12 threads on an M3 Pro); and a later round built every fighting lane's `Own` (its net's marks on its window, a byte per window state) before searching any, so all of them were held at once.
- `in_parallel` now runs on `engine::threads()`: `ECAD_THREADS` if set to a count, else a thread per core, so the app is unchanged. `ecad-eval run --threads N` sets it for each child, by default the cores over `--jobs` (at least 1: 1 on the EC2 box at 64 jobs), and `run.json` keeps it (`threads`; 0 in runs before, every core each). `compare` names each side's threads and leaves the times out when they differ. A round's `Own` is now made by the thread that searches its lane and dropped after (about 190 MiB less on `Z280-SBC` at 12 threads).
- Six corpus boards, PathFinder, 5,000 steps, 4 jobs × 3 threads on the M3 Pro, against `core2`: the same `copper` hash on all six; peak `Z280-SBC` 4,066 → 1,190 MiB, `kit-dev-coldfire` 2,343 → 910, `zx-multisound` 2,190 → 805, `laptop__keyboard` 1,947 → 481, `fanpico` 1,419 → 420, `ErgoSNM_right` 1,367 → 424. `Z280-SBC` alone at 1 thread: 939 MiB, the same copper. `core2`'s CPU and peak numbers (and `baseline.json`) are from every core each, so a `core` run at this commit would refresh them. No saved field in a drawing. Test: `different_thread_counts_leave_the_times_out`.

### 2026-12-20 — `baseline.json` again, with PathFinder on one thread a child

- `make eval-ec2 NAME=core3` as `core2` at 0c84482 (after the thread cap): `run.json` says 1 thread a child (96 cores, 64 jobs). 208 lines, 28 minutes of the box, about $0.25; terminated, its spot request cancelled. `compare core2 core3 --anyway` is all the same for every router: the same `copper` hash on all 203 lines finished in both, the same kills (`sizif128` for every router, `ghoul` for `route`). Peak memory: `pathfinder` 4,066 → 868 MiB, `route` 1,414 → 358 MiB (its Candidates run PathFinder too); the suggests unchanged at 260. CPU summed over finished lines about the same (`pathfinder` 2,350 → 2,270 s). `ecad-eval baseline core3` rewrote `crates/ecad-eval/baseline.json`. No code or saved field.

### 2026-12-20 — E3a: routing's prices and limits in one `Tuning`

- `ecad-core/src/tuning.rs`: `Tuning`, in groups `maze`, `negotiate`, `topo`, `rip_up`, `cost`, `best`, `push`, a field each for the 31 constants the plan names, plus `maze.margin` (was `MAZE_MARGIN`) and `best.mcts_reach` (Tree search's reach, which was `RIP_REACH`). The constants are gone; code reads `tuning::current()` (a process-wide `OnceLock`, the default unless `tuning::set` came first). The maze's search, the topological search, PathFinder's rounds and `Figures::cost` read it once per call. The `//!` lists the other constants in the routing folders and why each stayed one. `Tuning::from_json` reads a settings file naming only what it changes (unknown names refuse); `Tuning::changes` is what one changes from the default, as compact JSON. Never in a drawing.
- `ecad-eval one` and `run` take `--settings file.json`: `run` reads it first (a bad file stops the run), writes its changes as `run.json`'s `settings`, and gives the file to each child, which sets it before routing. `compare` refuses runs with different settings unless `--anyway`. `score::quality` takes the via's price from `tuning`.
- Checked on the laptop: 24 `core` boards × 4 routers, before (1c31214) and after, the same copper, every way's copper, open, gate, steps and vias on all 96 lines. With `{"topo": {"via_cost": 10.0}}`, `suggest-topo` on six of them: 3 worse, recorded and refused by `compare` as planned. Two `route` lines differ from `core3` (EC2) both before and after E3a, at any thread count: the laptop and Graviton break a tie between two ways differently (see the plan's E3a). Tests: `tuning::tests::the_default_is_the_old_constants` (field by field), `a_settings_file_changes_only_what_it_names`. No saved field.

### 2026-12-20 — E3b: the splits, committed before any tuning

- `crates/ecad-eval/src/split.rs`: `Splits` (`held-out`, `train`, `quick`, `core`, each sorted, and the corpus commit), `Splits::deal` (six strata of easy / medium / hard × two / four layers, each by FNV-1a 64 of the id: the first quarter to the nearest, a half down, is held-out, the rest train, the next 10 core and 5 quick), `strata` (from the corpus's `splits.json` and `groups.json`; a board in no stratum or two refuses) and `committed` (the file, carried in the binary).
- `ecad-eval split [--out file] [--check]` wrote `crates/ecad-eval/splits.json` from the corpus at 1e999b4: held-out 59, train 176, quick 27, core 52. `--check` deals again and fails on a difference. `run --split <name>` runs one split (`all`, every board), `--boards` picking within it. `core` is exactly `core.txt`'s 52, so `core.txt` is gone; `eval_ec2.sh` counts `--split`'s boards to size the box. Changing `splits.json` from now takes a progress-log entry saying why.
- Tests: `the_split_rule_takes_a_quarter_of_each_stratum_by_hash`, `the_committed_splits_nest_and_core_is_the_baselines_boards` (with `ECAD_CORPUS`, deals the corpus again). Checked: `split --check` passes, and `run --split quick` with `--boards` routed only the quick board named. No saved field.

### 2026-12-20 — E3c: `ecad-eval tune`

- `crates/ecad-eval/src/tune.rs`: `Knob` (`group.field=v1,v2,…`), `trials` (the default, then each value alone, or every mix with `--grid`; each checked by `Tuning::from_json` before anything runs), `Row` (a trial's totals and ratios against the default's run, one router, on the boards in both), `rank` (Scoring's order: fewer failed, fewer breaking rules, more clean, open ratio, quality ratio), `table`, `held_out_fails` (the plan's held-out test, with no more failed added), `looks` and `look_entry` for `crates/ecad-eval/tuning.md`.
- `ecad-eval tune --name <n> --router r --knob … [--grid] [--split quick|train|held-out] [--train <n>]` runs each trial as a resumed `run` under `evals/<n>/<label>` with its settings file, and writes the ranked table to `evals/<n>/tune.md`. On held-out it takes one value and appends a numbered look to `tuning.md`. `--knob` may be given more than once (`Flags` keeps repeated `--knob`s a line each).
- Checked on seven small `quick` boards with `suggest-topo` and `topo.via_cost=1.5,6.0`: three runs, the table, a rerun that resumes with nothing to run, and refusals for two values on held-out and for a misspelt field. Tests: `a_knob_takes_values_and_refuses_what_tuning_has_not`, `knobs_may_be_given_twice`, `a_tune_ranks_by_scorings_order_and_held_out_wants_no_worse`. No saved field.

### 2026-12-20 — E3c: the first search, PathFinder's present price, dropped

- `ecad-eval tune` on `pathfinder`, at 5aea9ca, on the laptop (M3 Pro, 6 jobs × 2 threads, 5,000 steps). `quick` (`e3c-negotiate-quick`, 27 boards): `negotiate.present_first` 0.25 / 1.0 / 2.0 and `present_growth` 1.25 / 2.0 / 3.0 one at a time; against the default's clean 3, breaking rules 15, open 9, every value moved one or two boards, every open ratio was 1.004–1.087, and the higher prices were 0.83–0.91 of the time. `train` (`e3c-negotiate-train`, 176): `present_first=0.25` clean 21 → 20, breaking rules 73 → 68, open 81 → 87, open ratio 0.975, time 1.067; `present_first=1.0` breaking rules 73 → 79. `held-out` (`e3c-negotiate-heldout`, 59, look 2 in `crates/ecad-eval/tuning.md`): 0.25 fails, clean 12 → 10, breaking rules 28 → 29, open ratio 1.060. Not kept; `Tuning::default()` unchanged, so no new baseline.
- `crates/ecad-eval/tuning.md` committed with its first two looks (look 1, `topo.via_cost=2.0` for `suggest-topo`, also failed and is marked not kept). Two of ten looks at held-out used. No code or saved field.

### 2026-12-20 — E3c: the via's price for the topological router, dropped

- `ecad-eval tune` on `suggest-topo` at 5aea9ca, on the laptop (6 jobs, 5,000 steps), alongside the PathFinder search, so the time ratios are rough. `quick` (`via-quick`): `topo.via_cost` 1.0 / 1.5 / 2.0 / 4.5 / 6.0 against 3.0; 1.5 best (breaking rules 5 → 3, open ratio 0.874, time 1.13), 6.0 worst. `train` (`via-train`, 176): 2.0 best (clean 20 → 23, breaking rules 26 → 24, open ratio 0.946, quality 1.007), 1.5 breaking rules 26 → 28. `held-out` (`via-held-out`, look 1): 2.0 fails, clean 9 → 8, breaking rules 10 → 12, one board failed. Route on `train` with 2.0 (`via-train-route`): clean 24 → 28, breaking rules 33 → 39. Not kept.
- Two boards panic in spade with `via_cost` 2.0 ("Failed to locate position. This is a bug in spade."): `transistorfet__computie__k30-SBC` (`suggest-topo`, held-out) and `flypie__Ace-2019__acez180` (Route, train). Fixed in the 2026-12-21 entry on spade's `locate`. No code or saved field.

### 2026-12-21 — Route's candidates: the lay button says how many, and Lay best so far

- The candidates card's lay button now says what it lays: "Lay all 12" when the way shown routed every connection, else "Lay 30 of 40 routed" (`candidates_card::lay_label`); it still lays every connection that way routed, as one undo, and leaves the rest to route. It was "Lay route 1", which read as one route.
- While Route is still trying ways, **Lay best so far** sits beside Stop once any way has routed something: it stops the run, keeps what was found, shows the best and lays it (`SheetView::lay_best_so_far`). Stop still puts them all away.
- Test: `the_lay_button_says_how_many_it_lays`. No saved field.

### 2026-12-21 — The topological map no longer panics in spade's `locate`

- E3c's tuning search with `topo.via_cost` 2.0 made two corpus boards panic with spade's "Failed to locate position. This is a bug in spade.": `transistorfet__computie__k30-SBC` with `suggest-topo` and `flypie__Ace-2019__acez180` with `route`. The panic came from `FreeSpace::faces_at`, called by `Map::find`, not from building the triangulation. The map was valid, with no NaN, no near-duplicate corners and every triangle's middle found. But spade 2.15's `locate` walks from the vertex it last found (rotate round a vertex, then jump to the one opposite), and in a constrained triangulation that walk can go round until its loop guard panics. On the captured free space (11,091 corners) it panicked from 2,790 of its vertices as start. Cut down, 21 corners in four contours still do it from 12 vertices. That's spade's bug, not bad geometry; via cost only changed which free space and start vertex came up.
- `topo/space.rs`: `faces_at` no longer calls spade's `locate`. `Seeds` files each inner triangle under a grid cell by its middle (about four to a cell, in one flat list shared by clones). `FreeSpace::locate` starts from a triangle in the point's cell (or the nearest ring of cells with one) and searches neighbouring triangles nearest the point first until one holds it, so it always ends. Spade's exact `side_query` decides inside, on a side, or on a corner, and the faces come back as before. A point off the grid has none.
- Both boards now finish (`ok`). `run --split quick --routers suggest-topo`, before (5aea9ca) against after, 5,000 steps on the M3 Pro: `compare` says the same on all 27 boards, the same `copper` hash on each. `sizif128` peaked at 868 MiB before and 2,419 after in those runs, but alone (every core) it peaks at 2,453 MiB before and 2,286 after, with the same copper, so its peak follows the run's threads, not this change. Test: `topo::space::tests::faces_at_finds_a_point_spades_walk_loops_on` (the 21 corners; it also checks spade's walk still loops, so it says when `locate` could come back). No saved field.

### 2026-12-21 — L1: how much a part store would save

- A probe (outside the repo) on copies of `36Keys.ecad` and two older drawings (`keyboard.ecad`, `Test.ecad`): the share of each body that is linked copies' `items`, and whether each linked copy rebuilds exactly from its library file (`link.apply` on the definition's unit, then `sync_labels`).
- **36Keys:** 166 parts; 144 are plain drawing (wires, labels), 18 are the key switches, and only 3 are linked to the library (two `XIAO-nRF54l15-SMD`, one battery). The switches are identical but **not linked** (none has a `link`), so a store keyed by library link doesn't touch them. The 3 linked copies are 16% of the body (23 KB of 145 KB), and none rebuilds exactly: the library files have moved on since they were placed, and their 70 differing items are 15 KB, so saving the difference would save little. Under the plan as written, 36Keys would save nothing today.
- **Best case**, if every linked copy and 17 of the 18 switches were saved by reference: the gzipped file goes from 18.8 KB to 15.7 KB (17% smaller), and the text form from 423 KB to 246 KB (42%). gzip already finds most of the repetition; the text form, which isn't compressed, is where saving parts once would show.
- **Older drawings** (`keyboard`, `Test`): linked copies are 81–85% of their bodies, but those files are 25 KB and 19 KB.
- Going by the numbers, the plan as written isn't worth doing; whether to revise it (store identical copies once whether or not they're linked, for the text form) or drop it is the user's call, noted in `part_store_plan.md`. No code change, no saved field.

### 2026-12-21 — Part store plan revised

- After L1, `part_store_plan.md` now also keeps the footprints the board uses in the drawing (L2, revision 22), so a drawing opens whole, board included, without the library. And it shares a shape between identical copies whether or not they're linked (L3, version 3), which is what reaches 36Keys' key switches. L4 marks footprints and copies that are behind the library and updates them. No code change.

### 2026-12-21 — L2: a drawing keeps the footprints its board uses

- `Drawing::footprints` (drawing revision 22): the drawing's own copy of each footprint its board uses, keyed by the name its placements and board parts give. `footprints.rs` gains `used_names`, `look_up` (the drawing's copy, else the library's), `for_board` (every used one, for the copper, checks and Gerbers), `kept` (what to save: one for each used name, from what has been loaded or else the drawing's copy, unused ones left out), `keeps` and `replace` (a footprint just saved to the library in place of the drawing's copy, under its own name or a KiCad-style `Library:Name`).
- The app: `cache_board_footprints`, `ensure_board_footprints` and the board's load in `render` go through `look_up`, so the drawing's copy wins everywhere `footprint_cache` is read. `keep_footprints` runs before Save and autosave, so a drawing saved before this gains its footprints the next time it's saved. Save Footprint, editing a footprint from the Library activity (the drawing edited from), Notch pads clear of holes and Import KiCad Footprint replace the drawing's copy; Import KiCad Board puts the board's footprints in the new drawing. `ecad-eval`'s `from_ecad` takes the drawing's own footprints over `Library/`'s.
- A footprint edited in the library no longer reaches other drawings by itself; L4 is to mark and update them.
- Fixture `drawing-v2-r22.json`; tests `a_drawing_keeps_its_footprints_at_revision_twenty_two` (`format.rs`) and `tests/drawing_footprints.rs`: every pad without a library, the drawing's copy over the library's, an older drawing keeping its footprints when saved, unused ones left out and the loaded one kept, and replacing under a KiCad-style name. The app's save and replace paths have no test of their own (GPUI); they call the tested `kept`, `keeps` and `replace`.

### 2026-12-21 — L3: each part's shape saved once (drawing version 3)

- `part_store.rs`: `reduce` (run by `document::write_drawing` and `write_drawing_text` on the saved body) finds components that look the same and saves their shape once in `shapes`; each copy keeps `shape` (`of`, `offset`, `rotation` in degrees, `mirrored`) and `changed` (`[index, primitive]` for its own items) in place of `items`. `expand` (run by `read_drawing` before the body is read) puts the items back. The model in memory doesn't change.
- Which copies share: each copy's `Placement` is its first pin's place, turned so it faces along +x (`facing`), then a quarter turn or none, flipped or not, whichever of the eight gives the `key` that sorts first. So copies turned to any angle (rotation in degrees, at the user's asking) or flipped share one shape, linked or not. The key leaves out field labels and pins' numbers, names, types and no-connect marks, so swapped and marked copies still match. Whole quarter turns move points exactly (`turn`); other turns use `rotate`. Shapes' points are on a 1e-10 mm grid and turns on 1e-12°, so saving again gives the same bytes.
- Lossless by check: every reduced copy is rebuilt as it's written and must come back within `CLOSE` (1e-9 mm and radians, `close`); one that doesn't, whose `changed` would be most of it, or whose shape only it would use, is saved whole. An angle that comes back a whole turn apart goes in `changed` rather than being rewritten. Parts in `grouped_from` and blocks' parts share too.
- The key's fields are sorted before it's written out: the workspace build turns on serde_json's `preserve_order`, where removing a field moves the last one into its place, so a pin with a no-connect mark keyed differently from one without (caught only by `make check`, not `cargo test -p ecad-core`).
- `DRAWING_VERSION` 3, revision 0; `migrate` 2 → 3 is a no-op; `newer_note` only counts revisions of the version this app writes.
- 36Keys (a copy): the text form from 422 KB to 294 KB; 18 parts from 2 shapes, with 69 items of their own (mostly labels); gzipped 19.6 KB, with the two footprints L2 added (21.6 KB after L2 alone). It comes back the same and its text is stable on re-saving.
- Fixture `drawing-v3.json` (three switches: as drawn, turned 30°, turned and flipped); tests `version_three_saves_each_shape_copies_share_once` (`format.rs`, and the newer-note test now checks a version 2 file isn't "newer") and `tests/part_store.rs`: copies at different places, turned by quarter turns and flipped, turned 30° and 47.5°, a copy's own edits kept, a copy edited past its shape and a lone part saved whole, groups' and blocks' parts, the same bytes on saving again, and a missing shape refused by the part's id.

### 2026-12-21 — L4: marking what's behind the library

- The Library activity marks a footprint whose library file differs from the open drawing's copy (`footprints::behind`, through `kept_copy`) with **Update** (`SheetView::update_footprint_from_library`: `footprints::replace`, one undo step, the footprint cache cleared) and **Keep** (`keep_footprint`, a `footprints_kept` set cleared when the library is read again). A library part some of whose linked copies its file would redraw differently has **Update copies** (`part_library::copies_behind`, which rebuilds each copy on its own with `refresh_copies` and compares the drawing with `part_store::close`, labels left out; the button runs `refresh_copies`).
- A note at the head of each list names what the drawing keeps that the library lacks: `footprints::only_in_drawing` (by the last `:` segment, ignoring case) and `part_library::links_missing`.
- New `sheet_view/library_behind.rs` (the checks, actions, note and `row_action` button); rows in `library.rs` and `library_rows.rs`. No saved field.
- Not in the design check, unlike the plan: it has no finding that isn't a problem.
- Tests: `tests/behind_library.rs` (a footprint behind and not, by case; footprints only in the drawing; copies behind before and after `refresh_copies`, a moved label not counting; missing library parts named once).

### 2026-12-21 — Part store plan finished

- L1–L4 are done, so `part_store_plan.md` is deleted: roadmap Stage 12 ticked, `CLAUDE.md`'s open plans and the two module docs that pointed at it updated. Its decisions live on in `file-formats.md` (version 3, `footprints`, `shapes`) and `library.md` (the drawing's footprints, the Library marks). No code change.

### 2026-12-21 — New app icon

- `Resources/eCad.icns` replaces the blue spheres with a schematic sheet and its board side by side: a resistor on the sheet, that resistor's footprint on the board, on a graphite tile.
- Drawn from `Resources/eCad-icon.svg` on Apple's 1024 grid (824 px body, a soft shadow from 128 px up). 16 and 32 px come from `eCad-icon-small.svg`: the same cards, upright, with fewer and heavier strokes, so they stay sharp in lists and the menu bar.
- The `.icns` holds a PNG for every slot (`icp4`–`ic14`, 16 px to 512 px @2x). The SVGs were turned into PNGs in a browser and packed with a short script, not `iconutil`; to redraw, export each size from the SVGs and run `iconutil -c icns` on an `.iconset`. No code change; `make app` copies it as before.

### 2026-12-21 — Pours card with icons

- The Pours card shows its settings by pictures instead of words: Show's four shades (solid, see-through, faint, hatched) as icons, so the strip no longer runs off the card; the net, priority, gap and spokes each behind a small icon with its name in a tooltip, priority, gap and spokes on one line; the layers with their colour dots; Islands as two icons beside the fill's area.
- Nine new icons, drawn in `render/icons_pour.rs` (`ShadeSolid`…`ShadeHatched`, `PourPriority`, `PourGap`, `PourSpokes`, `IslandsRemove`, `IslandsKeep`). `PourShade` gives its icon and tooltip; `Choice::into_content` lets a chooser wrap a choice (the layer swatches).

### 2026-12-21 — Candidates as a table; Lay beside Route again

- Route's ways are listed as a table instead of cards: way, Done, mm, Vias and a score bar (the best quality over the way's, so the best fills it), each cell shaded green, amber or red by where it falls between its column's best and worst. A heading sorts by its column, best first; ↑ ↓ step in the order shown. Done shades by connections left unrouted, red text for clashes. Names are shortened ("Topo · Short"), the full name and figures in tooltips. Five rows before Show all.
- While ways are listed, Route all's place holds **Lay all N**, **↻ Route again** and **×** (mid-run, **Lay best so far** and **Stop**), so laying sits beside routing.
- `sheet_view/candidates_card.rs`: `SortBy`, `ordered`, `shade`, `short_name`, `candidate_table`, `SheetView::candidate_buttons` (used by `connections_card`); `palette::ERROR_BG`. No saved field.
- Tests: `table_tests` (cells shade by their column's range; short names).

### 2026-12-21 — Route button with states; resume a stopped run

- The Route button goes through four states in one place: Idle (▶ Route all), Running (fills as the run goes, ■ stops it and keeps the ways found), Stopped (▶ Resume carries on, ×), Done (Lay, ×). Lay best so far and Route again are gone; the toolbar no longer shows Route's run (other routing jobs still show there). The ways come into the table as they're found.
- Core: `suggest::candidates_every_from` carries a run on from a `Resume` (the ways found and the stages finished), skipping the finished stages: each engine with each order (with its rip-up twin), then Bus, PathFinder, Tree search. A stage cut short runs again from its start. `candidates_every` is it from the start.
- App: `candidates_card::route_button`, `SheetView::run_candidates` / `resume_candidates`, `Candidates` keeps what it routes, the engines and push, and how far it reached; `routing_job::run_routing_at` starts progress partway and can leave the toolbar to the card (`card_job_progress`). New icons `Icon::Play`, `Icon::Stop`. No saved field.
- Tests: `tests/candidates.rs` `a_run_stopped_and_carried_on_finds_what_one_let_run_does`.

### 2026-12-21 — Route button counts in percent

- The Route button said how many ways were done ("Routing 7 / 18"), which sat at 0 while the first way ran. It now says how far the run has got as a percentage of connections routed ("Routing 38%", "Resume 38%"), which moves with every connection, held below 100 until the run ends. `candidates_card::percent`. No saved field.
- Tests: `table_tests::the_route_button_counts_every_connection`.

### 2026-12-21 — Open files sent by Finder and `open -a`

- macOS sends a file opened from Finder or `open -a` as an open-URL event, not a command-line argument, so eCad ignored it and reopened the head of the recent list. `main` now queues those URLs (`Application::on_open_urls`, an `async_channel`): at launch the first one is the drawing `load_initial` opens; later ones (and any others at launch) each open in a new window (`open_file_window`). `open_files::paths` turns `file://` URLs into paths, decoding `%20` and the like. Part of UI plan step 4's Finder `open_urls`. No saved field.
- Tests: `open_files::tests` (`file_urls_become_decoded_paths`, `other_urls_and_stray_percents_are_handled`). Checked in the built app: `open -a` at launch and while running each opened the file asked for.

### 2026-12-21 — Pin swaps on routed pins

- Swaps were only suggested for pads with nothing on them. Now a routed pin can swap: `swap_rip::held` finds each run of tracks and vias from a moved pad (through copper only, `BoardCopper::touch`) that reaches a pad staying put, which would join two nets once the pad moved; those go with the swap (`Suggestion::rip_tracks` / `rip_vias`, `swaps::take`). Copper reaching only pads that move together (a stub, a twin's vias) stays. A routed swap is scored with its pins detached (`swap_rip::detach`), before and after (`Score::better_than`); islands over 600 pieces (ground) are skipped. Suggestions sort by crossings undone, then copper deleted, then length. The Swaps row says "deletes 2 tracks · 1 via" and has a Route button that swaps, deletes and routes the two nets again. 36Keys: 8 suggestions in 21 ms (debug), 6 on routed pins; taking one leaves no shorts. No saved field.
- Tests: `tests/swaps.rs` `a_routed_pin_swaps_and_its_tracks_go_with_it`, `a_stub_reaching_no_other_pad_moves_with_its_pad` (was `a_pad_with_a_track_on_it_stays_put`); `swap_rip::tests`.

### 2026-12-21 — A via in pads overlapping on opposite faces

- Two pads of one net at one spot on opposite faces (footprints on both sides) were never routed: `suggest::end_pads` picked the same pad for both ends of the connection, so `suggest::joined` called it made and the Route buttons skipped it, and a route asked for came back empty. `end_pads` now prefers a pair of pads not joined yet before any same-net pair.
- Pads that overlap on opposite faces, at one spot or offset, are now joined by one via lying all inside both pads' copper, with no track: `suggest::overlap` (`overlap_via` finds the spot nearest halfway between the pads' middles where `topo::via_fits`; `holds_disc` tests a via against a pad's rectangle, rounding and notches; `overlap_laying`). `route_along` tries it before any engine, so every way of routing gets it. Like a via in a pad down to a pour, the laying has no record to re-flow. Too little overlap, or nowhere it fits: routed as before. No saved field.
- Tests: `tests/stacked_pads.rs` (same spot, routed elsewhere, offset, a keep-out moving the via, too little overlap, no room), each engine; `suggest::overlap::tests`. 36Keys has no such connection.

### 2026-12-21 — Topological tries vias at the route's ends

- The topological search only tried a via in the middle of each free-space face, and on open board a face is big, so a route between pads on opposite faces ran out to a far-off via and back (24.4 mm for pads 10 mm apart; Maze laid 10 mm). `topo::Map::find` now also tries a via at the start or the end, in the faces that hold them: a via at an end pad goes in its middle anyway (`laid::vias_to_pads`). No saved field.
- Tests: `tests/stacked_pads.rs` `pads_apart_on_opposite_faces_take_the_short_way_down` (each engine). Quick split measured against the commit before (`evals/topo-ends-before`, `evals/topo-ends-after`).

### 2026-12-21 — Finished plans deleted; the server plan

- Deleted `schematic_plan.md`, `ui_plan.md`, `routing_algorithms_plan.md` and `routing_evals_plan.md` (all in git history before this commit). Their few open items are in the roadmap's new Later list: interface pairing and length rules on the board, the AI datasheet helper, design review mode, a SPICE run, the UI plan's Later list and its five hand checks.
- `docs/evals.md` keeps what the eval plan said that's still in use: the KiCad import's conventions, running, judging, scoring, compare and the baseline, how a routing change is measured, the splits and tuning rules, EC2 runs, and what's left for later. Module docs, `Makefile`, `eval_ec2.sh` and `tuning.md` point there now; earlier log entries still name the deleted plans.
- Roadmap: E1–E3 ticked (built and in use), Stage 13 the server (A1–A7) in the new `docs/server_plan.md`: one API over `ecad-core` (`ecad-api`), reached over MCP, HTTP with a generated OpenAPI spec, and the command line (`ecad-server`); read-only first, then routing jobs, then edits.
- No code changed beyond `//!` docs.

### 2026-12-21 — Server plan A1: design

- `server_plan.md`'s A1 filled in from reading `sheet_view/`: each command's core calls and what the app does around them (footprint look-ups, `auto_place::synced` every frame, fills, `derived.rs`'s copper and connections, reflowing after moves, undo), the `SheetView` methods A6 needs with a verdict each (moved as is, split, or left out of v1), how a job stops and reports (`candidates_every_from`'s callbacks on a `std::thread`), and the crates.
- Changed from the outline: no `dfm` command (its problems are in `check`); `gerber`, `drill` and `pick_place` are one `manufacturing` export; `job.wait` added for MCP progress; `import_kicad_board` doesn't write the library; `apply_fix` runs Annotate and refuses Route; MCP is plain JSON-RPC on `std`, not `rmcp`; reply types are `ecad-api`'s own, so core takes no schemars; `UNDO_LIMIT` moves to core in A2.
- Crates counted against the lock: schemars adds nothing (GPUI has it); axum and tokio add 15 crates plus tokio; rmcp would add 12 and tokio.
- No code changed.

### 2026-12-22 — Server plan: glue moved, not copied

- A1 gains "Glue moved into core": what the app does around its core calls moves into core in the step that first needs it, and the app calls it there, so `ecad-api` copies none of it. A2: `History` and `UNDO_LIMIT` (new `history.rs`), `Derived::work_out` (new `derived.rs`), `footprints::cache`, `refresh` and `keep`, `cost::plated_drills`, `Svg::drawing_page`. A5: `suggest/job.rs`'s `Job` (engine order, `done` and `stop`, resume) and `suggest::lay`.
- A2 and A5 now touch the app a little; their tests add core tests for each moved piece and a run of the app.
- No code changed.

### 2026-12-22 — A2: `ecad-api`, eCad's commands with no window

- New `crates/ecad-api`: `Api::call(Command) -> Result<Reply, ApiError>`, with sessions (`session.rs`), paths kept under the given folders (`paths.rs`), and 17 commands: `open`, `new`, `save`, `save_as`, `close`, `sessions`, `import_kicad_board`, `info`, `parts`, `nets`, `net`, `connections`, `text_form`, `diff`, `check`, `costs`, `export`. The list in `command.rs` makes the enum, the replies and the spec. The reading commands take a session, or a path opened for that call only.
- New `crates/ecad-server`, with `spec` only: it writes `docs/api/openapi.json`, and a test fails when that is stale.
- Moved from the app into core, and called there by both: `history::History` and `UNDO_LIMIT`, `derived::Derived::work_out`, `footprints::Cache` with `refresh`, `found` and `keep`, `cost::plated_drills`, `Svg::drawing_page`, `kicad::import_board_file`. The app behaves as before: its tests pass, and undo, redo, History's branches, the cost card, teardrops and SVG export were looked at running, on a copy of 36Keys.
- No outside crates added to the lock. No saved field.
- Tests: `ecad-api/tests/api.rs` (a board imported, saved and read, its Design Check and Gerbers against core's own, the refusals, the spec), `ecad-core/tests/moved_glue.rs`, and `history.rs`'s own.

### 2026-12-22 — A3: MCP over stdio

- `ecad-server mcp [--root DIR]... [--library DIR]`: plain JSON-RPC over stdio, a message a line, no rmcp or tokio. `initialize`, `ping`, `tools/list` and `tools/call` are answered; notifications never are. One tool per command: its description from the doc comment (`CommandInfo::description`, which `spec.rs` uses too), its input schema from the arguments' type, made to stand alone (the argument struct is the top level, its `$defs` come with it).
- Revision: `initialize` answers with the client's 2025-11-25, 2025-06-18, 2025-03-26 or 2024-11-05, else 2025-11-25. The newest revision, 2026-07-28, is stateless (`server/discover`, no `initialize`) and isn't served.
- A bad argument or a failed command is a tool result with `isError: true` and the `ApiError` as JSON; an unknown tool or a missing `name` is a JSON-RPC error. Parse errors, invalid requests and unknown methods get the JSON-RPC codes.
- `export` without `to` sends up to 32 KiB inline; more is written to `ecad-exports/` under the first root and the paths returned. `Writer` (a cloneable line writer with `notify`) is ready for A5's progress notifications.
- `options.rs` takes `--root` and `--library` off the arguments for A4's `http` and `call` to share.
- Tests: `ecad-server/tests/mcp.rs` runs the built binary on pipes (handshake and versions, tool list, `open` and `nets` on a fixture, bad arguments, outside root, protocol edges); unit tests for the line parser, options, tool schemas (every `$ref` resolves inside its own schema) and the large export.
- No saved field. The OpenAPI spec is unchanged.

### 2026-12-22 — A4: HTTP and `call`

- `ecad-server http [--addr 127.0.0.1:7878] [--token t] [--root DIR]... [--library DIR]`: `POST /v1/<command>` with the command's JSON and `GET /openapi.json`, on axum 0.8 and tokio (the fewest features). A non-loopback address without `--token` is refused at startup. With a token, every path needs `Authorization: Bearer`, checked in constant time; `/openapi.json` is no exception.
- A page the user visits can't drive a local server: no CORS headers, POSTs must be `application/json`, a body over 1 MiB is refused, and on loopback with no token a `Host` that isn't local is refused (DNS rebinding).
- Errors are always an `ApiError` body, with the status `ErrorCode::http_status` gives (400, 403, 404, 409, 500; also 401, 405, 413, 415). New code `unauthorized`, for the token and the host. The spec lists the statuses and an optional bearer scheme, and `GET /openapi.json`, and was regenerated.
- One handler takes every request, so unknown commands, bad JSON and wrong methods get `ApiError` bodies. `Api` is behind an async mutex and each command runs on `spawn_blocking`, so a slow command doesn't stop sockets being served; A5's `job.wait` will be answered before the lock. A panic in a command is a `failed` reply. `run.rs` runs a command by name for MCP, HTTP and `call`.
- `ecad-server call <command> [json] [--root] [--library]`: one command on a fresh `Api`, the reply on stdout. Exit 1 on an `ApiError` (JSON on stderr) and when `check` finds errors (warnings alone are 0); 2 for a usage mistake.
- New crates in the lock: axum 0.8.9, axum-core, hyper 1.13, hyper-util, tower, tower-layer, tower-service, http-body-util, httparse, httpdate, matchit, mime, sync_wrapper, tokio-macros. tokio was in the lock; it now builds here. The MCP path is unchanged (no tokio).
- Tests: `ecad-server/tests/http.rs` runs the binary on a random port over a `TcpStream` (A3's calls, statuses and error bodies, the token, foreign Host, content type, no CORS headers, body limit, parallel calls, non-local bind); `tests/call.rs` (exit codes); unit tests for the guards, options and `run.rs`. A flaky shared folder in A3's `mcp/call.rs` tests is fixed.
- No saved field.

### 2026-12-22 — A5: routing jobs

- The route job moved from the app into core: `suggest/job.rs`. `Job` holds what was asked (drawing, footprints, connections, engines, push), its state (running, stopped, done, failed), how far it's got and the ways found; `start` begins it or carries it on and gives a `Run` for the caller's thread; `stop`, `status`, `found` and `wait` work from anywhere. `engine_order` and `percent` moved with it. The app's Route card and the server's `route` both run on it.
- Everything a job shares is behind one lock, and each run has a number. This mends a race in the app: after a quick Stop then Resume, the old thread, still scoring a way, could hand it over to the new run. Ways put away now always stop their run; a resumed run keeps the footprints it began with.
- `suggest::lay` puts every route found on the board. The app's Lay and Accept all, and a candidate's scoring, use it.
- `candidates.rs` `keep`: a way of a name already there is dropped. Ways that lay nothing have no copper to compare, so one from a stage cut short was listed twice after carrying on. A run not stopped finds what it did before.
- `ecad-api`: ten commands (27 in all): `route`, `job_status`, `job_wait`, `job_stop`, `job_resume`, `candidates`, `lay`, `undo`, `redo`, `history`. One job a session; while it runs the drawing can be read, checked, exported and saved, and changing it is a `conflict`. `Session::change` is one undo step with the board brought in step, for A6's edits too; the revision goes up with every change, undo and redo included. The spec was regenerated.
- `ecad-server`: `job_wait` leaves the server answering. Over HTTP it waits without the `Api`, and a client that hangs up frees its thread; over MCP it has its own thread (`mcp/waits.rs`), sends `notifications/progress` when the call has a token, and ends with no reply on `notifications/cancelled`. `call` refuses the commands that need a session.
- Tests: `suggest/job/tests.rs` (stopped at every step and carried on is the same copper as one run, also where nothing can be routed; overtaken, dropped and panicking runs), `candidates_card/tests.rs` (the Route card on GPUI's test platform), `ecad-api` `routing/tests.rs` (a job held running) and `tests/routing.rs` (end to end against core), and routing in `ecad-server`'s `tests/mcp.rs`, `http.rs` and `call.rs`. New fixtures `crossed.kicad_pcb` and `ladder.kicad_pcb`. The built server was tried over MCP and with curl; the app wasn't looked at running.
- No saved field.

### 2026-12-22 — A6: edits

- Moved from the app into core, and called there by both: moving, turning, flipping and deleting by id (`placement_edit.rs`), a part's fields on every unit (`part_edit.rs`, with `InspectorField`), a net class's values (`net_props.rs`, with `ClassPick`), and the pieces the Route tool finishes a track with (`draw_track.rs`). The app behaves as before: 18 tests of its edits (`sheet_view/edit_tests.rs`) were written against the old code first and pass unchanged.
- New in core: `laid::settle` lays the routes of moved parts again and says which it left and why (changed by hand, no way); `draw_track` draws a track whole, or refuses it; `trim::remove_net_copper` takes some nets' tracks and vias. `Fnv` moved to `fnv.rs`; saved fingerprints are the same, and a test pins one.
- `Issue::fix_key` and `Suggestion::key` name a fix and a swap with a hash of what they would do, so an old one never does something else.
- `ecad-api`: 13 commands (40 in all). The edits: `move_part`, `rotate_part`, `flip_part`, `set_field`, `set_net_property`, `delete`, `add_track`, `remove_copper`, `swap_pins`, `annotate`, `apply_fix`. To read what they take: `copper` and `swaps`; `check` gives each fix's `fix_key`, and `net` the net's priority, pair and lengths. Each edit is one undo step, all or nothing; one that changes nothing is no step and leaves the revision. The reply says which routes followed, which were left, and which nets opened.
- Mended in `parts`: a placement's rotation is in degrees, not radians, and every unit of a part shows its placement.
- `ecad-server`: the MCP instructions tell of the edits, `copper` and `swaps` are marked read-only, and `call` refuses the edits, which need a session. The spec was regenerated.
- Tests: `ecad-core/tests/settle.rs` and `draw_track.rs`, unit tests in the new modules, `ecad-api/tests/editing.rs` and `editing_schematic.rs` (each edit against core, undone to the same text; no-ops, refusals, stale keys), and an edit over MCP and HTTP in `ecad-server`'s tests. The built server was tried over MCP on a copy of 36Keys: every edit made and undone, then two kept, saved and read back. The app wasn't looked at running.
- No saved field.

### 2026-12-22 — A7: docs

- `docs/server.md` (new): what the server is, how to build it, the three ways in with the `call` exit codes and HTTP statuses, the options and safety rules, sessions and revisions, all 40 commands in one table, a routing and an editing walk-through, exports, adding it to Claude Code, and a CI example.
- `docs/using.md`: a short section pointing to `server.md`.
- `CLAUDE.md`: the `ecad-api` entry points to `server.md`. `roadmap.md`: Stage 13 ticked.
- The walk-throughs and examples were run on a release build over `mcp` and `http`, on copies of core's fixtures (`crossed.kicad_pcb`, `drawing-v1.json`, `drawing-v3.json`). Not run: a `token` over a non-loopback address, the HTTP 500 status, `claude mcp add`, and the edits not in the walk-throughs.
- No code changed. No saved field.

### 2026-12-22 — Nothing saved over unseen

- The app and the server could have one file open, and the last to save won. Now each keeps a mark of the file as it last read or wrote it (`file_mark.rs`: `FileMark`, `changed`; `document::save_drawing_as` gives the new one) and looks before it writes.
- `ecad-api`: `save` is a `conflict` when the file was changed outside the session, and `save_as` when there's another file there, unless `overwrite`. A file in which only the view differs (`Session::check_file`) isn't a conflict, since the app saves the view when it's only looked around in; the app's view is kept.
- App: `sheet_view/file_watch.rs`. The file is looked at every 2 seconds and before each save. Changed outside, autosave waits and a bar asks: Reload (one undo step, so undo goes back) or Keep Mine. Saving a library part mid-edit doesn't write over it either.
- Tests no longer write the user's `recent.txt`.
- The look and the write aren't one step, so two saves within the same moment can still meet.
- Tests: `file_mark.rs`, `sheet_view/file_watch/tests.rs`, `ecad-api/tests/file_changes.rs`.
- No saved field.

### 2026-12-22 — Large replies over MCP

- `text_form` of 36Keys was a 490 KB reply, far more than an agent can take in, and only `export` had a limit. Now any reply over 32 KiB is written under `ecad-exports/` in the first root (`mcp/large.rs`), and what's sent is its small fields, what was left out and the path. For 36Keys' `text_form` that's 246 bytes; its other reading commands fit as they were.
- `read_written`, a tool of MCP's own, gives such a file 24 KiB at a time, for clients that can't open files. It reads only in that folder.
- The folder isn't written to if it's a link to somewhere else. If a reply can't be written, the call still succeeds, since the edit was made.
- HTTP and `call` are as they were.
- Tests: `mcp/large.rs`, `ecad-server/tests/mcp.rs`.
- No saved field.

### 2026-12-22 — Improve: swaps and reroutes judged by routing (core)

- `suggest::improve` tries moves on a copy of the board over and over, routing again what each took up, and keeps those that make the whole board score better: a swap `swaps::suggest` lists (asked of the board bare of the router's copper, and as it is), two of the best together, or a route much longer than straight laid before the routes across its line. With no move that helps it steps to the best try up to 3% worse, at most 4 times in a row. `Improve { budget, finish }`: about the most connections routed, and whether to end by routing everything afresh with `candidates_every`. Nothing is random; stopped, it gives the best so far.
- `BoardScore` scores whole boards. A way's score divides by the straight length of its own connections, which a swap changes, so a good swap could score worse. Here every board of a run is divided by one length, the given board's ratsnest with no tracks. The worst detour and the room to spare are left out, and an open connection is charged its straight length.
- Only routes the router laid and nobody changed are taken up, and not those of nets with a pair or a length to keep. A swap that needs a hand-drawn track gone isn't tried.
- `swaps::moving` gives what a swap moves and rips, whether or not it helps. A via joining a twin's pad to the pad under it has no route record; it stays and goes along with the swap (taken for hand-drawn copper, it had stopped every swap on routed twins).
- Its limits are `tuning::Improve`.
- On copies of 36Keys, scores within one board only: as saved (4 open), Route's ways give 1.092 and Improve 1.090. With no tracks, 1.094 and 1.092. With the twins' pins scrambled and no tracks, 1.099 and 1.056 (1393.6 mm and 72 vias to 1336.3 mm and 70), in about 1,500 routings and 65 s. Design Check found nothing new on the first and last; the second got one acid trap, as Route alone does there; the score doesn't look for them.
- Not in the app, the server or the eval yet. No saved field.
- Tests: four in `tests/swaps.rs` (`improve_…`): ends swapped and routed the same twice, a hand-drawn track left, stopped at every step, routed twins swapped.

### 2026-12-22 — Improve in the eval

- `ecad-eval`'s fifth router, `improve`: `suggest::improve` with every engine and no `finish`, held to `--steps` and to the steps Route takes to finish that board (`routers::route_steps`), since Route ends well under the cap on most boards. A line's `swaps` says how many swaps it made.
- `judge::judge_drawing` judges a board as a router left it, for pins swapped: only its new copper is measured, and its straight length is its own ratsnest's. `compare --router improve --base-router route` sets one router against another.
- Improve's fills are kept between tries (`FillMemo`), so a pour nothing came near isn't filled again.
- `quick` and a copy of 36Keys (28 boards, 5,000 steps, 6 jobs of 1 thread, Apple M3 Pro), `route` → `improve`: clean 4 → 12, breaking rules 4 → 2, open 19 → 12, failed 1 → 2; open ratio 0.561 (26 boards), quality ratio 0.982 (4), time ratio 2.92 (24). By the eval's order that's **worse**, for the one more failed. 36Keys: 1346.3 mm and 58 vias → 1339.3 mm and 65, 2 swaps, 6 times the CPU.
- The time ratio is over the 1.25 limit though the steps are the same: some of Route's steps route nothing, and Improve fills, checks and scores the board at every try. So this doesn't show yet how much of the gain is the loop's and how much is time.
- The boards it lost: `Mitayi-Pico-RP2040` was killed at the time limit while routing (Route took 605 s of CPU). `Pi5_M2_Hat` got a track off the board, which `BoardScore` doesn't look for. `Z280-SBC` left 176 open against 80: both engines' first passes have clashes, clashes come before open in the score, so both lost to the empty board and it built up from nothing. `soleil` (24 → 29) and `tGB-prog` (20 → 24) have no clashes; Route's other ways make more of their connections than Improve's two first passes and its moves do.
- Not run on `core`, and `baseline.json` is unchanged: it has no `improve` lines, so `compare` against it lists that router as in the new run only.
- Tests, in `ecad-eval`'s `tests.rs`: every router test takes `improve` too; its steps against Route's; a board judged the same as the suggestions laid on it; a router compared with another. No saved field.

### 2026-12-22 — Improve: clashes, the board's edge and time per try

- A board all but routed no longer loses to an empty one for a clash. After every routing, the routes that break a rule the given board didn't are taken up again (of each clash's routes, the last laid), and the board is judged without them. What's open is then routed from the best of the first passes too, by each engine.
- `BoardScore::broken` (was `clashes`) counts what a fab would fail that a route can break: too close, too narrow, off the board or near its edge, in a keep-out. Before it counted only the first.
- Less work per try: the copper worked out to score a board is kept for finding its moves, and a connection left open is tried again only when something taken up was near its line. In every router, `Pours` works the fills out only for nets that have a pour (`Pours::reach`), and rip-up keeps its nets and fills between tries.
- `improve-fixed`, run as `improve-quick` was (28 boards, 5,000 steps, 6 jobs of 1 thread). `route` lays the same copper on the 27 boards it finishes, time ratio 0.69. `improve` against itself before: **better**, breaking rules 2 → 0, clean 12 → 13, open ratio 0.945, time ratio 0.69.
- `route` → `improve` now: clean 4 → 13, breaking rules 4 → 0, failed 1 → 2, open ratio 0.506 (26 boards), quality ratio 0.988 (4), time ratio 3.17 (24). Still **worse** by the eval's order, for the one more failed, and still over the 1.25 limit: Route got faster by as much as Improve did. In samples of three boards 81–88% of Improve's time is now under its routing calls, so more would have to come from the search or from fewer tries.
- The one more failed is `Z280-SBC`, killed at the 1,500 s limit. Given the time (2,621 s of CPU) it leaves 33 open and breaks no rules, where Route leaves 80 and breaks 13. `soleil` (24 → 26) and `tGB-prog` (20 → 21) still leave more open than Route.
- Not run on `core`; `baseline.json` is unchanged. No saved field.
- Tests, in `improve/tests.rs`: of two routes that clash the last is taken up, and the board scores better without it; a track off the board or near its edge counts as broken.

### 2026-12-22 — Improve in the app and the server

- App: **Improve** beside Route in the Connections card, and in ⌘K (`sheet_view/improve_card.rs`). It works on the whole board, on a copy. The card shows the board now beside the best so far, and its swaps; Stop, Resume, **Keep** (one undo) and × stand where Route's buttons do. Track, vias and score are shaded better or worse only when as much is routed on both. There are no ghosts of the new routes: you see them once you keep it, and can undo.
- Core: `suggest/job.rs` is now generic over its `Work`, so Improve (`suggest/job/improve.rs`) has the route job's lock, run numbers, stop and resume. `Improve::from` carries on from an earlier best board. `improve_steps` is what it gets unless told: Route's steps for the whole board, as in the eval.
- An autosave puts the view and footprints into the drawing, which made it a new `Arc`; by the check Route's ways use, that would have dropped a run that takes minutes. Improve compares what the drawing holds (`Asked::still`).
- `ecad-api`: `improve` (41 commands). `job_status`, `job_wait`, `job_stop` and `job_resume` work on it, and `lay` puts its board on. A job's status has two new fields, `kind` and `improved`. `candidates` refuses an Improve job. The spec was regenerated.
- Looked at running on a copy of 36Keys: started, stopped, resumed, kept (4 to route → 0) and undone. The built server did the same over MCP.
- Not run through the eval: the search itself is unchanged.
- No saved field.
- Tests: `suggest/job/improve/tests.rs` (as a direct call; stopped at every step; what still fits), `improve_card/tests.rs` on GPUI's test platform, `ecad-api`'s `routing/tests.rs` and `tests/routing.rs`.

### 2026-12-22 — Re-route keeps the cheaper way

- Re-route laid a run between two pads again even when the new way was longer; only stubs into a pour were compared. Now `suggest::reroute_using` keeps the old copper unless the new way costs less: length, vias at `topo.via_cost`, bends at `cost.bend_mm` and `cost.sharp_mm`. A via another route shares isn't counted.
- Old copper that breaks a rule laying it again could put right (`reroute::faulty`, from Design Check) is replaced whatever it costs. It's judged on the board as it is by then, so copper isn't put back across a route just laid. Fix faulty (`reroute_each`) still always lays its routes again.
- App: with several routes the note says how many were laid again; tracks kept stay selected.
- Not run through the eval: no router there uses Re-route.
- No saved field.
- Tests: `tests/pour_link.rs` (`a_run_…`): the cheapest way kept, a detour laid shorter, a run through other copper laid again though longer.

### 2026-12-22 — Routing cases with known answers (E4)

- `ecad-eval cases`: small boards whose answer is known (fewest left open, fewest vias, and copper that shows it), routed by every router in one process and graded per family, with no corpus. `cases::Case` is a case, `Case::witness` checks its copper with the eval's own judge, `cases::grade::Grade` grades a line. It writes a run folder, so `compare` works on two.
- 26 drawn cases in five families (`crates/ecad-eval/cases/*.txt`: gap, order, crossing, edge, impossible), and planted boards (`cases::planted`): copper grown at random round what's laid, its ends the pads, at 5, 10, 20 and 40 nets, on two layers, one, and one packed tighter.
- First run (seeds 1–3, 5,000 steps): the same copper twice on all 310 results. Right on drawn cases: Route and Improve 21 of 26, topological alone 18, Maze 13, PathFinder 13. On packed one-layer boards of 40 nets, connections routed: Route 99%, Improve 99%, PathFinder 98%, Maze 75%, topological 74%.
- Found, not fixed: on a board that isn't a rectangle every router cuts across a notch, slit or inner corner, off the board. The search maps know the edge, but the check used to straighten a track (`Router::in_the_way`) looks only at copper. And no router takes a legal way at 45° between two corners 0.707 mm apart: the topological map grows pads with square corners (`grown_rectangle`).
- Tried and dropped: planted boards with whole nets placed at random (every router routed nearly all), and roomy two-layer ones (likewise).
- `cases/known.txt` lists the failures known on drawn cases; `make check` fails on a new or worse one.
- No router changed, so not run through the corpus. No saved field.
- Tests: `ecad-eval`'s `cases/tests.rs`: every witness holds, no drawn case worse than known, a seed makes the same board, what the reader refuses, the grades.

### 2026-12-22 — Routes keep to a board that isn't a rectangle

- A route's track was straightened across a notch, slit or inner corner, off the board: the search kept to the board, but the shaping after it looked only at copper. `Router` now carries the board's outline, and `Router::clear_of_edge` holds each straightened piece to the fab's edge gap: in `band::tighten`, the 45° redraw (`band/diagonal.rs`) and a re-flow, which finds the way afresh when its old way round would now leave the board.
- A piece from a pad nearer the edge than that gap may be as near as the pad is, and no nearer.
- `ecad-eval cases`, `edge`: Route, Improve and topological alone 1 → 5 of 5, Maze and PathFinder 0 → 3; the two they miss are openings as narrow as the `gap` ones they miss. The same copper as before on every other case. `cases/known.txt` is shorter by those.
- Not covered: tracks drawn by hand, a bundle's lanes, length tuning and push and shove still check only copper.
- `train` on EC2 (176 boards, 5,000 steps, 64 jobs of 1 thread, `c8g.24xlarge`, `--limit 600`; `edge-train-before` → `edge-train-after`): **better** for all four routers. Problems at the board's edge or off it: Route 44 → 0, topological 34 → 0, Maze 40 → 0, PathFinder 41 → 0. Route: breaking rules 31 → 14, clean 25 → 29, open ratio 0.995, quality ratio 1.000, time ratio 1.007. `core` on the laptop says the same (Route 15 → 0, clean 6 → 8, time ratio 1.030).
- Worse for Route: `GB-BENCH-G1` leaves 125 open, was 98, with 2 rule problems, was 15 (its step budget stops it both times), and `BLDCM-MCU` 34, was 32, with 2, was 5. Why is in “Why Route left more open on two boards”, below.
- `baseline.json` isn't written again: that takes a `core` run on EC2.
- No saved field.
- Tests: `route/tests.rs` (`a_track_keeps_to_the_board_and_off_its_edge`), `band/tests.rs` (`a_path_round_a_notch_isnt_straightened_across_it`), and the drawn cases.

### 2026-12-22 — Shorten Tracks

- **Edit ▸ Shorten Tracks** (and ⌘K) lays the router's routes again where that's shorter: the selected tracks' routes, or the whole board. It runs in Improve's card (`improve_card::start_shorten`), with its Stop, Resume, Keep and undo.
- Core: `suggest::improve/shorten.rs`, asked for with `Improve::shorten` (`Shorten { only }`) and as a job with `job::improve::Asked::shorten`. The worst route over its shortest is laid again first (`reroute::cheaper_way`), kept when it costs less and the whole board scores better, round and round until none is; then `moves::right_of_way`, without the swaps. The whole board is trimmed of dead copper first. A try must save 0.05 mm, where Improve's 0.0005 of the score is over half a millimetre on 36Keys. `shorten_steps` is what it gets unless told.
- For some routes only, `Whole::keep_to` limits what a move may take up to those routes and whatever was laid since, so carrying on after a stop keeps to them too.
- On copies of 36Keys: as saved (4 open), 1193.5 mm, 59 vias and 129 bends to 1189.7, 57 and 105 in 11 s; with its tracks cleared and routed once by the default engine, 1397.4 mm, 79 vias and 198 bends to 1344.3, 64 and 151 in 15 s. Design Check found no errors before or after either.
- Not run through the eval, and not a server command yet. No saved field.
- Tests: `improve/tests.rs` (wandering routes laid shorter, only those asked for, hand-changed tracks and open connections left), `job/improve/tests.rs` (some routes only, stopped and carried on), `improve_card/tests.rs`.

### 2026-12-22 — Finished plans tidied away

- Deleted `docs/server_plan.md` (A1–A7 done) and `Plan.md` (the Swift-era feature plan); both are in git history before this commit. This page lost the port's phases, goals and first architecture, and keeps the decisions and the log.
- Checked the old phases against the code: what isn't built is in the roadmap's Later list (server, platforms, board, library and window items).
- No code changed beyond a `//!` doc. No saved field.

### 2026-12-22 — Why Route left more open on two boards

- `GB-BENCH-G1` (98 → 125 open) and `BLDCM-MCU` (32 → 34) after routes were kept off the board's edge. The routing isn't much worse; Route picks the wrong way of those it found. Every way was judged as the eval judges, on the laptop, at 0029686 and 8c2b0c9.
- `best_first` puts fewest clashes first, whatever is left open, and the count isn't Design Check's (`candidates::clearance`). It counts any gap more than 0.0001 mm short, where the router (`CopperIndex`) and Design Check let 0.001 mm go: on both boards every clash counted, in every way, is short by less than 0.001 mm, so none is a real one. And it never looks at vias against vias: every rule problem left on both boards is two via holes of one net too close, and none was counted.
- `BLDCM-MCU`: “Topological · Shortest first · Rip-up” leaves 13 open and breaks nothing, but counts 19 clashes, so it loses to “Bottom first” (0 counted), and Tree search starts from that one. Keeping off the edge cost Bottom first 5 connections (4 with rip-up), and Tree search got back all but 2. It was as wrong before: 32 open with 5 problems.
- `GB-BENCH-G1`: “Maze · Longest first” went from 0 counted clashes to 8, all under 0.001 mm, so Route fell to “Topological · Longest first · Rip-up”. Maze's own way still leaves 98 open. On the laptop, where “Topological · Shortest first” counts 0 rather than EC2's 2, Route's pick leaves 81 open both before and after: the last bits of `libm` decide it.
- Fixed in the next entry.

### 2026-12-22 — Route ranks its ways by Design Check's rules

- `Candidate::clashes` now counts the rules a fab would fail that a way breaks, as Design Check finds them (too close, too narrow, off the board or near its edge, in a keep-out), less those the board broke before. The count is `suggest/breaks.rs`, moved out of Improve's `whole.rs`, so both rank by the same one. `clearance` keeps only the room to spare. A way's note says "2 problems" where it said "2 clashes".
- `core` on EC2 (`core4` at 1b3c2e4 → `breaks-core`), Route: **better**. Boards breaking rules 5 → 1, clean 8 → 8, connections routed 5,393 → 5,437 of 6,272, open ratio 0.976, time ratio 1.010. Improve is the same on all 52.
- `train` on EC2 (`edge-train-after` → `breaks-train`, `--limit 600`), Route: **better**. Breaking rules 14 → 2, clean 29 → 31, routed 18,366 → 18,529 of 21,355, open ratio 0.978, time ratio 1.007. The engines alone lay the same copper as before, but for `kharon386` with PathFinder, killed at the limit this time.
- `BLDCM-MCU`: 34 open and 2 problems → 14 and none, as Tree search now starts from a good way.
- Worse for Route, each looked into. `PowerRiser`, `temper`, `eternal-keypad` and `Bad-Thing` leave 1 to 3 more open and break nothing: the way picked before had 3 to 8 problems it wasn't charged for. `stm32g070` (33 → 37) had 1. `Z280-SBC` (80 → 85) breaks 10 rules, was 13.
- `SCAN2000` (8 → 16 open, no problems either way): the way picked now routes 295 of 300 where the last routed 287, but more is open once the pours are filled again. Ways are ranked by what they routed, not by what's open after filling. Not changed.
- `GB-BENCH-G1` on EC2 is as it was, 125 open with 2 problems: rules broken come before everything, so a way with 2 problems and 325 routed beats one with 5 and 414. Taking up the routes at fault before ranking, as Improve does, would settle it. Not changed.
- `baseline.json` is from `breaks-core`, run from the change before it was committed (so it says dirty). It has Improve's lines now, and takes in the board's edge change too. The first try at `core4` was lost to a spot interruption after 9 minutes.
- No saved field.
- Tests: `suggest/breaks.rs` (a gap short by under 0.001 mm isn't counted, via holes too close are, what was there before isn't).

### 2026-12-22 — Route ranks its ways by what's left open

- Before a way is scored, its routes that break a rule are taken up (`suggest::breaks::take_up_faulty`, at most `CLEARINGS` times): of each rule's routes the one laid last. They count as unrouted and say why. A route that pushed copper aside stays, as taking it up can't put that copper back. So `Candidate::clashes` is only what that couldn't mend.
- Ways are then ranked by `Candidate::open`, the connections open on the whole board once the way is laid and the pours filled again, not by how many it routed: a track can cut a pour that joined others. `candidates::Judge` scores every way of a run and keeps the fills between them (`FillMemo`).
- The score's tip says how many are left open, and the server's `WayRow` has `open` (`docs/api/openapi.json`).
- `core` on EC2 (`breaks-core` → `pick-c2-core`), Route: **better**. Clean 8 → 16, breaking rules 1 → 0, connections routed 5,437 → 5,545 of 6,272, open ratio 0.749, time ratio 1.019. 22 boards better, 30 the same, none worse. The engines alone, PathFinder and Improve lay the same copper on all 52.
- It costs copper: over the 50 boards that finished, vias 3,799 → 5,061 and track 76.8 → 85.4 m. On the 8 clean both times the quality ratio is 1.000.
- The boards that led to this: `GB-BENCH-G1` 125 open with 2 problems → 70 and none; `SCAN2000` 16 → 8 open (both on the laptop, `pick-c2-few`, against EC2's `breaks-train`). `Z280-SBC`: 85 open with 10 problems → 60 and none.
- `train` on EC2 (`--limit 600`), the two changes one at a time, Route: **better** each time; the engines alone and Improve are the same on all 176.
  - Routes at fault taken up (`breaks-train` → `pick-c1-train`): breaking rules 2 → 0, clean 31 → 31, routed 18,529 → 18,615 of 21,355, open ratio 0.991, time ratio 1.002. `GB-BENCH-G1` 125 → 72 open. Worse: `Mitayi-Pico-D1` 23 → 24, which the ranking puts back.
  - Ranked by what's left open (`pick-c1-train` → `pick-c2-train`): clean 31 → 51, routed 18,615 → 18,846, open ratio 0.792, time ratio 1.018, 63 boards better. Vias 10,793 → 13,995. Worse: `PowerRiser` 7 → 10 (10 before both) and `usbpd_powerbank` 14 → 15. Tree search starts from the best-ranked way, now another one, and routed less from it (138 → 123, 75 → 74).
  - `core` one at a time (`pick-c1-core` between): the first alone is better too, breaking rules 1 → 0, open ratio 0.983, none worse.
- `baseline.json` is from `pick-c2-core`, run from the change before it was committed (so it says dirty).
- No saved field.
- Tests: `suggest/breaks.rs` (a route with via holes too close is taken up, of two that clash the last laid goes unless it pushed, a way that cuts a pour ranks below one that doesn't).

### 2026-12-22 — A plan for a learned demand map

- `docs/demand_map_plan.md` (D1–D5): an experiment with a very small model that predicts where copper will be wanted, so Maze leaves room for later nets. Each step has a gate that stops the work if it fails, and D1 needs no model. In the roadmap as Stage 14. No code yet.

### 2026-12-22 — A perfect demand map doesn't help Maze enough (D1)

- `engine::demand::DemandMap` says how much of each cell copper will want, and Maze pays more to cross it (`tuning.demand`), given one with `Steer::with_demand`. Only the eval's `maze-perfect` and `maze-hand` routers give it one (`ecad-eval`'s `maps.rs`), so the app and server route as before; plain Maze lays the same copper.
- The question was whether to train a small model to draw such a map. The gate failed, so no: with a map drawn from the known answer, the one-layer planted boards leave 78 connections open at best (83 without, 50 asked for), and 13 two-layer boards of `quick` 297 (303 without), with one more breaking rules.
- Why: the way found is pulled tight afterwards, back into the room it left. Even paid to follow its own path in the answer, Maze leaves 58 open; PathFinder, which holds each way's room as copper while it lays the others, leaves 6. The table is in `docs/demand_map_plan.md`.
- No saved field.
- Tests: `engine/demand.rs` (what a map holds, what it costs), `engine/tests.rs` (`maze_leaves_room_where_copper_is_wanted`), `tuning.rs`.

### 2026-12-22 — PathFinder's routes of one net share a via

- PathFinder broke rules on 24 of `core`'s 52 boards, 155 times. All of those looked at (152, on 23 boards) were two vias' holes too close, mostly of one net: ways of one net share room in the rounds, so two could choose a via in the same place, and both were drilled.
- Now a way is laid to its net's via already there (`suggest::negotiate::lay_sharing`): cut at that via, and only the pieces between places the board doesn't join yet are laid, each with its own record (`Laying::join`). If a via is still too close (`vias_clear`), the way is refused and Maze routes it.
- Every check that a via fits counts the fab's hole gap as well as the copper's (`Router::hole_needs`), for all the routers, and so do PathFinder's rounds (`Crowd::stamp_pieces`). The new via's hole is taken as a route's own (`suggest::via_drill`). Pushing copper aside doesn't check the hole gap yet.
- If the route that owns a shared via is taken up, or laid afresh when its part moves, the other route is left open there and the ratsnest shows it, as with a via in a pad.
- `core` on the laptop, the 51 boards that finished, before → after. PathFinder: breaking rules 24 → 0, open 941 → 942, clean 6 → 7, same time. (Only refusing such vias left 1,012 open.) Topological: 2 → 0, open 1,308 → 1,299. Maze: 4 → 2, open 1,149 → 1,154; the two left are tracks crossing, another fault. The cases are the same for these three.
- Route and Improve against `pick-c2-core` (EC2), on the boards both finished; the run was stopped with 5 of its 104 left, all killed at their limit in the baseline too. Route, 50 boards: open 727 → 707, ratio 0.989, 3 better and 1 worse (`door_bell` 13 → 14), 16 clean and none breaking rules, as before. Improve, 46 boards: open 442 → 444, 1 better and 2 worse, 22 clean and none breaking.
- `baseline.json` isn't written again yet: it wants a full run.
- No saved field.
- Tests: `tests/negotiate.rs` (`ways_of_one_net_share_a_via`), `route/tests.rs` (`a_vias_hole_keeps_the_fabs_hole_gap`), `engine/tests.rs` (`a_via_marks_the_fabs_hole_gap`).

### 2026-12-22 — Route runs its ways at the same time

- Route tried its ways one after another, on about 1.5 cores of 12. Now each engine with each order, Bus and PathFinder run at once, each from the board as it is. Tree search still comes last, as it starts from what the others found. Compare and the server's routing go the same way.
- `suggest/crew.rs`: a stage tells its steps and ways (`Event`), and `candidates::ways` hears the stages in the old order. So the ways, the step count, a budget's end and where a stop leaves off are the same as before, whatever the threads do. `ECAD_THREADS` (`engine::threads`) caps the stages at once; with 1 they run in turn on the caller's thread.
- PathFinder is only wanted where no way is clean, so it starts once the first way has ended and isn't, and is dropped when a later one is. `engine::negotiate` takes a `Needed`, asked before each of the searches it makes at once, so one dropped or stopped gives up without waiting for them all.
- On the laptop (M3 Pro, 12 cores), 12 boards with Route, before → after: 199 s → 84 s, 2.4 times as fast (1.7 to 3.3 a board); 36Keys 6.1 s → 2.2 s. `Z280-SBC` at 5,000 steps 299 s → 109 s. With `--threads 3`, 2.0 times. Every way has the same copper hash and every board the same steps, at 12 threads on all 13; the 12 were also the same at 1 and 3 threads.
- It costs memory (`Z280-SBC` 648 → 949 MiB, small boards up to about twice) and up to about a fifth more CPU on boards of 10 s or more. A run stopped in its first ways can take longer than before: they share the chip with ways that aren't heard (`Z280-SBC` stopped at 700 steps, 31 s → 40 s).
- With `--threads 1`, as on EC2, Route takes as long as it did at 1 thread, so `baseline.json` stands. Not run through `core`.
- The slowest way now sets the time, usually Maze with the longest first. Next: rebuilding the map for each connection, and asking whether a via fits cell by cell.
- No saved field.
- Tests: `suggest/crew.rs` (heard in order whichever ends first, one nobody follows stops, a panic carries on), and the job tests that stop at every step and carry on. The app's `stopped_partway_the_ways_found_stay_and_resume_finds_the_rest` now stops by steps done, not by the engine's third connection.

### 2026-12-23 — Via and free-triangle checks done in one go

- Maze asked whether a via fits cell by cell, each time looking up the copper near it: about a third of its time, more where a search failed. Now `engine::maze::no_vias` marks the cells where none fits over what's in the way, as `blocked_for` does for tracks. PathFinder's rounds and pushing aside use it too. What a via needs from each shape is in one place, `Router::via_needs`.
- Each triangle of a layer's free space was tested against every outline. Now triangles reached from one another without crossing a fixed side are taken together, and one is tested for all (`topo::space::free_faces`); each is still tested where sides cross and can't all be fixed.
- Route on the laptop at 12 threads, 12 boards: 83.6 s → 49.4 s, 1.7 times as fast (1.1 to 2.9 a board); 36Keys 2.2 s → 1.5 s. The same copper in every way on all 12.
- `quick` with each engine alone (90 s a board at most, 1 thread): the same copper on all 75 lines that finished both times. Maze 1.5 times as fast, PathFinder 1.2, Topological 1.1; two boards PathFinder was killed on now finish. Not run through `core`.
- No saved field.
- Tests: `engine/tests.rs` (`where_no_via_fits_is_as_asked_cell_by_cell`), `topo/space.rs` (`triangles_found_together_are_as_asked_one_by_one`).

### 2026-12-23 — Maze looks round the end before it searches

- Maze searches from the start, so with the end boxed in it looked at every cell the start can reach before giving up. That was most of its time on crowded boards: 92% on `Cyclometer_v1`, 68% on `moco-rd501`. The boxed-in side was a handful of cells: 203 looked at from the smaller sides against 26 million.
- `engine/reach.rs`: `find_path` first spreads out from the end, over at most `LOOK_FIRST` states. If it runs out, there's no way, and what's left is where the way gets stuck, which rip-up and the reason shown go by: the cell nearest the end that the start can reach (`Grid::cut_off`), found by trying cells round the end, nearest first. It's the point the whole search gave, but where two cells are exactly as near.
- Route on the laptop at 12 threads, 12 boards: 49.4 s → 37.5 s; `Cyclometer_v1` 15.2 s → 5.5 s. Boards where everything routes gain nothing. With the two entries before, 199 s → 37.5 s, 5.3 times as fast.
- `quick`, each engine alone (90 s a board at most) and Route (2,500 steps, 150 s at most): the same copper on all 102 lines that finished both times. Those runs shared the machine, so their times aren't given. Not run through `core`; with the copper the same, `baseline.json` stands but for its times.
- No saved field.
- Tests: `engine/tests.rs` (`a_look_round_the_end_first_finds_what_the_search_alone_does`: 400 random grids, the same way or the same place stuck).

### 2026-12-23 — Free space worked out when it's needed; a cheaper queue

- Set out to speed up PathFinder, which Route waits for on crowded boards. The two changes that paid help every engine a little instead.
- `topo::Map` works out a layer's free space when a search first needs it (`Map::when_needed`, `work_out`), not every layer's up front: Maze needs only the layers its way runs on, and none when it finds no way. `Map::new` still works out every layer, for the preview and re-flow.
- Maze's queue (`engine/maze.rs`, `Open`) compares the estimate and cost as one integer, with no branch. It's the same heap making the same choices: where two states tie, the heap's order decides the way, so another kind of queue would change copper.
- Route on the laptop at 12 threads, 12 boards: 37.5 s → 35.6 s (`36Keys-now` 1.5 s → 1.4 s, `moco-rd501` 15.7 s → 14.9 s).
- `quick`, each engine alone (90 s a board at most) and Route (2,500 steps, 150 s at most): the same copper on all 102 lines that finished both times. Not run through `core`.
- Tried and dropped, the copper the same but no faster:
  - PathFinder making a search again only when a way moved over a cell it had asked the price of, not anywhere in its window. On `moco-rd501` 226 of 290 were still made again (274 before), and noting the cells cost what that saved. Making the next few again at once was slower still.
  - Maze's memory for each state asked for as zeros, so only what's touched is made ready.
- No saved field.
- Tests: `topo/tests.rs` (a map worked out when needed finds the same, and only works out what it uses), `engine/maze.rs` (the queue's order).

### 2026-12-23 — PathFinder stops when it's losing or stuck

- On crowded boards Route waited for PathFinder long after the other ways had ended. It's worth having: over 46 boards where it runs, it changed what Route kept on 10, mostly for the better. So it's stopped early, not left out.
- After round 1 it knows how many connections have no way even with the board to themselves (`Going::Never`). When a way that breaks no rule leaves fewer open, Route drops it (`Listener::beats`, `Event::AtLeastOpen`), and counts its steps as if it had run. That's asked by the listener, with every other way heard, so it doesn't depend on the threads. Not with push aside on: pushing can route those. It isn't quite proof (a pour filled again could join one), but PathFinder never left fewer open than that on the 46.
- `negotiate.stall` counts from a present factor of `stall_from` (25, round 12), not from the cap (100, round 16), and is 5, not 6. A plain "8 rounds without fewer fights" was tried first and was wrong: `crowded()` in the tests fights for 9 rounds and settles in the 10th.
- Route, 12 boards picked for it (three slow ones, some where PathFinder wins), 3 at once on 4 threads: the same copper kept on every one. `analog-toolkit` 86 s → 50 s, `dogema48_cfx` 42 s → 14 s, `minuet` 53 s → 39 s, `usbpd_powerbank` 10 s → 3 s; the rest about the same. Not run through `quick` or `core`: `baseline.json`'s steps for Route and its lines for PathFinder may differ now.
- No saved field.
- Tests: `tests/pathfinder_left_out.rs` (dropped, its steps counted, kept with push aside), `tests/negotiate.rs` (`pathfinder_stops_when_its_rounds_stop_helping`).

### 2026-12-23 — A plan for breeding boards

- `docs/breeding_plan.md` (G1–G5): an experiment with a genetic algorithm on top of the routers. It crosses two whole routed boards, some nets from one laid in the other, and the routers mend what no longer fits. Each step has a gate that stops the work if it fails; G1 asks whether boards can be crossed at all, and G2 whether crossing helps or only the extra searching. In the roadmap as Stage 15. No code yet.

### 2026-12-23 — Crossing boards, and clearing room, don't earn their keep (G1, G2)

- `suggest/improve/breed.rs` crosses two routed boards: a net's copper from one laid in the other, the other's routes that clash with it taken up, and what's open routed again. The eval's `cross-trials` tries it on Route's ways, beside taking the same net up and routing it afresh. On 21 `core` boards a crossed child beat both parents on 16, but crossing bettered the best way less often for its CPU (0.46 a second against 0.53), which fails G1's gate. So no population was built. Its best children were better, though, on 13 boards against 3; that was only looked at afterwards.
- Improve can also clear room (`Improve::clear`, off but in the eval): the routes nearest a connection that's open are taken up and it's routed first. `clear` against `improve-more`, the same without it, at twice Improve's CPU: open ratio 0.979 where 0.95 was asked, 2 boards better and 2 worse. G2's gate fails, so G3 to G5 are stopped.
- Improve from Route's best way leaves 321 open where Improve from an empty board leaves 365, at the same CPU with Route's counted (ratio 0.916, 9 better, 5 worse).
- The eval writes a trace of the best board at each CPU time, and `compare --at-cpu` reads two routers' at the same one.
- `moves::wanted` puts a connection a move is for first though it was open before. No move Improve made till now was for one, so its copper is the same (Improve and Route on 5 boards, against `pick-c2-quick`).
- Nothing changes in the app or the server. No saved field.
- Tests: `suggest/improve/tests.rs` (a child has what each parent lacks, a clash takes up the first's route, copper drawn by hand stays, a connection room is cleared for goes first), the eval's `tests.rs` (a trace read at a CPU time, and what carries on from Route ends no worse and repeats).

### 2026-12-23 — A population of boards, bred (G2, reopened)

- `suggest/improve/population.rs`: 8 routed boards, begun from Route's ways. Each child is two boards crossed or one changed, routed again, and takes the place of the board most like it if it scores better. Reopened after G1's gate failed, because its best children were better, which was seen only afterwards; G2's gate is as it was first written.
- On `core`'s 21 boards at twice Improve's CPU, three seeds: open ratio 0.778 to 0.860 against `improve-more`, and 0.883 to 0.945 against `breed-none`, the same without crossing. 306 to 309 open against 315 and 327 to 329. No board fails or breaks a rule. The gate (0.95) passes.
- At Improve's own CPU it gains nothing over `improve-more` (0.982 to 1.011), and at twice it the gain is mostly in finishing boards with few left open.
- `ecad-eval run --at-cpu <times> --cpu-of <run>` stops a run by CPU. SplitMix64 moved from the eval's `cases/planted.rs` to core's `random.rs`.
- Nothing changes in the app or the server. No saved field.
- Tests: `suggest/improve/tests.rs` (a population joins what no way did, repeats, and stopped at once gives back the best way), `random.rs`, the eval's `tests.rs` (`breed` and `breed-none` end no worse than Route and repeat).

### 2026-12-23 — Breeding on threads, with pin swaps, stopped and carried on (G3)

- `suggest/improve/population.rs` makes children on threads (`crew.rs`) and judges them in the order drawn, each drawn from the population as it was 12 children before. The copper is the same on 1, 3 and 12 threads (22 of `quick`'s boards; the slowest five weren't compared), and on 26 boards run twice. 12 threads take about a sixth of the time of 1.
- Pin swaps are on: a board is crossed only with one whose pads are on the same nets, and otherwise tries one of its swaps.
- Stopped, `breed` hands back its population (`Bred::population`), and carried on from it ends as if it hadn't been stopped.
- Swaps to try from another board were ordered by a key made of ids, so runs didn't repeat. The gate found it; they're now in the order made.
- `Try` holds its copper in an `Arc`, to go between threads. The eval's line has `variety`, how unlike the boards bred ended.
- Nothing changes in the app or the server. No saved field.
- Tests: `suggest/improve/tests.rs` (the same on 1, 3 and 12 threads; stopped anywhere and carried on), `population.rs` (the order of swaps), `tests/swaps.rs` (boards bred swap pins and list the swaps the board has).

### 2026-12-23 — Narrow ends at tight pads

- A 0.5 mm track can't leave a 0.5 mm pitch pin. Of the connections that failed with a board to themselves (8 boards), 3 in 4 routed with a 0.1 mm track. So one with no way at its net's width is now tried again narrow, and its full width laid from where that first fits (`suggest/neck.rs`, `with_narrow_ends`), by every engine.
- It started as a look at whether finer cells where a board is crowded (a quadtree) would help. Cells of 0.05 mm cost PathFinder 3.9 times the CPU and took Route only from 410 open to 393 on `quick`, so that wasn't built.
- `tuning.narrow.reach` (3 mm, 0 for never) is how far from its pad a track may be narrow. The narrowest is the fab's minimum, 0.1 mm or what the net's current needs (`rules::NarrowEnds`), and it's widened again in steps of 0.05 mm to what fits.
- One route, one record: its first and last tracks may be narrower than `LaidRoute::width`. So taking up, re-routing, Improve and undo take all of it, and an older eCad reads it. `record_again` counts a narrow end and the track it runs into as one leg.
- Re-flow keeps the way round and the vias (`neck::along_again`), and a route moved into a tight place may gain a narrow end (`neck::afresh`).
- PathFinder tries those its rounds found no way for once more at the end, and `Going::Never` leaves out nets that may narrow, or Route could drop it too soon.
- `narrow_ends` on nets, built-in classes and the drawing's own (**saved**, drawing revision 1): yes unless it says no. Never for a differential pair. In the net card (**At pads**), the Rules card, and the API (`narrow_ends`, `narrow_to`).
- Design Check accepts an allowed narrow end. On a supply net (by class or by name) with no current set it warns, saying to set the current.
- Tests: `tests/narrow_ends.rs`, `tests/format.rs`, `rules/mod.rs`, `ecad-api/tests/editing_schematic.rs`. `tests/pathfinder_left_out.rs` turns it off, as a net that may narrow isn't given up on.
- Measured off → on, connections open and boards clean, no new board breaking rules anywhere:
  - `core` (51 boards; `sizif128` is always stopped at the limit): Route 769 → 617, clean 16 → 16, CPU 1.10; PathFinder 941 → 721, clean 7 → 7.
  - `train`: Route 2808 → 2452, clean 51 → 53, CPU 1.18; PathFinder 6650 → 5928, clean 25 → 28.
  - `held-out` (looks 3 and 4 in `tuning.md`): Route 1524 → 1442 but clean 23 → 22, which fails the rule for keeping a value; PathFinder 2912 → 2782, clean 14 → 14.
- Worse on `core` with Route: `sc14cvmdect-devboard` 3 → 5, `power` 7 → 8, `ghoul` 60 → 64. Not looked into. Likely a connection that takes a narrow end is no longer one rip-up makes room for, and sits in another's way.
- PathFinder on `16Ch-Sensor-Hub` takes 557 s (534 before), nearly all of it filling its pours again after each route, so it went past `train`'s limit. Given longer it leaves 49 open, not 60.
- `baseline.json` is an EC2 run of five routers from before this, and wasn't written again.
- The net card's and Rules card's new controls weren't seen in the running app.

### 2026-12-23 — Narrow ends only after rip-up

- Laid in turn, a narrow end took room a later connection needed, and never had room made for it, as it hadn't failed. That's why a few boards got worse with them. Now a way does all it can at full width, rip-up too, and only then tries those still open with narrow ends (`rip_up::Pass::narrow`, `Steer::full_width`). Nothing laid is lost to one, so a way can't leave more open than with none.
- In Route only the rip-up twin of each way has them; Improve's rip-up has them last too, and so does each rollout of Tree search. PathFinder did already. Suggest and Bus still take connections in turn.
- Route, no narrow ends → these, no board breaking rules:
  - `core` (51 boards): 769 → 626 open (617 in turn), clean 16 → 16, open ratio 0.836, time 1.15. No board worse; `power` 7 → 6 and `sc14cvmdect-devboard` 3 → 2, which were 8 and 5 in turn.
  - `train` (the 166 finished both times in 600 s): 2609 → 2301 open (2278 in turn), clean 51 → 54 (53 in turn), open ratio 0.885, time 1.10. One board worse, `OtterCastAudioV2` 67 → 68, stopped by its steps both times. `ghoul` and `kharon386_main_42508b` went past 600 s with other work on the laptop; given 1,200 s they took about 305 s each and left 59 (60) and 127 (139).
- Tried and dropped: one more rip-up after, with narrow ends allowed. On 23 boards of `quick` 171 open, not 180, but 1.37 times the CPU, over the limit of 1.25.
- Not run on `held-out` again: look 3 there is what pointed to this, so it's no longer a fair test of it.
- No saved field.
- Tests: `tests/narrow_ends.rs` (rip-up makes room first; only the rip-up ways narrow). `tests/mcts.rs` and `tests/rip_up.rs` count tries at full width only.

### 2026-12-23 — Vias that couldn't be selected

- With a track selected, a press on the via at its end took hold of the track's corner, and Delete then took the track. The via is picked now (`SheetView::board_via_at`, `press_selected_track`).
- A via in a pad always gave its footprint. A second click there, let go without a drag, picks the via (`via_in_pad`); dragging still moves the footprint.
- No saved field.
- Tests: `sheet_view/edit_tests.rs` (`a_via_is_picked_and_deleted_with_its_track_selected`, `a_second_click_picks_the_via_in_a_pad`).

### 2026-12-23 — Tidying the code's structure

- Nothing routes, checks or saves differently, but for the two changes to the editor below.
- Routing's shared types left `suggest/`, so `engine`, `laid`, `shove` and `route` no longer use it: `request/` has `Request`, `Setup` and `Why` (`diagnose`), `engine/` has `cost.rs`, `neck.rs`, `overlap.rs` and `along.rs`. `suggest` still gives them out under the old names.
- `ecad-eval`'s `main.rs` is split: `flags.rs`, `corpus.rs`, `system.rs`, and a file per command in `commands/`.
- `polygon_contains`, `segment_distance` and `path_length` are in `geometry.rs`, in place of copies.
- Long functions split: Design Check (`design_check::Sheets`), copper's groups (`board_copper/join.rs`), PathFinder (`negotiate::Talks`), Bus (`bus::Work`), and the editor's `render` (`sheet_view/canvas_scene.rs`).
- `SheetView::edit` makes an edit as one undo step, for the 45 or so edits that took a step and dropped it when nothing changed. **Changed:** such an edit used to lose the steps to redo and mark the drawing unsaved; now it leaves both. Drags, and edits that always change something, still call `push_undo`.
- `SheetView`'s state is grouped, 166 fields to 114: `Tool` (the tool in hand, with its corners), `Viewport`, `OpenCards`, `LibraryPanel`, `DraftSettings`.
- **Changed:** there's one tool at a time. W with the Via tool on, say, left both on. Taking one up puts the last away; Pan still leaves a board tool in hand, to go on after. Opening another drawing puts any tool away.
- No saved field.
- Tests: `sheet_view/edit_tests.rs` (`an_edit_that_changes_nothing_leaves_redo_and_the_saved_mark`, `taking_up_a_tool_puts_the_last_away`), `sheet_view/tool.rs`. `ecad-eval cases --steps 200` gave the same 310 results before and after, times aside.

### 2026-12-23 — Delete All Tracks and Vias works again

- The tidying before this cut the lines that did the deleting from `SheetView::delete_all_copper`, so it asked and then did nothing. They're back, through `edit`. Every other edit the tidying touched was compared with how it was before; none had lost anything.
- No saved field.
- Tests: `sheet_view/edit_tests.rs` (`deleting_all_copper_is_one_step`).

### 2026-12-23 — Route goes on while the view moves, and is drawn as it goes

- Zooming or panning during a Route run dropped it a second or so later. Autosave wrote the view into the drawing, which gave it a new identity, as an edit does. Now only the copy that's saved has the live view (`SheetView::drawing_to_save`), and `view_saved` is the view last saved. So Suggest's ghosts stay too, and connections, pours and Check aren't worked out again after each move.
- A save can also put the footprints the board uses into the drawing. Route and Suggest do that before they start (`keep_footprints`), so a save during a run changes nothing.
- While Route runs, the board shows it (`SheetView::routes_shown`): the first way's connections as each is laid (`Event::Laid`, `Job::laying`), then the best way found so far. They can't be clicked or laid until it ends or is stopped. ■ leaves the best way shown. Before the first way is whole, there's none to leave.
- What's routed is the same: the crew only tells of each connection laid.
- Improve doesn't draw its best board as it goes.
- No saved field.
- Tests: `candidates_card/tests.rs` (`moving_the_view_and_saving_it_leaves_the_run_going`, `the_run_is_drawn_as_it_goes`), `suggest/job/tests.rs` (`the_first_way_can_be_seen_growing`).

### 2026-12-23 — No flash of connections while pours refill, and Swap all

- After an edit, a swap say, connections made through a pour on another layer showed as unrouted until the refill landed: with no fills to go by, a pour joins only its net's pads on its own layer, not vias. Now the last fills count until then (`SheetView::standing_fills`), in the ratsnest and in Design Check (`fills_to_check`). A pour whose net or layer changed doesn't stand in.
- A pad that has just been put on a pour's net can still show as unrouted until the refill, as the last fill keeps clear of it.
- On 36Keys routed, with a ground and a supply pour, the first swap listed showed 26 connections to route and then 6; now 6 at once.
- **Swap all**, beside Swaps in the Connections card and in Cmd-K (`suggest::swap_all`, `SheetView::start_swap_all`): makes the best swap over and over until none is left, on a background thread, as one undo.
- Swaps that delete tracks go in rounds: swapped until none is left, what they opened routed again every way, and kept only if the whole board scores better, as Improve scores it; else the swaps are tried one at a time and the first that's better is kept. Swapping and routing until none is listed never ends: on 36Keys 20 swaps were listed, then after each round 7, 7, 11, 12, 31, and the board got worse from the second.
- Copper drawn or changed by hand, and nets with a pair or a length to keep, stay, as in Improve.
- 36Keys unrouted: 9 swaps, 37 crossings to 18, in 54 ms. Routed: 3 swaps, 1386 mm to 1382, 187 bends to 178, in 5.5 s; pressed again, nothing changes.
- The Connections card said "Length -0" with nothing left to route.
- No saved field. Not in the server's commands.
- Tests: `sheet_view/edit_tests.rs` (`a_refill_leaves_pads_joined_through_a_pour`, `swap_all_is_one_step`), `tests/swaps.rs` (`swap_all_leaves_no_swap_that_deletes_nothing`, `swap_all_leaves_tracks_drawn_by_hand`, `swap_all_swaps_routed_pins_and_routes_them_again`).

### 2026-12-23 — Lay when done

- **Lay when done**, a box under the Route button (and `toggle-lay-when-done` in Cmd-K): a Route run that gets to its end lays its best way itself, as one undo, instead of waiting for Lay (`SheetView::candidates_done`). Off by default; kept in `lay-when-done.txt` in the state folder (`lay_when_done.rs`).
- It lays nothing when the run is stopped (it does once resumed to the end), when the board changed meanwhile, or when the best way breaks a rule: that one stays as ghosts, and the card says so.
- Improve still waits for Keep.
- No saved field.
- Tests: `sheet_view/candidates_card/tests.rs` (`lay_when_done_lays_at_the_end_only`, `lay_when_done_leaves_a_board_changed_meanwhile`), `lay_when_done.rs`.

### 2026-12-23 — The swap list shows Swap all at work

- Swap all only said "Swapping…" in the toolbar, and what it did in a grey line, so on a routed board it looked as if it did nothing. Now the Swaps list follows it: the swap it's on highlighted, those done gone from the top, a line above saying which of how many and how many are kept, **Stop** in place of the button, and the result under the heading (`swap_card.rs`: `swaps_at_work`, `stage_text`, `swap_noted`).
- `suggest::swap_all` tells where it's got to (`SwapStage`, `SwapDoing`).
- No saved field.
- Tests: `tests/swaps.rs` (`swap_all_swaps_routed_pins_and_routes_them_again`, the stages told).

### 2026-12-24 — Building without Xcode

- `make app` failed with "metal shader compilation failed" once Xcode was uninstalled and macOS updated: GPUI's build compiled its shaders with `xcrun metal`, which the Command Line Tools lack. `gpui_platform` now has `runtime_shaders` on (root `Cargo.toml`), so macOS compiles the shaders when eCad starts, and no build needs `metal` or Xcode any more (the 2026-12-18 note that `test-support` needs it no longer holds).
- No saved field.
- Tests: none new; `make app` built with only the Command Line Tools, and the app opened a copy of 36Keys and drew its board and sheet.

### 2026-12-24 — Vias in pads, and the routing options at the top

- **Vias in pads**, a row of two icons: the router may put a via in a pad of its own net, as before, or keeps them beside pads. `Board::vias_in_pads`, on unless saved as `false`; carried by `BoardCopper::vias_in_pads` and asked in one place, `Router::via_needs`, so both engines, PathFinder, pushing, pour stubs and the via joining overlapping pads all keep to it. A pushed via (`Router::in_barred_pad`) and stitching suggestions (`BoardCopper::bars_via`) do too. Vias placed by hand don't.
- Topological only tried a via in the middle of a triangle or of an end pad, so with pads barred it went 25 mm round for two stacked pads. It now also tries the places just beside the end pads (`topo::search::beside_pads`), only when vias are kept out of pads: with them allowed nothing about routing changed, so the eval wasn't run.
- 36Keys with its tracks and vias taken off, Shortest first (74 connections, all routed each time): Topological 1417 mm and 85 vias (43 touching a pad) with vias in pads, 1525 mm and 95 (none) without; Maze 1375 mm and 70 (31), 1411 mm and 92 (none).
- The Connections card's **Options** (was Advanced, at the bottom) are at its top and open to begin with: Track angles, Engine, Push aside (icons now, not a check box), Vias in pads and Show, their icons in line (`engine_row::option_row`, `SEGMENT_PAD`). Whether they're open is saved in the drawing's view (`Cards::routing_options`).
- A drawing left on Route opened again on Layers: the view kept only the old tabs' names, and Route, Pours and Cost all fold onto Board. It now keeps the panel's own id too (`ViewState::activity`, `Activity::opened`).
- Drawing revision 2 (of version 3). `toggle-vias-in-pads` in Cmd-K. Not in the server's commands, but it routes by what the drawing says.
- Tests: `tests/stacked_pads.rs` (`with_vias_kept_out_of_pads_the_via_goes_beside_them`), `tests/pour_link.rs` (`a_pad_boxed_in_takes_a_via_in_the_pad`), `tests/format.rs` (`revision_two_of_version_three_keeps_vias_out_of_pads`, `a_view_from_before_the_routing_options_has_them_open`), `sheet_view/edit_tests.rs` (`keeping_vias_out_of_pads_is_one_undo`, `the_route_panel_opens_as_it_was_left`), `activity.rs` (`a_saved_activity_opens_again`).

### 2026-12-24 — Options in a card of its own

- Folding **Connections** in the Route activity hid **Options** too, as they were inside it. Options is now a card of its own above Connections (`SheetView::routing_options_card`), and each folds by itself.
- No saved field: `Cards::routing_options` still says whether it's open.
- Tests: none new.

### 2026-12-24 — Breeding: G4 passes on `core` and a sample of `train`

- `breed` against `improve-more`, both read at 3 × Improve's CPU, pin swaps on: open ratio 0.892, 0.867 and 0.882 with the three seeds (0.95 asked), 29, 31 and 29 boards clean against 25, quality ratio 0.952 to 0.958, none failed or breaking a rule. 46 boards; the numbers and the worse boards are in `docs/breeding_plan.md`, G4.
- In connections it's 16 to 22 of the 261 open, mostly boards that were nearly done; at Improve's own time it's no better.
- Run on EC2 by `scripts/aws/breeding_g4.sh`. Spot lost three boxes, so `eval_ec2.sh --script` can now be resumed and sets up detached from the ssh, and an on-demand box finished it.
- `train` was sampled, not run whole: 30 boards drawn by a fixed seed before the run, one seed of breeding, on the laptop. Open ratio 0.891 on 27 of them, 15 clean against 13, quality ratio 0.988, no board with more open. `breeding_g4.sh` takes `ONLY`, `SEEDS`, `JOBS` and `LIMIT` for it.
- `held-out` is still to do; the app and server are unchanged.
- No saved field. No Rust changed.
- Tests: none new.

### 2026-12-24 — Only swaps that make the whole board better are listed

- The Swaps list went by straight lines, a routed pin scored as though unrouted, so many swaps left the board worse once routed again: on 36Keys 3 of the 6 listed, on a copy with other routes 13 of 20. Now each is first tried on a copy of the board and what it opens routed again every way, and it's listed only if the whole board scores better, as Swap all judges (`improve/worth.rs`). A swap of pins not routed yet must break no more rules, and improve the ratsnest once the pours follow the nets.
- The app checks them in the background (`sheet_view/swap_trial.rs`), about 0.25 s each on 36Keys, once the board has been still 0.4 s, until five are found; a change stops it. The list fills in as it goes.
- A row's Route button lays the routes the swap was judged by, with the swap as one undo. Before, it routed again with one engine, which could come out worse.
- The server's `swaps` lists only those too. It says how many there were (`suggested`) and how many it tried (`checked`): a call holds the whole API, so it stops after 20 s, and the next call on the session carries on (`copper::judged`, kept in the session's `Worked`).
- The app and the server share it in core: `suggest::SwapsJudged` is how far down the list the judging has got and what it kept, stopped and carried on with; `Worthy::make` makes a swap and lays its routes. The server's `swap_pins` takes `lay` to do that in one undo step, and is refused if the board would be no better.
- No saved field.
- Tests: `tests/swaps.rs` (`a_swap_that_leaves_the_board_worse_isnt_worthy`, `a_swap_of_pins_not_routed_is_worthy_with_nothing_to_lay`), `sheet_view/edit_tests.rs` (`swaps_are_checked_then_made_as_one_undo`), `ecad-api` `tests/editing.rs` (`a_swap_that_leaves_the_board_worse_isnt_listed`), `copper.rs` (`swaps_out_of_time_are_carried_on_with`).

### 2026-12-24 — Breeding: G4 passes on `held-out`

- The one look at `held-out` (look 5 in `crates/ecad-eval/tuning.md`): `breed` against `improve-more` at 3 × Improve's CPU has an open ratio of 0.839, 0.828 and 0.831 with the three seeds (0.95 asked), 33, 34 and 34 boards clean against 28, quality ratio 0.991 to 0.996, none failed or breaking a rule. So G4 passes, and G5, the app, is next.
- On 50 of the 59 boards: Improve didn't finish the other nine in 25 minutes. At Improve's own time breeding is no better.
- For G5: plain Improve routed one board whole (`southerly_ca3258`) that breeding didn't with any seed, so the app should start from the board it's given and never hand back a worse one.
- Run at `a26527e`, before "List only swaps that make the whole board better". The app and server are unchanged.
- No saved field. No Rust changed.
- Tests: none new.

### 2026-12-24 — One via for two routes to a pad

- Two routes to one pad each put a via beside it: a via was reused only when it was in the pad. Now a route that has vias is also tried to a via already joined to either end pad, and kept there when it has fewer vias and costs less (`engine/share.rs`, called by `route_along`, so by every tool but those following a guide; PathFinder's ways through `engine::share_vias`).
- What's joined to a pad is asked of the copper (`BoardCopper::touch`), as a router grown through a run doesn't join the groups at a route's two ends. Room PathFinder only holds is marked (`Router::hold`), so no route ends at it.
- A route ending at another's via would come loose if that one were taken up: rip-up and tree search take both (`rip_up::leaning`), and Re-route keeps the old copper if the new way would leave the other loose. A route whose end is a via starts on all its layers when laid again (`request::end_layers`). Deleting the route with the via leaves the other open, and the ratsnest shows it.
- 36Keys, a copy with its copper taken off, all 74 routed and clean before and after: Topological 94 → 69 vias, Maze 91 → 58, PathFinder 93 → 65, Route 93 → 67. Route's length went 1408 → 1473 mm, so its quality is a little worse (1547 → 1573 mm with vias weighed): the score picked another way for its worst detour, which is a 0.16 mm hop between stacked pads.
- The cases are the same for all four. `quick` on the laptop was still running when this was committed. On the 8 or 9 boards both sides had finished, none breaking a rule, before → after: Topological open 439 → 417 (ratio 0.940), vias 862 → 799; Maze 322 → 320 (0.992), 964 → 900; PathFinder 215 → 225 (1.068), 990 → 927; Route 180 → 181 (1.117), 1391 → 1107. CPU time is the same. PathFinder's and Route's worse boards (`moco-rd501`, `ESP-Hiro`, `sc14cvmdect-devboard`) are not looked at yet, and `core` hasn't been run.
- No saved field.
- Tests: `tests/doubled_vias.rs` (`two_routes_to_one_pad_share_a_via_outside_it`, `laying_a_route_again_never_leaves_one_at_its_via_loose`, `a_shared_via_joins_the_right_one_of_two_stacked_pads`), `suggest/tests.rs` (`a_route_ending_at_a_taken_up_routes_via_goes_with_it`).

### 2026-12-24 — PathFinder keeps its own ways

- The full `quick` run (26 boards; `zx-sizif-128` is killed before and after) showed PathFinder worse for ending its routes at shared vias: open 390 → 415, 12 boards worse and 3 better. Its ways are settled together, and one laid elsewhere takes room the others were settled round. So they're left as they are, and `engine::share_vias` is gone; only a connection PathFinder hands to Maze may still end at a shared via.
- `quick` against the commit before vias were shared, before → after. PathFinder: open 390 → 385, 1,714 → 1,707 vias. Topological: 670 → 639 (ratio 0.922), 1,918 → 1,754. Maze: 523 → 517 (1.015), 1,925 → 1,839. Route: 346 → 347 (1.003), 2,628 → 2,323 vias and 42,808 → 41,751 mm; 6 boards better and 5 worse. CPU time no higher for any.
- Rules broken: none, but for one by Maze on `Z280-SBC` (copper too close), which it didn't break before. Route, which tries Maze too, breaks none there.
- 36Keys: PathFinder is back to 93 vias; Route is 67 as before.
- `core` hasn't been run, nor `baseline.json` written again.
- No saved field.
- Tests: none new.

### 2026-12-24 — A via moves to its pad's middle only if the way on is clear

- `laid::vias_to_pads` moves a via that lands off-centre on an end pad to the pad's middle. It checked that the via fits there, but not that the leg on the via's other layer still had a clear way from its new start: with another net's track between the two spots, that leg crossed it. Now the via stays where the search put it unless the moved leg is clear of copper and the board's edge.
- This was Maze's broken rule on `Z280-SBC`, and also its known crossings on `fanpico`, `BLDCM-Power` and `planted40.dense-1`: all four now break none, with as many connections routed. The item is off `docs/evals.md`'s list.
- `quick` (26 boards, four routers): the copper is the same but on `Z280-SBC`, where Maze goes from 1 broken rule to 0 (56 open both ways) and Route from 46 open to 41. No router breaks a rule on any board. Route in all: 347 → 342 open, 2,323 → 2,326 vias.
- `cases`: `planted40.dense-1` by Maze is now clean; no other result changes.
- `core` hasn't been run, nor `baseline.json` written again.
- No saved field.
- Tests: `laid/tests.rs` (`a_via_on_an_end_pad_moves_to_its_middle_only_if_the_way_on_stays_clear`).

### 2026-12-24 — Improve, Quick or Thorough

- **Improve** has a choice under its button: **Quick**, as before, or **Thorough**, which breeds boards (G5 of `docs/breeding_plan.md`). Thorough does what Quick does, routes the board afresh every way, then breeds from the best of all those (`suggest::thorough`, `improve/thorough.rs`), so it never ends worse than its first part. The card says which part it's at. Kept in `improve-effort.txt` in the state folder; `toggle-improve-effort` in Cmd-K. The server's `improve` takes `effort`.
- Stopped, a thorough run carries on where it was: `job::Work` has a `Kept`, what a job needs to carry on beyond what it shows, and for Improve that's `Progress`, handed over after every child. `Breed` takes boards to start from (`Start`) rather than Route's ways.
- On 17 of `core`'s smaller boards (`thorough` in the eval, `g5-try`): 22 connections open against Quick's 26, none with more; boards whole both ways 3.8% better by length and vias. About 5½ times the CPU, but under twice the time on 12 cores.
- `baseline.json` hasn't been written again.
- No saved field.
- Tests: `improve/tests.rs` (`a_thorough_run_stopped_anywhere_carries_on`, `a_board_with_nothing_the_router_may_take_up_comes_back_as_it_was`), `job/improve/tests.rs` (`a_thorough_job_says_what_it_is_at_and_carries_on_from_there`), `improve_card/tests.rs` (`thorough_says_what_it_is_at_and_is_kept_the_same_way`), `improve_effort.rs`, `ecad-api` `tests/routing.rs` (`improving_thoroughly_takes_more_steps_and_routes_it_all`).

### 2026-12-24 — Improve shows its best board as it runs

- While **Improve** or **Shorten Tracks** runs, and until it's kept or put away, the canvas draws the best board so far in place of the drawing's: tracks, vias, pours, teardrops, ratsnest and the picked net (`improve_card/better.rs`, `SheetView::better_shown`, read by `canvas_scene.rs`). Before, only the card's figures changed.
- Its pours and connections are worked out on a background thread, one board at a time, so boards found faster than that are passed over for the latest.
- The drawing doesn't change until Keep, and clicks still go by it. While a track is being routed by hand the drawing's own board shows.
- No saved field.
- Tests: `improve_card/tests.rs` (`the_canvas_shows_the_better_board_until_its_put_away`, `a_better_board_found_while_one_is_shown_takes_its_place`).

### 2026-12-24 — Re-route to match the options

- The Options card has **Re-route … to match** when routes laid earlier don't go by the options now: a via in a pad with vias kept out, or a piece off 0/45/90° on a net kept to those. It lays just those again, as one undo (`suggest::Rematch`, `suggest/rematch.rs`; `sheet_view/rematch_row.rs`; `reroute-to-match` in Cmd-K). An option loosened (`Loosened`, kept in the view, not saved) offers the routes it might shorten, once; only a better way is kept, a via beside a pad counting 0.5 mm worse than one in it.
- Routes meeting at a via move together. What a group taken up leaves open is routed pad to pad, and the group goes back if that fails or leaves more open on the whole board, pours filled as they really are. Groups are looked for afresh after each, as one may be laid to a via the next is to move.
- Vias joining pads with no track (back to back, or a pad over a pour) have no route record, so one in a pad counts as the router's unless a hand-drawn track meets it.
- **Re-route** on one track kept a cheaper old way even when it went against the options, so it never moved a via out of a pad. It does now (`rematch::breaks_options`).
- On copies of 36Keys, turning vias in pads off: 15 in pads → 3 (two met by hand-drawn tracks, one with no other way), and 34 → 0 on the partial one; none left open, no rule broken, 1 to 3 s.
- It doesn't trim dead copper after, as Re-route does: whole routes are taken up, so none leaves a dead end.
- The eval wasn't run: Route, Improve and the engines are unchanged.
- No saved field.
- Tests: `tests/rematch.rs`, `edit_tests.rs` (`routes_are_laid_again_to_match_the_options_as_one_undo`).

### 2026-12-24 — Trim keeps copper joined by overlap

- **Trim Dead Copper** (and Re-route and Fix faulty, which trim after) could take away copper in use. The board joins copper that overlaps, but Trim only saw a track meet something at a corner. On 36Keys the via by U2.19 is on the middle of the inner track from SW9.2, 0.11 mm off its line, so Trim took the track for a dead end and left the connection open.
- A track now also meets a via, pad or track it's joined to where their copper overlaps with no corner there, at the point it comes nearest (`trim::overlaps`, `nearest_place`); a via counts such tracks, and pads its ring is on. Two vias too close aren't merged when that would leave a track loose from one's ring.
- No saved field.
- Tests: `tests/trim_overlaps.rs`.

### 2026-12-24 — Improve's effort as icons

- **Quick** and **Thorough** are dials, a quarter and three quarters full (`Icon::EffortQuick`, `Icon::EffortThorough`), named in their tooltips. They stand beside the **Improve** button on a row of its own in the Connections card, under Route's (`SheetView::improve_row`), with no "Improve" label. The button takes the width of an option's name (`engine_row::NAME_W`), so the dials line up with the Options card's icons.
- No saved field.
- Tests: none new; how it looks was checked in the app.

### 2026-12-24 — Improve's result is harder to lose

- While **Improve** or **Shorten Tracks** runs, and until its board is kept or put away, the Connections card doesn't show Swaps, Nudges, Fix faulty, Sketch or Paint layer: each changes the board, which drops the result, and they stood just under **Keep**. Swaps to review, the card below, lists its swaps without their ticks for the same reason. A Swap all going keeps its Stop, and a Sketch or suggestions already there stay.
- Any other change to the drawing still drops it, but the card now says so, after whatever the change itself said (`SheetView::check_improving`, `improve_card::dropped_note`).
- Stopped, its button says **Resume** with no percent. Stopping goes back to the last board kept, so "Improving 2%" became "Resume 0%", as if work were lost.
- Route's button says "Route 2" for the connections selected, not "Route 2 selected", which was cut off.
- No saved field.
- Tests: `improve_card/tests.rs` (`an_edit_that_drops_a_better_board_says_so_after_its_own_note`, `a_save_leaves_it_running_and_an_edit_drops_it`).

### 2026-12-24 — No cost line in the Connections card

- The Connections card's "To make: ×2.5 · 3–4 days · …" line is gone (`cost_line`): it didn't say what the figures were relative to. The **Cost and lead time** card, in the Cost activity, has them with that explained.
- No saved field.
- Tests: none new; the figures' own are in `ecad-core/tests/cost.rs`.

### 2026-12-24 — The Route panel, tidied

- **Re-route … to match** is dimmed, and does nothing, while Improve or Route's list is up; it was hidden, so everything below jumped (`rematch_row`).
- A line under the **Engine** row says Route tries every engine and the other tools use the one chosen.
- A connection between two pads of one name says which is which, by face, else by place as the board is seen: "SW6.2 top → bottom" (`connections_panel::ends_text`).
- With nothing left to route the Connections card leaves out To route, Crossings and Length, all 0.
- Route, Resume and Stop have the same size of text as the buttons beside them (`candidates_card::route_button`).
- No saved field.
- Tests: `connections_panel.rs` (`pads_of_one_name_are_told_apart`), `edit_tests.rs` (`routes_are_laid_again_to_match_the_options_as_one_undo`).

### 2026-12-24 — How a run is going

- While **Route**, **Improve** or **Shorten Tracks** runs, and until what it found is kept or put away, the Connections card shows how it's going in place of a button that filled up (`sheet_view/run_progress.rs`): a bar for each stage, ticked once over (Thorough has three); a line stepping down at each new best; what's left to route, or the score once all is routed; and how long since it last got better. Improve's percent said little, as its steps are only the most it may take.
- A job notes each new best and when, its stops left out (`suggest::job::Course`, `Job::course`). A thorough run's stage says how much of its own steps it has had (`ImproveJob::stage_part`).
- Its buttons are at the right of its title, **×** first: last, it stood where **Stop** had been, and a double click lost what was found.
- It's the first step towards one Route button with options (what to route, which stage to stop after, what may change).
- No saved field.
- Tests: `run_progress.rs`, `job/improve/tests.rs`, `job/tests.rs`.

### 2026-12-24 — One Route button

- **Route** and **Improve** are one button, with three rows of icons above it (`sheet_view/route_button.rs`): **What** (open connections, selected, whole board), **Stop after** (Route, Improve, Combine) and **May change** (laid routes, pins). They're kept in `route-button.txt` (`route_choice.rs`); `improve-effort.txt` isn't read any more. Quick and Thorough are gone from the app.
- A thorough run goes Route, Improve, Combine (`improve/thorough.rs`); it was Improve, Route, Combine. `Effort::Route` and `Effort::Routed` end after the first and the second. Level in the eval over two seeds: 37 and 38 of 47 boards whole against 36 and 37, 92 and 93 connections open against 90 and 89 ([`breeding_plan.md`](breeding_plan.md), Route first).
- A run can be held to some connections and routes, or to pins as they are (`improve/scope.rs`). Connections are kept as the pads they'd join, as moves change which two pads the ratsnest draws between. With Selected, pins stay: a swap can move nets that aren't.
- Stopping after Route with nothing to take up is still Route's own job, with its ways to choose from, now folded under **Other ways**. The rest run on a copy of the board and are kept as one.
- **Lay when done** keeps what such a run finds, too.
- Improve on its own from the board given is still what the server's `improve` does unless told `thorough`.
- Found by trying it in the app: with the connections picked in the list routed, the button went on to offer the rest of their net, as a pick also lights a pad (`SheetView::selected_pad_net` leaves that pad out); and a board with no tracks had "-0" mm of them.
- No saved field.
- Tests: `route_button/tests.rs`, `route_choice.rs`, `improve/tests.rs` (`only_the_connections_and_routes_picked_are_touched`, `a_scopes_steps_count_only_what_it_may_route`, `routed_ends_after_improve_no_better_than_going_on_to_breed`), `tests/swaps.rs` (`pins_told_to_stay_do_and_the_board_is_still_improved`), `improve_card/tests.rs`.

### 2026-12-25 — Options, Actions, Connections

- The Route activity has every choice in **Options**, every button in a new **Actions** card under it (`sheet_view/route_actions.rs`), and the lists in **Connections**. What, Stop after and May change moved up into Options; Route, how a run is going, Re-route to match, Select none, Fix faulty, Swap all, Sketch, Paint layer and the line saying what came of the last one are in Actions. Actions doesn't fold, and a long list of connections no longer pushes the buttons down. A button for one swap, nudge or length stays on its row.
- **Lay when done** is a row of icons, **When done**: lay it (`Icon::LayDown`) or look first (`Icon::Eye`), still kept in `lay-when-done.txt`.
- Swap all's note shows with the other notes, so `SheetView::swap_noted` is gone.
- Route's icon is a winding track with a longer way over the top, fainter (`Icon::RouteWays`; `icons_actions::faint_shape` is the first part of an icon in a second strength), in place of `Icon::Play`. The line under the Engine row, that Route tries them all, is gone.
- The other actions are icons in one row after Route (`route_actions::action_icon`): `Icon::Rematch` and `Icon::Fix` with a count on the corner, `Icon::SwapPins`, `Icon::Pencil`, `Icon::Paint`, `Icon::SelectNone`. A pad's and the Route tool's cards keep Sketch and Paint layer in words.
- No saved field.

### 2026-12-25 — Route is an icon too

- The Route button is an icon like those after it, with how many connections it would route on its corner; its words ("Route 21", "Route board") are its tooltip's title. `candidates_card::route_button` is gone for `route_actions::action_icon`. With no words all seven actions fit in one row.
- The counts are grey, and of faulty tracks pale red (`activity_bar::count_dot`), as blue and red together drew the eye off the buttons.
- No saved field.

### 2026-12-25 — Trim and Shorten in the Actions card

- Trim Dead Copper and Shorten Tracks moved from the Edit menu to icons in the Actions card (`route_actions::tidy_icons`, `Icon::Trim`, `Icon::Shorten`), as what came of them already showed there; both are still in Cmd-K. They're there when the board has copper, or routes, for them (`can_trim`, `can_shorten`) and not while a run on a copy of the board is listed. Delete All Tracks and Vias… stays in Edit, away from a stray click.
- Eight icons fit in a row; the ninth, Select none, goes under.
- No saved field. Tests: when they're there, in `improve_card/tests.rs`.

### 2026-12-25 — Less text round the Actions buttons

- What came of the last action goes after a few seconds, 4 and a bit more per letter, from when it can first be seen (`note_fade.rs`, `SheetView::time_note`); in the details of a selected track too, which show the same note.
- With nothing to do Route is dimmed and its tooltip says why (`route_button::route_why_not`), where a line stood in its place. That some vias must stay in pads is in the tooltip of Vias in pads.
- No saved field. Tests: `route_button/tests.rs`.

### 2026-12-25 — Connections in tabs, Best of all first

- The Connections card has a tab each for Open, Lengths (when there are any), Swaps and Nudges (`connections_panel::Tab`, `segmented::tabs`), with counts; the three number boxes are a line in its heading (`routability_line`; the boxes stay above a selected footprint's details). Swap all opens the Swaps tab. A swap is one line (`swap_card::swap_text`), the rest in its tooltip.
- A long list scrolls in the card with a bar (`scroll_box.rs`), in place of "Show all". The connections are a `uniform_list`, so only the rows seen are made. The bar can't be dragged.
- Best of all is first in the Engine row (`engine::choices`) and the app's default (`route_engine::chosen`). The core's own default, for the server, the eval and tools that steer, is still Topological.
- No new saved field; `connections_all` is no longer used and written `false`. Tests: `scroll_box.rs`, `edit_tests.rs`, `route_engine.rs`.

### 2026-12-25 — Improve has its own button

- Improve is an icon after Route (`route_button::improve_button`, with Stop after's own `Icon::StopImprove`), and ⌘K's Improve routing is the same: `Effort::Quick`, the search from the board as it is with no Route before it, whatever Stop after says. It keeps to the routes selected, if any (`improve_scope`). Its run is one stage, named Improve.
- May change's pins now matters wherever Route stops, as Improve goes by it.
- The action buttons are 26 px wide, 3 apart, so nine fit in a row.
- No saved field. Tests: `route_button/tests.rs`.

### 2026-12-25 — Board colours, and keeping them when flipped

- The front copper is red and the back blue, as KiCad, LibrePCB, Eagle and most community themes have them, on a dark slate board (`settings::board`). Gold on the grey-green board had a contrast of 1.06 to 1; every copper colour now has 4 to 1 or better. Inner layers are green, violet, orange, teal, pink and olive, picked to be told apart with red-green colour blindness on boards of up to four layers. Through-hole pads and vias are gold, being on every layer.
- Red being the front's, keep-outs are pink, and refused steps, crossings and stuck routes yellow. Ghosts, sketches and a pour's outline that were dark blue are pale, to show on the dark board.
- Pours are filled in a darker shade of their layer's colour (`pour::pour_shade`), so a solid pour on both faces stays dark and the tracks between show.
- What's painted when is `render::board::coats`: by face rather than by part, as one footprint may have pads on both. The near pour used to go over the near face's pads and silkscreen. The active layer's tracks and pads are lifted over the pours, still under the near face's tracks and parts.
- Keep colours when flipped, in the Layers card and Cmd-K: the second line of `layer-look.txt` (`layer_look::LayerLook`); `CopperLook::flipped` is whether the colours are turned over, apart from `from_below`, which is where things are.
- No saved field. Tests: `render/board.rs`, `layer_look.rs`.

### 2026-12-25 — Colour themes for the board

- `board_theme.rs`: `BoardTheme` (eCad, KiCad, Altium, EasyEDA, LibrePCB, Nord) and the `BoardColours` each draws in: board, faces, inner layers, what's plated through, holes and their walls, silkscreen on each face, the other drawing layers, and how dark pours are. The other programs' are from their own defaults. What's the same in every theme (paper, keep-outs, ratsnest, marks) stays in `settings::board`.
- `CopperLook` carries the theme, so everything painted through `BoardToSheet` follows it; footprints in the library, the picker and the arrange sketch do too.
- Chosen from the Colours row of the board's settings (`sheet_view/theme_menu.rs`). Its info panel is `render/theme_sample.rs`, a small board filled and painted by the same code as a real one, so it can't differ from what's chosen.
- eCad's own vias have a dark hole, as a pale one ran into the gold ring. The back's silkscreen has its own colour, turned over with the copper's, and the far face's drawing is half as strong as the near's rather than 0.3, as it was lost under a solid pour.
- Kept in `layer-look.txt` as a `theme` line. No saved field. Tests: `board_theme.rs`, `layer_look.rs`, `render/board.rs`, `render/theme_sample.rs`.

### 2026-12-25 — The other layers in grey

- `LayerMode::Grey`, a fourth choice beside Show, Dim and Hide: the active layer is the only copper in colour. Dimmed copper had a contrast on the board of 1.1 to 1.8; grey has 1.7 to 3.2, in every theme.
- `BoardColours::quiet` gives the grey: as light as the colour is, held within a middle range, as a pure blue would be nearly black. `BoardToSheet`'s `layer_…` methods draw a layer in its colour or grey as `LayerView::greys` says; routes and suggestions being shown keep their colours. What goes through the board keeps its colour, or in a theme with none for it has the active layer's.
- Drawing revision 3 (version 3): the view's `layer_grey`, beside `layer_mode` as `"dim"`, as an app from before can't open a drawing with a mode it doesn't know. Fixture `drawing-v3-r3.json`; tests in `tests/format.rs`, `layer_view.rs`, `board_theme.rs` and `render/board.rs`.
- A drawing opens on the layer it was left on: `apply_view_state` set the active layer but not the tools', which is what `active_layer` goes by, so it opened on the top and greyed the wrong ones. Test in `edit_tests.rs`.
- The Colours menu opens beside its button. Under it, near the window's foot it moved up over the button, and a double click picked the theme it landed on; the names now pass over the second press too.

### 2026-12-25 — The Layers activity laid out as Route's, and a guide to panels

- `docs/panel-design.md`: what makes the Route panel work, as rules for the others: cards that each answer one question, a quiet name then a control on one line, strips of pictures, and hints in tooltips.
- Layers has three cards. View (`view_card.rs`): Others, Copper, From below and Colours, where a switch in the Layers heading, two check boxes and a row of the board's settings were; Others and From below are drawn as two layers, one over the other, in the theme's colours. Layers (`layers_panel.rs`): rows 22 px high as Connections', and an eye's tooltip says what ⌥-click does, for the line that stood above. Board (`board_card.rs`, from `panels.rs`): width and height on one row, and what can't be set here two quiet lines at the foot.
- `option_row` is in `cards.rs` for every panel; `segmented::drop_down` is new; `check_box` had no other use and is gone.
- No saved field: whether View and Board are open isn't kept.

### 2026-12-25 — The Pours activity laid out by the panel guide

- Four cards for one long one (`pours_panel.rs`): View, Actions, Pours (a line each) and the picked pour's settings (`pour_card.rs`), which were in the list for every pour and again in the details on the right. The details no longer have them; clicking a pour's copper opens the activity.
- Actions are icons as Route's: `Look::Off` is a faint one that can't be used, its tooltip saying why. New icons Shape it, Fill the whole board and Stitching vias; the small pictures that stood for Priority, Gap and Spokes are gone, now they have names.
- Past four layers the pour's Layer is a stepper (`segmented::stepped`): there's no room for more beside its name.
- A stitching suggestion holds only for the fills it was worked out from. It used to stay up, rings and all, after the pour's net or layer changed.
- No saved field.

### 2026-12-25 — The PCB's details laid out by the panel guide

- `details_card.rs` has the pieces: a card that folds (which are shut is `OpenCards::details_shut`, not saved), a row with a narrower name as this panel is 280 px wide, X and Y on one row, a layer picked, and the Actions card. The guide has a section on it.
- A footprint's details are in `footprint_details.rs`, from `panels.rs`: its own card, the pad picked, Actions, and last the whole board's routability, which was above them. Free or Locked is Moving, as Position is now X and Y. Numbers have no trailing zeros.
- Tracks and vias (`copper_panel.rs`): the net is in the heading, what can't be changed is at the foot, and a track's corners are a row each. Re-route, Sketch, Paint layer and a piece's Split here and Delete are icons; Re-route is faint, saying why, where the button used to go. New icons `Reroute` and `SplitTrack`.
- The same for several footprints, Arrange (on the schematic too), keep-outs, the footprint drawing tools and what they drew, and pads near holes. The drawing tools' hints are in their buttons' tooltips, so the pad tools, with nothing to set, have no card.
- No saved field.

### 2026-12-25 — eCad runs in a browser, and has its own fonts (W1)

- `make web` builds the app as WebAssembly into `build/web`, and `make serve-web` serves it. It opens a sample drawing; there are no files, menus or threads yet (W2 to W4). What each browser did is in the web plan (in git history).
- Inter and JetBrains Mono are built in on every platform (`fonts.rs`), so the Mac app's text is no longer SF Pro and Menlo. Turned text uses them too, and SVG exports name them first.
- `prompt.rs` asks the app's questions in its window where there's no system dialog: the web and Linux.
- `web_time::Instant` for `std`'s, which panics in a browser, and `topo` works on one thread there.
- Found by using it: the caret read its text style while painting, when a popup's style is gone, so Cmd-K stopped the web version. It's read a step earlier now.
- CI builds the web version on Linux.
- No saved field. Tests: turned text finds every weight, and only GPUI's two font names are answered with fonts.

### 2026-12-25 — A drag no longer joins two nets

- Wires that follow a dragged part bend one at a time, so two could end up along the same column: dragging the sample's J1 made +3V and GND one net. When the drag ends, `follow/apart.rs` works out which net each following wire should be in, and lays any that touches another net a different way. If there's no other way, the drag goes back to where it began.
- A pin, label or wire dropped on a connection still joins it: only the wires that follow are laid again, not what was moved.
- The wire router keeps to the grid and the sample's labels are off it, so ways with up to two corners are tried beside the router's. The one picked is short, with few corners, clear of parts, and leaves its own net in one piece.
- Arrange, tidying the sheet and moving a part by its details get this too, as they use `Follow`. While the drag is going on the wires can still lie over each other.
- No saved field. Tests in `follow/apart/tests.rs`: J1's case, J1 dropped all round, and a pin that should join.

### 2026-12-25 — Routing runs on web workers in a browser (W4)

- The web version is built with shared memory, so GPUI runs our jobs on web workers and the page stays live, with progress and Stop as on the Mac. The site has to send two headers for it; `web/serve.py`, which `make serve-web` now uses, does.
- `ecad-core/src/threads.rs`: a `Team` shares out the work inside a job, where `std::thread::scope` was used. On a desktop that's what it still is. In a browser it claims workers started with the page (`threads/pool.rs`, `workers.rs`) and never waits for more, so work inside work can't get stuck. `threads::lock` is for locks the screen takes too, as a page's thread may not wait.
- Two things in the web's `std` made it slow, found with the browser's profiler: one lock round all memory (`allocator.rs` gives each thread its own stock), and a perfectly rounded `hypot` done in software (`hypot.rs`). A 122-connection board went from 22 s to 7 s; the Mac takes 5.4 s. The numbers are in the web plan (in git history).
- The page says so if the headers are missing, and warns if the browser can only route on the page's own thread.
- The Connections list has ↔ between two parts for ⇄, which Inter hasn't got and a browser drew as a box.
- Routing on the Mac is unchanged. No saved field. Tests: `threads.rs`, `threads/pool.rs`, `allocator.rs`, `hypot.rs`.

### 2026-12-25 — The web version can be published on Cloudflare (W6, in part)

- `make site` makes `build/site` from the web build, with files named after their contents so browsers can keep them, and `make deploy-web` publishes it at `ecad.do.id.au` and checks it. It needs `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. The settings are `web/wrangler.jsonc` and `web/_headers`.
- `.github/workflows/web.yml` does the same from GitHub's Actions tab, by hand.
- First published by hand the same day, from a build made while W2 was under way. No saved field.

### 2026-12-25 — The web version keeps and opens files (W2)

- `ecad_core::disk` is `std::fs` on a desktop, and on the web a map of files (`disk/memory.rs`) that `web_page.rs` and `web/files.js` load from the browser's IndexedDB and write back. Everything the app reads or writes goes through it. A new drawing gets a file at its first autosave.
- `file_dialogs.rs` asks for every file and place to save. On the web, Open lists the drawings kept in the browser or takes a file, Save downloads a copy too, and exports download, several as a zip (`zip::archive`).
- `starter_library::update` brings the starter library in, and later a newer one, without undoing what the user has changed or deleted.
- A drawing open in two tabs shows the changed-outside bar in the second.
- The Mac app does as before. No saved field. Tests: `disk/memory.rs`, `zip.rs`, `starter_library.rs`.

### 2026-12-25 — The web version has menus, and takes text as a browser gives it (W3)

- `menus.rs` holds the menus, and `in_a_page` what a browser can do of them: no New Window, Quit or library folder, and New Drawing instead. `sheet_view/menu_button.rs` drops them down from the toolbar where there's no menu bar (web, Linux, Windows). Cmd-K leaves out the same commands and says Ctrl where that's the key.
- `sheet_view/text_input.rs`: on the web a text field gets its text from the browser, so pasting, accents and emoji work. Keys the app uses don't reach the browser too.
- `SheetView::once_saved` saves the drawing before another takes its place, and asks only if it can't.
- The pin table reads the clipboard async on every platform.
- The Mac app's menus are as before. No saved field. Tests: `menus.rs`, `text_input.rs`, `commands_index.rs`.

### 2026-12-25 — The web version is smaller, and says when it crashes (W5)

- `Cargo.toml` has a `web` profile, which `make web` builds with: all but `ecad-core` and its geometry crates are built for size. 19.5 MB, 4.3 with brotli, and routing is as fast.
- `web/index.html` shows how much has loaded, and tells a phone it needs a larger screen before sending it anything large.
- `web_page::tell_of_crashes` tells the page of a panic on any thread; `web/files.js` saves what it can, says so and offers to load again, or with a new drawing (`web_page::wants_new`).
- `threads::lock` on a page gives up after two seconds if a worker has been lost (`threads::worker_lost`), so the page can say so rather than hang.
- `wasm-opt` isn't tried yet. No saved field. Test: `threads.rs`.

### 2026-12-25 — `wasm-opt` tried on the web version, and not used

- It takes the wasm from 19.5 MB to 18.0, but what a visitor downloads grows by 2 to 3%, and routing is at best about 5% faster. With brotli it's 4.30 MB as built, and 4.41 with `-Os`, `-O2` or `-O3`.
- `make web` is unchanged. No saved field.

### 2026-12-25 — A drawing opens fitted to the window

- Every sheet starts fitted when a drawing is opened, in a new window or the same one, rather than at its saved zoom and pan (`SheetView::open_view_state`). The page, panels and selection still come back.
- Fit, with nothing picked, now shows what's drawn on the sheet and not its border and title block (`content_area`); an empty sheet shows whole. The area is worked out when the fit begins, so editing doesn't move the view.
- Closing a library edit still goes back to the zoom you had (`apply_view_state`), and each sheet keeps its zoom while the drawing is open.
- No saved field: the zoom and pan are still saved, but not used on opening. Tests in `edit_tests.rs`: `a_drawing_opens_fitted_to_the_window`, `fitting_shows_whats_drawn_not_the_title_block`.

### 2026-12-25 — The activity bar greys nothing out

- Greyed labels looked disabled, though a click on one works and switches sides. `SheetView::activity_bar` now draws every label alike, apart from the chosen and floating ones; the tooltip still says which side one is on ("Route (on the board)").
- No saved field. No new tests: only the ink changed.

### 2026-12-25 — The Tidy and History activities are never empty

- Both only said which menu item to choose until it was chosen. Now each has its card whenever it's open.
- **Tidy** lists what tidying the sheet would change (`SheetView::tidy_card`), worked out once per change and not during a drag (`tidy_found`). Its ghosts show only while the activity is open. There's an **Annotate Parts…** button, counting the parts with no number. Cancel is gone, and kinds with nothing to do aren't listed.
- A problem's offered fix now shows before Tidy's ghosts, which would otherwise hide it.
- **History** shows the steps at once, or says there are none yet (`timeline_card`). Saved versions are listed when the card is first drawn, and afresh each time the activity is opened (`list_versions`). Done is gone.
- No saved field. Tests in `edit_tests.rs`: `the_tidy_activity_shows_its_changes_only_while_open`, `the_history_activity_has_a_card_without_the_menu`.

### 2026-12-25 — The server's exports stay in their folder

- `export`'s `name` went into the path as given, so `../x` or a full path wrote outside the server's folders. It must now be a plain name (`export::plain_name`), and each file's place is checked by `Roots::resolve`, links followed.
- **Changed:** a file that's there already is a `conflict` unless `overwrite` is sent, as with `save_as`. Nothing is written if any is refused. Over MCP, `ecad-exports/` is still written over.
- No saved field. Test in `ecad-api/tests/api.rs`: `an_export_stays_in_its_folder_and_replaces_nothing_unasked`.

### 2026-12-25 — Nothing unsaved is left without asking

- On a desktop, New, Open and Import dropped a drawing with no file, and the last second or so of edits to one with a file; Quit and closing the window did too. Now `sheet_view/leaving.rs` saves first (`all_saved`) and asks about what it can't save (`leave`), for `once_saved`, `may_close` and `quit`.
- Logging out or quitting from the Dock can't be asked about, so `autosave_all` runs then: a drawing with no file is still lost.
- Tests have a state folder of their own (`paths::state_dir`), so they never touch the user's recent list.
- No saved field. Tests: `sheet_view/leaving/tests.rs`.

### 2026-12-25 — A text-form drawing stays text however it's opened

- One opened at launch, from Finder or on the command line was compressed by its first autosave: only `load_path` looked at the form. `SheetView::new` does now.
- No saved field. Test in `file_watch/tests.rs`: `a_file_in_the_text_form_is_saved_as_text_again`.

### 2026-12-25 — Files made to use up the stack or memory are refused

- A KiCad file with lists hundreds of thousands deep ran out of stack, which ends the app or the server with no way to catch it. `kicad::parse` now stops at 200 deep.
- `gzip::decompress` stops at 256 MB, so a small file can't unpack until the memory runs out.
- No saved field. Tests in `sexpr.rs` and `gzip.rs`.

### 2026-12-25 — KiCad imports start clean and replace nothing unasked

- A schematic import kept the last drawing's routing job, history branches, tool and text form, as it reset fields by hand. New and both drawing imports now go through `SheetView::show_unsaved`, which uses `clear_for_drawing`.
- Symbols and footprints go in the library through `sheet_view/library_import.rs`: each is written in one step (`fsutil::write_atomic`), and one that would replace a different file asks first (`put_in_library`). A board's footprints are written in one step too; they're named after the board, so aren't asked about.
- No saved field. Tests: `library_import/tests.rs`, and `an_import_leaves_nothing_of_the_drawing_before_it` in `edit_tests.rs`.

### 2026-12-25 — What goes wrong is said in the window

- Failed saves, opens, exports and imports were only logged, which nobody sees from Finder. `sheet_view/messages.rs` has a bar along the bottom for them: `problem` stays until OK, `not_saved` until a save works, and `notice` (how an import went) for a few seconds.
- `problems::tell` is for where there's no window yet: starting up, a file from Finder, an export being written. The window in use shows it when it next draws.
- Exports are written in one step (`fsutil::write_atomic`).
- No saved field. Tests: `messages.rs`.

### 2026-12-25 — One nightly everywhere, and CI on every push to main

- `rust-toolchain.toml` names one day's nightly rather than whichever is newest. The Makefile and both workflows read it from there.
- `build.yml` runs on pushes to main again, checks the formatting too, and drops a run when a newer push comes.
- No saved field, no new tests.

### 2026-12-25 — A licence, a README that's up to date, and a shorter log

- `LICENSE` has the MIT text that `Cargo.toml` already named. The README says what eCad does now: the board, its routers, the web version and the server.
- This log's entries up to 2026-12-19 moved to `progress-log-2026-12-19.md`, as they were.

### 2026-12-25 — Undo doesn't fill the memory on a large board

- Each step is a whole drawing: 355 KB for 36Keys, but 12.6 MB for the corpus's largest board, or 2.5 GB for 200 steps. `history::steps_kept` now keeps as many as fit in about 512 MB (256 in a browser), at least 20 and at most 200. The largest keeps 40; 36Keys still keeps 200.
- `history::size_of` counts what there's much of. It was within 4% on three corpus boards, and 15% on 36Keys.
- No saved field. Test in `history.rs`.

### 2026-12-25 — Autosave doesn't hold up the window

- Putting a drawing in its file's form took 6 ms for 36Keys, but 75 to 150 ms for the corpus's largest boards, on the window's thread a second after each edit. `SheetView::autosave_aside` does it on another thread, and only writes the file (about 5 ms) on the window's.
- `save_turn` tells an autosave that something else was saved or shown while it was got ready, and it's then dropped. A change made meanwhile leaves the drawing unsaved, so it's saved again.
- Save, leaving a drawing and the web version save as before. No saved field. Test in `file_watch/tests.rs`: `an_autosave_got_ready_aside_never_loses_a_later_change`.

### 2026-12-25 — `SheetView`'s state in groups

- 53 of its fields moved into three structs in `state_groups.rs`: `file` (`DrawingFile`: where it's saved and what isn't yet), `pcb` (`BoardView`: what's picked, pointed at and dragged on the board) and `routing` (`Routing`: settings, suggestions and runs). Names lost what the group now says, such as `board_selection`, now `pcb.selection`.
- Nothing works differently. No saved field, no new tests.

### 2026-12-25 — A cut-off eval resumes, and the server's tests pass on x86 Linux

- `ecad-eval run --resume` stopped with an error if the last line of `results.jsonl` was cut short, as when spot takes the box part way through a write. `result::mend_results` now takes that line off before more are added, and its board is routed again. A line that only lacks its newline is kept.
- `read_response` in the server's `tests/http.rs` reads again after a signal. Under Rosetta, 8 to 10 of the 15 tests failed when run at once; the server was fine.
- No saved field. Test in `ecad-eval`'s `tests.rs`: `a_results_file_cut_off_anywhere_can_be_added_to`.

### 2026-12-26 — Linux jobs for our own machines

- `.pipe` describes three jobs for [our own CI platform](https://github.com/daleobrien/programmable-ci-cd-platform) to run on AWS for each push to main and each pull request: the tests and clippy of the crates without a GUI, on x86 and on ARM, and `make web`. It starts nothing until the platform's GitHub App is given this repository.
- `build.yml` is unchanged and runs beside it. Until now no workflow ran the core tests on Linux.
- `ecad-eval cases` isn't a job: it reports, and never fails. The test that fails when a drawn case does worse than `known.txt` is in `ecad-eval`, so both core jobs run it.
- No saved field.

### 2026-12-27 — What a track is electrically

- A selected track has an Electrical card (`sheet_view/electrical_card.rs`): resistance, the current it carries, impedance, inductance, capacitance and delay. `track_electrical::of_track` follows the track in 0.5 mm steps and takes the nearest pour of another net above, below and beside it: microstrip, stripline or coplanar. `ipc::current_for_width` is `width_for_current` the other way round, and half as much on inner layers.
- A drawing doesn't save how its layers are spaced, so `track_electrical::spacing` takes a usual FR-4 stack. The card and `using.md` say it's an estimate.
- The Corners card starts folded, and scrolls past five corners. It used to fill the panel for a routed track.
- No saved field. Tests in `track_electrical.rs` (50 Ω tracks, a stripline against the exact sum), `rules/ipc.rs` and `electrical_card.rs`.

### 2026-12-27 — True arcs in the Gerbers

- `ArcPath` (`arc_path.rs`) is straight pieces and arcs, which `GerberWriter::stroke` and `fill` write as `G01`, `G02` and `G03` with `G75` set. Solid silkscreen circles and arcs (`gerber/path.rs`, `silk_paths`) were 48 short lines each; round-cornered pads, and ovals not square to the board (`rounded_path`), were 24.
- An arc of more than half a turn is cut in two, so none ends where it starts. One too small to see is left out, and one wider than 1 m across its radius is still short lines.
- Still short lines: dashed circles, curves, notched pads, pours and text. The stroke font's own strokes are straight lines, so there were no arcs in it to keep.
- No saved field. Tests in `gerber/mod.rs` read the arcs back from the file.

### 2026-12-27 — Filled silkscreen, and rounded corners

- Filled silkscreen shapes (a pin 1 dot) went to the Gerbers as outlines only. `silk_fill` fills what the board view does. The silk-over-pads check now finds a pad wholly inside one.
- The Board card's Corners row (`Board::round_corners`) makes tracks' bends arcs. `corners::for_board` works them out from the copper, tightening each until none clashes, and leaves sharp those its own net joins. Two tracks meeting end to end share an arc, as KiCad's do, one track to a piece.
- The Gerbers draw them as arcs. Pours, Design Check, teardrops, lengths, the Electrical card and the board view take `Finished::copper`, the arcs cut to lines within a micron. Routing and dragging still use the sharp tracks (`Derived::copper`; `Derived::made` is the rounded).
- Lengthen and Match lengths add what the arcs cut off a meander (`tune_made`).
- Drawing revision 4 of version 3. Tests in `corners.rs`, `tests/corners.rs`, `tests/format.rs` and `gerber/mod.rs`.

### 2026-12-27 — Arcs in the silkscreen's font

- Silkscreen text is drawn with smooth arcs, on the board and in the Gerbers (`G02`, `G03`), for every character. NewStroke has none of its own, so `tools/fit_arcs.py` fits them: it cuts a stroke at its sharp corners, then finds the cheapest run of lines and biarcs between, within 2.5% of a capital's height of the font's lines.
- The converter writes only a table, `gerber/glyphs.rs`; the layout it used to write is `gerber/font.rs`, by hand. `silk_strokes` gives `ArcPath`s, which the board view flattens. Spacing is unchanged: the table keeps each glyph's edges as the font has them.
- No saved field. Tests in `gerber/font.rs` and `gerber/mod.rs`.

### 2026-12-27 — Fewer turns, for no more length

- A track in 45° pieces kept jogs (level, up, level, up) where one bend would do: `band::diagonal::redraw` reaches as far ahead as it can from each corner, and the corners it makes aren't looked at again. `band::fewer_turns` takes out each turn it can between any two corners, where that's clear, no longer and turns no more sharply.
- It's a last pass (`suggest/improve/turns.rs`) over finished routes, against all the copper there is. The board must then break no more rules and have no more open, or the routes at fault stay as they were. Pinned tracks, those at any angle, and nets with a pair or a length to keep aren't touched.
- Jobs hand over boards and ways with it done, and keep them as routed (`Kept`) to carry on from. Suggest and Re-route do it at their end. Shorten Tracks takes the turns out even when it finds nothing shorter. Sketched routes, Swap all, and routes that follow a moved part don't have it.
- Tried first inside the finish, so while routing: 12 to 15% fewer bends too, but one track's way changes what's left for the next. Route finished 14 of the 52 `core` boards, not 17, and 36 of 80 more, not 37.
- Measured as a last pass, against the commit before: 41 `core` boards with four routers, and 17 `quick` boards with Improve (the slowest left out). Of the 181 results none has more open, more vias, more length or a rule broken, 10 have one fewer open (a pour joins up), and bends are down 10 to 14%. An Improve job takes 3 to 6% longer.
- `baseline.json` isn't written again, as it needs a full `core` run.
- No saved field. Tests in `band/tests.rs` and `suggest/improve/tests.rs`.

### 2026-12-27 — PathFinder second on large boards

- Route left PathFinder out with over 200 connections, where it often routes the most. It's now tried there too, second, after the first way (`candidates::ways`), so a run stopped early has it and has a way to show before it. It's dropped, as elsewhere, if the first way is clean or its first round shows it can't route as many. With 200 or fewer it's still last.
- `best.pathfinder_most` is now `best.pathfinder_last` (200), and Tree search has a limit of its own, `best.mcts_most` (200, as before).
- Measured with Route on the 8 `core` boards of over 200 connections that finish (`pf-early-before`, `pf-early-after`, 5,000 steps, M3 Pro): 317 → 271 open, open ratio 0.887, 4 boards better and none worse, no rules broken. CPU 1,742 → 1,723 s in all, with 4 jobs at once in each of two runs and then 8 in one. `zx-multisound` 100 → 80, `Z280-SBC` 41 → 29, `carrier` 33 → 26, `kit-dev-coldfire` 44 → 37.
- The budget stops 6 of the 8, so there PathFinder takes the place of the last ways (Maze's, or Bus). Not run: `train`'s large boards, Improve and Combine, which start from Route's ways, and `baseline.json`.
- No saved field. Tests: `tests/pathfinder_early.rs`.

### 2026-12-27 — Rip-up in a chain, Maze's way out of fine pads, and a slip in a board's edge

- **Rip-up in a chain:** a route taken up that can't be laid again may take up others in its way in turn, up to `rip_up.chain` (12) times a try and none more than twice (`rip_up::Pass::lay_again`); still kept only when all of them route. Before, one such route lost the whole try.
- **Maze eased near its ends:** about half of what rip-up left open on 20 boards had no way even with the board to itself, much of it Maze's alone: its grid tests cell centres, so a fine-pitch pad's only way out, no wider than the track, can lie between two rows. With no way found, Maze now tries once more with cells within `maze.ease_reach` (2 mm) of its ends let be too close by `maze.ease` (0.55) of the pitch (`maze::blocked_eased`); the map still lays exact copper or none. PathFinder isn't eased: with it, open ratio 1.03 and 38% slower.
- **A slip in the edge:** the KiCad importer closes a gap of up to 0.1 mm in `Edge.Cuts` that nothing nearer joins, and says so. `Little_Big_Scroll_6` had one of 0.02 mm, so a slot became its outline and all its pads were off the board: Route left 55 of 55 open, now 1 of 30. One other corpus board, `southerly`, has one. The corpus checks pass.
- Measured with Route, 5,000 steps, M3 Pro, the first two off against on. 24 `core` boards used while working on it (`ease-off`, `mo-chain`): 154 → 135 open, ratio 0.916, 8 better, 1 worse. The other 28 (`rest-off`, `rest-on`): 355 → 348, ratio 0.980, 3 better, 1 worse. No rules broken. CPU 3,824 → 4,799 s, most of it one board: `Mitayi-Pico` took twice as long (632 → 1,266 s) for 22 → 20 open; the rest took 11% more. `zx-sizif-128` is killed at 1,500 s either way.
- Tried and dropped: Improve taking up the routes round an open connection and routing them together with PathFinder (49 → 46 or 47 open on 11 boards, mostly from runs stopped by their budget).
- Not run: `train`, and `baseline.json`. Custom pads as their own shape are in `evals.md`'s Left for later.
- No saved field. Tests: `tests/rip_up.rs`, `engine/tests.rs`, `kicad/board/outline.rs`.

### 2026-12-27 — Pads with an outline of their own

- A pad can have a `polygon`, its copper's own outline (`footprint::Pad::polygon`, on the board `PadSite::polygon`; `PadSite::edges` gives whichever outline a pad has). `size` is then its box and `center` a point on its copper. Everything that uses a pad's shape follows it: what touches what, spacing, routing (the map, the copper index, a via in two pads), pours and their spokes, teardrops, nudges, the Gerbers' copper, mask and paste, the app's drawing and the eval's pictures.
- KiCad's custom pads come in as one (`kicad/custom_pad.rs`): the anchor and its shapes added up (`pad_polygon::union`), curves within 0.005 mm, a hole joined to the outside by a cut of no width, the centre on KiCad's anchor. Before, a board's custom pad was a pad per shape, each a rectangle, and a library footprint's the rectangle round them all. Copper in pieces is still a pad per piece.
- Measured with Route, 5,000 steps, M3 Pro. The solder-jumper boards (`poly-two-before`, `poly-two-after2`): 168 → 212 of 214 routed; `sweep_squared` 18 open → clean, `corax-keyboard` 28 → 2 open. No jumper is shut in: each of their 62 jumper connections routes with the board to itself, so Corax's last two are crowding. `sweep_squared` takes 13 → 33 s of CPU, as it now lays the routes it gave up on. `quick` (`poly-quick-before`, `poly-quick-after2`): open ratio 0.891, 4 boards better (`Z280-SBC` 29 → 24, `BLDCM-MCU` 9 → 6), one worse by a connection, no rules broken, time 1.01. The worse one is `moco-rd501`, 33 → 34: it goes between the two as the pads' curves are drawn finer or coarser, the router lays as many routes (180), and the connection lost is between plain pads away from any custom one. `zx-sizif-128` is killed at 1,500 s either way (its last run wasn't waited for).
- The corpus checks pass, and `ZSWatch-Watch-DevKit` now meets its own rules, so it's off their list of known differences.
- A pad's own clearance isn't needed for these jumpers. Their halves are 0.15 mm apart where the boards want 0.2, but pads of one footprint aren't held to each other, and a track to a half's centre has room at 0.2. It's still in `evals.md`'s Left for later, for the three clean boards that need it.
- Not run: the rest of `core`, `train`, Improve, and `baseline.json`.
- Drawing revision 5 of version 3, footprint revision 2. Tests: `tests/polygon_pads.rs`, `tests/format.rs`, `pad_polygon.rs`.

### 2026-12-27 — Curved custom pads no longer slow the pours

- A pad with an outline of its own was cut from a pour, and from the topological map, as a strip along each of its edges. `carrier` has eight pads of about 157 edges, so each refill cut out over 1,200 strips lying over each other: one fill of its pours took 6.5 s, and Route on it hadn't finished after 80 minutes.
- The pad grown by its gap is now worked out once and kept, for the whole program (`pad_polygon::room_round`, the last 1,024 of them), and both use it. The strips are added up a few neighbours at a time (`pad_polygon::added_up`), which is quicker than all at once.
- The fills are the same: of the 2,054 pours on the 82 corpus boards with custom pads, 1,955 are identical and none has other pieces or islands; the rest move by under 0.0001 µm. Filling them all took 28.6 → 12.0 s.
- `carrier` (5,000 steps, M3 Pro): Suggest with Maze, killed at 100 s → 15.7 s (12.0 s before custom pads had outlines); Route takes 435 s of CPU (305 s before those) and leaves 14 open, where it left 26.
- Also measured, on `carrier` and five more large boards: 10,000 and 20,000 steps give the same routing on the five that finished. They run out of things to try after 6,700 to 10,000 steps, so more steps isn't what they need.
- No saved field. Tests: `pad_polygon.rs`.

### 2026-12-27 — Route mends the pours its tracks cut

- Most of what Route left open on the boards that stuck wasn't a route it failed: on `ghoul` the best way routed 370 of 371 connections and left 58 open. A connection a pour joins at the start isn't asked for, so when a track laid later cut the pour, nothing routed it.
- A way that leaves fewer open than those before it is now mended (`suggest/mend.rs`, `Mender::mend`): the pours are filled, what's open is routed with Maze and rip-up on the board as the way left it, and again, up to `best.mend_rounds` (3) times, while that leaves fewer. It's kept as a way of its own ("… · Mended") when it leaves fewer open. An engine's plain way isn't mended when its rip-up twin is to come. Tree search starts from the ways not mended.
- Only connections asked for, or joined when the run began, are mended: with some picked, the others open are left alone. A mended way's suggestions can so be more than were asked for.
- Mending counts as one way's steps (`MEND_SHARE`), and may take more out of what Tree search leaves; a job's steps done are never shown as more than its total.
- Measured with Route on `core`, 5,000 steps, M3 Pro, both at once (`mend-core-before`, `mend-core-after`): 412 → 183 open on the 51 boards that finish, 29 better and none worse, 19 → 26 with nothing open, no rules broken. CPU 5,366 → 5,855 s (9% more; the most on one board 1.56 times, `zx-multisound`), vias 5,468 → 4,738, length 3% less. `zx-sizif-128` is killed at 1,500 s either way.
- Tried and dropped, on the five boards that stuck most: a way out reserved for each fine-pitch pad (a stub held 0.8 mm out of it until its turn). With mending in each, Maze left 166 open with none reserved, 152 with one for every fine pad and 162 with one for only the pads that got stuck; the topological engine 196, 186 and 188. The usual ways, mended, left 105. One with a via beside the pad wasn't tried.
- Not run: `train`, Improve and Combine, which start from Route's ways, and `baseline.json`.
- No saved field. Tests: `suggest/mend.rs`, and `tests/pathfinder_left_out.rs` for the steps.

### 2026-12-27 — Stubs to a pour go on its layer, and boards of many pours route sooner

- What Route still left open on `core` was sorted by cause (178 connections on 24 boards): 112 blocked by other copper, mostly beside a pad; 51 that neither engine routes on the empty board, mostly at fine-pitch pads; 15 that could be routed but stayed open.
- Most of the 15 were a bug: a through-hole pad reaching a pour needs no via, but its stub went on the pad's first layer, not the pour's, so it joined nothing and was counted as routed. The stub now goes on the pour's layer (`suggest/pour_link.rs`, `End::stub`).
- Boards with hundreds of small pours spent nearly all of a run filling them and grouping copper. A fill now leaves out what's too far from its pour before making its shape (`Near`), keeps each pour's area while its outline and the board's stay the same (`FillMemo`), and takes the room round a higher pour from the outlines kept in `pad_polygon.rs` (8,192 kept, was 1,024). Copper is grouped with each item's box worked out once, and pieces of fill compared by their filed edges (`board_copper.rs`, `FiledPiece`).
- On all 235 corpus boards the copper's groups are the same, and pours differ by at most 1.3e-7 mm along their edges.
- Measured with Route on `core`, 5,000 steps, M3 Pro, one run after the other. Speed alone (`mend-core-after` → `fast-core`): the same copper on all 51 boards that finished, CPU 5,855 → 4,332 s; `Mitayi-Pico` 1,329 → 203 s; `zx-sizif-128`, killed at 1,500 s before, finishes in 1,303 s. The stub (`fast-core` → `stub-core`), 52 boards: 211 → 178 open, 8 better and none worse, 26 → 29 with nothing open, no rules broken, CPU 5,635 → 5,379 s.
- Not run: `train`, Improve and Combine, and `baseline.json`.
- No saved field. Test: `tests/pour_link.rs`, a through-hole pad beside a pour on the bottom.

### 2026-12-27 — Fine-pitch pads: narrow hops and exact fits

- 51 connections left open on `core` had no way even on the empty board, mostly at fine-pitch pads. Most did fit at a width their nets may narrow to:
  - About 31 were hops too short for what narrow ends asked, full width somewhere between. A hop that's all near a tight pad is now narrow all the way, as wide as fits, up to `narrow.reach` (3 mm) for each end too tight for the full width (`engine/neck.rs`, `narrow_all_the_way`). With room at both pads it isn't narrowed: the case `impossible.shut` holds it to that.
  - 19, all at one chip on `zx-multisound`, had a gap exactly as wide as a 0.2 mm track needs, which rounding shut. Copper is now let off 5e-7 mm of the room it needs where free space is worked out, half what the rules let by (`topo/space.rs`, `ROUNDING`).
- On the empty board 9 of the 51 are left: 8 that would be narrow for too long or whose full width finds no way, and `RESET` on `laptop__keyboard`, with no way at any width tried.
- Measured with Route on `core`, 5,000 steps, M3 Pro (`stub-core` → `fine-core`), 52 boards: 178 → 139 open, 11 better and 3 worse by one each (`laptop__keyboard`, `soleil`, `door_bell`; not looked into), 29 → 33 with nothing open, no rules broken. CPU 5,379 → 5,495 s (2% more; the most on one board 1.25 times), vias 5,076 → 5,248. The slack changes most boards' copper a little: 6 of 52 are the same.
- Not run: `train`, Improve and Combine, and `baseline.json`.
- No saved field. Tests: `tests/narrow_ends.rs`, a hop between two rows of pins, laid and moved, and a gap exactly a track's size at 12 places.

### 2026-12-27 — Route lays its best ways again round what they leave open

- What mending still left open was mostly crowding beside a pad, often by the way's own routes, which mending can't take up: to it they're copper already on the board. Now, as Route's last stage, the best `best.take_up_ways` (3) ways each have the routes in the way of what's open taken up and laid again, up to `best.take_up_rounds` (3) times while that leaves fewer open (`suggest/rip_up.rs`, `take_up`; `Mender::take_up`; `candidates.rs`, `lay_best_again`). The best of that is kept as one more way ("… · Re-laid") when it leaves fewer open than any other. It's left out when the best way has nothing open.
- Stopped part way, what it had gained is kept ("… · Re-laid in part"); carried on, the stage runs again from its start. It counts as one way's steps (`RE_LAY_SHARE`) and may take more.
- Measured with Route on `core`, 5,000 steps, M3 Pro (`fine-core` → `relay3-core`), 52 boards: 139 → 77 open, 17 better and none worse, 33 → 42 with nothing open, no rules broken. CPU 5,495 → 6,762 s (23% more; four boards are over 1.5 times, the most `Mitayi-Pico` at 1.80), vias 5,248 → 5,612.
- The eval gives a Route run stopped by its budget a tenth as many steps again for this stage, as the app's Route always gets to it. Six of the 17 better boards were stopped so, and have 29 of the 62 connections gained: some of that is the extra steps. The other 33 are at the same budget.
- How many ways, on seven crowded boards: none 43 open and 590 s of CPU, three 17 and 750 s, eight 14 and 1,152 s.
- Tried and dropped, on up to nine crowded boards: pushing the way's own copper aside, alone (one or two boards better, by a few) or with taking up (no better but for two more on one board). Going over every way, not the best few: as good, but on `zx-multisound` it used up the steps before the best way was reached, 40 → 69 open.
- Not run: `train`, Improve and Combine, which start from Route's ways, and `baseline.json`.
- No saved field. Tests: `suggest/mend.rs`; `improve/tests.rs` stops at every second step, as Improve's stage can be two long.

### 2026-12-27 — Improve trims the copper a board can do without

- On a board with a pour added after routing, Improve left tracks between pads the pour now joins, and tracks leading nowhere: only Shorten Tracks trimmed, and only what was dead, not what a pour made needless.
- What a run hands over (Improve, Route on a copy, Shorten Tracks) now has its spare copper taken off before its needless turns (`suggest/improve/spare.rs`, `without_spare`; `Improved::with_fewer_turns` is now `Improved::tidy`). What touches what is worked out once with the pours filled (`BoardCopper::links`); each track the router laid, the longest first, goes if no pad, piece of a pour or hand-drawn track comes apart without it, then vias left going nowhere. The board is filled and looked at again, and where it breaks more rules or has more open, half as many are tried.
- A route that loses some of its tracks is recorded again as what's left, so it still follows its parts. Vias that stitch two pours, or were given a net, stay. Tracks drawn or changed by hand stay.
- As before, it's done to what's handed over, not to what the run goes on from, so the search is unchanged.
- On a copy of `36Keys-2-layer`: 1,574.8 → 1,448.5 mm, 219 → 195 bends, 71 → 69 vias, nothing open before or after.
- Measured with Improve on `quick`, 1,000 steps, M3 Pro (`spare-before` → `spare-final`), 27 boards: length 49,625 → 48,806 mm (1.7% less), 23 boards shorter and none longer, bends 8,565 → 8,255, vias 2,571 → 2,567, open 214 both, no rules broken. CPU no more, though the runs only partly overlapped, so that's rough.
- Not run: `train`, `held-out`, Combine, and `baseline.json`.
- No saved field. Tests: `tests/spare_copper.rs`.

### 2026-12-28 — N1: a measure of how neat tracks look

- `ecad_core::neat::neatness` reads a board's copper, whoever laid it: whether neighbours turn together, how far their corners are from in line, how even the gaps are, jogs, and how tracks leave their pads. Tracks kept in pieces are joined first, and an arc in short lines is taken as its corner. Limits and weights (all 1) are `Tuning`'s `neat` group.
- `suggest::free_play` counts the routes with a piece that could slide or a bend that could flip for the same length and bends (`suggest/improve/play.rs`); `slid_at_random` uses it by chance. Nothing the app or server routes is changed.
- The eval: neatness and free play on each line, a ratio in `compare`, a router `designed`, `run --keep`, and `neat <run> [--slide <n>]`.
- Measured with Improve, 1,000 steps, M3 Pro, against `designed`: the designer's board is neater on 19 of 26 on `core` (73%; the gate asks 70%), 31 of 39 on 60 `train` boards, and 14 of 22 on 36 more kept till last. Over half of our routes have free play (the gate asks 25%), most of it bends that can flip. All the weights are 1.
- `core` read 17 of 26 until small rounded corners stopped counting as jogs: they come in as two or three coarse pieces.
- Of 20 pairs of pictures, Dale told 14 apart and the measure agrees on 11. Weak evidence, by Dale's own word. Boards slid at random mostly looked the same.
- No saved field. Tests: `neat/tests.rs`, `suggest/improve/tests.rs`, and one for the ratio in `ecad-eval`.

### 2026-12-28 — N2: tracks laid more neatly for nothing

- `suggest/improve/neaten.rs::neatened`, the last thing `Improved::tidy` does: a piece slid between two that run the same way, or a bend turned the other way round, where the board reads neater for it. No route is longer or bends more, no gap to another net gets tighter than the track's tightest (past `neat.room`), and what joined a track still does. A board is kept only if nothing in its score is worse.
- `neat::marks` counts a board's neatness up in parts, so a move is judged by the copper round it; `in_line_with` says where a corner would line up with its neighbours'. `turns::by_halves` is now shared.
- New in `Tuning`: `neat.room` (0.5 mm) and `neat.rounds` (4; 0 turns it off).
- Measured with Improve, 1,000 steps, M3 Pro, `core` (`n2-before` against `n2-after`): neatness ratio 0.848 (the gate asks 0.95), no board less neat or worse in any other way, 1.8% more CPU in all. To the eye the change is small.
- Found on the way: `laid::settle` can break rules on a crowded board when a part moves, neatened or not (`ladder.kicad_pcb`).
- No saved field. Tests: `suggest/improve/neaten/tests.rs`.

### 2026-12-28 — Two gaps in the neatness measure closed

- Ten boards before and after N2, picked blind: after was chosen on 4, though the measure says all 10 are neater. It didn't see tracks pulled apart (a corner with none beside it isn't marked for turning alone), nor a track slid on top of one on another layer.
- `neat::Neatness` has two more terms: `alone`, the share of track with none beside it going the same way, and `stacked`, the share along another net's on another layer. Both weigh 1 in `Tuning`'s `neat`, and are on the eval's lines. The neatening (`neaten.rs`) goes by them with no change of its own.
- `Looked::beside`: where both pieces at a neighbour's bend are as near, the one going the same way counts, not whichever rounding picks.
- Measured again: the designer's board is neater on 19 of 26 on `core` (73%). Improve, 1,000 steps, M3 Pro, `core` (`n2b-before` against `n2b-after`): neatness ratio 0.901, all 52 neater, none worse in any other way, 1.9% more CPU. Track along one on another layer is 15.4% less (1.2% with the old measure).
- Ten new boards picked blind: after on 9, one that couldn't be told apart, before on none. So N3 can start.
- No saved field. Tests: `neat/tests.rs`.

### 2026-12-28 — N3: neighbouring tracks moved as one, tried and left out

- Groups of neighbours turned, lined up and spread together read 0.9% neater than N2 on `core` (ratio 0.991, one board less neat); the gate asks 5%. It isn't on `main` and the code wasn't kept, and the plan stops there. With nothing in their way at all they'd gain 7.5%, so better moves of this kind wouldn't pass either.
- Kept: `ecad-eval neat <run> --neaten <n>` lays a run's kept boards more neatly without routing them again (`suggest::laid_neatly`), which tries a change to the pass in a minute. It gives the neatness the full run did.
- No saved field. Tests: `suggest/improve/neaten/tests.rs`.

### 2026-12-28 — N4: neatness as a tie-break between boards, tried and left out

- Of two boards as good as each other, Improve and breeding handed over the neater. On `core`, 50 of 52 boards came out the same and two a hair less neat (ratio 1.000; the gate asks under 1). Boards are hardly ever exactly as good, and Route's ways never were. It isn't on `main`, and the code wasn't kept.
- The allowance, N4's other half, isn't started. What this says about it is in `neat_plan.md`.
- Nothing in the code changed.

### 2026-12-28 — Improve offers a board that's only neater

- A run that found nothing better dropped the board it had laid more neatly, so on a well-routed board N2 never showed. Now it's offered at the end when nothing about it is worse and it's neater by more than rounding (`Improved::only_neater`, asked in `only_tidied`), and `Improved::better` says no to it. Route on a copy does the same. Shorten Tracks doesn't: it's asked for less track.
- The card says only the looks change, and Keep's note that only they changed. With Lay when done on it's kept, as a better board is. The server says `only_neater` in `improved`.
- No saved field. Tests in core, the server and the app: offered, kept, not offered again, and not by Shorten.

### 2026-12-28 — A pin swap trades nets, not the part's pins

- A swap renumbered the symbol's pins, so a swapped part no longer matched its library part or its datasheet. Now the two pins trade nets on the sheet and the part stays as drawn (`net_trade::trade`): labels trade names, a pin wired to other pins is cut free with a label on each side, an open pin gets a label. The board comes out the same.
- Ends that look the same (`swaps::same_ends`: a plain resistor's, or a two-pin part's showing no numbers or names) are still renumbered, and gates still trade units, so no labels are added there.
- Not suggested any more: a pin touching another part's with no wire between, or drawn twice (`net_trade::free_pins`).
- A pour or via on a net with no name follows it when the made-up names (N1, N2…) are given out again.
- Nothing puts back pins renumbered before this; `keep_swaps` still keeps them when a part is redrawn.
- No saved field. Tests: `tests/net_trade.rs`, every way a pin can be joined against every other.

### 2026-12-28 — Each pad its own way into its pour

- Of two near pads on a poured net, one got a via and the other a track to it. Now each goes straight to the pour where there's room. A pad that shares another's way in costs 0.9 of a via (`Tuning`'s `cost.shared_pour`, 0 for no charge), on every poured net. A capacitor and its pin may share on any net but a ground, and a chip's pins and the large pad under it on any net (`shared_pour::under_chip`).
- `suggest::sharing` (`suggest/shared_pour.rs`) counts those pads, for Route's ways and the whole board's score. `pour_link::through_pour` weighs a track against the dearer pad's own way, less the charge, for PathFinder too. Re-route counts it, and Improve has a new move that takes up a track between two such pads (`moves::own_ways`, at most `improve.own_ways` a round).
- Found on the way: the two vias of one connection through a pour were placed without a look at each other, and could land on one spot. One is now found again clear of the other. Without that, three four-layer boards lost most of their routes.
- Improve's card shows **Sharing a via** when there are any, and the eval's lines have `shared`.
- Measured with Improve, 1,000 steps, M3 Pro, `core` (`shared-off` against `shared-on3`): pads sharing 217 → 85, fewer on 16 of the 18 boards with any and more on none; 34 of the 52 boards come out the same. Clean 31 both, open 403 → 368 (three big boards, `xilinx_5213`, `Z280-SBC` and `carrier`, are 37 fewer; the rest together 2 more), open ratio 0.967, quality ratio 0.997, no rules broken, neatness ratio 1.009. Vias 4,716 → 4,921 (4% more), length 0.8% more, CPU 2% more (but 8 jobs against 4 and 4). Eight boards better, four worse: `Cyclometer_v1`, `BLDCM-MCU` (0 → 1 open), `BLDCM-Power` (2 → 6) and `moco-rd501` (23 → 26).
- A run before the two exceptions below (`shared-on2`) had six boards worse. On two (`Mitayi-Pico`, `anotter-sensor-hub`) the charge fell where nothing would be shared: on a track between pads already on two pieces of a pour, or a pad no pour lies over. Routing now leaves those out, as the score did, and both are back as they were.
- The other four, with the charge narrowed. Three were routed seven times each with and without it, with a bend's or via's price nudged: `moco-rd501` is chance (26.3 open on average against 26.1), `BLDCM-Power` 3.3 against 2.3 for 9 pads sharing down to 3 to 5, `ErgoSNM_right` 6.9 against 4.9, where the one decision that differed in a single pass was a chip's ground pin to the pad under it. With those let share it's back to 4.9, the same copper as with no charge; `BLDCM-Power` stays at 3.3. `Cyclometer_v1` costs 6% more for 17 pads sharing down to 2.
- `BLDCM-MCU` (0 → 1 open) is chance: ten runs each way, nudged the same, leave 1.5 open on average with the charge and 1.8 without (1.8 both, counted on the boards as saved), three of ten fully routed either way; three times the steps leaves none open.
- Found on the way, and older than this: tidying could leave a pad and a via only just meeting (the next entry). It can also open one connection as it joins another, and nothing routes after it; not fixed.
- Not run: `train`, `held-out`, the Route button's whole run, and `baseline.json`. 0.9 was chosen by reasoning, not tuned.
- No saved field. Tests: `tests/shared_pour.rs`, `tests/pour_link.rs`.

### 2026-12-28 — Tidying keeps the track to a via that only just meets its pad

- `improve/spare.rs` took off a track between a pad and a via whose edges met at a point, as that counts as joined. The last digit of a coordinate can change as a drawing is loaded (28.798408000000002 comes back as 28.798408), and the connection came open: `/TMC.WH` at J1.28 of `BLDCM-MCU`, on three of twenty boards.
- Now a track goes only if what's left overlaps by `MEET`, 0.05 mm (a quarter of the width, for narrow copper). Only there: what counts as joined is the same everywhere else.
- Measured with Improve, 1,000 steps, `core` (`shared-on3` against `joint-core`, both with the pour charge): 368 open and 31 clean both ways, no rules broken, 17 boards keep a little more or other track, 0.07% more length in all, the same vias. All 52 boards have as many open once saved and loaded as in the eval's line, and so do the two nudged `BLDCM-MCU` runs that didn't.
- The digit lost on loading is put right in a later entry.
- Test: `tests/spare_copper.rs`.

### 2026-12-28 — The starter library's faults put right (M1)

- The XIAO nRF54LM20A had the nRF54L15's 34-pad footprint for its 46 pins. It has its own now, `XIAO-nRF54LM20A-SMD`, from Seeed's MIT library. A drawing keeps the footprint it has until its part is given the new one.
- `Tactile 6x6 mm` and `Tactile 3x4 mm SMD` numbered the two pins that are joined inside the switch 1 and 2, so the button was always pressed. Pads 1 are now one long side and pads 2 the other. The small one has the land pattern of the Alps SKRP (from its product page).
- LiPo is drawn again, with a JST PH footprint. The Kailh socket keeps its pads and has a new drawing, as its old one was CC-BY-SA. Taken out: KiCad's 7 mm QFN-48, and the bare nRF54L15 with its QFN-48, not wanted for now.
- `Library/LICENSES.md` says what is Seeed's; `web/pack_library.py` packs it too.
- `docs/cover.py` draws the XIAO in place of the nRF54L15; `cover.png` itself hasn't been drawn again.
- Left: the toggle switch is approximate, and where `KiCadAntenna` came from isn't known.
- No saved field. Tests: `tests/starter_library.rs`, which failed on each of these faults first.

### 2026-12-28 — Library updates reach everyone (M2), and the XIAO nRF54L15

- The desktop app copied the starter library once and never again. `library_update::bring_up_to_date` now brings the user's own library up to date as eCad starts, before the first window draws; the web version does it through the same function. A picked folder or a checkout's is never touched.
- `starter_library::update` gives back what it added, changed and couldn't write, and tries the last again next time. Files are written whole (`fsutil::write_atomic`): half a file would have looked like the user's own.
- A library with no record is checked against `starter_library/past.txt`: 513 marks, every version of each of the 94 files in git until M1. Frozen, as everyone since has a record.
- `starter_library::saved_again` keeps the record right through Upgrade Files, which would otherwise make every part look edited.
- `problems::note` has a window say something that isn't a problem; the message bar shows it for a few seconds.
- A library folder thrown away is filled again, quietly.
- `ICs/XIAO-nRF54L15-SMD`: its pins from Seeed's symbol and pinout, laid out as the nRF54LM20A's so pins of the same name are in the same place. It uses the footprint that was already there.
- Tried on the library of 16 Dec in a made-up home folder: 2 new parts, 1 new footprint and 8 changed; an edited part and one of the user's own left alone; the second start said nothing, and a part deleted in between stayed deleted.
- No saved field in drawings or parts. Tests: in `starter_library/mod.rs` and `library_update.rs`.

### 2026-12-28 — Coordinates load exactly, and two bare touches in a row are kept

- A coordinate could load a last digit out: `serde_json` reads numbers quickly unless told `float_roundtrip`, which is now on in `Cargo.toml`. The files themselves were right, so the format is the same. Loading a big board takes as long as before (17 to 20 ms).
- `improve/spare.rs` still took off a track to a via that only just met its pad when the via only just met a second pad and nothing else held it. A side of the track with nothing firmly on it is now followed through bare touches too.
- Measured with Improve, 1,000 steps, `core`: 368 open, 31 clean, no rules broken and 4,921 vias, as before; all 52 boards have as many open once saved and loaded as in the eval's line. `EnvOpenPico-RP2040`, 4 open but 5 once loaded before the tidying entry above, is 4 both ways.
- Not done: straightening and sliding (`turns.rs`, `neaten.rs`) might leave a bare touch too; not seen on a board.
- No saved field. Tests: `tests/format.rs`, `tests/spare_copper.rs`.

### 2026-12-28 — Library parts made from lists (M3)

- New crate `ecad-library`: `build` writes what `lists/parts.txt` and `lists/packages.txt` ask for into `Library/`, `check` says what differs. Files are compared by what they hold, not their bytes, and a part's id is a hash of its path, so building again changes nothing.
- `package::Package` draws footprints for pins down two sides (DIP, SOIC, TSSOP, SOT, with gaps or a tab), with silkscreen clear of the pads and marking pin 1, a body outline and a courtyard. `header` makes pin headers, part and footprint; a test has it make the 13 drawn by hand and compares them.
- `part` makes symbols from pins, through `pin_table::symbol`, or drawn as another part is with its pins renumbered by name. A list with a slip in it (an unknown word, a pin with no pad, a fact about no pin) is refused.
- 27 parts and 19 footprints: NE555, LM358, MCP6002 and 74HC595 in DIP and SOIC (the last in TSSOP too), AP2112K-3.3, AMS1117-3.3 and -5.0, 2N7002, BSS138, AO3400A, and headers 1x07 to 1x20. Pins, pads and ratings were read from each maker's datasheet and the finished files compared with it again.
- `pin_table::symbol` keeps the right side's pins in the table's order, not by number, as the left always did: the 74HC595's QA is on pin 15 but comes first.
- Left: the toggle switch is still approximate. Not tried in the running app; the symbols and footprints were looked at as pictures.
- No saved field. Tests: `ecad-library/tests/lists.rs` (the library is as listed) and in each module; `tests/starter_library.rs` checks the new parts too.

### 2026-12-28 — Passives by value, and search by description (M4)

- `part_search` is new: `Entry` is what a library part is searched by (path, name, value, description, maker), `Query::matches` whether it has every word, `Query::offers` the plain chip passives that could have the value typed, 0805 first, and `give_value` fills it in. `4.7k 0603` offers a 0603 resistor of 4.7kΩ; `bluetooth` finds the XIAO boards.
- A value is a value however it's written (`0.1uF` finds 100nF). One with no unit is a resistor's (k, M, R) or a capacitor's (p, n, u), or an inductor's if the other words say so. A bare number is only text. A part with a maker, datasheet or order number isn't offered with another value.
- In the app, offers come above the folders and `LibraryDrag::value` carries the value to the preview and the sheet. Rows show the description after the name (`library_rows::named_row`). Letters are lit through a micro sign too: `u` finds µ.
- `knowledge::parse_value` reads the Greek mu and the ohm sign as well as the letters that look like them.
- Reading all 81 parts takes 5 ms (21 ms the first time), so it's done as a search is first typed, not on another thread.
- Tried in the app: `4k7 0603` dragged out as R1, 4.7kΩ, and the library's own resistor isn't marked as behind for it. In a narrow panel a long description is cut short, sometimes before the word that matched.
- Left: no through-hole resistor or capacitor to offer until M6 adds them.
- No saved field. Tests: in `part_search.rs` and `library_search.rs`; `tests/starter_library.rs` runs both searches on the library itself.

### 2026-12-28 — Boards and modules (M5)

- `ecad-library` reads two more lists, `boards.txt` and `board_packages.txt`, and makes 51 parts and 35 footprints from them: XIAOs, Picos, the Pi header, Arduinos, Espressif's and others' ESP32 boards, Adafruit's outlines and breakouts, and three ESP32 modules. The 2x20 header is new too.
- `board::footprint` draws a board from a maker's drawing: rows of holes or pads, bare holes, the outline, USB and antenna. Silkscreen keeps off the pads.
- A part can be named for a word instead of its package (`in X as SMD`), have pins only some packages have (`also`), be laid out as the board is (`layout board`, through `pin_table::symbol_with_sides`), and declare its interfaces (`port`, `ports named`).
- A board's 3V3 is an output, so Check sees where a supply comes from; a second 3V3 pin is a power pin, as two outputs on a net is an error.
- Second pass, from the finished files: every XIAO SMD pin and pad against Seeed's symbols and footprints (at most 0.0005 mm out), the Picos against a KiCad library's, the rest read against the makers' tables. Two pin types were wrong (IO34 and IO35 are inputs only on the first ESP32) and are put right.
- A XIAO carrier and a Pico carrier, joined by their interfaces, routed fully and passed Check. eCad can't print a board, so the 1:1 print was made from the Gerbers; not yet held against real boards.
- The app's own library update brought in all 52 parts and 36 footprints. The new parts were looked at as pictures, not on screen in the app.
- Left out: 30-pin DevKit V1, C3 SuperMini, NodeMCU-32S, Pro Mini and the relay module (see the plan).
- No saved field. Tests: `ecad-library/tests/carriers.rs` (Check, and the drilled holes against the makers' spacing), `tests/lists.rs`, and in `board.rs`.

### 2026-12-28 — The rest of the library, LCSC numbers and a sample (M6)

- The library is 234 parts and 145 footprints. New: chips and power, transistors, diodes and LEDs, passives and crystals on legs, USB and other sockets, sensors, sound, a relay, mounting holes. They're made from two more lists, `everyday.txt` and `everyday_packages.txt`; `symbol.rs` reads symbols drawn line by line from `symbols.txt`.
- `gerber/lcsc.rs` looks up an LCSC number by footprint and value, or by name, as the manufacturing BOM is written, from one table read 2026-11-20 (`lcsc.txt`). The part's own LCSC field wins. Nothing is saved in parts or drawings.
- `part_search::SIZES` has the packages on legs, so a value typed offers them too.
- `Samples/XIAO Weather.ecad` is a XIAO ESP32-C3, a BME280, a WS2812B, a button and USB-C power, from an empty sheet to manufacturing files using only the library. The routers did all of its tracks and Check says all good.
- Drawing it found two faults. Each USB-C socket gave its two VBUS (and ground, and data) contacts one pin number, which says they're joined inside, so a track between them was never asked for: every contact now has its own. SOD-123, SOD-323 and the 6x6 button had silkscreen on their pads: it's cut back.
- Second pass: 16 chips' pins, from the finished files, against their datasheets' tables; all matched. The L7805's was only read from its figure.
- Not certain, and said in `library.md`: the relay's NO and NC, the audio jack's tip and ring, the DHT22's depth. Not made as a real board, and the new parts were looked at as pictures, not in the running app.
- Left out: the MP1584 module and the Grove socket (no maker's drawing). The plan is deleted; what's left is in the roadmap's Later.
- No saved field. Tests: `ecad-library/tests/sample.rs`, `tests/lists.rs`, in `symbol.rs`, `board.rs` and `gerber/lcsc.rs`.

### 2026-12-28 — Footprints in folders

- The library's footprints can be in folders, shown in the sidebar as the parts' are, and in the footprint chooser. A part still names a footprint by its name alone, so no drawing or part changes and files can be moved freely. `footprints::list` walks the folders and `path_of` finds a name in any of them; of two with one name, the one in the fewest folders wins.
- The starter library's 145 are sorted into 14 folders. In `ecad-library`'s lists a footprint is `package <folder>/<name>`, and two with one name are refused.
- `starter_library::update` knows a footprint by its file's name: one we've moved is moved in the user's library too, with their changes (`Updated::moved`), and one they've moved is kept up to date where it is.
- KiCad imports go in `Footprints/Imported`, a board's in a folder of its own there, unless one of that name is somewhere already (`path_for`).
- Folded folders are kept with the parts' in the drawing's view, as `Footprints/…`; a drawing that names none opens with them all folded. No saved field.
- Tried in the app on an older library in a scratch home: 94 footprints moved, one edited kept its changes and one in a folder of its own stayed there; the folders and the chooser's arrows work.
- Tests: in `footprints.rs`, `starter_library/mod.rs`, `sheet_view/library.rs`; `tests/starter_library.rs`.

### 2026-12-28 — More datasheet links in the library

- 77 more parts link to a datasheet (203 of 234): the SMD transistors and diodes, LEDs, crystals, pin headers and sockets, JST XH and PH, screw terminals, the SWD header and both push buttons. The transistors' pins and the 32 MHz crystal's pads were compared with the sheets, the rest by part, size or pitch. JST refuses scripts, so its PH link was checked from its own page and XH's from distributors' copies.
- In the lists, a part with a value and no maker can have `datasheet` and `checked` too: a usual maker's (`part::info`). The LEDs are a block for each size now, as each has its own sheet. The hand-drawn parts were changed by a program not kept.
- Plain passives stay without: `part_search` takes a link to mean one maker's part, and would stop offering them at any value. No saved field.
- Test: `a_part_of_any_makers_can_link_a_usual_datasheet`.

### 2026-12-28 — A button to open a datasheet

- Beside a part's datasheet in Parameters, `Icon::OpenOutside` opens it (`SheetView::open_datasheet`). It's there only when there's something to open.
- `datasheet_link.rs` (`ecad-app`) decides: an `http` or `https` address, or the full path of a PDF that's there (not in a browser). Nothing else, as a drawing can come from anyone. No saved field.
- Tests: in `datasheet_link.rs`.

### 2026-12-28 — Mounting holes from the library reach the board

- `Drawing::board_parts` left out parts with no pins, so `auto_place` took a mounting hole's placement off the board again, and its hole never reached the drill file. A part with details and a footprint counts now, pins or not. A drawing with neither (a logo) still doesn't.
- Routing: a placed footprint was an obstacle already. The `quick` eval, before and after (27 boards, 4 routers, 5000 steps), differs only in time and memory, so there's no new baseline.
- No saved field. Test: `a_mounting_hole_goes_on_the_board_and_a_drawing_does_not`.

### 2026-12-28 — Examples to open

- File ▸ Examples… (`sheet_view/examples_picker.rs`, `examples.rs` in `ecad-app`) shows finished boards with pictures, to find by typing. One opens as an unsaved copy. The list comes from a repo of its own, `ecad-examples`, so boards can be added without a new eCad; four are built in for when it can't be reached. How it all fits: `docs/examples.md`.
- `ecad_core::examples` reads the list: it skips a bad entry, takes no path out of the repo, and marks a drawing from a newer eCad. Files come by `curl` on a desktop and `fetch` in a browser (`web/files.js`), 8 MB and 20 s at most.
- New crate `ecad-examples`: `draw` makes the first three (555 Blinker, Night Light, ATtiny85 Dice) from `recipes.rs` and routes them, `build` makes the pictures and the list, `check` is for the repo's CI. The XIAO Weather sample moved to `Samples/xiao-weather` and has four mounting holes, which its test looks for in the drill file. `ecad-library`'s `carrier.rs` is what its tests used to share.
- `sheet_view/overlay.rs` is what the picker shares with the command palette.
- Tried on a Mac and in a browser with a list on this computer, with the list missing, and with an entry too new. The repo is public, and both read the list, pictures and drawings from it; the website itself isn't deployed with this yet. None of the boards has been made, and the dice's program hasn't been compiled.
- No saved field. Tests: in `examples.rs` (both), `examples_picker.rs`, `ecad-examples/src/list.rs`.

### 2026-12-29 — Thirty examples people build

- The three starter boards made way for 30: home and Wi-Fi, keyboards and controls, dev boards and tools, robots and motors, power, sound and displays. XIAO Weather stays. `Samples/` has four: LED Strip Controller, XIAO Weather, Macro Pad and Breadboard Power Supply.
- `ecad-examples` draws them from text, `recipes/*.txt` (`recipe.rs` says how they're written), in place of `recipes.rs`. `sheet.rs` lays out the sheet in groups, two parts joined only to each other drawn end to end; `place.rs` places the parts by annealing; `draw.rs` routes, trying other placements until Check has nothing to say; `joints.rs` squares off tracks that meet at less than a right angle.
- 17 parts more in the library, from their makers' datasheets (`docs/library.md`). The relay's NO and NC are sure now: Omron's G5LE-1, the same size and pins, says its drawing is from below. A shield's footprint can go without a courtyard (`courtyard no`), as parts go inside it.
- `pin_net::label_at` turned a plain name on an upright pin back over its wire: a label's angle goes clockwise. Test: `a_plain_name_runs_on_past_the_stub_whichever_way_it_goes`.
- Check no longer asks for 5.1 kΩ on a USB-C socket's CC pin that goes to a chip's own CC pin, as such a chip has them inside (`knowledge::has_its_own`). Test: `a_power_delivery_chip_has_the_pull_downs_inside`.
- None of the boards has been made.
- `ecad-examples check` lets a picture's numbers differ in their last digit (`picture::is_same`): one rounded differently on Linux, and failed the repo's CI.
- No saved field.

### 2026-12-29 — Improve makes its tries at the same time

- Improve ran on about 1.1 cores of 12, and on the four boards counted kept only 4 to 25% of its tries. `suggest/improve/ahead.rs` now makes the next few (`AHEAD`, 6) at once, on Route's crew, each on a copy of the same board. They're heard in the old order, and once one is kept the rest are dropped, so the board, the steps counted and where a stop leaves off don't depend on the threads. Route's own Improve stage gets it too; Shorten Tracks doesn't.
- `Pt::length` is a plain square root, not `hypot`, which took 7 to 12% of routing's time. Fills and free space use `i_overlay`'s `Frag` strategy (`pour::outlines::overlay`): up to a tenth faster, the same shapes.
- On the laptop at 12 threads, before → after: Improve 36.9 → 15.6 s (36Keys, 500 steps) and 16.6 → 6.6 s (`anotter-sensor-hub`, 900 steps); Route 5.4 → 5.0 s (36Keys) and 12.2 → 9.2 s (`Cyclometer_v1`). It costs CPU for the tries dropped, about 1.8 times Improve's, and memory (36Keys 80 → 220 MB). With 12 at once it was no faster and took half as much CPU again.
- `core`, Route and Improve, 1,000 steps (`speed-before` → `speed-after`, the second on 3 threads a board): `compare` says the same on all 52 boards for both. The copper is the same in 98 of 104 lines. The other six, on four boards, come from the square root's last digit tipping a tie: none has more open or breaks a rule, and only `carrier`'s Improve differs in length or vias (3 mm shorter, 2 vias more). That run was made with 12 at once; the number made at once doesn't change the board. `baseline.json` isn't written again: it's at 5,000 steps.
- Still slow: a whole layer's free space is worked out again for nearly every connection (about 60% of Route on `Cyclometer_v1`), and whole pours are filled again (58% of Improve on 36Keys).
- No saved field. Test: `suggest/improve/tests.rs`, `improve_ends_the_same_whatever_the_threads`.

### 2026-12-29 — Free space keeps what a route didn't change

- Nearly every connection worked out a whole layer's free space again, and four fifths of that was cutting out the room copper needs. `topo/cutout.rs` cuts it in clusters of contours that meet, each kept by what it's made of; a big cluster is first added up by 5 mm tiles, kept as well. So a route laid costs its own tiles and putting them together. The triangulation is still made afresh, but each side is fixed in one pass, not two, and a kept map is shared, not copied.
- It's all on the grid `i_overlay` would use for the whole layer. A small cluster gives the same corners to the bit; one put together from tiles, the same or a step of the grid (about 1e-7 mm) away.
- CPU at 1 thread, 600 steps: Route 1.42 times as fast on `Cyclometer_v1`, 1.24 on `BLDCM-Power`, 1.17 on `moco-rd501`, 1.14 on `ErgoSNM_right`, 1.07 on 36Keys; Improve 1.16 on `anotter-sensor-hub`. At 12 threads: Route on `Cyclometer_v1` 8.1 → 6.7 s, 36Keys 4.6 → 4.3 s; Improve on `anotter-sensor-hub` 5.4 → 4.8 s, 36Keys 13.5 → 13.3 s, where filling pours is most of it. It holds up to about 40 MB more.
- `core`, Route and Improve, 1,000 steps (`speed-after` → `maps-after`): the same copper in 101 of 104 lines. The others tip at a corner a step away, and come out the same at 1, 3 and more threads. Improve: `control_board` 5 → 0 open, `zx-multisound` 144 → 146 open, both stopped by the budget. Route: `Pi5_M2_Hat` 0.17 mm longer, which is why `compare` says worse there, at a quality ratio of 1.000. None breaks a rule. `baseline.json` isn't written again: it's at 5,000 steps.
- What's left of a map is the last putting together and the triangulation, about half each.
- No saved field. Tests: `topo/cutout.rs`, against cutting it all at once.

### 2026-12-29 — Pours keep what a route didn't change

- A pour near a new track was filled whole again, 58% of Improve on 36Keys. It's now cut as free space is, by clusters and tiles that are kept: `topo/cutout.rs` is `pour/cutout.rs`, for both, and takes an area of several shapes with holes. A fill was three overlays, one for the spokes and one to join them on; it's one now, the rings round its own pads being cut out but for the spokes. Its grid's edges are whole 16 mm, so one contour more doesn't move it and lose what's kept.
- At 12 threads: Improve on 36Keys 13.0 → 6.8 s, `anotter-sensor-hub` 4.9 → 3.4 s, `BLDCM-Power` 6.5 → 5.4 s; Route on 36Keys 4.2 → 3.5 s, `Cyclometer_v1` 6.6 → 6.4 s. The same copper on all five, and a little less memory.
- 26,010 fills on the 235 corpus boards, made both ways: the same to rounding (an edge 2e-6 mm away on average at worst), but for one speck. `16Ch-Sensor-Hub` has a keep-out that crosses itself, and the part that winds backwards cancelled another net's room, leaving 0.0016 mm² of copper in both. Tiles don't; a small cluster still can.
- A pad's middle right on a pour's edge now counts as reached (within 1e-6 mm). Which side of it was rounding, and the pour could go as an island.
- `core`, Route and Improve, 1,000 steps (`maps-after` → `pours-after`): the same copper in 101 of 104 lines, and no rule broken. `sc14cvmdect-devboard`, both, has 3 connections fewer to make: a pour's edge already joins them. `minuet`, Route, 7 → 10 open, so `compare` says worse (open ratio 1.006); it tips where the budget stops it, and at 3,000 steps the copper is the same, 7 open. `baseline.json` isn't written again.
- No saved field. Tests: `pour/cutout.rs`, and in `pour/tests.rs` a pour in two pieces and one drawn from its pad's middle.

### 2026-12-29 — Routes laid again in bundles, tried (N5)

- Finished routes taken up one at a time and laid again beside their neighbours, kept only where the board is neater and nothing is worse. Of 10 blind pairs Dale chose it 8 times and never the other. The code is a patch in `evals/bundle-pairs`, not on `main`; results and gate are in `docs/neat_plan.md`.
- Its gate was set, then it was made faster: 2,365 → 517 s on `core` with more bends allowed, 16% on top of Improve's CPU where it was about 73%.
- `core`, 1% longer at most, against N2: with more bends a neatness ratio of 0.837, every mark met; without, 0.931 for 10.4% more CPU, just missing both of those marks and the worst board's. No board is less neat, or has more open, broken, vias or sharp bends, and no track is tighter.
- Not done: `held-out`, and timing it against today's Improve, which is faster than the one these shares are of.
- No saved field. No code changed on `main`.

### 2026-12-29 — Bundled routes pass on held-out (N5)

- The version with more bends, moved onto today's `main`, whose Improve takes under half the CPU: at first 24.7% on top of it, 136% on the worst board and one track tighter. Made faster and that put right: `core` 0.848 neatness ratio against N2, 14.0% CPU, 93% at worst; every mark met.
- `held-out`, once (`crates/ecad-eval/tuning.md`, look 6): 0.837, 56 of 58 boards neater and none less, nothing else worse, no track tighter, 21.0% CPU.
- The version without more bends is left out. Still to do: bring the patch to `main` with tests, as a choice, and check N2's pass for tracks left tighter when only some of its moves are put on.
- No saved field. No code changed on `main`.

### 2026-12-29 — Routing does the same work for less

- Nothing here changes an answer, to the last bit. How far a point is from copper (most of what was asked, by the grid's closed cells and by whether a via fits) has a way of its own, `Shape::distance_to`, and the least of several distances takes one square root. A track is held against a pour's edge piece by piece, not by the box round all of it. Maze's search keeps its notes on a state together, and a thread uses them again (`Notes`). Small keys are hashed by `fast_hash.rs`. The netlist passes over wires by the box round them, and isn't made twice for each router and each try scored.
- Free spaces are kept for every router (`topo/space.rs`, `Spaces`), not eight for each: up to a quarter of those made were made before. It's worth about 5% on `BLDCM-Power` and `minuet`.
- `core`, Route and Improve, 1,000 steps at 1 thread (`pours-after` → `exact-after`): the same copper in all 104 lines. CPU in all: Route 1,434 → 1,050 s, Improve 2,045 → 1,475 s; of the boards over a second, 1.28 and 1.33 times as fast in the middle, 1.09 at least.
- At 12 threads: Route on `Cyclometer_v1` 6.1 → 4.6 s, `ErgoSNM_right` 40.9 → 36.6 s, 36Keys 3.3 → 3.2 s; Improve on 36Keys 6.5 → 5.2 s, `BLDCM-Power` 5.2 → 4.0 s, `anotter-sensor-hub` 3.2 → 2.5 s. The most memory held goes up on some: `Cyclometer_v1` 300 → 380 MB, `ErgoSNM_right` 950 → 1,085 MB.
- Tried and left out: spade's bulk loading, slower than adding corners one by one (2.96 ms a map against 2.52 on 36Keys).
- What's left: a free space is 20 to 50% of the time, two thirds of that its triangulation. Route gains nothing past 4 to 6 threads.
- No saved field. Tests: `copper_index/tests.rs` and `engine/maze.rs`, `fast_hash.rs`.

### 2026-12-29 — A dearer bend for bundled routes (N5)

- Before and after pictures showed the version that passed adding small steps sideways, most on the boards that read neatest. A bend is now worth 4 mm of track in it, not 0.2: on `core` 2% more bends rather than 15%, a neatness ratio of 0.895 rather than 0.848, nothing worse.
- Ten new blind pairs, half of them big boards: Dale chose after 8 times, before once, couldn't tell once. It misses N5's 0.85 mark on the measure, which is what led it astray.
- No saved field. No code changed on `main`: the patch is `evals/bundle-pairs-2/bends.patch`.

### 2026-12-29 — Tried and left out: laying a way on a map of what's near it

- A way Maze has found was threaded on the free space within 2 mm of each of its runs, not all of the layer's; on the whole layer's where that had no way, or the track pulled tight came near its end. The patch is `evals/near-after/near.patch` (not committed), on `5a050a4`.
- What it could save, at 1 thread: laying Maze's ways is 8 to 16% of Route's CPU on five boards and 2 to 6% of Improve's on three. The topological search's own maps are 16 to 39%, and this doesn't touch them.
- What it saved: 4% on 14 `core` lines whose copper it didn't change, run side by side (233 → 223 s), all 14 faster. Over the whole of `core` there was nothing to see: Route 1,050 → 1,064 s, Improve 1,475 → 1,483 s.
- About 98.5% of runs come out the same to the last bit. In the rest the whole layer's map strays further from the way asked for, most often, its triangles being large in open board. That changes 19 of 52 boards by Route and 30 by Improve, no better or worse in all: open 178 → 175 and 365 → 361, clean 40 → 40 and 32 → 33, vias up 1 and 2%; Improve left `Z280-SBC` with 14 open, not 8, and `sizif128` with 1, not 6.
- Left out: 4% isn't worth moving that many boards' copper, a `train` run and a new baseline. To take it up again, put the small map's outline in the grid's box first: near a board's edge it goes outside, and a debug build stops.

### 2026-12-29 — Neater: routes laid again in bundles (N5)

- **Looks** in Route's Options card: as routed, or neater (`route_choice::RouteChoice::neater`, off to begin with; also in ⌘K, and `neater` on the server's `improve`). A run then ends by laying its board's routes again to run and turn with their neighbours, for up to 1% more track (`Improved::in_bundles`, `improve/neaten/bundle.rs`; `bundle/again.rs` takes routes up, `bundle/lane.rs` finds lanes; prices in `tuning::Bundle`). It's a stage of its own, and carries on after a stop (`job::improve::Asked::neater`).
- Written again from the trial's patch, with the same copper on all 52 `core` boards: 0.895 of N2's neatness reading, nothing worse, no track tighter, 14.9% CPU on top of Improve. Dale's blind picks (8 of 10) stand in place of N5's 0.85 mark.
- N2's own moves, put on in part where the whole is refused, are now checked for room (`neaten::put_on`). It changes no `core` board.
- `ecad-eval neat <run> --bundle <n>` tries it on boards already routed.
- No saved field. Tests: `neaten/bundle/tests.rs`, `neaten/tests.rs`, `job/improve/tests.rs`, `copper_index`, `route`, the app's `improve_card` and `route_choice`, and the server's `routing.rs`.

### 2026-12-29 — Tracks at 90° only

- **Track angles** has a third choice, 0/90° (`band::Style::Square`; the class switch in Rules steps through all three, `Style::next`). It's strict: `Ready::shape` refuses a way with a slanting piece (`Style::allows`), so the connection is left open, and re-flow, pour stubs, buses and pushing aside hold to it too. A bus with any such net is laid square.
- The band's finish for it is `band/square.rs`: two-piece bends as at 45°, and where a corner can't be reached so, a search along the lines that just clear the copper near the path, not a staircase. Maze, PathFinder and pushing search with level and upright steps alone (`engine::maze::Steps`).
- Shorten, fewer turns, Re-route to match and the ghost know it. Neaten and bundles still take 45° routes only.
- Routed afresh, each engine, Route and a short Improve, on the four samples and copies of 36Keys (2 and 4 layers): no slanting track, no Design Check error, and Route leaves as many open as at 45°. Tracks are 9 to 24% longer by Route. One engine alone left one connection of `macro-pad` open. The 45° copper measures the same as before (open, length, bends, vias), so no corpus run was made.
- Drawing revision 6 (version 3): the new style value; an app from before can't open a drawing that uses it. Tests: `tests/square.rs`, `rematch.rs`, `format.rs`, `route/bends.rs`, the app's `edit_tests.rs`.

### 2026-12-29 — Shorts at a track's corner are found

- 36Keys (2 layers), routed as far as Combine, came out with two nets' tracks on top of each other and nothing said so. A track's corner on another net's track, via or pad joined the two in one group (`board_copper/join.rs`), and the spacing check passes over what's joined. Every score uses that check, and a short is less track, so breeding kept it: a child has one board's nets laid on another's, and only the rules broken say which clash. Neater and the neat pass only handed it on.
- Where what touches joins pads of two nets, it's now joined again with the nets kept apart (`Groups::part_shorts`): ends in pads first, then ends that meet, then the rest. Copper with no short is grouped just as before.
- `settle` leaned on it: a moved pad on another carried route's old copper counted as joined to it. A route with no way is now tried again once the others are laid (`laid::reflow_all`).
- `Samples/breadboard-supply` had such a short, and is drawn again. Eight of the thirty in the examples repo have one too, and are still to do.
- `quick`, 400 steps at 1 thread, before and after: Route and Improve lay the same copper in all 54 lines. Of 14 boards bred, 5 had a short before and none has now, with as many open. The breeding plan's own numbers (G1 to G4) were taken with shorts passed over, so they may flatter it.
- Still passed over: a track's corner on a stitching via no pad reaches, as the pads' net wins over a via's own.
- No saved field. Tests: `kicad_board.rs` (`a_corner_on_another_nets_copper_is_a_short_not_a_join`), and the ones there were in `settle.rs` and the server's `editing.rs`.

### 2026-12-29 — A quicker memory allocator

- The app, the server and the eval ask `mimalloc` for memory, not macOS (`ALLOCATOR` in each `main.rs`). 7 to 10% of routing's time was asking for memory and giving it back, more with many threads at it. The web has its own already (`allocator.rs`).
- The same copper on every board tried. At 1 thread, Route takes 3 to 5% less CPU on six boards. At 12 threads, before → after: Improve on `BLDCM-Power` 7.2 → 5.5 s, Route on it 4.0 → 3.5 s; `anotter-sensor-hub`, Improve, 2.8 → 2.7 s; `Cyclometer_v1`, Route, 4.6 → 4.5 s.
- It holds more memory: at the most 366 → 685 MB on `Cyclometer_v1`, 191 → 352 MB for Improve on `BLDCM-Power`.
- Tried and left out: `lto = "fat"` in place of `"thin"`, no faster.
- No saved field. No test: it changes no answer.

### 2026-12-29 — A triangulation of our own

- `topo/mesh.rs` makes a free space's triangles in place of spade, taking the same steps, so the triangles and their numbers are the same and so is every route. It's about 0.6 of spade's time on maps from three boards (some 2,000 corners each): plain arrays, a side that's there already is fixed without a walk, and testing the sides round a new corner carries what's known of their ends. spade still makes the start, up to the first triangle.
- Where spade's walk to a point goes round for ever among fixed sides, and it panics, ours asks every triangle.
- 12 runs of Route and Improve, 1,000 steps, 1 thread, side by side: 141.3 → 133.3 s of CPU, 0.943 in the middle, the same copper on all.
- `robust`, for exact side and circle tests, is asked for by name now; it came with spade.
- No saved field. Tests: `topo/mesh.rs`, against spade on 300 random boards, number for number.

### 2026-12-29 — The room round copper, drawn once

- Every free space and every fill drew the outline of each piece of copper's room again (a sine and a cosine a corner), hashed it and asked if it's convex. A thread now keeps those it drew lately (`pour/cutout.rs`, `Cut`, `capsule_cut` and the like), with what's asked of them. Which of them meet is looked for in rows 4 mm high, not over the whole board.
- What copper is joined (`board_copper/join.rs`) asks the boxes round it first, side by side in memory. A free space's triangles are filed by where they are without sorting.
- The same answers to the bit; no saved field. The same 12 runs, 1 thread, side by side: 144.8 → 136.2 s of CPU, 0.939 in the middle, the same copper on all.
- Tests: `pour/cutout.rs` (an outline kept is as drawn), and those there were.

### 2026-12-29 — What touches what, asked only of new copper

- Which copper is joined is worked out after every route laid or taken up, and each time every pad, track and via was held against every other. A thread now keeps its last answer (`board_copper/touches.rs`) and asks only of the tracks and vias that weren't there. Pads that moved start it again.
- The same 12 runs, 1 thread, side by side: 127.3 → 122.2 s of CPU, 0.955 in the middle, the same copper on all.
- Tried and left out: keeping fills for every board of a run, islands and all (no faster), and five times the free spaces kept (0.8% for 100 MB more).
- No saved field. Tests: `board_copper/touches.rs`, boards changed at random against the same asked afresh.

### 2026-12-29 — Hard connections tried ahead on idle threads

- Route gained nothing past 4 threads: it waited for one chain of tries, most of them at connections with no way, one after another. Such a try leaves the board as it was, so the ones after it are now made at the same time on threads with nothing to do (`suggest/run_ahead.rs`; `threads::spare` counts those). They're heard in order, and dropped once one does change the board: the same copper and the same steps, whatever the threads.
- It starts after two in a row had no way, or at once for what other runs left open. It runs in a way's first pass, making room, narrow ends, mending and laying the best again.
- At 12 threads: Route on `moco-rd501` 7.9 → 6.7 s, `laptop__power` 7.7 → 6.4 s; `Cyclometer_v1` and `BLDCM-Power`, where making room mostly works, no change; Improve much the same. At 1 thread nothing is run ahead, and the CPU is the same (1.001). The same copper on all.
- Tried and left out: a batch at a time, heard once all were done. One long try held up the rest, and `moco-rd501` took 20 s.
- No saved field. Tests: `suggest/run_ahead.rs`, `suggest/rip_up.rs` (run ahead or not, stopped anywhere, the same).

### 2026-12-29 — Cells near copper, found a row at a time

- Maze's grid asked every cell in the box round each piece of copper how far it was, and most of the box round a long slanting track isn't near it. A row of cells is now near convex copper in one run, whose ends are worked out (`copper_index/rows.rs`); only cells within 1e-7 mm of an end are asked.
- Whether a via fits stops at the first thing in its way, goes by the box round each first, and looks once, not twice, for its own net's copper and others'.
- The same answers to the bit. The 12 runs, 1 thread, side by side: 113.8 → 106.1 s of CPU, 0.943 in the middle, 0.865 at best, the same copper on all.
- No saved field. Tests: `copper_index/rows.rs`, against each point's own distance; where no via fits was tested cell by cell already.

### 2026-12-30 — eCad beside Freerouting, judged by KiCad

- `kicad::with_copper` (`kicad/board/export.rs`) puts a routed board's tracks and vias back in the KiCad file it was imported from; `ecad-eval kicad <run> --out <dir>` does it for a run's kept boards. `BoardImport::moved` says how far the import moved everything.
- `scripts/kicad_judge.py` routes corpus boards with Freerouting and judges anyone's with KiCad's DRC. How, and the numbers, are in `docs/evals.md`, Beside Freerouting.
- `core`, 51 boards: Route leaves 381 open and Freerouting 742, nothing open on 15 and 13, clean 5 and 4, in 12 minutes and 289. eCad's own judge has 40 of 52 clean: it misses copper near unplated holes, holes close on one net, gaps a hair short and pieces of pour cut off.
- No saved field. Tests: `tests/kicad_board.rs` (copper put back comes in again where it was; a part moved since is refused).

### 2026-12-30 — Copper kept off unplated holes, vias off pads' holes, and no gap a hair short

- `FabLimits::bare_hole` is the least gap from an unplated hole to any copper, `hole_track` where it isn't given, so JLCPCB, PCBWay and older custom boards are as they were. A KiCad board brings its own (`min_hole_clearance`). Routing, pours and Design Check keep it, and a Custom fab's card has it. A pour goes round a slot, not a circle at its middle.
- A new via's hole keeps the fab's `hole_gap` from every pad's round hole, its own net's too (`Router::pad_hole`), and Design Check says where one doesn't. A slot is milled, so doesn't count.
- `CopperIndex::clash` let a track be 1 µm too near, and routes hugging copper used it all; it's 0.1 µm now (`SLACK`). KiCad sees half a micron.
- `core`, Route, 1,000 steps, judged by KiCad (`docs/evals.md`): boards with copper too near a hole 23 → 6, holes too close 8 → 2, a hair short 15 → 2. What's left is custom rules and pads' own clearances, but for a via by an odd one-layer pad. Clean 5 → 9; open 381 → 406.
- Thorough: 22 → 7, 9 → 2 and 7 → 1 boards; clean 5 → 9, open 359 → 366, CPU 4,152 → 3,895 s. KiCad has shorts on more of its boards, all with copper drawn in a footprint, which the import leaves out, or drawn on the board.
- By eCad's judge 40 → 39 clean, open 178 → 195 of 6,887, CPU 744 → 810 s (part of it other work on the machine). The hole rules cost it, not the tighter gap: with the old slack six of the worse boards leave as many open or more.
- `tests/sketch_pair.rs` had passed by that micron: its inner track left its pad 0.7 µm too near its partner's. Left as found: with the pads 1.21 to 1.5 mm apart, the partner wanders 11 mm off, before this as well.
- Two tests in `ecad-api` shared a folder, and one could take it from under the other.
- Drawing version 3, revision 7. Tests: `route/tests.rs`, `copper_index/tests.rs`, `tests/format.rs`, `kicad/board/rules.rs`.

### 2026-12-30 — Boards found are tidied while the search goes on

- Each new best board of Improve, Combine and Route on a copy was tidied to show it (spare copper, turns, neat tracks) on the thread that leads the search, which stood still: 30 s of 53 on `BLDCM-Power`, and 37% of Improve on `tGB-prog`. Most were beaten before anyone could look.
- Now a thread of its own tidies the newest, letting go of any still waiting when a better one comes (`job/improve/tidier.rs`). The last is always done before the run ends. Route's ways, all of which are shown, are tidied in order in the same way (`job/tidier.rs`).
- A stop is still at once; a board found just before it may come a moment later, unless the job has been started again (`Run::update_late`).
- The Route button through to Neater, 12 boards three times each on 12 cores of a `c8g.24xlarge` with nothing else on them: 0.704 of the time, from 0.43 (`BLDCM-Power`, 83.4 → 36.3 s) to 0.97 (`ESC_Carrier`). The same copper on all.
- The eval doesn't show this: it routes without a job.
- No saved field. Tests: `job/improve/tidier.rs`, and those there were of stopping and carrying on.

### 2026-12-30 — Combine skips Improve when Route leaves little open

- **Stop after: Combine** ran Route, Improve, then breeding. Breeding makes Improve's moves too, on 12 threads where Improve uses 6, so when Route's best board has 5 connections open or fewer (`tuning.breed.open`) breeding now starts from Route's ways straight away (`improve/thorough.rs`), with the steps Improve had. On the card Improve is ticked as Combine begins.
- Those boards also have 24 children drawn before the first is judged, not 12 (`tuning.breed.ahead_few`): with as many as there are threads, one slow child left the rest idle.
- With more open, nothing changes: Improve first, and 12 ahead. Skipping Improve everywhere was tried and lost: `galspanic` ended with 10, 10 and 8 open on three seeds, where it had 4 each time. With Improve back but 24 ahead, the boards with more than 5 open were better on 17 runs of 50, worse on 29, 348 → 364 open.
- Start to finish with Neater, timed as in the entry before and with it: 0.495 of the time on 12 boards, all with little open after Route, from 0.29 (`ESP-Hiro`, 66.0 → 19.3 s) to 0.73 (`audio_header`). `BLDCM-Power` 83.4 → 25.1 s, `STM32H7_GuitarPedal` 92.8 → 48.7, `Cyclometer_v1` 30.1 → 19.5, `tGB-prog` 12.9 → 6.7.
- Quality, `train`, one seed, against the commit before, for the 138 boards seen with 5 or fewer open after Route: better on 57, worse on 59, 20 → 22 open in all, the same broken. 20 of the 176 boards weren't compared: most were stopped at 25 minutes, and AWS took the box back before the last.
- Tried and left out: ending after 200 or 100 children in a row that help nothing, not 400. It saves 2% and 8% of CPU, as the steps mostly run out first.
- Not run: `held-out`, and a new `baseline.json` (none of its routers combine).
- No saved field. Tests: `improve/tests.rs`.

### 2026-12-30 — A pair's partner kept beside it, and copper drawn in KiCad footprints

- A sketched pair's second track could wander 11 mm off by vias. The map's search took the middle of each side it crossed as the place it went through, and beside a track that side can reach to the board's edge, so the way next to the guide looked far from it. Beside a guide it's now the point nearest the guide (`Guide::nearest_on`). At pads 1.0 to 2.0 mm apart the pair keeps together.
- Tried and left out: the same for a way found on Maze's grid (`Guide::exact`). `core` gained 4 connections of 6,887, no more than chance, and a rip-up test failed.
- Copper a KiCad footprint only draws (a logo, an antenna) comes in as pads on no net (`kicad/artwork.rs`), so tracks, pours and Design Check keep off it. It's left out within 0.5 mm of the footprint's own pads, so those can be routed and net ties are as before. A logo with no pads is now a part.
- `core`, Route, against the commit before: 49 boards of 52 the same; `laptop__keyboard` 20 → 22 open, `ghoul` 1 → 3, `fanpico` 5.7 → 22.8 s, as it has two big logos to go round. By Route, and by Thorough on the boards with any, no other net's track is on a footprint's drawn copper. KiCad still calls one a short on `laptop__keyboard`: the antenna's own feed, at its pad.
- Tried and left out: passing over an outline's far sides when measuring to it. The same copper, and no faster: the time is in the search.
- Found, not fixed: `flypie__Ace-2019__acez180` fails `every_corpus_board_imports_and_its_routing_joins_up` (2 unrouted) since `052014d`.
- No saved field. Tests: `tests/sketch_pair.rs`, `suggest/tests.rs`, `topo/guide.rs`, `tests/kicad_board.rs`.

### 2026-12-30 — A round pad joins what's on its copper, not on the square round it

- `flypie__Ace-2019__acez180`, a finished board, read as having 2 connections open since `052014d`. A track of `DA0` turns 0.26 mm clear of a round pad on another net, but inside the square round it. An oval or round-cornered pad was taken as square when working out what's joined, so that was a short; before `052014d` the two nets were joined without a word.
- What a track or via joins now goes by the pad's copper with its corners rounded (`PadSite::holds`, `exact_distance_to_segment`), as the spacing check measures. Routing still keeps to the square corners (`PadSite::contains`), a little farther off. Two pads overlapping are still taken as square.
- All 235 corpus boards join up again (`every_corpus_board_imports_and_its_routing_joins_up`), and none of the 77 clean ones breaks its rules. `core`, Route: the same on all 52 boards.
- No saved field. Test: `tests/kicad_board.rs`, `a_track_past_a_round_pads_corner_isnt_on_it`.

### 2026-12-30 — What's in a stuck connection's way, found by squeezing past it

- Five ideas from reading how Freerouting and TraceMaker work (ideas only, no code: both are GPL), each tried by itself on `core` (52 boards) and the 124 `train` boards not in it, Route at 5,000 steps, on one `c8g.24xlarge`. Open before: 89 and 768.
- **Kept, squeezing past** (`tuning.rip_up.squeeze`, `Pass::squeeze`): going over the best ways last, a connection still open is first routed leaving other tracks and vias 0.8, then 0.6, then none of their gap (`Router::relaxed`), and the routes it comes too near are taken up and laid again by the real rules. `core` 89 → 62, 8 boards better and none worse; `train` 768 → 656, 29 better, 2 worse by one each (`kharon386_main`, `protoesp`). 2% more CPU, timed with nothing else on the box.
- It isn't just more tries: half as many steps again gave 87, and rip-up let to take up more gave 83 with 5 boards worse, for 66% more CPU. Right through at once (`[0.0]`) gave 65, 3 worse.
- **Kept, failed searches remembered** (`tuning.memory.kept`, `engine/memory.rs`): a search that found no way isn't made again until copper near enough to matter changes. The same copper on all 176 boards, 5% less CPU, 10% less time with 12 threads.
- Put together the two went wrong: no way by the real rules was told to a search with smaller gaps. The gaps are now part of what a search is known by.
- **In but off, smaller vias** (`tuning.small_via.on`, `engine/small_via.rs`): a connection with no way tried with the smallest via the board's rules allow. With squeezing, `core` 62 → 58 and `train` 656 → 606. On JLCPCB's two-layer minimums that's a 0.51 mm via with a 0.15 mm hole, which may cost more.
- **Left out, a better guide for Maze's search**: 95 open on `core`, 3% more CPU. **Left out, retries that wander**: 86, or 85 with more chance in them, as many boards worse as better.
- KiCad's check of `core`: 312 open → 272, and 261 with smaller vias. Its rule faults are about as many as before.
- `baseline.json` written again. Improve on `sizif128` and `ghoul` isn't in it: they ran out of time in the last one too.
- Found, not fixed: the two rules in `docs/evals.md`, Left for later; `suggest-topo` breaks a spacing rule on `PowerRiser_v2.2`, before this as well.
- No saved field. Tests: `engine/memory.rs`, `suggest/rip_up.rs`, `tests/small_vias.rs`.

### 2026-12-30 — Smaller vias, a choice beside the Route button

- Options has a row **Vias**: the usual size, or the board's smallest where nothing else makes a connection. Off to begin with, as small holes can cost more; the tooltip gives the size on this board (`Board::smaller_via`), and it's dimmed where the rules allow none smaller. Kept with the other choices (`RouteChoice::small_vias`), and in ⌘K.
- A run routes a copy of the drawing that says it may (`Board::small_vias`, `board::allowing_small_vias`), so every stage and thread goes by it with nothing passed along. It's never saved, and a board kept doesn't have it (`Improved::onto`). `tuning.small_via.on` still turns it on for the eval.
- Not for Shorten, which finishes no connections, or the server, which has no argument for it yet.
- No saved field. Tests: `tests/small_vias.rs`, `route_button/tests.rs`, `route_choice.rs`.

### 2026-12-30 — Vias keep the board's least ring, and copper its gap from plated holes

- New vias were 0.6 mm with a 0.3 mm hole, or the board's least via and hole, never its least ring. `Board::new_via` counts a Custom board's ring too, for routing, the Via tool, stitching and the smaller vias' idea of usual. JLCPCB's and PCBWay's rings aren't counted: JLCPCB lists its ring for parts' holes, and asks a via to be only 0.1 mm wider than its hole, so their boards keep 0.6 mm.
- `FabLimits::plated_hole`: how near other nets' copper may come to the edge of a plated hole, a pad's or a via's, whatever its ring. It's a field of its own, not `bare_hole`, so a mounting hole's gap someone typed isn't suddenly every pad's. A KiCad board brings its `min_hole_clearance`, unless its project makes that check a warning or less. The Custom fab's card has it as Hole edge to copper.
- Design Check measures it exactly, for tracks, vias and pads of other nets (`copper_index/spacing.rs`), and as Too close it's in the eval's gate. Routing (`Router::needs`, `via_needs`), PathFinder's marks and pours take a hole's room past its narrowest ring (`PadSite::ring`, `FabLimits::past_ring`), so may keep a hair farther off an off-centre hole. None of the 77 boards KiCad has clean breaks it.
- `core`, Route, 5,000 steps, judged by KiCad: `annular_width` 313 → 0, and the 42 short by a hair too; `hole_clearance` 191 → 181. Only 10 of those were this rule, all on `oasis`'s `pcb`: 166 are a bare hole's pad asking for a clearance of its own, and the rest custom rules, net ties and one odd pad (`docs/evals.md`, Left for later).
- Open, by eCad's judge, 62 → 62; by KiCad's 272 → 276, all four ground pads cut off from KiCad's pour, two each on `STM32H7_GuitarPedal` and `sizif128`. Of the 52 boards the copper differs on those and `pcb`. CPU 3,151 → 3,127 s. `sizif128` has 262 → 417 vias and took 469 → 759 s.
- Chance rather than cost: Thorough, 1,000 steps, three seeds on `STM32H7_GuitarPedal`, `sizif128` and `sizif128_0b0235` leaves 90 → 89 open by KiCad.
- Outside `core`, Route: no `annular_width` left on `RKD` (174 before), `Bad_Thing` (39) or `sizif128_0b0235` (199). `RKD` has 155 of 156 → 153 routed, for bigger vias in the same room. `RKD_943d37` wasn't seen: it took 1,004 s before, and was stopped at 1,500 s with other work on the machine.
- Not written again: `baseline.json`.
- Drawing version 3, revision 8. Tests: `rules/fab.rs`, `copper_index/tests.rs`, `route/tests.rs`, `engine/tests.rs`, `pour/tests.rs`, `board_copper.rs`, `kicad/board/rules.rs`, `tests/small_vias.rs`, `tests/format.rs`.

### 2026-12-30 — Smaller vias at JLCPCB keep the usual hole

- The smaller via was sized by JLCPCB's ring for a part's plated hole, which made it 0.51 mm with a 0.15 mm hole (0.45 mm on four layers). Its capabilities page says a via needs only 0.1 mm more than its hole (0.15 mm preferred), and that a 0.15 mm hole costs more at any size.
- Now it's 0.5 mm on two layers and 0.45 mm on more, with the usual 0.3 mm hole (`Fab::small_via`, read by `NetLimits::smallest_via`). None with copper over 1 oz, as before.
- PCBWay and Custom go by their ring as they did. The tooltip says it can cost more only where the hole is smaller than usual.
- The eval doesn't show it: its boards all have their own minimums.
- No saved field. Tests: `rules/fab.rs`, `tests/small_vias.rs`.

### 2026-12-30 — Pads keep their own clearance

- A KiCad pad's own clearance, or its footprint's where it has none, comes in as `Pad::clearance` (`kicad/footprint.rs`, `OwnClearance`). As in KiCad it's in place of the nets' gaps, wider or narrower, the wider of two pads' counts, and the board's minimums still hold (`NetLimits::gap_by_pad`). A clearance of 0 counts only in files from KiCad 9 on; before, it meant none.
- Design Check (`copper_index/spacing.rs`), routing (`Router::needs`, and so `via_needs`) and pours (`pour/fill.rs`) keep to it. A pour's own wider gap still counts, and its own net's pads keep the pour's gap for their spokes. For a bare hole it's from the hole's edge.
- Only such a pad is filed farther out in the copper index, so a mounting hole asking for 2 mm doesn't make every search on the board look that far (`widest_gap` is as it was).
- Net ties' joined pads (`net_tie_pad_groups`) don't get one, as KiCad lets them be; a solder jumper's halves aren't held to each other, as before.
- The three clean boards that needed it (`analog-toolkit`, `scart_duplicator`, `16Ch-Sensor-Hub`) meet their rules, so they're off the corpus test's `DIFFERENCES`. All 235 boards still join up.
- `core`, Route, 5,000 steps, pin swaps off, judged by KiCad: `hole_clearance` 181 → 15, `clearance` 214 → 185. Open 276 → 267, by eCad's judge 62 → 58 (`minuet` 5 → 1). `ghoul`, all routed as before, has 8% more track and 359 → 400 vias to keep off its 200 switch holes. Times weren't compared: other work was on the machine.
- Found, not fixed: a bare hole whose KiCad pad is wider than its hole (`docs/evals.md`, Left for later).
- Not written again: `baseline.json`.
- Drawing version 3, revision 9; footprint revision 3. Tests: `copper_index/tests.rs`, `route/tests.rs`, `pour/tests.rs`, `rules/limits.rs`, `tests/kicad_board.rs`, `tests/polygon_pads.rs`, `tests/format.rs`.

### 2026-12-30 — Smaller vias on to begin with at JLCPCB

- **Vias** in Route's Options begins at smaller for boards made at JLCPCB, whose smaller via has the usual hole and costs no more, and at usual for PCBWay's and Custom. The two are kept apart (`RouteChoice::jlcpcb_small_vias`, `small_vias`), so turning it on or off for one leaves the other alone.
- A choice saved before this counts for the other boards; JLCPCB's begin on.
- Where the rules allow none smaller it shows as usual, and clicking it changes nothing.
- The eval and the server are as before: off unless asked for.
- No saved field. Tests: `route_choice.rs`, `route_button/tests.rs`.

### 2026-12-30 — No silkscreen on bare copper

- The silkscreen files had whatever the footprints draw, over pads too, and left the fab to clip it. Now the solder mask's openings, each at its own size, are cleared from each face's silkscreen (`GerberWriter::clear_pads`, `mask_openings` in `gerber/manufacturing.rs`). Pads the mask covers, and vias, which it always covers, are still printed on.
- A hole in an opening (a notched pad's) is cleared as well: filling it again would print where nothing was drawn.
- The board view paints every part's silkscreen under all the bare pads (`draw_silk`, `draw_pads` in `render/board.rs`). Text, and a later part's outline, used to go over them. It stops at the pad's edge, not the opening's, 0.05 mm out.
- Design Check's Silkscreen on pads still warns, as part of the drawing goes missing, but not for pads the mask covers.
- No saved field. Tests: `gerber/mod.rs`, `tests/dfm.rs`.

### 2026-12-30 — Default references clear of the pads

- A footprint that places no reference had it in its middle, where bare pads now cut it: a pin header's or an 0805's was mostly gone. `reference_spot.rs` keeps it there only if it's clear of every solder-mask opening and bare hole, at its usual size or the least, 0.8 mm.
- Otherwise it goes beside the part, above, below, right or left, clear of other parts on that face, text, other references and the board's edge; with no such place, over the part between its pads; then beside it over something else's drawing; and with nowhere at all, in the middle as before.
- Worked out for the whole board at once, so that references keep off each other. The board view, the Gerbers and the examples' pictures all use it, in place of a copy of the sum each. The view works it out as it paints: 2.3 ms for the macro pad's 26 parts in a debug build.
- `Samples/` has its four pictures built again; the examples repo's own need `ecad-examples build`.
- No saved field. Tests: `reference_spot.rs`.

### 2026-12-30 — Acid traps judged by the gap, and filled with an arc

- An acid trap was any two tracks meeting at under 90°, by their points. Two leaving one pad 45° apart were reported though the pad covers the wedge between them (all five on the 36Keys boards), and a track joining another part way along was missed.
- `wedge.rs` finds the gap itself: where the edges of two pieces of a net's copper cross with none of its other copper over it, and the angle there. Check (`dfm::acid_traps`) reports those between tracks, and between a track and a pad or via, that no other pad or via, teardrop or pour of the net covers. A gap that opens past a right angle within half the track's width isn't one. A waiver of two tracks' joint still holds; a pad's or via's is known by the pad or via, the sharpest on each layer.
- With the board's `teardrops` on, `teardrop::teardrops` also fills each wedge out to an arc touching both sides, a track running past a pad's edge included. Its radius is the track's width, or a half or quarter of it where that would come too near other copper or the board's edge.
- The copper's own wedges are filled first, then those the teardrops leave: a teardrop can end over a wedge's tip with the gap still open.
- On five 36Keys boards: 5 false alarms gone, 15 real ones found (7, 6, 2, 0, 0). With teardrops on one is left, a 0.09 mm slot beside a pad that no arc fits. Most example boards have 1 to 5, and none with teardrops on. About 10 ms a board (release).
- `ecad-examples draw` turns teardrops on where that leaves less for Check to say, and so have the built-in `xiao-weather` and `breadboard-supply`. The examples' own repo needs the same.
- No saved field. Tests: `wedge.rs`, `teardrop.rs`, `tests/dfm.rs`.

### 2026-12-30 — Hide a part's reference or value on the board

- A footprint's card, and the card for several, has a **Labels** row: an eye for the reference, and one for the value where a footprint places it (`board_multi::board_labels_row`). Before, only the schematic's labels could be hidden.
- `BoardPlacement::shown_text` says what a footprint's text shows on a part, for the board view, the Gerbers and the examples' pictures. `reference_spots` gives a part with its reference hidden no spot.
- Saved as placements' `hide_reference` and `hide_value`: drawing revision 10.
- Tests: `gerber/mod.rs`, `edit_tests.rs`, `tests/format.rs`.

### 2026-12-30 — A film of clearing and routing a board

- `make record-routing` films the app on a copy of 36Keys: the whole sheet, a zoom into the board, Delete All Tracks and Vias, then Route (`scripts/record_routing.swift`). It works the real mouse and keys, so the app it's run from needs Screen Recording and Accessibility, and it stops if another app comes to the front.
- eCad runs with a home folder of its own there, so the user's settings and recent files aren't touched. Routing is over when nothing new has been drawn for 4 s.
- It films the app, not the web version: the same run took about 28% longer in Chrome (20.8 s to 16.2 s, on a busy Mac).
- Found and not fixed: in a browser, a press on the question's buttons (`prompt.rs`) reaches the board under it too, and can pick up a part. Linux draws the same question.
- No saved field. No tests: the script is run by hand.

### 2026-12-30 — Choosing what Combine tries next: tried and left out (T1–T5)

- **T1, would choosing better help? Yes.** Of 12 children drawn each time, always taking the cheapest one worth keeping gives as good a board as today's in 0.13 of breeding's CPU by the median (45 of 48 `train` boards bettered; at most 0.75 on 42). 16 of its 96 runs were cut short when spot took the box back, and are read as far as they go.
- **T2, a rule:** a child of the best board first, then the kind of change that has most often paid. On T1's logs it takes 0.24 to 0.26 of today's CPU for each new best board. "Kept", which the plan counted, is the wrong measure: a child is kept for bettering the board most like it, which may be a poor one.
- **T3, a random forest:** trained on the example boards, it saves 81 or 82% of the CPU per new best board against the rule's 76%, not the 10 points more it needed. By the gate as first written, on children kept, it passed (60% against 24%), but that forest finds fewer new bests than today's choice. The measure was changed after seeing T2's numbers and early ones for the forest.
- **T4, the rule in real runs:** `quick`, three seeds: as good a board in 0.83, 0.99 and 1.40 of the CPU by the median, never on 6, 7 and 11 of 24. Two seeds of three are under 1, as the gate asks, one of them barely. The same copper on 1, 3 and 12 threads on six boards. Not checked: `--repeat 2`, stopping and carrying on, and what choosing itself costs.
- **T5, stopped early:** 38 of 71 boards on each seed (`core`, and the `train` boards Route leaves open, but for 18 that Route alone takes over 200 s on). No seed passes either way so far, and no more boards fail or break rules:

| Seed | Open, at 0.8 of the CPU (≤ 1) | Quality, at 0.8 (≤ 1) | Open, at the same CPU (≤ 0.95) | CPU to as good a board |
|---|---|---|---|---|
| 1 | 0.962 | 1.006 | 0.962 | 0.86 |
| 2 | 1.015 | 1.009 | 1.014 | 1.06 |
| 3 | 1.031 | 1.003 | 1.012 | 1.10 |

- It isn't a full verdict: the 33 boards not run could move the averages. The worse boards' pictures weren't looked at, and `held-out` wasn't.
- Why a gain on single choices goes away in whole runs wasn't measured. A likely reason is that always working from the best board uses up its easy gains; T2's logs only ever show one step.
- Nothing changed in the app or the eval. The rule, the log of every child drawn and the scripts are on the branch `try-ranking`; the logging is 760 lines, too much to keep for this. Results: `evals/tries-t1`, `evals/tries-ours`, `evals/choose*`.

### 2026-12-30 — A press on a question stops there

- In a browser and on Linux, where eCad draws its own questions (`prompt.rs`), a press on one also reached the drawing under it. The release didn't, so Delete All could pick up a footprint, which then followed the pointer. The question now takes every press (`occlude`), as the app's other overlays do. macOS and Windows ask with dialogs of their own.
- Tried in Chrome with the press that used to pick up SW6 on 36Keys: it stays, and nothing is selected. Not tried on Linux, which has the same code.
- No saved field. Tests: `prompt.rs`.

### 2026-12-30 — Picking parts on top of each other

- A click on the board took the last footprint in the file under the pointer, whichever side it was on, and the others there couldn't be reached. Now `SheetView::board_placements_at` lists them all: first the side looked at (or the one that stands out, when the other layers are dimmed, grey or hidden), then one with a pad there, then the smallest. One the pointer is only just outside counts when it's inside none.
- Clicking again in the same place (`pressed_there`) picks the next one, then a via in the pad, then the first (`board_next_under`, taken when the button is let go without a drag, as the via in a pad was). The hover outline shows which a click picks (`board_hover_at`). A press on the selected part drags it even with another over it. A track still wins over parts, but on a pad, and clicking it again doesn't reach them.
- Tried on a copy of 36Keys, whose U1 and U2 are back to back.
- No saved field. Tests: `edit_tests.rs`.

### 2026-12-31 — A Linux app, built and packed

- GPUI's `x11` and `wayland` are on (`Cargo.toml`); without them a Linux build had no windows to open. Windows carry the name of the `.desktop` file (`APP_ID` in `main.rs`), so a desktop gives them eCad's icon.
- `make linux`, run on Linux, makes `build/ecad-linux-<arch>.tar.gz` (`scripts/linux_package.py`): the program, the starter library, the icon, the `.desktop` file, the file types and `install.sh` (`Resources/linux/`). The installer leaves the program where it was unpacked: `~/.local/share/ecad/Library`, where a usual install would put the starter library, is the user's own.
- Only `.ecad` opens eCad. `Info.plist` claims `.ecadpart` too, but opening one that way fails, as `read_drawing` takes only drawings. Not fixed on macOS.
- CI's new `linux` job (`build.yml`) lints, tests and packs the app on Ubuntu 22.04 and tries the installer. Written, not run yet.
- From the Mac, the app and its tests pass clippy for x86 Linux; it can't be linked there, without Linux's `xcb`, `xkbcommon` and `fontconfig`. The packer and installer were tried with a stand-in program. eCad hasn't been started on Linux.
- No saved field.

### 2026-12-31 — A part's file opens

- `Info.plist` says eCad opens `.ecadpart` files, but one sent by Finder, or named on the command line or in File ▸ Open, was read as a drawing and refused. It now opens in the part editor: `Opened::Part` in `main.rs`, in a window of its own over a new drawing, and `SheetView::load_path` over the drawing showing. Both go to `edit_part_file` (`library_edit.rs`).
- A part outside the library saves to its own file and is known by its whole path, so no copy in a drawing is redrawn from it (`path_in`). Parts don't join the recent list. Not in a browser, where the saved part would be out of sight.
- The Linux `.desktop` file now claims `.ecadpart` as well.
- Tried on macOS in a scratch app bundle, with `open -a`: at launch, and while running.
- No saved field. Tests: `library_edit.rs`.

### 2026-12-31 — The Linux packer in Rust

- `scripts/linux_package.py` is now `ecad-package linux` (`crates/ecad-package/`, with the `tar` crate), which `make linux` runs; CI lints and tests it. New tools here are written in Rust.
- Its archive unpacks to the same files, with the same modes, as the Python one's.
- No saved field. Tests: `linux.rs`.

### 2026-12-31 — The neat tracks, breeding and demand map plans retired

- Deleted `docs/neat_plan.md` (N1, N2 and N5 done, N3 and N4's tie-break left out); it's in git history before this commit.
- Deleted `docs/breeding_plan.md` (G1 to G5 done but for a new baseline) and `docs/demand_map_plan.md` (stopped at D1, whose gate failed) too.
- What they left for later is in the roadmap's Later list, and the docs and comments that pointed to them are updated.
- No saved field.

### 2026-12-31 — Swap sets chosen in the Pins card

- The Pin swaps card, with its sets typed as `1 2; 5-8`, is gone. Each pin in the Pins card has a Swap box with its set's letter, a list to choose from (Stays put, the sets, New set) and shift-click to fill a run (`sheet_view/swap_column.rs`). A letter is grey, with the reason in its tooltip, when its pin can't trade.
- Pins that can swap are drawn in their set's colour on the sheet, in place of an orange ring much like the design check's, and the letters match (`settings::canvas::swap_set`). `swaps::swappable` now gives each pin's set.
- A set of one pin is kept, waiting for another: `swaps::put_in_set`. `swaps::set_of` finds a pin's set; `parse_sets` and `format_sets` went with the card.
- The Pins card's Net boxes are gone, as the sheet shows the nets. Its columns now line up, and names have the room.
- The units it trades with are said at the card's foot. Parts back to back get a check box, Swap together with U2, ticked as before unless cleared (`swaps::set_paired`): `swaps::back_to_back` finds them, and `twins` leaves out the pairs cleared, so the sheet, suggestions, Swap all and the server all follow.
- Drawing revision 11: `unpaired`. Tests: `swap_column.rs`, `tests/swaps.rs`, `format.rs`.

### 2026-12-31 — The other Python scripts in Rust

- The web build's three are commands of `ecad-package`: `library` (was `web/pack_library.py`), `site` (`web/fingerprint.py`) and `serve` (`web/serve.py`). The pack and the site are the same, byte for byte. The server sends the same files, types and headers for threads, and an `ETag`.
- `make cover` runs `ecad-examples cover` (`cover.rs`, was `docs/cover.py`), which draws an SVG and has `resvg` make it a PNG; no Pillow. Beside the Python's own drawing calls, everything is in the same place. It leaves out hidden labels, as the app does: the Python drew the XIAO's name across the push button. `cover.png` is drawn again, with the XIAO.
- `ecad-font` (`crates/ecad-font/`, was `tools/fontobene_to_rust.py` and `fit_arcs.py`) makes `glyphs.rs`: the same but for the line that names it, with and without `--lines`.
- The Makefile finds cargo's folder with `sed`.
- Python still: `scripts/kicad_judge.py`, which has KiCad's own Python (`pcbnew`) do half its work, and a few lines in `scripts/aws/breeding_g4.sh`.
- No saved field. Tests: `library.rs`, `site.rs`, `serve.rs`, `cover.rs`, and in `ecad-font`.

### 2026-12-31 — No dots on swapped pins

- A pin swapped and not yet reviewed no longer has an orange dot on the sheet; Swaps to review still lists each swap. `swaps::shown` went with it.
- The Swap column's tooltips say that auto-routing does the swapping, and where it's turned on (May change, for Improve and Combine).
- No saved field.

### 2026-12-31 — The flat nRF54 XIAOs beside the others

- `XIAO-nRF54L15-SMD` and `XIAO-nRF54LM20A-SMD` are in `Library/Boards/Seeed XIAO` with the other XIAOs, not in `Library/ICs`, where they were hard to find. Their names and contents are the same.
- A user's own library is given them in the new folder and keeps its old copies in ICs: `starter_library::update` moves footprints, not parts.
- No saved field.

### 2026-12-31 — Colour themes for the schematic

- `sheet_theme.rs`: `SheetTheme` (eCad, eCad Dark, KiCad, Altium, EasyEDA, LibrePCB, Nord) and the `SheetColours` each draws in. `SheetColours::of` gives an item's colour: the theme's for its kind when it's in plain ink, else its own, lightened on dark paper until it can be read (`readable`), as rails, classes and swap sets are.
- With net colours on, nets start in plain ink (`with_plain_nets`), or a theme's green wires would read as ground. Selected and hovered parts are lighter blues on dark paper.
- `PageContext` carries the colours, so the whole sheet follows them, with Arrange's ghosts and parts being placed. eCad's own theme draws as before. Exports don't change.
- Chosen from the Theme row of the sheet's details. The menu is the board's: `theme_menu.rs` now takes either kind of theme (`Theme`). Its picture is `render/sheet_sample.rs`, painted by `paint_page`.
- The other programs' colours are close to theirs, not copied from their files, and symbols aren't filled as KiCad's and Altium's are.
- Kept in `sheet-theme.txt`. No saved field. Tests: `sheet_theme.rs`.

### 2026-12-31 — Change a part for another

- **Change Part…** in a part's details, or from Cmd-K, puts another library part in its place as one undo step: `part_change::change`. Its reference, place, swap sets, not-connected marks and pairing stay; the symbol, name, footprint and datasheet are the new part's.
- Pins are matched by name, then by number where there are no names to go by. Wires follow their pin (`Follow::move_each`), or net labels join them where there's no room. The nets are compared before and after, and the change is refused, leaving the drawing as it was, if any would be joined or cut.
- `sheet_view/part_picker.rs` chooses the part in the Library activity, as footprints are chosen, and says first which wired or swapping pins the new part lacks. What the two choosers share about the sidebar is in `library_state.rs` (`SidebarWas`).
- No saved field. Tests: `part_change/tests.rs`, `part_picker/tests.rs`.

### 2026-12-31 — Straight text, or curved, from the Aa button

- Holding the Aa button, or right-clicking it, opens a menu: Straight or Curved (`sheet_view/text_menu.rs`). A click places the kind picked last (`TextShape`, kept in `text-shape.txt`). It was always curved before.
- A lone text's details have Shape, to change one already placed: `Primitive::set_straight_text` keeps the middle of the words where it was.
- Straight text has one handle, so dragging it can't bend it, and PDF and SVG exports turn it by its angle, as the sheet does.
- No saved field: a straight text's `radius` is 0, as it always could be. Tests: `primitive/edit.rs`, `text_menu.rs`, `text_shape.rs`.

### 2026-12-31 — Your own text on the board

- **Aa** in the PCB toolbar (`ToolbarItem::BoardText`, `Tool::BoardText`) drops a text at a click, its words ready to type (`sheet_view/board_text.rs`). Its details have its words, layer, face, position, height, angle and shape. The sheet's Straight or Curved menu (`text_menu.rs`) serves both buttons.
- Loose drawing on the board (`Board::drafts`) is a footprint being drawn and never reaches the Gerbers, so text that's made is kept apart, in `Board::texts` (`board_text.rs`). `BoardText::strokes` is what both the board view and the silkscreen Gerbers draw, by `gerber::bent_strokes`: each letter turned round the arc, its curves still true arcs.
- Moving, turning, flipping and deleting go through `placement_edit.rs` and `rotate_drafts`. Design Check's Silkscreen on pads finds text over a pad. The server's `copper` lists texts and `delete` takes them; the examples' pictures draw them.
- A footprint being edited has no text tool: only its pads and drawing would be kept.
- Drawing revision 12: boards' `texts`. Tests: `board_text.rs`, `gerber/mod.rs`, `placement_edit.rs`, `tests/dfm.rs`, `tests/format.rs`, `sheet_view/board_text.rs`, `ecad-api/tests/editing.rs`.

### 2026-12-31 — Packages for Linux and the Mac from main

- `build.yml` has a `macos` job again, for pushes to main only: it packs the app, opens the disk image to check its signature, program and library, and keeps `ecad-macos-arm64.dmg` with the run. The `linux` job keeps `ecad-linux-x86_64.tar.gz` as before. Written, not run on GitHub yet.
- `make macos` puts what `make app` builds on a plain disk image with `hdiutil`, beside a shortcut to Applications. The app is signed ad hoc, not notarised, so a downloaded copy has to be allowed in System Settings (`docs/using.md`). Apple silicon only.
- No saved field.

### 2026-12-31 — Packages on GitHub Releases

- `build.yml`'s new `release` job puts the Linux and Mac packages on one GitHub release, `latest`, once both jobs pass on a push to main. Each push replaces the last one's files and moves the tag, so the links to download stay the same.
- No saved field.

### 2026-12-31 — Move the PCB to another sheet

- A sheet tab's right-click menu has **Move PCB to This Sheet** (`SheetView::move_board_to_sheet`, `Drawing::move_board_to`), greyed out where the board already is or there's none. The board keeps its place on the sheet and all that's on it, and the sheet is shown fitted to the window. One undo step.
- No saved field. Tests: `model/pages.rs`, `sheet_view/edit_tests.rs`.

### 2026-12-31 — Each file in a window of its own

- Open…, Open Recent and Examples… open a new window rather than taking the drawing's place (`windows::open_path`, `SheetView::open_copy`), as files from Finder did. An untouched new drawing (`SheetView::is_untouched`) gives its window up to the file, and a file open already, or whose part is being edited (`shows_file`), has its window brought to the front. In a browser they replace the drawing, as before.
- A new window is set off from the one in front, on its screen (`windows::set_off`); it used to open exactly over it. Windows open one after another, so several files at launch are set off too.
- On macOS a window's saved height had its title bar in it, so the window grew by that much each launch; `windows::title_bar` takes it off.
- What opens windows moved from `main.rs` to `windows.rs`.
- No Window menu, and on Linux a file opened from the file manager still starts a second eCad.
- No saved field. Tests: `windows/tests.rs`.

### 2026-12-31 — Copy from one drawing to another

- ⌘C puts the selected parts on the system's clipboard (`sheet_view/clipboard.rs`), not in the window, so they paste in another window, or another eCad. `clip.rs` (`ecad-core`) writes them as a drawing in its text form with only those parts and their footprints, and `Clip::paste` puts them in: fresh ids, a new reference for each one taken, and footprints the drawing hasn't got.
- Units of one part copied together stay one part (`Part::reassign_all_ids`); each used to become a part of its own.
- Copying with nothing selected leaves the clipboard alone. Text boxes and pin tables ignore parts on it. A browser keeps what's copied in the page, as it can't read the clipboard freely.
- No saved field: `copiedFrom` is only in the clipboard's text. Tests: `clip.rs`, `sheet_view/clipboard/tests.rs`.

### 2026-12-31 — Copper in micrometres

- Copper is shown as a thickness, 35 µm rather than 1 oz (`Board::copper_thickness`): in what raises the cost, and in the fabrication notes, which give the ounces too as fabs ask for either.
- The Board card has a **Copper** row, 35, 70 or 105 µm (`SheetView::copper_row`, `COPPER_WEIGHTS`), and any other thickness the file gives. There was no way to change it before. One undo step.
- A file may give `copper_weight` in either unit, `"1 oz"` or `"35 µm"` (`Board::copper_ounces`): drawing revision 13. eCad writes ounces (`Board::set_copper_ounces`), as an older eCad would read "35 µm" as 35 oz.
- Tests: `rules/fab.rs`, `tests/cost.rs`, `tests/format.rs`, `sheet_view/edit_tests.rs`.

### 2026-12-31 — Turn a footprint to any angle by hand

- A footprint selected on its own, and not locked, has a handle below it on the board (`sheet_view/turn_drag.rs`, `render::TurnHandle`). Dragging it turns the footprint about its origin, stopping every 15°, or every 1° with Alt, with the angle shown. Until now **R** gave only quarter turns, and other angles had to be typed.
- `BoardDrag::Turn` takes one undo step, and its routes follow as a move's do (`dragged_placements`). A click on the handle changes nothing.
- No saved field. Tests: `sheet_view/turn_drag.rs`, `sheet_view/edit_tests.rs`.

### 2026-12-31 — Quicker builds while developing

- `make quick` builds and runs the app with a new profile, `quick`: optimised, but with no LTO, more codegen units and incremental. After an edit to `ecad-core` it rebuilds in about 15 s, where a release takes about 135 s.
- Debug builds keep only our own code's line numbers (`[profile.dev]`): a clean build of the app went from 47 s to 40 s and its folder from 2.7 GB to 1.3 GB. A rebuild after a small edit is no quicker, about 3.6 s either way. `CARGO_PROFILE_DEV_DEBUG=full` is for a debugger.
- `CRANELIFT=1` on `make build` or `make run` compiles our code with Cranelift, into `target/cranelift`: 38 s clean, no quicker after a small edit. Not for tests: on macOS a panic in its code ends the program, so those that catch one abort.
- `.cargo/config.toml` gives eCad its own `target`, so a build doesn't wait for another project's.
- Timed on a Mac with other jobs running, 8 build jobs, so roughly. No saved field.

### 2026-12-31 — Design Check sees a via too close to another net's pad

- A via's copper was measured against tracks, other vias and holes, never against another net's pads: one 0.02 mm away passed. Routing kept the gap, so it was vias put in by hand or that came with a board. `via_pad_too_close` (`copper_index/spacing.rs`) now asks what routing does: the larger of the nets' gaps and the fab's for a via, or for a drilled pad.
- It's Too close, so in the eval's gate. `core`, Route and PathFinder, 1,000 steps: none on any board. None of the 77 boards KiCad has clean breaks it.
- Made on 2026-12-30 on a branch and merged now. The eval was run before pads kept their own clearance, and not again; where a pad has one it's in place of the nets' gaps here too, and the fab's still hold.
- No saved field. Test: `copper_index/tests.rs`, `spacing_keeps_a_vias_copper_from_other_nets_pads`.

### 2026-12-31 — Publish the web app from CI

- `build.yml`'s new `publish-web` job puts the web app at `ecad.do.id.au` on each push to main, once the `web` job has built it and the `linux` job's tests pass. It publishes the site that `web` built, kept with the run as `website`. Pull requests build the site but don't publish it.
- It takes the place of `web.yml`, which ran only by hand. Its one run, on 2026-12-26, did publish, then waited on `web/check_site.sh` until it was cancelled: Cloudflare answers GitHub's machines with 403. So a 403 there is now a warning, and the site's headers have to be checked from elsewhere. `make deploy-web` still publishes from this computer.
- Not run on GitHub yet. No saved field.

### 2026-12-31 — Acid traps filled with teardrops off too

- Sharp wedges were filled only with the board's `teardrops` on, so a board without them had its traps reported and left. `teardrop::for_board` now fills them on every board, and `teardrops` is only for the flares at pads and vias. The board view, pours, Design Check and Gerbers all take them from there.
- On 36Keys-2-layer with teardrops off, 10 traps go to none. On 27 boards (the 36Keys copies, the multivibrators and `Samples/`) one is left, the 0.09 mm slot no arc fits, and Check still reports it.
- `ecad-examples draw` no longer turns teardrops on to be rid of traps.
- No saved field. A board made again gets the fills in its Gerbers. Tests: `tests/teardrops.rs`, `tests/dfm.rs`.

### 2026-12-31 — Wider arcs where sharp corners are filled

- The arc filling a sharp wedge has twice the track's width as its radius, or 1.5, 1, a half or a quarter of it where that doesn't fit (`teardrop::ARCS`). It was the width at most, which still looked notched on 36Keys-2-layer.
- A wide fill can reach round copper of another net that sits in the gap, with its edge clear of it: `teardrop::surrounds` turns that size down.
- No saved field. Tests: `teardrop.rs`.

### 2026-12-31 — A gap between a via and its own net's pad, joined by a track

- With vias kept out of pads, a new via had only to clear its own net's pads by nothing, so the router put them edge to edge. A touch counts as joined, so a pad could be connected by its via's rim with no track: 36Keys-2-layer had 21 of its 72 vias within 0.03 mm of a pad.
- A new via now stands `tuning.topo.pad_gap`, 0.2 mm, off a pad of its own net, so only a track joins them. Where vias may go in pads, one with its middle on the pad (`Router::may_be_in`) is as before, but one over the pad's edge or just beside it isn't allowed. `Router::via_needs` has the gap, so both engines, PathFinder and pour stubs keep it; pushing asks `Router::crowds_own_pad`, and stitching `BoardCopper::bars_via`, which takes the via's net.
- **Re-route to match** counts a via nearer than that as against the options, so it puts right boards routed before. Vias placed by hand aren't held to it.
- 36Keys-2-layer routed afresh, 1,000 steps: all 81 connections with and without the gap, Route 77 → 75 vias and 1,445 → 1,460 mm, Improve 77 both ways and 1,354 → 1,355 mm. None is nearer than 0.15 mm, where 40 and 29 pairs of via and pad were.
- Measured with Route, 1,000 steps, against a gap of 0 (the old rule there, as the corpus allows vias in pads). `quick`: clean 17 → 20, open 141 → 143; 0.1 mm gave 18 and 142. `core`: open 230 → 192, clean 36 → 35, no rules broken, quality ratio 1.016, 4,911 → 5,259 vias.
- Four `core` boards went from clean to open. At 5,000 steps `ghoul` is clean again, but `BLDCM-Power`, `door_bell` and `reflow-hot-plate` each have one connection left that needs the closer via. A smaller gap where nothing else gets through would be the fix; not done. `trellis_core` stays clean with 31% worse quality (63 → 122 vias); not looked into.
- `baseline.json` wasn't run again: it's a 5,000-step run of five routers made on EC2.
- No saved field. Tests: `tests/rematch.rs` (`a_via_kept_out_of_pads_stands_off_them_and_a_track_joins_it`, `a_route_whose_via_only_touches_its_pad_is_laid_again_with_a_gap`), `tests/pour_link.rs`.

### 2026-12-31 — A margin between silkscreen and pads

- The silkscreen was cut exactly at the solder mask's openings, so a print slightly out of line could still land on a pad. It's now cleared `SILK_MARGIN`, 0.1 mm, further out (`gerber/manufacturing.rs`): 0.15 mm from a pad with the usual 0.05 mm mask margin. The mask files are unchanged.
- References eCad places already kept that far from an opening; `reference_spot.rs` now uses the same constant.
- The board view still stops silkscreen at the pad's edge.
- No saved field. Tests: `gerber/mod.rs` (`silk_is_cleared_where_the_mask_is_open`).

### 2026-12-31 — A via may go nearer its pad where nothing else gets through

- A connection with no other way is tried again with its via nearer its own net's pad: `tuning.topo.pad_gap_least`, 0.05 mm, in place of `pad_gap`'s 0.2. It still never touches, so a track always joins them. `Router::crowding` is the router that allows it, used by `plan_connection_in` before a smaller via is tried.
- In rip-up it waits for the last pass, with narrow ends (`small_via::has_last_resort`), so it takes no room others need. Not in Tree search, where a second try for every stuck connection used up its budget. Not on a one-layer board, which has no vias.
- **Re-route to match** takes such a way only where the old one was worse, as with a via touching its pad.
- Measured with Route, 1,000 steps, `core`, against 0.2 mm with no fallback: clean 35 → 36, open 192 → 193, open ratio 0.975, quality ratio 1.000, no rules broken; 5 boards better and 4 worse.
- At 5,000 steps, of the three boards the gap had left one short, `BLDCM-Power` is clean again (not at 0.1 mm), though at 1,000 steps it leaves 4 open, from 1. `door_bell` and `reflow-hot-plate` are still one short.
- Tried and dropped: 0.05 mm everywhere from the start. It finishes `reflow-hot-plate`, but with 33% more track and 172 vias for 95, and `door_bell` is one short even so.
- `core` ran before the one-layer check went in; its boards all have two layers or more.
- No saved field. Tests: `tests/pour_link.rs` (`a_via_with_no_room_for_its_gap_goes_nearer_the_pad_but_never_touches_it`).

### 2026-12-31 — Round ends on a footprint's lines

- The board view drew each line of a footprint with square-cut ends, so lines meeting at a corner left a notch (the 36Keys switch's outline). They now have round ends and corners, as the Gerbers' round pen always gave them.
- `render::RoundStrokes` gathers a part's lines and paints those of one width and colour as one path, so faint ones on the far face are no darker where they meet. `draw_graphic` adds to it, for every footprint layer, the previews and a footprint being drawn (there each piece is painted on its own, to keep its order among the pads).
- No saved field. Seen in the app on a copy of 36Keys-2-layer; no new test, as it's only painting.

### 2026-12-31 — Tracks meet pads and vias square

- A track whose last bend is at a pad's edge, or under the pad, crossed the edge on a slant. It was no acid trap once filled, but it looked wrong. With **Corners** rounded, `square_entry::squared` now moves that bend out along the track, before the arcs are made: straight out from the pad, at least a track's width past its edge, then an arc onto its old line.
- A round pad or via is left straight from its middle, a straight side at a right angle anywhere along it. Within 10° of square is left as it is. One going off slantwise by a corner goes straight out from the end of a side, then across to its old line, by whichever side and place turns it least (`turned`). A track through a pad is done on both sides, and one up to 14 widths long between two pads or vias goes straight from one to the other where that's square to both.
- It's left on its slant where the new way would come too near another net's copper or the board's edge, where its own net's copper joins the piece that would go, at polygon pads, and where what it goes to is too near a corner for two bends (a few 0.5 mm tracks from switch pads to their vias). Boards with sharp corners aren't changed: the way out is seldom at 45°.
- An arc by a pad now keeps straight only as far as the track is under the pad (`square_entry::under`), not the radius of the circle inside it. With teardrops it's as before.
- On 36Keys-2-layer 72 tracks change, and sharp wedges to fill go from 8 to 1, where three tracks meet beside a pad. `Derived::work_out` goes from 35 to about 52 ms there (debug).
- No saved field; the saved tracks don't move. A board made again gets the new ends in its Gerbers. Tests: `square_entry.rs`.

### 2026-12-31 — No thin gaps by a track's own pad

- Four things seen on 36Keys-2-layer once tracks met pads square. A track to a via past a pad's corner ran along beside the pad, 0.03 mm off. Two tracks went into one pad side by side. A track squeezed round its own pad, 0.1 mm off for 2.4 mm, to a via joined to it. And a sharp wedge between a track and a via went unfilled.
- In the finish (`square_entry.rs`, nothing saved): `over_a_corner` takes a short track from a pad to a via straight off the pad's corner, while it covers the corner. `joined_up` ends one of two tracks square on the other where less than the narrower one's width would be left between them at a pad. A way out may also step square onto the track's line carried on, at a price (`STEPPED`), and points a track goes straight on at are dropped, so its arcs aren't made tight for them.
- In what a run hands over (`improve/turns.rs`, saved): a route that runs close beside a pad of its own net stops at the pad (`Change::Stop`), or, where it has to get to the via beyond, goes through the pad's middle for no more length (`Change::Through`, last, as it can be a turn more). Both must leave the board no worse, as before. A board already routed gets this from **Shorten Tracks** or **Improve**.
- `wedge.rs`: the way from a wedge's tip to its fill may clip a curved side by a tenth of the fill's radius; without it a gap by a via was taken for another one.
- On 36Keys-2-layer, tidied, the track goes through the pad: 1,361.4 → 1,360.2 mm, nothing opened or broken. Its acid traps go from 2 to 1 in the finish, and the last is that track's before it's tidied. Design Check counts on four other 36Keys boards are the same with corners sharp and rounded.
- Measured with Route, 1,000 steps, against the commit before: `quick` and `core` both have every board the same, quality ratio 0.999, open 1.000, no rules broken; neatness 1.001 and 0.998. `baseline.json` wasn't run again.
- No saved field. Tests: `square_entry.rs`, `tests/spare_copper.rs`.

### 2026-12-31 — A stub keeps its via, and no track goes round its pad

- 36Keys-2-layer's battery ground had a stub that stopped 0.55 mm short of its via's middle, their copper overlapping by 0.003 mm. Found by replaying Route on copies: breeding crossed two boards and gave one's stub the other's via. A stub's via into a pour isn't in its route's record, so it wasn't counted as copper a move may take up. It's older than today's changes.
- `whole.rs`'s `stub_vias` finds it from where the route ends. `loose` counts it, so a crossing brings it along, and `moves::remove` takes it off with its track, where it used to stay behind. A via given a net, or one another track meets, stays.
- A track end that only touches a via of its net goes on to the via's middle when a run is tidied (`Change::Meet`, first), so **Shorten Tracks** or **Improve** puts right a board saved with one.
- With **Corners** rounded, a track still going round a pad of its own net is taken in at the pad's near corner and through it, for no more length (`square_entry::through_pads`, nothing saved). It shares `own_pad::into_a_pad` with the last pass, so the board needn't be routed again to look right.
- The replay that made the fault (36Keys copies cleared and routed, 7,000 steps, four runs) no longer does. A raw board in one still had another track end grazing a via, which the tidying put right.
- Measured at 1,000 steps against `3ebbc30`. Route on `core`: every board the same, quality ratio 0.999, no rules broken. Thorough on `quick`: as many routed and clean, quality ratio 0.997, 2 boards better and 1 worse: `pmw3360_pcb_jst` by 2.1% (8 → 9 vias, 187.5 → 190.2 mm), still clean. Its run was stopped by its steps and breeds other boards now; its picture wasn't looked into.
- Design Check on 36Keys-2-layer as saved: no acid traps with corners rounded, from 1. Four other 36Keys boards have no more problems rounded than sharp.
- No saved field. Tests: `improve/tests.rs` (`a_stub_and_the_via_it_ends_at_go_together`), `tests/spare_copper.rs` (`a_track_that_only_touches_a_via_goes_on_to_its_middle`), `square_entry.rs` (`a_track_round_its_pad_goes_in_at_the_near_corner_and_through`).

### 2026-12-31 — Pours without slivers, sharp corners or dead copper

- A pour is cut back further than its gaps by a radius, then grown again by it (`pour/rounding.rs`), so what's too thin goes and corners come out round. It only takes copper away, so gaps hold. The room round a rectangular pad has round corners too (`outlines::rounded_rectangle`).
- Two widths. 0.25 mm (KiCad's own least) is what a pour looks like. A neck between that and the fab's narrowest track stays only where it joins two pieces, or is all that reaches a pad, track or via (`pour/necks.rs`). With 0.25 mm alone 36Keys-2-layer lost two connections, through necks of 0.1 to 0.15 mm.
- Dead copper (`pour/dead.rs`): pieces that reach only vias and tracks leading to no pad go as well (`take_out_floating`), as do scraps under 1 mm² at one pad. A spoke with something in its way is left off. A piece crossed by the middle of a track now counts as reached, and a blind via only on its own layers. A pour drawn from a pad's middle gets whole spokes, moved inside its outline (`fill::aside`).
- `pour/unite.rs` adds up only the contours that cross. `touching_near` skips other nets' copper before measuring, and `pieces_touch` asks of one corner, not all.
- On 36Keys-2-layer sharp corners go from 337 to 14 on top and 267 to 19 on the bottom, with nothing opened.
- Measured with Route on `quick`, 1,000 steps, against `ae58cb3`: no rules broken, 19 boards clean in both, slivers 16 → 11. On the 20 boards that want the same connections, open 18 → 19. The other seven want 47 more, as the old fill counted copper too thin to make as a join: open over all 144 → 167. CPU is up 29%, most of it the pours, each now cut twice. `baseline.json` wasn't run again.
- No saved field. Tests: `pour/tests.rs`, `rounding.rs`, `unite.rs`.

### 2026-12-31 — An example that finds people by radar

- New parts, from their makers' drawings: `Modules/Espressif/ESP32-C6-MINI-1` (the C3-MINI-1's pads, its own pins), `Modules/Sensors/HLK-LD2410C` and `Sensors/VEML7700` (the one that looks up).
- How far the radar's row of pins is from its edge isn't given; it's scaled from the manual's figure 6. It moves only the outline drawn, not the pins.
- `recipes/people-sensor.txt` draws the board, in ecad-examples.
- No saved field.

### 2026-12-31 — Three more examples, and a barrier for mains

- `recipes/sensor-box.txt`, `array-amplifier.txt` and `matter-switch.txt` draw a box of sensors, eight channels of amplifier for a speaker array, and a mains light switch, in ecad-examples.
- New parts for them, from their makers' drawings: `Sensors/SCD41`, `SHT45`, `BMP390` and `ICS-43434`; `ICs/Audio/TAS5825M`, `ICs/Interface/AM26LV32E`, `Connectors/RJ45` and `Inductors/Power/10µH`; `Modules/Power/HLK-PM01`, `Switches/Relay 5V 16A`, `Fuses/Through-hole/5A 250V`, `Resistors/Variable/Varistor 275V` and `Connectors/Screw Terminal/Mains Terminal 3P`.
- The microphone's ring is 16 dots that overlap, with a bare hole in the middle, so no paste goes in the hole. The TAS5825M's pad has 9 vias in its footprint, 0.3 mm where TI draws 0.2, which costs more to drill. How thick the HLK-PM01's pins are isn't given: its holes are 1 mm.
- Recipes can say `sheet` (more than one sheet), `ground` (the ground pours only there), `voltage` and `clear` (per net), and `apart` (nets kept so far from all the rest). With `apart`, parts with no `@` are placed only where the ground is.
- `barrier.rs` measures what `apart` says when a board is drawn and whenever the examples are built or checked. It goes by what copper is joined to, and measures flat, as if all layers were one, so it's never more than the real gap. It doesn't know about slots or the parts across it.
- `via` and `track` lay copper before the routing. The amplifier needed them: the eight lines its chips share took the places its supply had to pass. They now run straight past all four chips, and each chip's supply crosses under its signals on a bit of bottom pour with 16 vias.
- `draw` says what's wrong with each placement as it goes, naming the pads still to join, and saves the best one's picture.
- No saved field. Tests: `barrier.rs`, `recipe.rs`.

### 2026-12-31 — A pour's own least neck

- **Min neck** in the pour's card (`PourField::Neck`): necks thinner are taken out, whatever they join. Empty is the fab's narrowest track, as before, and it's never under that. Spokes are at least as wide (`fill::spoke_width`), or they'd go too.
- At 0.25 mm or more there are no thinner necks to weigh, so the pour is cut once, not twice.
- KiCad's `min_thickness` isn't read into it on import.
- Saved as `Zone::neck`, drawing revision 14. Tests: `pour/tests.rs`, `tests/format.rs`.

### 2026-12-31 — Pours: smoother edges, and no spokes to nowhere

- A spoke that ends where the pour doesn't reach, as between two pads side by side, is left off when its pad has a better one (`fill::blocked`).
- `pour/smooth.rs`: corners rounded to 0.3 mm, or 0.2 where the copper is too narrow, and the bumps between pads taken down. Only tips go, never what joins. `fill_board` (the screen, Gerbers, checks) has it; `fill_board_with` (routing) doesn't, as it takes time.
- `rounding::pinches`: a neck left thinner than the least width where two rounded ends met is cut, but for one within 0.01 mm of it: 36Keys' two-layer board has a ground connection through one 0.091 mm wide.
- Circles over 0.75 mm in radius have 64 sides to look at; still 32 while routing, as with 64 sizif128 ended 14 open, not 1.
- Route eval, `quick`, 1,000 steps, 27 boards: no rules broken in either, open 167 → 164 with 14 more wanted, vias 2788 → 2805, length +0.5%, slivers 11 → 8, CPU +1%. Worse: sizif128 1 → 4 open (at 900 and 1,200 steps too; it was 4 before pours' corners were first rounded). A refill of 36Keys' two pours for the screen takes 0.23 s, from 0.03, away from the page's thread.

### 2026-12-31 — Solid pours look as tracks do

- Show: Solid paints a pour in its layer's track colour (`PourLook::Copper`, `render/pour.rs`), so it follows Copper (see-through or opaque), Others and the theme, with no edge line. The other three are as they were.

### 2026-12-31 — Turning the board over and picking a layer work together

- The layer worked on is in front from either side (`render/board.rs`, `coats`): its pours, tracks and its face's parts over all. (At first its pours were under the near face's tracks and parts, which then seemed to lie on a solid pour of the other face.) The marks round parts go with the last coat (`draw_part_marks`), so a pour doesn't hide them. A drawing layer brings its face. Through-hole pads come last (`Coat::ThroughPads`). Clicks follow (`board_placements_at`, `board_copper_at`, which took the bottom's tracks first).
- **From below** keeps each layer's colour at first (`LayerLook::turn_colours`). `layer-look.txt` says `turn-colours` for the other; a file with neither word is from before, when turning over was how it started, and now keeps them.
- View from Below works on the face looked at (`work_on_near_face`), but for inner layers and anything half drawn.
- `pick_layer`, for every way to pick one: with a route going, `route_to_layer` drops a via at the last corner, as V does, unless a via or plated hole is there. Before, the whole unfinished track changed layer. V's via is now the board's `new_via`, not always 0.6 mm.
- Toolbar: the layers are a button (`sheet_view/layer_menu.rs`), the board edge-on with the layer worked on thick and named. A click goes to the other of two layers, on letting go so that holding it doesn't drop a via; with more it opens a menu, as holding or a right-click does on any board. The menu scrolls, and opens at the layer worked on. It's in one group with View from Below (`toolbar_group`), first in the toolbar; the board's text button is with Route, Via and Pour. Page Up and Page Down pick the top and bottom.
- No saved field. Tests: `render/board.rs`, `layer_look.rs`, `edit_tests.rs` (`turning_the_board_over_works_on_the_face_looked_at`, `a_layer_picked_while_routing_is_reached_by_one_via`, `the_layer_button_switches_two_layers_and_lists_more`, `the_layer_button_takes_the_mouse`), `layer_menu.rs`.
- The toolbar's Layers and PCB Settings buttons are gone: both only opened the Layers activity, as **La** does. A saved toolbar layout that names them skips them.
- The folded Layers card's dots go under its title, wrapping, when there are more than nine (`layers_panel.rs`, `DOTS_BESIDE`). On one line they ran over the title and off the card with many layers.

### 2026-12-31 — Gold pads again

- In eCad's theme a surface pad's bare copper is gold (`BoardColours::exposed`, `BoardToSheet::layer_pad` and `pad_copper`), as it was before the themes. Only on the face in front, as `coats` has it (`front_layer`), so the other face's pads can be told apart; and not where the solder mask covers it (`Pad::no_mask`) or when its layer is in grey. The other themes have none.
- No saved field. Tests: `render/board.rs` (`bare_pads_on_the_face_in_front_are_gold`).

### 2027-01-01 — Clicking through everything on the board

- Clicking again in one place picks the next thing there, whatever it is: drafts, texts, vias, tracks, footprints, the board's edge, pours, keep-outs, then round again (`sheet_view/click_through.rs`: `BoardPick`, `board_stack_at`, `board_next_under`, `pick_on_board`). Before, only footprints and one via took turns, so a keep-out under a part couldn't be picked.
- It moves on when the button is let go without a drag (`board_press_was_click`). A piece of a track is picked before going on from the track. A footprint clicked through to is what a drag moves, not a track over it.
- `board_copper_at`, `board_text_at`, `pour_at` and `keepout_at` have forms that give all there (`board_coppers_at`, `board_texts_at`, `pours_at`, `keepouts_at`).
- No saved field. Tests: `edit_tests.rs` (`clicking_again_goes_through_everything_there`, `a_part_clicked_through_to_is_dragged`, `a_second_click_picks_the_via_in_a_pad`).

### 2027-01-01 — Any angle with arcs

- A fourth track style, `Style::Arcs`: the shortest way at any angle, its bends arcs. Picked in **Track angles** (`engine_row.rs`, `Icon::AngleArcs`) or for a class in the Rules card.
- The arcs are the finish that rounded corners are (`corners::for_board`), for nets in this style whatever the board's Corners say (`NetLimits::arcs`), up to `SWEEP` (20) widths in radius against 3. The saved points stay sharp corners. An arc is widened from the corner until it's not clear, so it can't pass the far side of a small pad. Without Corners on, tracks aren't squared to their pads.
- A tight path bends right at the copper it goes round, so there was no room for its arcs. `band/arcs.rs` makes close bends that turn the same way one, and moves a bend out as far as its arc needs, 2 widths at most. A bend with room for an arc of 8 widths is left, so laying it again doesn't move it further.
- Measured on 36 boards (the examples and 36Keys-2-layer), each connection once: any angle 201 open, 776 vias, 25,777 mm; arcs 186, 766, 25,928. The middle board's typical arc is 8.2 widths, from 4.0 for tight paths only rounded.
- Route at 300 steps on 8 of them: all routed and no rules broken in either style. Lengths and vias are close, but 36Keys-2-layer has 99 vias, not 79, and 12% more track, in twice the time.
- The other styles are as they were: Route on `quick`, 200 steps, 27 boards, gives the same connections, lengths and vias on every board as `bef5511`.
- Seen, not changed: a track narrow all the way between two tight pads may be 6 mm (`neck::narrow_all_the_way`), but Design Check allows 3 (`BoardCopper::is_pad_end`), so it warns of it, in any style.
- Drawing revision 15; an app from before can't open a drawing that uses it. Tests: `band/tests.rs`, `corners.rs`, `tests/corners.rs`, `tests/format.rs`.

### 2027-01-01 — Tracks expanded into free space

- **Expand** in the Board card: Off, Wide (1 mm a side) or Fill (10 mm). A finish, `ecad-core::expand`, as rounded corners are: drawn and in the Gerbers, never saved as copper, and routing, Design Check, lengths and the Electrical card go by the tracks as drawn.
- Asked for as growing tracks bit by bit so none shuts another in. Where that ends is worked out at once: each bit of space goes to the nearest track's edge, less half the gap (`Field::claim`, `share`). If copper is only where the other track is farther by a gap, two are always a gap apart.
- On a grid 0.1 mm apart (`STEP`), outlined between points where there's 0.2 mm to spare and grown by that, which rounds corners (`pour::grown`). 0.02 mm is kept over every gap for what the grid loses.
- It goes by the pours' fills and fills what they leave, so no pour is cut. The app works it out in the pours' refill (`PourState::expanded`).
- Left as drawn (`held`): high-speed nets, pairs, and nets with a length set, whose meanders would be filled in.
- Every side measured against all other nets' copper on nine boards, with and without pours, Wide and Fill (36 runs): no gap broken, 0.0085 mm to spare at least. Fill takes up to 0.65 s there on an M3 Pro, about what the pours do; Wide 0.2 s.
- The Gerbers draw a layer's pours and expanded copper largest first, so clearing a hole takes nothing inside it. With Expand off they're as before.
- Drawing revision 16. Tests: `expand.rs`, `tests/expand.rs`, `tests/format.rs`, `edit_tests.rs` (`expanded_tracks_are_worked_out_without_a_pour`).

### 2027-01-01 — Six examples drawn again for the new pours

- With a pour's least neck and no spokes to nowhere, six boards in ecad-examples had a pad their pour no longer reached: garage-door-controller, usb-c-pd-trigger, arduino-compatible, two-wheel-robot, sensor-box and array-amplifier. Each is routed again.
- The robot's motor supply pours over a little more, with C4 0.6 mm lower, so it gets round C4 to its driver. The robot's and the sensor box's recipes say what ground carries.
- `joints.rs` squares off a track that joins another part way along it, not only at a corner.
- The amplifier's recipe now lays the tracks from the shared lines to the resistors that feed them, as the router took a second track to the pin and met the first at 45°. It lays a ground via beside four capacitors too, out of the gap each chip's supply comes through.
- No saved field. Tests: `joints.rs`.

### 2027-01-01 — make install

- `make install` builds `eCad.app` and puts it in `/Applications`, in place of the one there (`INSTALL_DIR=` for another folder). It's copied in under another name and then swapped, so a copy that fails leaves the old app.
- No code change and no tests.

### 2027-01-01 — No warning for silkscreen over a part's own pads

- Design Check's Silkscreen on pads warned of a footprint's drawing over its own pads (the XIAO's outline on 36Keys, 16 pads each), though the Gerbers and the board view already cut it there and moving the part can't mend it. `dfm::silk_on_pads` now looks only at other parts' pads. The user's own text is still judged against every pad.
- No saved field. Tests: `tests/dfm.rs` (`silkscreen_over_another_parts_pad_is_found`).

### 2027-01-01 — Manufacturing files in one zip

- **Manufacturing Files…** asks where to save one zip, `<name> manufacturing.zip`, on the desktop as on the web, rather than for a folder to put a dozen files in (`export_manufacturing`, `zip::archive`). `file_dialogs::export_all` is gone.
- The server's `export` still gives separate files, as `files` picks among them.
- No saved field. No new tests; `zip.rs` has the archive's.

### 2027-01-01 — The web plan is finished (W6)

- `using.md`'s In a browser gives the site's address, what the browser needs, where drawings are kept and what's different. It had grown with W2 to W5, but didn't say where the site is, or what happens in a browser that can't route in the background or won't keep drawings.
- The web plan is deleted. What was never tried (Chrome, Safari and Firefox at length, a real phone) is in the roadmap's Later.
- Docs and comments only. No saved field and no tests.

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
  `evals/refactor-before` (`quick`, 81 lines, `ac54ada`; `docs/refactor_plan.md`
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
