# History

eCad descends from Octopus eCad, a schematic editor I wrote in Objective-C
between 2002 and 2006. It was then rewritten in Swift and AppKit, and is now
being ported to **Rust with GPUI**. The Swift/AppKit sources remain in `eCad/`
and `eCad.xcodeproj/` for reference while the port finishes; the Rust workspace
lives in `Cargo.toml` and `crates/`.

## What carried over

- The primitives: text (including on an arc), line, rectangle, 2 and 3 point
  circles and arcs, Bézier curve and pin, sized to a 10 mm grid.
- Hover highlight, click and rubber-band selection, dragging parts and control
  points, arrow-key nudges, rotate, flip, outline and solid, line width and
  colour.
- Several pages per drawing, an A3 sheet with alignment dots, and a parts
  library in a sidebar.
- The PartInfo panel (prefix, index, value, part, show or hide on the sheet),
  now the Details panel.

The `.part` files in the old `../Library` turned out to be empty RTF
placeholders from 2002, so the starter library is generated instead.

## What's new in the Rust app

- A GPUI app on macOS, packaged as an `.app` bundle.
- Versioned gzip-compressed JSON files with a per-kind version; older (Swift
  format) files are migrated on load and newer ones refused.
- Wires, nets and net labels; a netlist and an electrical-rules Design Check;
  on-sheet text editing; a title block; Find; autosave; undo and redo
  (whole-drawing snapshots).
- Linked library parts; **New IC from a pin table**; BOM, KiCad-netlist, SVG and
  manufacturing (Gerber/drill) exports.
- A PCB on the same sheet: footprints, placement, routing with vias, a
  ratsnest, board DRC, copper-zone fills, and Gerber/drill/BOM manufacturing
  files.
- KiCad import (footprints, symbol libraries and schematics).
- The window restores its size and position.

## The cover

[`cover.png`](cover.png) is a corner of a schematic drawn from the starter
library's own part files, the way the app draws them. `make cover` redraws it
with `cover.py` (it needs Pillow).
