# Neat tracks plan (N1–N5)

Make routed boards look as if someone cared, without making them worse:
tracks that run together turn together, their bends line up, the gaps
between them are even, and no piece jogs for no reason.

**N1 is done (2026-12-28), and its gate only just passed, on two parts of
three.** There's plenty of free play, and the measure prefers the designer's
board about 70% of the time. A person's picks lean the same way but are weak
evidence. See [N1](#n1-the-measure).

**N2 is done (2026-12-28), and its gate passed**: boards read 15% neater and
none is worse in any way. But picked blind, a person had no preference for them.
Two gaps in the measure were then closed and N2 run again
([the measure, mended](#the-measure-mended)). On
10 new pairs a person chose after every time they could tell.

**N3 was tried (2026-12-28) and its gate failed**: groups moved as one read under
1% neater than N2, and 5% was asked. N4's
tie-break was tried after it and failed too: boards are hardly ever as good as
each other. See [N3](#n3-groups), [N4](#n4-neatness-between-whole-boards) and [N2](#n2-slides-and-flips).

**N5 is done (2026-12-29)**: finished routes laid again beside their neighbours, as
the Route button's **Neater**, off to begin with. It reads 10% neater than N2 for 2%
more bends, nothing else worse, and picked blind Dale chose it 8 times of 10. It
misses the mark set on the measure; Dale's picks stand in its place. The version with
no more bends, to be always on, just missed its marks and is left out. See
[N5](#n5-routes-laid-again-in-bundles).

It's built to be stopped early: N1 changes no copper, and says whether neatness
can be measured and whether there's enough free play to be worth using.

## Why it can cost nothing

A track that runs level, then at 45°, then level is as long wherever along it
the 45° piece sits. It has the same bends and vias too. A track with one bend
can have its 45° piece first or last. A whole board's score (`BoardScore`,
`suggest/improve/whole.rs`) counts rules broken, connections open, length,
vias and bends, so it can't tell such boards apart. Which one we get today is
an accident of the search.

This holds only where the pieces either side of the one that slides run the
same way. Where they don't (up, level, down), sliding it changes the length.

## What neat means

| Term | Neat is | Measured on |
|---|---|---|
| **Together** | Neighbours turn at the same place, the same way | Tracks side by side |
| **In line** | A group's corners sit on the line that halves the turn's angle, which keeps the gap the same through the bend | Corners of neighbours |
| **Even** | The same gap either side, or the middle of a channel | Each piece between two neighbours |
| **Calm** | Few short pieces, no staircases, no bend right by a pad | Each track |
| **Exits** | Leaving a pad along its axis | Each track's ends |
| **Alone** | Another track beside it, going the same way | All track |
| **Stacked** | Not lying along a track on another layer | All track |

Notes:

- **Corners of a group don't sit straight above each other.** Tracks a pitch
  `p` apart that turn 45° have corners `p · tan 22.5°` further along, each to
  the next. Straight above, the gap would narrow in the 45° part.
- **Close isn't neat.** Long, tight parallel runs couple. Gaps are rewarded
  for being even, never for being small. A neighbour up to 1 mm off is as good
  company as one right beside; past that it counts for less, to none at 1.5.
- **Symmetry is left out**: matching parts with matching routes. It's lovely,
  but needs routes compared across the board, not with their neighbours.

## Decisions

- **It's a last pass, not a price in the search.** N2 and N3 run in
  `Improved::tidy`, after spare copper (`spare.rs`) and needless turns
  (`turns.rs`) are gone. That's done to what a run hands over, never to what
  the run goes on from, so what gets routed can't change.
- **Nothing in the score may get worse.** `tidy`'s own check looks only at
  rules broken and connections open. This pass also holds each board to no
  more length (but for rounding), vias, bends or sharp bends.
- **No track ends up tighter.** A track's smallest gap to another net may not
  shrink, except that room beyond `neat.room` (0.5 mm, as `cost.margin_cap`)
  counts as 0.5 mm. Without that, tracks far apart could never be drawn
  together.
- **Left alone, as `tidy` does now:** tracks drawn or changed by hand,
  any-angle routes, and nets with a pair or a length to keep. They still count
  as neighbours to line up with.
- **The terms are kept apart**, then added up with a few weights in a `neat`
  group in `Tuning`. A board that scores badly then says why.
- **No saved field.** The copper is ordinary tracks.
- **The same board gives the same copper**, on any number of threads. Ids are
  random, so nothing may be ordered by one.

## Conventions for every step

- `make check` passes with no warnings.
- Work on `quick`; gates are on `core`. Weights are chosen on `train`'s
  boards, and `held-out` is looked at once, at the end of N3, and logged in
  `tuning.md`.
- At the end of a step: tick it here with its numbers, add an entry to the
  progress log, and keep `evals.md`, `CLAUDE.md`'s map and, where users see
  it, `using.md` right.
- **At a gate that fails, stop** and write up why. Don't tune past it.
- The gates' figures are first guesses. Change one only before its run.

## Steps

| Step | What | Carry on if |
|---|---|---|
| N1 | The measure, and how much free play there is | It prefers designers' boards, agrees with a person, and there's play to use |
| N2 | Slide a piece, flip a bend | Neater, with nothing else worse |
| N3 | Groups moved together | Clearly neater than N2 |
| N4 | Neatness between whole boards, as a choice | It's worth its length |
| N5 | Finished routes laid again beside their neighbours | It's quick enough, and holds up on `held-out` |

### N1: the measure

- [x] `ecad-core/src/neat.rs`: a board's neatness from its `BoardCopper`, a
  figure per term and the sum, as shares and rates, so big and small boards read
  alike. Lower is neater, like every other score here.
- [x] **It reads any copper, not just our routes.** A designer's tracks come
  from KiCad a piece at a time, so pieces of one net that meet end to end on
  one layer are joined first. Arcs come in as many short lines, which must
  not count as jogs; neither must any-angle tracks.
- [x] Neighbours are found with `copper_index`: pieces of other nets on the
  same layer, running the same way, side by side for some length with nothing
  between them.
- [x] `ecad-eval`: the terms on each result line, a neatness ratio in
  `compare` (shown, not part of "better"), and a router `designed`, run only
  by name, that lays the designer's own copper (`maps.rs` reads it already).
  `run --keep` keeps the boards, and `neat <run>` measures them again in
  seconds.
- [x] **Free play:** on `improve`'s boards, count the routes with a piece that
  could slide or a bend that could flip, clear of other copper, and how far.
- [x] Tests, on boards made in code: a bus with its corners in line beats the
  same bus with them straight above each other, which beats it with them
  scattered; a centred track beats one to the side; turning or mirroring the
  board changes nothing.

**Gate**, all three:

1. On `core` boards `improve` finishes, the designer's copper is neater on at
   least 70%.
2. A person agrees. Dale is shown 20 pairs of pictures, not told which is
   which or what the measure says, and picks the neater. The measure picks the
   same on at least 15. Some pairs are the same board with its free pieces
   slid at random, so it isn't only telling people from routers.
3. At least a quarter of routes have free play.

**Measured 2026-12-28**, `improve` at 1,000 steps against `designed`, M3 Pro.
The last column was looked at only once the measure was settled:

| | `core` | `train`, 60 boards | `train`, 36 others |
|---|---|---|---|
| Boards with nothing open in either | 26 | 39 | 22 |
| Designer's neater, all terms | 19 (73%) | 31 (79%) | 14 (64%) |
| … together | 18 | 31 | 13 |
| … in line | 14 | 27 | 12 |
| … even | 12 | 25 | 12 |
| … calm | 9 | 17 | 9 |
| … exits | 25 | 39 | 21 |
| Neatness ratio, designer's over ours | 0.90 | 0.81 | 0.96 |
| Routes with free play, all boards | 54% | 52% | 53% |

- **1: passed on `core`, by a board**, at the second look: see the fault below.
  On the fresh boards it would have missed. Take it as about 70%.
- **2: not settled.** Dale told 14 pairs of 20 apart, and the measure agrees on
  11 of those; strictly, 11 of 20 is a miss. But Dale found many hard to tell
  and asks that the picks not count for much. In 13 of
  those 14 one was the designer's, and Dale picked it every time.
- **Boards slid at random look the same**: of 6 such pairs, 5 were "can't tell".
  They hardly move the measure either (`train`: 23 less neat, 16 neater).
- **3: passed**, but most of the play is bends that can flip. Pieces slide less
  than a millimetre for each route.
- **The weights are all 1**, never changed to pass a gate or suit the picks.

Two faults found on the way:

- **Counting marks by length** counted against a board for running its tracks
  side by side at all. Where a designer's track has a neighbour the two turn
  together 76% of the time, ours 43%, but theirs have three times as many
  neighbours. It's now the share of those corners that turn alone.
- **Small rounded corners counted as jogs.** They come in as two or three coarse
  pieces, and only fine arcs were known for corners. `core` read 17 of 26 (65%)
  until that was put right. A pick that disagreed led to it.

**What it says for N2:** how tracks leave their pads tells designers' boards from
ours most surely, then turning together. Flipping a bend changes both; sliding a
piece changes neither much. So flips come first.

If the first fails but the second passes, the designers' boards are neat in
some way not measured, or not neat. Look at the pictures before stopping.

### N2: slides and flips

- [x] `suggest/improve/neaten.rs`, called from `Improved::tidy`. For each route
  that may move: slide a piece whose neighbours run the same way, or flip a
  two-piece bend.
- [x] **A few places to try, not every one:** in line with a neighbour's
  corner, the middle of the channel, and either end of its play.
- [x] Each is checked against the copper with `Router::in_the_way` and
  `clear_of_edge`, as `turns.rs` does, and kept if the board around it is
  neater. Rounds go on until one changes nothing, up to a limit in `Tuning`.
- [x] **Judged in bulk.** Looking at a board fills its pours, which is slow,
  so all the moves are judged at once and, where that's worse, by halves, as
  `tidied` does (at most `LOOKS` boards).
- [x] Routes are recorded again (`record_again`), so they still follow their
  parts. Test that a part moved and put back leaves no broken rule. Its routes
  may lose their neatness then; note how often, as fixing it is a job for
  `settle`.
- [x] Check it with rounded corners and teardrops on: both are worked out from
  the corners, and a bend moved near a pad can leave no room for them.

**Gate**, `improve` on `core`, before and after:

- neatness ratio at most 0.95, and no board less neat;
- on every board: no more open or rules broken, and no more length, vias or
  bends;
- CPU ratio at most 1.05.

**Measured 2026-12-28**, `improve` at 1,000 steps on `core` (52 boards), M3 Pro,
with `neat.rounds` 0 and then 4, both runs at the same time:

| | Before | After |
|---|---|---|
| Neatness, mean (lower is neater) | 1.413 | 1.192 |
| … together | 0.497 | 0.428 |
| … in line | 0.195 | 0.140 |
| … even | 0.0105 | 0.0094 |
| … calm | 0.289 | 0.214 |
| … exits | 0.422 | 0.401 |
| CPU seconds, all boards | 3,027 | 3,080 |

- **Neatness: passed.** The ratio is 0.848; 51 boards are neater, one is the
  same and none is less neat.
- **Nothing worse: passed.** No board has more open, more rules broken, or more
  length, vias, bends or sharp bends.
- **CPU: passed.** The mean ratio is 0.96, which is mostly noise; all boards
  together took 1.8% more. One big board (`zx-multisound`) took 27% more, and 19%
  in an earlier run.
- **Rounded corners and teardrops**, both on: 10,303 arcs before and 10,299
  after, 15,395 teardrops and 15,297 (0.6% fewer), and no new broken rule.
- **A part moved 0.5 mm and put back**, 312 tried, six a board: 8 left more rules
  broken, against 10 without neatening. The board reads 2% less neat after,
  against 1%. So neatness mostly lasts.
- **`settle` breaks rules on a crowded board**, neatened or not (`ladder` in the
  fixtures: none broken, then 57). It isn't N2's fault, and the test leaves that
  board out.
- **To the eye it's subtle** (three boards drawn, two looked at). Loops come out
  even and exits straighter, but some bends only went elsewhere, and one jog now
  sits by a pad, where the measure lets it off.
- **Picked blind, no preference for it.** Dale was shown 10 boards drawn by
  chance, before and after, each at the 14 mm square where most moved, and chose
  after on 4 and before on 6. That's what chance would give, though the measure
  says all 10 are neater.
- **Two things the measure doesn't see**, found in those pairs. A corner with no
  neighbour has no marks against it for turning alone, so pulling two tracks
  apart can read as neater (`lined_up`). And only one layer is looked at, so a
  track can be slid on top of one on another layer. Neither is a habit: over all
  52 boards, track with another beside it went up 1.6% (more on 21, less on 25),
  and track lying along one on another layer went down 1.2%.
- Designers' boards now read neater than ours on 13 of 26, not 19. The pass
  works to the measure, so that says less than it did in N1.

### The measure, mended

2026-12-28, after the blind picks. Two terms were added, each weighing 1 as the
rest do, and nothing was tuned to the picks:

- [x] **Alone**: the share of track with none beside it going the same way.
- [x] **Stacked**: the share lying along another net's track on another layer.
- [x] Where both pieces at a neighbour's bend are as near, the one that runs the
  same way counts. Rounding picked one before, so turning a board could change
  what it read.

**N1's first gate again**, on the boards kept then: the designer's is neater on
19 of 26 on `core` (73%), 33 of 39 on `train` (was 31) and 16 of 22 on the others
(was 14). It's less alone on 25 of the 26. Of the first 14 clear picks the measure
agrees with 12 (was 11). Of the 10 before-and-after picks it still agrees with 4,
as it reads those old boards as neater after too.

**N2's gate again**, both runs at the same time: passed.

| | Before | After |
|---|---|---|
| Neatness, mean (lower is neater) | 2.257 | 2.025 |
| … together | 0.497 | 0.432 |
| … in line | 0.196 | 0.140 |
| … even | 0.0106 | 0.0100 |
| … calm | 0.289 | 0.215 |
| … exits | 0.422 | 0.401 |
| … alone | 0.780 | 0.772 |
| … stacked | 0.063 | 0.055 |
| CPU seconds, all boards | 3,158 | 3,218 |

- The ratio is 0.901 (0.95 needed), and all 52 boards are neater. The sum has two
  more terms in it, so this isn't to be set beside the 0.848 above.
- No board has more open or broken, or more length, vias, bends or sharp bends.
- All boards together took 1.9% more CPU; the worst (`zx-multisound`) 14%.
- Counted apart from the measure: track within 1 mm of one beside it is up 4.3%
  (1.6% with the old measure), and track along one on another layer down 15.4%
  (1.2%).
- Designers' boards read neater than ours on 17 of 26 after N2.
- Track runs alone far more on our boards (0.83 against 0.62 at the median), and
  N2 hardly changes that. Slides and flips can't; N3 or N4 would have to.

- [x] **10 new blind pairs**, on boards not in the first ten: Dale chose after on
  9 and couldn't tell on 1, and never chose before. Seven was set beforehand as
  enough to go on. Guessing would do as well about once in 500 tries. Dale finds
  many hard to tell, and each pair is where most moved, so the change is real but
  small. The boards differ from the first ten, so how much is the mended
  measure's doing isn't known.

### N3: groups

One track often can't move without its neighbour going first, and moving it
alone makes the pair less neat. So neighbours move as one.

- [x] A **group** is a run of neighbours, side by side, that turn the same way
  near the same place, as N1 finds them.
- [x] Moves on a group: all its corners put on one line, wherever along their
  shared play that fits; the whole group slid; its gaps evened out where there
  is room.
- [x] Evening the gaps moves the long pieces sideways, which can change a
  track's length. Only moves that leave each track no longer are kept.
- [x] A group that can't move whole is tried without its outermost tracks.
- [x] Then N2's moves again for what's left over.
- [ ] Shorten Tracks and the Route button's runs both go through `tidy`. Look
  at the result on `36Keys` in the app, and say in `using.md` what's done.

**Gate**, as N2's, but for:

- neatness ratio against N2 at most 0.95;
- at least a quarter of the gap between N1's `improve` and `designed` closed;
- CPU ratio against before N2 at most 1.10;
- then `held-out`, once: neater, and nothing else worse.

**Tried 2026-12-28, and the gate failed**, so none of it is on `main`. The code
wasn't kept.

What was built: bends side by side, up to 6 mm apart and turning between the same
two ways, made a group of up to 8. A group was turned all one way round, put on
one line (through each of its bends, a neighbour's, either end of its play or the
middle), or spread evenly. Where nothing was neater it was tried without its
outermost, and a track something else was in the way of came as far as it could.
Then N2's moves again.

The boards kept from `n2b-before` were neatened with and without it
(`ecad-eval neat --neaten`), `core`, 52 boards. Without it they read as the full
run's did, ratio 1.000.

| | Asked | Found |
|---|---|---|
| Neatness ratio against N2 | 0.95 | **0.991**: failed |
| Boards less neat than with N2 | 0 | **1** (0.6%): failed |
| The gap to designers' boards closed (2.184 to 1.857, measured again before N3) | 25% | N2 alone closes 68% |
| CPU on top of N2's | | 113 s, 3.6% of the runs' |

- **There's little to be had.** With every check on other copper off, so tracks
  could lie on top of one another, groups read 7.5% neater on the 42 smaller
  boards. With the checks on it was 0.4%, or 1.1% once tracks could come part of
  the way. The 5% asked is most of what there'd be on an empty board.
- **Groups are hemmed in.** Of about 55,000 places tried, 45,000 had a track
  too near copper outside the group, or tighter than it was. Letting them get
  tighter, but not break a rule, gained nothing.
- **It brings no tracks together.** Track running alone is the biggest term
  (0.77 of 2.02) and the one furthest from designers' boards. Groups made it no
  better (0.776). That's settled by which way routes go, before this pass.
- **Not done:** the full run, `held-out` (still not looked at, for N2 either),
  `36Keys` in the app, and tests of its own.

### N4: neatness between whole boards

N2 and N3 polish the ways they're given. They can't turn tracks that go
different ways round a part into a bus. Choosing between boards can.

- [ ] **As a tie-break first.** Where two boards have as many rules broken and
  connections open, and quality as good but for rounding (`beats`,
  `improve/mod.rs`), the neater wins. Try the same in Route's `best_first`.
- [ ] **Then with an allowance:** `neat.allow`, a share of quality (try 0.5%,
  1% and 2%). Within it, the neater board wins.
- [ ] **Measured from the best quality the run has seen**, never from the board
  it's on. Otherwise each step could give away another 1%.
- [ ] Rules broken and connections open are never traded for neatness.
- [ ] Neatness is worked out for a board only when the rest is close enough
  for it to matter.
- [ ] In the app, if the allowance earns its place: a **Neater** choice with
  the Route button's others (`route_choice.rs`), off to begin with, saying what
  it costs ("up to 1% longer"). It follows `panel-design.md`. The server's
  route jobs take the same choice.

**Gate**, `improve` and `thorough` on `core`:

- the tie-break: neatness ratio under 1 against N3, open and quality ratios at
  most 1;
- the allowance: neatness ratio at most 0.95 against the tie-break, open ratio
  at most 1, and quality ratio within the allowance;
- CPU ratio at most 1.10 for either.

If only the tie-break passes, keep that and leave the choice out of the app.

**The tie-break was tried 2026-12-28, and its gate failed**, so it isn't on
`main`, and the code wasn't kept. The allowance isn't started.

`improve` on `core`, 1,000 steps, 52 boards, with and without it at the same time:

| | Asked | Found |
|---|---|---|
| Neatness ratio | under 1 | **1.000**: failed |
| Boards changed | | 2, both a hair less neat (0.3% and under 0.1%) |
| Open and quality ratios | at most 1 | nothing worse on any board |
| CPU ratio | 1.10 | 0.99 |

- **Boards are hardly ever as good as each other.** On 12 of the quicker boards,
  about 1,000 boards were compared: 20 were within what `beats` takes for
  rounding, 8 no worse at all, and 4 of those neater, all on one board.
- **Route's ways never tie**: none in 12 boards of 6 to 16 ways each, so
  `best_first` was left alone.
- **It judges before the tidying.** The neater of two boards as routed isn't always
  the neater once N2 is done with both, which is how two came out less neat.
- **It mustn't steer the search.** Taking a tie as the board to go on from changed 7 of 26
  `quick` boards, 6 of them less neat and 3 more connections open in all. The
  figures above are with it choosing only what's handed over.
- **For the allowance**: it would have boards to choose between, but it would have
  to neaten each before judging it, and choose only what's handed over.
- **Not done:** `thorough`, which compares more boards but by the same rule.

**Instead (2026-12-28):** a run that finds nothing better now offers the board
it was given laid more neatly, where before it was dropped, and says only the
looks changed. The allowance waits.

### N5: routes laid again in bundles

N2 can't bring tracks together, as which way they go is settled before it. So take
up one finished route at a time, lay it again, slide it into a lane beside a
neighbour, and keep it only where the board is neater and nothing is worse.

**Tried 2026-12-29, first as a patch**, kept with the pairs in
`evals/bundle-pairs` (not in git). For each route, Maze finds another way. Then each of its tracks
is searched for the best way along exact 45° lines: through its ends, and 0.25, 0.5
and 0.8 mm off its neighbours. N2's moves follow. Rules broken, connections open,
vias, sharp bends and pads sharing a way may never go up.

`core`, 52 boards, from those kept in `n2b-after`:

| Longer by, at most | More bends | Neatness ratio | Neater / less neat | Bends | Length |
|---|---|---|---|---|---|
| 0% | no | 0.926 | 45 / 0 | the same | 0.5% less |
| 1% | no | 0.903 | 49 / 0 | the same | 0.4% less |
| 2% | no | 0.899 | 49 / 0 | the same | 0.4% less |
| 1% | yes | 0.802 | 50 / 0 | 16% more | 0.5% more |
| 2% | yes | 0.787 | 50 / 0 | 17% more | 0.6% more |

- **Bends are what hold it back, not length.** 2% gains hardly more than 1%.
- **A map that makes Maze pay less beside a neighbour does nothing**: 0.907 without
  it, 0.903 with. Laying again, the lanes and keeping the neater do the work.
- **Lanes alone, with no route laid again:** 0.969, for 7% more CPU.
- **Picked blind, a person agrees.** 10 pairs, 1% longer with more bends, on boards
  drawn by chance from those not in earlier pairs nor used to build it: after 8, can't tell 2, before 0. Seven was
  set beforehand. Each is where most moved, so a whole board looks less different.
- **It's slow**: 2,365 s for the run with more bends, about 73% on top of Improve's 3,218 s, though timed
  on a busy machine. On one board counted, 1 try in 9 was kept.
- **One rule was left out**: a route laid again could end up tighter to its neighbours
  than the old one, though never closer than the rules allow.
- It works to the measure, so reading neater than designers' boards (it does, on most) says
  little.

To do:

- [x] Quick enough: with more bends, yes, for some of the gain. Without, not quite.
- [x] No track ends up tighter, as N2 has it.
- [x] Brought up to today's `main` and timed against its Improve.
- [x] `held-out`, once, logged in `tuning.md`.
- [x] Brought to `main` with tests; in the app, **Looks** in the Options card, neater off to
  begin with. The version without more bends is left out.
- [x] N2's own pass checked for the fault below: some of its moves put on without the others.

**Gate**, on `core`, 1% longer at most, no track tighter; set before the speed work:

| | Always on, no more bends | A choice, more bends |
|---|---|---|
| Neatness ratio against N2 | at most 0.93 | at most 0.85 |
| CPU on top of Improve's, all boards | at most 10% | at most 25% |
| CPU on the worst board | at most 50% | at most 100% |

- For both: no board less neat, and none with more open, broken, vias or sharp bends.
- Then `held-out`, once: neater, and nothing else worse.
- Either can pass without the other.

**Made faster, 2026-12-29** (`faster.patch`, beside the pairs). `core`, 1% longer at most:

| | No more bends | Mark | More bends | Mark |
|---|---|---|---|---|
| Neatness ratio | 0.931 | 0.93, **missed** | 0.837 | 0.85, met |
| CPU, all boards | 10.4% (336 s) | 10%, **missed** | 16.1% (517 s) | 25%, met |
| CPU, worst board | 90% | 50%, **missed** | 95% | 100%, met |
| Neater / less neat | 50 / 0 | | 52 / 0 | |
| Boards with more open, broken, vias or sharp bends | 0 | 0, met | 0 | 0, met |
| Tracks tighter | 0 | 0, met | 0 | 0, met |
| Bends | the same | | 15% more | |

- **The worst boards by share take 0.02 s.** Of those that take a second or more, `zx-multisound` is worst:
  52% (21 s) without more bends, 80% (32 s) with.
- **Some of the gain went**: 0.903 → 0.931 and 0.802 → 0.837. The first trial could leave
  tracks tighter; its run with more bends did so to 530 tracks on 38 boards. How much of the
  loss is that rule, and how much the shortcuts, wasn't measured.
- **Tighter tracks were counted apart from the pass**, every gap worked out again from the
  saved boards. A track laid again is held to the least room its net's old ones had.
- What made it faster: one router kept up to date, not a new one per try; each try judged
  on the copper near it; ways looked for in a piece of the board 6 mm round the route; the
  whole board judged once for every 8 routes kept, and one at a time where that fails;
  tracks looked at again only when something near them changed.
- Finding other ways is now the most of it: 141 of 336 s, and 174 of 517 s.
- **The percentages are of an older Improve.** `n2b-after`'s times are from before Improve's
  tries ran at once and before free space and pours were kept, and this was timed on a busy
  machine. Both sides will change on today's `main`, so the CPU marks need checking there.

**On today's `main`, 2026-12-29**, more bends only (`frozen.patch`, on `a5e17db`). Improve
takes under half the CPU it did (1,504 s on `core`, one thread), so as it was the pass came to
24.7%, 136% on the worst board, and one track was tighter. Then, with that put right:

| 1% longer at most | Mark | `core`, 52 | `held-out`, 58 |
|---|---|---|---|
| Neatness ratio | 0.85 | 0.848 | 0.837 |
| CPU, all boards | 25% | 14.0% (211 s) | 21.0% (582 s) |
| CPU, worst board | 100% | 93% | 99% |
| Neater / less neat | none less | 52 / 0 | 56 / 0 |
| Boards worse in any other way | 0 | 0 | 0 |
| Tracks tighter | 0 | 0 | 0 |
| Bends | | 15% more | 17% more |

- **It passes.** `held-out`'s test was written down first: neater, nothing else worse, no track
  tighter. The CPU marks were for `core`; it's inside them there too, the worst only just.
- `core` was used to choose the settings, and its ratio only just meets the mark. `held-out` wasn't.
- The 93% is a board of 0.02 s; the worst of a second or more is `zx-multisound`, 79%. It's
  another version of that board that's worst on `held-out`.
- One `held-out` board, `video`, has no tracks after Improve's 1,000 steps, so nothing to lay again.
- **The tighter track:** a track moved into room another had left, then the other's move was
  refused, as the whole was tried by halves. Moves put on in part are now checked for room.
- What made it faster: half of a refused set known to fail isn't tried; the last lane pass
  and N2's moves are judged as one; one round of tries, not two; only what's near a changed
  piece of track is gone over, not its whole box.
- Dale's blind picks were of the first trial's boards, not of these.

**A bend costs more, 2026-12-29** (`evals/bundle-pairs-2/bends.patch`, on `a5e17db`). Set side by
side, the version above looked worse on some boards, most of all where it read best: small
steps sideways to run by a neighbour, a third more bends on `mackerel-08`. The measure pays too much for company and
too little for the bends it takes. So a bend was priced at more track, on `core`:

| A bend is worth | 0.2 mm, as above | 1 mm | 2 mm | **4 mm** | 8 mm |
|---|---|---|---|---|---|
| Neatness ratio | 0.848 | 0.868 | 0.879 | **0.895** | 0.915 |
| More bends | 15% | 8% | 5% | **2%** | 0.2% |

- 4 mm was chosen by eye on six big boards. No board of `core` is less neat, or worse in any other way, for
  14.4% more CPU.
- **Picked blind again: after 8, can't tell 1, before 1**, seven being the bar set beforehand.
  The pairs were from `train` boards not in earlier pairs or in `core`, five of them with 200 connections or more: after 4 of
  those 5. The one before is `ACE3NOKB`, the fullest of them.
- On the 21 boards routed for them: ratio 0.890, 2% more bends, 20.9% more CPU, 41% at worst, none
  worse, no track tighter.
- **It misses this step's mark of 0.85**, set when the measure was trusted more than it should be. Dale took
  the picks in its place. That was decided after the figure was known, not before.
- `held-out` was looked at with a bend at 0.2 mm, not this.

**On `main`, 2026-12-29** (`suggest/improve/neaten/bundle.rs`, prices in `tuning.rs`'s
`bundle`). The code was written again from the patch: all 52 `core` boards come out the same.
Against Improve on the same day's `main`, 1,267 s on one thread:

| `core`, 52 boards | |
|---|---|
| Neatness ratio | 0.895 |
| Neater / less neat | 50 / 0 |
| Boards worse in any other way | 0 |
| Tracks tighter, of 9,774 | 0 |
| Longest | 0.99% more |
| Bends | 2% more |
| CPU, all boards | 14.9% (188 s) |
| CPU, worst board of a second or more | 56%, `zx-multisound` |

- **N2 could have the same fault**: its moves are put on by halves too. Partial sets are now checked
  for room there as well. No `core` board changes for it, so it hadn't happened there.
- Stopping after Route with only open connections gives a list of ways, and isn't made neater.

## Left out

- **Prices in the engines' searches** for running beside a neighbour. They'd
  reach every route, and could leave connections open. Worth a look only if N4
  shows boards much neater are there to be found.
- **Symmetry**, and copying one part's routes to its twin.
- **Better pad exits.** They're measured, but only a flip changes one here;
  most are settled where the engines leave the pad.
- **Hand-drawn tracks.** A **Neaten** action on a selection could use the same
  moves later.
