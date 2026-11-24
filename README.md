<h1 align="center">eCad</h1>

<p align="center">A small schematic editor for the Mac, in Swift: parts, wires and nets on one sheet, with a linked parts library.</p>

<p align="center">
  <a href="#quick-start"><b>Quick start</b></a> &nbsp;·&nbsp;
  <a href="#documents">Documents</a> &nbsp;·&nbsp;
  <a href="#how-it-works">How it works</a>
</p>

<p align="center">
  <img src="docs/cover.png" alt="Part of a schematic: an nRF54L15 wired to a resistor and LED, a push button, a decoupling capacitor and a header" width="100%">
</p>

eCad is a rewrite of Octopus eCad, a schematic editor I wrote in
Objective-C between 2002 and 2006. Draw a symbol, save it to the library, drag parts onto
the sheet, and wire them up: wires snap to pins, merge and keep to the grid,
and the netlist and bill of materials come straight out. It is meant for
small schematics, and a PCB editor may join it on the same sheet later.

## Quick start

```bash
make library      # rebuild the starter parts library in Library/
make run          # build with xcodebuild and open the app
make open         # or open the project in Xcode and press Run
make test         # run the unit tests
make              # list every task
```

It needs macOS 14 or later and has no dependencies. The parts library is in
`Library/`, and the app uses it unless you pick another folder with the
sidebar's **Folder…**. Drag parts onto the sheet; each new part gets the next
free reference (U1, U2, R1…).

## Documents

| Document | What's in it |
| -------- | ------------ |
| [Using eCad](docs/using.md) | Drawing, part details, editing text, wiring, net labels and files |
| [The parts library](docs/library.md) | The starter library, and saving, exploding and updating linked parts |
| [History](docs/history.md) | Octopus eCad, what carried over from 2002, and how the cover is drawn |

## How it works

A drawing is a list of pages of parts, and a part is a list of primitives
(lines, arcs, text, pins, wires, net labels) with optional details such as
its reference and footprint. Everything is a Codable value type, saved as
gzip-compressed JSON, and undo restores whole snapshots. Nets are found by
joining every pin, wire corner and net label that share a point, and a
library part is stored once and placed by a link (file, offset, rotation,
flip), so a copy can be redrawn when the library changes.

---

<p align="center"><sub>Part of <a href="https://daleobrien.github.io/#engineering">Engineering</a> &nbsp;·&nbsp; more at <a href="https://daleobrien.github.io">daleobrien.github.io</a></sub></p>
