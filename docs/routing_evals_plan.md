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
