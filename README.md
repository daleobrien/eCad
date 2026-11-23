# eCad (Swift)

A Swift/AppKit rewrite of Octopus eCad, the 2002–2006 Objective-C schematic
editor. The original source is in `../eCad` (svn rev 258). `../zCad` is an older
CVS copy with a half-finished SSE port, and `../xCad` is an empty template.
All three are left untouched.

Open `eCad.xcodeproj` and press Run. It needs macOS 14 or later and has no
dependencies.

## What carried over
- Primitives: text on an arc, line, rectangle, 2 and 3 point circles, 2 and 3 point arcs, Bézier curve, pin
- Hover highlight, click, shift/⌘-click and rubber-band selection, dragging parts or control points
- Snapping to the 10 mm grid on release (hold ⌥ for 1 mm), arrow-key nudges
- Rotate 45°, flip, outline/solid, group/ungroup, line width and colour
- Multiple pages as bottom tabs, a navy A3 sheet with alignment dots, zoom and pinch-zoom
- Parts library sidebar (the old drawer): Design ▸ Save as Library Part…, then drag a part onto the sheet to place it

## Part details
Select a part and press ⌥⌘I (or double-click it) for the details panel:
reference (prefix + number, "Q?" until annotated), name, value, footprint,
manufacturer, description, datasheet, extra fields, and a pin table
(number, name, type). Checkboxes choose which fields show as labels on the
sheet. Design ▸ Annotate Parts numbers everything; File ▸ Export Bill of
Materials… writes a CSV.

A starter library is in `../Library-eCad` (made by
`Tools/make_starter_library.py`); point the library sidebar's Folder… at it.
The `.part` files in the old `../Library` are empty RTF placeholders from 2002.

## Editing text
Double-click a text, net label, pin name or number, or a part's reference,
value or name label to edit it right on the sheet (Return or click away to
save, Esc to cancel). Typing "R12" or "R?" on a reference sets prefix and
number. Labels always read left to right, or bottom to top when vertical,
however a part is rotated.

## Library parts

The sheet doubles as the part editor: draw a symbol, select it and choose
**Design ▸ Save as Library Part…** (⌥⌘S). It is saved in the library folder,
and the selection is replaced with a copy that refers to the library file.
Parts placed from the library sidebar are linked the same way, and remember
their position, rotation and flip.

To change a part, select it and choose **Explode Part** (⇧⌘G). Edit the pieces,
then either **Group** (⌘G) to put the part back as it was linked, or **Save as
Library Part…** to update the library file (or save it under a new name). If
other copies of that part are in the drawing, you are offered to update them
too. **Update from Library** redraws the selected linked parts (or all of them)
from the library; each copy keeps its place, reference number and value.

## Wiring
Press W (or the Wire tool) and click from point to point; wires route at
right angles on the grid and finish on a pin or another wire, on a
double-click, or with Return. Backspace removes the last corner, Esc cancels,
Esc again leaves wire mode. Wire ends snap to nearby pins, net labels and
wire corners before the grid. Wires that meet end to end merge, and
overlapping or duplicate pieces join; click a segment and press Delete to
remove just that segment. Drag the middle of a lone wire's segment to
slide it (neighbours stretch, connected ends keep a short leg, branching wires
follow); use the arrow keys to move a whole wire. Parts snap by their first pin so pins stay on the
grid; Rotate turns 90° about a grid point (⌥⌘R for 45°). Wires connect where a corner or end lands on a
pin, wire or net label (plain crossings don't connect); junction dots appear
where three or more meet. Net labels name a net, and labels with the same
name connect across pages. Moving a part drags its wire ends along.
Selecting a wire highlights its net and lists its pins in the details panel;
File ▸ Export Netlist… writes the connections out.

Net labels come in several styles, chosen in the inspector (⌥⌘I) when one is
selected: Label, Power Bar, Power Arrow, Ground, Signal Ground and Chassis
Ground. Every style names its net, and the name is edited the same way.

## New
- Real documents (`.ecad`: minified JSON, gzip-compressed; `gunzip -c file.ecad` shows it) with autosave and versions, undo/redo, cut/copy/paste. Plain-JSON files from before compression still open. Library parts (`.ecadpart`) use the same format.
- Printing (white paper, light ink printed black)
- Double-click text or a pin to edit it
