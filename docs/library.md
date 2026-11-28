# The parts library

The **Library** sidebar (toggle it from the toolbar) lists the `.ecadpart` files
under the library folder, by their path inside it. Click one to place a **linked,
automatically numbered copy** at the centre of the view — the first `U` is `U1`,
the next `U2`, and so on. A placed copy remembers the library file, its offset,
rotation and flip, so it can be redrawn from the library.

The library folder is found at launch, taking the first of:

1. the folder named by the `ECAD_LIBRARY` environment variable;
2. the repo's `Library/`, when eCad runs from a source checkout (`make run`, or
   the `build/eCad.app` that `make app` makes);
3. your own library in eCad's data folder:
   `~/Library/Application Support/eCad/Library` on macOS, or
   `~/.local/share/ecad/Library` on Linux (`$XDG_DATA_HOME/ecad/Library` if
   set). The first time it is needed it is filled with a copy of the starter
   library that ships inside the app, so imports have a writable home.

It is scanned once at launch.

## The starter library

`Library/` holds a starter set of parts, one `.ecadpart` per part, every pin end
on the 10 mm grid:

| Folder | Parts |
| ------ | ----- |
| Resistors | 100kΩ in 0402, 0603, 0805, 1206 |
| Capacitors | 1nF to 22µF ceramics in 0402 to 1206, a 100µF electrolytic |
| Inductors, Ferrite Beads, Fuses | 2.2µH to 10µH, 600Ω @ 100 MHz, 500mA and 2A |
| Crystals | 32 MHz (2016), 32.768 kHz (2012) |
| Diodes | 1N4148W, B5819W Schottky, BZT52C3V3 Zener, red and green LEDs |
| Transistors, FET | BC817, BC846AB, BC807AB, BC856, M15N60 |
| Switches | push buttons, toggle SPST, slide SPDT |
| Connectors | 2.54 mm headers 1x01 to 2x10, Cortex SWD 2x05, JST PH, screw terminals |
| ICs | Nordic nRF54L15 (QFN48), pins grouped by function |

Check pinouts against the datasheet before ordering boards: the diodes put the
cathode on pin 1, and the nRF54L15 pin numbers come from a published QFN48 board
schematic.

## New ICs from a pin table

**Tools ▸ New IC…** builds a symbol from a pin list pasted from a datasheet: one
pin per line — number and name, then optionally a type (`in`, `out`, `io`,
`power`, `passive`, `nc`, `oc`) and a side (`L`, `R`, `T`, `B`) — separated by
tabs, commas or spaces. Header lines are skipped, and without a type, supply and
ground names (VDD, GND, VBAT…) become power pins and NC becomes not connected.

Pins without a side are laid out one of three ways — power and ground on the
left, split half and half, or around the package like an IC — and the box is
sized to fit the names with every pin end on the grid. **Create** places the
numbered part; ⌘V pastes the table from the clipboard.

**Tools ▸ Annotate Parts** numbers any parts still showing "R?".

## Footprints

A part's **Footprint** field names a `.ecadfoot` file in the library's
`Footprints/` folder (`0603` → `Footprints/0603.ecadfoot`; a KiCad-style
`Library:Name` looks up `Name`). The PCB draws each placement from its
footprint.

## Importing from KiCad

- **Tools ▸ Import KiCad Footprint…** adds `.kicad_mod` files to
  `Library/Footprints`.
- **Tools ▸ Import KiCad Symbols…** converts `.kicad_sym` symbols to parts in
  `Library/Imported` (one file per symbol, or per unit).
- **Tools ▸ Import KiCad Schematic…** opens a `.kicad_sch` as a drawing.

## Upgrading files

**Tools ▸ Upgrade Files…** re-saves every `.ecad` (under the library), every
`.ecadpart` and every `.ecadfoot` at the current format version, and re-saves the
open drawing if its file is older. It's idempotent.

> The Rust app doesn't yet have the in-place part editor, *Save as Library
> Part*, *Explode/Group* or *Update from Library* that the earlier Swift app
> had; new parts come from the New IC dialog and from KiCad import.
