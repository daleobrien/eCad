# Choosing tries plan (T1–T5)

An experiment: can Improve and Combine choose better what to try next? Most
of what they try is thrown away. A simple rule, or a small random forest,
would guess which tries are likely to pay, and those would go first. The
routers still find every way and the whole board is still scored, so a wrong
guess wastes time but never breaks a rule.

It's built to be stopped early. T1 only logs, and says whether even a
perfect choice would save enough. The forest comes third, and only if it
beats a rule that needs no training.

**Not started.**

## Where things stand

- **Most tries are dropped.** On the four boards counted, Improve kept 4 to
  25% of its tries (progress log, 2026-12-29).
- **Combine needs time.** Against a longer Improve it's level at 1 × Improve's
  CPU and well ahead at 3 × (open ratio 0.83 to 0.89, G4 of
  [`breeding_plan.md`](breeding_plan.md)). Choosing better might bring some of
  that sooner.
- **How Improve chooses** (`improve/moves.rs`, `Search::run_with`): a fixed
  order by kind (swaps, clearings when asked for, right of way, own ways,
  pairs of swaps), each kind sorted by a simple measure. Moves that have
  failed go last. The first try that betters the board is kept, and a new
  round begins. Every move is tried with the first engine before any with the
  second.
- **How Combine chooses** (`improve/population.rs`): by chance. The parent is
  the better of two drawn; half the children are crossed; the net, move and
  engine are drawn evenly from those there are.

So the thing to beat in Improve is an order that already learns a little,
not chance.

## Shape

- **A moment** is one choice: a round of Improve, or a child of Combine's.
  **Its candidates** are all it could try then.
- **Ranking only.** No new kinds of move, and none is ruled out: a poor
  candidate goes later, or is drawn less often.
- **Worth** is the chance of being kept, divided by the connections it would
  route. **Not by CPU time:** that differs from run to run, so the copper
  would too. CPU is only for judging.
- **In Improve**, moves are put in order of worth at the start of a round.
- **In Combine**, a few children are drawn as now and one is picked, the
  worthier more often. A quarter are still drawn as today, so the boards
  stay apart.
- **What's learned during a run** is part of the run. It changes only when a
  try is judged, in the order drawn, and is kept in `Population`, so any
  number of threads gives the same copper and a stopped run carries on.

## Conventions for every step

- `make check` passes with no warnings, through rustup's nightly.
- Commit each finished step. Never push.
- The app and the server don't change until T5 has passed.
- **Corpus boards are for judging, not training**, as in the demand map plan:
  their licences vary. Training boards are ours: planted ones (seeds from
  3,000,000) and the example boards. Using the corpus's `train` split instead
  is Dale's decision, not a step's.
- Work on `quick`; `core` is for gates; `held-out` is looked at once, in T5.
- Data is always divided **by board**, never by try: tries on one board are
  much alike.
- Logs and runs stay under `evals/` (git-ignored).
- Every gate's figures are set here before its run. They're judgements, not
  measurements; change one only before seeing the numbers it judges.
- At the end of a step: tick it here with its numbers, add an entry to the
  progress log, and keep `evals.md` and `CLAUDE.md`'s map right.
- **At a gate that fails, stop** and write up why. Don't tune past it.

## Steps

| Step | What | Carry on if |
|---|---|---|
| T1 | Log tries, and work out what a perfect choice would save | It would save at least half the CPU spent on tries |
| T2 | Simple rules, on the log | Never stops the plan: the best rule is what T3 has to beat |
| T3 | A random forest, on the log | It clearly beats the best rule; if not, T4 takes the rule |
| T4 | The winner in Rust, choosing in real runs | Same copper on any threads, and better on `quick` |
| T5 | The verdict on `core`, then `held-out` | It wins on each |

### T1: would a perfect choice help?

**The log can't just be what a run tries.** Improve stops a round at the
first try it keeps, so nothing is known of the ones after it. So at some
moments, drawn from a seed, **every** candidate is made and judged on the same
board. The run then goes on as if only its own choice had been made.

- [ ] A hook in `suggest/improve` that hears each candidate and what came of
  it, for Improve's rounds and Combine's children. Off unless asked for.
  Tests: with it on, a run ends with the same copper and counted steps as
  with it off; at a logged moment every candidate is there once.
- [ ] For Combine, a logged moment's candidates are 48 children drawn from
  the population as it is, as there are too many to make them all.
- [ ] `ecad-eval run --tries` writes `tries/` in the run's folder, a JSON
  line per candidate:
  - **which:** board, router, seed, moment, place in today's order, whether
    today's choice reached it;
  - **known beforehand:** kind, engine, connections it would route, routes
    taken up and their length and vias, the straight length of what's
    routed first, how far over straight the poorest route is, copper near
    that line, connections open, layers, and how often this move and this
    kind were tried and kept so far. For a cross: how unlike the two boards
    are, and whether the net is open in one and joined in the other;
  - **what came of it:** made or not, score before and after, kept or not, a
    new best or not, connections routed, CPU.
- [ ] Time three boards first, then set how many moments to log on each. The
  extra tries aren't in the run's budget or its CPU. Use `--threads 1`, so a
  try's CPU is its own.
- [ ] Log `improve` and `breed` on `core`, but for the boards Improve doesn't
  finish in 25 minutes. Say which.
- [ ] Log our own boards too, and compare: how many moments, and the share
  kept by kind. If ours have few kept or few dropped tries, there's nothing
  to train on: say so before T3.
- [ ] `ecad-eval tries <run>`: for each board, the CPU spent at a moment up
  to the first try kept, in today's order (Improve), evenly by chance
  (Combine), and in the perfect order, the cheapest kept try first.
  **Moments where nothing would be kept count in full for each order**, as
  no order saves anything there.

**Gate**, on `core`'s boards, for Improve and Combine apart:

- the perfect order saves at least 50% of the CPU spent on tries, by the
  median board; and
- it saves at least 25% on two boards in three.

A forest won't be perfect. If it got a third of a 50% saving, that would be
about 17%, near the least worth having. **If only one of the two passes**,
carry on with that one. If neither does, stop.

**What this can't show:** a kept try changes the board, so what's saved at
single moments isn't what a whole run saves. That's T4's to measure.

### T2: simple rules

No training, worked out from T1's log:

- [ ] **By kind:** worth from how often each kind has been kept so far on
  this board, starting from fixed rates.
- [ ] **By kind and engine**, the same.
- [ ] **Cheapest first:** fewest connections to route.
- [ ] The CPU each saves against today's choice, beside the perfect order's.
  Fixed rates come from our own boards, not from `core`.

There's no gate. If the best rule already gets 80% of the perfect saving,
skip T3.

### T3: the forest

- [ ] `tools/try_forest/`: a small `uv` project with scikit-learn, outside
  `make check`. Ask before downloading it.
- [ ] Two forests at most, one each for Improve and Combine: the chance of
  being kept. 50 trees, 8 deep, to begin with. Few settings tried, chosen by
  leaving out whole boards of ours.
- [ ] Three forests from different seeds, to tell a gain from luck.
- [ ] Which inputs matter, by shuffling one at a time. Drop those that
  don't, and see if one of them makes a better simple rule.
- [ ] Tested on `core`'s log, which it never trained on.

**Gate**, on `core`'s log, with all three seeds:

- it saves at least 10 points more of the CPU spent on tries than T2's best
  rule (30% against 20%, say); and
- more boards are better than worse against that rule.

**If it fails**, the forest is out. Carry on to T4 with the best rule if that
saves at least 15% on the median board; otherwise stop.

### T4: choosing in real runs

- [ ] The choice as one function that `Search::run_with` and `Population`
  ask, its limits in `Tuning` as a `choose` group. Off by default.
- [ ] In Combine the choice is made where children are drawn or from what
  `Child` carries, never from what a thread finds later.
- [ ] If it's the forest: read from a small file with a version and a hash,
  the hash in `run.json`. Walking it is comparisons, and its leaves are
  whole numbers added up, so every machine gets the same answer. No new
  crate. Tests: it agrees with scikit-learn on saved rows; a bad file is an
  error, not a panic.
- [ ] Never ordered by an id: they're random.
- [ ] Working out the inputs and the choice takes at most 2% of the CPU.
- [ ] New eval routers, `improve-chosen` and `breed-chosen`, run only when
  named, so one run compares them with `improve` and `breed`.

**Gate**, on `quick`:

- `--repeat 2` finds no difference, and 1, 3 and 12 threads give the same
  copper;
- stopped and carried on, a run ends the same; and
- against the same router without it, at the same CPU, the open ratio is
  under 1 with two seeds of three, and no more boards fail or break rules.

### T5: the verdict

`breed-chosen` against `breed`, and `improve-chosen` against `improve`, both
sides read at the same CPU (`compare --at-cpu`, as in G4). Three seeds for
anything with chance in it. Only what passed T4 is run.

1. **`core`.** Passes either way:
   - **routes more:** at 2 × Improve's CPU for Combine (1 × for Improve), open
     ratio at most 0.95; or
   - **as good, sooner:** open ratio at most 1 when the new one gets 0.8 of
     the CPU the old one does. `--at-cpu` reads both sides at the same CPU, so
     `compare` has to learn this first.

   And always: no more boards failed or breaking rules, no fewer clean,
   quality ratio at most 1, with every worse board's picture looked at.
2. **`held-out`**, once, by whichever of the two ways passed on `core`,
   logged in `tuning.md` under the rule there. It would be look 7 of the ten
   allowed.

Runs on EC2 cost money: ask first.

**If it passes**, it becomes the default for what it passed on, in the app and
the server too, and `thorough` is checked on `core` against the commit
before, as the Route button runs that. Then a new `baseline.json`. **If it
fails**, take the choice out, keep the logging if it's small, and note the
numbers in the progress log.

## Risks

- **Nothing kept at many moments.** Late in a run, most rounds may hold no
  try worth keeping, and no order helps. T1 counts those in full.
- **Our boards aren't real boards.** A forest may learn what pays on planted
  boards only. T3 tests on `core`, and T1 compares the two first.
- **Greedy isn't best.** Taking the likeliest gain first can end on a worse
  board, or make Combine's boards alike. T5 judges by where runs end, and
  `variety` in the result line shows the second.
- **The gain is in CPU, not time waited.** Tries are already made ahead on
  other threads, so the wait may shrink by less. Report both.
- **It goes stale.** When a move or an engine changes, what the forest learned
  may no longer hold. A simple rule that learns during the run doesn't have
  that trouble, which is one more reason to prefer it when it's close.

## Not in this plan

New kinds of move, choosing engines for a whole board, skipping connections
thought impossible, predicting where copper goes (D1 said no), neural
networks, and learning from users' boards.

## Claude modes per step

Start each step in a fresh session from this file, and stop at its gate.

| Step | Design (plan mode) | Code | Why |
|---|---|---|---|
| T1 | Opus 5.6, high | Opus 5.6, high | A log that quietly changes the run, or leaves out the hopeless moments, would mislead every later step. |
| T2 | none | Sonnet 5.6, high | A few sums over a log. |
| T3 | Opus 5.6, high | Opus 5.6, high | Judging whether a gain is real. |
| T4 | Opus 5.6, high | Opus 5.6, high | Threads and carrying on that don't change the copper. |
| T5 | none | Opus 5.6, high | Reading what the numbers and the worse boards say. |
