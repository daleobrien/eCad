# Outline plan (O1–O7)

A board's shape done properly: holes cut in it, corners added and taken
away, curved edges, and a shape brought in from a mechanical drawing (DXF).
O1 and O2 are done; what each step did is in the progress log.

## What was wrong before it

The first two are put right by O2.

- **A cut-out is lost in manufacture.** A hole in an imported KiCad board
  comes in as a keep-out named "Cut-out" (`jobs/kicad/board/mod.rs`), and the
  edge Gerber writes only `board.outline` (`Job::edge`,
  `jobs/gerber/manufacturing.rs`). The board would be made without the hole.
- **It's also too close.** A keep-out lets copper within 0.01 mm
  (`KEEPOUT_ROOM`). A milled edge needs the fab's `edge` gap, 0.2 mm at JLCPCB.
- **The outline is only straight lines.** Its corners can be dragged, but not
  added, deleted or typed. An imported arc becomes lines up to 0.05 mm off it
  (`ARC_TOLERANCE`), in the Gerber too.

## The shape of it

### What's saved (drawing revision 17)

Two fields on `Board`, each left out of the file when empty:

- **`cutouts`**: each has an `id`, an optional `name`, an `outline`, an
  optional `shape` and an `extra`.
- **`shape`**: the outline with its curves. A list of corners, `[x, y]`, or
  `[x, y, bend]` where the side to the next corner is an arc. `bend` is the
  tangent of a quarter of the arc's angle, positive anticlockwise: 0 is
  straight and 1 is half a circle. DXF uses the same number. It stays right
  when a shape is moved, turned or scaled evenly.

**`outline` stays, as straight lines.** It's the shape flattened to within
0.01 mm, so what reads it today needs no change for curves, and an older eCad
shows and makes very nearly the right board.

**If the two disagree, `outline` wins.** An older eCad may have changed
`outline` and kept a stale `shape`. So `shape` counts only when it flattens to
`outline`, much as a laid route counts only while it matches its
`fingerprint`. Changes go through one method that sets both.

It's a revision, not a version: nothing changes meaning. An older eCad keeps
cut-outs but doesn't show or make them. It already says, on opening a newer
file, that there are things it doesn't show.

### How the code sees it

- `Board::area()` is a `BoardShape` (`base/board_shape.rs`): the outline and
  the holes, with `sides()`, `contains(p)` and `distance_to_edge(p)`.
- `Board::edge_paths()` (`data/board_edge.rs`) is each loop as an `ArcPath`,
  for the Gerber and the screen.

About 40 places read `board.outline` directly. They fall into three groups:

| Who | Change |
| --- | --- |
| Checks, finishes, nudges, references | `Board::area()`, a `BoardShape` |
| Routers | the same, in place of the outline they're handed |
| Size, cost, view from below | none: they want the outline's bounds |

**Why routers take the holes with the outline.** This plan first had them as
an item in the copper index, like keep-outs. But `clear_of_edge` lets a pad
that's nearer the edge than the fab likes be reached, and the index can't.
Handed the two together, every router treats a hole's edge as the board's.

## Steps

Each ends with `make check`, a progress-log entry and a commit.

### O1: the format

- [x] `Cutout`, `shape`, flattening, and the methods above.
- [x] Move the readers in the first two rows of the table to them.
- [x] Revision 17: fixture, `format.rs` tests, `file-formats.md`. Test a stale
  `shape`, and a file with neither field.
- The text form needed nothing, and the visual diff has only parts and nets.

**Gate:** nothing looks or routes differently. Copper on `quick` is the same
to the byte.

### O2: cut-outs that are real (fixes the bug)

- [x] The edge Gerber writes every loop.
- [x] Pours, tracks, vias and the finishes (rounded corners, teardrops,
  expanded tracks) keep the fab's `edge` gap from a cut-out. A pad nearer
  than that can still be reached, as at the outline now.
- [x] Design Check: a pad or track in a cut-out is off the board; copper too
  near one is *near the edge*; a cut-out that crosses the outline or another
  is an error.
- [x] KiCad import makes cut-outs. Drawn on the board, in the eval's pictures
  and in the examples'.
- [x] **Old drawings:** a keep-out named "Cut-out" on every layer gets a Design
  Check warning with the fix *Make it a cut-out*. It isn't changed by itself,
  as it may be a keep-out someone named.

**Gate:** boards with no cut-outs route the same to the byte. Those with them
are compared on `core`, and KiCad's DRC finds no new faults. First count how
many corpus boards have one; if `core` has few, add small cases.

### O3: drawing cut-outs

- [ ] **Tools ▸ Draw Cut-out**, and in Cmd-K: click corners as for a keep-out,
  or drag out a circle. `Tool::Outline`'s `keepout: bool` becomes one of pour,
  keep-out or cut-out.
- [ ] Pick, drag, name and delete one, with a card of its own, and its turn in
  clicking through.
- [ ] *Make it a cut-out* on a keep-out's card too.

A part's courtyard may cross a cut-out: a connector in a notch, or an LED
shining through. Only auto-place keeps parts out of them.

### O4: corners

For the outline and for cut-outs, by the same code:

- [ ] With an edge selected, a faint handle in the middle of each side: drag it
  to make a corner there.
- [ ] Click a corner to pick it; **Delete** takes it away. A loop keeps at least
  three corners, or two if it's curved.
- [ ] An **Edge** card: the picked corner's X and Y to type, and a **Corners**
  list, folded, as a track has.
- [ ] Refuse a change that makes a loop cross itself, and say why.

Adding, moving and deleting go in core, as the server will use them (O7).

### O5: curves

- [ ] In the Edge card, a picked side is **Straight** or **Arc**, with its
  radius. An arc's middle handle bends it instead of adding a corner.
- [ ] **Round** on a picked corner takes a radius; on the whole edge it rounds
  every corner. It makes an arc that meets both sides smoothly.
- [ ] True arcs in the edge Gerber. An arc over half a turn is cut in two, as
  `ArcPath::arc` does now.
- [ ] KiCad import keeps arcs as arcs.
- [ ] Changing width or height keeps rounded corners round: a plain or rounded
  rectangle moves its sides, and isn't stretched.

**Gate:** importing arcs at 0.01 mm gives more, shorter sides than 0.05 mm.
Time Route on the curviest corpus boards. If it's over 5% slower, use a
coarser flattening for routing only.

### O6: DXF

- [ ] **File ▸ Import ▸ Board Outline (DXF)…** replaces the outline and
  cut-outs as one undo. Parts, tracks and pours stay where they are.
- [ ] Reads text DXF: lines, arcs, circles, polylines (with their bends),
  ellipses, splines, and blocks placed by `INSERT`. Ellipses and splines
  become straight sides within 0.01 mm. Binary DXF is refused with a reason.
- [ ] Joins pieces as the KiCad importer does (`outline::join`), changed to
  keep arcs and shared by both. The largest loop is the outline; loops
  inside it are cut-outs.
- [ ] Units from the file (`$INSUNITS`). If it gives none, ask: mm or inches,
  showing the size each would make.
- [ ] If several layers have closed loops, ask which to use.
- [ ] The new outline's lower left goes where the old one's was. Say what was
  left out, and what is now off the board.
- [ ] Works in a browser, through `file_dialogs.rs` and `disk`.

Our own reader, in `jobs/dxf/`, rather than a crate: what's needed is a small
part of the format, and the web build stays small. Test files are drawn by us
or exported by us from FreeCAD, LibreCAD, Fusion and Inkscape, as each writes
DXF its own way.

### O7: the server, and closing

- [ ] Commands to set the outline, add, change and delete a cut-out, and import
  a DXF. `reading.rs` gives the shape as well as the bounds.
- [ ] `using.md`, `server.md`, the spec, and the roadmap's Later list. An
  example board with a rounded outline and a slot.
- [ ] Look at the Gerbers in a viewer that isn't ours, and in a fab's own
  preview if you upload them.
- [ ] Delete this plan.

## Order

O1 and O2 come first because O2 fixes a board made wrong. After that, O3 and
O4 can go in either order, O5 needs O4's Edge card, and O6 needs O2 for the
holes and O5 to keep its arcs. Stopping after any step leaves something whole.

## Risks

- **Routing changes by accident.** Held by the byte-for-byte gates in O1 and O2.
- **Parts that reach over an edge.** A USB socket's pads can sit nearer a slot
  than the fab's gap. The allowance `clear_of_edge` makes must work for
  cut-outs too, or those pads can't be routed. Give it a case of its own.
- **Crossing and touching loops.** Every way in (drag, typing, DXF, server)
  uses one check in core.
- **Slots too narrow to mill.** Design Check warns below JLCPCB's 1 mm and
  PCBWay's 0.8 mm (`Fab::least_cut`). A custom fab has none to go by yet.

## Not in this plan

- DXF export, or DXF onto silkscreen or copper.
- Plated cut-outs and castellated edges.
- Curved pours and keep-outs; adding corners to them (O4's code would suit).
- V-scores, tabs and panels.
- More than one board in a drawing.
