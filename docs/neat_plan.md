# Neat tracks plan (N1–N4)

Make routed boards look as if someone cared, without making them worse:
tracks that run together turn together, their bends line up, the gaps
between them are even, and no piece jogs for no reason.

Not started. It's built to be stopped early: N1 changes no copper, and says
whether neatness can be measured and whether there's enough free play to be
worth using.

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

Notes:

- **Corners of a group don't sit straight above each other.** Tracks a pitch
  `p` apart that turn 45° have corners `p · tan 22.5°` further along, each to
  the next. Straight above, the gap would narrow in the 45° part.
- **Close isn't neat.** Long, tight parallel runs couple. Gaps are rewarded
  for being even, never for being small.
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

### N1: the measure

- [ ] `ecad-core/src/neat.rs`: a board's neatness from its `BoardCopper`, a
  figure per term and the sum. Weighed by length, so big and small boards read
  alike. Lower is neater, like every other score here.
- [ ] **It reads any copper, not just our routes.** A designer's tracks come
  from KiCad a piece at a time, so pieces of one net that meet end to end on
  one layer are joined first. Arcs come in as many short lines, which must
  not count as jogs; neither must any-angle tracks.
- [ ] Neighbours are found with `copper_index`: pieces of other nets on the
  same layer, running the same way, side by side for some length with nothing
  between them.
- [ ] `ecad-eval`: the terms on each result line, a neatness ratio in
  `compare` (shown, not part of "better"), and a router `designed`, run only
  by name, that lays the designer's own copper (`maps.rs` reads it already).
- [ ] **Free play:** on `improve`'s boards, count the routes with a piece that
  could slide or a bend that could flip, clear of other copper, and how far.
- [ ] Tests, on boards made in code: a bus with its corners in line beats the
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

If the first fails but the second passes, the designers' boards are neat in
some way not measured, or not neat. Look at the pictures before stopping.

### N2: slides and flips

- [ ] `suggest/improve/neat.rs`, called from `Improved::tidy`. For each route
  that may move: slide a piece whose neighbours run the same way, or flip a
  two-piece bend.
- [ ] **A few places to try, not every one:** in line with a neighbour's
  corner, the middle of the channel, and either end of its play.
- [ ] Each is checked against the copper with `Router::in_the_way` and
  `clear_of_edge`, as `turns.rs` does, and kept if the board around it is
  neater. Rounds go on until one changes nothing, up to a limit in `Tuning`.
- [ ] **Judged in bulk.** Looking at a board fills its pours, which is slow,
  so all the moves are judged at once and, where that's worse, by halves, as
  `tidied` does (at most `LOOKS` boards).
- [ ] Routes are recorded again (`record_again`), so they still follow their
  parts. Test that a part moved and put back leaves no broken rule. Its routes
  may lose their neatness then; note how often, as fixing it is a job for
  `settle`.
- [ ] Check it with rounded corners and teardrops on: both are worked out from
  the corners, and a bend moved near a pad can leave no room for them.

**Gate**, `improve` on `core`, before and after:

- neatness ratio at most 0.95, and no board less neat;
- on every board: no more open or rules broken, and no more length, vias or
  bends;
- CPU ratio at most 1.05.

### N3: groups

One track often can't move without its neighbour going first, and moving it
alone makes the pair less neat. So neighbours move as one.

- [ ] A **group** is a run of neighbours, side by side, that turn the same way
  near the same place, as N1 finds them.
- [ ] Moves on a group: all its corners put on one line, wherever along their
  shared play that fits; the whole group slid; its gaps evened out where there
  is room.
- [ ] Evening the gaps moves the long pieces sideways, which can change a
  track's length. Only moves that leave each track no longer are kept.
- [ ] A group that can't move whole is tried without its outermost tracks.
- [ ] Then N2's moves again for what's left over.
- [ ] Shorten Tracks and the Route button's runs both go through `tidy`. Look
  at the result on `36Keys` in the app, and say in `using.md` what's done.

**Gate**, as N2's, but for:

- neatness ratio against N2 at most 0.95;
- at least a quarter of the gap between N1's `improve` and `designed` closed;
- CPU ratio against before N2 at most 1.10;
- then `held-out`, once: neater, and nothing else worse.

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

## Left out

- **Prices in the engines' searches** for running beside a neighbour. They'd
  reach every route, and could leave connections open. Worth a look only if N4
  shows boards much neater are there to be found.
- **Symmetry**, and copying one part's routes to its twin.
- **Better pad exits.** They're measured, but only a flip changes one here;
  most are settled where the engines leave the pad.
- **Hand-drawn tracks.** A **Neaten** action on a selection could use the same
  moves later.
