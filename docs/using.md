# Using eCad

The sheet is the schematic editor; a PCB, when a page has one, sits on the sheet
as a tinted board panel. Library parts come from the Library activity and get the next
free reference (U1, U2, R1…).

eCad reopens the drawing you used last (or the file named on the command line).
A drawing opened from Finder, the Dock or `open -a eCad.app file.ecad` opens
instead.

Each file has a window of its own, however it's opened: **Open…**, Open Recent,
an example, or (on macOS) Finder while eCad is running. A new, empty drawing
nothing's been done to gives its window to the file instead, and a file that's
open already comes to the front. A new window is set off a little from the one
in front, where the system lets eCad place it (Wayland doesn't). In a browser there's
one window, and each drawing takes the last one's place.

The window and the drawing are set in Inter, and pins in JetBrains Mono, both
built into the app.

## The toolbar

One row along the top, as in the Swift app. There are two layouts: the
**schematic** toolbar, and the **PCB** toolbar, shown when the focus is on the board (see the focus chip below).

- Schematic: the left-panel and Properties toggles at either end; the place tools
  (text, line, rectangle, circles, arcs, curve, pin, **wire**, net label) and
  **Not Connected** (`no-connect`);
  **Rotate, Flip, Outline/Solid, Group, Explode**; the **line width**, the
  **line style** and the **colour** well (click either for a pop-up); then **zoom out / in** and **fit**.
- PCB: the **copper layer** for new tracks with **View from Below**; **Route**, **Via** (place vias; while routing, drop one),
  **Pour**, **text** on the board; the footprint pad and drawing tools, **Rotate**, **Other Side**
  and **Delete** tracks and vias. The layers and the board's settings are in the Layers
  activity (**La**).

At the right end, a **focus chip** shows which layout you have: `(Board: Top)`
with the active layer, or `(Schematic)`. Click it to switch by hand; going back
to the schematic puts away routing, the pour, via and footprint tools and the
board selection. It is hidden when the drawing has no board.

Focus is **Board** while you route, draw a pour, place a via, use a footprint tool, have a board item selected or have last clicked the board; otherwise it is **Schematic**. You switch it by clicking the chip, by choosing an activity that suits the other side (its tooltip in the activity bar names the side), or by running a Cmd-K command for the other side. Activities and palettes follow the focus (see Panels and activities below).

Buttons grey out when they don't apply. Rest the pointer on a button for its
name and a line on what it does; the same goes for the layers in the Layers activity, the pin types and the fields of a part's details. VoiceOver reads
the toolbar's buttons and the cards' small icon buttons by the same name and
can press them. A layout can be changed by listing
item names, one per line (`space` and `flexible-space` too), in
`toolbar-schematic.txt` or `toolbar-pcb.txt` in eCad's state folder; a
Customise Toolbar sheet is planned.

## Getting around

- **Two-finger scroll pans** the sheet; **⌘-scroll zooms** around the pointer.
  A middle-button drag pans too.
- The toolbar's **− / +** zoom and **Fit** button (or **0**): Fit zooms to the
  selection if something is selected (on the PCB, to the selected footprints,
  tracks and vias), otherwise to everything drawn on the sheet, leaving out the
  border and title block. Press it again to go back.
  The window remembers its size and position between launches.
- Sheets are tabs along the bottom, as in a spreadsheet: click a tab to show
  its sheet, **double-click** it to rename it in place (**Enter** keeps the
  name, **Esc** cancels; names must be unique), and press **+** to add a sheet
  after the one shown. **Right-click** a tab for Rename, Insert Sheet, Delete
  Sheet, Move Left, Move Right and Move PCB to This Sheet; ⌘Z undoes any of them. Each sheet keeps its own
  zoom and pan while the drawing is open, so switching back shows it as you left
  it (a sheet not yet viewed starts fitted to the window). A net label whose
  name is also used on another sheet is drawn as a flag automatically.
- A drawing **opens fitted to the window**: every sheet shows all that's drawn on
  it, without the title block, whatever the zoom was when it was last closed. An
  empty sheet shows whole.
- The **view is saved with the drawing**: the page, which panels
  are open, which library folders are folded, and the selected parts all come
  back when you reopen the file. Pan, zoom or select something and it is
  autosaved like an edit.

## The library

The **Library** activity in the left panel (its **Li** button in the activity bar) has a switch
at the top between **Parts** and **Footprints**, each with its count, which
stays in view as the list scrolls. The magnifier beside it (or **⌥⌘F**) opens
a search box: the list shows only the items that hold every word
typed, in any order and ignoring case, with the matches lit and their folders
open. Footprints are searched by name and folder; parts by their name, folder, value,
description and maker, so `bluetooth` finds the XIAO boards.

To place a resistor, capacitor or inductor of any value, type the value:
`4.7k 0603` puts a 0603 resistor of 4.7kΩ at the top of the list, ready to
drag out with its value filled in. Without a size, each size there is comes
up, 0805 first, and those on legs too. Values can be written `4k7`, `4.7k`, `10R`, `100n`, `0.1uF`
or `10 uH`. A value ending in just p, n or u is a capacitor, unless you add
`inductor`; a number with no letter isn't taken as a value.

In the search box, Enter or a click elsewhere leaves the search in place;
**Esc**, the ✕ or the magnifier again closes it. The library's folder is named quietly at
the foot (hover for its full path); its pencil, or **File ▸ Library
Folder…**, picks another folder, remembered between launches. **File ▸ Show
Library Folder** shows it in Finder. Both
lists show their folders as a tree; click a folder to fold it away or open it. Every row starts
with a small drawing (a part's symbol, or a footprint's pads and silkscreen on
solder mask) and ends with a pencil that opens it for editing (see below).
Part rows show the part's name without the `.ecadpart` extension, then
quietly what it is; footprint rows show the footprint's name. The top-level categories start folded
in a drawing that has not been viewed before, and the folded folders are
remembered with the drawing. **Drag a part onto the sheet** to place it: the
part's symbol follows the pointer at its real size, snapped to the grid, and
dropping places it just where it is shown, with the next free reference. Clicking a row does not place
anything.

A **multi-unit part** (a dual op amp, a quad gate) has one row, marked with
its number of units. Dragging it places one unit at a time — A, B, C… — and
the units share one reference (`U1A`, `U1B`…) and one footprint. Once every
unit is placed, the next drag starts the next reference. Units move, wire and
edit on their own; the reference, value and footprint are shared, so changing
one unit changes them all, in Properties or by double-clicking a
label on the sheet (a unit's reference label edits the shared reference,
without its letter). On the PCB the units are one component: one
footprint and one line in the BOM.

## Selecting and moving

- Click to select a part; **shift/⌘-click** toggles; drag empty space to
  band-select. Selected parts get a halo, hovered ones an outline.
- Drag a part to move it in grid steps (**⌥** for fine steps); drag a
  control-point handle to reshape it.
- Wiring stays connected as you drag: a wire ending on a dragged pin or net
  label stretches with it, bending to keep right angles, unless other parts or
  wires join the leg it would bend (a bus others tap into), in which case the
  wire stays and a new right-angled wire is laid to the pin; two pins that were
  touching get a wire laid between them when pulled apart; and a pin dropped
  just short of a pin, label or wire corner snaps onto it. The wires are
  tidied when you let go.
- **R** rotates 90°, **F** flips, **L** toggles a filled outline, and the arrow
  keys nudge by the grid (with ⌥, 1 mm), the wiring staying connected as in a
  drag. The toolbar's line width and colour restyle the selection (and
  set the ink for new items).
- **Group** joins the selected parts into one; **Explode** splits a group back
  into the parts it was made from, so grouping and ungrouping is reversible
  (moving, turning or restyling the group carries through, and the parts'
  board placements are kept and put back when ungrouped). A part in its own right still explodes
  into its primitives, which remember the part, so grouping all of them again
  restores it (reference, details and library link).
- **Making a part:** select some drawing (lines, shapes, pins, text) and
  **Group** it; Properties then offers **Make Part**, which gives the
  group a reference (the next free U), value, footprint and the other details,
  all editable there.
- **Save Part…** in the schematic toolbar (the same button as the PCB's Save
  Footprint…) saves the selection to the library as a new `.ecadpart`: it
  groups the selection if it's more than one part, gives it a part's details
  if it has none, and asks where to save it (starting in the library folder).
  Saved inside the library, it appears in the Library activity, and the part on the
  sheet becomes a copy of it. The saved part sits on its first pin (or first
  point), on the grid, and has no number of its own.
- **Pin types:** a lone pin's details, and the **Pins** list in a part's
  details, choose each pin's type from a drop-down — Passive, Input, Output,
  Bidirectional, Power, Ground, Open Collector or Not Connected, each with its
  icon. The list shows just the icon (hover for the name); the drop-down shows
  both. The design check uses them. A pin with no type counts as passive, and
  KiCad power inputs named like a ground (GND, AGND, VSS…) come in as Ground.
- **Pin tables:** copy a table of pins from a datasheet or a spreadsheet —
  a row each with the pin's number, name and (if given) type, split by tabs,
  commas or spaces, with or without a row of headings — then run **File ▸ New Part from
  Pin Table…** (or **⌘K**). Properties lists the pins it found (types
  it guessed from the names, such as GND or VCC, are lighter) and any lines it
  couldn't read; **Paste** reads the clipboard again, and **Place** puts the
  new part, a box with power and inputs down the left and outputs down the
  right, in the middle of the view. In a part's open **Pins** list, **Copy
  Table** copies its pins as a table (number, name, type) to paste into a
  spreadsheet, and **Paste Table** renames and retypes its pins by number
  from a table on the clipboard (one undo). For a multi-unit part both work
  on every unit's pins. Tables to try are in
  [pin-table-examples.md](pin-table-examples.md).
- **Pins left open:** with the **Not Connected** tool (a pin crossed out, next
  to the drawing tools) on, click a pin's free end to put a ✕ on it, and click
  again to take it off. Esc or Select puts the tool away. A lone pin's details
  have the same choice under **Connection**. The design check doesn't report a
  marked pin as unconnected, but warns if one is wired. The ✕ stays on a copy
  of a library part when the library part is updated. (A saved toolbar layout
  needs `no-connect` added to it.)
- **One part at a time:** changing a part's details, pin types or footprint
  in Properties changes only that part, never the library or other
  copies of it. To change the library's part, edit it from the Library activity (see below): saving that redraws its copies.
- **⌘A** select all, **⌘C/X/V** copy, cut and paste,
  **⌘Z** / **⇧⌘Z** undo and redo.
- **From one drawing to another:** copy parts, wires and labels on a sheet in
  one window and paste them in another. They land where they were on the first
  sheet, or in the middle of the view if that's out of sight. A reference the
  drawing has already is changed for the next free one, and a message says
  which; pasted in the drawing it was copied from, a part keeps its reference.
  The footprints the parts use come too, unless the drawing has its own by
  that name, which it keeps (a message says if they differ). A net label joins
  the net of that name. The nets' classes and colours, the board's layout and
  tracks, and blocks aren't copied. What's copied goes on the system's
  clipboard as text, in place of what was there.
- The **History** activity (**Hi** in the activity bar, or **Edit ▸ History…**) shows the changes you've made: a scrubber with a mark per step of the undo history (up to 200, or fewer for a very large board),
  oldest at the left. Click a mark, or **Oldest**, **Earlier**, **Later**
  and **Latest**, to see the design as it was then; what that step changed
  is described underneath ("R1: moved"). Editing from an earlier step
  branches off: the later steps are kept as a **branch** (the last five),
  listed with where they left from, and **Return** brings a branch's last
  step back as a new step. When the drawing's file is in git, its recent
  commits are listed as **Saved versions**; **Open** brings one in as a
  step to carry on from (⌘Z goes back). History lasts while the drawing is
  open.

## Drawing

The toolbar places a **text, line, rectangle, 2- or 3-point circle
and arc, Bézier curve, pin or net label**: click its button and the new item
follows the pointer at its real size on the sheet, like a part dragged from
the library, until you click to drop it just where it is shown (snapped to
the grid). **Esc** (or clicking the button again) cancels. New items
use the current width, line style and colour.

**Hold down the Aa button**, or right-click it, to choose the kind of text it
places: **Straight**, or **Curved** round a circle. A plain click places the
kind chosen last. To change text already on the sheet, select it and use
**Shape** in its details; its words stay where they are. Text placed this way
is part of the sheet, even over the board: it isn't printed on the board. The
PCB toolbar has an Aa button of its own for that (see Text on the board).

The **line style** control (beside the width) sets lines and shapes solid,
**dashed**, **dotted** or **dash-dot**, for new items and the selection. The
dashes scale with the line width. Wires, pins and text are always solid. SVG
export keeps the style.

## Wiring

Press **W** (or the Wire tool) and click from corner to corner; wires run at
right angles and snap to nearby pins, net labels and wire corners, then to the
grid. Clicking a pin, label or wire finishes the wire, as do a double-click and
**Return**. **Backspace** removes the
last corner; **Esc** cancels the wire, then **Esc** again leaves wire mode.

**Pin to pin:** without wire mode, press on a pin's end and drag. eCad lays
a wire as you go, on the grid, round part bodies, never through another
pin, label or wire corner (which would join them), never along another
wire, crossing wires only where it must, and with as few corners as it
can. Let go on another pin, a label or a wire and the wire goes in; let go
anywhere else and nothing changes. A wire laid this way is laid again,
round whatever is in the way then, when you move its parts; drag one of
its corners or pieces yourself and it stays where you put it from then on.

**Connect by name:** double-click a pin's free end and type a net name
there; nets with names like it are listed underneath to pick. **Return**
adds a short wire out of the pin and a label with that name, so the pin
joins every other place on that net with no wire across the sheet. The
label looks like the net's others (a ground or power symbol), or a ground
symbol for a name like GND.

- A plain **net label** is a dot where the wire ends with the name after it,
  on the same line, reading away from the wire (labels pointing left or down
  still read left to right or bottom to top). When the same net is labelled
  on another page too, its labels turn into **flags** — a tag pointing at the
  wire, sized to a 5 mm step so a column of them lines up. Power and ground
  symbols are unchanged. To change a label into a symbol (or back), select it
  and pick one under **Symbol** in Properties (hover for its name);
  the net name stays the same. Every symbol hangs off the same side of the
  label, so switching never flips it — rotate the label to point it up.
- Wires connect where a corner or end lands on a pin, wire or net label; plain
  crossings don't connect, and junction dots appear where three or more meet.
  With **Crossings: Hop over** in the sheet's details (click an empty part of
  the sheet), a plain crossing is drawn with the level wire hopping over the
  other in a small arc, on screen and in exports, so it can't be taken for a
  join.
- Wires tidy themselves: those that meet end to end merge (unless something
  else connects there), duplicates and overlapping pieces join, corners in a
  straight run go, and a wire that doubles back or loops loses the stray
  part, unless a pin, net label or other wire meets it.
- Drag a wire to slide the segment under the pointer across (a horizontal
  segment moves up or down, a vertical one sideways); its neighbours stretch
  to follow. A connected end keeps its place with a short leg, wires that end
  on the segment move with it, and pins or labels on it get a new wire to
  where it went, so nothing is disconnected. Drag a corner handle of a
  selected wire to move just that corner.

**Interfaces:** a part's **Interfaces** card lists the sets of its pins that
work together as one interface: I2C (SDA, SCL), SPI (SCK, MOSI, MISO, CS),
UART (TX, RX, RTS, CTS), USB (D+, D−), CAN, JTAG, SWD, or a kind of your
own. Ports its pin names suggest (`PB7/I2C1_SDA/USART1_RX`, or a sensor's
`SDI`, `SDO`, `SCK`, `~CS`) are offered with **Add**; an MCU pin with
several functions can be in several ports. Each port has **Connect to**
buttons for the same kind of port on every other part: a click joins the
two parts' pins role by role, SDA to SDA but TX to RX (and RTS to CTS), by
name, with a stub and label at each pin, on the net either pin is on
already or a new one named for the port and role (`I2C1_SDA`). Connecting
a third part to the first joins it to the same nets. What a connection did
is said under the card, with any role one side has and the other doesn't,
or pins already on two different nets (left alone). Design Check warns
when two parts' interface pins share a net in roles that don't meet: SDA
on SCL, or TX on TX.

**Datasheet:** a part's **Datasheet** card holds what its datasheet says
matters around it, one fact a line, typed or pasted (several lines at
once) into its box, with the datasheet line it comes from after `|`:

- `100nF on VDD within 2mm | Table 8.1`: a capacitor of about that value
  (half to double) from each VDD pin's net to ground. Pins are numbers or
  names, and a name means every pin called that (`PB7/SDA` answers to
  `SDA`), so two VDD pins on one rail want two capacitors.
- `load 12pF on XIN, XOUT`: a crystal's load capacitor from each pin to
  ground.
- `pull-up 10k on RESET`, `pull-down on BOOT0`: a resistor to a supply, or
  to ground (the value is optional).
- `max 3.6V on PA0` (or `rated -0.3..3.6V on PA0`): the most a pin takes.
- `supply 1.8..3.6V on VDD`: the range a supply pin works over.

Values take the usual prefixes (`100n`, `0.1µF`, `4k7`). A line that can't
be read is said under the card, and the others are still added; each fact
has **Remove**. Design Check then warns of a need not met and flags a pin
on a net above its rating, or a supply pin on a rail outside its range
(the net's voltage from its properties or its name, `+3V3`), each ending
with the datasheet line it comes from.

A need not met (decoupling, load capacitors, pulls) comes with its fix: a capacitor or resistor of the value
asked for, already wired by name (its top to the pin's net, its bottom to
ground, or for a pull-up to the rail the part's own supply pins are on),
standing beside the pin clear of what's on the sheet. **Show** (or a click
on the problem) puts it on the sheet as a ghost: **Return** adds it, **Esc**
leaves it, and the fix's own link (**Add 100nF**) adds it straight away.
Typing something else meanwhile (a title, say) leaves the ghost there, unless
the problem's gone. A
pin on a net with no name gets a label naming it for the part and pin
(`U1_NRST`). Added parts are numbered by Annotate as usual. Facts saved with a library part
reach copies placed before them.

**Buses:** press **B** (or the Bus tool) and click from corner to corner as
for a wire; finishing it asks for its name, which says what it carries:
`D[0..7]` for D0 to D7 (`A[3:0]` counts down), a list such as `SDA, SCL`,
a group such as `I2C{SDA, SCL}` (its members), or a mix. Double-click a bus
to rename it. A bus joins nothing itself: draw a wire from it (wires snap to
it and finish on it) and give that wire a net label naming the member it
carries, and the member joins everything else of that name. Hover a bus to
see its members, which leave it on this sheet and which don't. Design Check
warns about a wire leaving a bus with a net the bus doesn't carry, or with
no net name at all.

## Editing text

A part's reference is drawn bold and its value, name and footprint labels a
lighter grey beside it, so the reference reads first; pin names and numbers
are monospaced. SVG export draws them the same way.

Double-click a text, net label, pin name or number, or a part's reference or
value to edit it in place (**Return** or a click away saves, **Esc** cancels).
**Drag a part's reference, value, name or footprint label** to move just
that label (in 1 mm steps, **⌥** for free); drag anywhere else on the part to
move the whole part. Typing "R12" or "R?" on a reference sets its prefix and number. Double-click
a pin's number or name to edit that one.

In the panels' cards (a part's details, Placement, the Board settings, a
footprint's, track's, via's or pad's numbers, Arrange, the title block and the rest),
**Tab** keeps what you typed and moves to the next field down, with its text
selected so typing replaces it; **⇧Tab** goes back up. From the last field it
wraps round to the first. (While routing on the board, **Tab** still lays the
route.)

Every editable box (labels on the sheet, the panel fields, the title block,
the sheet tabs and Find) shows a blinking caret. **Click** in the text
to put the caret there, **drag** or **shift-click** to select, **double-click**
to select a word and **triple-click** to select it all. **← / →** move the caret,
**⌥← / ⌥→** (Alt on Linux) by a word, **⌘← / ⌘→** or **Home / End** to the
start or end of the line, and with **⇧** they select as they go; **⌘A**
selects everything. **⌘C**, **⌘X** and **⌘V** copy, cut and paste (pasting or
typing replaces the selection), and **Backspace** and **Delete** remove the
selection or the character before or after the caret (**⌥Backspace** the word
before).

## Panels and activities


The window has these parts besides the canvas and the toolbar.

- The **activity bar** down the left edge has a button for each activity,
  labelled with two letters (hover for the name): **Li**brary, **La**yers,
  **Ro**ute, **Ck** (Check), **Po**urs, **Ti**dy, **Va**riants, **Co**st,
  **Ch**anges, **Ca**lculators and **Hi**story. The chosen one is lit;
  click it again to hide or show the left panel. Activities that don't suit
  what you're working on (Route on the schematic, Tidy on the board) say
  which side they're on when you hover: choosing one hands the focus over to that side. With no board in
  the drawing, the board's activities open to say "No PCB on this page."
  Check shows its error count on its button and Route the connections still
  to route.
- The **left panel** shows the chosen activity under a title row
  (`:: ROUTE  [–][↑]`). Each activity has its own body; the list below says what each holds. The toolbar's left-panel button, or the title row's **–**, hides it.
- **Activities.** Each activity's body holds these cards; the section named is where its features are described:
  - **Library**: the parts and footprints list (The library).
  - **Layers**: how the board's layers look, which show, and the board's
    settings (The PCB).
  - **Route**: the **Options** card (every choice, as rows of icons: What, Stop after, May change, Looks, When done, Track angles, Engine, Push aside, Vias in pads, and Show: Bundle, Congestion, New router), the **Actions** card (an icon for each of Route, Improve, Re-route to match, Swap all, Sketch, Paint layer, Trim Dead Copper, Shorten Tracks, Fix faulty and Select none, there when there's something for it; hover one for its name; a number on its corner is how many it would do; and how a run is going), the Connections card (what's left to route, Lengths, Swaps, Nudges) and Swaps to review (The PCB, Pin and gate swaps).
  - **Check**: the list of problems and the Rules card (Checking a design, Net properties and rules).
  - **Pours**: the copper pours and the picked one's settings (The PCB).
  - **Tidy**: the Tidy Sheet card and Annotate Parts (Tidying a sheet, Numbering parts).
  - **Variants**: the Variants card and the BOM (Variants).
  - **Cost**: the Cost and lead time card (The PCB).
  - **Changes**: the Changes card from File ▸ Compare With… (Files and autosave).
  - **Calculators**: the Calculator card for the one selected part (Live values).
  - **History**: the steps you've made, branches and saved versions (Selecting and moving).
- **Command palette (⌘K):** **View ▸ Command Palette…**, or ⌘K, opens a box
  over the canvas. Type to filter: letters in order are enough (`rta` finds
  Route, as chosen in the card), and the name's start, a word's start and the menu or activity
  it belongs to all count. **↑ ↓** pick, **Return** runs, **Esc** or a click
  outside closes. It lists every menu action, **Show <activity> palette**
  for each activity, and the buttons of the ones that matter (Route, as chosen in the card,
  Suggest routes, Fix faulty routes, Sketch a route, Paint layer, Run Design
  Check, Draw pour outline). Commands that suit the side you're on come
  first; one for the other side says "other side" and switches the focus
  before it runs. With nothing typed, the last eight you ran come first
  (kept in `recent-commands.txt` in the state folder). The menus are eCad,
  File (Export and Import are submenus), Edit and View: there is no **Tools** menu. The four KiCad imports moved to **File ▸ Import**, New
  Part from Pin Table… and Upgrade Files… to **File**, and Annotate Parts…
  and Tidy Sheet…, Route Tracks, Add Copper Pour, Draw Keep-out Area,
  Draw Cut-out and Delete All Tracks and Vias… to **Edit**. Trim Dead Copper and Shorten
  Tracks are icons in the Route activity's **Actions** card. All of them are commands too, under the group *Tools*. View has the palette, zoom, the left panel, Properties and the
  mini-toolbar. There is no Help menu yet.
- **Floating palettes**: any activity can float over the canvas, several
  at once. Click **↑** in the left panel's title row to float its activity
  beside the panel, or drag the title row out past the panel's right edge
  to tear it off where you let go; the panel goes away while its activity
  floats (the left-panel button brings it back with another activity). A
  palette's header reads `:: ROUTE  [–][↓][×]`: drag the header to move it,
  drag the corner at its bottom right to resize it, **–** rolls it up to
  its header (**+** rolls it down again), **↓** docks it back in the left
  panel, and **×** closes it. Dropping a palette on the left panel or the
  activity bar docks it too. Clicking a palette brings it to the front; a
  floating activity's button in the activity bar is outlined, and clicking
  it brings the palette forward, rolled down. Palettes stay within reach
  when the window shrinks.
- **Mini-toolbar**: a small row of buttons floats just above whatever you
  have selected (below it when there's no room above), kept inside the
  canvas. When you pick something by clicking it (a long track
  especially), the row sits just above the click instead, clear of the
  cursor, and stays by that spot as you pan or zoom; a selection made any
  other way (a rubber band, Select All, Find, undo) keeps the row above
  the selection. A lone track has **Re-route**, **Width** and **Delete**; a pad
  you picked has **Route** (the connections left from it) and **Tab**
  (route from it to the nearest pad of its net); a footprint on the board
  has **Rotate**, **Flip** and **Show in schematic**; a part in the
  schematic has **Rotate**, **Replace** (opens Find and Replace) and **Show
  on board**; a wire has **Net name** and **Delete**. Each does what the
  same button, key or Properties box does, so it's there when Properties
  is closed or far away. The row hides while you drag, while a tool is on
  (routing, pour, keep-out, via, footprint tools, Sketch and Paint, wires,
  placing a shape) and while Cmd-K is open. To turn it off, use **View ▸
  Show or Hide Mini-toolbar** (or the same command in ⌘K); the choice is
  remembered in `mini-toolbar.txt` in the state folder.
- **Parking and remembered layouts**: when the focus changes, floating
  palettes that don't suit the new side (Route and Layers on the schematic,
  Tidy on the board) park: each becomes a small dashed tab, such as
  `Route 22`, along the canvas's top edge, and its button in the activity
  bar gets a dashed outline. Click a tab to show the palette for now; it
  parks again the next time the focus changes to a side it doesn't suit.
  Going back to the side it suits brings it back where it was, rolled up
  if it was. The one in the left panel doesn't park. Each side keeps its
  own layout, remembered between launches (`workspace-schematic.txt` and
  `workspace-board.txt` in the state folder); a missing file means
  everything docked.
- The **Properties** panel on the right (the button at the toolbar's right
  end) shows the details of whatever you last clicked, on the side the
  focus is on. Clicking a part, on the sheet or a footprint on the board,
  opens it if it was closed. The tabs it once had are gone: Check and the
  board's cards are activities now.

Properties:

- **Part or item** — a part's details are a stack of cards. The first has
  its reference (bold) and value, each in a rounded box: click to type in
  place, and typing R12 or R? sets the prefix and number. Boxes are as wide
  as their text, up to the room there is, and longer text ends in … until
  you edit it. Under them is the library part it's a copy of (read-only),
  with "2 of 5" when the drawing has several copies. A multi-unit part also
    shows its unit ("Unit B of 4"). **Change Part…** there puts another library
  part in its place (Changing a part for another, below). The footprint card
  shows a small drawing, its name and pad count: click to choose another. An
  eye at the right of each shows or hides that label on the sheet.
  **Placement**, **Parameters** and **Pins** start folded, with a summary
  on each heading (where the part is and which way it faces; the
  manufacturer; the pin count, and how many can swap). Placement has X and Y to type (the part's
  wires follow), an arrow and angle for which way it faces, and buttons to
  turn it left or right 90° or flip it (lit when flipped). Parameters holds
  the manufacturer, description and datasheet, with a button to open a
  datasheet that's a web link or the full path of a PDF; the **Numbers** and
  **Names** eyes on Pins show or hide all the pin numbers or names. For a lone
  line, shape, curve, text,
  pin, net label or wire it shows that item instead: its points (or a
  rectangle's position and size, a circle's centre and radius), width, text,
  pin number, length and angle, each editable by clicking it, plus its line
  style, colour and fill. With nothing selected (click the bare sheet, or
  double-click it to open the panel) it shows the sheet: a line counting
  its parts and the drawing's nets (and the board's size, layers, tracks and
  vias, if there is one), its page and size, and the title block fields,
  editable here or in place on the sheet.
- **Changing a part for another** — **Change Part…** in a part's first card, or
  from ⌘K with the part selected, turns the Library activity into a chooser.
  Search or scroll, then click a part, or press **↑** or **↓**, to see its
  symbol and what the change would do. **Change**, **Enter** or a double-click
  makes it, as one undo step; **Cancel** or **Esc** leaves the part as it was.
  - It keeps its reference, place and turn, its swap sets and not-connected
    marks, and stays paired with the part on its back. A resistor, capacitor
    or the like keeps its value too. The symbol, name, footprint and datasheet
    come from the new part. One of another kind (a U for a J) takes the next
    free number of that kind.
  - Pins are matched by name, and by number where they have no names or the
    two parts share none. Wires and swap sets go with their pin, wherever it
    is on the new part. Where there's no room for the wires, net labels join
    them instead.
  - Pins the new part doesn't have are listed before you change it: those with
    wires, which are left unconnected, and those that leave their swap sets.
  - Tracks on the board stay where they are, so route again any that no longer
    reach a pad.
  - It says why when it can't: a part of several units has to be changed for
    one with as many, and a symbol that would join or cut nets where it stands
    is refused. Move the part to a clearer spot and try again.
- **Several parts** — select more than one (shift- or ⌘-click, or drag a
  box) to see their details together, headed with how many and their
  references ("5 parts · R1–R5"). Each field shows the value they share, or
  *Mixed* when they differ; type into one and press **Enter** to set it for
  all of them (one ⌘Z undoes it), and a field you don't touch stays as it was
  for each. The index isn't offered, since they'd all get the same
  reference. **Footprint** chooses one for all of them in the Library activity. A label shown by only some of them is shown off; clicking it shows
  it on all of them, and again hides it on all.
  - **Arrange**, folded away at the foot, lays them out: a **Row**, a
    **Column** or a **Grid** so many **Across** (typed below), filling each
    row **Across** or each column **Down** first, spaced by a **Gap** (edge to
    edge) or a **Pitch** (start to start, whatever their sizes), in
    **Reference** order (R1, R2 … R10) or the order they stand in now
    (**Place**: top to bottom, then left to right), from the top-left of where
    they are. A sketch below shows the result to scale, each symbol or
    footprint drawn with its reference, and the spacing across (above) and
    down (at the left) marked on it: click a measurement to type a new one.
    While Arrange is open the drawing itself shows each part faintly where it
    would go, with a dashed line from where it is now. Each part keeps its size;
    on the schematic it moves by whole grid steps and its wires stretch to
    follow. One ⌘Z puts them back.
- **Several footprints** — select more than one on the PCB to see them
  together ("4 footprints · SW1–SW4"): their **Footprint**, chosen for all in the
  Library activity, their **Side** (neither raised when they differ; pick one
  for all), their **Rotation** (or *Mixed*; type a number of degrees for all),
  whether they're locked (**Moving**), which **Labels** show, and **Arrange**, as above, which starts at a 19.05 mm
  pitch for key switches. Tracks don't follow footprints that move.
- **PCB** — shown when you click on the board. Clicking the board itself shows
  the same counts (its settings are in the Layers activity); clicking a
  footprint, track or via shows cards for that item. A footprint's is named by
  its reference (**U2**) and has its footprint, **Side**, **Position** (X, then
  Y, in millimetres), **Rotation**, **Moving** and **Labels**. Click a card's heading to
  fold it away. **Moving** is **Free** or **Locked**: a locked one stays where it is when dragged,
  turned or moved with the arrow keys (with others selected, they move
  and it stays), placement nudges never suggest moving it, and a
  suggested fix won't move it. Typing its X, Y or rotation still moves
  it. Several footprints can be locked or freed together.
  **Labels** has an eye for the part's **Reference** and, if its footprint has
  a place for it, its **Value**: shut one to leave that label off the board, on
  screen and in the Gerbers. The schematic's labels have eyes of their own.
  With several footprints selected, an eye shows or hides the label on all.

The **Check Connections** button, in a group of its own in the toolbar, opens the **Check** activity in the left panel, which lists the design check's problems (see below).

## Title block

Every page has a title block in its bottom-right corner: title, page name,
revision, date, author/company and "n of m". Click a cell to edit it in place,
or in Properties with nothing selected. An empty title stays empty.

## Checking a design

**Check Connections** lists problems and rings each on the sheet (red errors,
orange warnings); click a line to jump to it. It runs the schematic electrical
rules — unconnected or single-pin nets, outputs fighting, unsupplied power,
ground pins on a net with no ground symbol (a warning) or on a power net (an
error), duplicate or missing references, loose wire ends — and, when the page has a
PCB, the board rules: copper of different nets touching or too close (and a via whose
hole is closer than the fab's hole gap to another via's or a pad's, even of one net: one
would be drilled into the other), copper too near a hole with no copper of its own, or nearer a plated
hole of another net than the fab's rules let it, nets still to route,
parts or tracks off the board (a hole cut in it counts as off it, and so does
a track that crosses one), parts whose courtyards overlap, and
anything inside a keep-out area that it keeps out. A round-cornered or oval
pad is measured to its rounded copper, not to the square round it.

Three more errors are for what the fab can't make, by the board's minimums:

- **Holes too small** to drill, a via's or a pad's.
- **Vias too narrow.** Blind and buried vias aren't checked, as some are
  drilled by laser.
- **Too little copper round a hole.** A via needs less than a part's pad:
  JLCPCB wants 0.05 mm round a via's hole and 0.18 mm round a pad's on two
  layers. A custom fab's **Least ring** is for both.

Vias of one size are one error, and so are one part's pads.

It also warns of things the fab can make, but badly (judged by the board's
fab profile):

- **Acid traps:** a track meeting another track, or running past the edge of a
  pad or via, on one layer at less than a right angle, where etchant pools in
  the wedge (one warning for each joint, pad or via). A wedge covered by
  another pad, a via or a pour of the same net isn't one, nor is a gap that
  opens out within half the track's width, as beside a small round pad.
  eCad fills each one there's room to fill with copper, in an arc, on screen
  and in the Gerbers, so a warning is for one that's too tight. Move the track
  to be rid of it.
- **Slivers:** a piece of a pour thinner than the fab's narrowest track.
- **Silkscreen on pads:** a footprint's silkscreen running over another
  part's pads on its face (one warning per part whose pads it crosses,
  listing them), or your own text over any pad. It isn't printed there, so
  part of it will be missing. A footprint's drawing over its own pads is cut
  round them with no warning, and pads the solder mask covers don't count.
- **Copper near the edge:** a track, pad or via closer to the board's
  outline, or to a hole cut in it, than the fab's edge clearance (0.2 mm at JLCPCB, 0.25 mm at
  PCBWay, or the board's own for a custom fab).
- **Cut-outs too narrow:** a hole cut in the board narrower than the fab's
  smallest mill (1 mm at JLCPCB, 0.8 mm at PCBWay). One that crosses the
  board's outline, or another cut-out, is an error.
- **Pads by bare holes:** a pad's copper too near a hole with no copper of its
  own, its own part's pegs too (0.2 mm at JLCPCB). Moving the part doesn't help
  there, so it's one warning for the footprint, however many parts have it.
  Some makers draw their footprints that tight: waive it if so.
- **Thin solder mask:** too thin a strip of mask between two pads of different
  nets, so solder can run across. JLCPCB prints 0.1 mm, or 0.13 mm in black or
  white and 0.2 mm in thick copper; PCBWay 0.1 mm in green and a little more in
  other colours. A custom fab has no number for it, so it isn't checked.
- **Parts on one spoke:** a single thermal spoke is all that joins a part to a
  power or ground pour. Clear some room round the pad for another, or add a
  track or a via. A chip with several pins on the net isn't warned about.
- **Holes that won't be cut:** an older eCad brought the holes of a KiCad
  board in as keep-out areas named *Cut-out*, and its Gerbers didn't cut them.
  The fix, *Make it a cut-out*, puts a real hole there.

Design Check also runs **as you work**: the activity bar's **Check** button
shows how many errors there are, and the **Check** activity lists the
problems worst first. Each
says why it matters, then:

- **Show** jumps to it (clicking the problem does too). A problem on the
  board also moves the focus to the board and zooms in on the few
  millimetres round it (a closer view is kept).
- A **fix**, where there's an obvious one: *Mark not connected* for a pin
  wired to nothing, *Remove ✕* for a pin marked not connected but wired,
  *Add ground symbol* for ground pins with none, *Annotate* for parts with
  no number, *Widen to … mm* for a track narrower than its rules or the fab,
  *Make it a cut-out* for an older eCad's hole in the board.
  A fix is one undo.
- **Waive…** asks why the problem is fine; type a reason and press Return.
  The problem moves to **Waived** at the bottom of the list with its reason,
  saved in the drawing, so a review sees it rather than it vanishing. *Take
  the waiver off* puts it back. A waiver needs a reason.

Connections still to route are one line, with *Show connections* opening the Connections card in the **Route** activity. While you drag, the list and light hold still
and catch up when you let go.

## Net properties and rules

Select a wire or net label to see its **net card** in Properties: the
net's name (click to rename it; its labels change with it), its **Class**
(Signal, Power, Ground, Clock, High-speed, or one of your own), the most
**Current** it carries and **Voltage** on it, its routing **Priority**, the
net it **Pairs with** (and, once it pairs, the **Pair gap** kept between the
two, over their clearances; either net's will do) and its longest
**Length** and **Shortest** (a net that must arrive with others, such
as a memory bus's). A net with nothing set takes
its class from its symbols and name: a ground symbol or GND makes it Ground,
a power symbol or VCC Power. Properties are kept by net name, so a net needs
one: giving an unnamed net a property puts a net label (NET1, NET2…) on the
wire's end.

Beside current and voltage, in blue, are the **track width** and **gap** the
board will use, worked out from them: the width from IPC-2221's chart (outer
layers, a 10 °C rise, in the board's copper thickness), the gap from its table
for uncoated outer layers, and neither below the class's own or the fab's
minimum. The line under them says where each came from. Click one to set it
by hand; clear it to go back to the worked-out value.

**At pads** says whether its tracks may be narrow where a pad is too tight
for their width (fine-pitch pins, say): **Narrow**, **Full** (never), or
**Class**, which follows the class, and is where it starts. See
[Narrow ends](#narrow-ends).

A **Power** net's card also shows its **Rail**: where it comes from and
what it powers, each part with its current, and the total against what the
source can give (red when it's over, with how many parts don't say). Click a
part to show it; **Use … as the net's current** makes the total the net's
current, so its tracks are worked out wide enough. A rail's voltage comes
from the net, or from its name (+3V3 is 3.3 V, VCC_1V8 1.8 V).

- **Source:** a part whose pin on the rail is an output or named OUT, VOUT
  or VO, or one taking no power from the rail that says what it can supply
  or is a connector or battery (J, P, CN, BT).
- **Loads:** the parts with a power pin on the rail. A regulator on a rail
  draws what its own output rail draws, besides its own, so 12 V → 5 V →
  3.3 V chains add up.
- **Saying what a part draws or gives:** in a part's **Parameters**, the
  **Supply** section has **Draws** and **Can supply** (typed like 15 mA or
  1.5 A). A part on several rails has its figure shared evenly between them
  (marked as an estimate) unless its pins say: a power pin in the **Pins**
  list has its own current box, and once any pin has one, the part's pins
  are counted one by one.
- **Fields:** the Parameters card's **Fields** section lists the part's
  own fields (and those from KiCad); **+** adds one, typed as a name and a
  value, and the bin removes one. All of a part's units share them.

**Net colours**, in the sheet's details (click an empty part of the
sheet), colour wires and net labels so power and signal read at a glance:
**Class** draws power nets red, ground green, clocks purple and high-speed
nets teal (signals stay in ink); **Rail** gives each power rail a colour of
its own. A key under the choice says which colour is which. Selected and
highlighted nets still show their usual colours, and exports stay in ink.

**Theme**, in the sheet's details too, names the schematic's colour theme.
Click it for the others; pointing at one shows a small schematic drawn in it.
Click one to use it. The themes are **eCad** (at first, black on white),
**eCad Dark**, **KiCad**, **Altium**, **EasyEDA**, **LibrePCB** and **Nord**.

- A theme colours each kind of thing: symbols, pins, wires, buses, net
  labels, power symbols, references and so on. Only what's in black, the
  usual ink, takes them. A colour you gave something stays, lightened on a
  dark theme if it would be hard to see.
- With **Net colours** on, nets with no colour of their own are plain ink,
  not the theme's wire colour, so a green wire always means ground.
- It's a setting of eCad's, kept for every drawing (`sheet-theme.txt` in the
  state folder), and apart from the board's **Colours**. The drawing isn't
  changed, and exports stay black on white.

On the PCB, the **Check** activity's **Rules** card:

- **Fab:** JLCPCB, PCBWay or Custom. JLCPCB's minimums follow the board's
  layers and copper thickness (0.1 mm tracks on two layers in 35 µm, 0.09 mm on
  four, 0.16 mm in 70 µm…); PCBWay's are their standard ones. Custom starts
  from the last ones and lets you type each. **Bare hole to copper** is the gap
  round a hole with no copper of its own, a mounting hole say; it's the plated hole's
  until you type one, and a KiCad board brings its own. Tracks, vias and pours all
  keep it. **Hole edge to copper**
  is how near other nets' copper may come to the hole itself of a pad
  or via, whatever the ring round it: it only asks for more room where the ring
  is thin. None until you type one, but a KiCad board brings its own here too.
  **Least ring** makes the vias eCad adds wider where 0.6 mm round a 0.3 mm hole
  is too little: 0.7 mm for a 0.2 mm ring. JLCPCB's and PCBWay's rings are for
  parts' holes, so their boards keep the usual via. These are the least the fab will
  make, not what they recommend: check their capabilities pages before
  ordering.
- **Classes:** each with its track width and gap. The built-in ones follow
  the board's own (supply classes at least 0.5 mm wide); click a value to set
  that class's own (shown bold; empty follows the board again). **+** beside
  Classes adds one of your own, based on Signal: give it a name, a base class
  and, if you like, its own width or gap (empty keeps the base's). The bin
  removes it, and its nets go back to the class they'd take anyway. The net
  card's Class drop-down also has **New Class…**, which makes one based on
  the net's class and puts the net in it.
- **Nets:** every named net with its track width and gap: blue when worked
  out from current or voltage, amber when held up by the fab's minimum,
  bold when set by hand. Hover a value for why; click it to set it.

New tracks start at the width of the net they start on. **Check Connections**
checks each pair of nets at the larger of their gaps, and at least the fab's
gaps between pads, between vias and tracks or pads, and between plated holes and
tracks; a pad or bare hole that came from KiCad with a clearance of its own is
held to that instead of the nets' gaps, wider or narrower. It warns about tracks narrower than their net wants and calls
tracks under the fab's minimum an error.

## Tidying a sheet

The **Tidy** activity (**Ti** in the activity bar, or **Edit ▸ Tidy
Sheet…**) says what tidying this sheet would change, and keeps up as you
edit. While it's open the changes show on the sheet as faint ghosts, before
anything moves:

- **Wires:** a wire joined only at its two ends is laid again, the way a
  pin-to-pin wire is, where that takes fewer corners (wires something else
  joins part-way along are left alone).
- **Symbols:** ground symbols point down and power symbols up.
- **Grid:** a part whose pins are off the grid moves onto it, its wiring
  following as when dragged.
- **Labels:** a part's labels that run into wires or other drawing move
  clear.

Switch any of them off at the top of the card. **Apply** makes the changes
as one undo, and is there when there's something to do. **Annotate Parts…**
goes to the numbering preview (Numbering parts), and says how many parts have
no number yet.

## Where labels go

A part's labels (its reference, value and other fields shown on the sheet)
place themselves: stacked level in a column beside the part, on whichever
side has least in the way — right if it's clear, else above, left or
below. That happens when a part is placed, and when it's rotated or
flipped. After a part is moved its labels stay where they are unless they
now run into a wire or other drawing, when they move clear. A label you
drag yourself stays put until one of those happens again.

## Blocks

A block is a piece of schematic you place again and again, such as a
regulator with its capacitors or an LED with its resistor. Select its parts
and press **Make Block** in the **Block** card under their details: they
become the block's first copy, named *Block 1* and so on. If they're
already placed on the board, the block keeps that layout too: their
placements, and the tracks and vias among them.

Select any part of a copy and the Block card says which block and copy it
is:

- **Place Copy** puts another copy below this one, with the next free
  references (R5, C7…), and lays the block's layout again just to the
  right of the board, ready to move into place.
- **Update Copies** makes the block what this copy is now (values,
  footprints, wiring, parts added or deleted) and brings every other copy
  in step. Each copy keeps its own references and where it was moved to; a
  part taken out of the block leaves every copy, with its board placement.
- **Select Copy** selects all of this copy's parts, to move it as one.
- **Unlink** makes this copy's parts ordinary parts, changed on their own
  from now on.

**Fold** in the Block card shows a copy as one box: the block's name, its
parts' references, and its ports (the names of its net labels), each with
a stub out to the left. It's only shown that way: its parts are all still
there and joined as before, so wire to a port with a label of the same
name. Click the box to pick the whole copy and drag it; double-click it,
or press **Open**, to show its parts again. Each copy folds on its own,
and it's saved with the drawing. Exports and printing show copies open.

A block can have **settings** that choose some of its parts' values for
each copy, such as a regulator's output voltage choosing its feedback
resistor, or an LED's current its resistor. Under the Block card's buttons,
**Add Setting** adds one (click its name to rename it) with a single
choice, *Default*. To add a choice, change the values in a copy, type a
name into **Save as** and press Return: the setting now sets every part
whose value differs from the block's own, and that copy has chosen the new
choice. Click a choice to give the selected copy its values; a new copy
takes the first. **Remove** takes a setting away, and every copy goes back
to the block's own values. A part a setting sets takes its value from the
setting: change it in a copy and save it as a choice, as Update Copies
keeps the block's own value for it.

Each is one undo. A pasted part of a copy is a part of its own. Net labels
in a block connect by name like any other, so a label in two copies is one
net: leave a block's own nets unnamed, and name only the ones it shares
(supplies, inputs and outputs). A copy that's been turned or mirrored is
put back the way the block is drawn when it's updated.

## Variants

Variants are versions of one design that fit different parts, or give some
a different value: a cheaper board without the USB port, a 5 V build. With nothing selected, the **Variants** activity's card adds them (**Add
Variant**), chooses the one shown (or **As drawn**, the design itself),
renames the one chosen (click its name) and removes it.

While a variant is chosen, picking a part shows an **In** *variant* card:
**Fitted** or **Not fitted**, and a **Value** of its own in that variant
(clear it, or type its own value, to take its own again). The units of a
multi-unit part go together. Parts not fitted show faded on the sheet and
board, and value labels show the variant's values. A variant changes
nothing else: every part stays wired and placed.

The BOM (**File ▸ Export ▸ BOM (CSV)**, or **Export BOM (CSV)** in ⌘K) and the manufacturing files' bill of materials
and placement list follow the variant chosen: parts it leaves off are left
out, and its values are used. Each change is one undo, and the variants
and the one chosen are saved with the drawing.

## Live values

Hover a wire or net label to see its net's DC voltage ("MID · 2.50 V
(worked out)"), or a part to see the current through it and its pins'
voltages ("R1 · 0.25 mA, 2.50 V across"; "Q1 · 4.8 mA" with B, C and E).
The values are a DC operating point worked out from the schematic as you
edit:

- Ground symbols, and nets called GND, AGND, VSS, 0V and the like, are
  0 V; a power net with a voltage in its name (+3V3, 5V, VCC_1V8, -12V) is
  held at that.
- Resistors (R) count by their value; inductors and ferrite beads (L, FB)
  as wires; capacitors as open.
- Diodes and LEDs (D, LED) drop 0.7 V (an LED 2 V, or the part's **Vf**
  field) forwards and carry nothing backwards; the anode and cathode are
  their pins named A and K, else pins 2 and 1.
- Bipolar transistors (Q with pins named B, C and E; PNP when the name or
  value says so) drop 0.65 V base to emitter, carry hFE (the **hFE** field,
  else 100) times the base current at the collector, and 0.2 V across when
  saturated.
- A variant's values, and the parts it leaves off, are followed.

Nets that nothing ties to a held voltage show nothing. Anything else (ICs,
MOSFETs, regulators) is left out, so the values suit simple circuits:
dividers, LED resistors, transistor bias.

**Calculators.** A part in a small circuit eCad recognises shows the
circuit's figures in a **Calculator** card in its details, and in its
hover tip, worked out from the values as you change them:

- **Divider** (a net joined by just two resistors, one to ground or both
  to known voltages): its ratio, the voltage out unloaded, its source
  resistance, and with a capacitor from the middle to ground or a rail,
  the cut-off that makes.
- **RC low-pass** (one resistor into a net, capacitors from it to ground
  or a rail) and **RC high-pass** (one capacitor in, a resistor to ground
  or a rail): the cut-off, 1 / (2πRC), and the time constant.
- **LED resistor** (an LED and one resistor alone on the net between
  them): the LED's current from the voltages either side, the power in the
  resistor, and the resistor for 2, 5, 10 and 20 mA, or that there isn't
  enough voltage to light it.

## Pin and gate swaps

Pins that do the same job (an MCU's GPIOs, a connector's spare pins) can
trade places so the board's connections cross less. Pick a part and open its
**Pins** card: the box under **Swap** on each pin has the letter of its set,
or – if it stays put, and pins with the same letter can trade. Click a box to
choose a set or **Stays put**, or **New set** to start another. Then
shift-click another pin's box to put it, and the pins between, in the same
set; power, ground and unconnected pins between are passed over. A grey
letter is a pin that can't trade after all: hover it to see why (it's alone
in its set, or the pin under it on a twin stays put). A two-pin resistor,
capacitor or inductor has no Swap boxes: its ends trade anyway (unless
they're named `+` and `−`, or `A` and `K`). The units of a multi-unit part whose pins have the
same names (the gates of a quad op amp) trade places too.

On the sheet, a pin that can swap is drawn in its set's colour (its line,
number and name), the same as the set's letter in the **Pins** card, also
while its part is picked. There are four colours, used over again from the
fifth set. Only a part's own sets are coloured (not a resistor's ends), and a
twin's pin only when the pin under it can swap too. Point at the end of a
coloured pin and it is lit with a bold ring, and with it the pin under it on
its twin.

With nothing picked on the board, the Connections card lists under
**Swaps** the swaps that would leave fewer connections crossing, or as
few but shorter, and the whole board better (see below), up to five of
them on a line each: "R3 1↔2", with what it gains most in green ("−2
crossings"), and an amber **!** if it deletes tracks; hover it for all of it.
The ⇄ button makes it, as one undo, and the board's connections follow.

On the sheet the two pins trade nets, and the part stays as it's drawn:

- A pin with a net label of its own keeps its wire, and the two labels
  trade names. Nothing moves.
- A pin wired straight to other parts is cut free and gets a net label,
  and so does the wire it was cut from. A net with no name is given one
  (NET1, NET2…).
- A pin joined to nothing gets a label, and the other is left open.

Two ends that look the same (a resistor's, capacitor's or inductor's, or a
switch's with its pin numbers hidden) trade their numbers instead, so no
labels are added, and a gate swap trades the two units; there the wiring
stays where it is. Pins drawn touching another part's, with no wire
between, can't swap.

Those figures are by straight lines, and once routed again the board can
come out worse. So before a swap is listed it's tried in the background on
a copy of the board: where it deletes tracks, what it opens is routed
again, every engine every way, and the whole board must be better for it
(rules broken, then connections open, then length, vias and bends). One
that wouldn't be isn't shown. The list fills in as they're checked
("Checking 3 of 10…", and "…" on the tab), starting again when the board changes; when none
passes it says so. **Swap all**, in the **Actions** card, is still there then: several swaps
together can help where none does on its own.

**Swap all** makes the best swap, works the connections out again, and
goes on until none is left that helps, as one undo; the card then says how
many it made and what they did ("Made 9 swaps: 37 crossings to 18, 1387 mm
to 1376."). Where swaps delete tracks, it routes what they open again,
every engine every way, and keeps that only if the whole board is better
for it (rules broken, then connections open, then length, vias and
bends): all of them together, or else one at a time. Tracks drawn or
changed by hand stay, so a swap that would delete those may still be
listed when it's done. While it works, the Swaps tab opens and shows how
far it's got: the swap it's on is highlighted, and those it's done with
drop off the top. All are highlighted while it routes a whole round
together. **Stop** stands where Swap all was, and leaves the board as it
was. What came of it is said under the buttons for a few seconds, also when
nothing was better. It's in Cmd-K too.

A pad that's already routed can swap too. Tracks have no net of their
own, so a track left on a pad that moved would join two nets: the swap
deletes each run of tracks and vias from a moved pad up to the next pad
that stays, and its row says so ("deletes 2 tracks · 1 via"). Copper
that reaches no other pad (a stub, the vias joining a twin's pad to the
pad under it) stays, on the pad's new net; so does a pour, whose fill
follows the net. Such a swap is scored as though those pins were
unrouted before it and after. Beside its ⇄ is a Route button: it makes
the swap, deletes the same copper and lays the routes the swap was
checked with, all as one undo, so you get the board that was found to be
better. Swaps are listed by crossings undone first, then by
what they delete, least first.

Each swap made is listed in **Swaps to review**, with nothing selected on the sheet or the
board, until you press its ✓ (Reviewed) or **All reviewed**; a twins'
swap is one row. A part whose pins were renumbered by a swap (as every swap
once did) keeps them so when it's redrawn from the library.

**Twins.** Two parts back to back, one on each face with their pads lying
on one another (a module on top and its copy flipped under it, each
switch wired to a pin of one and the pin of the other under it), are
twins. A twin's pins swap only together with the twin's pins under them,
so the two stay lined up: a swap reads "U1: swap pins 4 (D3) and 15
(D11), U2: swap pins 11 (D10) and 22 (D18)", and each part's swap is
listed in Swaps to review. eCad works twins out from the board: two parts on
opposite faces with two or more surface pads lying on one another, each on
one pad of the other. The top of the **Pins** card then has a check box,
**Swap together with U2**, once either has pins that swap. It starts ticked;
clear it and each part's pins swap on their own. Ticked again, a part with no
sets is given ones matching its twin's. While it's ticked, choosing a pin's
set there gives the twin the pins under that set too, leaving out any whose
pin underneath isn't in the set: put all of a module's GPIOs in one set and a
GPIO lying on a power pin never swaps. Vias joining a twin's pads to the pads
under them don't stop a swap.

## Numbering parts

**Edit ▸ Annotate Parts…**, or the button in the **Tidy** activity, opens a
preview there before anything changes. **Fill gaps** numbers only the parts with none (R?), each
the lowest number free for its prefix; **Renumber all** numbers every part
afresh, sheet by sheet, in rows from the top and left to right along each
row. The list shows each change (R? → R3, with the sheet when there are
several); click a line to show that part. **Apply** makes the changes (one
undo puts them back); **Cancel** leaves everything as it was. Both go back to
the Tidy Sheet card. References never
change on their own. The units of a multi-unit part are one part here: they
are numbered once, together.

## Finding

**Edit ▸ Find…** (**⌘F**) jumps to a part by reference (U1, or U1B for one
unit of a multi-unit part) or to a net by name
(switches page, selects it and centres it).

**Edit ▸ Find and Replace…** (**⇧⌘F**) opens a card in Properties:
type what to find and what to put in its place, and choose where to look —
part **Values**, **References** and **Nets** (net labels, on every sheet) —
and whether to **Match case** or only match the **Whole field**. The list
below shows every change as you type (10k → 4k7, with the sheet when there
are several); click a line to show that part. **Replace All** makes the
changes (one undo puts them back); **Cancel** leaves everything as it was. A
reference that wouldn't read as one afterwards is left alone. A multi-unit
part's reference and value are listed once and change on all its units.

## Files and autosave

Open a drawing with **File ▸ Open…** (**⌘O**) or by passing a path on the
command line; **Save** (**⌘S**) and **Save As…** (**⇧⌘S**). **File ▸ Open
Recent** lists the ten most recently opened or saved drawings, most recent
first; repeated file names also show their folder, and **Clear Menu** empties
the list. Edits are **autosaved** about a second after you stop, for drawings
that have a file path.

New Drawing, the KiCad drawing imports, closing the window and Quit (and, in a
browser, Open, Open Recent and an example) first save a drawing that has a file. For anything they can't save (a
drawing with no file yet, a library part you're editing, a file something else
has changed) they ask: **Save**, **Don't Save** or **Cancel**.

If a drawing can't be saved or a file can't be opened, written or imported, a
red bar along the bottom says why. **OK** puts it away; one about saving goes by
itself once the drawing is saved, which is tried again after each change. How an
import went shows there too, for a few seconds.

The recent list is remembered between launches (in `recent.txt` in
`~/Library/Application Support/eCad` on macOS, or `~/.local/state/ecad` on
Linux), alongside the saved window position.

Shortcuts use ⌘ on macOS and Ctrl on Linux.

If something else changes the drawing's file while it's open (Claude through
[the server](server.md), another window, a version control checkout), a bar
along the bottom says so, and autosave waits. **Reload** shows the file as it
is now; Undo goes back to what you had. **Keep Mine** writes your drawing over
it. Save does nothing until you pick one; Save As still saves a copy. Until
then your latest changes are only in the window.

Saves (including autosaves) write a temporary file beside the drawing and
rename it into place, so a crash mid-save never leaves a half-written file.

Files are a small versioned envelope around gzip-compressed JSON with snake_case
keys. Older files (the old Swift format) are migrated on load; files newer than
the app are refused with a message. The saved body also carries the view (page,
zoom and pan, open panels, folded library folders, selection); the zoom and pan
aren't used on opening, which fits each sheet to the window. A drawing without
a saved view opens with sensible defaults.

Parts that look the same, such as a keyboard's switches, are saved once:
each copy keeps only where it sits, its turn in degrees, whether it's
flipped, and what's its own (its labels' places, its marks, swapped pins).
Copies turned to any angle or flipped share one drawing in the file, linked
to the library or not. This makes the text form much smaller (36Keys': 422
KB to 294 KB) and nothing about the drawing changes. A drawing saved so is
file version 3, which an eCad from before it refuses rather than opens
with empty parts; older drawings open as before.

To keep a drawing under version control (git), use **File ▸ Save as Text
(for Version Control)**: it's saved, and from then on autosaved, as
readable JSON rather than compressed, in a fixed order with one setting
per line and each point on one line, so a diff shows just what changed
(moving a part changes its offset's line). It opens like any drawing and
is saved as text again; **File ▸ Save Compressed** goes back. The view
(zoom, pan, selection) is saved too, so those few lines change as you
look around.

**File ▸ Compare With…** shows what changed since another version. The **Changes** activity (its card in the left panel) lists the last commits
that changed the drawing's file (when it's in a git repository; either
form, compressed or text, works) and **Another File…**. Choose one to
compare the drawing as it is now with it:

- Parts added, removed or changed are listed by sheet and reference, with
  what changed ("R1: value 10k → 4k7, moved", "U2: redrawn", "sheet Power
  → Main"); nets with the pins that joined or left them ("VIN: R2.1 left"),
  added, removed or renamed. Parts are matched by their identity, so a part
  renumbered reads as changed, not removed and added.
- On the sheet, changed parts are boxed in amber and added ones in green;
  a removed part is drawn faintly in red where it was; changed nets' wires
  and labels turn amber, added ones green.
- Click a change, or **Previous** / **Next**, to go to it (its sheet,
  centred, the part selected). The list follows your edits; **Done**
  closes it.

### Examples

**File ▸ Examples…** shows finished boards to open, take apart and make your
own. Type to find one, by its name or what's in it (`555`, `sensor`); **↑ ↓**
and **Enter**, or a click, open it. It opens as a copy of your own with no file
yet, so the example itself never changes. The list comes from the web, so there
can be new ones without a new eCad. A few come with eCad, and are what's shown
when the web can't be reached. **Not built yet** means nobody has made that
board for real: check it before you order one. One that **Needs a newer eCad**
can't be opened until you update.

## Exports

Under **File ▸ Export**:

- **BOM (CSV)** — components grouped by part, value and footprint with their
  references and quantities.
- **KiCad Netlist** — a KiCad `(version D)` netlist of components and pin nodes.
- **SVG** — the current page as a standalone vector file.
- **PDF** — every sheet, one to a page at its real size, as vectors, with
  the title block filled in. It uses the standard PDF fonts (Helvetica and
  Courier), so nothing is embedded; Ω is written "Ohm", as those fonts lack
  it.
- **Manufacturing Files…** — for a PCB, all in one zip, ready to send to the
  board maker: Gerber copper (per layer, with
  the pours exactly as filled), solder mask, paste, silkscreen (outlines
  and the footprints' text, as the board view shows it, mirrored on the
  bottom) and board edge; an Excellon drill file; positions and BOM
  CSVs; and a fabrication note. Silkscreen is left off wherever the solder
  mask is open and for 0.1 mm round it, so none is printed on a pad's bare
  copper even if the print is a little out of line. Circles and arcs on the silkscreen, and the
  corners of round-cornered pads, are true arcs rather than short lines, and
  filled shapes are filled. The BOM gives the LCSC numbers JLCPCB orders by:
  a part's own **LCSC** number if it has one, or else one eCad knows for a
  common value or part (1 % resistors, capacitors rated 16 V or more). Check
  them before ordering; the rest are blank (see Ordering in
  [`library.md`](library.md)). For assembly, take the positions and BOM CSVs
  out of the zip if the board maker asks for them on their own. Mounting holes
  and test points aren't listed.
- **Board (STEP)…** — for a PCB, the bare board as a solid, to fit a case round
  in a mechanical CAD such as Fusion or FreeCAD. It has the board's outline,
  cut-outs and thickness, and its pads' holes and slots, with true curves.
  Parts, copper, silkscreen and vias aren't in it. It sits where the Gerbers
  have it, its bottom at zero height. Where holes run into each other or over
  the board's edge, curves there are cut as short straight sides, and a
  message says so.
- **KiCad Board…** — for a PCB, a `.kicad_pcb` to go on with in KiCad 9 or
  later: the board's edge and cut-outs, its parts with their nets, labels and
  fields, tracks (rounded corners as arcs), vias, pours filled as eCad fills
  them, keep-outs and text. Parts with no footprint in the library, teardrops
  and expanded copper are left out. The schematic isn't in it: see **KiCad
  Netlist**.
  - A `.kicad_pro` is saved beside it with the board's rules: the fab's
    minimums, the net classes, and which net is in which. Keep the two
    together, with the same name. One that's there already is left as it is,
    and a message says so. On the web, both come in a zip.
  - A net with a width or gap of its own gets a class of its own ("Power 2").
    KiCad has one least gap for all copper, one from every hole and one least
    ring, so the least of eCad's is written for each.
  - eCad takes a part's pads with the same number as joined inside it (a push
    button's pairs). KiCad doesn't, so it may show them still to be joined.

**File ▸ Print…** (**⌘P**) opens the drawing as a PDF in Preview (or the
system's PDF viewer), ready to print with its Print command.

(PNG export isn't available yet.)

## The PCB

A page can hold a board, drawn as a tinted panel on the sheet; drag any blank
part of the panel to move it, and use the PCB details to change its scale,
size and number of copper layers: 1, 2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 28 or
32, picked with **‹ ›**. Only counts that keep every track and copper fill on
a layer are offered. The toolbar's layer button is a small picture of the
board edge-on, with the layer you're working on thick and named; it turns over
with **View from Below**. With two layers, a click goes to the other one; with
more, it opens a list of them. Hold the button, or right-click it, for the list
on any board (the mark in its corner stands for it), and let go over a layer or
click it. **Page Up** picks the top and
**Page Down** the bottom; while routing, **L** steps through the layers. A via swaps to the layer at the same
depth from the other side.

To put the board on another sheet, **right-click** that sheet's tab and choose
**Move PCB to This Sheet**. It lands at the same place on the sheet, with its
parts, tracks and pours as they were; the schematic stays where it is. A drawing
has one board, so it's greyed out on the sheet that has it.

The **Cost** activity's **Cost and lead time** card gives a rough idea of what the
board as it stands costs to make and how many days it takes, relative to
a basic board (two layers, up to 100 × 100 mm, ordinary drills and
tracks, 35 µm copper: ×1.0, 2–3 days). It lists what raises it (more
layers, a bigger board, drills under 0.3 mm, tracks under 0.127 mm, blind
or buried vias, thicker copper), what two layers more would be, and, from
four layers, two fewer if it still routes. It isn't a quote: check the fab's prices before ordering.

Every choice in eCad — a track's layer, a footprint's
side, line style, fill, net symbol, a part's labels and pin names and the
layer count — uses
the same control: a grey strip with the chosen option raised in white.

- **View from Below** (beside the layer button in the PCB toolbar) shows the board
  as seen from underneath: mirrored left to right, with the bottom copper
  nearest. The view moves with it, so the part of the board you were looking
  at stays in the middle. Everything still works the same way; press it again
  to look from above. It only changes the view, not the board. You work on
  the face you're looking at: Top becomes Bottom, and a drawing layer the same
  one of the other face. A layer inside the board stays, and so does the layer
  of a route, pour or shape you're half way through. Picking a layer never
  turns the board over. Each layer keeps its colour; **From below** in the
  View card has them turn over with the board instead.
- Silkscreen goes under the pads the solder mask leaves bare, any part's, as
  it isn't printed on them. The Gerbers leave a small gap round them too, which isn't shown here.
- Each footprint's silkscreen is drawn on the face it lands on: solid on the
  face you're looking at, fainter on the far one. Its lines have round ends
  and corners, as they're printed. A reversible footprint shows
  its front drawing on one face and its back drawing on the other. The
  reference sits where the footprint puts it. If it doesn't say, it's in the
  middle, or beside the part where a bare pad or a hole would cut it: above,
  below, right or left, wherever is clear of other parts, their text and the
  board's edge. It's printed in the same place. Text on the bottom face reads backwards from above, as it's made,
  and the right way round when you look from below. Each footprint's **Fab** outline, **Courtyard** and **Notes** (user
  layers) are off until you show them in the Layers card (below).
- **Layers** is an activity: its **La** button in the activity bar opens it in
  the left panel. It has three cards, and
  each folds away with a click on its name: **View**, how the layers are
  drawn; **Layers**, which show and which you're working on; and **Board**,
  what's set once for the board. Rest the pointer on a picture to see what
  it does.
- The **Layers** card, folded, names the layer you're working on
  and has a coloured dot for each layer that shows (a hidden layer has none),
  under its name when there are many;
  click a dot to work on that layer. Unfolded it lists
  the board's layers in four groups — **Front** (top copper, then the front's
  silkscreen, courtyard, fab and notes), **Inner** (the inner copper, if any),
  **Back** (bottom copper and the back's drawing layers) and **Board** (its
  edge, the drilled holes and the ratsnest). Click a group's name to fold it
  away; its eye hides or shows all of its layers at once.
  - Each layer has its colour and an eye. Click a layer to work on it: new
    tracks go on a copper layer, new footprint drawing on a drawing layer
    (the same choice as the toolbar's layer button, **L**, and the drawing
    tools' layer and face). It's drawn in front, from either side: its
    pours, tracks and pads over all the other layers', so solid, opaque pours
    hide what's under them just as they do from its own side. A click picks
    what's in front first. Through-hole pads and vias are always on top. With
    a route going, picking another copper layer takes the route there by a via
    at its last corner.
  - An eye hides or shows its layer; **⌥-click** an eye to show only that
    layer (the Board group stays), and ⌥-click it again to put back what
    showed before.
  - A pad shows while its copper does (a through-hole pad while any copper
    does), and its hole while Holes does. The drawing remembers what's shown
    and the Others setting.
- The **View** card has a row for each choice, in the board's own colours.
  None of it changes the board.
  - **Others** sets how the layers you aren't working on look: **Show** (as
    they are), **Dim** (faded), **Grey** or **Hide**. In Grey the layer
    you're working on is the only one in colour, and the others are easier
    to follow than dimmed; vias and through-hole pads keep their colour, as
    they're on your layer too. An eCad from before Grey shows it as Dim.
    The Board group is never changed that way.
  - **Copper** is see-through (at first), each layer letting the copper
    under it show, or opaque, the nearest copper hiding what's under it, as
    on a real board. It's a setting of eCad's, kept for every drawing
    (`layer-look.txt` in the state folder); Cmd-K has it too.
  - **From below** sets the colours when you look from below: each layer
    keeps its own (at first), so the back is blue from either side, or they
    turn over with the board, so the nearest copper is always red. It's kept as
    Copper is, and is in Cmd-K as *Keep Layer Colours when Flipped*.
- **Colours**, in the View card, names the board's colour theme. Click it
  for the others; pointing at one shows what it's like, on a small board with pads, tracks and silkscreen on
  both faces, inner tracks, vias and pours. Click one to use it. The themes
  are **eCad** (at first), **KiCad**, **Altium**, **EasyEDA**, **LibrePCB**
  and **Nord**, a soft community theme for KiCad. Footprints in the library
  and the picker take the theme's colours too. A theme is colours only:
  the View card's other choices and how pours show stay as you have them.
  It's a setting of eCad's, kept for every drawing (`layer-look.txt` in the
  state folder).
  - In every theme the front copper is red and the back blue. In eCad's own
    the board is dark; inner layers are, from the front, green, violet,
    orange, teal, pink and olive, then those again; and what goes through the
    board, through-hole pads and vias, is gold.
  - In eCad's own, surface pads are gold too where the solder mask leaves
    their copper bare, on the face in front: the one you're working on, or the
    one you're looking at while you work on an inner layer. The other face's
    pads, and any the mask covers, take their layer's colour, as all surface
    pads do in the other themes. Pours lie under their layer's tracks and
    pads and the silkscreen; eCad's are a darker shade of their layer's
    colour. The back's silkscreen has a colour of its own in most themes.
  - Yellow marks a step refused or a crossing, and pink a keep-out area.
- Click the board's edge to select it: it turns blue and bolder, like a
  selected schematic item, and shows its corner handles; drag one to reshape
  the board. Click anywhere else to put the handles away.

- Footprints follow the schematic. A part with a footprint and pins appears
  on the board as soon as it's on the schematic (or gets a footprint), in the
  first free space from the board's top left, in reference order; when the
  board is full it goes beside it. Each footprint is kept clear of the
  others' courtyards (the area KiCad footprints keep free round a part).
  Changing a part's footprint keeps its place on the board, and deleting the
  part, or clearing its footprint, takes it off. One ⌘Z undoes the change and the board's response together.
  **Placing** in the Board card (under Layers) turns this off: its two pictures are
  automatic (a part with a spark) and by hand (a part with a pointer).
- Selecting a part on the schematic shows its footprint selected on the PCB,
  and selecting a footprint shows its part selected on the schematic.
- The drawing keeps its own copy of every footprint its board uses, so it
  opens whole without the library (see Footprints in
  [`library.md`](library.md)). A drawing
  saved before this gets them the next time it's saved.
- When the library's footprint or part differs from the drawing's, its row
  in the Library activity shows **Update** and **Keep** (footprints) or
  **Update copies** (parts), and a note names what the library no longer
  has.
- A part whose footprint is neither in the drawing nor in the library still
  gets a place on the board, as an amber box with its reference and a
  question mark; the design check names it. Give it a footprint the library has (or import the
  footprint) and it's drawn properly.
- Click a footprint to select it; drag to place it in 0.5 mm steps (**⌥** for
  0.1 mm); **R** rotates, **F** flips it to the other side, and the arrows nudge.
- **Any angle.** A footprint selected on its own has a round handle below it. Drag the
  handle round to turn the footprint, in steps of 15° (**⌥** for 1°), with the angle
  shown beside the pointer. The routes it carries follow when you let go. For
  finer still, type the angle in **Rotation** in its details; tracks don't follow
  that. A locked footprint has no handle.
- **Parts on top of each other**, such as one on each side of the board: the
  first click picks the one on the side you're looking at, or on the active
  layer's side when the other layers are dimmed, grey or hidden. On one side,
  the smaller part goes first, unless you click on the other's pad.
  The outline under the pointer shows which one a click picks.
  Dragging moves the selected part, even when it's underneath, and
  **shift/⌘-click** adds the top one to it.
- **Clicking through.** Click again in the same place for the next thing
  underneath, whatever it is: a part, a via or track, a text, the board's
  edge, a pour or a keep-out area. After the last comes the first again. So
  to pick a keep-out under a part, keep clicking there until its card shows.
  A track you drew by hand takes two clicks: the second picks the piece of it
  there. A click elsewhere on the selected part keeps it, so you can pick its
  pads in turn, and a drag never goes on to the next thing.
- Clicking on a pad also picks the pad. Its net lights up: a cyan ring round
  every pad on the net (bolder on the one picked) and a glow along the tracks
  and vias joined to them on the board, and the net's wires, labels and pins
  in orange on the schematic, on every sheet. The PCB's details show a card for
  the pad, named by its number and pin, with its net: the copper layers it's on
  (for a through-hole pad all of them, with its hole) and how many other pads
  it's joined to. Its **Actions** card says how many of its net's connections
  are left (and how many from this pad), and has icons for **Re-route**, to lay
  the tracks ending on it again with the new router (one undo; faint when there
  are none), and **Sketch** and **Paint layer**. **Suggest routes** in ⌘K works
  on its net's connections too (not the whole footprint's). Clicking a wire, net
  label or pin on the schematic picks its net the same way, lighting its pads
  and copper on the board. Clicking elsewhere, or **Esc**, puts it away.
- Click a track or via to select it (**shift/⌘** toggles) — it gets a blue halo
  — and **Delete** removes the selected copper. A track or via running over
  a footprint is picked before the footprint, unless you click on one of
  the footprint's pads. For a via in a pad, click it once for the
  footprint and again for the via (after any other parts there). A via at the end of the selected track
  is picked itself, not the track's corner there.
- **Drag a via** to move it: the tracks ending on it (on the layers it
  reaches) come along, their ends kept on the via, and are tidied when you
  let go. It moves in steps of 0.5 mm from where it was (0.1 mm with
  **Option**); one undo puts it all back. A via in a pad is dragged with
  the footprint instead.
- With one track or via selected, the PCB details show it: a via's position,
  pad diameter and drill, or a track's layer (the same chooser as the
  toolbar's) and width, and in a **Corners** card where each corner is, all
  editable in place (clicking a track or via
  opens the details). Corners is folded away until you click its heading, and
  a long list scrolls in the card. A drill must be smaller than its pad.
- A track's **Electrical** card says what it is electrically: its
  **resistance** end to end at 20 °C, the current it **carries** for a 10 °C
  rise, and its **impedance**, **inductance**, **capacitance** and **delay**
  against the pours of other nets above, below and beside it. The foot says
  which layers those are on, and how much of the track they cover when it isn't
  all. With less than half covered there's no set impedance, and the
  inductance is the track's by itself. It's for the one track, not its whole
  net, and vias aren't counted. All but the resistance are estimates: eCad
  doesn't know how your fab spaces the layers, so it takes FR-4 (εr 4.4) with
  0.2 mm under the outer layers of a board with four or more, and the board's
  copper thickness on every layer. For a controlled impedance, use your fab's own
  calculator.
- The card's heading says which **net** it's on, and its foot how long a track
  is and whether the new router laid it (drag it to re-route) or it was drawn
  by hand. **Actions** says how many of its net's connections are left to
  route. **Re-route** there (faint when it can't) lays a laid route, or
  a hand-drawn run of tracks and vias from one pad to another (no
  branches), again with the new router (one undo). It takes the old copper
  away first: if the pads are then joined anyway (by a pour round them),
  nothing goes in its place; otherwise it takes the shortest way, which on
  a net with a pour can be a via by the pad off the pour rather than
  tracks across. On a net with a pour, each pad gets its own way into it
  where there's room, rather than one via and a track between two pads;
  pads almost touching may still share, and so may a chip's pins and the large pad
  under it, and a capacitor and its pin on any net but a ground. The old way stays when the new one costs no less (length,
  vias, bends and pads sharing a via counted together), and the note says so; copper that runs
  too close to something, off the board or into a keep-out, or that goes
  against the routing options (a via in a pad with vias kept out, say), is
  laid again even if the new way is longer. A stub from a pad into a pour (a track, perhaps with a
  via at its end) can be re-routed too: it's laid again only when there's
  a cheaper way into the pour (a shorter stub, a via beside the pad or in
  it), and taken away when the pour now reaches the pad itself; when it's
  already the cheapest way the note says nothing changed. **Sketch** and **Paint layer** are
  there too, and with a track or via selected they, and **Suggest routes** in
  ⌘K, work on its net's connections. Suggest also
  lays the selected tracks' routes again: it works them out as if the old
  tracks weren't there, and accepting the new way takes the old track away.
- **Route** in the PCB toolbar (or **Route Tracks** in ⌘K) starts the
  router: click to drop corners (they run straight then at 45°), **L**
  goes on to the next layer, **V** to the other side, **Tab** lays the
  new router's way to the next pad (below), **Enter** finishes,
  **Backspace** removes the last corner and **Esc** stops. Tracks snap to
  pads, track corners and vias, and anywhere along a track. A route started
  on a track that comes back onto the same track finishes there, and
  replaces the stretch of the old track between its ends (re-routing).
  Changing layer any way (**L**, **V**, **Page Up**, **Page Down**, the
  toolbar or the Layers card) finishes the track at its last corner and drops
  a via there, unless a via or through-hole pad is there already.
- **Teardrops.** **Teardrops** in the Board card, under Layers (on: a track flaring
  into a via; off: a track meeting it squarely) adds a wedge of
  copper where each track meets a pad or via of its net, widening from the
  track into the pad, so the joint is stronger and a slightly off drill
  doesn't break it. They're worked out from the copper as it is (move a
  track and they follow), drawn on the board, written to the Gerbers, and
  pours keep their gap from them. One that would come too near another
  net's copper is left out, as is one where the track is nearly as wide as
  the pad. Sharp corners are filled with an arc whether Teardrops is on or
  off: where a track runs past a pad's or via's edge, or joins another track,
  at less than a right angle. The arc's radius is twice the track's width, or
  less where that's too tight.
- **Copper thickness.** **Copper** in the Board card, under Layers, is how thick
  the copper on each layer is: 35 µm (1 oz, the usual), 70 or 105. The fab's
  minimums, the widths worked out from current, tracks' resistance and the cost
  follow it. Tracks already laid keep their widths, so run Design Check after
  picking thicker copper.
- **Rounded corners.** **Corners** in the Board card, under Layers, makes each
  bend in a track an arc instead of a point. The arc's radius is three times the
  track's width, less where the pieces either side are short. An arc cuts
  inside the bend, so one that would come too near another net's copper or
  the board's edge is made tighter, or the corner is left sharp. So is a corner
  with a via, a pad or another track of its net on it, or one so near a
  pad that the pad or its teardrop covers it. Tracks also meet pads and vias
  square: one that would cross the edge on a slant, or leave by a corner, goes
  straight out from the pad first, then curves onto its line, and a short one between a pad and a via
  goes straight from one to the other, off the pad's corner if that's what
  faces the via. Two tracks that would go into a pad side by side with hardly a
  gap are joined just before it, so one goes in. A track that goes round a pad of its own net,
  close by its side, goes in at the pad's near corner and on through it. A track keeps its slant where there's no room,
  or where another track joins it right at the pad. Like teardrops, they're
  worked out from the tracks as they are, which keep their sharp corners to
  drag and route round (a track being edited shows its handles there). The
  Gerbers have them as true arcs, and pours, Design Check and lengths go by the
  rounded copper.
- **Expanded tracks.** **Expand** in the Board card, under Layers, grows
  tracks into the free space round them, for looks: **Off** as drawn, **Wide**
  up to 1 mm more on each side, **Fill** until the space is used up (10 mm at
  most). All grow together, so two tracks share what's between them evenly and
  neither shuts the other in. They keep the usual gaps from everything else,
  and from their own nets' pads, which are no harder to solder for it. Pours
  come first: only what they leave is filled, so on a board poured all over
  there's little to see. High-speed nets, differential pairs and nets with a
  length set stay as drawn, as their width or length matters. Like
  rounded corners it's worked out from the tracks, which stay as they are to
  drag and route; the Gerbers have it. It fades for a moment after each
  change, as pours do, until it catches up.
- **Placing vias by hand.** When not routing, **Via** in the PCB toolbar
  (or **V** on the board) turns on the Via tool: a ghost via follows the
  cursor, and each click drops one. It snaps to a pad's middle, a track's
  corner or a via near the click, a track under it (cut there, so both
  halves join the via), or else the grid (**Alt** for the fine grid). A via
  takes the net of the copper it lands on, and is the size the fab's rules
  allow (0.6 mm with a 0.3 mm hole, or their least if bigger; on a Custom board, wide enough for its least ring too). **Esc** or
  **Via** again puts the tool away; each via is its own undo.
- **Blind and buried vias.** On a board of four or more layers, a selected
  via's card has the layers it goes **From** and **To**, and says at its foot
  what kind it is. Set one end to an inner layer for a blind via (from a face to an
  inner layer) or both for a buried one (between inner layers only); set
  them back to the top and bottom for a through via. It joins only the
  layers it spans, so other copper may pass over or under it on the rest,
  and it's drawn with rings in its two end layers' colours. The Gerbers
  flash it on those layers only and drill it from a file of its own for
  each span (`name-L1-L2.drl`), noted for the fab. Design Check flags one
  between layers the board no longer has.
- **Return paths.** A fast signal's current comes back in the plane right
  beneath its track. Design Check warns when a High-speed or Clock net's
  track, or a differential pair's, crosses a split in the pour on the
  layer next to it (from one piece of copper to another, or another net's)
  or runs more than 3 mm off its edge. Small holes in the same copper,
  such as a via's clearance, don't count. Route round the split, or stitch
  across it with a capacitor and waive the warning.
- **Routing knows its net.** A route started on a pad, track or via takes up
  that copper's net and the net's width. A dashed line points from the
  cursor to the nearest pad of the net not yet joined. Each step keeps the
  net's gap from other nets' copper (the larger of the two nets' gaps, or a pad's own clearance in
  their place, more by a plated hole or via, more still where a thin ring would leave it too near the
  hole; a via's hole also keeps the fab's hole gap from
  other vias' and pads' holes, its own net's too): if the usual bend comes too close it bends the
  other way, or goes round the copper in the way, and only if neither works
  is the step refused (or, with Push copper aside on, the copper pushed
  aside: below). Then the preview turns yellow, a ring marks the copper
  in the way, and the reason shows by the cursor ("Too close to R2 pad 1 on
  +3V3: 0.10 mm, needs 0.20 mm"); clicking there adds nothing. Landing on
  the net's own copper finishes the route. A route started in the open may
  end on any net's copper.
- **Pushing copper aside.** When a step is blocked by other nets' tracks
  or vias, the Route tool pushes them aside instead of refusing: the preview shows them where they'd go, faded where they
  were, with a note by the cursor ("Pushes a track aside"). Each moves no
  more than it must, keeping its gaps and its 45° corners; a via moves
  straight away and its tracks follow; what they run into is pushed in
  turn, at most 3 deep, and nothing moves more than 2 mm. Any track or
  via may move, laid by the router, finished with the Route tool, drawn
  by hand or placed with **V** (a laid route keeps its record, made
  again where it now runs). Pads, holes and keep-outs never move, nor a
  via in a pad or copper another track or via meets away from its ends:
  then the step is refused as before, with why. Pours aren't in the way:
  they fill again round the moved copper. Clicking lays the step; nothing moves on
  the board until the track is finished, and the track and everything it
  pushed are one undo. If the moves would break a Design Check rule, the
  click is refused and the rule shows by the cursor. **Tab**, **Route**,
  the Route buttons and **Suggest** push too, as below. **Backspace**
  takes back the last corner and the moves made for it; **Esc** cancels as
  before, and nothing has moved on the board until the track is finished.
  Turn it off with the **Push aside** row in the **Route** activity's
  **Options** card (or Cmd-K, "Push Copper Aside On or Off").
- A track finished with the Route tool is a laid route, like the
  router's: it follows its parts when they move and can be pushed aside
  later. Editing it by hand pins it where it is.
- **Editing part of a track:** click a track to select it; its corners show
  handles. Drag a handle to move that corner, or press a piece of the track
  and drag to slide that piece across (its neighbours stretch; the track's
  ends keep their place with a short leg). Pressing a piece also picks it:
  its own card has its **Width** (it becomes a track of its own),
  and **Actions** has **Split here**, to cut the track in two where you
  clicked, and **Delete the piece** (or the Delete key), to take just that
  piece out.
- Tracks tidy themselves the same way as wires, after routing and after
  editing a track's corners or width: on each layer, tracks of the same width
  that duplicate, overlap or meet end to end become one (not where a pad, via
  or third track also connects), and a track that doubles back or loops loses
  the stray part unless a pad, via or other track meets it. Laid routes (the
  Route tool's tracks too) aren't merged: they keep their record.
- Pale **ratsnest** lines join the pads still to be connected. Connections between the
  same two footprints are **bundled** into one thick line with a count,
  fanning out to their pads, and a small yellow ring marks each place where
  connections on different nets cross. A track joins a pad when a corner
  of it is on the pad, or when it runs over the pad's centre (as KiCad
  joins them), even with no corner there, unless it's another net's track:
  that's a short, which Design Check reports. A via joins a track whose copper
  overlaps its ring in the same way. Other copper that overlaps joins too,
  as KiCad joins it, once both pieces are known to be on the same net: two
  tracks side by side, a track's edge over a pad, a via's ring over a pad,
  two pads stacked on one spot. A stray track of no net that another runs
  into stays apart (too close, so Design Check reports it), unless it
  links two pieces of one net. A piece of a pour's fill joins what it
  touches on its own net, and two pours of one net whose fills meet are
  joined.
- **Copper pours** are always right: there's no Refill. **Edit ▸ Add
  Copper Pour**, or **+** in the **Pours** activity (**Po** in the activity
  bar), adds a pour over the whole board on the active copper layer, on the
  ground net if there is one, and picks it. Each pour fills its area on the
  board, less a strip along the edge (the fab's edge margin), less every
  other net's copper grown by the gap between the nets, and less room round
  pours of higher priority. Its own
  net's pads join it by four **thermal spokes** (one with something in its
  way, or that would end where the pour doesn't reach, is left off). Corners
  are rounded, up to 0.3 mm where there's room, and places narrower than
  0.25 mm are left empty, but for one the fab can still make that joins two
  parts of the pour or is all that reaches a pad, track or via; one thinner
  than the fab's narrowest track goes (0.01 mm under is let be). Then dead copper (**islands**:
  pieces that reach none of their net, or only vias and tracks that lead to
  none of its pads, and scraps under 1 mm² at a single pad) is taken out. Pours refill by
  themselves in the background whenever the board changes; until the new
  fill is ready the last one shows, fainter, and the card says *updating…*.
  Until a refill lands the last fill counts (a new pour, or one whose net or
  layer changed, joins its net's pads inside its outline). A pour counts as
  copper: pads, tracks and vias its fill reaches are joined, so connections
  made through a pour drop out of the ratsnest and Design Check.
- The **Pours** activity has these cards:
  - **View**: **Show** sets how pours are filled on screen: **Solid** (just
    as tracks are, see-through or opaque by the Layers activity's
    **Copper**), **See-through** (at first), **Faint** or **Hatched** (barely
    filled and lined across, falling to the right so it isn't taken for a
    keep-out, and what's beneath shows through). All but Solid also have a
    thin edge, so even a faint pour reads.
  - **Actions**: **+** adds a pour over the whole board. The hatched outline
    draws one of its own shape, as the **Pour** tool in the PCB toolbar
    does: click its corners (on the 0.5 mm grid, or 0.1 mm with Option),
    then click the first corner again or double-click to close it;
    **Backspace** takes the last corner back and **Esc** drops them or
    stops. The rest are for the picked pour, and faint until there is one.
    **Shape it** gives a whole-board pour an outline of its own (a copy of
    the board's), with handles on its corners to drag; for a pour with its
    own outline it's **Fill the whole board**, which goes back. **Suggest
    stitching vias** is below, and the bin takes the pour away.
  - **Pours**: each pour on a line, with its colour, net, layer and the area
    it fills. Click one to pick it, or click its copper on the board (where
    nothing else is), which opens this activity.
  - The picked pour's own card, named for it (*GND on Top*): its **Net**;
    its **Layer**; **Priority** (empty follows the net's kind: signal fills
    first, then power, then ground, which fills round the others); **Gap**
    (empty follows the nets' rules; a value only ever widens it); the
    **Spokes**' width; **Min neck**, the narrowest the fill may be (empty is
    the fab's narrowest track; anything thinner is taken out even where it
    joins two parts, which may open a connection, and spokes are at least
    this wide); whether **Islands** are removed or kept; and **Stitch
    every**, how far apart stitching vias go. At its foot are the pour's
    shape, the area it fills and the islands removed.
- **Stitching vias** join a pour to its net's pours on other layers.
  **Suggest stitching vias** shows rings where they would go, on a grid
  across the pour and closer together along the board's edge, each wholly in
  the copper of both pours and clear of pads and vias already there. The
  pour's card says how many: **Add them** puts them in as one undo, on the
  pour's net (so the pour fills round them as its own and joins them), and
  **Clear** drops the suggestion, as does any change that refills the pours.
- **Keep-out areas** mark where things must not go: under an antenna,
  round a mounting hole, where a connector or heatsink sits. **Edit ▸ Draw
  Keep-out Area** draws one the way the Pour tool draws a pour (click
  its corners, then the first again or double-click; **Esc** stops). It
  shows hatched in pink. A new one is on every layer and keeps everything
  out; click inside one to pick it (again in the same place, if something
  else is there, until it's reached), and its
  **Keep-out** card sets its **Name**, its **Layer** (**All**, or one copper
  layer: for parts, the top or bottom layer means parts on that side), and
  for each of **Tracks**, **Vias**, **Pours** and **Parts** whether it
  **Keeps out** or **Allows** them; drag its corners to reshape it, and the
  bin in its **Actions** takes it away. The routers (Route, Suggest, Re-route, Sketch) go
  round one that keeps tracks out and put no via in one that keeps vias
  out; pours fill round one that keeps pours out; placement nudges don't
  move a part into one that keeps parts out. Anything inside one that it
  keeps out (a track, a via, a part's courtyard) is a Design Check error,
  so a track you draw by hand through one, or a part dragged into one, is
  caught.
- **The board's edge** is picked by clicking it. Its corners then show as dots
  to drag, with a faint dot in the middle of each side: drag that to make a
  corner there. Click a corner to pick it, and its card has its place, **X** and
  **Y**, to type; **Delete** takes it away, down to three. The **Corners** card
  lists them all.
  Click a side of the picked edge to pick it: its card makes it **Straight** or an
  **Arc**, with its **Radius**, and the dot in an arc's middle bends it. **Round**, on
  a corner's card, puts an arc there that meets both sides smoothly, and on the
  edge's own card does every corner (0 makes them sharp). The Gerbers cut arcs as
  arcs, and a KiCad board's come in as arcs. Changing the board's width or height
  keeps rounded corners as round as they were. The same goes for a cut-out; one
  that's a circle has its **Diameter** to type. A change that would make the edge
  cross itself isn't made, and the bar along the bottom says where it would.
- **Cut-outs** are holes cut in the board. **Edit ▸ Draw Cut-out** draws one:
  click its corners as for a pour, or press and drag from the middle for a round
  one. They come in with a KiCad board too, and *Make it a cut-out*, on a
  keep-out's **Actions**, puts one in a keep-out's place. Click in one, or on its
  edge, to pick it: its **Cut-out** card has its **Name** and size, its corners
  change as the board's do, a drag from inside moves it, and with no corner picked
  **Delete** or the bin takes it away. The board isn't there: the sheet shows
  through, the edge Gerber cuts round it, and the routers and pours keep the
  fab's edge clearance from it as from the board's outline. New parts are put
  clear of one, but a part may reach across it, as a display does over its
  window, so long as its pads aren't in it.
- **File ▸ Import ▸ Board Outline (DXF)…** (on the board, and in the command
  list) takes the board's edge from a mechanical drawing, in place of its outline
  and cut-outs, as one undo. The largest loop is the outline and those inside it
  are cut-outs, with arcs kept as arcs. Its lower left goes where the old edge's
  was, and parts, tracks and pours stay put. If more than one layer could be the
  edge, it asks which, and if the file doesn't say its units, whether it's in
  millimetres or inches, with the size each makes. The bar along the bottom says
  what was left out, and what is now off the board. It reads text DXF, not
  binary DXF or DWG. Export only the edge if your CAD lets you: every closed loop
  inside it, such as a drill mark, would be cut.
- The **Connections** card in the **Route** activity (click the board itself) shows how
  routable the placement is: connections still **to route**, how many
  are **crossed**, and their total straight-line length in millimetres, at the
  right of its heading. After moving a footprint each shows what the move
  changed (green ▼ better, red ▲ worse); while footprints are selected the
  numbers show in a **Whole board** card under their details, so they change as
  you drag. Under the
  heading are tabs, each with how many it lists: **Open** (what's still to
  route), **Lengths** (when a net has one to keep to), **Swaps** and
  **Nudges**. A list too long for the card scrolls inside it, with a bar at
  its right; at its end the wheel goes on scrolling the panel. **Open** has
  the bundles, then the connections in none, each with its net and pads. Two pads of one name (a
  reversible footprint has them) are told apart by side or place: "SW6.2
  T → B" (top to bottom), "SW6.2 left → right". The tab counts
  connections, so a bundle row stands for several: it says how many
  ("U1 ↔ U2 5 connections") and its ▸ opens it to list each one, set in
  beneath it (▾ closes it). Click one to light its net and look at it;
  double-click to start routing from its first pad.
  **Show** has a picture for each switch, named in its tooltip:
  **Bundle** (three lines gathered into one) switches bundling off;
  **Congestion** (lines crossing on a spot) shades the squares many
  connections pass through, darker the more; **New router** (a dashed
  route) shows its ghost. These, the New router ghost
  and Pours' Show are saved with the drawing, as are which cards
  are open, the layer worked on, viewing from below and the stitching
  spacing, so it reopens the same way.
- **Lengths.** When a net has a longest **Length**, a **Shortest** or
  **Pairs with** another (set in its net card on the schematic), the
  Connections card has a **Lengths** tab with it: a bar filling towards the
  limit (blue while routing, green when the net is done, red past its
  longest, amber short of its shortest, which is marked on the bar) with
  the routed and limit lengths, and for each differential pair both nets' routed
  lengths and, once both are fully routed, how far apart they are. A
  net's routed length is its tracks added up. Design Check flags a net
  routed past its limit, and warns of a routed pair more than 0.5 mm
  apart. **Route pair** (on a pair with connections still to route)
  routes the two nets together: each connection of one is matched with
  the connection of the other whose pads lie beside it, the first track is
  laid leaving room for its partner beside it, and the partner is routed
  along it, so the two run side by side at the nets' gap and pass every
  obstacle on the same side. Where there's no room for both, the first is
  routed as usual and its partner kept as near it as it can. It runs in
  the background and lays the tracks as one undo. **Match lengths** (on a
  fully routed pair that differs) adds meanders to the shorter net: rows
  of square bumps on its longest straight pieces, up to 2 mm high, kept a
  track and a gap apart, clear of other copper and of the corners, on
  whichever side has room, until it's as long as its partner. What it
  added is said under the card; if there isn't room for all of it, it says
  how much it managed. One undo takes them away. **Lengthen**, on a
  routed net short of its **Shortest**, does the same to bring it up to
  its shortest, never past its longest. Design Check warns of a routed net
  short of its shortest. Meanders change a laid
  route's tracks, so it stays as you left it when parts move.
- **The new router lays tracks.** While routing, **Tab** lays its way
  from your last corner to the pad the dashed guide points at (the corners
  you clicked stay as a track of their own); if it finds no way, the New
  router ghost comes on to say why. In the **Connections** card, click a
  row to pick that connection (or every connection in a bundle), and
  Shift- or Cmd-click to pick more; **Esc** or **Select none** lets them
  go, and double-clicking a row starts routing from it by hand. **Route**
  routes the picked connections (else those of the board's selection,
  else every one still to route; the number on the button says how many)
  with every engine every way, and shows the best as ghosts (see
  Candidates); the icons in Options make it do more or less (see What Route
  does). **Fix faulty** (shown when there are
  any) lays again the tracks Design Check finds fault with (too close to
  other copper, narrower than the net wants, off the board, in a
  keep-out), whether you drew them or the router laid them, at least as
  wide as the net wants, as one undo; a line under the buttons says how it
  went. Laying copper again trims what the old copper leaves dead (see
  Trim Dead Copper), in the same undo.
- **Trim Dead Copper** (the scissors in the **Actions** card, or ⌘K) takes away copper that connects nothing:
  a track's end that runs past the last pad, via, track or pour it meets
  is cut back to it; a track that meets only one thing, a via that meets
  nothing or a single track, and tracks and vias on no net (reaching no
  pad, or only pads on no net) go. A via on its own in pours of one net
  on two layers or more stays: it stitches them. Two vias of one net that
  overlap, or sit closer than the fab's via gap, become one: the one in
  a pad's middle stays (else the one more tracks meet), and the other's
  tracks move onto it. Two vias of one net or more in one pad become one
  too: the one in the pad's middle stays, else the one more tracks meet,
  moved to the middle where a via fits there; the others' tracks move
  onto it, and a stub left lying all in the pad goes. It's done only
  where every track moved stays clear and nothing comes apart. A pour
  joins only copper of its own net (it fills
  round the rest), so a via of another net sitting in it still counts as
  going nowhere. It repeats until nothing more is dead, as one undo,
  and the line under the Connections list says what went. Re-route, Fix
  faulty and taking a suggestion that replaces old copper do it by
  themselves. A track you've started by hand and not yet finished to its
  pad counts as dead, so finish it first.
- **Edit ▸ Delete All Tracks and Vias…** asks first, saying how many go,
  then takes every track and via off the board (and the router's records
  of them), as one undo. A track that's part of a single run from pad to
  pad is laid again with the whole run; a narrow one in a branching run
  (a power net's, say), or in a run that can't be laid again, is widened
  where it is instead, unless wider would bring it too close to other
  copper (the note says how many were left). One that can't be laid again stays
  as it was, and the note says why. It changes layer by vias where that's
  shorter than going round. Its tracks follow the net's width, and its
  style comes from the net's class: each class in the **Rules** card has a
  **90°**/**45°**/**Any**/**Arcs** switch (click for the next; bold when set on the class,
  plain when it follows its base), and a **narrows**/**full width** one
  (below). **Track angles**, in the **Route** activity's
  **Options** card, sets every class at once: 0/90° (a track in level and
  upright pieces), 0/45/90° (45° pieces too), any angle (a slanting
  track) or any angle with arcs (the same, with a curve at each bend, see
  [below](#arcs)); none is lit when the classes differ. At 0/45/90° every piece is
  level, upright or 45°: where no two-piece bend gets round the copper in the
  way, the track steps along in shorter ones. At 0/90° nothing the router
  lays ever slants: a connection with no way in level and upright pieces is
  left open, and copper that can't be pushed aside square isn't. Expect
  longer tracks. Tracks you draw with the Route tool still turn at 45°. Once routing is done, each
  track loses the turns it can do without, where that's no longer and
  clear. Routes it lays remember which way round
  each pad, via and track they go, so they can follow their parts when
  they move; tidying leaves them as laid. Change one of its tracks or vias
  by hand and it becomes an ordinary track.
- <a id="arcs"></a>**Any angle with arcs.** Tracks take the shortest way at any
  angle, and each bend is an arc, up to twenty times the track's width in
  radius. Bends close together, as round a pad's corners, are made one where
  there's room, and a bend hard by a pad is moved out a little so its arc can go
  round. Where room is tight the arc is tighter, and a bend stays sharp where
  none fits or where a pad, via or another track of its net joins it. Arcs are
  true arcs in the Gerbers, and pours, Design Check and lengths go by them. Every
  track of a net in this style has them, those you draw yourself too, whatever
  **Corners** in the Board card says. Tracks laid in another style get arcs as
  soon as you pick this one, but tighter ones: clear them and **Route** again for
  wide curves. Pick another style and they're drawn sharp again. While you draw
  a track, and in suggestions not yet laid, the bends still show sharp. An
  older eCad can't open a drawing that uses this style.
- <a id="narrow-ends"></a>**Narrow ends.** A pad can be too tight for its
  net's track width: a 0.5 mm track doesn't leave a 0.5 mm pitch pin
  without touching the next one. Where a connection has no way at its
  width, every engine tries again with the track narrow from that pad, for
  3 mm at most, and full width from where that fits. **Route** and
  **Improve** first do all they can at full width, taking up tracks in the
  way, and narrow only what's still open. A hop between tight pads with no
  room for the full width between them (two pins of one chip, say) is narrow
  all the way, for 3 mm from each tight pad at most. It's never narrower
  than the fab's minimum, 0.1 mm, or what the net's **Current** needs. It's
  one route: it moves with its parts, and re-routes and deletes, as any
  other. Design Check accepts it, but on a power or ground net with no
  current set it warns, as nothing says the narrow part can carry it: set
  the current. A class's **narrows**/**full width** switch in the **Rules**
  card, or a net's **At pads**, turns it off. Nets in a differential pair
  are never narrowed. A track you draw yourself keeps the width you give it.
- **Routing runs in the background.** Route, Improve, Fix faulty, Suggest, Sketch,
  Re-route, **Tab** and letting go of a dragged
  route are worked out away from the screen, so the window keeps
  answering. While one runs, the toolbar shows what it is, how far it's
  got and **Stop**. If the board changes before it's done, its result
  isn't used; starting another stops it. Routes carried by a footprint
  you drop settle into place a moment after. If a job (Compare's runs of
  every engine included) or routes settling after a move take more than a
  few seconds and you've switched to another window or app, a
  notification says when it's done (and what it did); click it to come
  back to the drawing. macOS asks once whether eCad may notify you.
- **Suggestions.** **Suggest** (in a pad's or track's routing, and in
  Cmd-K) works out the new
  router's way for the selected footprints' connections (or every
  connection, with none selected), each round the ones before, and shows
  them as ghosts, each as soon as it's found; **Stop** keeps the ones
  found so far. On a board with inner layers, the new router uses them:
  copper on the top and bottom costs it a little more, so a route that
  takes vias anyway, or a long one, runs inside, and a short hop between
  pads on one face stays there. On a net with a pour, a connection can
  go through the pour instead of by a track across: each pad not already
  on it gets a short stub to the pour on its own layer, or to a via down
  into a pour on another layer, or (boxed in, with no room for a stub) a
  via in the pad itself; that's used when it's shorter than the track
  across (a via counting as 3 mm), so a short hop stays a track. The
  router never puts a via within the fab's via gap of another via, even
  of the same net: a pad that already has a via of its net in it (a
  reversible part's two faces joined, say) is reached on any layer that
  via is on, at the via, so the route reuses it rather than adding a
  second beside it with a stub of track to the pad's middle. A route
  that needs a via of its own at a pad puts it in the pad's middle where
  one fits there and the track on from it stays clear. Two pads of one net that overlap on opposite faces
  (footprints on both sides, at one spot or a little apart) are joined by
  one via lying all inside both, with no track, whether or not either is
  routed elsewhere already: as near halfway between their middles as it
  fits. Where they overlap too little for a whole via, they're routed
  as any other connection. Re-route leaves a via another
  route still uses. A connection the pour already makes is left out. The Route buttons and
  **Re-route** do the same. **Return** (or **Accept all**) lays them all as one
  undo, clicking a ghost lays just that one, and **Esc** (or **Dismiss**)
  drops them; changing the board drops them too. One it can't route gets a
  yellow ring on the board where it got stuck, and the card says why: for a
  gap too narrow, how much a track needs and how much there is ("A track
  needs 0.65 mm between U3 pad 2 and J1 pad 1; there's 0.40 mm"), and,
  when the two are on different footprints, a fix to click ("Move J1
  0.3 mm right"), which moves it (its routes following) and suggests
  again.
- **Pushing aside when routing.** With **Push copper aside** on, a
  connection the router can't route is tried again by pushing aside
  tracks and vias that were on the board before the run (never those the
  run lays itself, never pads, holes or keep-outs), as the Route tool
  does: a way is found that may pass through other copper's room (at a
  cost, so it does only where it must), pulled tight up against that
  copper but never across it, then the copper in its way is pushed
  aside, and kept only if Design Check finds nothing new. This
  goes for **Suggest**, **Best of all**, **Fix faulty**, the Route buttons,
  **Tab** and **Route**. The
  ghosts show the moved copper where it would go (faded where it is),
  the card and notes say how much moved ("Routed 4 (pushed 2 tracks
  aside)"), and accepting puts it all as one undo. If even pushing
  can't, the reason says both ("…; pushing aside: No room to push a
  track on sw6 aside"). **Route** prefers ways that move less: each track
  or via moved counts as 2 mm of track in the score, and a way that moves
  copper says so ("· pushes 1").
- **Placement nudges.** While placing, the Connections card lists under
  **Nudges** small moves or turns of parts that would leave fewer
  connections crossing, or as few and a millimetre or more shorter ("Turn
  R1 180°", "Move C3 2 mm left"), one per part, best first. Each part
  nothing is routed to yet, and not locked, is tried turned a quarter or half turn where it
  is, and moved 1 or 2 mm each way, staying on the board, clear of other
  parts' courtyards on its face, and clear of other nets' tracks and vias.
  Click a nudge to see it as a ghost (the part's pads where they'd go, and
  their connections); its tick (✓) makes it, as one undo. Pin and gate swaps
  are listed the same way under **Swaps** (see Pin and gate swaps).
- **Candidates.** **Route** routes the connections with every engine, each
  in every order that suits it: **Shortest first** (short hops take the
  direct ways), **Longest first** (long runs get the open space) and, on
  two or more layers and for an engine that can be steered, **Bottom
  first** (tracks steered onto the bottom). Each way is named by engine
  and order, such as "Topological · Longest first"; ways that lay the
  same copper show once. A way that leaves connections unrouted is also
  tried with rip-up ("… · Rip-up"): a connection that failed takes up the
  routes that way laid near where it got stuck, routes first, and lays
  them again, each free to take up others in its way in turn; that's kept
  only when all of them route, and copper already on the
  board is never taken up. When no way routes everything, Route also
  tries **PathFinder**: every connection routed at once, sharing room at
  a price that rises until they settle; it shows as one more way, unless
  it finds early on that it can't route as many as another way did. With
  over 200 connections PathFinder comes second, right after the first way,
  as it often routes the most there: a run you stop early has it. When
  the connections include a bundle of 3 or more between two parts, Route
  also tries **Bus**: the bundle laid as tracks side by side on one layer
  along one spine, the rest routed as usual; pick a bundle's row to route
  just it. When one way leaves a connection unrouted that another
  routed, Route also tries **Tree search**: the stuck connections and the
  routes in their way laid again in many orders, each by either engine,
  the best kept; it shows as one more way. A track can also cut a pour that
  joined other pads, so a way that leaves the fewest open so far is mended
  ("… · Mended"): the pours are filled again and what's still open is routed
  round it. That shows as a way of its own, only when it leaves fewer open,
  and may have more connections than you asked for, as it counts those a pour
  joined before. Last, if the
  best way still leaves some open, the best three each have the routes they laid
  in the way of those taken up and laid again round them, as for rip-up. To find
  what's in the way, each connection still open is first routed as if tracks and
  vias needed less room, or none: the routes it then comes too near are the ones
  taken up. What's laid keeps the full rules. The
  best of that shows as one more way ("… · Re-laid"), only when it leaves fewer
  open. Stop during it and what it had gained so far is
  kept ("… · Re-laid in part"). The ways are worked out at the
  same time, on as many processor cores as there are, all but Tree search and
  Re-laid, which start from what the others found. While it runs, <a id="how-its-going"></a>**how it's going**
  stands where the button was: a bar that fills with every connection routed
  (it jumps ahead at a way that was already done), a line that steps down
  each time a better way is found, how many connections the best way leaves
  to route, and how long ago it last got better. Once the best way routes
  everything, the line and the figure are its score instead, lower being
  better;
  the ways found are counted beside **Other ways**, which lists them. The board shows the
  routing as it goes, as ghosts: the first way's tracks one by one, then
  the best way found so far, changing when a better one turns up. They're
  only to look at until the run ends or is stopped. You can zoom, pan and
  save meanwhile; editing the drawing ends the run. Click **Stop** to
  stop: the ways found are kept, the best of them shown.
  **Resume** carries on where it stopped (a way it was partway
  through starts again), or **×** (or **Esc**) to put them away. While
  stopped you can click a way to see it, and **Return** lays the one shown. When it
  ends the best way is shown as ghosts, and **Other ways** opens a
  table of the top five (**Show all** for the rest): each way's name (Topological is
  "Topo", PathFinder "Path"; hover for the full name and its figures),
  how many it routed, its length in millimetres, its vias, and a
  **score** bar, longer being better. Each cell is shaded green to red
  against the same column in the other ways; a routed count in red means
  it breaks rules Design Check would report as problems. A route that
  breaks one is taken out of its way before the ways are ranked, and
  counts as unrouted, so red is rare. Click a heading to sort by it, best first (Done sorts by
  fewest left unrouted); **↑**/**↓** follow the order shown. Hover the
  score for how many it leaves open, its bends (and sharp ones, turning more than 90°, which trap
  etchant), its worst detour (a connection's length over its straight
  distance) and the score itself. Best means the fewest rules broken first (copper or
  via holes too close, a track off the board or too near its edge, one in a
  keep-out, as Design Check finds them), then the fewest
  connections left open on the board once its pours are filled again (a
  track can cut a pour that joined others), then the lowest score: track length plus 1.5 mm a via, 0.2 mm a
  bend, 5 mm a sharp bend and 1.35 mm a pad that shares a via into its pour, over the connections' straight length, with
  a little for the worst detour and for room to spare. A score of 1.00 is
  every connection straight with no vias or bends. Click a row, or press
  **↑**/**↓**, to see it as ghosts instead; **Lay** (or **Return**) lays
  every connection the one shown routed, as one undo; the button says how
  many ("Lay all 12", or "Lay 30 of 40 routed", the rest left to route).
  Lay stands where Stop was, with **×** (or **Esc**) to put them away;
  to route again, put them away and click **Route**. Routing an
  unchanged board again finds the same ways. Nothing is laid until you choose
  (but see **When done**); changing the board drops them.
  Set **When done**, in the **Options** card, to **Lay when done** (the arrow) to have the best laid
  as soon as it finishes, without pressing Lay or Keep: what it routed goes down
  as one undo, and the card says how many. You can change it while Route
  runs. Stopping Route lays nothing, and if the best way breaks a rule it
  waits for you to choose. It's **Look first** (the eye) to begin with, and is remembered for
  every drawing on this computer. It's also **Lay Routes When Done On or
  Off** in ⌘K.
  When no way routes anything there is nothing to lay: the card lists
  each engine's reasons instead (a clearance one says which part to
  move, and by how much), and each way that failed is listed on its own.
- **What Route does.** Rows of icons in the **Options** card say what the Route button
  does; hover one for its name. They're kept for every drawing
  (`route-button.txt` in the state folder).
  - **What**: the **open connections**, only what's **selected**, or the
    **whole board**. Picking connections in the list, or selecting parts
    or tracks that have some open, moves it from open to selected by
    itself; clicking the open one lets go of them. Selected takes in the
    routes of the tracks and parts selected too, to lay them again. Whole
    board lays again every route the router laid.
  - **Stop after**: **Route** tries every engine every way. **Improve**
    then changes the best board a route at a time until nothing helps,
    for about twice the work. **Combine** changes all the boards Route
    found and mixes the best of them, a few nets at a time, with Improve
    before it only if Route leaves more than 5 connections open: about five
    times the work, and more memory, but on a hard board it often finishes
    the last few connections. Where Improve already routes everything
    there's less to gain.
  - **May change**: **laid routes** (on to begin with), which may be taken
    up and laid again to make room, and **pins** (off to begin with;
    Route alone never swaps them): pins and gates that can swap, as **Swaps** lists, judged by
    routing them. One that makes no difference to what's chosen is dimmed:
    with Whole board laid routes always change, and with Selected pins
    never do, as a swap can move other nets.
  - **Looks**: **as routed** (to begin with), or **neater**. Neater ends by
    taking up each route and laying it again to run beside its neighbours and
    turn with them. That may take up to 1% more track and a few more bends,
    but never more left to route, rules broken or vias, and no track is
    left closer to another than it was. It adds about a sixth to Improve's
    time, or a little over half on a crowded board. The Improve
    button does it too, but Route alone on open connections doesn't. In ⌘K it's
    **Route Neater On or Off**.
  - <a id="smaller-vias"></a>**Vias**: all the **usual** size, 0.6 mm with a
    0.3 mm hole unless the board's rules ask for more, or **smaller** where
    nothing else makes a connection. Smaller is on to begin with for boards
    made at JLCPCB, and off for all others; the two are chosen apart. At JLCPCB
    a smaller via is 0.5 mm on two layers and 0.45 mm on more, with the usual
    0.3 mm hole, so it costs no more. Elsewhere it's the smallest the board's
    own rules allow, and its hole may be smaller, which can cost more: hover it
    for the size, and whether it can. It's dimmed where there are none, as at
    JLCPCB with copper over 1 oz. Nets said to stay at **full width**, with a
    **Current**, or in a differential pair keep the usual size. Route, Improve
    and Combine all go by it; Suggest, Sketch and routing by hand don't. In ⌘K
    it's **Route May Use Smaller Vias On or Off**.

  The number on the button is how many connections it will route. Hover it
  for what it will do: **Route 21**, **Route again** (a selected route),
  **Route board**, or **Improve** with nothing left open; the last three
  have no number.
  With nothing for it to do it's dimmed, and its tooltip says why. What came
  of an action ("Routed 3.", or why it did nothing) shows under the buttons
  for a few seconds, longer for a long one, then goes. In ⌘K, **Route, as
  chosen in the card** is the button, **Improve routing** is the Improve
  button, and there's one to change each choice.
- **Improve.** The icon after Route (a dashed way round over a straight one,
  as in Stop after) betters the board as it is, wherever **Stop after** is
  set: it routes what's open, then changes a route at a time until nothing
  helps. With tracks, vias or parts selected it changes only their routes and
  swaps no pins. Laid routes always may change; pins swap if they're on in
  **May change**. It's there once there are routes, and runs in the card as
  below. Route's own Improve and Combine differ: they first try every engine
  every way, for a better board to start from.
  What it hands over is trimmed of copper the board can do without: tracks
  the router laid between things joined some other way, such as by a pour
  you've added since, or that lead nowhere, and the vias that leaves going
  nowhere. A track to a via whose edge only just meets the pad stays. So it's
  worth running again after placing a pour. Tracks drawn or
  changed by hand stay (**Trim Dead Copper** takes those that lead nowhere).
  Then its tracks are laid more neatly where that costs nothing: bends in
  line with their neighbours', gaps even, tracks leaving pads straight, and
  fewer lying along one on another layer. No track gets longer or breaks a
  rule for it. One that left a pad on a slant goes straight out first where
  there's room, for one gentle bend more. The score doesn't count such bends.
  One that leaves its pad straight is never put on a slant for looks, and none
  gets a small dip it hadn't.
  If nothing better is found but the tracks can be laid more neatly, it offers
  that board and says only the looks changed: **Keep** or **×**, as below (with
  **Lay when done** on it's kept, as a better one is). Shorten Tracks doesn't.
  Route, when it works on a copy, and Shorten Tracks do the same.
  With **Looks** set to **neater**, it goes on to lay routes again in bundles,
  takes tracks straight out across a row of pads where they'd leave on a slant,
  and says how much more or less track that took. Stopped in that, it has the
  board from before it.
- **When Route works on a copy.** Stopping after Route with nothing to take
  up gives the list of ways above. Anything more works on a copy of the
  board: the card shows the board now beside the best found so far, and
  the swaps made. The board itself shows
  the best so far as it gets better: its tracks, vias, pours and what's left
  to route. That's only to look at, so clicks still find the tracks you had,
  and while you route a track by hand your own board shows. Better means
  fewer rules broken first, then fewer connections left to route, then a
  lower score (length, vias, bends and pads sharing a via into their pour); it's never worse than the board
  you had. **Sharing a via** in the figures counts those pads, on a board with any. Tracks drawn or changed by hand stay, so do the routes of nets
  with a pair or a length to keep, and parts never move.
  [How it's going](#how-its-going) shows as above, with a bar for each
  part, **Route**, **Improve**, **Combine** and **Neater**, ticked once it's over. A
  bar is the most that part may do: it often ends well before it's full,
  when nothing helps any more. If the board hasn't got better for a while,
  it may be time to stop.
  Click **Stop** to stop; **Resume** carries on where it was. **Keep**
  (or **Return**) takes the better board, routes and swaps together, as one
  undo; its swaps are then under Swaps to review. **×** (or **Esc**) goes
  back to the board as it was. A small board takes a minute or so and a large one
  many. Changing the drawing drops it, and a line in the card says so; saving
  doesn't. So that a stray click can't, Swaps, Nudges, Fix faulty, Sketch,
  Paint layer, Trim Dead Copper, Shorten Tracks and the ticks in Swaps to
  review are hidden until you keep it or go back.
- **Shorten Tracks** (the two arrows closing in, in the **Actions** card,
  or ⌘K) lays the router's
  routes again where that saves length, vias or bends, in the same card and
  with the same buttons. With tracks or vias selected it does
  only their routes; with none, the whole board, trimming dead copper
  first (so finish a track you've started by hand, or it goes). It takes
  the worst route first, and goes round again as each one gone shorter
  leaves room for the next; then it tries giving the worst the right of
  way over the routes across them. A new way is kept only when the whole
  board scores better, breaks no more rules and has no more left to route.
  No pins are swapped and nothing open is routed: that's Route. Tracks
  drawn or changed by hand stay, and so do routes into a pour and those of
  nets with a pair or a length to keep. It helps most on a board routed in
  stages, where early tracks still go round things since moved. It also takes
  needless turns out of tracks that are no longer than they need be.
  A track that squeezes round a pad of its own net to a via beyond stops at
  the pad, or goes through it to the via, and one whose end only touches a via
  goes on to its middle. (Route and Improve do all this too.)
- **Sketch a path.** **Sketch** in the Actions card arms a stroke:
  drag a rough line across the connections you want routed, and on
  letting go they're routed along it as a bundle, passing each part on the
  side the stroke does, side by side in the order they lie across it. A
  differential pair in the bundle goes as one, as **Route pair** routes it:
  the first along the stroke leaving room beside it, its partner along the
  first at the pair's gap. It
  takes the connections the stroke crosses (only the selected footprints',
  when some are selected). They show as suggestions, as above: **Return**
  lays them, a click lays one, **Esc** drops them. **Esc** while armed puts
  the stroke away.
- **Drag a route.** Drag a track the new router laid and the route is laid
  again to pass where you drag it, keeping the rest of its way: drag it
  over a part to take it round the other side. The new way shows as a
  ghost while you drag, and letting go lays it (one undo). Dragging it
  into open board changes nothing once it's pulled tight. A click just
  selects the track; dragging a selected track's corner handle still
  moves that corner by hand, which pins the route.
- **Paint a layer.** **Paint layer** in the Actions card arms a brush
  on the active copper layer (pick it first, as for routing). Brush over
  routes the new router laid and, on letting go, each that runs through
  the brushed area on another layer is laid again to be on the painted
  layer there, with vias where it changes, keeping its way elsewhere.
  It's one undo, and the card says how many moved and why any couldn't.
  The paint isn't kept; the routes keep their layers when parts move.
- **Routes follow their parts.** Drag a footprint and the new router's
  routes on its pads, or bending round them, are laid again as you go:
  the old tracks fade and the new way shows as a ghost, catching up with
  the drag. Let go (or nudge, turn or flip a footprint) and they're laid
  for real, in the same undo as the move. Each keeps going the same way
  round the pads and vias it bent round; if that no longer fits, it's
  found afresh, and if there's no way at all its old tracks stay. Tracks
  you drew yourself don't move.
- **New router** (in the **Options** card's Show row) shows the new router's
  ghost. While you route, it ghosts what the routing engine chosen in the
  **Options** card's Engine row would do from your last corner to the pad
  the dashed guide points at: the free space it searched on the current layer as faint triangles
  (the board less every other net's copper, grown by the gap each needs
  plus half the track), its shortest path through them as a thin line, the
  same path in 45° pieces (90° for a net kept to those) as a faint track, rings where it would add vias
  to pass under something on the other layer, and a note by the pad with
  the engine's name, the length and vias (or why it found no way). It adds nothing to the
  board; it's there to compare with the route you draw.
- **Routing engines.** The **Engine** row, in the **Route** activity's
  **Options** card, chooses how the router finds its way for the tools
  that route one way (Tab, Fix faulty, Suggest, Sketch, Paint, Re-route,
  Nudge, the mini-toolbar); Route tries every engine, the chosen one
  first, so it wins a tie. **Best of all** is the default. **Topological** finds a way
  through the free space between copper and pulls it tight; it can follow a
  sketch and use vias. **Maze** searches a fine grid (0.1 mm) round the
  two ends on every layer, taking a via where one fits, and searches the
  whole board when the box round the ends is blocked; it then lays the
  exact copper along the way it found. It can't follow a sketch.
  **Best of all** routes each connection with every engine and keeps the
  cheapest (shortest, fewest vias and bends, least pushed aside, as
  Route's Compare reckons it), so it takes about as long as both together;
  a sketch or painted layer is followed by Topological alone. The row
  shows a picture for each (a star for Best of all, a triangle cut into
  triangles for Topological, a path over a grid of dots for Maze), named in its tooltip. The choice is remembered for next time in the app, not
  saved with the drawing. A connection that's cheaper through a copper pour
  still joins through the pour, whichever engine is chosen.
- **One via for two routes.** Where an earlier route has a via on its way
  to a pad, a later route to that pad ends at the via when that saves one of
  its own and is the cheaper way, so a pad doesn't get two vias side by
  side. The router does this wherever it lays a route (Route, Suggest,
  Improve, Re-route); Sketch and Nudge keep to the line you drew. To put
  right two vias left by an older version, select a track of one and
  **Re-route** it. Delete the route the via belongs to and the other is left
  open there: the ratsnest shows it.
- **Vias in pads.** The **Vias in pads** row, in the **Route** activity's
  **Options** card, says whether the router may put a via in a pad: a via in a
  pad (allowed, as it is to begin with), or beside one on a short track.
  A via in a pad is shortest, but solder runs down its hole unless the fab
  fills and caps it, which costs more. Kept out, no via the router lays,
  pushes aside or suggests for stitching touches a pad of its own net,
  through-hole pads included; pads back to back on opposite faces are
  joined by a via beside them. Either way, a via the router puts beside a
  pad of its own net stands 0.2 mm or more off it, joined to it by a track,
  never just by touching it. A connection with no other way may have its
  via nearer, 0.05 mm or more off, still joined by a track. It's for the whole board, saved with the
  drawing, and one undo. Vias already in pads stay (a route to such a pad
  still uses the one there) until you click **Re-route … to match** (below),
  and you can put one there by hand. It's also **Vias in Pads On or
  Off** in ⌘K.
- **Re-route … to match**, in the **Actions** card, is there
  when routes laid earlier don't go by the options as they are now: a via in
  a pad with vias kept out, a via touching a pad's edge or nearer than
  0.2 mm to a pad of its net, or a track at another angle on a net kept to
  0/90° or 0/45/90°. Click it to lay just those again, with the engine chosen, as one
  undo. When you loosen an option (vias allowed in pads, or more angles) it
  offers the routes that might now be shorter, once, and changes only those
  that come out better. Tracks drawn by hand stay, and so do nets with a pair
  or a length to keep; a via in a pad moves if no hand-drawn track meets it,
  even one you put there yourself. When some must stay in pads, the tooltip
  of Vias in pads' second icon says so. A route with no other way stays as it was, and the line under the
  buttons says why; nothing that was joined is left open. Changing
  the engine or Push aside offers nothing. While Route's list or Improve's
  board is up it's dimmed, until you keep that or put it away. It's also **Re-route to match
  options** in ⌘K.
- The panel you had open (Route, say) and which of its cards and folds
  were open, Options included, come back when you open the drawing again:
  they're saved with it.
- Sketch, Paint, Nudge and pair routing need an engine that can follow a
  sketch. With Maze chosen they use Topological instead, and their status
  line says so ("Sketch uses the Topological engine").
- Properties edits the selected footprint's side (Top/Bottom), position and
  rotation.
- **Pads clear of holes.** When a footprint's bare holes come within one
  of its copper pads (a reversible hot-swap socket's do), Properties
  says so in a **Pads near holes** card, with **Notch pads clear of holes**: each such pad gets a
  round notch cut out round the hole, the hole's radius plus the fab's
  least gap from a hole to copper (**Hole to track**, 0.28 mm by default).
  The footprint is saved to the library, so every placement of it is
  cleared; a pad with a hole under its middle is left as it is. A notched
  pad is drawn, and goes to the Gerbers (copper, mask and paste), with the
  notch left out.

## Text on the board

**Aa** in the PCB toolbar puts your own text on the board, to be made with it: a
name, a version, a label beside a connector. Click where it goes, type its
words and press Return. Hold the button down, or right-click it, for
**Straight** or **Curved**, as on the sheet.

While the tool is in hand the PCB's details set its layer and face: **Silk**, on
the top, to begin with. Only the silkscreen is made; **Fab**, **Courtyard** and
**Notes** are for people reading the drawing. On the bottom it's mirrored, so it
reads true from below.

Click a text to select it, and its details have its words, layer, face,
position, letter height, angle and shape. A curved one has its arc's
**Radius** and which way it bends: **Up** over a circle, or **Down** round the
bottom of one. Drag it or nudge it with the arrows, **R** turns it a quarter
turn, **Other Side** puts it on the other face, and **Delete** removes it.
Double-click it to type its words again.

It's drawn on screen with the same strokes as in the Gerbers. None is printed on
a pad's bare copper, and Design Check says when a text runs over one.

## Making footprints

New footprints are drawn on the PCB, loose on the board, then saved to the
library, as schematic drawing is grouped and made into a part. The PCB
toolbar has the tools:

- **Pads:** surface-mount pad, through-hole pad, mounting hole, and a **grid**
  of pads. Each click drops one (or the grid, its first pad where you click);
  pads are numbered on from the highest so far. The grid's pad kind, how many
  across and down, and its pitch are set in the PCB's details while the tool
  is in hand.
- **Drawing:** line, rectangle and circle (two clicks: a circle's centre then a
  point on it) and arc (three clicks through it), drawn on the footprint
  layer and face chosen in the PCB's details, or picked in the Layers card:
  **Silk**, **Fab**, **Courtyard** or **Notes**, top or bottom.

Everything snaps to 0.05 mm (**⌥** for 0.01 mm). **Esc** drops the clicks so
far, then puts the tool away. Click a pad or line to select it (**shift/⌘**
adds more, or drag a box round them); drag or nudge with the arrows to move,
**R** (or **Rotate**) to turn a quarter turn about the selection's middle,
and **Delete** removes. A lone selected pad shows its number, place, size,
hole, rotation, shape and face in the details, all editable; a line its
layer, face and width.

**Save Footprint…** saves what's selected as a footprint, named in the save
dialog (in the library's `Footprints` folder). Its origin is the middle of
its pads, and it gets a reference on the silkscreen above its top edge. The
drafts stay on the board, so you can change them and save again; delete them
when you're done.

## Editing library parts and footprints

**Edit…** opens a library part or footprint in a sheet of its own, in place
of your drawing:

- **A part:** the pencil on its row in the Library activity. The part opens on
  a sheet with all the schematic tools and its details in the panel. Anything drawn beside it joins it when
  it's saved. A multi-unit part opens with its units side by side, and saves
  back as one part.
- **A footprint:** the pencil on its row in the Library activity's Footprints list. The
  footprint opens as loose pads and drawing on an endless board — solder mask
  filling the whole view, with no sheet or board edge — with the PCB's
  footprint tools. Zoom to Fit with nothing picked shows the footprint's area,
  whose middle is the footprint's origin.

A part's file (`.ecadpart`) opened from Finder or the command line is edited
in a window of its own, over a new drawing, whether or not it's in your
library. So is one opened with **File ▸ Open…**.

It opens zoomed in to fill the view, without the sheet's border and title
block, and the panel never shows the sheet's details: with nothing picked it
shows the part's own details, or the footprint's name and pad count. A bar along the bottom says what's being edited. Once something has
changed, **Save** appears there and as the toolbar's save button (the one
that otherwise saves a new part or footprint); it (or **⌘S**) writes
it back to the library: a part's copies in your drawing are redrawn from it
(one ⌘Z there puts them back, though not the file), and a footprint's
placements show its new pads and drawing. **Close** puts your drawing back as
it was, asking first if there are changes not saved. Your drawing is saved
before an edit starts, and left alone while it's put aside; opening another
drawing asks whether to save the edit first.

## Importing from KiCad

Under **File ▸ Import** (or ⌘K):

Importing footprints or symbols asks before it replaces a different file of the
same name in the library: **Replace**, **Keep What's There** or **Cancel**.

- **Import KiCad Footprint…** — adds `.kicad_mod` files to `Library/Footprints/Imported`.
  Pads with no copper (the paste windows KiCad draws over an exposed pad)
  are left out. A pad whose copper KiCad moves off its hole (a drill offset)
  keeps the hole where KiCad has it; footprints imported before this had the
  copper and hole swapped round, so import them again. A custom-shaped pad
  (a solder jumper's interlocking half, an antenna) keeps its own outline:
  it's drawn, routed to, poured round, checked and exported as that shape.
  Footprints and boards imported before this have the rectangle round it, so
  import them again too. While editing a footprint such a pad's **Shape** says
  **Custom**; picking another makes it that shape, for good.
- **Import KiCad Symbols…** — converts `.kicad_sym` symbols to parts in
  `Library/Imported`, one file per symbol; a multi-unit symbol stays one part
  with its units.
- **Import KiCad Schematic…** — opens a `.kicad_sch` (KiCad 6+) as a drawing:
  symbols, wires, net labels, text, no-connect flags, sheet size and title
  block. Power and ground symbols become net-label styles; units of one
  multi-unit symbol arrive as one part with separate units (once annotated:
  unnumbered units, U?, each stay their own part); buses,
  hierarchical sheets and images are skipped (and reported). It replaces the
  current window's drawing, unsaved until you Save As.
- **Import KiCad Board…** — opens a `.kicad_pcb` (KiCad 5 to 10) as a drawing:
  the board with its outline, the holes cut in it, tracks, vias, pours and keep-outs, and a
  stand-in schematic (a box per part) after it. A `.kicad_pro` with the same
  name beside it brings in the board's rules (a KiCad 5 board has its own in
  the file), and a `.kicad_dru` is noted and skipped. The board's footprints are saved in `Library/Footprints/Imported`, in a folder for the board, named
  after the board (`<board> R_0603`), so they never overwrite your own. A gap
  of up to 0.1 mm in the board's edge is closed. Copper a footprint only draws, a logo or
  an antenna, comes in as bare copper on no net that tracks and pours keep clear of, but for
  what's within 0.5 mm of the footprint's own pads: draw an antenna's join to its pad yourself. A
  pad's or footprint's own clearance comes in too, and tracks, vias, pours and Design Check keep to
  it in place of the nets' gaps, so a mounting hole can ask for room for its screw's head; a net
  tie's joined pads keep to their nets' gaps. What
  didn't come in exactly is reported. It
  replaces the current window's drawing, unsaved until you Save As.

## Keyboard

| Key | Action |
| --- | ------ |
| ⌘K | Command palette |
| ⌘N | New window |
| ⌘O / ⌘S / ⇧⌘S | Open / Save / Save As |
| ⌘Z / ⇧⌘Z | Undo / Redo |
| ⌘F | Find |
| ⇧⌘F | Find and Replace |
| ⌘A / ⌘C / ⌘X / ⌘V | Select all / Copy / Cut / Paste |
| W | Wire mode (schematic), or stop routing in the PCB |
| B | Bus mode (schematic) |
| Tab | While routing in the PCB, lay the new router's way to the next pad |
| R / F / L | Rotate / Flip / Fill (while routing, L is the next layer) |
| Page Up / Page Down | Work on the top / bottom copper |
| ← ↑ → ↓ (⌥) | Nudge (fine) |
| Delete / Backspace | Delete selection / last wire corner |
| = / − / 0 | Zoom in / out / fit |
| Esc | Cancel |

## On a Mac

Download `ecad-macos-arm64.dmg` from [Releases](https://github.com/daleobrien/eCad/releases/latest),
which has the newest build of main (or make it with `make macos`), open it and
drag eCad onto Applications. It needs macOS 14 or later, on Apple silicon.
From the source, `make install` builds it and puts it there.

Apple hasn't checked the app, so macOS won't open a downloaded copy at first.
Try to open it once, then choose **Open Anyway** in **System Settings ▸ Privacy
& Security**.

## On Linux

Download `ecad-linux-x86_64.tar.gz` from
[Releases](https://github.com/daleobrien/eCad/releases/latest) (or make it with
`make linux`), unpack it where you want to keep it, and run `./install.sh` in its
folder. That adds eCad to your apps, for you alone, makes it what opens
`.ecad` and `.ecadpart` files, and puts `ecad` in `~/.local/bin`.
The program stays in the folder you unpacked. For a newer eCad, unpack it and
run its `install.sh`; your drawings and your library stay as they are.

It needs Vulkan or OpenGL graphics drivers, and `curl` to fetch the examples.

To take eCad off, delete that folder, `~/.local/bin/ecad` and the files named
`com.daleobrien.eCad` in `~/.local/share`. Your own library is in
`~/.local/share/ecad`.

## In a browser

The web version is at [ecad.do.id.au](https://ecad.do.id.au): the same editor,
with nothing to install and its files kept in the browser. There's no account,
and your drawings aren't sent anywhere. The menus are under the button at the
left of the toolbar (on Linux too).

What it needs:

- A browser with WebGPU or WebGL 2 turned on. The page says so if it has neither.
- A computer or a tablet: a phone's screen is too small for the panels. A phone
  is told so, and can open it anyway.
- Some browsers can't route in the background, and the page warns of it. There
  it stops until each run ends, and Stop doesn't work.

Where drawings are kept:

- Drawings are saved as you work, a new one included, and are there when you
  come back. They're kept in that browser on that computer only, and
  **clearing the site's data clears them**: the copy that's yours for good is
  the one **Save** (**⌘S**) downloads. It opens in the Mac app, and the other
  way round.
- If the browser won't keep drawings, a bar along the page says so. Then save a
  copy before you close it.
- **Open…** (**⌘O**) lists the drawings kept in the browser, each with a
  **Delete** button, and **Open a File…** brings one in from your computer.
- With one drawing open in two tabs, a save in one shows in the other with the
  same **Reload** and **Keep Mine** as a file changed by something else.
- If eCad crashes the page says so. **Reload** goes on with the drawing as it was
  last kept, a moment before. If it crashes again, **Start a New Drawing** opens
  without it, and it's still in the Open list.
- The library is the browser's own copy. When the site brings a newer starter
  library, parts you've changed or deleted stay as you left them.

What's different:

- **Examples…** has the same boards as the Mac app.
- Exports, and **Print…**, download.
- **A link can open a drawing** from a public GitHub repo: put the file's place
  after `?open=`, as in
  `https://ecad.do.id.au/?open=daleobrien/ecad-examples/macro-pad/macro-pad.ecad`
  (the owner, the repo, then the file, as it is on the main branch). It opens as
  a copy of your own, kept in the browser beside your other drawings, and never
  over one of them. A name with spaces or symbols has to be written as it would
  be in any address (`36%20Keys.ecad`). Files in private repos can't be opened,
  and GitHub may take about five minutes to give out a change.
- There's one drawing at a time: **File ▸ New Drawing** takes this one's place,
  which stays in the Open list.
- Shortcuts are the same, but for those a browser keeps, such as **⌘N** and
  **⌘W**.
- **New Part from Pin Table** may make the browser ask whether eCad can read the
  clipboard.
- To import a KiCad board with its project's rules, pick its `.kicad_pcb` and
  `.kicad_pro` together.
- Comparing with commits needs the Mac app; comparing with another file works.
- There's no library folder to choose or show, and a datasheet can be a web link
  but not a PDF on your computer.

## Running eCad without a window

`ecad-server` runs the same checks, routing, edits and exports as the app,
from a script, from CI, or from an AI agent such as Claude. It reads and
writes the same files. See [server.md](server.md) for how to start it, the
commands, and the examples.
