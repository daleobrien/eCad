# Refactor plan (F1–F5)

Status: open, started 2027-01-01. No step changes what eCad does,
what it saves, or the copper it routes.

## Is one needed?

A small one. Measured at `a94f6d4`, 200,000 lines of Rust in nine crates:

| | Found | Verdict |
|---|---|---|
| File sizes | Few over 1,200 lines; the biggest is a generated table | Fine |
| Leftovers | No `TODO`, `FIXME` or `HACK`; about 20 lint exceptions | Fine |
| Crates | `ecad-core` has no UI, and the app, server and eval sit on it | Fine |
| Modules in `ecad-core` | 117 at the top level, and **54 of them, 35,000 lines, form one cycle**: each needs, in the end, all the others | F2 |
| `SheetView` | **1,066 methods in 135 files**; any of them can change any of its fields | F3 |
| Functions | 88 of 6,979 are over 100 lines; a few decide what every click and key does | F4 |
| Core's tests | 54 test files, each linked as a program of its own | F1 |
| `CLAUDE.md` | A source map it says it isn't, read into every session | F5 |

The cycle is why `ecad-core` can't be split, and why it's hard to say what a
change can reach. It's also shallow. Put the modules in the order below and
only **33 links, 50 references,** point the wrong way. Most are a type or
a small helper living in the wrong file.

The links are F2a's test's count; the rest of the table is from a rougher script.

## Steps

| Step | What | Done when | Size | Model, effort |
|---|---|---|---|---|
| F1 | Core's tests in 3 programs, not 54; a record of today's behaviour | `make check` runs the same tests as before | Small | Sonnet, medium |
| F2 | Layers in `ecad-core`, held by a test | The exceptions list is empty | Large, in 5 parts | Opus, medium |
| F3 | `SheetView`'s state in groups that guard their fields | Every group's fields are private to it | Medium | Opus, medium |
| F4 | The longest functions split | The ones listed are under about 100 lines | Medium | Opus, medium |
| F5 | `CLAUDE.md` cut to rules and layout | Under 70 lines | Small | Sonnet, medium |

F1 comes first. F2 and F3 don't touch each other's files, so either can be
next; F4's app half follows F3. Each can be the last: none leaves the code
half-moved.

### F1: tests

- [x] Move `crates/ecad-core/tests/*.rs` into `tests/it/`, as modules of one
  `main.rs`, so 3 programs are linked and not 54. `fixtures` stays where it is.
  `pathfinder_early.rs` and `pathfinder_left_out.rs` stay as they are: each
  sets `tuning`, which can be set only once in a program.
- [x] Compare the count and names of tests before and after.
- [x] Keep a routing run from before F2, to compare each part with:
  `ecad-eval cases`, and the `quick` split with a budget in steps, not
  seconds, so it repeats. Every copper hash must stay the same.
- [x] `edit_tests.rs`: add a test for each thing Esc and Return do in
  `on_key`, and each thing a press on the board can land on, in order. F4
  relies on them.
- [x] Note how long a build takes after a one-line change in `geometry.rs`,
  and in `suggest/`, with the machine otherwise idle (taken with the
  machine shared, so rough: see the progress log).

The run to compare with is `evals/refactor-before` (and
`-cases`), made at `ac54ada` before any code moved, with `--jobs 3 --threads 1`
and the default steps. Repeat it under another name and set every line's
`status`, `copper` and `ways` hashes side by side (`compare` doesn't):

```
ecad-eval cases --name <name>-cases
ECAD_CORPUS=~/Code/pcb-corpus ecad-eval run --name <name> --split quick \
  --routers route,pathfinder,improve --jobs 3 --threads 1
```

### F2: layers in `ecad-core`

A module uses its own layer and those above it in this table, never below.

| Layer | Folder | Holds | Such as |
|---|---|---|---|
| 0 Base | `base/` | Knows nothing of drawings (19) | `geometry`, `fast_hash`, `threads`, `tuning`, `pad_polygon` |
| 1 Data | `data/` | What's saved, and simple questions and edits of it (24) | `model`, `board`, `footprint`, `keepout`, `track_edit` |
| 2 Reading | `reading/` | What a drawing means, and edits that go by it (31) | `netlist`, `rules`, `board_copper`, `knowledge`, `wire_route` |
| 3 Finish | `finish/` | Copper worked out from copper, and what it comes to (10) | `pour`, `corners`, `teardrop`, `trim`, `expand` |
| 4 Routing | `routing/` | One route at a time (10) | `band`, `topo`, `route`, `engine`, `laid`, `shove` |
| 5 Checks | `checking/` | What's wrong (6) | `checks`, `design_check`, `dfm`, `courtyard` |
| 6 Jobs | `jobs/` | Whole runs and tools, suggestions, files in and out (24) | `suggest`, `swaps`, `gerber`, `document`, `tidy_sheet` |

Each of the 124 is in its layer's folder in `crates/ecad-core/src`. When F2a placed them,
**33 links, 50 references,** went the wrong way: 9 for F2b, 8 for F2c, 7 for
F2d and 9 for F2e.

- [x] **F2a: the test.** `tests/it/layers.rs` has the table with every
  module in it (since F2e, the folders in order), reads the source, and fails on a link the wrong way
  that isn't in its list of exceptions, or an exception no longer needed. So
  the list only shrinks. Modules in one layer may use each other.
- [x] **F2b: types to where they're saved.** `Style` out of `band`;
  `LaidRoute` and its parts out of `laid`; `Swapped` out of `swaps`; `Fact`
  out of `knowledge`; `Fab` and `FabLimits` out of `rules`; `NetColours` out
  of `net_tints`. The modules are already in the layers their work belongs in.
- [x] **F2c: findings.** `Rule`, `Fix` and `Problem` move from `checks` and
  `board_copper` to a module in Reading. `lengths`,
  `knowledge` and `copper_index` then report problems without needing `checks`.
  `Board::via_problems` goes to `board_copper`, and `keepout`'s check to `checks`.
- [x] **F2d: shapes.** `pour/outlines.rs` and `pour/cutout.rs` (all of it is
  general) become Base modules, as `footprint`, `pad_polygon`,
  `board_copper` and `topo` all use them. `board_copper` needs `Fill` in
  Reading as well. The stroke font, and what flattens a silkscreen drawing, go
  from `gerber` to where `board_text`, `reference_spot` and `dfm` can use them.
- [x] **F2e, first half: the rest,** until the list is empty. Most were a
  reference or two; the biggest was `route`'s `Router`, which Finish uses to ask
  what's in the way. That half is now `clearance/`, in Reading; steps and
  laying stay in `route`.
- [x] **F2e, second half: folders.** The files are in a folder per layer, in a
  commit that only moves them. `lib.rs` keeps the names as they were with
  `pub use base::*` and so on, so the app, server and eval didn't change, and
  `layers.rs` reads the folders. Checks' folder is `checking/`, as
  `checks` is a module in it.

`#[serde]` names and attributes move with their types untouched;
`tests/format.rs` and its fixtures show that no file changed. Every part is
compared with F1's routing run. A difference means a mistake: put it right, don't accept it.

**Gate for another crate: decided, not done.** With the list empty, routing
(layers 4 to 6) could be a crate of its own, if F1's timings showed it would take
a good part off everyday builds. They don't: after an edit in core a rebuild
takes 3–4 s (roughly, with the machine shared). The test gives the order without
the cost of a crate.

### F3: `SheetView`

`sheet_view/state/` had `file`, `pcb` and `routing`. Carry on that way;
don't make separate GPUI entities, as nearly every card reads the drawing and
selection, and they'd have to keep each other up to date.

- [x] Give each of the three groups there were a file (`state/file.rs`,
  `state/routing.rs`, `state/board_view.rs`), its fields private to it, and
  methods for what's done to it: what starts, stops and puts away a run, what
  puts down a selection, a drag from start to end, a file saved or opened.
- [x] Methods that only touch one of those three move to it.
- [x] Group the loose fields (most of its 91) by what uses them: **schematic**
  (selection, hover, drag, wiring that follows), **typing**, **ink**, **hand**
  (the tool, and Pan), **panels** (with the palettes), **menus**, **looks**,
  **page views** and **previews**. "Chrome" and "cards" had nothing in common
  within them, so what one card alone uses is a small struct in that card's
  file. `drawing`, `history`, `viewport` and `focus` stay at the top.
- [x] Give each of those a file, private fields and methods in the same way.
- [x] Methods that only read one of those move to it. One that needs the whole
  view stays on `SheetView`; there's no target for how many.

### F4: long functions

Worth splitting, as they change often or are hard to follow:

- [x] `sheet_view/input.rs`: `on_key` (349 lines), `on_mouse_move`, `press`;
  `board_input.rs`: `board_mouse_down` (257), `board_mouse_move`. Each is a
  list of "if this is going on, it takes the event". Make each part a method
  that says whether it took the event, called in the same order from a short
  list. **The order is the behaviour**; F1's tests hold it.
- [x] `gerber/manufacturing.rs`: `manufacturing` (419), one function per kind
  of file (copper, mask, paste, silkscreen, drill). The files must come out
  the same, byte for byte.
- [x] `knowledge.rs`: `problems` (260), one function per kind of fact.
- [x] `kicad/schematic.rs`: `import_schematic` (277), one function per kind
  of item.

### F5: `CLAUDE.md`

- [x] Keep the rules, a line per crate, and F2's layers. Each file's note
  goes to its own `//!` doc, if it says something that isn't there already.
- [x] Change `ecad-finish-step`, which asks for the map to be added to.
- [x] `rust-port-plan.md` has grown to 2,100 lines in two weeks: put its
  log up to today in a dated file, as was done on 2026-12-19.

## Left alone

- **The search loops** (`find_path_after` in `engine/maze.rs`, `find` in
  `topo/search.rs`): long, but they're where the time goes, and
  splitting them risks speed for looks.
- **Icons** (`action_shape`, `paint_icon`): long lists of drawings.
- **`suggest/`** inside: 17,000 lines, but nothing else in core needs it, and its
  files are already one idea each.
- **One struct for drawing, footprints and netlist**, which 124 functions
  take two or all of: tidier to read, but it touches everything and fixes
  nothing.
- **New features' code.** Carry on with features between steps; only the
  commit in F2e that moves the files needs nothing else in flight.
