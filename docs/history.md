# History

eCad is a Swift and AppKit rewrite of Octopus eCad, a schematic editor I
wrote in Objective-C between 2002 and 2006. The old sources sit next to this
folder: `../eCad` (svn rev 258), `../zCad`, an older CVS copy with a
half-finished SSE port, and `../xCad`, an empty template. All three are left
untouched.

## What carried over

- The primitives: text on an arc, line, rectangle, 2 and 3 point circles and
  arcs, Bézier curve and pin, sized to a 10 mm grid.
- Hover highlight, click and rubber-band selection, dragging parts and
  control points, arrow-key nudges, rotate 45°, flip, outline and solid,
  group, line width and colour.
- Several pages per drawing, an A3 sheet with alignment dots, and the parts
  library drawer, now a sidebar.
- The PartInfo panel (prefix, index, value, part, show or hide on the sheet),
  now the details panel.

The `.part` files in the old `../Library` turned out to be empty RTF
placeholders from 2002, so the starter library is generated instead.

## What's new

Real documents with autosave, undo and printing; wires, nets, net labels and
a netlist; on-sheet text editing; linked library parts; a white sheet instead
of the old navy one; and gzip-compressed JSON files.

## The cover

[`cover.png`](cover.png) is a corner of a schematic drawn from the starter
library's own part files, the way the app draws them. `make cover` redraws it
with `cover.py` (it needs Pillow).
