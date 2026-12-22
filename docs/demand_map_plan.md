# Demand map plan (D1–D5)

An experiment: can a very small learned model make Maze route more? The
model looks at a board before it's routed and predicts where copper will be
wanted. Maze then pays more to cross those places, so an early route leaves
room for later ones. Maze still finds every way and the exact geometry still
lays it, so the model never decides a clearance.

It's built to be stopped early. D1 needs no model, and says whether even a
perfect map would help.

**Stopped at D1 (2026-12-22):** a perfect map doesn't help enough. The numbers
and why are under [D1](#d1-would-a-perfect-map-help).

## Where things stand

From `baseline.json` (`core` at 5,000 steps) and the planted boards of
`ecad-eval cases` (seeds 1–3, `evals/cases`):

| Router | `quick`, its 15 two-layer boards: open of 1,677 | Planted `flat` and `packed`: open of 450 | Planted `dense` (two layers): open of 225 |
|---|---|---|---|
| `suggest-maze` | 358 | 83 | 0 |
| `pathfinder` | 307, but 5 boards break rules | 6 | 0 |
| `route` | 242 | 1 | 0 |

One of the 15 (`sizif128`) is killed at the time limit by every router, so
the figures are from 14.

- **There's room to gain over Maze alone.** It routes one connection at a
  time and knows nothing of those to come.
- **PathFinder already gets much of it** by negotiating, at the price of
  broken rules. A map is only worth having if it gets some of that gain
  without them.
- **The two-layer planted boards are too easy.** Maze routes them all, so
  they can't teach or test anything. D2 needs harder ones.

## Shape

- **The hook is there.** `find_path` (`engine/maze.rs`) takes a `Toll`: a
  factor of 1 or more on each step and via. PathFinder and push use it;
  Maze alone passes `None`. A demand map is a third `Toll`:
  `1 + strength × demand`. Factors of 1 or more keep A*'s estimate right.
- **The map** covers the whole board, a value from 0 to 1 per layer and
  cell, cells 0.5 mm (coarser on large boards). A via pays for the worse
  of the two layers.
- **Made once per board**, before the first connection. Maze alone takes
  about 0.1 s of CPU a connection on `quick`, so running a model for each
  connection would likely break the 1.25 time limit.
- **A new eval router, `maze-map`**, beside `suggest-maze`. `engines()`,
  the app and the server don't change, so nothing a user sees does.
- **One or two layers.** A one-layer board is a two-layer one whose bottom
  is all blocked. Boards with more route as plain Maze.
- **`strength` and the cell size** go in `Tuning` as a `demand` group.

## Conventions for every step

- `make check` passes with no warnings, through rustup's nightly.
- Don't commit unless asked. Never push.
- Corpus boards are for judging only, never for training: their licences
  vary, and `quick` and `core` must stay unseen. Training boards are ours,
  made in code.
- Planted seeds 1–3 are for working and 101–103 for the last look. Training
  boards use seeds from 1,000,000 up, validation from 2,000,000.
- Data, weights and runs stay under `evals/` (git-ignored) until D5 says
  keep.
- At the end of a step: tick it here with its numbers, add an entry to the
  progress log, and keep `evals.md` and `CLAUDE.md`'s map right.
- **At a gate that fails, stop** and write up why. Don't tune past it.

## Steps

| Step | What | Carry on if |
|---|---|---|
| D1 | The hook, a perfect map and a hand-made map | A perfect map clearly helps, and the hand-made one doesn't already get most of it |
| D2 | Training boards and their labels | Enough boards that Maze alone fails and another router solves |
| D3 | The model, trained | It beats the hand-made map on unseen planted boards |
| D4 | The model in Rust, no dependency added | Same copper on every run, inside the time limit |
| D5 | The verdict on real boards | It wins on `quick`, `core`, `train`, then `held-out` |

### D1: would a perfect map help?

**Done 2026-12-22. The gate failed, so D2–D5 are stopped.**

- [x] `engine/demand.rs`: the map, its `Toll`, and Maze taking one through
  `Steer::with_demand`. *Plain Maze lays the same copper as before: 36 of 36
  planted boards, and `quick`'s 14.*
- [x] The routers. *One each instead of a `--map` flag, so one run compares
  them: `maze-perfect` and `maze-hand` (all nets), each also `-others` (all
  but the net being routed) and `-left` (only nets still to route).*
- [x] Perfect maps from PathFinder's or Route's copper on planted boards and
  the designer's on corpus ones; the hand-made map; `strength` 0.5 to 4.
- [ ] The best on `core`. *Not run: the gate had failed already.*

Connections left open (`d1-planted-…`, `d1-quick-…`). `quick` is 13 of its
two-layer boards: `sizif128` is always killed, and `Little_Big_Scroll`'s
designed file didn't match the one to route.

| Map | Planted `flat` and `packed`, strength 0.5 / 1 / 2 / 4 | `quick`, the same | `quick`'s open ratio |
|---|---|---|---|
| none (`suggest-maze`) | 83 | 303 | 1 |
| perfect, all nets | 89 / 84 / 87 / 78 | 319 / 309 / 300 / 297 | 1.063 / 1.067 / 0.963 / 0.881 |
| perfect, others | 72 / 63 / 60 / 58 | 307 / 299 / 293 / 281 | 1.053 / 1.014 / 0.873 / 0.944 |
| hand-made, all nets | 68 / 60 / 58 / 54 | 322 / 307 / 332 / 310 | 1.074 / 0.948 / 1.125 / 0.971 |

**The gate**, for the perfect map of all nets:

- Planted: 78 open at best, and it had to be 50. **Failed.**
- `quick`: the ratio is under 0.90 only at strength 4, where one more board
  breaks rules. **Failed.** In all it leaves 297 open, not 303.

**Why.** The map only changes the way Maze searches for. The way is then
pulled tight, back into the room it had left. Two things point to that:

- Paying each net to follow its own path from the known answer still leaves
  58 of the planted connections open. Finer cells (0.25 and 0.1 mm) and
  strengths up to 100 don't help either.
- PathFinder, on the same grid, leaves 6. It holds each planned way as copper
  while it lays the others ("so pulling one way tight can't take another's
  room", `suggest/negotiate.rs`).

So knowing where copper will go isn't what Maze lacks; keeping the room is.
PathFinder does both, without a model. Its trouble was the rules it broke,
since mended (its ways of one net share a via; see the progress log).

What the gate was:

- planted `flat` and `packed`, seeds 1–3: at most 50 open (then 83); and
- `quick`'s two-layer boards: open ratio at most 0.90, no more boards
  failed or breaking rules; and `core`'s say the same.

### D2: training boards

- [ ] New kinds in the planted generator, apart from `KINDS` so the cases
  don't change: two layers packed as tightly as `packed` is; mixed pad sizes
  and widths; walls.
- [ ] Larger boards. Planted ones of 40 nets are under 30 mm across, about
  what the model sees at once; many corpus boards are far bigger.
- [ ] Boards nearer to real ones: rows of pads as on ICs and connectors,
  and nets of three pads and more. These have no witness, and don't need
  one: the label is the best routing found.
- [ ] `ecad-eval demand-data`: route each board with PathFinder, Route and
  Improve, and write its inputs and label.
  - **Inputs, per layer:** how much of a cell is blocked, pads still to
    connect, the hand-made map, the distance to the board's edge.
  - **Label, per layer:** how much of each cell the copper takes, averaged
    over the clean routings that leave fewest open.
- [ ] Time 200 boards first, then choose how many to make. Aim for 20,000,
  8 to 80 nets each.

**Gate:** on at least 30% of the boards, Maze alone leaves something open
that another router connects. Otherwise make the boards harder.

### D3: the model

- [ ] `tools/demand_map/`: a small `uv` project with PyTorch, outside
  `make check`. Ask before downloading it.
- [ ] **A U-Net of about 120,000 parameters:** three levels of 16, 32 and 64
  channels, two 3×3 convolutions at each, ReLU, max pooling, nearest
  upsampling, its output clamped to 0–1. About 480 KB as `f32`. It sees
  a square of about 22 mm round a cell; the hand-made map among its inputs carries
  what's further off.
- [ ] Train on boards turned, mirrored and with their layers swapped.
- [ ] Try it at 30,000 and 500,000 parameters too, for how small it can be.
- [ ] Judge by connections left open on validation boards, using the map in
  `maze-map`, not by the loss. Until D4, `--map` reads maps from files.
- [ ] Three training runs from different seeds, to tell a gain from luck.
- [ ] Look at some maps. Where two good routings go different ways round, an
  average marks both; if the maps are all smears, learn from the one best
  routing instead.

**Gate:** on validation boards all three leave fewer open than the hand-made
map does, and close at least half the gap from it to the perfect map.

### D4: in Rust

- [ ] `engine/demand/net.rs`: convolution, ReLU, pooling, upsampling, clamp.
  No new crate.
- [ ] Plain `f32` sums and products in a fixed order, with no `mul_add` and
  nothing from `libm`, so every machine gets the same bits. Whole-number
  weights would only be for size or speed.
- [ ] Weights in a small file with a version and a hash; the hash goes in
  `run.json`.
- [ ] Tests: a small board's map matches PyTorch's within 0.0001; a bad file
  is an error, not a panic.

**Gate:** `--repeat 2` finds no difference on `quick`, and the time ratio
against `suggest-maze` is at most 1.25.

### D5: the verdict

Compare within one run: `compare x x --router maze-map --base-router
suggest-maze`, with `--boards` naming the split's two-layer boards (four-layer
ones route the same either way and would water down the ratios). Each must
hold before the next:

1. **`quick`:** open ratio at most 0.95 and better than the hand-made map;
   no more boards failed or breaking rules, no fewer clean.
2. **`core`:** the same, with every worse board's picture looked at. On
   `quick`, past knobs moved a board or two either way whatever they did.
3. **`train`** on EC2, the same. Ask first: it costs money.
4. **`held-out`**, once, logged in `tuning.md`, under the rule there.

Beating Maze alone isn't the prize; Route is what people press. So if it
passes, the next plan adds it as a way Route tries, and keeps it only if
Route gets better at equal steps. If it fails, take the code out, keep the
harder planted boards, and note the numbers in the progress log.

## How long the machine takes

Estimates for the M3 Pro, to be replaced by D2's and D3's own timings:

| Work | Time | From |
|---|---|---|
| Labels for 20,000 boards (D2) | about 6 hours, perhaps 15 | PathFinder, Route and Improve take 3.3 s together on a 40-net planted board with 6 jobs at once; about 6.5 s on average is assumed up to 80 nets, and harder boards take longer |
| One training run, 120,000 parameters (D3) | 10 to 30 minutes | 50 passes over boards of about 2,500 cells; the GPU's speed is assumed, not measured |
| All of D3: three runs, and the two other sizes | 2 to 5 hours | the 500,000 size does about four times the work |

So labels cost more than training. A first go on 2,000 boards takes about a
tenth as long: do that before the full set.

**On AWS**, asking before each launch, as it costs money:

- **Labels: worth it.** They use only the CPU. The eval's 96-core spot box
  (`c8g.24xlarge`, about $0.55 an hour) should do 20,000 boards in one to
  three hours. `eval_ec2.sh` only runs `ecad-eval run`, so D2 has to teach
  it `demand-data`.
- **Training: start on the laptop.** The model is so small that setting up
  a machine takes about as long as a run. If D3 grows to many runs, use one
  small NVIDIA box (`g5.xlarge` or `g6.xlarge`), where PyTorch runs
  unchanged.
- **Not Trainium.** It needs AWS's own Neuron software in place of the usual
  GPU build, which is work that only pays back on far larger models.

## Risks

- **Planted boards aren't real boards.** The likeliest failure is a gain on
  them and none on the corpus. D1 tests real boards first, D2 makes boards
  more like them, and D5 judges only on real ones.
- **A net pays for its own demand.** One map for all nets includes the one
  being routed. D1 measures what that costs.
- **It copies the teacher.** The labels come from our routers, so at best
  the map brings Maze towards PathFinder and Route. Routing with the map,
  keeping the better results and training again could go further; not in
  this plan.

## Not in this plan

Four layers, choosing the order of nets, ranking Improve's moves, a model
that lays tracks itself, training on corpus boards, and anything in the app.

## Claude modes per step

Start each step in a fresh session from this file, and stop at its gate.

| Step | Design (plan mode) | Code | Why |
|---|---|---|---|
| D1 | Opus 5.6, high | Opus 5.6, high | The three kinds of perfect map are easy to get subtly wrong, and the whole plan hangs on the answer. |
| D2 | Opus 5.6, high | Sonnet 5.5, high | What makes a board hard and real is the design; the rest is plain. |
| D3 | Opus 5.6, high | Opus 5.6, high | Judging whether a gain is real. |
| D4 | none | Sonnet 5.5, high | A few plain loops, checked against PyTorch. |
| D5 | none | Opus 5.6, high | Reading what the numbers and the worse boards say. |
