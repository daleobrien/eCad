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
| K5 | **KiCad 5 boards** | The corpus has six, and PCBench (a second corpus with other routers' results) is all KiCad 5. |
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
| E1a, E1b, E3c | done (below) | Opus 5.5, high | Debugging against the corpus (leaked orders, slow fills) and judging what the numbers say. |
| E2, E3a, E3b | done (below) | Sonnet 5.5, high | Plain once the design is agreed. |
| E1c EC2 runs | done (below) | Opus 5.5, medium | Mostly sarm's scripts carried over; the care is in never leaving a machine running. |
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

**Done 2026-12-19** (see the progress log). Design settled the same day,
against the importers and board model as they are and a KiCad 10 board
(`version 20260206`) for the file's conventions. What changed from the
first sketch is marked **(changed)**.

A new `kicad/board/` folder next to the footprint, symbol and schematic
importers, on the same S-expression parser:

| File | Holds |
|---|---|
| `board/mod.rs` | `import_board`, `BoardImport`, layers, nets, the notes |
| `board/placed.rs` | placed footprints back to library form, one per shape |
| `board/outline.rs` | `Edge.Cuts` joined into loops: the outline and cut-outs |
| `board/copper.rs` | tracks, arcs, vias, zones, rule areas |
| `board/stand_in.rs` | the stand-in schematic |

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

Files from KiCad 5 to 10 (`kicad_pcb` with `footprint`, or KiCad 5's
`module`, K5).

### Coordinates

Checked on a real board: with the rule below, all but 3 of 198 lone
track ends land on a pad of their own net; with the angle negated, 97
miss.

- KiCad is y-down millimetres, eCad's board y-up millimetres, so
  `(x, y)` → `(x, −y)`, then everything moves so the outline's lower
  left corner is at the board's origin.
- **Angles keep their sign (changed).** KiCad's positive angle turns
  anticlockwise on screen, and so does eCad's once y is flipped; the
  `.kicad_mod` converter already keeps pad and text angles as they are.
  The first sketch had this wrong.
- **One rule for where a footprint's things are on the board:**
  `board = at + R(θ) · local`, `at` and `local` y-flipped, `θ` the
  footprint's `(at x y θ)`, for either side. Footprint `Edge.Cuts`
  drawing uses it. Zones inside a footprint are already in board
  coordinates.
- **Pad and text angles are absolute** in a board file: a pad's own
  angle is its `(at … ψ)` less `θ`.

### Footprints

A `.kicad_pcb` holds each footprint in full, placed. Each becomes a
footprint in library form plus a placement:

- **Top side (`F.Cu`):** the pads, drawing and text as `import_footprint`
  reads them, with `θ` taken off each pad's and text's angle; the
  placement has `offset = at`, `rotation = θ`.
- **Bottom side (`B.Cu`) (changed).** KiCad flips a footprint about its
  own x axis (local y negated, angles negated), not x as the sketch
  said; eCad's bottom placement mirrors x. So the library form is the
  footprint read as usual and then mirrored in y: pad centres, drill
  offsets, drawing and text y negated, pad and text angles negated, and
  `back` swapped on pads, drawing and text (a `B.Cu` pad becomes a front
  one). The placement has `side = Bottom` and `rotation = θ + 180°`,
  which puts every pad back where KiCad has it. A custom pad's bounding
  rectangle comes out right through the mirror too.
- **Pads with no copper layer are dropped (changed).** KiCad's
  library footprints draw paste windows as pads named `""` on `F.Paste`
  alone (exposed pads, 0201 chips); `import_footprint` makes copper of them today. The
  fix goes in the shared pad reader, so `.kicad_mod` import gains it too
  (a user-facing fix for `using.md`).
- **One footprint per distinct shape:** placements of one library name
  share a footprint when their library-form pads match (number, shape,
  centre, size, angle, drill, slot, face; to 1 µm). Text and drawing
  aren't compared: the reference's place differs per placement in
  KiCad and only the first is kept. One that differs gets its own,
  named `R_0603~2`. The name drops the library (`Resistor_SMD:`), as
  `.kicad_mod` import does.
- Pad shapes eCad lacks (custom, trapezoid, chamfered) come in as their
  bounding rectangle or round rectangle, with a note.
- A footprint with no pads at all (a logo) gives no part or placement;
  its `Edge.Cuts` still count.

### Pads and pin numbers

eCad pads and pins are numbered (`i32`), 0 for a mechanical pad, and a
pad finds its net by its number through its part's pin. KiCad pad names
are text: `1`, `A1` on a BGA, `A1_B12` on a USB-C socket, `EP`, or
empty.

- A footprint whose copper pad names are all whole numbers of 1 or more
  keeps them.
- Otherwise its distinct names are numbered 1, 2, 3… in natural order
  (A1, A2, …, A10, B1), and the pin keeps the KiCad name as its pin
  name so it still reads A1. A pad named `0` counts as "otherwise", so
  it doesn't become mechanical.
- Pads sharing a name share a pin (a thermal pad in several pieces), as
  in KiCad; `BoardCopper` already joins same-numbered pads of one
  placement. Pads sharing a name but not a net are noted.
- An empty name or an unplated hole is number 0, with no pin. One that
  KiCad has on a net is noted.

### Nets **(changed)**

- KiCad 6 to 9 number nets: a `(net 3 "/SDA")` table at the top, and
  `(net 3 "/SDA")` on pads (tracks and vias carry the number alone).
  KiCad 10 (a `20260206` file) drops the numbers: `(net "/SDA")` on pads, tracks, vias and
  zones, and no table. Read a pad's net as its last atom when that isn't
  a number, else through the table.
- Track and via nets are not used: eCad works copper's nets out from
  what it touches. They are kept only to count, in K2.
- Names stay as KiCad has them (`/SDA`, `Net-(U1-Pad3)`), so a result
  can be matched against the corpus's own numbers.
- The S-expression reader builds quoted strings a byte at a time as
  Latin-1, so `µ` or `Ω` in a net name or value comes in garbled. It
  should gather bytes and decode UTF-8 once; a small fix in `sexpr.rs`
  with its own test.

### The stand-in schematic

eCad works nets out from the schematic (`Netlist::new`: wires, pins and
net labels), and a board's placements hang off schematic parts. A board
file has no schematic, so the import makes one:

- Each footprint with pads becomes a part: `pin_table::symbol`'s box
  (pins down both sides, already used for parts from pin tables), one
  pin per distinct non-zero pad number. Pin names are the KiCad pad name
  for renumbered footprints, else the pad's `pinfunction`; pin types come
  from `pintype` through the symbol importer's `pin_type` (a `+no_connect`
  suffix marks the pin no-connect).
- **Fields:** Reference split into prefix and number (`R12` → `R`, 12;
  one that doesn't end in digits keeps it all as the prefix, unnumbered),
  Value, Footprint (the footprint's map name), Datasheet and Description;
  any other property becomes a field. KiCad 6's `fp_text reference` and
  KiCad 7+'s `property "Reference"` both count.
- A footprint with only unnumbered pads (a mounting hole) still gets a
  part, with no pins, so its placement has one.
- Each pin on a net gets a short wire and a plain net label naming it,
  with `pin_net::connect_pin` (`NetStyle::Label` for every net: the look
  doesn't matter and labels join by name whatever their look).
- No label for a pad alone on its net. (A KiCad `unconnected-(…)` net
  on two pins gets its labels: K2 found one.)
- Same-named labels join across pages, so the parts are spread over
  pages of about 50 parts each, in reference order. That keeps each page
  readable and keeps `Netlist::new`, which compares every pin with every
  other on a page, quick on boards with thousands of pads.
- Parts are laid out in rows on the grid, each kept a stub and a label
  clear of the next, so no pin, stub end or label lands on another's
  point and joins a net by accident. The sheet grows to fit the largest
  page.

### The board page

- The board goes on its own page, first, named after the board; the parts
  pages follow (`Parts 1`, `Parts 2`…).
- `scale` is 2 when the board fits the sheet at that, else the largest
  of 1, ½, ¼ that does; `origin` centres it on the sheet.
- `auto_place` is off. The board, not a schematic, says where parts go,
  and with it on the app would drop the pin-less parts' placements
  (mounting holes) on first look. K4 can revisit.
- `thickness` from `(general (thickness …))`. Track width, clearance and
  fab limits stay eCad's defaults until K3.

### Board, copper and zones

- **Outline:** from `Edge.Cuts` (lines, arcs, circles, rectangles,
  polygons, and those inside footprints), joined end to end into loops
  (ends within 0.01 mm). The largest loop by area is the outline; a loop
  inside it is a cut-out and becomes a keepout for everything on every
  layer. Loops outside it and open chains are dropped with a note. Arcs
  and circles become short lines (0.05 mm at most from the curve). With
  no closed loop, the outline is a rectangle round everything, 1 mm out,
  with a note.
- **Layers:** the copper layers in `(layers …)`, by name, not number
  (newer files renumber them: `F.Cu` 0, `B.Cu` 2, `In1.Cu` 4): `F.Cu` →
  Top, `In1.Cu` → Inner(1) and so on, `B.Cu` → Bottom. The count must be
  one of `LAYER_COUNTS`, else an error.
- **Tracks:** each `segment` becomes a track, each `arc` one track of
  short lines. Zero-length ones are dropped. Joining runs of segments
  into longer tracks can wait.
- **Vias:** position, diameter and drill. A via from `F.Cu` to `B.Cu` is
  through (`span: None`); a blind or micro via keeps the layers it spans.
- **Zones:** each copper zone becomes a `Zone` per layer (`layers` may
  list several, or say `*.Cu` or `F&B.Cu`), with its net name, outline,
  `priority`, `connect_pads (clearance)` as `gap`,
  `thermal_bridge_width` as `spoke`, and `island_removal_mode 1` as
  `keep_islands`. The fill in the file isn't part of the drawing, since
  eCad pours its own, but comes back as `BoardImport::fills` to check
  connections against (K2). A zone with no net is dropped; extra `polygon`s (holes) are
  dropped; solid or no pad connection is kept as eCad's own: each with a
  note.
- **Rule areas:** a zone with `(keepout …)` becomes a `Keepout` per
  layer, or one with no layer when it covers every copper layer, with
  the tracks / vias / copperpour / footprints choices; `pads` has no
  match and is noted. One that allows everything, or a placement rule
  area, is dropped.
- **Left out:** silkscreen and other drawing outside footprints, text,
  dimensions, groups, the file's fills, teardrops, via tenting. Nothing
  routing needs.

### Losses

Each `notes` line says what didn't come in exactly and how many: shapes
approximated, arcs flattened, pads without copper dropped, zone holes,
pads on a net with no name, net-tie and jumper footprints (KiCad's
`net_tie_pad_groups`, `jumper_pad_groups`: their pads come in as
separate pins on separate nets, which K2 will see as a short). The eval
keeps the notes for each board, so a board with a large loss can be left
out or looked at.

### For K2 to watch

Found on the KiCad 10 board while building K1 (it now joins up
completely):

- **Check with pours filled** (K2 uses KiCad's fills from the file,
  `BoardImport::fills`, with `BoardCopper::with_fills`): unfilled, a pour joins only its net's pads
  inside it, not the vias and tracks in it, so every connection through a
  plane looks open.
- **Stitching vias reached only by a pour** (no track to a pad) had no
  net in eCad, so the fill kept clear of them as another net's copper
  and never joined them. That left the board's last 4 open. Fixed after
  K1: vias keep their net (`Via::net`, drawing revision 21), read from
  KiCad's file, and a via joins a track that overlaps its ring. The
  board now joins up completely.
- A track running over a pad's centre with no corner on it was taken as
  not joining it; KiCad joins them. Fixed in K1 (`BoardCopper`).

Seen on the corpus (K2): `BoardCopper`'s pair-by-pair joining, with boxes
to skip pairs far apart, checks the largest board in 11 s, so segment
runs needn't be joined first. `PadSite::rotation` is still wrong for a
pad turned other than by a quarter turn on a bottom placement (mirroring
makes it `placement − pad`); its corners are right, and no check uses
the angle.

### No new saved fields

Everything maps onto fields eCad already saves, so there's no format
revision. If one turns out to be needed (the board's source, say),
follow the saved-field steps in `CLAUDE.md`.

### Tests

Small boards written by hand in `tests/fixtures/kicad/`, each checking
one convention: two parts and a track and via; a part turned 90° on the
bottom, with a pad turned 30° on its own; a BGA-named footprint; an arc
outline with a cut-out; a zone and a rule area; a 4-layer board with a
blind via; one in KiCad 10's net-name form. Each test imports the board
and checks pad positions in eCad's coordinates (worked out from
`board = at + R(θ) · local`, not from the importer), the nets, and that
the ratsnest is empty where the fixture is fully routed. Unit tests in
`board/` for the loop joining, the natural-order numbering, the shape
matching and the UTF-8 strings.

## K2: corpus check (done)

`tests/kicad_corpus.rs`, an ignored test over every
`boards/*/board.kicad_pcb` in `ECAD_CORPUS`:

1. It imports without an error.
2. **The designer's routing leaves nothing unrouted**: `BoardCopper`'s
   `unrouted()` is empty, with the pours as KiCad filled them
   (`BoardImport::fills`).
3. Every net KiCad has on two pins or more is on as many pins in eCad,
   and no others (pins, not pads: a custom pad comes in as several).
4. `unrouted.kicad_pcb` imports with the same parts and pads, and with no
   tracks or vias of its own (copper drawn as shapes stays in it).

It prints a failing board as soon as it's checked, then a total.
`ECAD_CORPUS_ONLY` checks the boards whose names hold it and prints each
open connection; `ECAD_CORPUS_SKIP` skips some. In release it takes 15 s.

**Result: 235 of 235 pass** (229 before K5 read the 6 KiCad 5 files,
which were `LEFT_OUT`). It began at 96. What it found, each now fixed:

- KiCad joins copper that overlaps; `BoardCopper` joined only corners on
  copper. Now tracks side by side, a track's edge on a pad, a via's ring
  on a pad and stacked pads join, once both sides are known to be on one
  net; copper of no net joins only where it links two groups of one net.
- Fills: eCad's own differ from KiCad's (thermal spokes where KiCad joins
  solidly, spokes that don't fit), so the check uses the file's. A fill
  joins copper reaching over its edge (a spoke on a pad's side), never
  another net's, and two pours of one net whose fills meet are joined.
- Copper drawn as shapes with a net (`gr_arc` on F.Cu: one board's whole
  LED chain) is copper: tracks, or a pour when filled.
- A track's layer can be `(layers "B.Cu" "B.Mask")` (KiCad 9, bare of mask).
- An SMD pad's `(drill (offset …))` moves its copper (RP2040 Pico pads).
- Pads sharing a name on two nets (a footprint that fits either way
  round), and nameless pads on a net, are a pin per net.
- A custom pad as one box round its shapes shorted an antenna to the
  tracks under it; on a board it is now its anchor plus a pad per shape.

Still open, for later steps:

- eCad's own fill on these boards, against KiCad's: worth an eval of its
  own (the 1,231-pour board took 12 minutes to fill).
- `PadSite::rotation` for a pad turned other than by a quarter turn on a
  bottom placement (see K1); nothing in the check depends on it.

## K3: rules (done)

**Done 2026-12-19** (see the progress log). `BoardImport::add_rules(project,
custom)` in `kicad/board/rules.rs` reads `board.kicad_pro` (JSON) and, if
there is one, `board.kicad_dru`, onto the imported drawing. No saved field:
everything maps onto fields eCad already saves.

### The board's minimums

`board.design_settings.rules` become the board's own fab limits
(`Fab::Custom`, `fab_limits`), to a tenth of a micrometre (KiCad writes 0.2 as
0.19999999999999998):

| eCad | KiCad | If missing |
|---|---|---|
| `track` | `min_track_width` | 0 |
| `gap`, `pad_gap`, `via_gap`, `hole_track` | `min_clearance` (KiCad has one clearance for all copper) | 0 |
| `drill` | `min_through_hole_diameter` | 0.3 |
| `via_diameter` | `min_via_diameter` | 0.5 |
| `ring` | `min_via_annular_width` (older: `min_via_annulus`) | 0.1 |
| `hole_gap` | `min_hole_to_hole` | 0.25 |
| `edge` | `min_copper_edge_clearance` | 0 |

A missing key takes KiCad's default, with a note. `min_hole_clearance`
(from a hole's wall, not its pad) has no place in eCad.

### Classes and nets

- The `Default` class gives the board's `track_width` and `clearance`. eCad
  guesses Power and Ground from a net's name and makes them wider; KiCad
  doesn't, so the import sets the Power and Ground classes' own width
  (`class_rules`) to Default's.
- Each other class becomes a `NetClass` on Signal with its `track_width`
  and `clearance` (a missing one follows Default, as in KiCad 8).
- A net's classes come from `netclass_assignments` (a name or, KiCad 8+, a
  list), then `netclass_patterns` in order (KiCad's wildcards `*` and `?`,
  matched against the whole name; not regular expressions), then a
  class's `nets` list (KiCad 6). In KiCad 8+ (classes have a `priority`)
  a net in several takes each rule from the one with the lowest priority
  that sets it: a class of its own, `"A + B"`. Before that the first wins.
- Notes: nets in several classes, classes named but not defined, patterns
  that match no net (19 boards: regular expressions, mostly), classes
  with a via size (eCad's classes have none yet), how many `.kicad_dru`
  rules were skipped, and footprints with a clearance of their own.
- `BoardImport::relaxed`: the eCad rules whose KiCad check the project's
  `rule_severities` sets to warning or ignore (`clearance` → TooClose,
  `copper_edge_clearance` → NearEdge, `track_width` → NarrowForFab).
  KiCad's DRC as the corpus ran it counts only errors, so the designer's
  routing may break these. E1 should judge a board without them too.

### The check

`tests/kicad_corpus.rs`'s `clean_boards_meet_their_own_rules` (ignored,
under `ECAD_CORPUS`; 2 s in release) takes the 77 boards with `ref_drv` 0
in `manifest.json`, imports each with its rules, and runs Design Check
with KiCad's fills. A board fails on any TooClose, NarrowForFab or NearEdge
not in its `relaxed`.

First run: 63 of 77 failed (TooClose 2,348 on 61 boards, NarrowForNet
4,255 on 34, NearEdge 35 on 5). Now none fail. What it found:

- **eCad's spacing check measured round-cornered and oval pads as their
  square** (most of the first run). Fixed for the check
  (`PadSite::exact_distance_to_segment`): routing keeps the square, a
  little farther off.
- **The pad reader had KiCad's drill offset backwards.** KiCad's pad `at`
  is the hole and `(drill (offset …))` moves the copper; eCad's pad is its
  copper with the hole offset from it. Fixed in the shared reader, so
  `.kicad_mod` import is fixed too.
- **Two vias of one net were held to the via gap** (via to track) between
  their copper. KiCad holds them to `hole_to_hole` between their holes,
  as the fab does; eCad's `hole_gap` wasn't checked anywhere. Now every
  two vias' holes keep the hole gap, and different nets' copper the gap
  as before.
- **NarrowForNet** (a warning): KiCad's class width is the width it routes
  new tracks at, not a least width it checks, so designers neck down
  freely. Allowed in the check (`ALLOWED`); E1 shouldn't count it.
- **Custom rules** (`.kicad_dru`, 11 clean boards): they set clearances
  and widths eCad skips (5 mil between tracks, say), so those boards are
  reported apart and not failed.
- **Severities:** two boards set clearance or edge clearance to ignore or
  warning (`relaxed`, above).
- **Known differences** (`DIFFERENCES`, 6 boards, each reported with why):
  a footprint's own clearance, which KiCad puts before its net's (3
  boards); a custom pad as boxes round its shapes; a bare hole with no
  copper, held by KiCad to the hole clearance; vias on no net, which
  KiCad takes as one net and doesn't space.

### Left for later

- A pad's or footprint's own clearance (KiCad's local clearance): a saved
  field and a rule in the spacing check (either side's own clearance
  wins over the nets'). Three clean boards need it.
- `.kicad_dru` custom rules, at least the plain ones (a clearance or width
  for a layer, or between two kinds of item).
- Via sizes per class, and diff-pair width and gap per class.
- Regular-expression net class patterns.

## K4: in the app (done)

**Done 2026-12-19.** **File ▸ Import ▸ KiCad Board…** opens the `.kicad_pcb` as a new drawing,
reads `.kicad_pro` (and `.kicad_dru`) beside it if there is one (`BoardImport::add_rules`), and reports the notes. The
board's footprints go into `Library/Footprints`, named after the board
(`<board> R_0603.ecadfoot`) so they never overwrite the user's own. Update
`using.md` and `library.md`.

## K5: KiCad 5 boards (done)

**Done 2026-12-19.** `import_board` reads KiCad 5 files (`module` for
`footprint`) with the same parser. What differed:

- `module` is a footprint (`kicad::board::footprints`, `is_footprint`,
  also in the outline and a footprint's own zones). Pad, text, layer and
  arc words were already read (`.kicad_mod` import has the older names);
  `gr_arc` as centre, start and angle was too.
- A zone's `filled_polygon` has no `layer` of its own: it is the zone's.
- The net classes and minimums are in the board file, not a project:
  `(net_class Name "" (clearance …) (trace_width …) (via_dia …) (add_net …))`
  and `(setup (trace_min …) (via_min_size …) (via_min_drill …))`. A board
  from before KiCad 6 (file version before 20211014, or with a `module`)
  has them read as the project file's JSON would hold them
  (`rules::from_file`, then the same `apply`), so a class, its width and
  gap, and each net's class come in as in K3. KiCad 5 has no board-wide
  clearance: the least any class asks is the gap. A class's via size is
  noted only when it differs from Default's (every class has one).
  `add_rules` with a project file beside it still applies after.
- No saved field.

The corpus's six KiCad 5 files pass K2's check; `LEFT_OUT` is empty. The
fixture is `fixtures/kicad/kicad5.kicad_pcb`. PCBench itself wasn't
cloned: its boards are the same files, so run it with `ECAD_CORPUS` if
its layout (a `boards/*/board.kicad_pcb` per board) is matched.

## E1–E3: the eval

Designed 2026-12-19, after K1–K5, against the corpus as eCad imports it
and the routing code as it is. What changed from the first outline is
marked **(changed)**.

### What shapes it

- **No randomness, but maybe no determinism (changed).** Nothing in
  `ecad-core` takes a seed, so the outline's "fixed seed" has nothing to
  fix. But the import makes fresh `Uuid`s (v4) for every part, placement
  and track, and each `HashMap` is seeded afresh, so an order leaking from
  either into routing gives a different result each run. E1 checks for it
  (Determinism, below) before E2 trusts a difference.
- **Routing is one thread, bar the topological map,** which builds each
  layer on its own (`topo/mod.rs`, `thread::scope`). So the runner runs
  boards side by side, and records CPU time as well as wall time.
- **Pours.** `unrouted.kicad_pcb` keeps its zones but not their fills.
  The app counts connections with its own fill (`derived.rs`,
  `BoardCopper::with_fills`) and Route routes those, so the eval does the
  same: eCad's fill (`pour::fill_board`) before routing, to find what's
  wanted, and again after, to judge (the corpus refills before DRC too).
  KiCad's fills in `board.kicad_pcb` can't be used: they are poured round
  the designer's tracks. eCad's fill took 12 minutes on one board (1,231
  pours): see Budget.
- **Route is `candidates_every`** with both engines
  (`candidates_card.rs`), stopped through its `each` callback with the
  ways done so far kept. That callback is where a budget goes.
- **No board picture to reuse:** `svg.rs` and `plot.rs` draw schematic
  pages. The eval draws its own.
- **The corpus brings splits, groups and a baseline:** `splits.json`
  (easy / medium / hard), `groups.json` (size, stackup, technology, the
  `difficulty-*` tiers, `clean-reference`), and
  `baselines/tracemaker-30s.json` (per board: `connections`, `open`,
  `drv`, `clean`, `seconds`). Its `connections` is KiCad's count of
  unconnected items on the unrouted board, not eCad's, so the two are
  shown side by side, never mixed.

### A crate of its own: `crates/ecad-eval` **(changed)**

A new workspace member, binary `ecad-eval`, on `ecad-core`, `serde`,
`serde_json`, `anyhow` and `libc` (for `getrusage`; `ecad-core` stays as
it is). `make check` builds, lints and tests it like the others; only a
corpus run needs `ECAD_CORPUS`.

| File | Holds |
|---|---|
| `main.rs` | the commands: `run`, `one`, `compare`, `baseline`, `split`, `tune` |
| `board.rs` | a board made ready: import, rules, fill, what's wanted, the problems it starts with |
| `routers.rs` | the routers by name, each one call into `ecad-core` |
| `judge.rs` | the routed board laid, refilled, checked and measured |
| `result.rs` | a result line and a run's header, read and written |
| `score.rs` | a board's verdict, the totals, the geometric means |
| `compare.rs` | E2 |
| `picture.rs` | the SVG |
| `tune.rs` | E3's search |

### E1: the runner

```
ecad-eval run --name <name> [--routers r,…] [--boards part,…]
              [--split train|held-out|quick|all] [--steps N | --seconds S]
              [--jobs N] [--threads N] [--settings file.json]
              [--extra drawing.ecad] [--repeat 2] [--resume]
              [--pictures failed|all]
```

writes `evals/<name>/` at the repo's root (git-ignored, so never
committed: the pictures are the boards' own geometry, under their own
licences; `ECAD_EVAL_DIR` moves it). **Changed 2026-12-20** from
`target/eval/`, which a `~/.cargo/config.toml` `target-dir` takes out of
the repo:

- `run.json`: eCad's commit and whether the tree was dirty, the corpus's
  commit, routers, budget, jobs, threads, settings and their hash, the machine
  (model, cores), when it started.
- `results.jsonl`: one line per board × router, written as each ends, so
  a run stopped part way keeps what it did and `--resume` carries on.
- `notes/<board>.txt`: the import and rule notes, once per board.
- `svg/<board>.<router>.svg`.

**One process per board × router (changed from "a binary").** The parent
runs `ecad-eval one --board <id> --router <r> …` as children, `--jobs` at
once (default half the cores, so the map's layer threads have room), each
with `ECAD_THREADS` set to `--threads` (default the cores over the jobs,
at least 1: **added 2026-12-20**, after PathFinder's searches went on
every core and 64 children on 96 cores each spawned 96 threads, peak
memory up 2–5× on big boards; `compare` leaves times out between runs
with different thread counts, and runs before it have `threads: 0`). A
child prints its line and exits. That gives each result its own peak
memory (`getrusage(RUSAGE_SELF).ru_maxrss`: bytes on macOS, KiB on
Linux) and CPU time, a hard limit (the parent kills a child past it and
writes its line, `status: "killed"`), and survives a stack overflow or
abort (`"crashed"`). A panic is caught in the child: `"panicked"`, with
its message.

#### A board made ready (`board.rs`)

1. `import_board` on `unrouted.kicad_pcb`, then `add_rules` with
   `board.kicad_pro` and `board.kicad_dru`. An error is
   `"import_failed"`.
2. Fill the pours with eCad's fill, timed (`fill_s`).
3. What's wanted: every connection in `Connections::new` of the filled
   copper, as Route with nothing selected (`wanted_connections`).
4. The problems it starts with: `checks::run` with the fill, kept by key.
   The routed board is judged only on keys not among these, so the
   designer's own problems (overlapping courtyards, K3's `DIFFERENCES`)
   aren't the router's.

Each child makes its board ready again: it takes seconds, and children
that share nothing are simpler. If the fill turns out to dominate, cache
it per board under `evals/cache/`, keyed by eCad's commit; not
before it's measured.

#### The routers (`routers.rs`)

A router is a name and one call. It gives the suggestions to lay and,
where it tries several ways, each `Candidate`'s name and figures.

| Name | Calls | Why |
|---|---|---|
| `route` | `candidates_every` with `[&TOPOLOGICAL, &MAZE]`, push `None`; the best by `best_first` | the Route button, exactly |
| `suggest-topo` | `suggest_steered`, topological engine | one way, the cheapest: the default engine alone |
| `suggest-maze` | `suggest_steered`, Maze | the grid engine alone |
| `pathfinder` | `suggest_negotiated` | negotiated congestion alone |

No push: an unrouted board has nothing laid to push. A new engine or way
is a new line here.

#### Budget **(changed)**

A time limit makes a result depend on the machine and on what else is
running, so there are two:

- **Steps (`--steps`, the default):** how many times the router asks its
  callback whether to go on (about one connection routed, once). Stopping
  after N is the same anywhere, so two runs differ only where the code
  does. The default is set from E1a's first runs: enough that most
  medium boards finish.
- **Seconds (`--seconds`):** wall time, for setting eCad against
  TraceMaker's 30 s. Never used to keep or drop a change.

A router stopped by its budget keeps what it found (`stopped: true`).
The fills aren't in the budget (TraceMaker's seconds leave out KiCad's
refill too) but are recorded. The parent kills a child at its budget plus
5 minutes; a board killed while filling (`stage: "fill"`) is listed as one
to measure eCad's fill on (K2's open item).

#### Judging (`judge.rs`)

1. **Lay** every routed suggestion on a copy of the drawing as Lay route
   does (`accept_all_suggestions`; the code session finds the core calls
   it makes, `suggest::put` and `Pours::put`, and makes the same).
2. **Refill**, timed (`refill_s`).
3. **Open:** `Connections` on the refilled copper; `routed = wanted −
   open`. A connection a pour now makes is routed, as in KiCad's DRC.
4. **Problems:** `checks::run` with the new fill, new keys only, counted
   by rule. The **gate** is the board rules that a fab or KiCad's DRC
   would fail: TooClose, NarrowForFab, NearEdge, the hole gap, via and
   keepout problems (the code session lists the `Rule`s in one `GATE`,
   each with why). Not in it: NarrowForNet (K3: a class width is what
   KiCad routes at, not a least), Unrouted (that is `open`), the stand-in
   schematic's rules, and the rules in the board's `relaxed`, which are
   counted apart (`relaxed_problems`) so a board can be judged with them
   too.
5. **Measures** of what was laid: track length, straight-line length of
   the connections routed, vias, bends and sharp ones, worst detour (as
   Candidates score them, `figures_of`), and a hash of the copper (each
   track's points and each via to 1 µm, sorted, as `same_copper`
   compares).

#### A result line

```json
{"board":"0rax__esphome-xiao-base__pcb","router":"route","status":"ok",
 "stopped":false,"wanted":28,"open":0,"kicad_connections":28,
 "gate":0,"gate_by_rule":{},"relaxed_problems":0,"other":{"NarrowForNet":3},
 "length_mm":312.4,"direct_mm":281.0,"vias":6,"bends":41,"sharp":0,
 "worst_detour":1.9,"steps":3121,"route_s":4.2,"cpu_s":5.0,"fill_s":0.4,
 "refill_s":0.5,"peak_mb":180,"copper":"9f3c…","notes":4,"rule_notes":1,
 "custom_rules":true,
 "ways":[{"name":"Topological · Shortest first","routed":28,"clashes":0}]}
```

`kicad_connections` is the corpus's count (from the TraceMaker file), for
the side by side.

#### Pictures (`picture.rs`)

One SVG per result, y flipped as `svg.rs` does: outline and cut-outs,
pads, tracks coloured by layer (inner ones faint), vias, the fill faint,
each open connection as a red straight line, each gate problem as a red
ring. Plain SVG text, no new crate. By default only results that aren't
clean are drawn (`--pictures all` for every one).

#### Determinism

`--repeat 2` routes every board × router twice, in separate processes,
and lists each whose copper hash differs. E1 is done when a full corpus
run repeats to the same hashes. Each difference is a leaked order (a
`HashMap` walked, a sort by `Uuid`), fixed in `ecad-core` with a test.
Until then E2 can't tell a change from noise.

#### Extra boards

`--extra <drawing.ecad>` adds an eCad drawing (footprints from
`Library/`) as a board, routed with its laid copper taken away. 36Keys is
measured with the rest, so the routing plan's numbers carry on.

### Scoring (`score.rs`)

**A board's verdict** for one router, first that applies:

1. Not `ok` (crashed, killed, import failed): **failed**.
2. `gate > 0`: **breaks rules**, however much it routed (problems are a
   gate, not a weight).
3. `open == 0`: **clean**; else **open**, with `routed / wanted`.

The corpus's tiers (clean, ≥ 98% connected, open) are shown too, worked
out the same way.

**Quality**, on a board left clean: `q = length_mm + VIA_MM × vias`
(`suggest::cost::VIA_MM`, so a via weighs what it does in Candidates),
and `detour = length_mm / direct_mm`.

**A run's totals, per router:**

- boards clean, breaking rules, open, failed; connections routed of all
  (Σ routed / Σ wanted), the number to set beside TraceMaker's 94.5%;
- the same per split and group (`splits.json`, `groups.json`), a row
  each;
- time: median, 90th percentile and total of `route_s` and `cpu_s`; the
  largest `peak_mb`;
- for a `--seconds 30` run only, against TraceMaker: boards clean in
  both, in eCad only, in TraceMaker only; each one's share routed on
  KiCad's count.

**Against a baseline** (another run or `baseline.json`), per router, on
the boards in both:

- **open ratio:** the geometric mean of `(open_new + 1) / (open_base +
  1)`. The +1 keeps 0 → 1 open finite, and a big board with 80 open can't
  drown a small one going from 0 to 2.
- **quality ratio:** the geometric mean of `q_new / q_base`, on boards
  clean in both.
- **time ratio:** the geometric mean of `cpu_s` ratios, on boards taking
  1 s or more in either.

Better means, in this order: **(changed 2026-12-20)** fewer boards
failed (a board killed before that now finishes is better, even
breaking rules); fewer boards breaking rules; more clean; a
lower open ratio; a lower quality ratio. Time is a limit, not a score: a
time ratio over 1.25 is said at the top whatever else changed.

### E2: compare

**Done 2026-12-20** (see the progress log). Test 3's `core` run is at
b96e958, before the routing speedups (67a0caf), so `baseline.json` is
from `core2`, the same boards and budget at 8792d4e: the same copper on
all 195 lines finished in both, CPU 0.29× to 0.49× by router, and 8 of
test 3's 13 kills now finish (the medium `Mitayi-Pico-RP2040-r0.4` for
every router). PathFinder's peak memory went from 852 to 4,066
MiB (`Z280-SBC`) with a thread per core; capped to cores ÷ jobs
(`--threads`), the `core3` run at 0c84482 has the same copper and
868 MiB, and `baseline.json` is now from `core3`. The per-split and per-group totals
are the corpus's splits and its two stackups (`--corpus` or
`ECAD_CORPUS`); the other groups are left for later.

`ecad-eval compare <base> <new> [--router r] [--md file] [--fail-on-worse]`,
each a run folder or `baseline.json`.

- **First,** each router's totals, base → new, the three ratios, and a
  one-line verdict ("better: 3 more clean, open ratio 0.91").
- **Then every board that got worse, in red,** whatever the totals did: a
  verdict that dropped, more open, new gate problems, a quality ratio over
  1.02, or CPU time over 1.5× and 2 s more. Each with both lines' numbers
  and its picture.
- **Then the boards that got better,** in green. Boards the same are
  counted, not listed.
- Boards in one run only are listed apart. Different budgets or settings
  refuse (`--anyway` to go on); different machines or job counts hide
  the time columns, with a line saying why.
- `--md` writes it as Markdown for the progress log; `--fail-on-worse`
  exits 1 when any board's verdict dropped.

**`baseline.json`**, in `crates/ecad-eval/`: per board × router the
verdict, wanted, open, gate, length, vias, `cpu_s`, steps and copper
hash, plus the run's header. No geometry, so nothing of the boards'
own is in the repo (their names are the corpus manifest's, CC0). Written
by `ecad-eval baseline <run>`, from a `core` run (52 boards, E1c's test
3; **changed 2026-12-20** from all 235) with the default budget in steps
(so it compares on any machine), and committed on purpose with the
routing change it measures.

**How a routing change is measured from now on** (for the Measure
sections in `routing_algorithms_plan.md`, in place of throwaway 36Keys
tests):

1. While working: `run --split quick`, then `compare` with
   `crates/ecad-eval/baseline.json`.
2. Before keeping: the same on `--split core` (the boards
   `baseline.json` has); every worse board looked at in its picture, and
   fixed or explained in the progress log. A change that reaches far
   (an engine's search, a cost every route pays) also gets a `train` run
   on EC2, compared with a `train` run of the commit before it.
3. Kept: `ecad-eval baseline` on the `core` run, committed with the
   change.

**Two runs side by side, one per region (changed 2026-12-20).** Where a
comparison wants two fresh runs (the commit before and after, a `train`
check, E3c's values), each goes to its own region at once: Melbourne
and Sydney each have a 128-vCPU spot quota, so a `c8g.24xlarge` (96)
in each, 64 jobs each, with the same `TYPE` so `compare` keeps its time
columns. Each is a whole run on one box, so nothing is split or merged,
and the pair takes as long as one. `eval_ec2.sh` keeps each run's state
in its own temporary folder, so two can go from one laptop in two
terminals (`--region ap-southeast-4` and `--region ap-southeast-2`,
different `NAME`s). `make eval-ec2` has no `REGION=` yet: the first
session to run a pair adds it (passed as `--region`), or calls the
script itself. The script uploads the working tree, so the
before-run goes from a `git worktree` of the earlier commit. The first
time, check that one run's start-up sweep doesn't touch the other's
security group, and that both are gone after.

### E3: tuning

#### E3a: the settings in one struct

**Done 2026-12-20** (see the progress log). As planned, with these
choices made in the building: the plan's 31 constants plus `MAZE_MARGIN`
(`maze.margin`) and Tree search's reach (`best.mcts_reach`, 3 mm, which
was `RIP_REACH` itself, now a knob of its own). What stayed a constant,
and why, is the `//!` of `ecad-core/src/tuning.rs`; the pour joins'
choices (`suggest::pour_link`) are named there as next to move.
`run.json`'s `settings` is what the file changes from the default, as
compact JSON (`Tuning::changes`), so two files saying the same compare
as the same. A field name the struct doesn't know is an error. **The
check** was a laptop run, not EC2: 24 `core` boards × 4 routers before
and after, all 96 lines the same in copper, every way's copper, open,
gate, steps and vias. It found two `route` lines on the laptop
(`tGB-prog`, `Schematics_d1e5bd`) that differ from `core3` on EC2 before
E3a as well, the same at 1, 2 or 6 threads: Graviton and the M3 Pro now
break a tie between two ways differently (`Schematics_d1e5bd`'s two are
the same length, 0 vias). E1c's laptop-against-EC2 match predates the
speedups. A steps budget still compares across machines, but not every
hash does.

`ecad-core/src/tuning.rs`: `Tuning`, a field per price or limit routing
chooses, grouped by where it is used. Facts of geometry (`STEPS`) and
words (`NO_WAY`) stay constants.

| Group | Today's constants (a start) |
|---|---|
| `maze` | `MAZE_PITCH`, `BEND_COST`, `AGAINST`, `MAZE_SEARCH_LIMIT`, `MAZE_CELLS` |
| `negotiate` | `NEGOTIATE_ROUNDS`, `NEGOTIATE_STALL`, `NEGOTIATE_WIDEN`, `PRESENT_FIRST`, `PRESENT_GROWTH`, `PRESENT_MOST`, `HISTORY_STEP` |
| `topo` | `VIA_COST`, `SEARCH_LIMIT`, `STEER_SAMPLE` |
| `rip_up` | `RIP_REACH`, `RIP_AT_ONCE`, `RIP_RETRIES`, `RIP_MOST` |
| `cost` | `VIA_MM`, `BEND_MM`, `SHARP_MM`, `DETOUR`, `MARGIN`, `MARGIN_CAP`, `PUSH_MM` |
| `best` | `PATHFINDER_MOST`, `MCTS_MOST_ROUTINGS`, `MCTS_C`, `MCTS_STUCK` |
| `push` | `PUSH_TOLL` |

The code session goes through every `const` in `engine/`, `suggest/`,
`topo/`, `route/`, `laid/`, `shove/` and `band/` (about 90) and says in
the struct's doc which stayed constants and why.

- `Tuning::default()` is today's values exactly; a test says so, field
  by field.
- `serde` with every field optional, so a settings file names only what
  it changes. Never in a drawing: no format revision.
- **How code reaches it:** `tuning::current()`, a `&'static Tuning` from
  a process-wide `OnceLock`, `Default` when unset. Only `ecad-eval` sets
  it, once, at start, from `--settings` (one process per result makes
  that safe). The other way, a `&Tuning` on `Setup` and passed to every
  free function that reads one, changes dozens of signatures in nine
  folders for values the app never changes. If the app ever lets a person
  set one (a via's price, say), that field moves onto `Setup` then.
- **Its check:** a `core` run before and after gives the same copper hash
  on every board. E3a changes no behaviour.

#### E3b: splits (done 2026-12-20)

`crates/ecad-eval/splits.json`, made once by `ecad-eval split` and
committed before any tuning. Changing it later takes a progress-log entry
saying why.

- **held-out:** a quarter (59 boards: each stratum's count over four,
  to the nearest, a half down), within each of six strata
  (easy / medium / hard × two / four layers), the ids with the lowest
  FNV-1a hashes, so it can be remade and checked.
- **train:** the rest (about 176), and any `--extra` board.
- **quick:** 27 of train, 5 per stratum the same way (easy four-layer
  has only two), for runs while
  working.
- **core (changed 2026-12-20):** 52 of train, the next 10 per stratum
  after held-out (both of easy four-layer), so `quick` is inside it.
  E1c's test 3 made it first, as `crates/ecad-eval/core.txt`; `split`
  must give the same ids (a test says so), and then `core.txt` goes.
  It is the baseline's split: `baseline.json` is a `core` run.

**Built 2026-12-20** (`split.rs`): `ecad-eval split` deals the corpus at
1e999b4 into held-out 59, train 176, quick 27 and core 52, and wrote
`crates/ecad-eval/splits.json` (pretty JSON, an id a line, the corpus
commit for reference). `split --check` deals again and fails if the
lists differ. The binary carries the committed file, so `run --split
held-out|train|quick|core|all` needs no path; `--boards` then picks
within it. Its `core` is `core.txt`'s 52 ids exactly, so `core.txt` is
gone: a test checks `core` against `baseline.json`'s boards, which
needs no corpus, and with `ECAD_CORPUS` set it deals the corpus again
and checks every list. The six strata come from the corpus's
`splits.json` and `groups.json`, and `split` refuses a board in none or
two. `eval_ec2.sh` sizes the box from `--split`'s count. The baseline
run is now `ARGS="--split core --jobs 64 --pictures failed"`.

#### E3c: the search

`ecad-eval tune --router r --knob group.field=v1,v2,… [--knob …] [--grid] [--split quick|train]`

- One knob at a time by default, each value against `Default` with the
  rest left; `--grid` for two that work together
  (`negotiate.present_first × present_growth`). Each value is a `run`
  with its settings, compared with the default's run on the same split.
  A table lists the values best first by Scoring's order, time over
  1.25× marked.
- Tune on `quick`; the best two or three values go to a full `train`
  run.
- **Held-out:** the one value kept on train is run once on held-out, and
  kept if held-out is no worse by Scoring's order (no more boards breaking
  rules, no fewer clean, open and quality ratios at most 1.0) with a time
  ratio under 1.25. Every look at held-out goes in
  `crates/ecad-eval/tuning.md` (knob, value, train and held-out numbers,
  kept or not), so it can't be worn out unseen; after ten looks, ask
  whether to draw a fresh one (PCBench's boards, say).
- Kept: the value becomes `Tuning::default()`'s, the baseline is run and
  committed again, and the progress log has the numbers.

**Built 2026-12-20** (`tune.rs`): `ecad-eval tune --name <n> --router r
--knob group.field=v1,v2,… [--knob …] [--grid] [--split quick|train|held-out]
[--train <n>]`, with `run`'s `--steps`, `--jobs`, `--threads`, `--limit`,
`--boards` and `--corpus` passed on. Each trial (the default, then each
value alone, or each mix with `--grid`) is a run under
`evals/<n>/<label>` (`default`, `topo.via_cost=1.5`, mixes joined by
`+`) with its settings file in `evals/<n>/settings/`; the runs resume,
so a stopped tune carries on (a fresh `--name` after changing code). A
knob is checked against `Tuning` before anything runs: a typo or a
fraction for a count refuses. The table, in `evals/<n>/tune.md`, ranks
the trials, the default among them, by fewer failed, fewer breaking
rules, more clean, then the open and quality ratios, each against the
default on the boards in both; a time ratio over 1.25 is in bold. On
`held-out` it takes one value only and appends a look to
`crates/ecad-eval/tuning.md`, numbered, with the test passed or failed
(no more failed or breaking rules, no fewer clean, open and quality
ratios at most 1, time under 1.25; failed is added to the plan's list,
as Scoring puts it first) and, with `--train <n>`, the value's numbers
from that tune's train runs; "kept" is filled in by hand. After ten
looks it says to ask about a fresh held-out. A value that changes the
default changes every router that reads the knob, so before keeping it
the train run is made for each of them (`topo` is read by
`suggest-topo` and Route's Candidates).

**First search, done 2026-12-20:** `pathfinder`'s present price, on
the laptop (M3 Pro, 6 jobs × 2 threads, 5,000 steps). On `quick`,
`negotiate.present_first` 0.25, 1.0, 2.0 and `present_growth` 1.25,
2.0, 3.0 one at a time against the default (0.5, 1.5): every value
moved a board or two between clean, breaking rules and open, none with
an open ratio under 1; higher prices were 10–17% faster for the same
result. The top two went to `train` (176): 0.25 had 5 fewer breaking
rules, 6 more open and 1 fewer clean (open ratio 0.975, time 1.067),
1.0 had 6 more breaking rules. 0.25 failed held-out (look 2 in
`tuning.md`: clean 12 → 10, breaking rules 28 → 29, open ratio 1.060)
and was dropped. What it says: PathFinder's present price trades a
board breaking rules for one left open, and doesn't make more boards
clean; its 27 of 52 `core` boards breaking rules (mostly `TooClose`)
want a change to how it routes, not to this price. Each `quick` trial
took about 25 minutes, set by `sizif128` running to its 1,500 s limit.

**Second search, done 2026-12-20:** `suggest-topo`'s via price, on the
laptop (6 jobs, 5,000 steps), at the same time as the first search, so
its time ratios are rough. On `quick`, `topo.via_cost` 1.0, 1.5, 2.0,
4.5 and 6.0 against 3.0: cheaper vias did better (1.5: 2 fewer breaking
rules, open ratio 0.874), dearer worse. On `train` 1.0, 1.5 and 2.0:
2.0 best (breaking rules 26 → 24, clean 20 → 23, open ratio 0.946),
1.5 two more breaking rules. 2.0 failed held-out (look 1: clean 9 → 8,
breaking rules 10 → 12, one board failed), and was dropped. The failed
board, and one for Route on `train` with 2.0, is spade panicking
("Failed to locate position") while the map is built: a bug to find,
whatever the price. What it says: like PathFinder's price, the via's
moves a board or two each way, train and held-out disagree, and
`quick` is too small to pick a value.

Not in E3: black-box search over many knobs at once (Bayesian,
evolutionary). A train run is hours, and one knob at a time keeps each
change explainable. Revisit once it's known which knobs matter.

### What a run costs

To check in E1: 235 boards × 4 routers, most done in seconds, the big
ones at their budget, `route` the most. At 30 s, about 4 hours of CPU
at worst, half an hour at 8 jobs. `quick` should take minutes; that's
what it's for. **(changed 2026-12-20)** At 5,000 steps it is much more (E1b: days
on the laptop), so the baseline is `core`, 52 boards: on one
`c8g.24xlarge` at 64 jobs, at most about 100 minutes (no child past 25)
and a dollar or two. A comparison's two runs go one per region at once,
so it takes as long as one. The whole corpus only when a change wants
confirming.

### Steps

| Step | What | Done when |
|---|---|---|
| E1a (done) | the crate, `one` and `run` one board at a time, routers, judging, result lines | one corpus board end to end; the smoke test passes |
| E1b (done) | children side by side, both budgets, kill, memory, pictures, `--resume`, `--repeat`, `--extra` | repeats to the same hashes (leaks fixed); **(changed)** the full run moved to E2 |
| E2 (done 2026-12-20) | `score.rs`, `compare`, `baseline`; `baseline.json` from the `core3` run at 0c84482, committed | a run against itself is all "same"; a worse setting shows its boards |
| E3a (done 2026-12-20) | `Tuning`, the constants moved | a `core` run with the same hashes (on the laptop: 24 `core` boards, see E3a) |
| E3b (done 2026-12-20) | `split`, `splits.json` | committed before any `tune` |
| E3c (done 2026-12-20) | `tune`, `tuning.md` | one knob searched, and kept or dropped on the numbers: `negotiate.present_first` for `pathfinder` and `topo.via_cost` for `suggest-topo`, both dropped |

### E1a: what was built (done)

Done 2026-12-19. `crates/ecad-eval/src/`: `main.rs` (`one`, `run`),
`board.rs` (`Ready::from_corpus`, `Ready::from_text`), `routers.rs`
(`Router`, `route`, the steps budget), `judge.rs` (`judge`, `GATE`,
`copper_hash`), `result.rs` (`ResultLine`, `RunHeader`), and `tests.rs`
(the smoke test). Run one board at a time in one process; everything the
Steps table gives E1b is still E1b. What differs from the design above:

- **The default budget is 5,000 steps (changed: a number now).** First
  runs, with no limit, on nine medium boards of 28 to 135 connections:
  `route` asks to go on about 18–21 times per connection wanted (every
  way, its rip-up twin, Bus, PathFinder and Tree search), `pathfinder`
  about 4, `suggest-topo` and `suggest-maze` once. The largest medium
  board has 144 connections on KiCad's count (eCad's `wanted` is never
  more), so `route` needs about 3,000 there: 5,000 lets every medium
  board finish with room, and stops `route` part way on hard boards above
  about 240 connections (the median hard board has 266). At their rates
  the other three should finish every corpus board inside it (the most
  is 499 connections, about 2,000 steps for `pathfinder`); not yet
  measured on hard boards. `--steps` sets another.
- **`libc` came in E1a (changed),** for CPU time: `getrusage(RUSAGE_SELF)`
  before and after routing (user and system, every thread), as a
  difference, since one process runs many results. `peak_mb` is `null`
  until E1b's children.
- **A board is made ready once per board, not per router (changed),**
  since `run` is in process; E1b's children make it again each.
- **Laying is `suggest::put` (changed):** what Lay route does
  (`accept_all_suggestions` → `put_laying` → `put`). `Pours::put` is `put`
  plus forgetting a cached fill, which the judge has no use for.
- **`GATE`** is TooClose (it holds the hole gap too: holes closer than the
  fab's), NarrowForFab, NearEdge, TrackOffBoard, ViaSpan and InKeepout,
  each with why in `judge.rs`. Every other new problem is counted by rule
  in `other`.
- **`figures_of` is public in `ecad-core` (changed),** so the eval
  measures as Candidates score; nothing else in `ecad-core` changed.
- **PathFinder stopped by its budget lays nothing (changed):**
  `suggest_negotiated` returns `None` when stopped, so `stopped: true`
  comes with everything open, unlike the others, which keep what they
  laid.
- **Status** is `ok`, `import_failed` or `panicked` (a panic is caught in
  process, with its message in `error`); `killed` and `crashed` are E1b.
- **The output folder** is cargo's target folder (`CARGO_TARGET_DIR`,
  else the one the binary was built in), `eval/<name>/`: `target/` only
  when that's where cargo builds. With `ECAD_EVAL_SHOW` set, each gate
  problem is printed with its place.
- **The smoke test** is a unit test of the binary (`src/tests.rs`), not a
  library's: no `lib.rs` was needed.

What the first runs showed (for E1b and after):

- **eCad's fill is fast on these boards:** 0.003–0.1 s each way. The slow
  one (12 minutes, 1,231 pours) wasn't among them.
- **`route` is slow on some small boards:** `beekeeb__piantor__keyboard_pcb`,
  28 connections, took 92 s (the same board's other copy 27 s).
- **Routers lay tracks off the board** where the outline is concave:
  `0rax__esphome-xiao-base__pcb`'s outline has a deep notch for its
  module, and every router crosses it (`TrackOffBoard`, `NearEdge` in the
  gate).
- **Pour joins come apart when the board is refilled:** on
  `siderakb__pmw3610-pcb__pmw3610_pcb`, `suggest-maze` routes 33 of 35
  suggestions, but 8 connections are open once the routed board is
  refilled: 8 with islands kept too, and only the 2 not routed when the
  pours are taken as joining their net's pads. Tracks laid later cut the pour links earlier connections
  counted on. A way's own `routed` is therefore not the judged count: the
  result line's `ways` shows both.
- **eCad wants fewer connections than KiCad counts** (16 against 28 on
  the XIAO board): eCad's fill joins pads before routing that KiCad's
  unfilled count doesn't. The two are side by side in each line.
- The smoke test's copper hashes match twice in one process; whether they
  match across processes (fresh `Uuid`s and `HashMap` seeds) is E1b's
  `--repeat`.

### E1b: what was built (done)

Done 2026-12-20. New in `crates/ecad-eval/src/`: `pool.rs` (the
children), `picture.rs` (the SVGs); `main.rs`, `result.rs`, `routers.rs`,
`board.rs` and `judge.rs` grew. What differs from the design above:

- **Done without a full corpus run (changed).** A full run is days, not
  hours: the 600-step `--repeat 2` run did 234 of 1,880 results in about
  2.5 hours at 10 jobs (the biggest boards go first, so the rest is
  quicker, but not enough), and 5,000 steps is several times that. E1b
  closed on the parts below; a full run is E2's first job, unattended,
  with E2 settling what keeps one affordable (a lower default, or the
  boards that are always killed left out of `quick`).
- **The kill limit (changed):** `--limit S` is the whole time a child
  gets; without it, the seconds budget, or 20 minutes for a steps budget,
  plus 5 minutes' grace. A child killed says the stage it was in
  (`import`, `fill`, `check`, `route`, `judge` (it refills), `picture`):
  the child prints `stage <name>` lines before its result line.
- **A child exits when its stdin closes (changed):** the parent holds the
  pipe, so stopping `run` leaves no children routing on.
- **`crashed`** is a child that died without a line, with its exit status
  or signal and the last lines it wrote to stderr in `error`. With
  `ECAD_EVAL_SHOW` the children's stderr comes through.
- **`peak_mb` is MiB** of `ru_maxrss` (bytes on macOS, KiB on Linux).
- **`--seconds` (changed: wall time, not CPU)** stops the routers at a
  time, as `--steps` at a count; one or the other, and `run.json`'s
  `budget` says which (`{"steps": N}` or `{"seconds": S}`). A seconds
  budget isn't repeatable, so `--repeat` wants steps.
- **`--repeat N`** writes pass 1 to `results.jsonl` and pass k to
  `results.k.jsonl` (a line's `pass`, left out for 1), each in its own
  child, then `repeat.txt`: copper differences (the leaks) apart from
  status differences (a kill near the limit is the machine's load, not a
  leak), and the ways that differ. **Each way carries its own `copper`
  hash (changed)**, so a repeat checks every way, not only the one kept.
  Killed and crashed lines carry no hash.
- **`--resume`** keeps every line written, killed and crashed too, and
  refuses a different budget; without it a run's old results, notes,
  pictures and `repeat.txt` go first.
- **`--extra a.ecad,b.ecad` (changed: eCad drawings, a comma list):** the
  board's tracks, vias and routes taken out, footprints from
  `Library/Footprints`, the id the file's stem; `ECAD_CORPUS` isn't
  needed with it. KiCad's count is empty for these.
- **Biggest boards first (changed):** jobs go by file size, so the long
  ones don't start last.
- **Pictures** (`svg/<board>.<router>.svg`): outline, cut-outs and
  keepouts, fills faint, tracks by layer, pads, vias; open connections as
  red lines, gate problems as red rings; the title says routed, gate and
  budget. **The picture takes in pads and tracks off the board (changed)**,
  so a board whose outline is wrong still shows.
- **A leak fixed in `ecad-core` (changed):** `BoardCopper::unrouted_of`
  took nets from a `HashMap` and joined them all in one union-find, so
  where copper shorts two nets (a group with pads of both) one net's
  ratsnest lines hid the other's connections, and which net lost went
  with the hash seed: `wanted` changed from run to run
  (`Open-Muscle__OpenMuscle-FlexGrid__OM-FlexGrid-Flex_3d9dc0`, 33 to 75).
  Now net by net in order, each from its own groups; tested
  (`a_short_doesnt_hide_another_nets_connection`). K2/K3 still pass on all
  235 boards.

What the runs showed (Apple M3 Pro, 12 cores, 10 jobs):

- **Repeats match after the fix:** 98 pairs on the corpus's biggest
  boards at 600 steps, 20 on a small set at 5,000, and 36Keys (a scratch
  copy, `--extra`) on all four routers: no copper differs. Before it,
  only the FlexGrid board did.
- **The biggest 30 boards at 600 steps** (pass 1, partial; killed lines
  left out of the counts):

  | Router | Clean | Breaking rules | Open | Killed | Routed | Route s, median / p90 / total | Peak MiB |
  |---|---|---|---|---|---|---|---|
  | `route` | 2 | 3 | 18 | 6 | 3,891 / 6,696 | 112 / 372 / 4,472 | 540 |
  | `suggest-topo` | 3 | 3 | 18 | 5 | 5,098 / 6,813 | 67 / 494 / 4,743 | 229 |
  | `suggest-maze` | 3 | 3 | 18 | 5 | 5,327 / 6,813 | 136 / 544 / 5,832 | 190 |
  | `pathfinder` | 1 | 1 | 25 | 3 | 537 / 7,594 | 51 / 297 / 3,095 | 592 |

  `pathfinder` lays nothing when stopped, and 19 of its 30 were.
- **36Keys** (74 wanted, 5,000 steps): `suggest-topo` 69 in 3.4 s,
  30 MiB; `suggest-maze` 71 in 4.8 s, 111 MiB; `pathfinder` 71 in 9.4 s,
  274 MiB, gate 5 (TooClose); `route` 70 in 16.3 s, 155 MiB.
- **Slowest fills:** `UzixLS__zx-sizif-128__sizif128_0b0235` 175 s (and
  175 s again to refill), `daneski13__Junco__Junco` 150 s, `RKD` 61 s;
  the rest under 12 s.
- **Killed on every router, even at 600 steps:**
  `rhaamo__kicad-amiga2000__amiga2000`, `sufst__pcb__16Ch-Sensor-Hub`,
  both sizif128 boards; Junco on three. `camrbuss__pinci__pinci` has 48
  connections, yet `route` took 978 s and `pathfinder` 734 s.
- **`route` runs 0.2–0.5 s a step on hard boards,** so 5,000 steps can
  pass the 25-minute limit. `CRImier__MyKiCad__vaio_re`'s `pathfinder` at
  5,000 took 1,166 s and 943 MiB.
- **Panel and board in one file:**
  `DIYSynthMNL__Eurorack-Multi-Saturation-Module` (and probably
  `TweetyDaBird Little_Big_Scroll_6`) has its outline taken from the
  panel, the pads off it, and routes 0 of 166 on every router: an import
  question, not a router's.
- **Default jobs (half the cores) is slow for big runs;** 10 of 12 ran
  without trouble at 36 GB.

### E1c: full runs on EC2 spot (built; the core run is next)

Planned and built 2026-12-20; what changed in the building is marked
**(changed)**, and what the test runs showed is at the end. A full run is days on the laptop (E1b), and E2 wants
two of them for every change it judges. The children share nothing and
need no GPU, so one big CPU box runs the same `ecad-eval run`, many more
at once. The scripts come from sarm's `scripts/aws/` (quick_test_ec2.sh
and `lib/`), which already does the hard parts: picking a region,
spot by the cheapest zone, a key pair per region, port 22 from this
machine's address only, a deadman timer, and cleanup on every exit.

#### Where and what

- **Melbourne (`ap-southeast-4`) first, Sydney as the fallback.** The
  account has Melbourne enabled, a default VPC there, key pair
  `DaleMelbourne` (with `~/.ssh/DaleMelbourne.pem`), and a spot quota of
  128 vCPUs (`L-34B43A08`). **(changed 2026-12-20)** Sydney
  (`ap-southeast-2`) has its own 128-vCPU spot quota, so the two regions
  are two lanes: a `c8g.24xlarge` in each at once (see E2). Sydney's
  `c8g` spot price and zones aren't checked yet; the first run there
  does, and its price goes here.
- **`c8g.24xlarge`: Graviton4, 96 vCPUs, 192 GiB, arm64.** Offered in all
  three Melbourne zones. Spot on 2026-12-20: $0.51–0.55 an hour, about
  what `c8g.16xlarge` (64) costs, so the bigger one. **The biggest that
  fits the quota (changed):** Melbourne's only 128-vCPU types are
  `c6in.32xlarge` (x86, network-optimised, $0.95) and storage or memory
  boxes (`i4i`, `x2idn`, $1.85 up), dearer per core. `c8g.48xlarge` (192,
  $1.32–1.43) wants the spot quota raised to 192: twice the cores for 2.6
  times the price, so only when a run's hours matter more than its cost.
  `c7i.16xlarge` (64, x86, $0.49–0.57) is the fallback type. Memory isn't a limit: the worst child E1b saw was
  943 MiB.
- **Ubuntu 26.04 arm64,** from Canonical's SSM parameter, as sarm does.
  gp3 root of 40 GB (toolchain, `target/`, the 727 MB corpus).
- **Only `ecad-eval` is built** (`cargo build --release -p ecad-eval`):
  it needs `ecad-core` and nothing of GPUI, so the box needs no UI
  libraries. The repo's `rust-toolchain.toml` (nightly) is installed by
  rustup on first build; `rustc -V` goes in the run's log.

#### The scripts (`scripts/aws/`, new)

| File | Runs on | Holds |
|---|---|---|
| `eval_ec2.sh` | laptop | the whole run: launch, upload, set up, start, pull, give back |
| `lib/common.sh`, `region.sh`, `pricing.sh`, `ec2.sh`, `pending_sg.sh`, `upload.sh` | laptop | sarm's, renamed (`ECAD_` guards, `Purpose=ecad-eval` tags), otherwise as they are |
| `setup/eval.sh` | instance | packages, rustup, the corpus, the build |

`eval_ec2.sh`, in order (sarm's quick_test_ec2.sh with the perf suite
taken out):

1. Pick a region, price spot per zone, key pair, security group.
2. Launch one-time spot, terminate on interruption and on shutdown, with
   a deadman of the run's `--hours` plus one (`shutdown -h +N` in
   user-data): if the laptop goes away, the box still dies.
3. Upload the working tree as it is on disk (tracked files, so a dirty
   tree runs as it is and `run.json` says dirty).
4. `setup/eval.sh`: `build-essential`, `pkg-config`, git, rustup; clone
   `punkfab/pcb-corpus` at the laptop corpus's commit
   (`git -C $ECAD_CORPUS rev-parse HEAD`, now `1e999b4`), which is quicker
   than uploading it; build.
5. Start `ecad-eval run --name <name> …` under `nohup` (arguments passed
   through from `--eval-args`), so a dropped ssh doesn't stop it. Its
   children exit if `run` does (E1b), so nothing is left routing.
6. Every 5 minutes, pull `evals/<name>/` into the repo's own
   `evals/<name>/` (git-ignored), where E2's `compare` finds it beside
   local runs. Print the count of lines done and the load average.
7. When `run` exits (or on Ctrl-C, a failure, the local watchdog): pull
   once more, terminate, cancel the spot request by tag, delete an
   ephemeral key, defer the security group (sarm's list).

**Every core (changed):** without `--jobs` in `--eval-args`, the run gets
`--jobs $(nproc)` on the box, not `ecad-eval`'s half: the box does
nothing else.

**`make eval-ec2` (changed):** `NAME=`, `ARGS=` (to `ecad-eval run`),
`HOURS=` (30), `TYPE=`, `RESUME=1`, `YES=1`; `make eval-ec2-sweep`
deletes the security groups left for later.

Flags: `--name`, `--eval-args '…'`, `--hours` (deadman and watchdog),
`--type`, `--region`/`--regions`, `--on-demand`, `--keep`, `--resume`,
`--yes`. Before launching, it prints the type, zone, spot price and the
cost for `--hours`, and asks.

**Spot taken back:** the box goes, with up to 5 minutes of lines not yet
pulled. `eval_ec2.sh --resume --name <name>` launches again, uploads the
pulled `evals/<name>/`, and runs `ecad-eval run --resume`, which
keeps every line and refuses a different budget. A child cut off by the
interruption has no line and is run again.

#### Changes in `ecad-eval`

- **The machine on Graviton:** `/proc/cpuinfo` there has no
  `model name`, so `run.json` would say `unknown`. Read
  `ECAD_EVAL_MACHINE` first (`eval_ec2.sh` sets it to the instance
  type), then `lscpu`'s `Model name`, then `/proc/cpuinfo`.
- **The commit with no `.git` (changed):** the uploaded tree has none, so
  `ECAD_EVAL_COMMIT` and `ECAD_EVAL_DIRTY`, stamped on the laptop, say
  what it was.
- Nothing else was needed: `ru_maxrss` is already KiB on Linux.

#### Things to watch

- **Compare like with like.** The kill limit is wall time, and a
  Graviton4 core is slower than an M3 Pro's, so a board that finishes on
  the laptop can be killed on EC2. E2 compares two runs from the same
  instance type only; `compare` should refuse (or warn on) runs whose
  `run.json` machines differ.
- **Linux and arm64 may route differently from macOS.** glibc's `libm`
  isn't Apple's, so `sin`, `atan2` and the like can differ in the last
  bit and move copper. That's fine as long as EC2 agrees with itself:
  the repeat check below is what matters, not matching the laptop.
- **Jobs.** Half the cores (48) is the default. The topological map
  takes a thread per layer, and most boards have two, so 64–80 jobs may
  be fine: test 2 settles it from the load average and the kill counts.

#### Testing it, in three runs

1. **Smoke** (`c8g.4xlarge`, 16 vCPUs, about 15 minutes, under $0.20):
   five small boards, every router, 600 steps. It builds on Linux arm64,
   `run.json` names the machine, `peak_mb` looks right, the pulled
   pictures open, and afterwards nothing is left: no instance, spot
   request, key pair or security group (`aws ec2 describe-*` by the
   `Run` tag). Then once more with Ctrl-C part way: it still pulls and
   terminates.
2. **Repeat and speed** (`c8g.24xlarge`, an hour or two, about $1): the
   biggest 30 boards at 600 steps, `--repeat 2`, 64 jobs; E1b's numbers
   on the laptop are the reference. `repeat.txt` shows no copper
   differences; note how kills and route seconds compare with the
   laptop's, and the load average. Also try `--resume` by terminating
   the box from the console part way (as spot would).
3. **The first core run (changed 2026-12-20,** from all 235 boards):
   the 52 boards of `core` (below) × 4 routers at 5,000 steps,
   `--pictures failed`: E2's first baseline. All 235 at once was most of
   a day and up to $17 for a first look, and every change E2 judges
   wants two runs; `core` has 21% of the corpus's connections (7,503 of
   36,435), 5,423 of them on its 20 hard boards.

   **One Melbourne box, 64 jobs (changed 2026-12-20):**
   `make eval-ec2 NAME=core TYPE=c8g.24xlarge ARGS='--boards … --jobs 64 --pictures failed' HOURS=3`.
   No child runs past 25 minutes (the 20-minute steps budget and 5 of
   grace), so 208 jobs at 64 at once is four rounds, about 100 minutes
   at worst and likely nearer an hour, a dollar or two. 64 and not 96:
   a big board's child uses more than one core for a while (test 2's
   load), and the kill is wall time, so a box with a job per vCPU could
   kill children that would have finished and put that in the
   baseline. `TYPE` must be given: `pick_type` would size 64 jobs to a
   64-vCPU box, the same squeeze. Not split over two boxes: it would
   save about 50 minutes but need the boards halved and two
   `results.jsonl` merged into one run for `baseline`; Sydney's use is
   E2's second lane (below).

   Its totals go in the progress log. The whole corpus waits until a
   change has been kept on `core` and wants confirming (E3c's train
   runs), or the numbers on `core` look odd.

   **`core`:** in each of the six strata (easy / medium / hard by
   connections, two / four layers), sort the ids by FNV-1a 64 of the id,
   skip the first quarter (to the nearest, a half down: easy 9 and 0,
   medium 23 and 5, hard 13 and 9 for two and four layers; the boards
   E3b's held-out will take, so the baseline never looks at them), and
   take the next 10. Easy four-layer has only two boards, so
   52 in all: 12 easy, 20 medium, 20 hard. E3b's `quick` (5 a stratum,
   the same way) is then inside `core`, and `core` inside `train`. The
   run session writes the ids to `crates/ecad-eval/core.txt`, one a line
   (names only, the manifest's, CC0) and runs with
   `--boards $(paste -sd, crates/ecad-eval/core.txt)`. (Since E3b,
   `--split core`, from `splits.json`; `core.txt` is gone.)

   **`--boards` (done 2026-12-20):** it matched parts of ids, so three
   of `core`'s names each took one more board (`fanpico_31b08e`,
   `minuet_086b34`, `sizif128_0b0235`). An entry that is a whole id now
   matches that board only (`picked`, a test in `tests.rs`), so the list
   gives 52 and `pick_type`'s count, which takes each entry as one
   board, is right too. The list is in `crates/ecad-eval/core.txt`.

#### What the test runs showed (2026-12-20)

- **Smoke** (`c8g.4xlarge`, 5 small boards × 4 routers, 600 steps,
  pictures all): 20 lines in 4 minutes from launch to terminate, about
  $0.01. Builds on Ubuntu 26.04 arm64 with rustc 1.103 nightly
  (2026-12-18); `run.json` says `c8g.4xlarge`, 16 cores, the laptop's
  commit and dirty. **Every copper hash matches the laptop's** (M3 Pro,
  same boards and steps): glibc and Apple's `libm` didn't move a track.
- **30 smallest boards, `--repeat 2`:** 240 lines in 55 s; no copper or
  status differs between the passes.
- **Ctrl-C:** cleanup pulled 22 lines, terminated, cancelled the spot
  request, deferred the security group. It found two bugs, both fixed:
  the start's ssh never returned while the eval ran (`cd && nohup … &`
  puts the whole list in a background subshell that holds ssh's output;
  now `cd … || exit; nohup … &`), and the watchdog's `sleep` was left
  running for an hour after the script ended.
- **Every core** (`c8g.24xlarge`, through `make eval-ec2`, 120 smallest
  boards × 4 routers, 600 steps): 96 jobs, 480 lines in 252 s, 7 minutes
  launch to terminate.
- Afterwards nothing is left in Melbourne: instances terminated, spot
  requests cancelled, the security groups deleted on the next run's
  sweep (or `make eval-ec2-sweep`), no key pairs but `DaleMelbourne`.

- **Test 2** (`c8g.24xlarge`, `make eval-ec2 NAME=ec2-big30`, E1b's
  `e1b-hunt` boards at 600 steps, `--repeat 2`, `--jobs 64`): `--boards`
  matches parts of ids, so the 30 names took 32 boards (`..._board_a` and
  `RKD_943d37` too), 256 lines. Terminated from the CLI at 214 lines
  (28 min in): the script saw it within a pull, printed the `--resume`
  command, and cleaned up. `RESUME=1` on a new box ran just the 42
  missing, 256 in all, no line twice; 34 + 28 min of the box, about $3.
  `repeat.txt`: 103 compared, 0 differ in copper or status. Against the
  laptop's 117 pairs: **every copper hash the same**, and the same kills
  per router (`route` 6, `suggest-topo` 5, `suggest-maze` 5,
  `pathfinder` 3). A job's route time is 1.19x the M3 Pro's (median of
  97; 0.74 to 1.57). Load held at 65 with 64 jobs; with 26 big jobs
  left it was 42, so a big board's child uses more than one core for a
  while (the topological map's layer threads).
- **(changed)** Half that box sat idle, so the script now sizes the box
  when `--type` isn't given (`pick_type`): about one vCPU per job at
  once, the jobs being `--jobs` but no more than are left (boards x
  routers x passes, less what a `--resume` has), on the smallest c8g of
  16, 32, 48, 64 or 96 vCPUs. Test 2 would have had a `c8g.16xlarge`
  and its resume a `c8g.8xlarge`; the core run gives `TYPE=c8g.24xlarge` with 64 jobs (test 3).
  The `--resume` hint names `--type` only when it was given.

- **Test 3, `core`** (`c8g.24xlarge`, `make eval-ec2 NAME=core`, the
  52 boards of `core.txt` × 4 routers, 5,000 steps, `--jobs 64`,
  `--pictures failed`, at b96e958): 208 lines, no spot interruption.
  The eval took 26 minutes (1,577 s, the last job a kill at its 1,500 s
  limit), the box 29 minutes, about $0.25 at $0.51/hr spot: far under
  the 100 minutes guessed, as most boards finish in seconds and the
  tail is a few big ones. 175 lines were in after 5 minutes of
  running; load fell from 43.

  | router | clean | breaking rules | open | killed | routed | peak MiB | route s (sum) |
  | --- | --- | --- | --- | --- | --- | --- | --- |
  | `route` | 6 | 10 | 29 | 7 | 4,147 of 4,792 | 336 | 7,842 |
  | `suggest-topo` | 5 | 8 | 37 | 2 | 5,225 of 6,527 | 261 | 2,563 |
  | `suggest-maze` | 7 | 9 | 34 | 2 | 5,401 of 6,527 | 261 | 3,253 |
  | `pathfinder` | 6 | 26 | 18 | 2 | 5,596 of 6,527 | 852 | 4,355 |

  Clean is nothing open and nothing in the gate; breaking rules is
  anything in the gate (open or not); routed counts the finished lines
  only. On the 45 boards all four finished (4,792 connections):
  `route` 86.5% routed, `pathfinder` 84.9%, `suggest-maze` 83.7%,
  `suggest-topo` 82.1%; vias 2,605 / 2,053 / 2,373 / 2,365.
  `pathfinder`'s gate is mostly `TooClose` (151 of 159). `route` hit
  its steps budget twice.

  **Kills, 13 of 208** (6%), all in the route stage at the 1,500 s
  limit: easy none; medium two-layer 4 of 40, all four routers on one
  board (`CIRCUITSTATE__Mitayi-Pico-D1__Mitayi-Pico-RP2040-r0.4`, 126
  connections); hard two-layer 7 of 40, hard four-layer 2 of 40.
  `UzixLS__zx-sizif-128__sizif128` (238) is killed for all four;
  `route` alone is killed on five more hard boards (`murexrobotics
  carrier`, `tzarc ghoul`, `zx-multisound_7e5c86`, `reflow-hot-plate
  control_board`, `z280 Z280-SBC`). Hard boards are not all killed.
  **Odd:** a 126-connection board that no router finishes in 25
  minutes, when every other medium board finishes, is worth a look
  before E2 leans on the medium stratum; `route`'s five lone kills are
  its own slowness (its summed route time is 1.8 to 3x the others', on fewer finished boards).
  Afterwards nothing is left in Melbourne: the instance terminated, its
  spot request cancelled, its security group deleted by
  `make eval-ec2-sweep`.

Test 3 done 2026-12-20; the whole corpus waits, as planned.

### Tests (in `make check`)

- `score.rs`, `compare.rs`: verdicts, the +1 open ratio, the geometric
  means, refusing different budgets, a worse board listed when the totals
  are better; from hand-written result lines.
- A smoke test through the same `board.rs` and `judge.rs` the binary
  uses, in process: K1's `two_parts.kicad_pcb` (with its `.kicad_pro`) and
  its 4-layer blind-via board, their tracks and vias taken out after
  import, routed by every router: everything routed, gate 0, and the same
  hash twice.
- `Tuning::default()` against the old constants; a settings file with
  one field changes only that one.
- `splits.json` remade from the manifest is the one committed, with the
  strata above.

Corpus runs stay outside `make check`, as K2's do.

### Docs

- `CLAUDE.md`'s Layout: `crates/ecad-eval/`.
- `routing_algorithms_plan.md`'s "Conventions for every step": measure
  with the eval, as above, not a throwaway 36Keys test.
- A progress-log entry per step, with its run's totals.
- Not `using.md`: nothing in it is something a person using eCad sees.

### Left for later

- **Judging by KiCad's DRC:** write the routed board out as a
  `.kicad_pcb` and run `kicad-cli pcb drc`, as the corpus's baselines are
  judged. Needs a board exporter eCad hasn't got; until then the 22
  `custom-rules` boards are judged without their custom rules, and
  flagged (`custom_rules`).
- **PCBench**, with its routers' results as more baselines (K5 says how).
- **eCad's fill against KiCad's** (K2's open item), starting with the
  boards E1 finds slow to fill.
- **Placement:** move parts, then route and judge the same way (the
  corpus is built for it).
