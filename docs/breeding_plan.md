# Breeding boards plan (G1–G5)

An experiment: can a genetic algorithm on top of the routers route more?
Route already makes several whole boards and keeps one. Here two of them are
crossed: one keeps its copper but for a few nets, which it takes from the
other, and the routers mend what no longer fits. The routers still find every
way, so the genetic part never decides a clearance.

It's built to be stopped early. G1 needs no genetic algorithm, and says
whether boards can be crossed at all.

## Where things stand

From `baseline.json` (`core` at 5,000 steps), the 46 boards both Route and
Improve finished:

| | Connections open |
|---|---|
| `route` | 574 |
| `improve` | 442 |
| The best of all five routers on each board, breaking no rule | 439 |

- **Picking a better whole board gains almost nothing** (442 → 439). A gain
  has to come from mixing parts of boards, or from more searching.
- **Searching after routing pays.** Improve is a local search: one board,
  one move at a time.
- **Improve is often cut short:** its budget stopped it on 16 of the 24
  boards it left open. Some of any gain here may be had by just giving it
  more, so that's measured too.
- **Route's other ways are thrown away**, though each is a whole board that
  broke other nets' ways than the best did.

## Shape

- **One board of the population** is what Improve calls a `Try`: a drawing,
  its `BoardScore`, what's open, and the copper that may be taken up
  (`loose`). Tracks drawn by hand, pairs and nets with a length to keep are
  never touched, as in Improve.
- **Crossing A with B, by whole nets.** Pick a few nets. Take A's loose
  copper of those nets off and lay B's. By net, not by route, because the
  routes of one net join in different places on each board and may share a
  via.
- **Which nets:** those of a connection open in A and joined in B, and the
  nets in B whose copper runs within reach of it. Nets of many pads
  (ground, say) stay A's.
- **Mending:** where the two clash, **A's route goes, not B's**. Improve's
  `at_fault` takes up the route laid last, which would always undo the
  crossing. Then what's open is routed with `suggest_rip_up`, and
  `cleared` as Improve does.
- **Changing one board:** Improve's right of way, and a new move, **clear
  and reroute**: the loose routes in a window round an open connection are
  taken up and laid again, that connection first.
- **Keeping the population varied:** 8 boards. A child replaces the board
  most like it (by the nets whose copper is the same), and only if it scores
  better. A board with a `mark` already there is dropped.
- **It starts from Route's distinct ways**, each with its faulty routes
  taken up, so Route's time is always part of the bill.
- **Chance repeats.** SplitMix64 (in `cases/planted.rs`; move it to core,
  no new crate), seeded from the board. Ids are random (`Uuid::new_v4`), so
  nothing may be ordered by one.

## Judging fairly

- **By CPU, not steps.** Copper inherited takes no step but still has to be
  filled and scored, so equal steps would flatter crossing. A run stopped by
  the clock doesn't repeat, though. So each run has a budget in steps, and
  writes a **trace**: CPU so far, open and score at each new best. Boards
  are compared by reading their traces at the same CPU.
- **Where it's read:** the CPU that `improve`, as it is today, takes on that
  board, times 1 and 2. **Gates use 2.** Every trace has to run that far or
  have nothing left to try.
- **The boards:** those Improve leaves open, but for the few every router
  leaves the same. That's 11 of `quick` (229 open) and 21 of `core` (367).
  Clean boards can't show a gain in connections and would water down the
  ratios; they're looked at in G4.
- **The measure is the open ratio**, board by board, with the boards better
  and worse. Not the total: `zx-multisound` alone has 90 of the 229.
- **No pin swaps** (`improve.swaps` 0) in any router compared until G3, as
  boards with different swaps can't simply be crossed.
- **Three seeds** for anything with chance in it.

## Conventions for every step

- `make check` passes with no warnings, through rustup's nightly.
- Don't commit unless asked. Never push.
- The app, the server and `engines()` don't change until G5.
- New routers are run only by name, like the demand maps, not in `ALL`.
- Limits go in `Tuning` as a `breed` group, with their defaults.
- Work on `quick`'s boards; `core`'s are for gates. `held-out` is looked at
  once, in G4.
- At the end of a step: tick it here with its numbers, add an entry to the
  progress log, and keep `evals.md` and `CLAUDE.md`'s map right.
- **At a gate that fails, stop** and write up why. Don't tune past it.

## Steps

| Step | What | Carry on if |
|---|---|---|
| G1 | Cross pairs of Route's ways once, with no population | Crossing beats clearing and rerouting the same place |
| G2 | The population, against the same search without crossing | Crossing is what helps, not the extra searching |
| G3 | Threads, pin swaps, stop and carry on | The same copper on any number of threads |
| G4 | The verdict on `core`, `train`, then `held-out` | It wins on each |
| G5 | In the app, as what Improve does | |

### G1: can boards be crossed?

- [ ] On each board, Route's distinct ways. Count the connections open in
  the best way that another way joins. If there are hardly any, crossing has
  nothing to bring in: stop here.
- [ ] `suggest/improve/breed.rs`: crossing and mending, and clear and
  reroute. Tests: a small board where A and B each lack a different
  connection and the child has both; held copper untouched; a clash takes up
  A's route.
- [ ] A trial for each such connection (at most 8 a board) with each way
  that joins it (at most 4), done two ways from the same board A:
  - **crossed:** B's nets there laid in A, then mended;
  - **cleared:** the same nets taken off A and routed again, with nothing
    from B.
- [ ] For each: open and score before and after, and its CPU. Time three
  boards first, then set how many trials to make.

**Gate**, on `core`'s 21 boards, both of:

- on at least 7 boards, some crossed child beats both its parents; and
- crossing finds a child better than A more often than clearing does, for
  the same CPU.

**If only the second fails,** crossing is out, but clearing may be worth
having: do G2 with `improve-more` and `clear` alone, and drop the
population. If both fail, stop.

### G2: is it the crossing?

- [ ] The trace, in the result line (`trace`), and a way to compare two runs
  at a given CPU (`compare --at-cpu`).
- [ ] The population, on one thread.
- [ ] Four routers, all starting from Route's ways, Route's CPU counted:

| Router | What it does | What it shows |
|---|---|---|
| `improve-more` | Improve from Route's best way, with a larger budget | What more time alone gives |
| `clear` | The same, with clear and reroute as a move | What the new move gives |
| `breed-none` | The population, with no crossing | What keeping many boards gives |
| `breed` | The population, with crossing | What crossing gives |

`breed-none` and `breed` are one piece of code and differ only in the share
of children that are crossed (0, or a half).

- [ ] Try the share, the population and the window on `quick`, few values
  each. Then `core`'s boards once.

**Gate**, on `core`'s 21 boards, `breed` against the best of the other
three:

- open ratio at most 0.95, and no worse than 1 with any of the three seeds;
- more boards better than worse; and
- no more boards failed or breaking rules.

**If `breed` fails but `clear` or `breed-none` beats `improve-more` by the
same measure,** carry on with that one and take crossing out. It's a better
Improve for less code.

### G3: made fit to keep

- [ ] **Threads.** Children are made in batches of a fixed size, from the
  population as it was when the batch began, and judged in order. So the
  copper doesn't depend on the threads. Each thread has its own `Whole` (its
  fills are in a `RefCell`). `ECAD_THREADS` caps them.
- [ ] **Memory:** measure the peak. Large boards already take near 1 GB in
  Route; run fewer at once if need be.
- [ ] **Pin swaps back on.** Boards are crossed only when their swaps are
  the same; a swap that wins is offered to the others as a move.
- [ ] **Stop and carry on:** `Improved::from` holds one board; keep the
  population and where the chance had got to.

**Gate:** `--repeat 2` finds no difference on `quick`, and 1, 3 and 12
threads give the same copper.

### G4: the verdict

With pin swaps on and the clean boards back in. Against today's `improve` at
the same CPU, each before the next:

1. **`core`:** open ratio at most 0.95, no more boards failed or breaking
   rules, no fewer clean, quality ratio at most 1. Look at every worse
   board's picture.
2. **`train`** on EC2, the same. Ask first: it costs money.
3. **`held-out`**, once, logged in `tuning.md`, under the rule there.

If it fails, take the code out and note the numbers in the progress log.

### G5: in the app

- [ ] The Improve button and the server's job run it. No new button.
- [ ] Improve then takes several boards' memory and all the cores: say in
  the card what it's doing, and check that Stop answers quickly.
- [ ] `docs/using.md`, `docs/server.md`, a new baseline. No saved field.

## How long the machine takes

From the baseline's CPU times (EC2, one thread, before the last few speed-ups,
so likely too high):

| Work | CPU | On the laptop, 8 jobs |
|---|---|---|
| G2 on `quick`'s 11 boards: 2 × Improve's CPU, 4 routers, 3 seeds but for `improve-more` | about 19 hours | about 2½ hours |
| The same on `core`'s 21 | about 45 hours | about 6 hours |
| G1 | not known | time three boards first |

Raise `--limit`: `zx-multisound` needs about 26 minutes at 2 × Improve's
CPU, and a run is killed at 25.

## Risks

- **Boards may not mix.** B's good corner can rest on where B put
  everything else, and mending then undoes it. G1 is there to find out.
- **It may only be more searching.** That's why `breed-none` exists.
- **The population becomes one board.** Route's ways may be much alike to
  begin with, or the best one's children take over. Record how many nets
  differ across the population as it runs.
- **Few boards.** 21 is a small sample, and past changes moved a board or
  two either way whatever they did. Hence the three seeds, and `train`.
- **Time.** Improve already takes about 2.8 times Route's CPU on the boards
  both finish. If the gain comes only at twice Improve's, it suits a button pressed and left, not
  Route.

## Not in this plan

Evolving the order of connections (each child is a whole routing), the
shapes of tracks (nearly every child would break a rule), or `Tuning`'s
values (both that looked better on `train` failed on `held-out`); moving
parts; and anything in the Route button.

## Claude modes per step

Start each step in a fresh session from this file, and stop at its gate.

| Step | Design (plan mode) | Code | Why |
|---|---|---|---|
| G1 | Opus 5.6, high | Opus 5.6, high | A fair trial is easy to get subtly wrong, and the plan hangs on it. |
| G2 | Opus 5.6, high | Opus 5.6, high | The same, and judging whether a gain is real. |
| G3 | Opus 5.6, high | Opus 5.6, high | Threads that don't change the copper. |
| G4 | none | Opus 5.6, high | Reading what the numbers and the worse boards say. |
| G5 | none | Sonnet 5.6, high | Wiring into a job that exists. |
