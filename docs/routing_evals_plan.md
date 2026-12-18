# Routing evals plan (K1–K5, E1–E3)

Routing is measured today on one board, 36Keys, with a throwaway ignored
test per step. This plan builds a set of real boards to measure every
engine on, so a change to routing can be kept or dropped on numbers from
many boards, not one.

The boards come from public corpora of KiCad designs:

- **[punkfab/pcb-corpus](https://github.com/punkfab/pcb-corpus)**, the main
  set: 235 boards (178 two-layer, 57 four-layer), each as the designer
  routed it (`board.kicad_pcb`) and with its tracks, vias and fills taken
  out (`unrouted.kicad_pcb`), plus its rules (`board.kicad_pro`,
  `board.kicad_dru`). Split easy / medium / hard by connections (under 40,
  40–149, 150+). Every board was routed in full by its designer; 77 pass
  KiCad's DRC under their own rules. A baseline router (TraceMaker, 30 s)
  connects 94.5% of connections and routes 20% of boards clean.
- **[PCBench](https://github.com/PCBench/PCBench)**, later: 164 boards (MIT),
  KiCad 5 era, with published results for FreeRouting, PcbRouter and an
  RL/MCTS router.

eCad can't read a `.kicad_pcb` yet, so K1–K5 build the importer and E1–E3
the eval on top of it.

## Order and why

| Step | What | Why this place |
|---|---|---|
| K1 | **Board import, core**: a `.kicad_pcb` as a drawing with a stand-in schematic | Nothing else can start until a board comes in. |
| K2 | **Corpus check**: every corpus board imports, and its designer's routing leaves nothing unrouted | The corpus is its own test of the importer: any open connection is an importer bug. |
| K3 | **Rules** from `.kicad_pro`: classes, widths, clearances, fab minimums | Without the board's own rules a route can't be judged. Checked on the 77 clean boards. |
| K4 | **In the app**: File ▸ Import ▸ KiCad Board… | Lets a person look at a board the eval did badly on. Not needed by the eval itself. |
| K5 | **KiCad 5 boards** (PCBench) | A second corpus with other routers' results to compare with. Optional. |
| E1 | **Runner**: every board × engine, results as JSON | Needs K2 (boards that import right) and K3 (rules to check against). |
| E2 | **Compare** two runs, board by board | What makes a change a keep or a drop. |
| E3 | **Tuning**: settings in one struct, searched on a held-out split | Needs E2. |

K3 and K4 stand on their own and can be done in either order after K2.

## Claude modes per step

Start each step in a fresh session from this file. Tell it the step, and
have it stop when that step's checks pass.

| Step | Design (plan mode) | Code | Why |
|---|---|---|---|
| K1 Board import | Opus 5.5, high | Opus 5.5, high | The geometry conventions (y flipped, pad angles absolute, bottom parts mirrored in the file) are easy to get subtly wrong, and the stand-in schematic decides how the rest of eCad sees the board. |
| K2 Corpus check | none | Opus 5.5, medium | Debugging against real boards: each failure is a convention K1 missed. |
| K3 Rules | Opus 5.5, high | Sonnet 5.5, high | The mapping onto net classes and fab limits is the design; the code is plain once it's agreed. |
| K4 In the app | none | Sonnet 5.5, medium | Follows the three KiCad imports already there. |
| K5 KiCad 5 | none | Sonnet 5.5, high | The same parser with older names. |
| E1–E3 | Opus 5.5, high | Opus 5.5, high | Designed after K2, when it's known what the boards look like in eCad. |
| Docs, any step | none | Haiku 5.5, low | When only `using.md`, the progress log and the `CLAUDE.md` map are left. |

## Where the boards live

Clone the corpora outside the repo (say `~/Code/pcb-corpus`) and point the
checks at it with `ECAD_CORPUS`. Each board keeps its own licence: 67 are
GPL-3.0 and others share-alike (CERN-OHL-S, CC-BY-SA), so the corpus isn't
copied into the repo. The repo's own fixtures are small boards written by
hand for K1's tests. The checks that use the corpus are ignored tests (as
the 36Keys ones are) and skip when `ECAD_CORPUS` isn't set, so `make check`
never needs it.

## K1: board import, core

A new `kicad/board.rs` next to the footprint, symbol and schematic
importers, on the same S-expression parser:

```rust
pub struct BoardImport {
    pub drawing: Drawing,
    /// The board's footprints by the name its placements use.
    pub footprints: HashMap<String, Footprint>,
    /// What didn't come in exactly (see Losses).
    pub notes: Vec<String>,
}
pub fn import_board(text: &str, name: &str) -> Result<BoardImport>;
```

`BoardCopper::new` already takes the footprints as a map, so the eval
never writes a footprint file; only the app import (K4) does.

### The stand-in schematic

eCad works nets out from the schematic (`Netlist::new`: wires, pins and
net labels), and a board's placements hang off schematic parts. A board
file has no schematic, so the import makes one:

- Each footprint becomes a part: a plain box with one pin per distinct pad
  name, its Reference, Value and Footprint fields from the footprint's
  properties, and a placement on the board.
- Each pin on a net gets a short wire and a net label naming it, with
  `pin_net::connect_pin` (the same as connecting a pin by net name in the
  app). Same-named labels join across pages, so the parts are spread over
  pages of about 50 parts each. That keeps each page readable and keeps
  `Netlist::new`, which compares every pin with every other on a page,
  quick on boards with thousands of pads.
- No label for a pad whose net is KiCad's `unconnected-(…)` or that is
  alone on its net.
- Net names are kept as KiCad has them (`/SDA`, `Net-(U1-Pad3)`), so a
  result can be matched against the corpus's own numbers.

### Pads and pin numbers

eCad pads and pins are numbered (`i32`), 0 for a mechanical pad. KiCad pad
names are text: `1`, `A1` on a BGA, `EP`, or empty.

- A footprint whose pad names are all whole numbers keeps them.
- Otherwise its distinct names are numbered 1, 2, 3… in natural order (A1,
  A2, …, A10, B1), and the pin keeps the KiCad name as its pin name so it
  still reads A1.
- Pads sharing a name share a pin (a thermal pad in several pieces), as in
  KiCad.
- An empty name or an unplated hole is number 0.

### Footprints

A `.kicad_pcb` holds each footprint in full, placed. Turning one back into
a footprint the way `.kicad_mod` import does:

- **Placement:** `(at x y angle)` is the placement's offset and rotation.
  KiCad is y-down, eCad y-up, so y flips and the angle changes sign, as in
  the footprint converter.
- **Pad angles are absolute** in a board file (the footprint's angle
  included); take the footprint's angle off to get the pad's own.
- **Bottom-side footprints are stored mirrored** (pads on `B.Cu`, x
  flipped). Mirror them back to their top-side form and set the
  placement's `side` to the bottom; eCad does the mirroring itself.
- **One footprint per distinct shape:** two placements of
  `Resistor_SMD:R_0603` with the same pads share one footprint. One that
  differs (a pad changed on that board only) gets its own, named
  `R_0603~2`.
- Pad shapes eCad lacks (custom, trapezoid, chamfered) come in as their
  bounding rectangle or round rectangle, with a note.

### Board, copper and zones

- **Outline:** from `Edge.Cuts` (lines, arcs, circles, rectangles,
  polygons, and those inside footprints), joined end to end into loops.
  The largest loop is the outline; a loop inside it is a cut-out and
  becomes a keepout for everything. Arcs become short lines (0.05 mm at
  most from the curve). Moved so the outline's lower left corner is at the
  board's origin.
- **Layers:** the copper layers in `(layers …)`: `F.Cu` → Top, `In1.Cu` →
  Inner(1) and so on, `B.Cu` → Bottom. The count must be one of
  `LAYER_COUNTS`.
- **Tracks:** each `segment` becomes a track, each `arc` a track of short
  lines. Joining runs of segments into longer tracks can wait.
- **Vias:** position, diameter and drill; blind and micro vias keep the
  layers they span.
- **Zones:** each copper zone becomes a `Zone` per layer, with its net
  name, outline, priority, clearance (gap) and spoke width. The fill in
  the file is dropped, since eCad pours its own. A rule area (`keepout`)
  becomes a `Keepout` with the same tracks / vias / pours / footprints
  choices.
- **Left out:** silkscreen and other drawing outside footprints, text,
  dimensions, groups. Nothing routing needs.

### Losses

Each `notes` line says what didn't come in exactly and how many: shapes
approximated, arcs flattened, rules skipped. The eval keeps the notes for
each board, so a board with a large loss can be left out or looked at.

### No new saved fields

Everything maps onto fields eCad already saves, so there's no format
revision. If one turns out to be needed (the board's source, say), follow
the saved-field steps in `CLAUDE.md`.

### Tests

Small boards written by hand in `tests/fixtures/kicad/`, each checking
one convention: two parts and a track and via; a part rotated 90° on the
bottom; a BGA-named footprint; an arc outline with a cut-out; a zone and a
rule area; a 4-layer board with a blind via. Each test imports the board
and checks pad positions in eCad's coordinates, the nets, and that the
ratsnest is empty where the fixture is fully routed.

## K2: corpus check

An ignored test over every `boards/*/board.kicad_pcb` in `ECAD_CORPUS`:

1. It imports without an error.
2. **The designer's routing leaves nothing unrouted**: `BoardCopper`'s
   `unrouted()` is empty. The corpus kept only boards routed in full, so a
   connection left open means a pad came in at the wrong place, side,
   angle or net. This is the main check of the importer.
3. Pad and net counts match KiCad's.
4. `unrouted.kicad_pcb` imports with the same parts and pads, and with no
   tracks or vias.

It prints one line per failing board and a total. The target is all
boards, with any left out named and the reason given. Run it in release:
the hard boards have thousands of pads.

## K3: rules

From `board.kicad_pro` (JSON):

- `board.design_settings.rules`: the minimum clearance, track width, via
  size and drill become the board's own fab limits (`Fab::Custom`,
  `fab_limits`).
- `net_settings.classes`: the `Default` class gives the board's
  `track_width` and `clearance`. Each other class becomes a `NetClass`
  based on Signal, with its `track_width` and `clearance` set.
- Nets are given classes from `netclass_assignments` and
  `netclass_patterns` (KiCad 7 and later) or a class's `nets` list
  (KiCad 6).
- Via sizes per class have no place in eCad's classes yet; note them.
- `.kicad_dru` custom rules are skipped, with a note giving how many.

Check: on the 77 boards that pass KiCad's DRC as designed, eCad's design
check on the designer's routing should find no spacing or width problems.
Each problem it does find is a rule that came in wrong, or a difference
between eCad's check and KiCad's worth knowing about before scoring
against it.

## K4: in the app

**File ▸ Import ▸ KiCad Board…** opens the `.kicad_pcb` as a new drawing,
reads `.kicad_pro` beside it if there is one, and shows the notes. The
board's footprints go into `Library/Footprints`, named after the board
(`<board> R_0603.ecadfoot`) so they never overwrite the user's own. Update
`using.md` and `library.md`.

## K5: KiCad 5 boards

PCBench's boards are KiCad 5: `module` for `footprint`, net classes in
the board file itself (`net_class … (add_net …)`), older layer and pad
words. Same importer, older names, with a fixture of each.

## E1–E3: the eval

Designed after K2, in outline:

- **E1 Runner:** a binary that routes every board × engine × setting from
  `unrouted.kicad_pcb`, with a fixed seed, thread count and time budget,
  then runs the design check. One JSON line per run: connections routed of
  all, problems, length against the straight lines, vias, time, peak
  memory, and the import notes. An SVG of each result.
- **Scoring:** problems are a gate, not a weight; then connections routed;
  then length and vias. Totals are a geometric mean of each board against
  its baseline, so one big board doesn't decide. The corpus's tiers
  (clean, ≥ 98% connected, open) and its easy / medium / hard split are
  reported as they are, so eCad can be set against TraceMaker's numbers.
- **E2 Compare:** two runs side by side, board by board, every board that
  got worse in red even when the total got better. A `baseline.json` kept
  in the repo and updated on purpose.
- **E3 Tuning:** routing's settings (costs, rip-up rounds, grid pitch, via
  price) moved into one struct the runner can set; searched on a training
  split; kept only if no worse on a held-out split chosen before any
  tuning.
