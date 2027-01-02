# File formats

eCad keeps its own work in three kinds of file, writes a handful of small
text files for itself, and exports the usual formats for other tools. This
page describes them all. The code that reads and writes the eCad files is in
`crates/ecad-core/src/jobs/document.rs`; the data structures are in
`crates/ecad-core/src/data/model/` and `data/board.rs`.

| File | What it holds | Where |
| ---- | ------------- | ----- |
| `.ecad` | A drawing: its sheets, parts, wires and PCB | Anywhere |
| `.ecadpart` | One library part (a symbol with its details) | Under the library folder |
| `.ecadfoot` | One PCB footprint | `<library>/Footprints/` and the folders in it |

## The envelope

The three eCad files share one shape: gzip-compressed JSON, an envelope
around the data.

```json
{"format": "ecad.drawing", "version": 3, "revision": 0, "body": { … }}
```

- **`format`** is `ecad.drawing`, `ecad.part` or `ecad.footprint`. Opening a
  file of the wrong kind is refused.
- **`version`** is the body's version. Each kind has its own: currently 3 for
  drawings and footprints, 2 for parts. A file **newer** than the app understands is refused (rather than
  half-read and saved back damaged); an **older** one is upgraded as it loads.
- **`revision`** counts the additive changes since the version: new fields
  with defaults, which need no migration (below). A file from a **newer**
  revision still opens, with a note; one with none written is revision 0.
- **`body`** is the data, described below.

Reading is forgiving. A file that isn't gzipped is read as plain JSON, and a
bare body with no envelope still opens: its version comes from a `version`
key inside it (the Swift app's files carried `"version": 1`), or is taken as
current. **File ▸ Upgrade Files…** re-saves every file in the library at the
current version.

**The text form** (drawings, for version control) is the same envelope
and body, not compressed, written as JSON in a fixed order: the
envelope's `format`, `version`, `revision` and `body` first, every other
object's keys sorted, one per line and indented two spaces; a list of up
to eight plain values (a point, pin numbers) on one line. Writing the
same drawing twice gives the same bytes. It's read as any uncompressed
file is (`document::write_drawing_text`, `text_form`).

### Versions

| Version | Change |
| ------- | ------ |
| 1 | The Swift app's files: camelCase keys (`lineWidth`, `sheetSize`). |
| 2 | snake_case keys (`line_width`, `sheet_size`). Upgrading renames every key. |
| 3 | Footprints: `silk` became `graphics`, drawing tagged with its layer and face, and footprints gained `texts` and `attributes`. A version 2 footprint's silkscreen becomes front silkscreen. Drawings: copies that look the same share a shape (`shapes`; parts' `shape` and `changed`), and such a part has no `items`. Upgrading a version 2 drawing changes nothing: its parts have their items. |

### Revisions

| Kind | Revision | Added |
| ---- | -------- | ----- |
| Drawing | 0 | Everything before revisions were written. |
| Drawing | 1 | `hop_overs`, `nets`, `net_classes`, `class_rules`, `net_colours`; parts' `unit`, `units`, `grouped_from`, `grouped_placements`; pins' `current`; placements' `group`; the board's `fab` and `fab_limits`. |
| Drawing | 2 | `waivers`. |
| Drawing | 3 | Pours' `outline`, `priority`, `gap`, `spoke` and `keep_islands`. |
| Drawing | 4 | Wires' `laid`. |
| Drawing | 5 | The board's `routes`; classes' `style` (in `class_rules` and `net_classes`). |
| Drawing | 6 | Items of kind `bus`. An app from before can't open a drawing with a bus in it. |
| Drawing | 7 | Parts' `ports` (in `info`). |
| Drawing | 8 | Parts' `facts` (in `info`). |
| Drawing | 9 | Facts of kind `load`. |
| Drawing | 10 | Nets' `pair_gap`. |
| Drawing | 11 | Nets' `min_length`. |
| Drawing | 12 | The board's `teardrops`. |
| Drawing | 13 | Vias' `span` (blind and buried vias). An older app takes them as through vias. |
| Drawing | 14 | `blocks`; parts' `block`. An older app keeps them but doesn't update copies. |
| Drawing | 15 | Blocks' `settings` and `chosen`. |
| Drawing | 16 | Blocks' `folded`. |
| Drawing | 17 | `variants` and `variant`. |
| Drawing | 18 | `swapped`; parts' `swaps` (in `info`). |
| Drawing | 19 | Placements' `locked`. |
| Drawing | 20 | Boards' `keepouts`. |
| Drawing | 21 | Vias' `net`. An older app keeps it and finds a via's net from its copper only, so a via that only a pour reaches stays apart from it. |
| Drawing | 22 | `footprints`, the drawing's own copy of each footprint its board uses. An older app keeps them but goes on using the library's. |
| Drawing (version 3) | 0 | Revisions count again from 0 with version 3; revisions 1–22 above are of version 2. |
| Drawing (version 3) | 1 | `narrow_ends` on nets, `class_rules` and `net_classes`. An app from before keeps it, but doesn't narrow tracks. |
| Drawing (version 3) | 2 | Boards' `vias_in_pads`, and in the view `activity` and `routing_options` (in `cards`). An app from before keeps `vias_in_pads`, but its router still puts vias in pads. |
| Drawing (version 3) | 3 | In the view, `layer_grey`. An app from before shows the other layers dimmed, and saves the drawing without it. |
| Drawing (version 3) | 4 | Boards' `round_corners`. An app from before keeps it, but draws and exports the corners sharp. |
| Drawing (version 3) | 5 | Pads' `polygon`, in `footprints` and the board's loose pads. An app from before keeps it, but takes the pad as a rectangle of its `size`. |
| Drawing (version 3) | 6 | The style `"square"` (tracks at 90° only), on `class_rules`, `net_classes` and the board's `routes`. An app from before can't open a drawing that uses it. |
| Drawing (version 3) | 7 | The board's `fab_limits`' `bare_hole`. An app from before keeps it, but holds an unplated hole to `hole_track`. |
| Drawing (version 3) | 8 | The board's `fab_limits`' `plated_hole`. An app from before keeps it, but lets copper as near a plated hole as its ring does. |
| Drawing (version 3) | 9 | Pads' `clearance`, in `footprints` and the board's loose pads. An app from before keeps it, but holds copper to the nets' gaps. |
| Drawing (version 3) | 10 | Placements' `hide_reference` and `hide_value`. An app from before keeps them, but shows and prints both. |
| Drawing (version 3) | 11 | `unpaired`. An app from before keeps it, but still swaps the pins of those parts together. |
| Drawing (version 3) | 12 | Boards' `texts`. An app from before keeps them, but doesn't show or print them. |
| Drawing (version 3) | 13 | Boards' `copper_weight` in micrometres (`"35 µm"`) as well as ounces. An app from before keeps it, but takes the number as ounces, so 35 µm as 35 oz. eCad itself writes ounces. |
| Drawing (version 3) | 14 | Pours' `neck`. An app from before keeps it, but fills down to the fab's narrowest track. |
| Drawing (version 3) | 15 | The style `"arcs"` (tracks at any angle, their bends arcs), on `class_rules`, `net_classes` and the board's `routes`. An app from before can't open a drawing that uses it. |
| Drawing (version 3) | 16 | Boards' `expand_tracks`. An app from before keeps it, but draws and exports tracks as wide as they're drawn. |
| Drawing (version 3) | 17 | Boards' `cutouts`, and the curves of an edge (`shape`, of a board and of a cut-out). An app from before keeps them, but doesn't show, route round or cut the holes; a curved outline it has in short straight sides. |
| Part | 1 | `units` (multi-unit parts), pins' `current`. |
| Part | 2 | `ports` (in `info`). |
| Part | 3 | `facts` (in `info`). |
| Part | 4 | Facts of kind `load`. |
| Part | 5 | `swaps` (in `info`). |
| Footprint | 1 | Pads' `cuts`. |
| Footprint | 2 | Pads' `polygon`. An app from before keeps it, but takes the pad as a rectangle of its `size`. |
| Footprint | 3 | Pads' `clearance`. An app from before keeps it, but holds copper to the nets' gaps. |

**Adding** a field that has a default, and is left out of the file while it
has that default, is a new **revision**: bump the kind's revision in
`document.rs` and add a row here. Older files simply don't have it.

**Older apps keep what they don't know.** The drawing, its pages, title
block, parts, part details, items, board, placements and tracks, and
footprints and their pads, each keep any field they don't recognise and
write it back unchanged, so a file saved by a newer eCad and re-saved by an
older one loses nothing (it just doesn't show).

**Renaming, removing or changing the meaning** of a field is a new
**version**: bump the kind's version in `document.rs` and add the step to
`migrate`. An older app refuses a newer version rather than guess.

Each version and revision has a saved file under
`crates/ecad-core/tests/fixtures`, which `tests/it/format.rs` opens and saves
again; add one with each change.

Saving writes to a temporary file beside the target and renames it into
place, so a crash never leaves half a file. Autosave writes the drawing's own
file.

## Conventions

- **Units** are millimetres. A drawing's y axis points **up** (as in the Swift
  app); a KiCad import flips its y.
- **Points** are two-number arrays, `[x, y]`. A **size** is `[width, height]`.
- **Angles** are radians. Rotations are anticlockwise, except a text's angle
  (below).
- **Ids** are UUID strings. Parts, placements, tracks, vias and zones have one;
  one that is missing is made up as the file loads.
- **Colours** are `{"r": 0, "g": 0, "b": 0, "a": 1}`, each from 0 to 1.
- **Enum values** are camelCase strings (`"circle2pt"`, `"powerArrow"`), except
  line styles, which are snake_case (`"dash_dot"`), and copper layers.
- A field left out of a file takes its default; most optional fields are only
  written when they're set.

## Drawing (`.ecad`, `ecad.drawing`)

```json
{
  "sheet_size": [420, 297],
  "pages": [{"name": "Sheet 1", "parts": [ … ], "board": { … }}],
  "title_block": {"title": "", "revision": "", "date": "", "author": "", "company": ""},
  "view": { … }
}
```

| Key | Meaning |
| --- | ------- |
| `sheet_size` | Every sheet's size; A3 landscape (`[420, 297]`) if missing. |
| `pages` | The sheets, in tab order. |
| `title_block` | The sheet's title block; missing until first edited. |
| `view` | How the drawing was last seen, so it reopens the same way (below). |
| `hop_overs` | `true` to draw wires that cross without joining with one hopping over the other; missing means plain crossings. |
| `nets` | What the schematic says about nets, by net name: `{"+3V3": {"class": "Power", "current": 0.5, "voltage": 3.3}}`. Each may have `class` (a built-in class, `Signal`, `Power`, `Ground`, `Clock` or `High-speed`, or one of `net_classes`; missing to take one from the net's symbols and name), `current` (amps), `voltage` (volts), `priority` (`"low"` or `"first"`; missing for normal), `pair_with` (a net name), `pair_gap` (the gap kept between it and that net, mm, over both nets' clearances; with both sides set, the wider), `length` (the longest its routing may be, mm), `min_length` (the shortest it should be, mm; meanders make up the rest), `track_width` and `clearance` set by hand (mm), and `narrow_ends` (`true` or `false`: whether its tracks may be narrow at a pad too tight for them; missing to follow its class). Written only when some net has any. |
| `net_colours` | `"byClass"` or `"byRail"` to draw nets in colours on screen; missing means ink. |
| `waivers` | Design Check problems accepted on purpose: `key` names the problem (its rule and what it's about, such as `"unconnected:U1-2"`) and `reason` says why it's fine. Missing means none. |
| `blocks` | The drawing's blocks, placed as copies: each has an `id`, a `name`, its `parts` (as drawn when it was made or last updated, each with an id of its own) and, if it was made from parts on the board, a `layout`: `placements` (each `part` one of the block's parts), `tracks` and `vias`, in board millimetres as laid. A block may have `settings`, each `{"name": "Output", "choices": [{"name": "5 V", "values": {"<block part id>": "4k7"}}]}` (every choice giving a value to the same parts), and `chosen`, by copy id then setting name, the choice each copy has made (a setting a copy hasn't chosen takes its first choice); both left out when empty. `folded` lists the copies shown folded, as one box (left out when none). Missing means none. |
| `variants` | Versions of the design: each `{"name": "Lite", "parts": {"<part>": {"fitted": false}, "<part>": {"value": "4k7"}}}`, by physical part (a part's id, or the `group` its units share), what it changes: `fitted` (left out when fitted) and a `value` of its own (left out for the part's own). Missing means none. |
| `variant` | The name of the variant chosen; missing for the design as drawn. The BOM and placement files follow it. |
| `swapped` | Pin and gate swaps made and not yet reviewed, each `{"parts": ["<part>", …], "pins": [1, 2], "text": "R3: pins 1 and 2 swapped"}`: the placed parts it changed and the pin numbers it moved (`pins` left out for all their pins, a gate swap). Missing means none. |
| `unpaired` | Pairs of parts whose pins swap each on their own though they're back to back on the board, each `["<part>", "<part>"]` (a multi-unit part by its units' `group`). Missing means none: parts back to back swap together. |
| `class_rules` | The built-in classes' own track width and gap, where set: `{"power": {"track_width": 0.8}}`, and `style`, how the new router draws them (`"diagonal"`, 45°, if missing, `"square"`, 90° only, `"anyAngle"`, or `"arcs"`, any angle with each bend made as an arc, worked out as for `round_corners`), and `narrow_ends`, whether their tracks may be narrow at a pad too tight for them (`true` if missing). Missing values follow the board's (supply classes at least 0.5 mm wide). Written only when some are set. |
| `net_classes` | The drawing's own classes: `{"name": "Motor", "base": "power", "track_width": 1.0}`, each based on a built-in class (`signal`, `power`, `ground`, `clock`, `highSpeed`), with `track_width`, `clearance`, `style` and `narrow_ends` replacing the base's (missing keeps them). Written only when there are some. |
| `footprints` | The footprints the board uses, by the name its placements and parts give (`"0603"`, `"Lib:0603"`), each the same body a `.ecadfoot` file holds (below). The drawing's own copy is used before the library's, so the board opens whole without the library. Saving keeps one for each footprint the board uses that was found, and leaves out the rest. Written only when there are some. |
| `shapes` | Drawings of parts that two or more copies share, by an id (a fingerprint): `{"52f6…": {"items": [ … ], "from": "Switches/PG1350.ecadpart"}}`. Each shape is a copy's items taken back to where it sits (below), points on a 1e-10 mm grid; `from` names the library part when its first copy was linked. Written only when there are some. |

A **page** has a `name` (unique, ignoring case), its `parts`, and, on at most
one page of the drawing, the PCB as `board`.

### Parts

Everything on a sheet is a part: a plain line is a part of one item, a group
or a symbol is a part of several.

```json
{
  "id": "6f1c…",
  "items": [ … ],
  "info": {"prefix": "R", "index": 12, "name": "", "value": "100kΩ",
           "footprint": "0603", "manufacturer": "", "description": "",
           "datasheet": "", "fields": [{"name": "LCSC", "value": "C25803"}]},
  "link": {"path": "Resistors/100k 0603.ecadpart", "offset": [120, 80],
           "rotation": 0, "mirrored": false, "revision": "…"},
  "exploded_from": {"group": "…", "link": { … }, "info": { … }, "unit": { … }},
  "unit": {"group": "7b2e…", "number": 2, "count": 4, "name": "B"}
}
```

| Key | Meaning |
| --- | ------- |
| `items` | The drawing primitives, in sheet coordinates. Left out for a part drawn from a shape (`shape`). |
| `shape` | For a copy drawn from a shared shape: `{"of": "52f6…", "offset": [200, 50], "rotation": 30, "mirrored": true}`. Its items are the shape's, flipped left to right about the shape's origin when `mirrored` (missing for not), turned `rotation` degrees anticlockwise (missing for 0; a whole number of quarter turns is made exactly), then moved by `offset`, with its field labels showing its own `info`. `offset` is the copy's first pin (or its first item's first point). A shape the file doesn't hold is an error naming the part. |
| `changed` | With `shape`: the copy's items that aren't the shape's, each `[index, primitive]` in place of the shape's item at that index: a label moved, a pin marked not connected or renumbered by a swap. Missing when there are none. Items come back within 1e-9 mm (and radians) of where they were; a copy that wouldn't, or whose changes would be most of it, is saved whole with `items`. |
| `info` | A component's details; missing for plain drawing. `index` is missing until the part is numbered (shown as `R?`). `fields` are any extra name and value pairs; an `LCSC` field goes into the manufacturing BOM. `ports` are its interfaces, each `{"name": "I2C1", "kind": "I2C", "pins": [{"role": "SDA", "pin": 3}, …]}`: the kind is a built-in one (`I2C`, `SPI`, `UART`, `USB`, `CAN`, `JTAG`, `SWD`) or any other name, and each pin is by number; left out when there are none. `facts` are what its datasheet says matters around it, each with a `kind`, its `pins` (by number) and the `source` it comes from (left out if none): `{"kind": "decoupling", "farads": 1e-7, "within": 2.0}` (a capacitor to ground on each pin, `within` millimetres of it, optional), `{"kind": "load", "farads": 1.2e-11}` (a crystal's load capacitor to ground on each pin), `{"kind": "pull_up", "ohms": 10000.0}` and `pull_down` (`ohms` optional), `{"kind": "rated", "min": -0.3, "max": 3.6}` (volts; `min` optional) and `{"kind": "supply", "min": 1.8, "max": 3.6}`; left out when there are none. `swaps` are sets of its pins that can trade places on the board, each a list of pin numbers: `[[1, 2], [5, 6, 7]]`; left out when there are none. |
| `link` | For a copy of a library part: the library file (relative to the library folder), where the copy sits (its library origin's place, turn and mirroring), and a fingerprint of the library file it was drawn from. |
| `exploded_from` | For a piece of an exploded part: what it came from, so it can be put back. |
| `unit` | For a placed unit of a multi-unit part: the `group` shared by the physical part's units, this unit's 1-based `number`, the `count` of units, and its `name` (`A`, `B`…). Units share one reference and footprint; each is drawn and placed on its own. Missing for an ordinary part. |
| `units` | In a library part: one `{"name": "A", "items": [ … ]}` per unit of a multi-unit part. Empty for an ordinary part, whose drawing is `items`. |
| `grouped_from` | For a group made from several parts: the parts it was made from, in drawing order, so Explode can put them back. The group's current `items` are split between them by their item counts, so moving, turning or restyling the group carries through. |
| `block` | For a part of a placed copy of a block: `{"block": "…", "copy": "…", "from": "…", "offset": [10, 30]}`, the block, the copy (shared by its parts), the block's part it was made from, and how far the copy sits from where the block's parts are drawn. Missing for a part of no block. |
| `grouped_placements` | For a group: the board placements of the parts it was made from, taken off the board while grouped and put back when it is exploded. |

A part belongs on the board when it has `info` and at least one pin; its
`footprint` names the drawing's own copy in `footprints`, or else a file in
the library's `Footprints/` folder, or any folder in it.

### Primitives

```json
{"kind": "pin", "points": [[40, 30]], "line_width": 0.5,
 "color": {"r": 0, "g": 0, "b": 0, "a": 1}, "filled": false,
 "text": "VDD", "number": 3, "angle": 3.14159, "radius": 10,
 "pin_type": "power"}
```

Every primitive has a `kind` and `points`; the rest have defaults:

| Key | Default | Meaning |
| --- | ------- | ------- |
| `line_width` | 0.5 | Stroke width. |
| `color` | black | Stroke (and fill) colour. |
| `filled` | false | Solid rather than outline (shapes). |
| `line_style` | `"solid"` | `"dashed"`, `"dotted"` or `"dash_dot"` (lines and shapes). |
| `text` | `""` | A text's string, a pin's name, a net label's net. |
| `number` | 1 | A pin's number. |
| `angle` | 0 | A pin's direction, anticlockwise from +x. A text's angle: where its middle sits, clockwise from straight up. |
| `radius` | 0 | A pin's length. For text, the radius of the arc it follows (0 for straight text). |
| `field` | — | Text that shows one of the part's details: `"reference"`, `"value"`, `"name"` or `"footprint"`. |
| `hidden` | — | `true` for such a label that has been turned off. |
| `pin_type` | passive | `"passive"`, `"input"`, `"output"`, `"bidirectional"`, `"power"`, `"ground"`, `"openCollector"` or `"noConnect"`. |
| `name_hidden` | — | `true` when a pin's name isn't drawn. |
| `number_hidden` | — | `true` when a pin's number isn't drawn. |
| `no_connect` | — | `true` for a pin left open on purpose (drawn with ✕). |
| `current` | — | A power pin's current, in amps: what the part draws through it, for a part on more than one rail. Missing uses the part's Current field. |
| `laid` | — | `true` for a wire eCad laid from pin to pin: laid again round what's in the way when its parts move. Missing (or shaped by hand) leaves it where it is. |
| `net_style` | plain | How a net label is drawn: `"label"`, `"powerBar"`, `"powerArrow"`, `"ground"`, `"signalGround"` or `"chassis"`. |

What the `points` are depends on the kind:

| `kind` | `points` |
| ------ | -------- |
| `text` | Where the text sits. |
| `line`, `wire` | The corners, in order. |
| `rectangle` | Its four corners. |
| `circle2pt` | The centre, then a point on the circle. |
| `circle3pt` | Three points on the circle. |
| `arc2pt` | The centre, the start and the end (anticlockwise). |
| `arc3pt` | The start, a point on the way and the end. |
| `bezier` | The start, two control points and the end. |
| `pin` | Its free end, where wires connect; the pin runs `radius` long in the direction `angle`. |
| `netLabel` | Where it connects. |
| `bus` | The corners, in order. `text` names what it carries: `D[0..7]` (or `A[3:0]`), a list (`SDA, SCL`), a group (`I2C{SDA, SCL}`), or a mix. It joins nothing itself: wires ending on it are its entries, each named for a member by a net label. |

### The PCB

```json
{
  "outline": [[0, 0], [80, 0], [80, 50], [0, 50]],
  "origin": [300, 40], "scale": 2,
  "placements": [{"id": "…", "part": "…", "group": "…", "footprint": "0603",
                  "offset": [12.5, 30], "rotation": 0, "side": "bottom"}],
  "tracks": [{"id": "…", "layer": "top", "width": 0.25, "points": [[0, 0], [5, 5]]}],
  "vias": [{"id": "…", "at": [5, 5], "diameter": 0.6, "drill": 0.3}],
  "zones": [{"id": "…", "net": "GND", "layer": "bottom"}],
  "track_width": 0.25, "clearance": 0.2, "layer_count": 2,
  "thickness": 1.6, "copper_weight": "1 oz", "mask_colour": "Green",
  "finish": "HASL (lead free)", "fab": "jlcpcb",
  "fab_limits": {"track": 0.1, "gap": 0.1, "drill": 0.15, "via_diameter": 0.25,
                 "ring": 0.18, "hole_gap": 0.45, "pad_gap": 0.15, "via_gap": 0.2,
                 "hole_track": 0.28, "edge": 0.2},
  "auto_place": false
}
```

The board has its own millimetres. `origin` and `scale` place it on the sheet:
board point *p* is drawn at `origin + p × scale`.

| Key | Meaning |
| --- | ------- |
| `outline` | The board's shape, a polygon's corners in order. One with curves has them here as straight sides within 0.01 mm. |
| `shape` | The same outline with its curves (missing when it has none): its corners in order, `[x, y]`, or `[x, y, bend]` when the side on to the next corner is an arc. `bend` is the tangent of a quarter of the angle it turns through, more than 0 anticlockwise: 1 is half a circle. It counts only while its straight sides are `outline`'s; if an older app has changed `outline`, that's the shape. |
| `cutouts` | Holes cut in the board (missing when there are none): each an `id`, an optional `name`, an `outline` and, with curves, a `shape`, both as the board's own. |
| `placements` | One per physical part on the board: its `part` id (one unit of a multi-unit part), the `group` shared by that part's units, `footprint` name, where the footprint's origin sits (`offset`), its turn, its `side` (`"bottom"`, or missing for the top), and `locked: true` when it's kept where it is (missing when free). `hide_reference: true` and `hide_value: true` leave that label off the board and out of the Gerbers (missing when shown). A multi-unit part has one placement, not one per unit. A footprint on the bottom is mirrored left to right before it is turned. |
| `tracks` | Copper tracks: a layer, a width and the corners. |
| `vias` | Plated holes between layers; `diameter` 0.6 and `drill` 0.3 if missing. A blind or buried via has a `span`, the two layers it joins (`["top", "inner1"]`), joining those between too; missing for one through the whole board. `net` (a net's name) is the net it's on when no pad's copper reaches it, such as a stitching via that only a pour reaches; where a pad's copper does reach it, that pad's net wins. Missing for none. |
| `routes` | Routes the new router laid, so they can follow their parts: each with its `id`, `style`, track `width`, `from` and `to` points (with `from_pad` and `to_pad`, `{"placement": …, "pad": 0}`, when on a pad), its `legs` (one per layer, each a `layer` and the `wraps` it bends round in order: `{"around": {"kind": "pad", "placement": …, "pad": 1}, "offset": [0.8, 0]}`, or `"via"`/`"track"` with an `id`, or `"board"` for a fixed point), the ids of its `tracks` and `vias`, and a `fingerprint` of that copper as laid. A route whose copper no longer matches its fingerprint was changed by hand and is just tracks. Written only when there are some. |
| `zones` | Copper pours, each on one `layer` and joined to one `net`. Optional: `outline` (board millimetres; missing fills the whole board), `priority` (higher fills first; missing follows the net's kind), `gap` (a wider gap to other nets, mm), `spoke` (thermal spoke width, mm; 0.3 if missing), `neck` (the narrowest its fill may be, mm; missing is the fab's narrowest track, and it's never under that) and `keep_islands` (`true` keeps fill that reaches none of its net). The fill itself isn't saved: it's worked out from these. |
| `keepouts` | Keep-out areas (missing when there are none): each an `outline` (board millimetres, at least three corners), an optional `name`, an optional `layer` (missing for every layer; for parts, `"top"` or `"bottom"` means parts on that side) and whether it keeps out `tracks`, `vias`, `pours` and `parts` (each `true` or `false`; `true` if missing). |
| `track_width`, `clearance` | The Signal class's track width and gap; other classes and nets work theirs out from these (see `nets`). |
| `fab` | Who makes the board, for its minimums: `"jlcpcb"` (default), `"pcbway"` or `"custom"`. JLCPCB's depend on `layer_count` and `copper_weight`. |
| `copper_weight` | Each layer's copper, in ounces a square foot (`"1 oz"`) or micrometres (`"35 µm"`, or `um`), 35 µm to the ounce; ounces if there's no unit. eCad shows micrometres and writes ounces when the copper is changed, which older apps read too; a file in micrometres stays so until then. |
| `fab_limits` | The minimums for a `"custom"` fab, in mm: narrowest `track`, least `gap`, smallest plated `drill` and `via_diameter`, least `ring` round a plated hole, `hole_gap`, `pad_gap`, `via_gap` (via to track), `hole_track` (plated hole to track), `bare_hole` (an unplated hole to any copper; missing when it's `hole_track`), `plated_hole` (a plated hole's edge, a pad's or a via's, to other nets' copper; missing when only its ring's gap counts) and `edge` (copper to a routed edge). |
| `layer_count` | 1, 2, 4, 6 … 32. |
| `drafts` | A footprint being drawn: loose pads (`{"id": …, "item": {"pad": {…}}}`) and drawing (`{"item": {"graphic": {…}}}`), as in a footprint but in board millimetres, `back` meaning the board's bottom. Written only when there are some. |
| `texts` | The user's own text on the board: each an `id`, its `text`, where the middle of the words is (`at`, board millimetres), its `rotation` (radians anticlockwise seen from above; missing for none), `size` (a capital's height, mm; 1 if missing), `radius` (the arc it follows, mm: more than 0 arched over the arc's centre, less hung below it; missing when straight), `layer` (`"silk"` if missing, or as a footprint's; only the silkscreen is made) and `back: true` on the bottom, where it's mirrored before it is turned. Written only when there are some. |
| `auto_place` | Written only as `false`: footprints are then placed by hand rather than following the schematic. |
| `vias_in_pads` | Written only as `false`: the router keeps its vias out of pads of their own net. Vias already there, or put there by hand, stay. |
| `teardrops` | Written only as `true`: teardrops are added where tracks meet pads and vias, in the Gerbers and on screen (worked out from the copper, never saved as copper), and pours keep clear of them. Sharp corners between a net's copper are filled the same way with or without it. |
| `expand_tracks` | The most tracks grow on each side into the free space round them, mm, as a finish: in the Gerbers and on screen (worked out from the copper; the tracks' `width` stays as drawn). eCad sets 1 (Wide) or 10 (Fill). Missing for not at all. |
| `round_corners` | Written only as `true`: each bend in a track is made as an arc, in the Gerbers and on screen (worked out from the copper; the tracks' `points` stay the sharp corners). |

**Copper layers** are `"top"`, `"bottom"`, or `"inner1"` to `"inner30"`
counting down from the top.

### The view

`view` remembers how the drawing was last seen: the sheet shown (`page`, an
index), its `centre` (a sheet point) and `zoom` (pixels per millimetre, 0 to
fit the sheet), every sheet's own `pages` view, whether the library and
inspector were open (`show_library`, `show_inspector`) and which inspector tab
showed (`inspector_tab`: `"details"`, `"check"`, `"title"`, `"board"` or
`"layers"`), the panel open in the left panel (`activity`: `"library"`,
`"layers"`, `"route"`, `"check"`, `"pours"`, `"tidy"`, `"variants"`, `"cost"`,
`"changes"`, `"calculators"` or `"history"`; left out, or a name not known,
`inspector_tab` says),
which list the library showed (`library_list`: `"parts"` or `"footprints"`),
the library folders folded away (`library_collapsed`), the parts selected
(`selection`), the PCB layers switched off in the Layers card
(`hidden_layers`: each `{"copper": "top"}` and the like, `{"front": "fab"}` or
`{"back": "silk"}` for a face's drawing layer, or `"edge"`, `"holes"` or
`"ratsnest"`), and how the layers not being worked on look (`layer_mode`:
`"show"`, `"dim"` or `"hide"`; `layer_grey`, `true` when they're in grey, with
`layer_mode` then `"dim"`, which an app from before shows instead), and how
connections and pours are drawn on the PCB (`board`: `bundle`, connections between two footprints as one line,
on unless `false`; `congestion`, shading where many pass; `router_ghost`, the
new router's ghost while routing; `pour_shade`, `"solid"`,
`"see_through"` or `"faint"`; `pour_hatched`, `true` when pours are
shown hatched (left out otherwise; an app from before shows `pour_shade`
instead); `from_below`, the board seen from below;
`active_layer`, the layer worked on, as in `hidden_layers`; and
`stitch_pitch`, the stitching vias' spacing in millimetres, 5 if left out),
and which cards in the side panel were open (`cards`: `layers`,
`layer_groups_folded` (the Layers card's groups folded away, any of
`"front"`, `"inner"`, `"back"` and `"board"`), `part_details`, `placement`,
`interfaces`, `knows` (the Datasheet card),
`pins`, `net_pins`, `net_rail`, `rules`, `rules_all_nets`, `waived`,
`pours`, `connections`, `connections_all` (no longer used, written `false`) and `routing_options` (the
Route activity's Options card); each left out takes the app's
first choice). Files from before the Layers panel have
`board_layers` instead: the drawing layers shown besides the silkscreen (any
of `"fab"`, `"courtyard"` and `"user"`). It doesn't change the design; a file
without it opens fitted to the window.

## Part (`.ecadpart`, `ecad.part`)

The body is an array holding one part, as the Swift app stored it (a single
part object is also read):

```json
[{"id": "…", "items": [ … ], "info": { … }}]
```

The part is in library coordinates: its first pin end (or, without pins, its
first point) on the origin, on the grid. Placing it makes a copy whose `link`
records the file and where the copy sits. Library parts are listed in the
sidebar by their path under the library folder.

A **multi-unit part** (a dual op amp, a quad logic gate) is one library part
with a `units` array, one drawing per unit. `items` repeats the first unit's
drawing so that older readers and previews still show something. Placing it
puts one unit on the sheet at a time; the placed units share the part's
`info` (reference, value and footprint) through their `unit.group`, and each
carries the drawing of its unit. On the PCB they are one component: one
footprint, one BOM line. These keys are optional, so files with them stay at
the same format version; a build that doesn't know `units` reads the `items`
copy.

## Footprint (`.ecadfoot`, `ecad.footprint`)

```json
{
  "name": "Kailh_socket_PG1350_reversible",
  "description": "Kailh hot-swap socket",
  "pads": [
    {"number": 1, "shape": "rect", "center": [-3.275, -5.95], "size": [2.6, 2.6],
     "rotation": 0},
    {"number": 1, "shape": "rect", "center": [3.275, -5.95], "size": [2.6, 2.6],
     "rotation": 0, "back": true},
    {"number": 0, "shape": "circle", "center": [0, 0], "size": [3.429, 3.429],
     "rotation": 0, "drill": 3.429, "unplated": true, "no_paste": true}
  ],
  "graphics": [
    {"layer": "silk", "item": {"kind": "line", "points": [[-7, 6], [-7, 7]], "line_width": 0.15}},
    {"layer": "silk", "back": true, "item": { … }},
    {"layer": "fab", "back": true, "item": { … }}
  ],
  "texts": [
    {"kind": "reference", "text": "REF**", "at": [4.445, 1.905], "size": 1, "layer": "silk"},
    {"kind": "value", "text": "Kailh_socket", "at": [0, -8.89], "size": 1, "layer": "fab",
     "hidden": true}
  ],
  "attributes": {"exclude_from_bom": true}
}
```

A footprint is named after its file: a part with the footprint `0603` uses
`Footprints/0603.ecadfoot`, in whichever folder below `Footprints` (a KiCad-style `Library:0603` looks up `0603`),
unless the drawing keeps its own copy (`footprints`, above). A drawing's
copies are footprints of the current footprint version, so a new footprint
version must upgrade them too.
Its millimetres have y up, with the origin at the footprint's centre.

A footprint's **faces** are its own: its *front* is the face its part sits
on, its *back* the other. A footprint placed on the board's bottom puts its
front pads and drawing on the bottom and its back ones on the top.

| Pad key | Meaning |
| ------- | ------- |
| `number` | The symbol pin it connects to; 0 for a mechanical pad. Pads with the same number are joined inside the footprint, except surface pads on opposite faces (a reversible footprint's two copies of a pin), which the board's copper has to join. |
| `shape` | `"rect"`, `"roundRect"`, `"circle"` or `"oval"`. A pad with a `polygon` is `"rect"`. |
| `center`, `size`, `rotation` | Where it is, how big, and its turn. |
| `drill` | A hole's diameter (a slot's width). A pad with a drill is through-hole, on every layer. |
| `slot` | `[width, length]` of a slot, along the pad's own axes. |
| `drill_offset` | Where the hole sits from the pad's centre, along the pad's axes. |
| `back` | `true` for a pad on the footprint's back (KiCad's B.Cu). |
| `unplated` | `true` for a bare hole with no copper (KiCad's `np_thru_hole`), such as a mounting hole. |
| `clearance` | The gap other nets' copper keeps from this pad (from the hole's edge, for a bare hole), in millimetres, in place of the nets' own, wider or narrower; the board's minimums still count. A KiCad footprint's own clearance is put on each of its pads that has none. Missing for the nets' gaps. |
| `roundrect_ratio` | A rounded pad's corner radius, as a fraction of its shorter side (KiCad's default is 0.25). |
| `mask_margin`, `paste_margin`, `paste_ratio` | The pad's own solder-mask and paste margins, when it sets them. |
| `no_paste`, `no_mask` | `true` for a pad with no paste, or no mask opening. |
| `cuts` | Round notches cut out of the copper, each `{"at": [x, y], "radius": r}`: its centre from the pad's centre (footprint millimetres, not turned with the pad) and radius. Written only when there are some. |
| `polygon` | The copper's own outline, for a pad that's none of the shapes (a KiCad custom pad): its corners, `[x, y]` each, from the pad's centre along the pad's own axes. `size` is then the box round it, which needn't have the pad's centre in its middle: `center` is on the copper, where tracks go. A hole in the copper is reached by a cut of no width from the outside. Written only when there is one. |

**`graphics`** is the drawing on the footprint's layers: each entry has a
`layer` — `"silk"` (silkscreen), `"fab"` (the part's outline, for assembly
drawings), `"courtyard"` (the area to keep clear) or `"user"` (notes) —
`back` for the back face, and the `item`, a primitive (line, rectangle,
circle, arc or curve) in footprint millimetres.

**`texts`** are where the part's `"reference"` and `"value"` go, and any
`"user"` text, each with its `text` as KiCad wrote it (`REF**`, `%R`), its
centre `at`, `rotation`, letter `size`, `layer`, `back` and `hidden`.

**`attributes`** (all false unless set): `through_hole`, `board_only` (nothing
is fitted), `exclude_from_bom`, `exclude_from_positions` and `not_fitted`.

## eCad's own files

eCad keeps a few small text files in its state folder:
`~/Library/Application Support/eCad` on macOS, `$XDG_STATE_HOME/ecad`
(`~/.local/state/ecad`) on Linux, `%APPDATA%\eCad` on Windows.

| File | Contents |
| ---- | -------- |
| `recent.txt` | File ▸ Open Recent: one path per line, most recent first, at most 10. |
| `window_state.txt` | The window's place and size: `x y width height` in points. |
| `toolbar-schematic.txt`, `toolbar-pcb.txt` | A custom toolbar: one item id per line (`select`, `place-wire`, `no-connect`, `route` …), with `space` and `flexible-space` between groups. Missing means the default layout. |

The library folder is chosen at launch as described in
[the parts library](library.md).

## Exports

| Export | Files |
| ------ | ----- |
| **File ▸ Export ▸ BOM (CSV)** | A bill of materials, one row per part, with a header row. |
| **File ▸ Export ▸ KiCad Netlist** | A KiCad `.net` netlist of components and nets. |
| **File ▸ Export ▸ SVG** | The shown sheet as an SVG picture. |
| **File ▸ Export ▸ Manufacturing Files…** | One zip, *name*` manufacturing.zip`, of files named after the drawing (*name*): Gerber copper layers *name*`-F_Cu.gbr`, `-In1_Cu.gbr` …, `-B_Cu.gbr`; solder mask `-F_Mask.gbr`, `-B_Mask.gbr`; paste `-F_Paste.gbr` (and `-B_Paste.gbr` with bottom pads); silkscreen `-F_SilkS.gbr` (and `-B_SilkS.gbr` with bottom parts); the outline `-Edge_Cuts.gbr`; Excellon drill files *name*`.drl` (plated holes) and *name*`-NPTH.drl` (bare holes, when there are any), with slots routed (`G85`); and for assembly *name*`-bom.csv` (`Comment,Designator,Footprint,LCSC Part #`, the last from the part's `LCSC` field, or without one from eCad's own table of common parts), *name*`-positions.csv` (`Designator,Mid X,Mid Y,Layer,Rotation`), leaving out parts whose footprint is board-only, not fitted, or excluded from that file, and *name*`-fabrication.txt` (the board's specifications). |
| **File ▸ Export ▸ Board (STEP)…** | *name*`.step` (ISO 10303-21, AP214, millimetres): the bare board as one solid, or one for each piece its cut-outs leave, from z = 0 up to the board's thickness, with its cut-outs and its pads' holes and slots. No vias, parts or copper. |
| **File ▸ Export ▸ KiCad Board…** | *name*`.kicad_pcb` (file version 20241229, KiCad 9 or later): the edge and cut-outs, placed footprints with nets and fields, tracks, vias, filled pours, keep-outs and text, its top left corner 50 mm in from the page's. And *name*`.kicad_pro` (project version 3): the constraints, net classes and which net is in which, and nothing else of a project. |

## Imports

| Import | Becomes |
| ------ | ------- |
| **File ▸ Import ▸ KiCad Footprint…** (`.kicad_mod`, KiCad 5 or later) | `.ecadfoot` files in `<library>/Footprints/Imported/`, with pads on their faces (F.Cu or B.Cu), holes, slots and pad details, the drawing on each face's silkscreen, fab, courtyard and user layers, the reference and value text, and the attributes. |
| **File ▸ Import ▸ KiCad Symbols…** (`.kicad_sym`) | `.ecadpart` files in `<library>/Imported/`, one per symbol or per unit. |
| **File ▸ Import ▸ KiCad Schematic…** (`.kicad_sch`) | A new drawing, including its no-connect flags. |
