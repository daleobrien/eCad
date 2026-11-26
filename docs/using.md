# Using eCad

The sheet is both the schematic editor and the part editor: draw shapes,
pins and wires on it, group them into parts, and save parts to the library.

## Drawing and moving

- The toolbar and **Design ▸ Place** add text (straight or on an arc), lines,
  rectangles, 2 and 3 point circles and arcs, Bézier curves, pins, wires and
  net labels.
- Click, shift/⌘-click or drag a box to select. Drag a part to move it; it
  moves in 10 mm grid steps (hold ⌥ for 1 mm), so pins stay on the grid.
  Blue rings show which pins will connect where you drop.
- Drag a handle to reshape. Wire and pin ends snap to nearby pins and wire
  corners first, then the grid.
- ⌘R rotates 90° (⌥⌘R 45°), Flip mirrors, Outline/Solid fills shapes, and the
  toolbar sets line width and colour. Arrow keys nudge.
- ⌘G groups, ⇧⌘G explodes a part into its pieces.
- Pages are tabs along the bottom (**Page** menu). Pinch or use the toolbar to zoom.
- **Page ▸ Sheet Size** makes every page A4, A3 (the default), A2, A1 or A0,
  all landscape, or a custom size in millimetres. Parts stay where they are, so
  a bigger sheet adds room on the right and at the top; it can be undone.

## Part details

Select a part and press ⌥⌘I, or double-click it, for the details panel:
reference (prefix + number, "Q?" until annotated), name, value, footprint,
manufacturer, description, datasheet, extra fields, and a pin table
(number, name, type). Checkboxes choose which fields show as labels on the
sheet. New parts, placed or pasted, get the next free number for their
prefix (U1, U2, R1…); **Design ▸ Annotate Parts** numbers any left as "R?", and
**File ▸ Export Bill of Materials…** writes a CSV.

## Editing text

Double-click a text, net label, pin name or number, or a part's reference,
value or name label to edit it right on the sheet (Return or click away to
save, Esc to cancel). Typing "R12" or "R?" on a reference sets prefix and
number. Labels always read left to right, or bottom to top when vertical,
however a part is rotated.

## Wiring

Press W (or the Wire tool) and click from point to point. Wires route at
right angles on the grid and finish on a pin or another wire, on a
double-click, or with Return. Backspace removes the last corner, Esc cancels,
Esc again leaves wire mode.

- Wires connect where a corner or end lands on a pin, wire or net label;
  plain crossings don't connect. Junction dots appear where three or more meet.
- Wires that meet end to end merge, and overlapping pieces join. Click a
  segment and press Delete to remove just that segment.
- Drag the middle of a wire segment to slide it; neighbours stretch and
  connected ends keep a short leg.
- Moving a part drags its wire ends along. Pulling a part or net label away
  from a pin it touches lays a wire between them.
- Selecting a wire highlights its net and lists its pins in the details panel.
  **File ▸ Export Netlist…** writes the connections out.

## Checking a design

**Design ▸ Check Design** (⇧⌘E) opens a small panel listing problems, and
rings each one on the sheet in red (errors) or orange (warnings); click a line
to go to it. While the panel is open it checks again after every edit. It
looks for:

- pins that aren't connected, or are the only pin on their net
- a net driven by two or more output pins
- power pins on a net with no power or ground symbol and no output pin
- reference numbers used twice, or still "R?"
- wire ends and net labels that touch nothing

To leave a pin open on purpose, point at it and press Q (or
**Design ▸ Mark Pin Not Connected**): it gets an ✕ and the check skips it.
Press Q again to clear it. Pins typed "Not Connected" in the pin table are
skipped too.

## Net labels

Net labels name a net, and labels with the same name connect across pages.
In the details panel a net label has just a **Net Name** and a **Style**:
Label, Power Bar, Power Arrow, Ground, Signal Ground or Chassis Ground. A
single label rotates about the point where it connects.

## Title block and export

Every page has a title block in its bottom-right corner: title, page name,
revision, date, who drew it, and "Sheet n of m". Double-click it, or choose
**File ▸ Title Block…** (⌥⌘T), to fill it in; an empty title or date shows
the file name and today's date.

**File ▸ Export PDF…** (⌥⌘E) writes every page into one PDF at full size (A3),
and **File ▸ Export PNG…** writes the current page as a picture at 10 pixels
per millimetre. Both look like a print: white paper, black ink, no grid.

## Laying out the board in KiCad

Until eCad has its own PCB editor, **File ▸ Export KiCad Netlist…** writes a
`.net` file for KiCad's PCB editor (**File ▸ Import ▸ Netlist**). It lists
every numbered part with its value, footprint, datasheet and fields, and every
net with its pins (number, name and type). Parts still "R?" are numbered first
if you agree.

Footprints from the starter library are turned into KiCad names: `0402` on a
resistor becomes `Resistor_SMD:R_0402_1005Metric`, `SOT-23` becomes
`Package_TO_SOT_SMD:SOT-23`, `PinHeader_1x04_P2.54mm` becomes
`Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical`, and so on. A
footprint written as `Library:Name` is passed through as it is, and anything
else (the crystals, the nRF54L15) is left for you to assign in KiCad.

## The PCB (first steps)

The PCB sits on a schematic sheet, in a board area: a tinted panel with a
dashed frame. **Page ▸ Insert PCB** (⌥⌘B) puts it in clear space to the right
of the schematic (widening the sheet if needed): a board outline (80 × 50 mm
to start) drawn 2:1 on its own 0.5 mm grid, with every part's footprint lined
up to the right of the board. Drag any blank part of the panel to move the
area on the sheet.

Clicking a blank part of the panel selects the area and shows its size in the
details panel on the right: the board area's width and height (the whole
panel, in board millimetres) and the scale it is drawn at (1:1 to 10:1).
Clicking the PCB itself, inside the board outline, selects the PCB instead:
the panel then shows the PCB's width and height, the width of new tracks, the
clearance and the board's make-up (2 or 4 copper layers, thickness, copper
weight, solder mask colour and surface finish). **Page ▸ PCB Settings…**
selects the PCB and opens its panel. The make-up goes into a
`-fabrication.txt` note with the manufacturing files. A 4-layer board adds
Inner 1 (green) and Inner 2 (purple) for tracks and fills (an inner layer
filled with GND makes a ground plane); going back to 2 layers removes what was
on the inner ones.

The toolbar follows what you're working on: the schematic toolbar has the
drawing and editing tools; clicking into the PCB swaps in the PCB toolbar,
with Route, Via, the layer control, Rotate, Other Side, Delete, Ground Fill,
Update PCB and PCB Settings. Tools that don't apply to the selection are
greyed out. Each toolbar can be customised on its own (right-click it and
choose Customize Toolbar…) and keeps its own layout.

The **Via** tool (or **Page ▸ Place Vias**) drops a via wherever you click,
snapped like a track corner, until you press Esc. A drawing has one PCB; other pages stay
ordinary schematic pages.

The board can be any shape. Drag a corner (the small blue squares) to move
it, drag anywhere along an edge to add a corner there, and double-click a
corner to remove it. The box grows to fit.

Inside the box, drag footprints onto the board; they move in 0.5 mm steps (⌥
for 0.1 mm), R or ⌘R turns them 90°, and the arrow keys nudge. Thin blue
ratsnest lines join the pads of each net by the shortest route.

A part finds its footprint by its Footprint field, in the library's
`Footprints` folder (`0603` → `Footprints/0603.ecadfoot`; a KiCad-style
`Library:Name` looks up `Name`). `make footprints` builds the starter set:
chip sizes 0201 to 2512, SOD-123, SOD-323, SOT-23, TO-220, QFN-48, 2.54 mm
and 1.27 mm pin headers, JST PH, screw terminals, the 6 × 6 mm and 3 × 4 mm
tactile switches, slide and toggle switches, the 2016 and 2012 crystals and
the 6.3 mm radial capacitor: one for every part in the starter library. **Page ▸ Update PCB from Schematic** (⌥⌘U) adds
footprints for new parts and removes those of deleted ones; parts with no
footprint found are listed. **Page ▸ Remove PCB** takes it off.

### Routing

Click in the PCB, then press **W** to route. Click on a pad (or anywhere) to
start a track, click to add corners (tracks run straight, then at 45°), and
click a pad to finish, or press Return or double-click. The **PCB Layer**
control in the toolbar (or **Page ▸ Route on Top Layer** ⌥⌘1 / **Route on
Bottom Layer** ⌥⌘2, or **L**) picks the layer new tracks go on: top (red) or
bottom (blue); the other layer's tracks are shown faintly while you work in
the PCB. While routing, **V** drops a via and carries on on the other layer. Backspace removes the last corner, Esc
cancels the track, Esc again stops routing. Click a track or via (away from
footprints) to select it, and Delete removes it. New tracks use the track width in the PCB's
settings (0.25 mm to start), with the clearance between copper (0.2 mm).

Double-click a footprint, track or via to open the details panel on it. For a
footprint it shows the footprint name (changing it changes the part's
Footprint field too), the side it sits on (**Bottom** mirrors it, puts its
surface-mount pads on the bottom copper and its outline in grey), its rotation
and its position; for tracks, the layer and width; for vias, the size and
drill. With several selected, the changes apply to all of them.

The ratsnest only shows connections still to route. **Check Design** also
checks the PCB: copper of different nets closer than the clearance, nets with
connections still to route, footprints off the board, and tracks running off
it.

### Ground fill

**Page ▸ Add Ground Fill…** floods the whole board with copper on one net
(GND to start) on the bottom, top or both layers. It keeps the clearance away
from copper of every other net, and joins the pads of its own net, so their
ratsnest lines go. **Page ▸ Remove Ground Fill** takes it away. The fill
covers the whole board; islands cut off by tracks aren't removed yet.

### Making the board

**File ▸ Export Manufacturing Files…** makes a folder with:

| File | What it is |
| ---- | ---------- |
| `-F_Cu.gbr`, `-In1_Cu.gbr`, `-In2_Cu.gbr`, `-B_Cu.gbr` | Copper for each layer (inner ones on 4-layer boards), with the fills |
| `-F_Mask.gbr`, `-B_Mask.gbr` | Solder mask openings over the pads (vias stay covered) |
| `-F_Paste.gbr`, `-B_Paste.gbr` | Solder paste for the surface-mount pads (bottom only if parts are there) |
| `-F_SilkS.gbr`, `-B_SilkS.gbr` | Silkscreen: footprint outlines and references (bottom mirrored) |
| `-Edge_Cuts.gbr` | The board shape |
| `.drl` | Excellon drill file for pad holes and vias |
| `-gerbers.zip` | All of the above, ready to upload to a board maker |
| `-fabrication.txt` | Size, layers, thickness, copper weight, mask colour, finish, smallest track and clearance |
| `-positions.csv`, `-bom.csv` | Pick-and-place positions and a bill of materials in JLCPCB's layout; give a part an `LCSC` field to fill in its part number |

Gerbers are X2 with millimetre coordinates; the silkscreen carries the
footprint outlines and each part's reference, and rounded pads keep their
rounded corners. Look the files over in a Gerber viewer before ordering.

## Importing from KiCad

**File ▸ Import KiCad Schematic…** opens a KiCad 6 or later `.kicad_sch` as a
new drawing: the symbols (with reference, value, footprint, datasheet and
other fields), wires, net labels, text, no-connect flags (as ✕ on the pin) and
the title block. Power and ground symbols become the matching net label
styles. KiCad's 2.54 mm grid is scaled up to eCad's 10 mm grid, so an A4 KiCad
page becomes a sheet of about 1169 × 827 mm. Buses, hierarchical sheets,
images and drawn boxes or circles are left out, and the import says how many.
A symbol with several units (a quad op-amp) comes in as one part per unit.

**File ▸ Import KiCad Footprints…** adds KiCad footprints to the library's
`Footprints` folder: pick `.kicad_mod` files, or whole `.pretty` folders such
as the ones in KiCad's footprint library. Footprints are real size, so they
come in 1:1 with their pads (shape, size, rotation, drill) and the F.SilkS
silkscreen; pads named with letters (an exposed pad called "EP") become pad 0,
with no net. A footprint is used by giving a part's Footprint field its name,
or the KiCad `Library:Name` form a KiCad schematic already carries.

**File ▸ Import KiCad Symbols…** adds the symbols of one or more `.kicad_sym`
libraries to the parts library, in `KiCad/<library name>/`, one file per
symbol (or per unit). Power symbols are skipped, since net labels do that job.

## Files

Drawings (`.ecad`) and library parts (`.ecadpart`) are minified JSON,
gzip-compressed; `gunzip -c file.ecad` shows one. Plain-JSON files from
before compression still open. There is autosave and versions, undo and
redo, cut, copy and paste, and printing (light ink prints black).

**Edit ▸ Find…** (⌘F) goes to a part by reference (`U1`), a net by name
(`SDA`: its wires and labels are selected), or parts by value or name
(`100nF`).

Run `make git-diff` once in a clone and `git diff` shows changes to `.ecad`,
`.ecadpart` and `.ecadfoot` files as pretty-printed JSON. The GitHub workflow
in `.github/workflows/build.yml` builds the app on every push.
