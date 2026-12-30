# Choosing tries plan (T1–T5)

An experiment: can Combine choose better what to try next? Most of what it
tries is thrown away. A simple rule, or a small random forest, would guess
which tries are likely to pay, and those would go first. The routers still
find every way and the whole board is still scored, so a wrong guess wastes
time but never breaks a rule.

It's built to be stopped early. T1 asks whether even a perfect choice would
help enough. The forest comes third, and only if it beats a rule that needs
no training.

**Revised 2026-12-30, before any step was begun**, for routing as it is since
`1a546fd` (stuck connections squeezed past, failed searches remembered). What
changed and why is under [The revision](#the-revision).

## Where things stand

- **Route leaves little open now.** On `core` it finishes 43 of 52 boards and
  leaves 62 connections, 41 of them on one board (`ideas-baseline`). On the
  124 `train` boards not in `core`, 83 of the 120 that ran are finished and
  14 have more than 5 open (`ideas-dev-cleara`).
- **So the app mostly goes from Route straight to Combine**, as it does with 5
  open or fewer: 157 of those 172 boards. Improve runs between them on 15.
- **Combine chooses by chance** (`improve/population.rs`): the parent is the
  better of two drawn; half the children are crossed; the net, move and
  engine are drawn evenly from those there are.
- **Combine needs time.** Before these changes it was level with a longer
  Improve at 1 × Improve's CPU and well ahead at 3 × (G4 of
  [`breeding_plan.md`](breeding_plan.md)). Choosing better might bring some of
  that sooner. It hasn't been measured since.

## The revision

- **Combine only.** Improve's order was half the plan; it now matters on about
  one board in ten. If Combine's passes, Improve can have a plan of its own.
- **T1 runs a perfect choice to the end**, instead of adding up what it would
  save at single moments. The demand map failed because knowing the answer
  didn't help the finished board, and only whole runs show that.
- **`core` is too nearly finished to judge by connections open.** T1 and T5
  use every `train` board Route leaves open as well, and T5 is mainly about
  getting as good a board sooner.

## Shape

- **A moment** is one choice of a child. **Its candidates** are 12 children
  drawn as today, of which one is picked. Drawing is nearly free; making and
  judging a child is what costs.
- **Ranking only.** No new kinds of child, and none is ruled out.
- **Never by CPU time**, which differs from run to run, so the copper would
  too. CPU is only for judging.
- **A quarter of children** are still picked as today, so the boards stay
  apart.
- **What's learned during a run** is part of the run. It changes only when a
  child is judged, in the order drawn, and is kept in `Population`, so any
  number of threads gives the same copper and a stopped run carries on.

## Conventions for every step

- `make check` passes with no warnings, through rustup's nightly.
- Commit each finished step. Never push.
- The app and the server don't change until T5 has passed.
- **Corpus boards are for judging, not training**, as in the demand map plan:
  their licences vary. Training boards are ours: planted ones (seeds from
  3,000,000) and the example boards. Using the corpus's `train` split instead
  is Dale's decision, not a step's.
- Work on `quick`'s boards; `core` and `train` are for gates; `held-out` is
  looked at once, in T5.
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
| T1 | Runs with a perfect choice beside today's, every try logged | It gets as good a board in half the CPU |
| T2 | Simple rules, on the log | Never stops the plan: the best rule is what T3 has to beat |
| T3 | A random forest, on the log | It clearly beats the best rule; if not, T4 takes the rule |
| T4 | The winner in Rust, choosing in real runs | Same copper on any threads, and sooner on `quick` |
| T5 | The verdict on `core` and `train`, then `held-out` | It wins on each |

### T1: would a perfect choice help?

A run of its own, not the app's: one child at a time, 12 candidates at each
moment, **all of them made and judged**. Only the one picked joins the
population, and only its CPU is charged. Two ways to pick:

- **today's:** the first drawn;
- **perfect:** the candidate that makes the best new best board; if none does,
  the cheapest that's kept; if none is, the first drawn, charged in full.

Both start from the same ways of Route's.

- [ ] Take choosing a child apart from making it in `population.rs`, with the
  same draws in the same order. Test: the same copper as before on `quick`.
- [ ] The run (`improve/tries.rs`), and a line for each candidate: board,
  moment, place, picked or not; **known beforehand:** kind, engine, what it
  takes up (routes, length, vias), the straight length of what it's for, how
  far over straight that is, copper near, connections open, how the parent
  stands to the best board, how unlike a cross's two boards are, how often
  this kind and this very try were made and kept; **what came of it:** made,
  kept, a new best, score before and after, connections routed, CPU.
- [ ] `ecad-eval tries`: the runs on a list of boards, and what they say.
- [ ] Time three boards first, then set how many moments each run gets.
- [ ] On the boards of `train` (`core` is part of it) that Route leaves open,
  and as many it finishes; leave out those too slow, and say which. Failed
  searches aren't remembered (`memory.kept` 0), or the tries not picked would
  make later ones cheaper.

**Gate**, on the boards where today's choice bettered Route's board at all:

- the perfect choice gets a board as good as today's run ended with in at
  most half the CPU, by the median board; and
- in at most three quarters of it, on two boards in three.

A forest won't be perfect. If it got a third of a 50% saving, that would be
about 17%, near the least worth having. If the gate fails, stop.

### T2: simple rules

No training, worked out from T1's log:

- [ ] **By kind and engine:** how often each has been kept so far on this
  board, starting from fixed rates.
- [ ] **Cheapest first:** the least to take up.
- [ ] **Not again:** a try that failed on the same parent goes last.
- [ ] For each, the chance the candidate it picks is kept, and the CPU per one
  kept, against today's and the perfect. Fixed rates come from our own
  boards.

There's no gate. If the best rule already gets 80% of the perfect saving,
skip T3.

### T3: the forest

- [ ] `tools/try_forest/`: a small `uv` project with scikit-learn, outside
  `make check`. Ask before downloading it.
- [ ] One forest: the chance of being kept. 50 trees, 8 deep, to begin with. Few settings tried, chosen by
  leaving out whole boards of ours.
- [ ] Three forests from different seeds, to tell a gain from luck.
- [ ] Which inputs matter, by shuffling one at a time. Drop those that
  don't, and see if one of them makes a better simple rule.
- [ ] Tested on T1's log of corpus boards, which it never trained on. First
  see that our own boards are like them: the share kept by kind.

**Gate**, on that log, with all three seeds:

- it saves at least 10 points more of the CPU per try kept than T2's best
  rule (30% against 20%, say); and
- more boards are better than worse against that rule.

**If it fails**, the forest is out. Carry on to T4 with the best rule if that
saves at least 15% on the median board; otherwise stop.

### T4: choosing in real runs

- [ ] The choice as one function that breeding asks, its limits in `Tuning`
  under `breed`. Off by default.
- [ ] It's made from what `Child` carries when it's drawn, never from what a
  thread finds later.
- [ ] If it's the forest: read from a small file with a version and a hash,
  the hash in `run.json`. Walking it is comparisons, and its leaves are
  whole numbers added up, so every machine gets the same answer. No new
  crate. Tests: it agrees with scikit-learn on saved rows; a bad file is an
  error, not a panic.
- [ ] Never ordered by an id: they're random.
- [ ] Working out the inputs and the choice takes at most 2% of the CPU.
- [ ] A new eval router, `breed-chosen`, run only when named, so one run
  compares it with `breed`.

**Gate**, on `quick`:

- `--repeat 2` finds no difference, and 1, 3 and 12 threads give the same
  copper;
- stopped and carried on, a run ends the same; and
- it gets boards as good as `breed`'s in less CPU by the median board, with
  two seeds of three, and no more boards fail or break rules.

### T5: the verdict

`breed-chosen` against `breed`, both sides read at the same CPU
(`compare --at-cpu`, as in G4), three seeds each.

1. **`core`, and the `train` boards Route leaves open.** Passes either way:
   - **as good, sooner:** open and quality ratios at most 1 when the new one
     gets 0.8 of the CPU the old one does. `--at-cpu` reads both sides at the
     same CPU, so `compare` has to learn this first; or
   - **routes more:** at the same CPU, open ratio at most 0.95.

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

- **Nothing kept at many moments.** Late in a run, there may be no child worth
  keeping, and no choice helps. T1 counts those in full.
- **Our boards aren't real boards.** A forest may learn what pays on planted
  boards only. T3 tests on the corpus, and compares the two first.
- **Greedy isn't best.** Taking the likeliest gain first can end on a worse
  board, or make Combine's boards alike. T5 judges by where runs end, and
  `variety` in the result line shows the second.
- **The gain is in CPU, not time waited.** Tries are already made ahead on
  other threads, so the wait may shrink by less. Report both.
- **It goes stale.** When a move or an engine changes, what the forest learned
  may no longer hold. A simple rule that learns during the run doesn't have
  that trouble, which is one more reason to prefer it when it's close.

## Not in this plan

Improve's order of moves, new kinds of move, choosing engines for a whole board, skipping connections
thought impossible, predicting where copper goes (D1 said no), neural
networks, and learning from users' boards.

## Claude modes per step

Start each step in a fresh session from this file, and stop at its gate.

| Step | Design (plan mode) | Code | Why |
|---|---|---|---|
| T1 | Opus 5.6, high | Opus 5.6, high | An unfair charge, or hopeless moments left out, would mislead every later step. |
| T2 | none | Sonnet 5.6, high | A few sums over a log. |
| T3 | Opus 5.6, high | Opus 5.6, high | Judging whether a gain is real. |
| T4 | Opus 5.6, high | Opus 5.6, high | Threads and carrying on that don't change the copper. |
| T5 | none | Opus 5.6, high | Reading what the numbers and the worse boards say. |
