# The parts library

The sidebar (the old drawer) shows a folder of `.ecadpart` files. Drag a part
onto the sheet to place it; a blue outline shows where it will land, and it
gets the next free reference number (the first U is U1, the next U2). The
library is the repo's `Library/` folder to start with; dragging a part out to
Finder copies the file.

The sidebar can show several library folders: **+** adds folders (your own
parts, a team library, imported KiCad parts), and **−** takes the selected one
out of the list without touching its files. With more than one, each shows as
its own top-level folder. The first is the main library: **Save as Library
Part…** starts there, and imported KiCad symbols and footprints go there,
though a part can be saved into any of them. Search covers them all, and a
footprint is found in any library's `Footprints` folder. A placed part
remembers its path within its library, so two libraries holding the same path
would both answer to it (the first in the list wins).

The search field at the top lists every part whose name or folder contains
all the words typed (`0603 cap`, `nrf`). Selecting a part shows a preview of
its symbol below the list, with its description, footprint and pin count.

## The starter library

`make library` rebuilds the starter library in `Library/` (or `LIBRARY=...`)
from `Tools/make_starter_library.py`. Every part has its
reference, value, footprint and description filled in, and every pin end on
the 10 mm grid.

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

Check pinouts against the datasheet before ordering boards: the diodes put
the cathode on pin 1, and the nRF54L15 pin numbers come from a published
QFN48 board schematic. To build one part only, pass part of its path:
`python3 Tools/make_starter_library.py Library nRF54`.

## New ICs from a pin table

**Design ▸ New IC from Pin Table…** (⇧⌘I) builds a symbol from a pin list
pasted from a datasheet: one pin per line, number and name, then optionally a
type (`in`, `out`, `io`, `power`, `passive`, `nc`, `oc`) and a side (`L`, `R`,
`T`, `B`), separated by tabs, commas or spaces. Header lines are skipped, and
without a type, supply and ground names (VDD, GND, VBAT…) become power pins
and NC becomes not connected.

Pins without a side are laid out one of three ways: power and ground on the
left with the rest on the right; half and half in table order; or around four
sides like the package, pin 1 at the top left. The box is sized to fit the
names, every pin end lands on the grid, and the part is placed on the sheet,
ready for **Save as Library Part…**.

## Linked parts

Draw a symbol on the sheet, select it and choose
**Design ▸ Save as Library Part…** (⌥⌘S). It is saved in the library folder,
and the selection is replaced with a copy that refers to the library file.
Placed library parts are linked the same way, and remember their position,
rotation and flip.

To change a part, select it and choose **Explode Part** (⇧⌘G). Edit the
pieces, then either **Group** (⌘G) to put the part back as it was, or
**Save as Library Part…** to update the library file (or save it under a new
name). If other copies of that part are in the drawing, you are offered to
update them too. **Update from Library** redraws the selected linked parts
(or all of them) from the library; each copy keeps its place, reference
number and value.

A copy whose library file has changed since it was placed or last updated
shows a small orange ↻ at its top-right corner, and the details panel says so.
Copies placed before this was added carry no fingerprint, so they get the
badge only after their first update.
