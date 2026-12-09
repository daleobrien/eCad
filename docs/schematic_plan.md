# Schematic plan

The schematic is eCad's most complete part, but it still works much like
every schematic editor since the 1980s: a drawing of symbols and lines that a
netlist is pulled out of afterwards. This plan questions that, in the same
spirit as `pcb_plan.md`, and builds on what eCad already does well: a
schematic and board that stay in step live, wires that follow their parts,
and wiring that tidies itself.

The two plans share one idea: **the schematic is where design intent
lives**, and the board follows from it. Net properties (Phase 2 here) are
the same ones the PCB plan's rules come from.

The order to work in, across this plan and its partner, is in
[`roadmap.md`](roadmap.md).

Tick items off as they land; the progress log in `rust-port-plan.md` records
the details.

## What's there now

- **Sheets** as tabs, each with its own view; the whole view saved with the
  drawing; autosave and safe saves.
- **Library** sidebar with parts and footprints, search, thumbnails and
  editing; drag a part on to place it with the next free reference.
- **Wiring** at right angles, snapping to pins, labels and corners; wires
  follow dragged parts, keep right angles, and tidy themselves (merge, join,
  straighten, cut strays). Segments and corners can be dragged.
- **Net labels** that become flags when the net is on another sheet; power
  and ground symbols; junction dots; Not Connected marks.
- **Parts:** details as cards (reference and value edited in place, eyes to
  show labels, placement, parameters, pins with types); several parts edited
  together; multi-unit parts (gates) placed a unit at a time, sharing one
  reference and footprint; Arrange with a to-scale sketch and ghosts; Group,
  Explode, Make Part and Save Part.
- **Design Check** (electrical rules: unconnected and single-pin nets,
  fighting outputs, unsupplied power, ground on the wrong net, duplicate or
  missing references, loose ends) with rings on the sheet.
- **Find** by reference or net; **exports**: BOM CSV, KiCad netlist, SVG,
  manufacturing files; **KiCad import**.

Missing compared with most tools: buses, hierarchy or reusable blocks, and
variants.

## Principles: what to do differently

1. **Connections first, drawing second.** The circuit is a graph of parts,
   pins and nets; the drawing is one *view* of it. You say what connects,
   and wires are laid (and re-laid as things move) to keep the view tidy.
   Hand-drawn wires stay exactly where you put them.
2. **Parts know things.** A part carries what its datasheet says that
   matters to the circuit: pin functions and alternates, voltage and current
   limits, and what it needs around it (decoupling, pull-ups, a crystal's
   load capacitors). Checks and suggestions come from that, not from
   guesswork.
3. **Nets mean things.** A net can carry current, a voltage, a kind (power,
   ground, clock, high-speed) and a partner (differential pairs). Rails are
   first-class: each has a source, its loads and a power budget. The board's
   rules follow from these live (see `pcb_plan.md`).
4. **Checks are a conversation, not a report.** Problems show as you work,
   say why in plain words, and offer a fix you can accept ("I2C needs
   pull-ups: add 4k7 to 3V3 on SDA and SCL?"), as a ghost first.
5. **Group by meaning.** Buses, interfaces (I2C, SPI, USB, a JTAG header)
   and blocks are things you place and connect as one, then open up when
   needed. Their pins are matched by role, so SDA can't meet SCL.
6. **Reuse stays live.** A block used twice is one block, with the
   schematic *and* its board layout; edit it once and every copy follows,
   as library parts already do.
7. **Diffs you can read.** Designs live in version control, so the file
   should diff well as text, and eCad should show what changed between two
   versions on the sheet itself.

## Prior art, and where it falls short

- **Code-based design** (atopile, tscircuit) brings reuse, version control
  and automation by describing circuits in code instead of point and click.
  The trade-off, as critics note, is that a picture is often easier to read,
  especially for analog circuits. eCad should keep the drawing primary but
  borrow the ideas: a readable text form, typed interfaces, and parametric
  blocks.
- **AI assistants** (Flux Copilot, and review tools like DRCY) read
  datasheets to check things like whether each IC pin has the decoupling it
  needs, and can wire up schematics with approval. Good ideas, but
  cloud-based and opaque. eCad's version: the *requirements* are stored in
  the part (filled in by hand, from a datasheet table, or with AI help), and
  the checks that use them are plain, local and repeatable.
- **KiCad 10** added design variants, hop-over wire crossings, groups,
  pin-table CSV import and export, and design blocks that now carry PCB
  layout too, as well as pin and gate swapping between schematic and board.
  These are the baseline to meet; the improvements below are in how they're
  presented and kept live.

## Phase 1: the basics still missing

- [x] **PDF export and printing,** each sheet to a page, with the title
  block filled in, and a choice of the whole drawing or the current sheet.
- [x] **Multi-unit parts (gates):** a part drawn as several units (four op
  amps, the power unit of a logic chip) placed separately, sharing one
  reference and footprint. Units can swap with each other (see Phase 6).
- [x] **Annotate on demand:** renumber by sheet and position, or fill only
  the gaps, with a preview of what changes. References never change behind
  your back.
- [x] **Hop-overs:** crossings that don't connect drawn as a small arc, as
  an option, so they can't be mistaken for joins.
- [x] **Find and replace** across values, references and net names, with a
  preview.
- [x] **Pin tables:** make a part from a pin table pasted from a datasheet
  or a CSV, with types, and export one back.

## Phase 2: nets that mean something

- [x] **Net properties** on wires, labels and pins: current, voltage, kind
  (signal, power, ground, clock, high-speed, analog), "pair with", priority
  and length target. They show in the net's details on the schematic and the
  board.
- [x] **Rails:** power nets gather their source (a regulator's output, a
  connector) and their loads. The rail's panel shows the voltage, each
  load's draw from its part data, the total, and the source's limit.
- [x] **Net colours:** colour a net's wires by kind or by rail, as an
  option, so power and signal read at a glance.
- [x] **Net details panel:** select any wire to see the net's name,
  properties, every pin on it, and (when there's a board) whether it's
  routed.
- **Code:** `ecad-core::net_props`, shared with the PCB rules.

## Phase 3: connect by intent

- [x] **Pin to pin:** drag from one pin to another and eCad lays the wire,
  avoiding symbols and other wires, with as few corners as it can. Moving
  either part re-lays it. A wire you've shaped by hand is pinned and left
  alone.
- [x] **Connect by name:** type a net name on a pin's free end (or pick one
  from a list of nets) and it joins that net with a short stub and label.
  No wire needed across the sheet.
- [x] **Tidy the sheet:** a command (and suggestions) to straighten wires,
  line up parts and labels, and keep power up and ground down, previewed
  as ghosts like Arrange.
- [x] **Auto label placement:** references and values placed clear of wires
  and other text when a part is placed, rotated or moved.
- **Code:** a small schematic router (grid A* with costs for corners and
  crossings) in `ecad-core::wire_route`; it reuses `path_tidy`.

## Phase 4: buses and interfaces

- [x] **Buses:** a thick line carrying a set of nets (`D[0..7]`, or named
  members), with entries where members leave. Hovering a bus lists what's on
  it.
- [x] **Interfaces:** typed bundles such as I2C, SPI, UART, USB, CAN, JTAG
  or a custom one, defined once with their roles (SDA, SCL; MOSI, MISO, SCK,
  CS). Place one connection between two parts' interfaces and the pins are
  matched by role, including the swap that UART TX↔RX needs. Mismatches are
  caught as you connect.
- [x] **Interface ports on parts:** a part (or block) can declare which of
  its pins form an interface, including alternate functions of MCU pins
  (pick "I2C1 on PB6/PB7").
- [ ] On the board, an interface's nets get their pairing and length rules
  together (a USB pair, an SPI bus kept short).

## Phase 5: parts that know things

- [x] **Part knowledge** in the part file: pin functions and alternates,
  absolute maximum ratings, supply ranges, current draw, and *needs*:
  "100 nF on each VDD pin within 2 mm", "pull-up on RESET", "load capacitors
  for the crystal".
  *Done: needs (decoupling, crystal load capacitors, pull-ups and
  pull-downs), ratings and supply ranges (`PartInfo.facts`,
  `ecad-core::knowledge`). Pin functions and alternates are the pins' types
  and slash-separated names (`PB7/I2C1_SDA`, read by interfaces); current
  draw is the Supply section's Draws and pins' current.*
- [ ] **Filling it in:** by hand in the library editor, from a datasheet
  table pasted in, or with an AI helper that reads the datasheet and
  proposes values for you to confirm. Nothing is used unconfirmed.
  *By hand or pasted in the Datasheet card, a line each; the AI helper is
  still to come.*
- [x] **Live checks from it:** a pin driven beyond its rating, a part on the
  wrong rail, a need not met. Each check says which datasheet line it comes
  from.
- [x] **Fixes as suggestions:** "add 100 nF to U3 pin 7" appears as a ghost
  part already wired; accept with **Return**. The added parts are linked to
  the need, so the board can place them near their pin.
  *Done for decoupling, pull-ups and pull-downs (`Fix::AddParts`, a ghost
  on Show, Return to add); linking the added parts to their need for the
  board is still to come.*

## Phase 6: blocks, reuse and variants

- [x] **Blocks:** select part of a schematic and make it a block, with its
  board layout if it has one. Place it again and again; each copy is the
  same block, edited once (in its own tab) and updated everywhere, as
  library parts are. A copy can be unlinked to change it on its own.
  *`Drawing.blocks` and `Part.block` (`ecad-core::blocks`): make, place
  (next free references, layout laid beside the board), update from any
  copy (ids, references and offsets kept; parts gone take their
  placements), unlink. Edited by editing a copy and pressing Update
  Copies rather than in a tab of its own. Still to come: block files in
  the library (`ecad.block`), turned or mirrored copies, re-laying the
  layout on update, local net names.*
- [x] **Parametric blocks:** a block can have settings (a regulator's output
  voltage, an LED's current) that choose its part values when placed.
  *`Block.settings` (named choices, each a value per block part) and
  `Block.chosen` (per copy); a new copy takes each first choice. Choices
  are saved from a copy's values; the parts a setting sets keep the
  block's own values when updating from a copy. Values come from a table
  of choices, not worked out from a formula (that waits for S9's
  calculators).*
- [x] **Hierarchy without ceremony:** a block can be shown folded, as one
  box with its interface ports, or opened in place. There's no separate
  "sheet symbol" to keep in step.
  *`Block.folded` (copies), `blocks::folded` draws each as a box from the
  copy's own parts (name, references, a port per net label name), so it's
  always in step. Folding is only a view: the parts stay, so ports join by
  name rather than by a wire to the stub. Exports show copies open.*
- [x] **Variants:** each part can be fitted or not, or take a different
  value, per variant. Unfitted parts show faded on the sheet and board; the
  BOM and placement files follow the variant chosen.
  *`Drawing.variants` (per physical part: `fitted`, `value`) and
  `Drawing.variant`; `ecad-core::variants`. `Bom::rows` and the
  manufacturing BOM and positions follow it.*
- [x] **Pin and gate swaps** suggested by the PCB router update the
  schematic live, as one undo, and show as a highlight until reviewed.
  *`ecad-core::swaps` (see P6); swapped pins are marked on the sheet
  from `Drawing.swapped` until reviewed in the Swaps to review card, and
  a part redrawn from the library keeps its swaps (`keep_swaps`).*

## Phase 7: checks as a conversation

- [x] **Live Design Check:** problems appear as you work, with a quiet
  count in the toolbar, rather than when you press Check.
- [x] **Plain explanations** for each problem, with the rule behind it and
  a link to the item, and a fix where there is one (a pull-up, a no-connect
  mark, a missing ground symbol).
- [x] **Waive with a reason:** a problem you accept is marked with a note,
  saved in the file and shown in reviews, rather than switched off.
- [ ] **Design review mode:** pin comments to parts, nets or areas; walk
  through open comments and problems one by one; mark them resolved.

## Phase 8: version control and change

- [x] **A text form of the drawing:** an option to save as readable,
  stable-ordered text (diff-friendly), alongside the compressed format.
  *`document::write_drawing_text` / `save_drawing_as` and `text_form`:
  the same envelope, uncompressed, keys in a fixed order, short lists of
  plain values on one line. File ▸ Save as Text switches a drawing to it
  (and Save Compressed back); a drawing opened from text saves as text.
  The saved view still changes as you look around.*
- [x] **Visual diff:** compare the drawing with another version (a file, or
  a git commit) and see added, removed and changed parts and nets marked on
  the sheet, with a list to step through.
  *`ecad_core::diff`: parts matched by id (reference, value, part,
  footprint, details, sheet, moved or redrawn), nets by name when named
  else by the pins they share most (pins joined, left, renamed, added,
  removed); `versions` and `read_at_commit` run `git log` / `git show`.
  File ▸ Compare With… opens the Changes card; marks are boxes round
  parts, removed parts drawn faintly, nets' wires tinted. Board changes
  aren't compared yet.*
- [x] **History timeline:** a scrubber over the undo history (and saved
  versions) to see the design at any earlier point, and branch from it.
  *Edit ▸ History… (`timeline_card.rs`): a mark per undo step, stepping
  by undo/redo, each step's change told by `diff::compare` with the step
  before. Editing from an earlier step keeps the dropped later steps as
  a branch (`push_undo` keeps the redo stack's last state; five kept),
  returned to as a new step. Saved versions are the file's git commits,
  opened as a step. History isn't saved with the drawing.*

## Phase 9: quick electrical sense

- [x] **Live values on the sheet:** for simple circuits, the voltage on
  each net and the current in each part from a DC operating point (dividers,
  LED resistors, transistor bias), shown on hover.
  *`ecad_core::dc::solve`: nets held by ground symbols/names and voltages
  in power nets' names; resistors, L/FB as wires, diodes/LEDs as a drop
  (Vf field), BJTs (B/C/E pins, hFE field) with off/active/saturated
  states guessed and settled; nodal analysis by Gaussian elimination
  (up to 400 nets). Shown in the hover tip (`live_values.rs`), cached in
  `Derived`. MOSFETs, regulators and ICs aren't modelled.*
- [x] **Calculators on parts:** an RC filter shows its cut-off, a divider
  its ratio, an LED resistor its current, updating as values change.
  *`ecad_core::calc::calculators`: dividers (ratio, output, source
  resistance, a capacitor's cut-off), RC low- and high-pass (cut-off, time
  constant), LED resistors (current, dissipation, resistor for usual
  currents), recognised by the parts alone on a net, values from the
  variant chosen and voltages from `dc`. Shown in the part's Calculator
  card and hover tip.*
- [ ] Later, if wanted, a full SPICE run (ngspice) on a selected block.

## Conventions challenged, in short

| Usual habit | eCad's approach |
| --- | --- |
| The schematic is a drawing; a netlist is pulled out of it | Connections are the model; the drawing is a view of them (Phase 3) |
| Every wire is drawn by hand | Connect pin to pin or by name; wires are laid and re-laid (Phase 3) |
| Parts are symbols with text fields | Parts carry their datasheet's limits and needs (Phase 5) |
| ERC is a report you run at the end | Live checks with reasons and fixes (Phase 7) |
| Buses are just labels with numbers | Typed interfaces matched by role (Phase 4) |
| Hierarchical sheets and sheet symbols | Blocks you fold or open, reused live (Phase 6) |
| Variants are a BOM afterthought | Variants shown on sheet and board alike (Phase 6) |
| Rules typed in the PCB tool | Net properties set here, board rules follow (Phase 2) |
| Binary files nobody can diff | A text form and a visual diff (Phase 8) |
| Simulation is a separate tool | Quick values on the sheet as you work (Phase 9) |

## Suggested order and testing

1. **Phase 1** first: printing and gates are expected by anyone coming from
   another tool, and annotation and pin tables save time daily.
2. **Phase 2** next, because the PCB plan's rules depend on it.
3. **Phases 3 and 7:** connect by intent and live checks change how the
   schematic feels to use.
4. **Phases 4, 5 and 6:** interfaces, part knowledge and blocks, which
   build on each other.
5. **Phases 8 and 9** as wanted.

Each phase lives in small core modules with unit tests (graph and check
logic in `ecad-core`, views in the app), gets a progress-log entry, and
updates `using.md`. File format changes are versioned and documented in
`file-formats.md`, with older files migrated on load.

**Open decisions:**

- How far "connections first" goes: whether a wire you've drawn by hand can
  ever be re-laid (the plan says only if you unpin it).
- Where part knowledge lives: in the part file (simple, travels with the
  part) or a shared database keyed by manufacturer part number (one place
  to correct a mistake). The plan starts with the part file.
- Whether the text form becomes the main file format later.

## Sources

- atopile: <https://hackaday.com/2024/02/06/atopile-wants-you-to-code-schematics>
- Flux AI design reviews: <https://www.flux.ai/p/blog/ai-design-reviews>
- DRCY, datasheet-driven schematic review: <https://arxiv.org/html/2603.15672>
- KiCad 10 release: <https://www.kicad.org/blog/2026/03/Version-10.0.0-Released/>
- KiCad 10 features summary: <https://www.cnx-software.com/2026/03/22/kicad-10-release-dark-mode-graphical-drc-rule-editor-new-file-importers-and-more/>
