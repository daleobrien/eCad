# eCad — Rust + GPUI port and progress log

The port from Swift to Rust and GPUI is finished, and the Swift sources are
no longer in the repository. This page keeps the decisions that still hold
and the dated progress log, which carries on for all work since. What's done
and what's left is in [`roadmap.md`](roadmap.md); how the files look is in
[`file-formats.md`](file-formats.md). The port's phases (0–9, named in the
early log entries) and the other finished plans the log names are in git
history.

## Decisions

- **`ecad-core` has no UI.** The model, geometry, netlist, checks and formats
  are there and unit-tested; `ecad-app` owns windows, drawing and input.
- **The file format is our own.** It isn't bound to what Swift's `Codable`
  wrote; version 1, the Swift app's camelCase files, is migrated on load.
- **Nightly toolchain.** GPUI tracks recent nightly; `rust-toolchain.toml`
  sets it.
- **GPUI is pinned to an exact version** (in `Cargo.toml`): its API is
  pre-1.0, and minor releases rename things.

## Progress log

- **2026-11-27:** Workspace scaffolded; `ecad-core` geometry ported with tests;
  GPUI window draws the A3 sheet and grid; new-format converter added;
  `Makefile`, `Info.plist`, CI updated.
- **2026-11-27 (Phase 2):** `ecad-core` now has the full schematic model, board
  data types, primitive/part geometry, gzip, the versioned file envelope,
  netlist, wire-tidying and pin tables. 40 tests pass (the Swift suite ported).
- **2026-11-27 (Phase 3a):** the app loads a converted drawing (path argument)
  and paints the page: sheet, 10 mm dot grid, border, title block, all
  primitives (lines, rectangles, circles/arcs, Béziers, wires, pins, net labels
  and their power/ground symbols) and text. Zoom is fit-to-window; interaction
  (select/move/wire/pan/zoom) is next.
- **2026-11-27 (Phase 3b):** interaction on the canvas: click / shift- or
  ⌘-click selection, rubber-band selection, hover highlight, drag to move with
  grid snapping (⌥ for 1 mm), arrow-key nudge, ⌘A select all, Delete, R rotate,
  F flip, L toggle fill, scroll-wheel zoom at the cursor, middle-drag pan, 0 to
  fit and ± to zoom. Undo, control-point dragging, wire mode, text editing and
  the clipboard are still to come.
- **2026-11-27 (Phase 3c):** snapshot undo/redo (⌘Z / ⇧⌘Z) covering moves,
  rotate/flip/fill, delete and nudge; ⌘S saves to the opened file (writing the
  new gzip envelope), ⇧⌘S is Save As and ⌘O opens a file, both through the
  native GPUI path prompts. Startup now carries the file path through so Save
  lands in the right place.
- **2026-11-27 (Phase 3d):** control-point dragging for a selected primitive
  (wire/line/rectangle/circle/arc/Bézier/text/pin/net label) with handles drawn
  on the canvas and grid snapping (⌥ for 1 mm); and wire drawing: W enters wire
  mode, clicks add corners (L-routed, previewed to the cursor), double-click or
  Return finishes a wire, Backspace removes the last corner, Esc cancels/leaves.
  Both are undoable.
- **2026-11-27 (Phase 3e):** in-place text editing: double-click a text, net
  label, pin name or a part's reference/value/name/footprint label to edit it on
  the sheet with a small overlaid input box (Return or click-away commits, Esc
  cancels, Backspace deletes; a reference is parsed and the part's fields are
  re-synced). In-window clipboard: ⌘C / ⌘X / ⌘V copy, cut and paste the
  selection, with pasted copies offset by a grid step and selected.
- **2026-11-27 (Phase 4a):** window chrome begins: a top toolbar (Select / Wire
  mode toggle, zoom − / +, Fit) and a bottom row of page tabs to switch pages,
  laid over the canvas; fit now leaves room for both bars. Switching pages
  clears the selection, any text edit and the wire state.
- **2026-11-27 (Phase 4b):** a second toolbar row adds a Place button for each
  primitive (text, line, rectangle, 2/3-point circle and arc, curve, pin, net
  label) that inserts a template centred in the view and selects it, plus line
  width presets and a colour palette that set the ink for new items and restyle
  the current selection. New wires use the current ink.
- **2026-11-27 (Phase 4c):** a left **Library** sidebar (toolbar toggle
  "Library") lists the `.ecadpart` files under the repo `Library` folder (or
  Application Support), and clicking one places a linked, automatically numbered
  copy at the view centre. A right **Part Details** inspector (toggle "Details")
  shows the selected part's reference, editable fields (prefix, index, name,
  value, footprint, manufacturer, description, datasheet) edited in place,
  label-visibility toggles (reference/value/name/footprint and pin names) and
  the pin table. Fit insets account for whichever panels are open.
- **2026-11-27 (fix):** the drawing now ignores pointer and scroll events that
  land on the toolbar, the page tabs or an open panel, so clicking in the
  sidebar, inspector or their scrollers no longer changes the schematic (a drag
  that begins on the sheet still completes normally).
- **2026-11-27 (Design Check):** ported the schematic ERC rules to `ecad-core`
  (`DesignCheck`) and added a **Check** tab to the right panel. It lists errors
  and warnings — unconnected/single-pin nets, fighting outputs, unsupplied power
  pins, duplicate or missing references, and loose wire ends / unattached net
  labels. Clicking an issue switches to its page, selects the part and centres
  the view; the current page's issues are ringed on the sheet (red errors,
  orange warnings). Toolbar icons + tooltips are now tracked in Phase 7.
- **2026-11-27 (housekeeping):** the converted drawing and library are
  committed; the one-off converter and the Swift-era Python generators in
  `Tools/` were removed, along with the `make library/footprints/convert/git-diff`
  targets.
- **2026-11-27 (Phase 4d):** **Find** (⌘F) opens a centred search box that
  jumps to the first matching part by reference, or to a net by name (switching
  page, selecting the hit and centring it).
- **2026-11-27 (Phase 4e):** the title block is edited **in place** on the
  sheet: clicking a cell of the block (title, revision, date, author, company)
  starts an editor over that cell and the corner redraws live. The block is now
  laid out in distinct cells (author and company each have their own), with the
  cell geometry shared from `render` so drawing and hit-testing agree. The right
  panel's **Title** tab offers the same fields as an alternate. Edits create the
  `title_block` on first change and take part in undo/redo.
- **2026-11-28 (Phase 4f):** **New IC** (second toolbar row) opens a modal dialog
  that builds a symbol from a pasted datasheet pin table using the core
  `PinTable`. It has Name/Prefix/Footprint fields, a layout choice (power-left,
  split, package), a multi-line pin-table box, and a live pin count; ⌘V pastes
  from the system clipboard and ⌘↩ (or **Create**) places the numbered part in
  the view centre. Escape cancels.
- **2026-11-28 (Phase 4g):** **BOM** and **Netlist** export buttons (second
  toolbar row) write the drawing out through a save prompt. The BOM is a CSV
  grouped by part/value/footprint with reference lists and quantities
  (`ecad_core::Bom`); the netlist is KiCad's legacy `version D` file with
  components and pin nodes (`Netlist::kicad_netlist`). Both are pure, tested
  core functions.
- **2026-11-28 (Phase 4h):** **SVG** export (second toolbar row) writes the
  current page as a standalone vector file (`ecad_core::Svg`). It draws the sheet
  border, the title block and every primitive (lines, rectangles, arcs/circles as
  polylines, cubic Béziers via `path`, pins with numbers and names, net-label
  symbols) with real UTF-8 `<text>`, so `Ω`, `µ` and `°` render without a font
  backend. Chosen over hand-rolled PDF because PDF base-14 fonts lack `Ω`; the
  SVG is exact and converts to PDF/PNG with any viewer or tool.
- **2026-11-28 (Phase 5a):** the PCB now renders on its sheet: the area panel,
  the board shape, footprints (silkscreen, copper pads, drill holes, reference),
  tracks coloured per copper layer, and vias. Board geometry
  (`BoardPlacement::world`, `Board::content`/`frame`, `Footprint`/`Pad` bounds)
  and a name-based footprint lookup (`footprints::find`) live in `ecad-core`; the
  app resolves each placement's footprint from `Library/Footprints` (cached) and
  paints the board over the sheet. Read-only for now; interaction is next.
- **2026-11-28 (Phase 5b):** the PCB is now editable in place: click a footprint
  to select it (shift/⌘ toggles), drag to move (0.5 mm steps, ⌥ for 0.1 mm),
  **R** rotates the selection, the arrow keys nudge it, drag inside the board to
  band-select, drag a corner handle to reshape the outline, and drag the panel
  to move the board on the sheet. Selected footprints get a halo and hover is
  shown; a right-panel **Board** tab lists size, scale, layers, stack-up and
  counts. Moves, reshapes and rotations are undoable.
- **2026-11-28 (Phase 5c):** **Route** (second toolbar row) turns on the router:
  clicks drop corners with 45° bends, snapping to pads, track corners and vias;
  the pending track previews faintly with a cross cursor. While routing **L**
  cycles the copper layer, **V** adds a via and switches layer, **Enter**
  finishes the track, **Backspace** removes the last corner, and **Esc** / **W**
  stop. Tracks use the board's width and finished routes are undoable.
- **2026-11-28 (Phase 5d):** ported the copper model to `ecad-core`
  (`BoardCopper`): pad→net sites, track/via/pad connectivity (union-find), the
  per-net spanning-tree **ratsnest**, and board DRC — copper spacing between
  different nets, unrouted nets, and parts/tracks off the board. The PCB draws
  the blue **ratsnest** of connections still to route, and the board DRC issues
  appear in the **Check** panel (mapped to sheet coordinates, so clicking one
  reveals the spot). Zone-fill rendering is still to come.
- **2026-11-28 (Phase 5e):** **Fab** (second toolbar row) prompts for a folder and
  writes the manufacturing set: Gerber X2 copper per layer (with zone fill),
  solder mask, paste, silkscreen outlines and board edge; an Excellon drill
  file; JLCPCB-style positions and BOM CSVs; and a fabrication note. It all
  lives in `ecad-core::gerber` (pure and tested). Silkscreen reference text is
  left out of the Gerber, since that needs font glyph outlines.
- **2026-11-28 (file versions):** every file kind now carries its own version and
  the loader enforces it — newer files are refused with a clear message and older
  ones are migrated up. The first migration upgrades the old Swift (v1, camelCase)
  files to v2 by snake-casing keys, so pre-converter drawings open with their real
  data (the copied 36Keys drawing went from an A3-defaulted load to its true
  860×594 sheet). `document::inspect` reads a file's format and version without
  decoding the body. An **Upgrade** toolbar button re-saves every `.ecad`,
  `.ecadpart` and `.ecadfoot` under the library at the current version
  (`document::upgrade_library`, idempotent), and also re-saves the open drawing
  if its file isn't current. This also fixed a latent bug: library part files
  hold an *array* of parts, which the reader now accepts (and writes back as an
  array), so placing from the library works again.
- **2026-11-28 (menus):** moved the crowded second toolbar row's less-used
  actions into the macOS menubar so the toolbar fits a narrow window: **File**
  (Open, Save, Save As, and **Export ▸** BOM / KiCad Netlist / SVG /
  Manufacturing Files), and **Tools** (New IC, Annotate Parts, Route Tracks,
  Upgrade Files). Menu items dispatch GPUI actions handled by the active
  window's sheet.
- **2026-11-28 (icons + tooltips):** the first and second toolbar rows are now
  compact vector icons (a `render::Icon` set drawn with `PathBuilder` on a 24×24
  grid, ported from the Swift `ToolbarIcons`), each with a hover tooltip, so the
  toolbar no longer overflows a narrow window. Select/Wire, zoom ± / Fit, the
  place tools and the Library/Details/Check/Title/Board toggles are all icon
  buttons; line-width presets keep their numbers.
- **2026-11-28 (autosave + shortcuts):** edits now save themselves about 1.2 s
  after they stop (debounced, only for drawings that have a file path), and the
  menus carry key equivalents (⌘Q, ⌘N, ⌘O, ⌘S, ⇧⌘S, ⌘Z, ⇧⌘Z, ⌘F) registered with
  `cx.bind_keys`, plus a new **Edit** menu (Undo/Redo/Find). The duplicate
  command-key handling in `on_key` was removed so a shortcut never fires twice.
- **2026-11-28 (panning):** the sheet can finally be moved: two-finger scroll
  pans the view (⌘-scroll zooms around the pointer instead), and a new **Pan**
  (hand) tool in the first toolbar row pans by dragging anywhere. Middle-button
  drag still pans too.
- **2026-11-28 (board copper editing):** in the PCB you can click a **track or
  via** to select it (shift/⌘ toggles), it gets a blue halo, and **Delete**
  removes the selected copper. **F** flips selected footprints between the top and
  bottom side (bottom pads draw blue).
- **2026-11-28 (board inspector):** the **Board** panel is now editable: click
  **Scale**, **Width** or **Height** to change them (width/height resize the
  outline, keeping its corner; custom outlines scale uniformly), and selecting one
  footprint shows a **Placement** section with **Top/Bottom** buttons and editable
  **Rotation** (degrees), **X** and **Y**. All changes are undoable and autosaved.
- **2026-11-28 (zone fill on screen):** copper **zones** (pours) now render on the
  board as a faint fill in their layer's colour (the Gerber already wrote them;
  clearance cut-outs exist only in the Gerber).
- **2026-11-28 (silk text in Gerber):** silkscreen reference designators are now
  written into the Gerber legend layers as stroked text (a small built-in stroke
  font for A–Z and 0–9), mirrored on the bottom side.
- **2026-11-28 (KiCad import: footprints):** **Tools ▸ Import KiCad Footprint…**
  loads `.kicad_mod` files (KiCad 6+) through a new S-expression parser in
  `ecad-core::kicad` and writes them to the library's `Footprints` folder (pads,
  F.SilkS outlines, y-flipped to eCad). Symbol-library and schematic import come
  next.
- **2026-11-28 (KiCad import: symbol libraries):** **Tools ▸ Import KiCad
  Symbols…** reads `.kicad_sym` libraries and writes each symbol (per unit) as an
  `.ecadpart` under the library's `Imported` folder — geometry (rectangle,
  polyline, circle, arc, bezier, text), pins with names/numbers/types, reference
  and value labels, and part info from properties.
- **2026-11-28 (KiCad import: schematics):** **Tools ▸ Import KiCad Schematic…**
  converts a `.kicad_sch` (KiCad 6+) into a drawing: symbols from `lib_symbols`
  (geometry, pins, labels, info; power symbols become net-label nets), wires,
  net/global/hierarchical labels, text, polylines, no-connect flags, sheet size
  and title block. It replaces the current window's drawing (unsaved until Save
  As).
- **2026-11-28 (window restore):** the window remembers its size and position in
  `~/Library/Application Support/eCad/window_state.txt` and restores them on the
  next launch. (GPUI 0.2.2 has no accessibility API, so icon names remain the
  hover tooltips.)
- **2026-11-28 (code layout + tests):** the largest modules were split into
  folders — app `render/` (`mod`, `primitives`, `title`, `board`, `icons`) and
  `sheet_view/` (`mod`, `input`, `edit`, `panels`, `dialogs`, `files`, `find`,
  `history`, `board`), and core `kicad/` (`mod`, `sexpr`, `footprint`, `symbol`,
  `schematic`, and later `board/`) and `gerber/` (`mod`, `writer`, `manufacturing`, `font`). Added
  tests for through-hole pad import, malformed S-expressions, pad outlines, the
  part-array envelope round-trip and cross-page BOM grouping (68 tests).
- **2026-11-28 (Phase 8.1, Linux groundwork):** shortcuts and ⌘/Ctrl-click use
  the `secondary` modifier; new `paths` (data and state folders per platform)
  and `library_location` (run-time library search, seeding the user library
  from the bundle) modules in the app; `ecad_core::fsutil::write_atomic` makes
  drawing, part, footprint, upgrade and recent-list writes atomic. `make app`
  now copies `Library/` into the bundle's Resources. 18 new tests.
- **2026-11-28 (Phase 8.2–8.3, toolbar and text):** the two toolbar rows are
  replaced by one Swift-style row of rounded groups, with separate schematic
  and PCB layouts (`toolbar/` holds the item catalogue and layouts as tested
  data; `sheet_view/{toolbar,commands,inspector_tabs}.rs` draw and run them).
  Buttons grey out when they don't apply; line width and colour open pop-ups;
  the inspector's tabs moved into the panel. Group/Explode ported to
  `ecad_core::grouping`. Rotated text now follows the Swift layout
  (`render/text_layout.rs`): straight text turns and stays readable, arc text
  is laid out per character, pin and net-label text turn with their pin or
  label; turned runs are drawn as SVG (`render/{text_svg,labels}.rs`) because
  GPUI can't rotate shaped text. The app reopens the last drawing at launch.
- **2026-11-29 (Phase 9.1–9.2, KiCad footprints):** the footprint importer
  reads KiCad 5 and 6+ footprints in full: old-style arcs (they used to be
  dropped), silkscreen, fab, courtyard and user drawing on both faces, the
  reference and value text, attributes, and pad slots, offsets, corner ratios,
  margins and custom shapes. Footprints are now version 3 (`graphics`,
  `texts`, `attributes`), with the v2 `silk` list migrated on load; the types
  live in `ecad_core::footprint`. Back silkscreen goes to the Gerber for the
  face it lands on. 6 new tests.
- **2026-11-29 (Phase 9.3, footprints on the board):** `render/footprint.rs`
  draws each footprint's drawing on the face it lands on (faint on the far
  face), its reference and value text where it places them, and the fab,
  courtyard and user layers when **Show** turns them on (saved in the view as
  `board_layers`). 2 new tests.
- **2026-11-29 (Phase 9.4, manufacturing):** pad sites carry the hole (offset
  if need be), slot ends, corner radius and mask and paste reach from the
  footprint; the Gerbers use them, the drill files route slots with `G85`, and
  footprint attributes keep parts out of the BOM and positions. The board
  draws slotted and offset holes where they are. 2 new tests.
- **2026-11-29 (Phase 9.5, courtyards):** `ecad_core::courtyard` reports parts
  whose courtyards overlap on a face of the board, in the design check;
  automatic placement keeps footprints clear of courtyards
  (`Footprint::keep_out`). `BoardPlacement::world_rect` replaces the two copies
  of "a footprint box on the board". Circles, round pads and arcs are now drawn
  with pieces a couple of pixels long, so they stay round when zoomed in.
  3 new tests.
- **2026-11-30 (pad picking):** clicking a pad picks it as well as its
  footprint; `ecad_core::net_highlight` works out its net, the schematic's
  wires, labels and pins on it, the board's pads on it and the copper joining
  them, and both views light them up (`sheet_view/pad_select.rs`). The PCB's
  details show the pad. `BoardPlacement::local` and `Pad::contains` find the
  pad under the pointer. 4 new tests.
- **2026-11-30 (net picking):** clicking a wire, net label or pin on the
  schematic picks its net too (`NetHighlight::of_item`): the board lights the
  net's pads and copper, the schematic its wires, labels and pins. 1 new test.
- **2026-11-30 (drawing footprints):** the PCB toolbar draws new footprints
  loose on the board (`ecad_core::draft`): surface-mount and through-hole
  pads, mounting holes and grids of pads, and lines, rectangles, circles and
  arcs on a footprint layer and face. Drafts select, move, nudge and delete
  like copper; a lone one's numbers edit in the details
  (`ecad_core::draft_edit`); **Save Footprint…** writes the selected ones to
  the library (`Board::footprint_of`). 5 new tests. Not yet: dragging a drawn
  shape's points, and text.
- **2026-11-30 (turning pads):** R and Rotate turn selected drafts a quarter
  turn about their middle (`Board::rotate_drafts`), pads turning their shape;
  a lone pad's rotation edits in degrees. 1 new test.
- **2026-11-30 (Save Part…):** the schematic toolbar has Save Part…, with the
  Save Footprint… icon: group the selection if need be, make it a part, and
  save it to the library.
- **2026-11-30 (linked selection):** a part selected on the schematic shows
  its footprint selected on the PCB and the other way round. A placement
  whose footprint isn't in the library is drawn and picked as an amber box
  (`Footprint::MISSING`) instead of not at all, and the design check names it
  (`ecad_core::footprint_check`). 1 new test.
- **2026-11-30 (editing library parts and footprints):** Edit… opens a
  library part (from a copy's details) or footprint (beside a Footprint row)
  as a drawing of its own, swapped in for yours (`sheet_view/library_edit.rs`)
  with its own undo, and a bar with Save and Close in place of the sheet tabs.
  Saving writes the library file and redraws a part's copies in your drawing
  (`part_library::{for_editing, merge_parts}`); a footprint opens as drafts and
  saves back in its own frame (`draft::drafts_of`, `Board::footprint_at`),
  keeping its text and attributes. `footprints::path_of` finds a footprint's
  file. 2 new tests.
- **2026-11-30 (browsing):** the footprint dialog previews the highlighted
  footprint (`render::paint_footprint_preview`) with its pads, size and
  description, and an Edit… button; the library sidebar has Edit beside each
  part.
- **2026-11-30 (library list):** the library sidebar switches between Parts
  and Footprints (`sheet_view::library_rows`); each row has a thumbnail
  (`render::paint_part_thumbnail`, or the footprint preview) read as it is
  first shown, and a pencil icon (`Icon::Pencil`) that opens it for editing.
  5 new tests.
- **2026-11-30 (details tidy):** a Ground pin type (`PinType::Ground`,
  `"ground"`; KiCad power inputs named GND/VSS/0V import as it) with design
  check rules: a ground pin wants a ground symbol on its net and is an error
  on a power net. Pin types are chosen from a drop-down of icons and names
  (`Icon::PinType`, `render::icons_pin`); the details panels' labels share
  `field_label` (one line, wider), fields no longer stretch the panel, and a
  part's footprint row has the pencil. 4 new tests.
- **2026-11-30 (edit sessions):** clicking a part shows its details (Details
  for the schematic, the placement's for the PCB). While editing, Save (in
  the bar and as the toolbar's Save Part / Save Footprint button) shows only
  once something has changed, and saves the edit. A footprint is edited on an
  endless board (`BoardOverlay::endless`, `board_is_endless`): solder mask
  over the whole view, no sheet, no outline to pick.
- **2026-11-30 (library folder):** the library sidebar's folder and
  Parts/Footprints switch stay put while its rows scroll; **Change…** picks
  another library folder (`library_location::choose_library`, remembered in
  `library.txt`). A part's details no longer have Save to Library / Update
  Library Part / Edit, nor a pencil on its footprint: they change only that
  part. Editing a library item never shows the sheet's details.
- **2026-11-30 (library search):** a magnifier beside the library sidebar's
  switch (or ⌥⌘F) opens a search box (`sheet_view::library_search`) that
  narrows the list showing to names holding every word typed, lights the
  matches and opens their folders. The library's folder moved to the
  sidebar's foot and the File menu. 4 new tests.
- **2026-11-30 (footprint chooser):** the footprint dialog is gone: a part's
  footprint is chosen in the library sidebar (`footprint_picker::
  FootprintChoice`): a strip with Cancel / Save, a None row, the current one
  picked and scrolled to (rows have a fixed height, `LIBRARY_ROW_H`), and the
  picked one drawn large at the sidebar's foot.
- **2026-12-01 (layers):** a Layers panel (`sheet_view::layers_panel`,
  `ecad_core::layer_view`): the board's layers in Front / Inner / Back /
  Board groups, each folding and with one eye; per-layer eyes, ⌥-click to
  show one alone, a click to make it the active layer (the routing copper or
  the drawing layer and face), and Show / Dim / Hide for the rest. The board
  is drawn through it (`LayerView::alpha`): tracks, zones, pads, vias,
  holes, the edge, the ratsnest and footprint drawing and text, the active
  copper on top. Saved as `hidden_layers` and `layer_mode`; replaces the
  PCB details' Show toggles. 7 new tests.
- **2026-12-01 (help):** tooltips grow a line of help under the name
  (`sheet_view::help::help_tip`): every toolbar command
  (`ToolbarItem::help`), the Layers panel's layers and groups, the pin types,
  and a part's details fields. The Layers button no longer refits the view.
  1 new test.
- **2026-12-01 (several parts):** selecting several parts shows their
  details together (`sheet_view::multi_details`): shared values or *Mixed*,
  typed to set all of them (`EditTarget::PartsField`, unchanged fields left
  alone), labels for all, and the footprint chosen for all in the library
  sidebar (`FootprintChoice::parts`). **Arrange** (`ecad_core::arrange`,
  `sheet_view::arrange_panel`) lays them out in a row, column or grid, by
  reference or place, wires following. 9 new tests.
- **2026-12-01 (several footprints):** the PCB's details for several
  footprints (`sheet_view::board_multi`): side, rotation
  (`EditTarget::PlacementsField`), footprint and Arrange; Arrange spaces by
  gap or pitch (`arrange::Spacing`), with separate settings for the
  schematic and the PCB (a 19.05 mm pitch there). 2 new tests.
- **2026-12-01 (arrange sketch):** Arrange spaces across and down
  separately (`Spacing::{Gap, Pitch} { h, v }`), fills across or down
  (`Fill`), and shows a to-scale sketch of the result (`arrange_plan`,
  `arrange_sketch`) with the spacing across and down marked on it and typed
  there (`EditTarget::Arrange`). 4 new tests.
- **2026-12-01 (arrange previews):** The sketch draws the real symbols and
  footprints (`render::arrange::paint_drawn`), and while Arrange is open the
  canvas shows each one as a ghost at its target with a dashed line from where
  it is (`arrange_ghosts`, `paint_ghosts`). Footprints drawn alone share
  `draw_footprint_alone` with the library preview. Across (the grid's
  columns) has its own row, so it's no longer pushed out of sight.
- **2026-12-02 (label type):** A part's reference is set semibold and its
  other labels lighter (`label_look`), pin names and numbers in Menlo
  (`text_svg::Face`, carried in turned-text asset paths), on screen and in SVG
  export alike. The Footprint row in part details shows the footprint drawn
  on solder mask beside its name and a pencil (`footprint_card`), the word
  Footprint in its tooltip; the pin table starts folded (`pins_open`). 3 new
  tests.
- **2026-12-02 (part details):** One part's details (`part_details.rs`) are
  headed by its reference and value, edited in place (dashed underline, a
  field on hover; `InspectorField::Reference` takes R12 or R?), with eyes in
  a column at the right for each label and the pin names (replacing the
  Labels and Pin names rows). Placement gives the location, typed
  (`EditTarget::PartLocation`, wires following), the facing as an arrow and
  angle, and turn-left, turn-right (new icons) and flip buttons. Manufacturer,
  description and datasheet fold under Details.
  Then reworked as cards (`card`, `fold_heading`): editable values in
  rounded boxes sized to their text (`edit_box`), the library name read-only
  with the count of its copies (`among_copies`), and Placement, Parameters
  and Pins folded with a summary on each heading. 1 new test.
- **2026-12-02 (pin numbers):** Pin numbers can be hidden like pin names
  (`Primitive::number_hidden`, `Part::set_pin_numbers`), from Numbers and
  Names eyes on the Pins card; hidden numbers aren't drawn, exported or
  clickable. 1 new test.
- **2026-12-03 (layers card):** The Layers tab is now a card pinned at the
  top of the PCB panel (`layers_card`, `board_panel_frame`): folded, the
  active layer's name and a dot per shown layer (click to work on it); open,
  the mode switch and grouped layers as before. The toolbar's Layers button
  opens the PCB panel with the card unfolded. `RightTab::Layers` is gone; a
  saved Layers tab opens the PCB panel.
- **2026-12-03 (tidy tracks):** Tracks and wires share their tidying
  (`path_tidy`: `straighten`, `cut_strays`, `covers`, `collinear_union`,
  `join_ends`, `Anchor`). `Board::tidy_tracks` (`tracktidy`) runs after
  routing and track edits, merging same-layer, same-width tracks and cutting
  stray loops and doubled-back pieces unless a pad, via or track meets them;
  `Page::tidy_wires` now cuts strays too. Tracks and wires draw piece by piece
  with round corners (`stroke_track`), so loops and crossings draw cleanly.
  8 new tests.
- **2026-12-03 (track editing):** Selection on the PCB is white
  (`pick_color`): a solid outline round tracks and vias, a white edge on
  footprints. Part of a track can be edited
  (`ecad_core::track_edit`, `sheet_view::track_drag`): drag a selected
  track's corner handles or slide a piece across, pick a piece to delete it,
  split the track there or give it its own width (`CopperField::PieceWidth`);
  routing snaps anywhere along a track and a route that rejoins its track
  replaces the stretch between (`Board::replace_stretch`). Track tidying
  now covers only the tracks just edited (`tidy_tracks(.., only)`), so
  splits stay split. 7 new tests.
- **2026-12-04 (structure):** `sheet_view` split further: `mod.rs` holds the
  `SheetView` state and the module list; `SheetView::new` is in `state.rs`,
  library scanning in `library.rs`, geometry and tooltips in their own modules.
  Shared inspector widgets (cards, folding headings, eyes, icon buttons) moved
  to `cards.rs`; the PCB's mouse handling to `board_input.rs` and routing to
  `board_route.rs`; in-place text editing to `edit_text.rs`, with `commit_edit`
  split into one helper per field. Project-wide colours and drawing settings
  moved to `ecad-app/src/settings.rs` (`palette`, `canvas`, `board`, `ui`),
  replacing hard-coded values; document and library colours stay data in
  `ecad-core`. No behaviour change. 291 tests.
- **2026-12-04 (PDF, roadmap S1):** Export drawing is shared by format
  (`ecad-core::plot`: `Plotter`, `plot_page`); SVG is one backend, and a
  hand-written PDF writer (`ecad-core::pdf`: standard fonts, WinAnsi text,
  Flate-compressed pages) the other. File ▸ Export ▸ PDF writes every sheet;
  File ▸ Print… (⌘P) opens the PDF in the system viewer. 5 new tests.
- **2026-12-04 (Annotate, roadmap S1):** Tools ▸ Annotate Parts… previews
  numbering in the Details panel before applying it (`ecad-core::annotate`:
  `plan`, `apply`): fill only the gaps, or renumber everything by sheet and
  position. Apply is one undo. 2 new tests.
- **2026-12-04 (Hop-overs, roadmap S1):** wires crossing without joining can
  be drawn with the level one hopping over in a small arc
  (`ecad-core::hops`: `hop_paths`, `with_hops`), a per-drawing choice
  (`hop_overs`) under Crossings in the sheet's details; shown on screen and in
  SVG and PDF exports. Joins never hop; close hops merge. 3 new tests.
- **2026-12-04 (Find and replace, roadmap S1):** Edit ▸ Find and Replace…
  (⇧⌘F) previews changes to part values, references and net names in the
  Details panel as you type (`ecad-core::replace`: `plan`, `apply`; match
  case, whole field), then Replace All as one undo. 2 new tests.
- **2026-12-04 (Pin tables, roadmap S1):** `ecad-core::pin_table` reads pin
  tables pasted from datasheets, spreadsheets or CSV (tabs, commas or spaces,
  headings optional, types by name), lays out a new part from one, writes a
  part's pins back out, and renames and retypes pins by number. Tools ▸ New
  Part from Pin Table previews and places; the Pins list gains Copy Table and
  Paste Table. 3 new tests.
- **2026-12-04 (Multi-unit parts, roadmap S1):** one library `.ecadpart` can
  hold a drawing per unit (`Part::units`, `UnitDrawing`); placed units are
  ordinary parts with a `Unit` (shared `group`, number, count, name) and one
  shared reference and footprint (`ecad-core::units`). Annotation, design
  check, BOM, netlist, board placement and manufacturing treat the units as
  one component; `Part::reference_text` shows `U1A`, `U1B`… KiCad symbol
  import keeps a multi-unit symbol together, and schematic import gives its
  units one group instead of duplicate-reference warnings. Library rows show
  the unit count and drag out one unit at a time (A, B, C…, then the next
  reference); editing opens the units side by side. 22 new tests.
- **2026-12-04 (Grouping):** Group now remembers the parts it was made from
  (`Part::grouped_from`), so Explode puts them back instead of reducing them
  to primitives; nested groups work, moving, turning or restyling the group
  carries through, pasted groups get fresh member ids, and the parts' board
  placements are kept and put back when ungrouped. 7 new tests.
- **2026-12-05 (Net properties and rules, roadmap S2 + P1):** nets carry
  properties by name (`ecad-core::net_props`: class, current, voltage,
  priority, pair, length, values set by hand) and classes (built-in Signal,
  Power, Ground, Clock and High-speed, plus the drawing's own, each based on
  one). `ecad-core::rules` works out each net's track width (IPC-2221, from
  current and copper weight) and gap (from voltage), bounded by its class and
  the fab's minimums (JLCPCB by layers and copper, PCBWay standard, or
  Custom), each with its reason. The net card shows on a selected wire or
  label; the PCB has a Rules card (fab, classes, net table). Board checks use
  each net pair's gap and the fab's pad, via and hole gaps, and flag thin
  tracks; new tracks start at their net's width.
- **2026-12-05 (Rails, roadmap S2):** `ecad-core::rails` sees a power net as
  a supply: its source (an Output current field, an output or OUT pin, a
  connector or battery) and loads (power pins, a Current field), each one's
  current from the parts' fields, the total against the limit, and the
  voltage from the net or its name. A power net's card shows the rail and can
  make the total the net's current. Amount parsing moved to
  `net_props::parse_amount`.
- **2026-12-05 (Supply and fields):** a part's Parameters card gains a
  Supply section (Draws, Can supply, kept as its Current and Output current
  fields) and a Fields section to add, edit and remove its own fields; power
  pins can say their own current (`Primitive::current`). Rails share a
  part-wide figure between the part's rails (as an estimate), count pins one
  by one when they say, and add a regulator's output rail to what it draws.
  `rails` is now a folder (`parts`, tests apart).
- **2026-12-05 (Net colours, roadmap S2):** `ecad-core::net_tints` says
  which nets take a colour, by class or by rail (`Drawing::net_colours`); the
  sheet's details choose Off, Class or Rail, with a key, and the sheet draws
  wires and labels in their net's colour. S2 + P1 done.
- **2026-12-05 (File format growth, roadmap Stage 1 done):** files carry a
  revision beside the version (drawings and parts 1, footprints 0) for
  additive changes; a newer revision opens with a note. The main structures
  keep fields they don't know (`model::Extra`, serde flatten) and write them
  back, so an older app re-saving a newer file loses nothing. Fixtures for
  each version and revision under `ecad-core/tests/fixtures`, opened and
  re-saved by `tests/format.rs`. `docs/format-plan.md` sets the rules for
  what's to come (tables keyed by name or id, `ecad.block` files).
- **2026-12-05 (Connections, roadmap P2):** `ecad-core::connections` turns
  `BoardCopper::unrouted` into connections with their pads and length,
  bundles of them between the same two footprints, crossings between nets
  and a congestion grid. The PCB panel's Connections card shows to route,
  crossings and length (with the last move's change, live while dragging),
  then bundles and loose connections: click to light and look, double-click
  to route. The ratsnest draws bundled, with crossing rings and optional
  congestion shading (`render/ratsnest.rs`). Routing status (suggested,
  pinned) and each connection's rule wait for P3.
- **2026-12-05 (Live checks, roadmap P3 + S7 part 1):** `ecad-core::checks`
  joins the schematic and board rules into one report: each problem has its
  `Rule` (with a plain reason), a key, and maybe a `Fix` (mark not
  connected, remove ✕, add a ground symbol, annotate, widen a track, route).
  Waivers (`Drawing::waivers`, drawing revision 2) move a problem to the
  Waived list with its reason. The app checks as you work (`live_check`,
  re-run only when the drawing changes, held while dragging), shows a status
  light in the toolbar, and the Check tab lists problems worst first with
  Show, fix and Waive links. Next: the copper index, then net-aware routing.
- **2026-12-05 (Copper index, roadmap P3 + S7 part 2):**
  `ecad-core::copper_index` files the board's pads, track pieces and vias
  in a grid of 2.5 mm squares, each grown by the widest gap any nets need
  (`NetLimits::widest_gap`), so `near` finds what could break a spacing
  rule by looking at a few squares. `clash` finds the copper of other nets
  too close to a proposed track piece, for routing next. Design Check's
  spacing rules moved to `copper_index::spacing` and measure only what the
  index finds, rather than every pair on the board.
- **2026-12-05 (Net-aware routing, roadmap P3 + S7 done):** `ecad-core::route`
  holds a `Router` over the board's copper index and rules from when a
  route starts. `start_at` takes up the net of the copper clicked; `guide`
  finds the nearest pad of the net not yet joined; `step` tries the usual
  45° bend, then the other, then a way round the copper in the way (by the
  corners of the room it needs), and otherwise refuses with the reason. The
  app keeps a `RouteSession` (`sheet_view/route_plan.rs`) and draws the
  preview, guide and refusal in `render/route.rs`. Shared test boards live
  in `ecad-core::test_copper`. Push and shove stays for P4.
- **2026-12-05 (Derived state once per change, Stage 3 groundwork):**
  `sheet_view/derived.rs` works out the loaded footprints, the netlist, the
  board's copper and its connections once per change to the drawing (seen
  by a weak pointer, as Live Check does) or to the footprints loaded, and
  the board view, Connections card, net cards, Rules, routing, pad picking
  and Live Check read it, rather than each rebuilding them every frame.
  Next: a background-job pattern, first used by copper pours (P7).
- **2026-12-05 (Live pours, roadmap P7 part 1):** `ecad-core::pour` fills
  each pour with `i_overlay`: its outline (or the board's) less the edge
  strip, other nets' pads, tracks and vias grown by the gap, room round
  higher-priority pours, with four thermal spokes to its own pads and
  islands removed; priority follows the net's kind unless set. Zones gain
  `outline`, `priority`, `gap`, `spoke`, `keep_islands` (drawing revision
  3). The app refills in the background (`sheet_view/pours.rs`, GPUI's
  background executor) whenever the drawing changes, showing the last fill
  faded meanwhile, and the board's Pours card edits each pour; Tools ▸ Add
  Copper Pour. Next: the Pour tool for drawing outlines and selecting pours
  on the board, Gerber and connectivity from the fills, stitching vias.
- **2026-12-05 (Pour tool, roadmap P7 part 2):** a Pour item in the PCB
  toolbar draws a pour's outline (`sheet_view/pour_tool.rs`); clicking a
  pour's copper picks it (`Fill::contains`), showing its settings and, for
  its own outline, corner handles to drag (`BoardDrag::PourCorner`); Shape
  it / Fill the whole board switch between the two. Next: Gerber and
  connectivity from the fills, and stitching vias.
- **2026-12-05 (Pours as copper, roadmap P7 part 3):** `BoardCopper::with_fills`
  joins the pads, tracks and vias each piece of fill touches (without fills,
  a pour joins its net's pads inside its outline); the app's derived state
  and Live Check use the fills once they're up to date. Fills carry their
  net and priority. Manufacturing files fill pours now and draw each piece
  as a Gerber region with its holes cleared, lowest priority first. Left in
  P7: stitching and fencing vias.
- **2026-12-05 (Stitching vias, roadmap P7 done):** `pour::stitch::suggest`
  finds where vias would join a pour to its net's pours on other layers: a
  grid at the chosen pitch plus a fence along the board's edge at half
  that, each via wholly inside every pour it joins and clear of pads and
  vias. A picked pour's details pick the spacing, show the suggestions as
  rings (`sheet_view/pour_stitch.rs`) and add them as one undo.
- **2026-12-05 (Pin to pin, roadmap S3 part 1):** `ecad-core::wire_route`
  lays a schematic wire on the grid with A* (states carry their heading so
  corners cost more), round part bodies and pins' lines, never through
  another pin, label or wire corner, never along another wire, crossing
  others at a cost. Wires gain `laid` (drawing revision 4): `Follow::finish`
  lays them again when their parts move; dragging a laid wire's corner or
  piece clears it. In the app, dragging from a pin's end lays a wire to the
  pin, label or wire let go on (`sheet_view/pin_wire.rs`).
- **2026-12-05 (Connect by name, roadmap S3 part 2):** `ecad-core::pin_net`
  joins a pin to a net by name with a two-step stub out of the pin and a
  label, styled like the net's other labels (or ground for GND-like names).
  In the app (`sheet_view/pin_net.rs`), double-clicking a free pin end types
  the name there with matching nets listed to pick; the Pins card gains a
  Net box per pin, which connects a free pin or renames a pin's net.
- **2026-12-05 (Tidy Sheet, roadmap S3 part 3):** `ecad-core::tidy_sheet`
  plans straightening wires joined only at their ends (laid again with
  fewer corners), turning supply symbols (ground down, power up) and moving
  off-grid parts onto the grid (with `Follow`), and applies the chosen ones.
  Tools ▸ Tidy Sheet… opens a card (`sheet_view/tidy_panel.rs`) with the
  three switches and counts; the changes show as ghosts (Arrange's, with
  `Ghost::in_place` for reshaped wires and symbols) until Apply. Lining up
  parts in rows and moving labels clear of wires come with auto label
  placement, next.
- **2026-12-05 (Label placement, roadmap S3 done, Stage 3 done):**
  `ecad-core::label_place` stacks a part's labels level beside it on the
  side with least in the way (right, above, left, below), counting wires
  and every other part's drawing and text; `place` always, `tidy` only
  when they're crowded. Placing, rotating and flipping a part places its
  labels; moving tidies them; Tidy Sheet gains a Labels switch with ghosts
  of where they'd go. Lining parts up in rows is left for later.
- **2026-12-05 (P4 spike, roadmap Stage 4):** `ecad-core::topo` builds each
  copper layer's free space (the board less every other net's copper grown
  by its gap plus half the track, with `i_overlay`) and triangulates it with
  `spade`'s constrained Delaunay triangulation, then A* searches the free
  triangles of every layer for a corridor, changing layer by a via (costed
  as 3 mm of track) where one fits on every layer. `ecad-core::band` pulls
  each leg tight with the funnel algorithm (any-angle, hugging obstacles at
  their gap) and redraws it in 45° pieces where they stay clear, checking
  the result with the copper index. In the app, Connections ▸ New router
  ghosts it while routing (`sheet_view/topo_preview.rs`, `render/topo.rs`);
  nothing is committed to the board.
- **2026-12-05 (P4 part 1, laying):** the new router lays real tracks.
  `ecad-core::laid` turns a plan into tracks and vias in the net class's
  style (`band::Style`, set per class in `class_rules`/`net_classes`) and
  a `LaidRoute` record on the board (`Board.routes`, drawing revision 5):
  per layer, the pads, vias and tracks it wraps with each bend's offset,
  the ids of its copper and a stable FNV fingerprint of it, so a route
  edited by hand is pinned and its record dropped. `laid::reflow` lays a
  route again by its bends where their obstacles are now (each piece
  searched on its layer, pulled tight, tightened and styled), or afresh
  when it can't. Track tidying leaves routed tracks alone. In the app,
  Tab while routing lays the ghost's way, and the Connections card gains
  Route buttons and Route all (`sheet_view/route_lay.rs`); the Rules
  card's classes gain a 45°/Any switch. Live re-flow while dragging is
  part 2.
- **2026-12-06 (P4 part 2, re-flow):** `ecad-core::laid::reflow_routes`
  finds the routes a move carries (their ends on the moved footprints'
  pads, or bending round one) and lays each again (`reflow`, or afresh
  when the old way round now clashes, under the same id);
  `Board::apply_reflows` swaps their copper. In the app
  (`sheet_view/reflow_live.rs`), a footprint drag works them out on a
  background thread and shows them as ghosts with the old tracks faded;
  letting go, nudging, turning or flipping lays them for real in the
  move's undo.
- **2026-12-06 (P5 part 1, suggestions):** `ecad-core::suggest` routes
  each connection asked for in turn, round the ones before, on a copy of
  the drawing (`plan_route`/`route_with`, now also behind Tab and Route);
  a search that fails reports where it got nearest (`topo::NoWay`), and
  `suggest::diagnose` names the two pieces of copper there, the gap a
  track needs against the gap there is, and a `MoveFix` moving one
  footprint apart. In the app (`sheet_view/suggesting.rs`) Suggest runs it
  in the background and shows ghosts: Return or Accept all lays them,
  clicking one lays it, Esc dismisses; failures show a red ring and the
  reason, with the fix to click.
- **2026-12-06 (P5 part 2, sketching):** a stroke guides the search
  (`topo::Guide`, `Map::search_along`): each millimetre costs more the
  further it strays beyond the guide's slack, never less than its length,
  so the search stays A* and passes each obstacle on the stroke's side.
  `suggest::picked` takes the connections a stroke crosses and
  `suggest::sketch` routes them along it in order across it, round the
  ones before. In the app, Sketch in the Connections card arms a stroke
  (`sheet_view/guide.rs`); letting go shows the bundle as suggestions,
  and a fix tried sketches again along the same stroke.
- **2026-12-06 (P5 part 3, nudges):** `suggest::nudge` lays a route
  again to pass a point: its centre line, with the point put in after the
  piece grabbed, guides the search, so it keeps its way except where
  dragged and goes round the other side of what it's dragged over; it
  keeps its id, and `Board::apply_reflows` swaps the copper. In the app
  (`sheet_view/nudge_drag.rs`), pressing a laid route's track (not a pad,
  not a selected track's corner handle) starts a `BoardDrag::Nudge`: a
  ghost worked out in the background follows the pointer, shown like a
  re-flow, and letting go lays it as one undo, or says why not.
- **2026-12-06 (P5 part 4, layer painting; P5 done):** `topo::Steer`
  joins the guide and a `LayerPaint` brush (off the painted layer inside
  it costs 30×), and a steered step's cost is now averaged along it so
  long steps in open board can't skip a small area. `suggest::paint_layer`
  lays the routes through the brushed area on other layers again (each
  guided by its own centre line, round the ones before) for
  `Board::apply_reflows`. Nudging now moves a grabbed corner rather than
  adding a point beside it, which had left the guide doubling back. In the
  app, Paint layer in the Connections card arms a brush on the active
  copper layer (`sheet_view/guide.rs`); letting go lays them in the
  background and puts them in as one undo.
- **2026-12-06 (holes and parts landing on routes):** bare (unplated)
  holes are now in the copper index on every layer, measured from the
  hole: Design Check flags a track crossing one ("a hole in SW2"), and
  the hand router, the new router's map and its 45° tidying all keep
  clear of them (the map's own hole list is gone). A footprint moved,
  turned, nudged, flipped or put on the other side now also lays again
  any laid route it lands on (`laid::reflow_routes`, `landed_on`), not
  just the routes it carries.
- **2026-12-06 (picking tracks, and their routing):** a press on a track
  or via over a footprint picks the copper unless it's on one of the
  footprint's pads, and a single click opens its details. Those show its
  net, whether it was laid by the router or drawn by hand, how many of the
  net's connections are left, Re-route (lay it again with the new router,
  for a laid route or a hand-drawn track with both ends on pads), and the
  Connections card's Suggest, Sketch and Paint layer, which work on the
  selected copper's nets (`sheet_view/track_routing.rs`).
- **2026-12-06 (routing away from the screen):** routing that takes a
  while now runs on a background thread through one runner
  (`sheet_view/routing_job.rs`): Suggest, Sketch, the Connections card's
  Route buttons, Re-route, Tab and letting go of a route drag. The toolbar
  shows the job (what it is, how far, a bar, Stop); a result is used only
  if the board hasn't changed meanwhile, and a new job stops the one
  going. Suggest and Sketch hand each suggestion over as it's found
  (`suggest::suggest_each`, `sketch_each`), so the ghosts appear one by
  one. A route drag let go uses its ghost when it was worked out for that
  spot. Footprints dropped lay their routes from the drag's ghosts when
  up to date, else in the background (moves made meanwhile join in; undo,
  redo and saving finish it first). The Route tool's New router ghost
  builds its map in the background too. A route costs about 120 ms on a
  4-layer keyboard board, nearly all in building the map: speeding that
  up is next.
- **2026-12-06 (faster map):** building the new router's map is about
  13× faster (156 ms to 12 ms for a 4-layer keyboard board; Suggest on its
  40 connections 5.2 s to 0.45 s), with the same routes. Nearly all the
  time went in telling which triangles are free, each tested against
  every hole's outline: now each outline keeps its bounding box and only
  the few that could hold the point are tested (`topo::space::Inside`).
  The layers are built on threads of their own.
- **2026-12-06 (routing through pours):** on a net with a pour, Suggest,
  the Route buttons and Re-route (`suggest::plan_connection`) also try
  joining through the pour: each end not on it reaches it by a short
  stub on its own layer, a stub to a via beside the pad down into a pour
  on another layer, or a via in the pad (`suggest/pour_link.rs`), and
  that way is taken when it costs less than the track across (length,
  plus 3 mm a via; a via in a pad 2 mm more). The pours are filled for
  this with islands kept, so a bottom pour under SMD parts counts, and
  again after each route is put. A connection the copper or a pour
  already joins is skipped. A laying can now carry more than one route
  record (`Laying::more`, `records`).
- **2026-12-06 (Re-route and pours):** Re-route moved into the core
  (`suggest::Reroute`, `suggest::reroute`) so it's tested. A hand-drawn
  run of tracks and vias from pad to pad (no branches) is re-routable as
  a whole, from any of its tracks. With the old copper taken away, a
  route whose pads the board then joins (a pour round them) is just
  removed; otherwise it goes the cheapest way `plan_connection` finds. So
  a top pad joined to a bottom pad by two tracks and a via, over a bottom
  pour, becomes a short stub and a via by the top pad. Suggest with such
  tracks selected says Re-route takes them away.
- **2026-12-06 (vias on pads):** the search puts a via in the middle of a
  triangle of free space, which at a route's end can be anywhere on its
  pad, leaving a stub of track from the pad's middle to it. `lay` now
  moves such a via (on a one-sided pad, where it fits) to the pad's
  middle and drops the stub.
- **2026-12-06 (placing vias by hand):** the Via button (and **V**) now
  works at any time: outside routing it turns on the Via tool
  (`sheet_view/via_tool.rs`), where each click drops a via, snapped to a
  pad's middle, a track corner or via, a track (cut there by
  `Board::place_via`, so both halves join it) or the grid, with a ghost at
  the cursor. While routing it still drops a via at the last corner.
- **2026-12-06 (pads notched clear of holes):** pads can have round
  notches (`Pad.cuts`, footprint revision 1). `Footprint::pads_over_holes`
  finds pads a bare hole of the footprint comes within a clearance of, and
  `notch_pads_clear_of_holes` notches them (not one with the hole under its
  middle). `Pad::copper` is the outline less its notches (`i_overlay`):
  pads are drawn with it, and the Gerbers draw a notched pad as regions
  (copper, mask and paste, each notch shrinking by the growth). A
  placement's details offer **Notch pads clear of holes**, with the fab's
  hole-to-track gap, saving the footprint to the library
  (`sheet_view/pad_notch.rs`). Spacing checks and pours still treat a
  notched pad as whole, which only errs on the safe side.
- **2026-12-06 (board view saved):** the saved view (`ViewState.board`,
  `BoardShow`) now keeps the Connections card's Bundle, Congestion and New
  router toggles, the Pours card's Show shade, viewing from below, the
  active layer and the stitching spacing; and `ViewState.cards` which side
  panel cards (and their "every row" lists, the Layers card's groups) were
  open. So a drawing reopens showing its board the same way. A view state,
  like `layer_mode`, so no revision; older files open with the old
  defaults.
- **2026-12-07 (S4: buses):** a new item kind, `Bus` (drawing revision 6):
  a thick line whose text names what it carries. `ecad-core::bus` reads
  the name into members (`D[0..7]`, `A[3:0]`, lists, `I2C{SDA, SCL}`
  groups) and finds each bus's entries: wires ending on it, named by their
  nets. The netlist ignores buses (members join by their labels as
  before); wire tidying, snapping and the loose-end check treat a bus as
  somewhere a wire can end, and Design Check warns of an entry whose net
  the bus doesn't carry (`NotOnBus`) or that has no name
  (`UnnamedBusEntry`). In the app the Bus tool (**B**) is the wire tool
  laying a bus (`wire_kind`), naming it in place when finished; hovering
  a bus shows its members, which leave it and which don't
  (`sheet_view/bus_view.rs`). PDF and SVG draw it with its name.
- **2026-12-08 (S4: interfaces and ports):** parts declare interfaces as
  `PartInfo.ports` (drawing revision 7, part revision 2): a name, a kind
  and a role per pin number. `ecad-core::interface` knows I2C, SPI, UART
  (TX↔RX and RTS↔CTS crossed), USB, CAN, JTAG and SWD with their roles and
  pin-name aliases; any other kind matches roles by name. `suggest` finds
  ports from pin names (instances from `I2C1_SDA` or `SDA1`, so an MCU pin
  can be in several), `match_ports` pairs two ports by role, and `connect`
  joins them by name with stubs and labels (on the net either pin is on,
  else a new `PORT_ROLE` one), saying what it couldn't do. Design Check's
  `RoleClash` flags two parts' pins sharing a net in roles that can't
  meet. The app's part details gain an **Interfaces** card
  (`sheet_view/interface_card.rs`): ports with Remove and Connect to
  buttons, and ports found in the pin names to add. The board side of
  interfaces (pairing and length rules together) is left for P8.
- **2026-12-08 (S5: parts that know things):** parts carry facts from
  their datasheets as `PartInfo.facts` (drawing revision 8, part revision
  3): a decoupling capacitor (farads, optionally within millimetres), a
  pull-up or pull-down (optional ohms), a pin's rating and a supply pin's
  range, each with its pins and its source. `ecad-core::knowledge` reads
  them from one-line text (`100nF on VDD within 2mm | Table 8.1`, values
  with SI prefixes and `4k7`, pins by number or name) and `problems`
  checks the schematic: capacitors (a C part of about the value) from each
  pin's net to ground, one per pin on a net; resistors to a supply or
  ground; net voltages against ratings and ranges. Design Check reports
  them as `NeedNotMet`, `OverRating` and `WrongRail`, each ending with the
  source. Library copies take a library part's facts when they have none.
  The app's part details gain a **Datasheet** card
  (`sheet_view/knowledge_card.rs`): facts with Remove, and a box to type or
  paste lines into (`EditTarget::Facts`); its open state is saved
  (`cards.knows`). Ghost-part fixes come next.
- **2026-12-08 (S5: fixes as ghost parts):** a need not met now carries a
  fix, `Fix::AddParts`: a capacitor or resistor (`knowledge/wanted.rs`,
  drawn as the library's) of the needed value, wired by name with stubs
  and labels to the pin's net and to ground or, for a pull-up, the rail
  the part's own supply pins are on; placed out from the pin, trying
  further and to either side until it clears the parts on the sheet. A pin
  on an unnamed net is labelled `{ref}_{pin}`. In the app **Show** on such
  a problem (`show_issue`) keeps the fix as `offered_fix`, painted as a
  ghost with Tidy's and Arrange's; **Return** adds it, **Esc** or any
  change drops it. Tests apply each fix and find the problem gone.
- **2026-12-08 (S5: crystal load capacitors):** a new fact kind, `load`
  (drawing revision 9, part revision 4): `load 12pF on XIN, XOUT` wants a
  capacitor of about that value from each pin to ground, checked and
  fixed as decoupling is, its message saying "load capacitor".
- **2026-12-08 (P8: lengths and pairs, measured):** `ecad-core::lengths`
  adds each net's tracks into a routed length, finds differential pairs
  from `NetProps.pair_with` (either side naming the other), and reports
  every net with a limit or a partner (`NetLength`: routed, limit, pair,
  done). Design Check gains `TooLong` (an error: routed past the net's
  `length`) and `PairSkew` (a warning: a fully routed pair more than
  `SKEW`, 0.5 mm, apart). The Connections card gains a **Lengths** section
  (`sheet_view/lengths_view.rs`): a bar per limited net and each pair's two
  lengths. Routing a pair as one, its gap rule and tuning meanders come
  next.
- **2026-12-08 (P8: routing a pair as one):** `suggest::pair` matches
  each connection of a pair's first net with its partner's whose pads lie
  beside it (`matched`), and routes them together: `lead` finds and pulls
  tight the first track as if `width + 2 × (pitch + SPARE)` wide, on a
  router with the partner's pads counted as the first net's (`merged`, so
  it can leave pads lying side by side), then lays it at its own width
  (`lay` keeps the search's clearance), refusing it if it passes the
  partner's pads; the partner is routed guided along it (`along`). Without
  room, the first is routed plainly. A test shows a wall that splits a pair
  routed one by one keeps it together routed as one. The Lengths section
  gains **Route pair** (a background job, one undo). `BoardCopper` is now
  `Clone`; `Router::names`.
- **2026-12-08 (P8: tuning meanders):** `ecad-core::tune` lengthens a net
  by adding square bumps to its tracks: longest straight pieces first,
  each bump a track and a gap (`limits.gap`) from the next, clear of the
  piece's ends by two pitches, centred, either side, tallest (2 mm) first
  and lower where `Router::in_the_way` finds other copper. `tune_pair`
  matches a pair's shorter net to the other; `apply` sets the tracks'
  points. The Lengths section gains **Match lengths** on a routed pair
  that differs (one undo). A changed track no longer matches its laid
  route's fingerprint, so the route stays put as hand-edited ones do.
- **2026-12-08 (P8: a pair's own gap):** `NetProps.pair_gap` (drawing
  revision 10, fixture `drawing-v2-r10.json`): the gap between a
  differential pair's two nets, set on either (the wider if both), no less
  than the fab's least gap. `NetLimits` keeps it by pair and
  `gap_between` gives it for the pair's nets over their clearances, so
  routing (Route pair's room for the partner included), the spacing check
  and pours all keep it; `widest_gap` counts it. The net card gains
  **Pair gap** once a net pairs with another.
- **2026-12-08 (P8: sketching a pair):** Sketch routes the two
  connections of a differential pair in its bundle as one:
  `sketch::matched` pairs each connection with its partner net's nearest,
  and `pair::route_pair` (now shared with Route pair) lays the first with
  `lead`, steered by the stroke (`lead` takes a `Steer`), and the partner
  along it. Where the first can't lead without passing its partner's pad
  (it's on the outside of a bend that starts at the pads), the other
  leads. A bend sharp at the pads can still split them: the leader rises
  straight from its pad, leaving its partner no way in beside it. Tests:
  the matching, a stroke over a wall taking both tracks over it, and
  `tests/sketch_pair.rs` sketching a pair over a hole on a real drawing
  (side by side at the pair's gap) and stopping when told. P8's
  differential pairs item is done.
- **2026-12-08 (P8: length targets):** `NetProps.min_length` (drawing
  revision 11, fixture `drawing-v2-r11.json`), a net's shortest.
  `lengths::Wanted` carries a net's longest, shortest and partner;
  `NetLength.min`, `too_short`, `short_by`; Design Check gains `TooShort`
  (a warning, once routed). `tune::tune_net` adds meanders up to the
  shortest, capped at the longest (`PairTuning` is now `Tuning`). The net
  card gains **Shortest**; the Lengths bar marks it, goes amber short of
  it, and offers **Lengthen**. `tests/tune_lengths.rs` tunes a pair and a
  net on a real drawing and finds Design Check happy after. P8's length
  targets item is done.
- **2026-12-08 (P8: teardrops):** `Board.teardrops` (drawing revision 12,
  fixture `drawing-v2-r12.json`, saved only when on). `ecad-core::teardrop`
  makes a wedge (`wedge`) at each track end that lands on a pad or via of
  its net: `ACROSS` (0.85) of the pad's inner radius wide at the centre,
  narrowing to the track's width `REACH` (one radius) past the pad's edge,
  or less on a short piece; none where the track is nearly as wide as the
  pad. Each side is checked with `Router::in_the_way`, and a wedge too near
  another net is left out. `for_board` gives them when the board has them
  on. Gerber copper writes them as regions; `pour::fill_zones` keeps each
  pour its gap from other nets' teardrops; the app works them out in
  `Derived` and paints them under each layer's tracks. The PCB's details
  gain **Teardrops** On/Off (one undo). `tests/teardrops.rs`: two on a real
  drawing, in the Gerbers, and a pour that keeps its gap (it failed, 0.07 mm,
  without the pour change).
- **2026-12-08 (P8: blind and buried vias):** `Via.span` (drawing
  revision 13, fixture `drawing-v2-r13.json`): the two layers a blind or
  buried via joins, `None` for through. `Via::layers` (a mask by depth),
  `on`, `kind` (`ViaKind`), `ends`, `fits`, `set_end`. Connectivity joins
  a via only to tracks and pads on its layers; the copper index files it
  on its layers, so spacing and the router's map see it there only; pours
  and teardrops skip it elsewhere; Gerber copper flashes it on its layers
  and each span gets a drill file (`name-La-Lb.drl`) and a note. Design
  Check's `ViaSpan` flags one between layers the board doesn't have. The
  via details on a 4+ layer board gain **From** and **To**; the board
  draws blind and buried vias with rings in their end layers' colours.
  `tests/blind_vias.rs`: joins, no false clash with a track under it,
  flashed and drilled on its span, flagged on a two-layer board. The
  router still places only through vias.
- **2026-12-08 (P8: return paths):** `ecad-core::return_path`.
  `fast_nets`: High-speed and Clock class nets and both nets of each
  pair. `first_break` follows a track in 0.1 mm steps over one layer's
  fills (bounds first, then `piece_contains`), in runs of the same piece:
  two different pieces in turn is a `Split` (at the middle of the gap),
  more than `OFF` (3 mm) off the plane next to it is `Leaves`; holes in
  one piece (via clearances) aren't splits. `problems` checks each fast
  track against the layers either side, over other nets' pours; Design
  Check runs it when it has the fills (`Rule::ReturnPath`, a warning,
  keyed by track and layer). `tests/return_paths.rs`: a whole plane is
  fine, a GND/+3V3 split warns where it's crossed (High-speed and Clock,
  not a plain signal), half a plane warns at its edge. P8 is done.
- **2026-12-08 (S6: blocks):** `Drawing.blocks` and `Part.block`
  (`BlockMember`: block, copy, the block part it's from, and the copy's
  offset, kept up by `Part::move_by`); drawing revision 14, fixture
  `drawing-v2-r14.json`. `ecad-core::blocks`: `make` (the selection
  becomes the first copy; placements and the tracks and vias within 3 mm
  of them become its `layout`), `place` (fresh ids, unit groups and next
  free references; layout laid 10 mm right of the board), `edit_from_copy`
  then `update` (each copy rebuilt from the block's parts moved by its
  offset, keeping ids, references and unit groups; parts removed take
  their placements; a duplicate member is let go), `unlink`, `copies`.
  Pasting clears a part's membership. The app's Details gain a **Block**
  card: Make Block, or for a copy Update Copies, Place Copy, Select Copy
  and Unlink, each one undo. `tests/blocks.rs`: make with layout, place
  (references, position, layout beside the board), edit from either copy
  (kept ids, references and moves), a part taken out, unlink, save and
  open. Rotation of copies, block files and local nets are still to come.
- **2026-12-08 (S6: parametric blocks):** `Block.settings`
  (`BlockSetting`: a name and `BlockChoice`s, each a value per block part)
  and `Block.chosen` (copy, setting name, choice name); drawing revision
  15, fixture `drawing-v2-r15.json`. `blocks::chosen_values` gives a
  copy's values (each setting's chosen choice, or its first); `place` and
  `update` apply them, and `edit_from_copy` keeps the block's own value for
  parts a setting sets. `add_setting`, `rename_setting` (keeps what copies
  chose), `remove_setting`, `save_choice` (the setting comes to set every
  part whose value in the copy differs from the block's; its other choices
  gain the block's values for them), `choose`, `chosen_index`. Copies'
  labels are now synced, so a copy's reference and value labels read R2
  and its own value (they showed the block's). The Block card gains
  Settings: name, choices, Save as, Remove, Add Setting (up to four).
  `tests/blocks.rs`: a setting saved from one copy, chosen per copy, kept
  through an update and a rename, gone with Remove.
- **2026-12-08 (S6: hierarchy):** `Block.folded`, the copies shown
  folded (drawing revision 16, fixture `drawing-v2-r16.json`).
  `blocks::set_folded`, `is_folded`, and `folded(drawing, page)`: each
  folded copy's parts and a box drawn from them at its top-left (a
  rectangle, the block's name and its references, and a row per port, the
  distinct names of its net labels, with a stub out to the left). The
  sheet draws the boxes instead of those parts (and leaves out their
  junctions), picking skips them, a click on a box picks the whole copy to
  drag, and a double-click opens it; the Block card gains Fold / Open.
  Folding is only how it's shown: the netlist is unchanged.
  `tests/blocks.rs`: the box, its ports and place, nets unchanged.
- **2026-12-08 (S6: variants):** `Drawing.variants` (`Variant`: a name
  and, by physical part, a `VariantPart` with `fitted` and `value`, kept
  only when it changes something) and `Drawing.variant` (the one chosen;
  `None` as drawn); drawing revision 17, fixture `drawing-v2-r17.json`.
  `ecad-core::variants`: `active`, `fitted`, `value`, `unfitted`,
  `values`, `choose`, `add`, `rename`, `remove`, `set_fitted`,
  `set_value` (its own value, or empty, takes its own). `Bom::rows` and
  the manufacturing BOM and positions leave unfitted parts out and use
  the variant's values. The sheet fades unfitted parts and shows
  variant values in value labels; the board fades their pads and leaves
  out their drawing. Details gain the sheet's Variants card and a part's
  In *variant* card. `tests/variants.rs`: BOM, assembly files, and a
  variant keeping only what it changes. S6's blocks, parametric blocks,
  hierarchy and variants are done; pin and gate swaps come with P6.
- **2026-12-08 (P6 + S6: pin and gate swaps):** `PartInfo.swaps` (sets
  of pin numbers that can trade places) and `Drawing.swapped` (swaps made,
  to review); drawing revision 18, part revision 5, fixture
  `drawing-v2-r18.json`. `ecad-core::swaps`: `swap_sets` (a part's own,
  or a plain two-pin R/C/L's ends), `gate_pairs` (units with the same pin
  names), `parse_sets` / `format_sets`, `set_sets`, `describe`, `apply`
  (renumbers pins, taking each number's name and type; a gate swap trades
  unit numbers and pins too), `reviewed`, `shown`, `keep_swaps` (a part
  redrawn from the library by `refresh_copies` keeps its swaps) and
  `suggest`: each swap of free pads (no track, via or pour) scored on the
  ratsnest, only the nets it changes worked out again, kept if it leaves
  fewer crossings or as few and 0.5 mm shorter. The Connections card
  lists Swaps with a Swap button; a part's Pin swaps card takes its sets
  as text; Swaps to review (sheet and board details) lists swaps made
  with Reviewed, and the sheet marks their pins. `tests/swaps.rs`. S6 is
  done; P6's placement nudges and candidates are next.
- **2026-12-09 (P6: placement nudges):** `ecad-core::nudges`: `suggest`
  tries each part with nothing routed to it turned ±90° or 180° in place
  and moved 1 or 2 mm each of eight ways; a try must keep its keep-out
  on the board and off other parts' on its face, and its pads clear of
  other nets' tracks and vias. Tries are scored on the ratsnest by the
  new `connections::Score` (only the changed nets worked out again; swaps
  use it too), and each part's best leaving fewer crossings, or as few
  and 1 mm shorter, is a `Nudge` (the moved placement, its text, the
  routability before and after, its new ratsnest lines); `apply` makes
  it. The Connections card lists Nudges: clicking one ghosts it on the
  board (pads where they'd go, its connections), Move makes it as one
  undo. `tests/nudges.rs`. Candidates to compare are next.
- **2026-12-09 (P6: candidates; locked placements):**
  `suggest::candidates_each` routes the connections asked for up to three
  ways (shortest first, longest first, and on two or more layers steered
  onto the bottom by a board-wide `LayerPaint`), drops ways laying the
  same copper, and scores each `Candidate` on routed count, length, vias
  and margin (its copper's least room beyond the gap to other nets, kept
  when under 1 mm); `each` reports progress and can stop, `done` hands
  each over as scored. `suggest_steered` and `plan_connection_along` take
  a `Steer`. The Connections card's Compare runs it in the background;
  clicking a candidate shows it as Suggest's ghosts, laid with Accept all.
  `BoardPlacement.locked` (drawing revision 19, fixture
  `drawing-v2-r19.json`): a locked footprint isn't dragged, turned or
  moved by arrow keys, isn't nudged, and a Suggest fix won't move it; the
  footprint's details (one or several) choose Free or Locked.
  `tests/candidates.rs`, `tests/nudges.rs`. P6 is done.
- **2026-12-09 (S8: text form):** `ecad-core::text_form::to_text` writes
  an envelope as stable JSON (envelope keys first, other keys sorted, two
  spaces in, lists of up to eight plain values within 72 characters on
  one line); `document::write_drawing_text`, `save_drawing_as(.., text)`
  and `is_text_file`. Reading needed nothing: uncompressed files were
  read already. The app keeps `save_text` per drawing (set from the file
  on open; autosave, Save, Save As and library-edit saves follow it) and
  File gains Save as Text (for Version Control) and Save Compressed.
  `tests/format.rs`: the text reads back the same and is byte-stable;
  a saved text file is known as one.
- **2026-12-09 (S8: visual diff):** `ecad_core::diff::compare(old, new)`
  lists `PartDiff`s (matched by id; reference, value, part, footprint,
  details, sheet, moved or redrawn, judged by the drawing shifted by its
  bounds' move) and `NetDiff`s (matched by name when named, else by most
  pins shared, pins named "R1.2"; joined, left, renamed, added, removed),
  with `summary` and `text`. `versions(path, n)` and `read_at_commit`
  shell out to git. App: `compare_card.rs` (File ▸ Compare With…, the
  Changes card: versions, Another File…, the list, Previous/Next, going
  to a change), `render::ChangeMarks` in `PageContext` (boxes, removed
  parts drawn faintly), changed nets through the tints. The diff is
  cached per drawing and redone after edits (3.5 ms on 36Keys).
  `tests/diff.rs`, including a git round trip.
- **2026-12-09 (S8: history timeline):** `timeline_card.rs`: Edit ▸
  History… opens the History card, a scrubber over the undo stack (one
  mark per step; `go_to_step` undoes or redoes to it), the shown step's
  change described by `diff::compare` against the step before (cached
  per drawing), Oldest/Earlier/Later/Latest. `push_undo` now keeps a
  non-empty redo stack's last state as a `Branch` (from, steps, tip,
  when; `Branches` keeps five), so editing from an earlier step branches
  without losing the later ones; Return brings a branch's tip back as a
  step. Saved versions: the file's commits (`diff::versions`), Open
  reads one (`read_at_commit`) as a step, keeping the current view.
  Unit test for `Branches`. S8 is done.
- **2026-12-10 (S9: live values):** `ecad_core::dc::solve(drawing,
  netlist) -> Values` (volts per net, amps per unit id, held nets,
  unsettled): held nets from ground styles or names and
  `rails::voltage_in_name`; elements from physical parts (R by value, L
  and FB as 1 mΩ, D/LED forward drop with Vf field, NPN/PNP BJTs by
  B/C/E pin names with hFE field), following the variant chosen; nets
  not reached through elements from a held one are left out. States
  (off/on/saturated) are iterated to a fixed point (40 rounds), each
  round a dense nodal solve with a 1e-12 S leak to keep it regular. App:
  `live_values.rs` shows a net's volts or a part's current and pin volts
  in the hover tip (the bus tip's), `Derived.dc` caches it.
  `tests/dc.rs`: divider, LED, a reversed diode, NPN saturated and
  active, PNP high side, a capacitor-only net, a Vf field.
- **2026-12-10 (S9: calculators):** `ecad_core::calc::calculators(drawing,
  netlist, values) -> Vec<Calc>` (parts, title, lines), built on
  `dc::fitted` (physical parts and their variant value, now shared with
  `solve`) and `dc::element`: per unheld net, two resistors make a
  divider (bottom one to ground or the lower voltage; held capacitors
  give its cut-off with R1∥R2), one resistor and held capacitors a
  low-pass, one capacitor and a resistor to a held net a high-pass, one
  resistor and an LED an LED resistor (either side). App:
  `calculator_card` in a selected part's details and the lines in its
  hover tip (`live_values.rs`), `Derived.calcs` cached. `tests/calc.rs`.
  S9's live values and calculators are done; the optional ngspice run is
  left.
- **2026-12-10 (P9: DFM checks):** `ecad_core::dfm::problems(board,
  copper, footprints, fills)` with four new `Rule`s (acid-trap, sliver,
  silk-on-pad, near-edge), all warnings, run from `checks::board_problems`.
  Acid traps: track points joined per layer (to a micron), the sharpest
  pair of arms under 89.5°. Near edge: segment, pad-edge and via distances
  to the outline's edges against `FabLimits::edge` (which nothing checked
  before), skipping copper already off the board. Silk on pads: footprint
  silk through `gerber::styled_polylines` and `placement.world`, pads on
  that face (through-hole on both), grouped per footprint and owner (36Keys:
  one warning for U1's 32 pads, rather than 32). Slivers: a fill piece's
  2·area/perimeter under the fab's track minimum. `tests/dfm.rs`.
- **2026-12-10 (P9: cost and lead-time hints):** `ecad_core::cost`:
  `Features::of(board, pad drills)`, `estimate` (cost relative to a basic
  2-layer 100 × 100 mm board, with the reasons, and making days) and
  `Hints` (now, two layers more, two fewer from four). The factors are
  constants shaped like prototype-fab price lists, not any fab's prices.
  App: `cost_card.rs` (the board's Cost and lead time card, and the
  Connections card's "To make" line). 36Keys: 4 layers, ×2.5, 3–4 days;
  6 layers would be 1.8 times that. `tests/cost.rs`. P9 is done, and with
  it every stage of the roadmap (S9's optional ngspice run aside).
- **2026-12-10 (Keep-out areas):** `ecad_core::keepout::Keepout` (outline,
  name, layer or all, and whether it keeps out tracks, vias, pours, parts),
  saved as the board's `keepouts` (drawing revision 20, fixture
  `drawing-v2-r20.json`). `BoardCopper.keepouts` carries those keeping
  tracks or vias out; the copper index files the track ones as
  `Item::Keepout` (a polygon `Outline::Area`), so the click router's
  clashes, the topo map's obstacles (the area plus a strip a track's half
  width), Suggest and Re-route all go round them; `needs` gives them
  0.01 mm so touching is a clash. `via_fits` checks every keep-out keeping
  vias out. Pours subtract those keeping pours out on their layer; nudges
  skip moves into ones keeping parts out on that side. Design Check:
  `Rule::InKeepout`, an error per track, via or part courtyard inside.
  App: Tools ▸ Draw Keep-out Area (the Pour tool's drawing, finishing as a
  keep-out), hatched red outlines (`render/keepout.rs`), click inside to
  pick, the Keep-out card (`keepout_tool.rs`: name, layer, four Keep
  out/Allow rows, bin), corner drags through the pour corner drag.
  `tests/keepouts.rs`, `tests/format.rs`.
- **2026-12-11 (R1, routing engines):** board routing goes through a
  named engine. New `ecad-core/src/engine/`: `Job`, the `RouteEngine`
  trait, `Can`, and the registry (`engines()`, `by_id`, `default_engine`).
  Today's router is the only engine, `Topological` (id "topo",
  `engine/topo.rs`), its `route` the old body of `suggest::route_along`.
  `Steer` carries `engine` (`None` is the default), and `route_along`
  hands off to it with its signature unchanged. No behaviour or file
  format change. Tests in `engine/tests.rs`.
- **2026-12-11 (R2, routing engines):** the built-in router is rebuilt
  from stages. New `engine/stage.rs`: the `Finder`, `Shaper` and
  `Sequencer` traits and the `Staged` engine (the old `route` body, with
  `finder.find` and `shaper.shape`). `engine/topo.rs` has `TopoFinder`,
  `BandShaper` and `pub static TOPOLOGICAL: Staged` in place of the
  `Topological` struct. New `engine/order.rs`: `ShortestFirst`,
  `LongestFirst`, `BottomFirst` and `sequencers()`; `candidates_each`
  loops over them (names, order and results as before; `BottomFirst`
  builds the whole-board bottom paint). No behaviour or file format
  change. Tests in `engine/tests.rs`.
- **2026-12-11 (R3, routing engines):** new `engine/thread.rs`:
  `thread` turns a polyline into a `topo::Plan` (the topological search
  held within `THREAD_SLACK` of the line; it can leave the line where it
  is blocked), so any engine's way can be laid and re-flowed. `Staged::route`'s
  set-up is now `stage::Ready::new`, shared with the tests. No behaviour
  or file format change. Tests in `engine/tests.rs`.
- **2026-12-11 (R4, routing engines):** new `engine/grid.rs`: the example
  engine `GRID` ("Grid (example)", id "grid"), second in the registry. Its
  `GridFinder` runs octile A* on a 0.25 mm grid on one layer (an edge is
  open when `Router::step` says the straight segment is clear), then
  threads the simplified path with `thread`. No vias, no steering. No
  behaviour of the default engine or file format change. Tests in
  `engine/tests.rs` and `tests/grid_engine.rs` (spacing, keep-outs).
- **2026-12-11 (R5, routing engines):** the engine is chosen in the app.
  The Connections card has an **Engine** row (one choice per engine, its
  `about` as the tooltip; `sheet_view/engine_row.rs`); the choice is kept
  in `engine.txt` in the state folder (`route_engine.rs`), never in the
  drawing. Every board-routing tool routes with it: Tab
  (`plan_route_with`), Route all (`plan_connection_along`), Suggest
  (`suggest_steered`), Sketch (`sketch_using`), Compare
  (`candidates_using`, every way with the one engine), Re-route
  (`reroute_using`), Nudge (`nudge_using`), Paint (`paint_layer_using`)
  and pairs (`pair::route_pairs_using`); the old entry points are kept and
  use the default. Sketch, Paint, Nudge and pairs need an engine that can
  be steered (`engine::steerable`); with one that can't they use the
  Topological engine and say so ("Sketch uses the Topological engine.").
  Changing engine puts suggestions and candidates away. No file format
  change. Tests in `tests/engine_choice.rs`, `engine/tests.rs` and
  `route_engine.rs`.
- **2026-12-11 (R6, routing engines):** Compare can try every engine.
  `candidates_among` (`suggest/candidates.rs`) takes a list of engines; a
  way is an (engine, sequencer) pair, engine first. With one engine the
  ways and names are as before. With more, the first engine runs every
  sequencer that applies, each other engine only Shortest first (to keep
  runs short), and names read "Engine · Sequencer". A steered way is
  skipped for an engine that can't steer. Ways laying the same copper show
  once across engines. `candidates_using` and `candidates_each` wrap it.
  The Connections card has a **Compare engines** row ("This engine" /
  "All engines", `sheet_view/engine_row.rs`); changing it stops and clears
  candidates. No file format change. Tests in `tests/engine_choice.rs`.
- **2026-12-11 (R7, routing engines):** docs only. `using.md` describes the
  Engine row, the Grid example, the Topological fallback for Sketch, Paint,
  Nudge and pairs, and Compare engines. `pcb_plan.md` points to
  `routing_engines_plan.md`; `roadmap.md` has Stage 8; `CLAUDE.md` maps
  `engine/`. No code change.
- **2026-12-12 (U1, UI plan):** one focus. `focus.rs` has `Focus`
  (`Schematic`, `Board`) and the pure `focus_from(FocusInputs)`: any of
  routing, pour drawing, via placing, a footprint tool, a board selection or
  `in_pcb` gives `Board`, when the drawing has a board. `SheetView::focus()`
  builds the inputs and `toolbar_context` follows it (no behaviour change;
  `clicked_tab` is unchanged). A focus chip at the toolbar's right end shows
  `(Board: Top)` or `(Schematic)` and toggles by hand (`toggle_focus`);
  hidden with no board. No file format change. Tests in `focus.rs`.
- **2026-12-12 (U2, UI plan):** Properties, selection only. `activity.rs`
  (from U3) has `Activity`, `id`, `name`, `short`, `suits(Focus)` and `ALL`,
  tested. `sheet_view/panels.rs` splits the right panel: `properties_panel`
  (the schematic's or the board's selection) and `sheet_view/activities.rs`
  `activity_body` / `activity_card` calling today's cards unchanged. The
  Details tab shows Properties with History, Changes, Variants and
  Calculator around it as before; the Board tab Properties then, with
  nothing picked, Layers, Cost, Route, Pours and Check's rules stacked as
  before. Nothing selected adds a summary of counts (parts, nets; board
  size, layers, tracks, vias). The Calculator card now follows the part's
  Variant and Pin swaps cards. No file format change.
- **2026-12-12 (U3, UI plan):** the activity bar and left panel.
  `sheet_view/activity_bar.rs` draws the bar (buttons per `Activity`,
  badges for Check errors and connections to route, greyed where the focus
  doesn't suit) and the left panel with its title row; `activity::bar_click`
  and `switch_for` hold the pure click rules, and `from_saved` / `saved_tab`
  fold the activity onto the saved `inspector_tab` (no file format change).
  The library is the Library activity, Design Check's list the Check
  activity; `RightTab` and the right panel's tabs are gone, the right panel
  being Properties only. Every `show_inspector_tab` caller now shows
  Properties or opens an activity. Tests in `activity.rs`.
- **2026-12-12 (U4, UI plan):** floating palettes. `palettes.rs` (pure,
  tested) keeps each activity's `Place` (`Docked`, `Floating`, `Rolled`,
  `Parked`, the last three with a rect) and the front-to-back order:
  `tear_off`, `float_at`, `dock`, `close`, `roll`, `raise`, `show`,
  `move_to`, `resize` (with a minimum), `drop_at`, `clamp`, `hit`, and
  `to_text` / `from_text` (not yet saved: U5). `sheet_view/palette_view.rs`
  draws them over the canvas after the panels (popups are deferred, so stay
  above) with a header `:: NAME [–][↓][×]`, the activity's body and a
  resize corner; header and corner drags put a `PaletteDrag` in the view
  and a full-window sheet takes the pointer until release. The left
  panel's title row works: `–` hides the panel, `↑` floats beside it,
  dragging it past the panel's edge tears off. Palettes occlude the canvas
  and `in_chrome` counts them; a canvas drag running over one still gets
  its moves and release. No file format change.
- **2026-12-12 (U5, UI plan):** parking and remembered layouts.
  `Place::Parked` keeps its rect and whether it was rolled up
  (`parked` / `parked-rolled` lines); `Palettes::apply_focus` parks floating
  palettes the focus doesn't suit and returns parked ones that do, `unpark`
  serves a tab click. Docked activities don't park. `palette_view.rs` draws
  a dashed tab per parked palette below the toolbar (counted by
  `over_palette`, so `in_chrome`) and syncs the layout each render: a focus
  change saves the old focus's layout, loads the new one's
  (`workspace-schematic.txt` / `workspace-board.txt` in the state folder,
  `workspace.rs`, written like `engine.txt`) and applies the focus; changes
  are kept once a drag ends. Tests in `palettes.rs`. No drawing file format
  change.
- **2026-12-12 (U6, UI plan):** Cmd-K. `commands_index.rs` (pure, tested):
  the `COMMANDS` registry (id, name, group, shortcut, `Suits`) and
  `matches` (fuzzy: name prefix, word start, letters; focus-suiting first;
  recent first on an empty query). `sheet_view/command_palette.rs` runs
  each id as its menu item or button does (gpui action, `show_activity`,
  `perform`, or the button's method), handing the focus over first when it
  doesn't suit, draws the deferred overlay (↑ ↓ Return Esc, click outside
  closes) and keeps the last eight in `recent-commands.txt`. Menus are now
  eCad, File, Edit, View (Command Palette…, zoom, panels); the Tools menu's
  items are commands. No Help menu (nothing to put in it). No drawing
  file format change.
- **2026-12-12 (U7, UI plan):** the mini-toolbar. `mini_toolbar.rs` (pure,
  tested): `SelectionKind`, `mini_actions`, `place`, and the on/off choice
  in `mini-toolbar.txt`. `sheet_view/mini_toolbar_view.rs` works out the
  kind, draws the row above the selection, hides it during drags, tools,
  Cmd-K and library edits, adds it to `in_chrome`, and runs each button
  through the method its existing button or key uses. View ▸ Show or Hide
  Mini-toolbar and a Cmd-K command turn it off. `board_selection_bounds`,
  `selection_bounds` and `reroute_track` became `pub(crate)`. No drawing
  file format change.
- **2026-12-12 (U8, UI plan):** docs only. `using.md` describes the window as it
  is: the focus chip and how focus is decided and switched, the activity bar
  and each activity's cards, floating and parked palettes, Properties (selection
  only), Cmd-K and the mini-toolbar. Stale names (right panel, Details, sidebar,
  Tools menu) now name the activity or Properties. `roadmap.md` ticks Stage 9.
  `CLAUDE.md` needed no change: its map already lists the new files. No code change.
- **2026-12-12 (R8, routing engines plan):** Best of all.
  `suggest/cost.rs` (tested): `Figures` → `Cost`, gates first (clashes,
  then unrouted) and then a quality ratio over the connections' straight
  length charging vias (1.5 mm), bends (0.2 mm) and sharp bends (5 mm) as
  track, plus the worst detour, less a little for room to spare; `bends`
  and `ranked`. `Candidate` gains `clashes`, `direct`, `bends`, `sharp`,
  `worst_detour`, `cost()`, `cost_note()`; `best_first`,
  `candidates_every` (every engine, every order) and `ways_tried` are new.
  The Compare engines row has **Best of all** (`CompareWith` replaces
  `compare_all_engines`); finished lists show best first and the best is
  shown as ghosts when Best of all ends. No drawing file format change.
- **2026-12-12 (R9, routing engines plan):** one Route button. The
  Connections card's rows pick connections (`picked_connections`, keyed
  by both pads, so picks survive list changes; Shift/Cmd-click adds, Esc
  or Select none clears, a board click clears) instead of each having a
  route button. **Route** runs every engine every way on what's picked
  (else the selection, else all), shows the best as ghosts and lists the
  top three (`candidates_card.rs`: ↑ ↓ step, Return lays, Esc dismisses).
  `route_all` became `fix_faulty` (faulty tracks only). The Compare
  engines row and `CompareWith` are gone; the Engine row sits in an
  Advanced fold, the view toggles on a Show row. Cmd-K: "Route all or
  selected" and "Fix faulty routes" replace Route all and Compare
  routings. No drawing file format change.
- **2026-12-12 (R9 fix):** pads stacked on both faces. A footprint on
  each face can centre pads of different nets at one spot (a reversible
  controller module: U1 underneath, U2 on top). The router found a
  connection's end pads by their centre alone, so it could take the far
  face's pad on another net and report the end "too close to another
  net's copper": on 36Keys nothing routed. `suggest::end_pads` now takes
  the pair on one net from the pads at each end; the stages' layers and
  pad references, `joined` and joining through a pour use it. On 36Keys
  Topological routes 11 of the 14 connections still needing a track (the
  rest are joined by pours). No drawing file format change.
- **2026-12-13 (R9 follow-up):** the Connections list said "12 to route"
  over 4 rows, because a bundle row stands for every connection between
  two parts. A bundle row now says how many connections it holds ("5
  connections") with the nets after it, and its ▸ opens it to list each
  connection beneath it, each one pickable on its own (`open_bundles`, by
  the bundle's two placements; not saved). `connection_rows` now builds
  rows with `bundle_row`, `loose_row` and `pick_row`. No drawing file
  format change.
- **2026-12-13 (R9 follow-up):** Re-route takes stubs into a pour. A
  hand-drawn run from a pad that stops short of another pad (a track's
  end, or a via) inside a pour of its pad's net on the layer it ends on,
  which joins it to another pad, is now one `Reroute::of` finds, with a
  `PourEnd` (the layers it ends on, its cost). A run that stops anywhere
  else (unfinished hand routing, a T onto another track) is left alone.
  Laid again, it joins its pad to the nearest pad that piece of pour
  joins: nothing when the pour now reaches the pad, else the cheapest way
  `plan_connection` finds; the old copper is put back unless the new way
  costs less. Fix faulty lays such stubs again too. The app's note says
  when nothing changed. On 36Keys the two such stubs (GND, into the
  bottom pour that already reaches their pads) are taken away, with no
  connection lost. Tests in `tests/pour_link.rs`. No drawing file
  format change.
- **2026-12-13 (R10):** Maze replaces Grid (example). `engine/maze.rs`
  searches (cell, layer) with A* on a 0.1 mm grid 5 mm round the two ends
  (the whole board if that finds no way), every layer, with through vias
  where `Map::via_fits` says one fits; cells are blocked once per layer
  from the copper index (clearance plus half the width, the board's edge,
  keep-outs). The way found is split into runs by layer and threaded with
  the new `thread_layers` (each run a `Map::search_on_along` leg, vias
  where runs meet), falling back to threading the whole way at once.
  `route_engine::id_in` reads a remembered `grid` as `maze`. Tests in
  `tests/maze_engine.rs` (was `grid_engine.rs`) and `engine/tests.rs`. On
  36Keys (20 connections to route, pours' fills counted): Grid routed 0,
  Maze routes 10, the same as Topological; preferred direction also 10,
  so it stays off; Route took 3.0 s and now 3.9 s (release). No drawing
  file format change.
- **2026-12-13 (plans):** docs only. A new plan,
  `routing_algorithms_plan.md` (R10–R16): Maze (the grid engine done
  properly, replacing Grid (example)), rip-up and retry, cheap trial
  routing, PathFinder, bus routing for bundles, MCTS with A\* and push and
  shove, with the Claude model, effort and whether to plan first for each
  step. `pcb_plan.md` and `routing_engines_plan.md` are removed, as every
  step in them is done; the one item left in `pcb_plan.md` (updating the
  free-space map rather than rebuilding it) moves to R12. `roadmap.md` has
  Stage 10; `schematic_plan.md` and `CLAUDE.md` no longer point to the
  removed plans.
- **2026-12-13 (R10 design):** docs only. The R10 section of
  `routing_algorithms_plan.md` now says exactly how to build Maze, which
  replaces Grid (example): a search area 5 mm round the ends then the
  whole board, 0.1 mm cells (coarser only past about 1,000,000 per layer),
  blocked cells per layer from the `CopperIndex`, A\* over (cell, layer)
  with vias where `Map::via_fits` allows, `thread_layers` and
  `Map::search_on_along` to turn the way into a `Plan`, its reasons,
  limits, registry id `"maze"` (a kept `"grid"` reads as it), tests by
  name and how to measure it on 36Keys. The Code session comes next.
- **2026-12-13 (R11 design):** docs only. Rip-up and retry is designed in
  `routing_algorithms_plan.md`. It isn't a `Sequencer` (those only give an
  order before routing), but a second routing loop, `suggest_rip_up`: a
  connection that fails takes up at most 3 routes the same run laid
  within 3 mm of where it got stuck, routes first, and lays them again,
  kept only when all route; 2 tries a connection, 50 routes a run. Best of
  all gets a " · Rip-up" twin of each way that left something unrouted.
  Copper already on the board is never taken up.
- **2026-12-13 (R11):** rip-up and retry. `suggest/rip_up.rs` has
  `suggest_rip_up` and `RIP_REACH` (3 mm), `RIP_AT_ONCE` (3),
  `RIP_RETRIES` (2) and `RIP_MOST` (50): the connections routed in order,
  then each that failed takes up the routes this run laid nearest where
  it got stuck (none of its net), routes first, and they're laid again in
  the order they were laid; kept only when all route, else the board goes
  back as it was. Copper already on the board is never taken up. In
  `candidates.rs`, `ways` adds a " · Rip-up" twin after each way of Best
  of all that left something unrouted (counting its steps when it
  doesn't), and `ways_tried(_, _, true)` counts each way twice. Tests in
  `tests/rip_up.rs`; the existing way counts still hold. On 36Keys (20
  connections to route) the best way routes 10 with and without rip-up,
  every twin laying its plain way's copper; Route took 3.8 s and then
  9.5 s (release), as each twin routed its first pass again. So the loop
  became a `Pass` (`first`, `retry`, `suggestions`): Best of all's plain
  way is the first pass and its twin carries on from it, and Route takes
  5.6 s. Compare still routes with `suggest_steered`. No drawing file
  format change.
- **2026-12-13 (R12 design):** docs only. Cheap trial routing is designed
  in `routing_algorithms_plan.md`: a run builds one `Router` and grows it
  with each route it lays (`Router::lay`: the copper appended, its groups
  kept in step, the `CopperIndex` filed again so shapes keep a new
  Router's order), rather than calling `Router::new` once or twice per
  connection; `plan_route_in` / `plan_connection_in` take the Router.
  Rip-up's retry rebuilds it once a try and keeps a clone to put back.
  The free-space `Map` stays rebuilt per route: it depends on the start's
  net and width, so it can't be kept; R12 measures whether an incremental
  one is worth a later step.
- **2026-12-13 (R12):** cheap trial routing. `Router` is `Clone` and has
  `lay(laying, pad)`: the laying's tracks and vias appended to its copper
  in the `from` pad's group (the tracks' groups inserted before the vias'),
  and the `CopperIndex` filed again. `plan_route_in` and
  `plan_connection_in` route with a given router (`through_pour` takes it
  too); `plan_route_with` and `plan_connection_along` make one and call
  them. `suggest_steered` and rip-up's `Run` build one router a run and
  grow it after each route (`grow`); rip-up's retry makes it again once a
  try and puts back a clone when the try fails. Best of all's `clearance`
  looks nets up in one `net_of_group`. `plan_connection_in` is `pub` (the
  design said `pub(crate)`) for the new `tests/suggest_trial.rs`, which
  checks a grown router routes like a new one, with and without a pour;
  `route/tests.rs` has `a_laid_route_is_in_the_way_of_the_next`. On
  36Keys every way lays the same copper and the best still routes 10 of
  20; Route took 5.55 s and now 5.3 s (release). Timed once, of the 5.2 s:
  the pours' fills 2.4 s, `Map::new` 1.2 s, the fills' `BoardCopper` in
  `joined` and `through_pour` 0.45 s each, `Router::new` 0.05 s and
  `CopperIndex::new` in `lay` 0.01 s. `Map::new` is under a quarter, so
  an incremental map can wait; the fills are nearly half, the next thing
  to make cheaper. No drawing file format change.
- **2026-12-13 (R13 design):** docs only. PathFinder is designed in
  `routing_algorithms_plan.md`. It isn't a `route_many` on `RouteEngine`
  nor in `engines()` (the Engine chooser and every one-connection tool
  use that list), but a third routing loop, `suggest_negotiated`, run as
  one "PathFinder" way in Best of all when no way before it routed
  everything; no rip-up twin. Its rounds (`engine/negotiate.rs`) search
  Maze's grid, split out of `MazeFinder` (`find_path` with a `Toll`,
  `runs_of`, `follow`) so Maze lays the same copper: blocked cells per
  connection as now, congestion on one whole-board lattice: history
  shared, marks one set per kind of lane (half width, gap, pair partner)
  so every class pair is exact, vias marked by their real size; each step
  costs base × (1 + history) × (1 + present × marks). Round 1 at present
  0, where a connection whose pour costs no more than its grid way leaves
  the rounds holding only its stubs' room; then only the ways that fight
  are routed again, present from 0.5 rising 1.5× a round to 100, history
  +0.5 where over-used, a fighting way's window doubling every 2 rounds;
  at most 30 rounds (a stuck board stops after 21), the round with the
  fewest fights kept. Then pour joins are laid, the clean ways, then the
  rest, each threaded onto the map with R12's grown `Router`, failing
  that Maze's own route; one that still fails says which nets it fought
  and where. The design works out why R11's crowded board settles (the
  long connection gives way by round 9, tipped by history, not present),
  pins it in a test, and gives a bounded tuning order. It doesn't run
  when a way already routes everything clean (Route's score can then only
  gain on quality, for a Maze pass's time); Route's pick can't get worse,
  Maze · Shortest first being among its ways. `ways_tried` adds 3 ways'
  worth of steps. The app doesn't change.
- **2026-12-13 (R13):** PathFinder (negotiated congestion).
  `engine/negotiate.rs` has `negotiate` (with `Ask`, `Settled`, `Fight`,
  `Rounds`, `NEGOTIATE_ROUNDS`): every connection routed on Maze's grid
  at once, a shared history and marks per kind of lane on one
  whole-board lattice, present from 0.5 rising 1.5× a round to 100, the
  round with the fewest fights kept. Maze's search is split out
  (`find_path` with a `Toll`, `runs_of`, `follow`, `blocked_for`,
  `Window::board` / `part`, `topo::via_fits`, `Aim`, `Ready::shape`,
  `lay_runs`) and lays the same copper as before (checked on 36Keys).
  `suggest/negotiate.rs` has `suggest_negotiated` and `Negotiated`: the
  rounds, then pour joins, clean ways and those that fought laid one by
  one. Laid as first designed, R11's crowded board settled in round 10
  but the short way, pulled tight before the long one was laid, closed
  the gap the rounds had left; so the laying now holds the room of the
  ways still to lay, as copper on their nets in a working router (each
  grid way half a pitch wider either side; `Router::lay` split into
  `add` and `refile`), made again after each laying. Best of all runs it
  once as "PathFinder" when no way routes everything cleanly (at most
  200 connections), and `ways_tried(_, _, true)` adds
  `PATHFINDER_SHARE` (3). `NetLimits::partner` is new. R11's boards
  moved to `tests/common/mod.rs`; tests in `tests/negotiate.rs` and
  `engine/tests.rs`. Small changes from the design: `Window::pitch` and
  `engine::board_pitch`, a test-only `NetLimits::set_gap`, the marks
  tests use the nearest grid cell to each "± 0.05" distance, the
  walled-off test board has `maze_engine.rs`'s outline, and a pour join
  found joined already is left out as `suggest_steered` does. No
  constant tuned. 36Keys has changed since the design (14 connections,
  11 to route): PathFinder routes 8 as Maze · Shortest first does, in
  2 rounds and 0.65 s, and is Route's best (score 1.64 against 1.66);
  Route took 4.2 s and now 4.9–5.0 s (release). No drawing file format
  change.
- **2026-12-13 (R14 design):** docs only. Bus routing is designed in
  `routing_algorithms_plan.md`. Not a stroke from the bundle's trunk
  through `sketch`, as sketched: the trunk is a straight line that
  ignores what's in its way, and `sketch` lays tracks from one side of
  its stroke, with a new `Router` each, no pours, no Stop and every
  layer open. Instead `suggest_bus` (`suggest/bus.rs`) finds a spine:
  a corridor wide enough for the whole bus, on one layer, between the
  trunk's ends, the bundle's own pads counted as one net. The lanes are
  the longest run of connections in the same order across the trunk at
  both ends; each is laid on that layer alone, held near its own line
  (the spine moved sideways by its place times the pitch), with R12's
  grown `Router` and pours as everywhere. Out-of-order connections,
  lanes that can't keep to the bus and bundles with no room are routed
  plainly, reporting the plain loop's reasons. No via rows: a bus never
  changes layer. Best of all gets one "Bus" way, run only for a bundle
  of 3 or more with a trunk of 5 mm or more, kept when it laid a bus;
  `ways_tried(_, _, true)` adds `BUS_SHARE` (1). `connections` gains
  `bundles_of`. The app doesn't change: pick a bundle's row and Route
  lists "Bus". 36Keys' only bundle, U1 ⇄ U2 (13 connections), is one
  module placed on both faces, its trunk 0.41 mm: not a bus, so Route
  there is unchanged; Measure uses a 16-pin test board as well.
- **2026-12-13 (R14 design revised):** docs only. The first Code
  session built the design and found a guide per lane can't keep a lane
  on its line: `Map::search_along` uses a guide only to pick the
  corridor's triangles, and `band::pull` then pulls the lane tight
  inside it, so lanes ran straight or hugged bends (on the walled
  headers board pin 1 passed the wall on the other side from the rest).
  With the lanes' pads merged the spine also took the longer side of the
  wall. Revised in `routing_algorithms_plan.md`: each lane's middle is
  the spine (in the bus's style) offset sideways by its place (`places`:
  each neighbour its own widths and gap apart), mitred, a piece that
  collapses at a tight bend dropped; its ends cut back in a stagger
  (`staggers`) so each fan can turn towards its pad; every middle
  checked against a scratch copy of the router and laid there before
  any fan; fans straight where clear, else routed by the engine on the
  spine's layer; a lane that fails anywhere is routed plainly. A lane is
  one track with a normal record (`laid::lay_points`), so it re-flows
  like any route and isn't pinned. The spine no longer merges pads and
  is tried straight and past each side of the first copper in its way,
  the shortest pulled line kept. What was built stays; only
  `four_connections_are_laid_as_a_bus` was failing, and its step bound
  tightens to 0.45 × √2 + 0.01 mm.
- **2026-12-13 (R14):** bus routing. `connections::bundles_of`;
  `suggest/bus.rs` has `suggest_bus`, `Bused`, `bus_bundles`, `BUS_LEAST`,
  `BUS_TRUNK_LEAST`: a spine found on one layer (tried straight and past
  each side of the first copper in its way, the shortest pulled line
  kept, pads not merged), each lane's middle that spine offset sideways
  by its place (`places`, `offset`), ends cut back (`staggers`, `trim`),
  every middle checked in a scratch router before any fan, fans straight
  where clear else routed by the engine, then each lane laid with the new
  `laid::lay_points` (one track, a normal re-flowable record), and the rest
  routed plainly. Best of all gets a "Bus" way after the order ways and
  before PathFinder, kept only when a bus was laid; `ways_tried` adds
  `BUS_SHARE` (1). The first attempt (a guide per lane) failed because
  `band::pull` pulls a lane tight inside its corridor whatever the guide;
  it was replaced as designed. Tests: `tests/bus.rs` (8, `headers` board
  in `tests/common`), unit tests in `suggest/tests.rs`, `laid/tests.rs`
  and `connections/tests.rs`; the two `ways_tried` counts add
  `BUS_SHARE`. 36Keys has no bus bundle: Route is unchanged (4.5 s,
  release; best PathFinder, 8 routed). On the 16-pin test board all 16
  lanes are laid in 5 ms, 0.45 mm apart at the wall, every fan straight;
  Bus ranks third of four in Best of all (528.7 mm, score 1.50, against
  1.07 and 1.16): neat, not shortest. No drawing file format change.
- **2026-12-13 (R15 design):** docs only. MCTS with A\* is designed in
  `routing_algorithms_plan.md`. Not a `Sequencer`, as sketched (it gives
  an order before routing and never sees a result), but a fifth routing
  loop, `suggest_mcts` (`suggest/mcts.rs`), run once in Best of all after
  PathFinder as "Tree search", only when no way routed everything cleanly
  and a connection the best way left unrouted was routed by another way.
  A routing costs about 70 ms on 36Keys, so it doesn't search the whole
  board: it keeps the best way's routes and lays again only the knot,
  the connections it left (at most 3) and its routes within 3 mm of
  where they got stuck (at most 5 in all), on a base router replayed per
  rollout with R12's `grow`. Each tree step is "this connection next, by
  this engine"; not layers (each engine picks its own; Bottom first
  already paints) nor sides of obstacles (a guide needs a probe route
  per connection, and Maze can't be guided). UCT with a constant of 0.7,
  rollouts finishing the knot in order with the first engine, the stuck
  ones tried first so the first rollout is rip-up's try; no random
  numbers, so no seed, and a run repeats. The budget is routings, not
  time: 4 per connection (`MCTS_SHARE`, also its progress share), at most
  64. Stop drops it as it does every way. Rollouts are scored on
  `Figures` without `clearance`; the result kept by `score`. On 36Keys
  its 3 failures are blocked by pads, so the gate should keep it from
  running and the gain there is nil; on the test boards it matches what
  rip-up already gets. `ways_tried(_, _, true)` adds `MCTS_SHARE`. Tests
  in `tests/mcts.rs` and `suggest/tests.rs`; `tests/common` gains
  `walled_with` and `crowded_and_far`. The app doesn't change.
- **2026-12-13 (R15):** tree search. `suggest/mcts.rs` has `suggest_mcts`,
  `Searched` and `MCTS_KNOT`: the best way's knot (at most 3 connections
  it left unrouted, those another way routed first, and its routes within
  3 mm of where they got stuck, at most 5 in all) laid again round a
  base of its other routes, by UCT over "this connection next, with this
  engine" (`pick`, `reward`, constant 0.7), each rollout finishing the
  knot in order with the first engine and scored on `figures_of`; the
  state replayed from the base per iteration with R12's `grow`. Best of
  all runs it once as "Tree search" after PathFinder when no way routed
  everything cleanly and `order_mattered` (a connection the best left
  unrouted, another routed), with a budget of `MCTS_SHARE` (4) routings
  per connection, at most 64; `ways_tried(_, _, true)` adds
  `MCTS_SHARE`. `score` is now `figures_of` plus `clearance`; rip-up's
  `net_of` and `distance` are `pub(super)`. Tests: `tests/mcts.rs` (8),
  two unit tests in `suggest/tests.rs`, `walled_with` and
  `crowded_and_far` in `tests/common`; the two `ways_tried` counts add
  `MCTS_SHARE`. On 36Keys no way routes any of the 3 pad-blocked
  connections, so Tree search doesn't run: Route 4.5 s before and after,
  best PathFinder, 8 routed. Searched anyway it routes the same 8 (9
  vias, 102.7 mm, score 1.65 as the best's) in 1.4 s: no gain. On the
  walled boards it matches the rip-up twin. No drawing file format
  change.

- **Trim dead copper; delete all tracks and vias.** `ecad-core/src/trim.rs`:
  `trim_dead_copper` cuts each track back to the first and last places it
  meets a pad, via, pour or track (another track's corner on it counts,
  as in `BoardCopper`), removes tracks meeting fewer than two, vias
  meeting no pad or pour and under two tracks, and islands (a
  `BoardCopper` group with no pad and nothing in a pour outline);
  repeated until nothing changes; route records losing copper go.
  `clear_tracks_and_vias` empties tracks, vias and routes. App
  (`sheet_view/trim_copper.rs`): Edit ▸ Trim Dead Copper (one undo, note
  under Connections), Edit ▸ Delete All Tracks and Vias… behind
  GPUI's native `window.prompt` (Warning, "Delete All" / "Cancel");
  Re-route, Fix faulty and accepting suggestions that replace old copper
  trim in the same undo. Commands `trim-copper`, `delete-all-tracks`.
  Tests: 6 in `trim.rs`. No drawing file format change.

- **Trim: pours join only their own net.** A pour with no outline covers
  the board, so every via counted as "in a pour" and dead-end vias of
  other nets stayed. `trim::in_pour` now counts a pour only for copper of
  its net (`BoardCopper::zone_nets` against the group's net) or copper
  reaching no pad (a stitching via). On 36Keys: 3 lone vias go, 3 tracks
  cut back, unrouted 17 before and after. Test:
  `a_pour_of_another_net_joins_nothing`.

- **Trim: copper on no net goes.** Tracks and vias whose group has no
  net (`BoardCopper::net_of_group`) are removed, so islands and copper
  to pads on no net go even under a pour; `in_pour` no longer lets
  net-less copper count. A lone via in pours of one net on two layers
  or more (`trim::stitches`) stays, so pour stitching survives. Tests
  use `trim_using` with every pad and pour on one net
  (`on_one_net`); new `copper_on_no_net_goes`,
  `a_via_stitching_pours_of_one_net_stays`. On 36Keys: 1 track and 2
  vias go, unrouted 17 before and after.

- **Opaque or see-through copper.** The Layers card has a Copper row,
  See-through (as before) or Opaque; Cmd-K `toggle-opaque-layers`. Kept
  in `layer-look.txt` in the state folder (`layer_look.rs`), not in the
  drawing. `BoardOverlay::opaque` reaches `BoardToSheet`, whose `copper`
  and new `pad_copper` make the colour solid (`opaque_if`); pours and
  router ghosts keep their own alpha, and Dim still fades. Tests:
  `opaque_copper_hides_what_is_under_it`,
  `see_through_unless_the_file_says_opaque`. No drawing file format
  change.

- **Opaque copper as a check box.** The Layers card's See-through /
  Opaque chooser became an "Opaque copper" check box, using a new shared
  `cards::check_box` (a ticked blue box with its label, the whole row
  clickable).
  Pours now draw with their layer's tracks (`draw_layer_copper`: the
  layer's fill, then its tracks), far layers first, instead of every
  pour before any track.
- Pours' Show gains **Hatched**: a pour barely filled and lined across at
  45° (falling, unlike keep-outs' rising lines), holes left clear
  (`keepout::hatch_across`, even-odd over an outline and its holes). Saved
  as the view's `pour_hatched` beside `pour_shade` (see-through), so an
  older app still opens the drawing.
- **2026-12-14 (R16 design):** docs only. Push and shove is designed in
  `routing_algorithms_plan.md`, in two parts built in order. **R16a, the
  Route tool:** a new `shove/` module in `ecad-core`: `shove` (and
  `shove_step` for one click step) pushes other nets' copper out of new
  copper's way on a clone of the `Router`, and `Shoved { tracks, vias,
  routes, depth, most }` holds what moved, ids kept and each moved
  route's record made again (`laid::record_again`) so it stays intact,
  re-flows and can be pushed again; `Board::apply_shove` puts it in by
  id. Only copper of intact laid routes moves, and only what `Pushable`
  (the board's movable copper as a route or run began) allows; pads,
  keep-outs, pinned routes and copper with no record stay, each refusal
  saying why; pours fill round the moved copper. A track is walked round
  an octagonal room (the rule's gap plus both half-widths, sides level,
  upright and 45°) on the side it was on, then tightened and kept 45°; a
  via moves straight away and its tracks follow; what a push runs into
  is pushed in turn, at most 3 deep, never back into what pushed it, 32
  pushes at most, nothing further than 2 mm. `check_shove` runs Design
  Check before and after and refuses a new error or a moved route no
  longer joining its pads. Tracks finished with the Route tool become
  laid routes (`laid::lay_drawn`, from `finish_route`, `add_via` and
  Tab, one undo as before; no format change, `routes` already exist), so
  they re-flow and can be pushed later; a hand edit still pins them. The
  Route tool shoves a blocked click (switch "Push copper aside", on by
  default, in `push-aside.txt`), shows the moved copper as ghosts and
  puts the moves with the track as one undo. **R16b, Route, Suggest and
  Best of all:** a connection the engine can't route falls back, inside
  `plan_connection_with` when `Steer.push` holds a `Pushable`, to
  `plan_pushing` (`suggest/push.rs`): a way found on Maze's grid through
  other routes' room at `PUSH_TOLL` (4) but never over their copper, laid
  round the fixed copper (`Router::without`), then shoved and checked.
  `Laying` gains `shoved`, applied by `suggest::put` and `Router::lay`,
  so Suggest, the Route buttons, Tab, every way of Best of all, rip-up
  (which never takes up a pushing laying), PathFinder's fallback and tree
  search all carry the moves, and accepting stays one undo. A run pushes
  only copper from before it. `Figures.moved` costs `PUSH_MM` (2 mm)
  each; `clearance` and `same_copper` count moved copper; ghosts show it.
  36Keys as saved (9 tracks, 13 vias, 9 intact laid routes, 14
  connections needing a track, all routed by Suggest) is measured on
  click steps and on new tracks beside each laid track and via for R16a,
  and made crowded (half its connections laid first) for R16b. Tests in
  `tests/shove.rs` and `tests/push_route.rs`. No drawing file format
  change.
- **2026-12-14 (R16a):** push and shove in the Route tool. A new
  `ecad-core` module `shove/`: `shove` pushes other nets' laid tracks and
  vias out of new copper's way on a clone of the router (a track walked
  round an octagonal room on its own side, `shove/hull.rs`; a via moved
  straight away, its tracks following), what they run into in turn, at
  most 3 deep, 32 pushes, 2 mm; pads, holes, keep-outs, pinned routes and
  copper with no record refuse, each saying why. `Shoved` keeps ids and
  each moved route's record made again (`laid::record_again`), so it
  stays intact, re-flows and can be pushed again; `Board::apply_shove`
  puts it in; `Pushable` says what may move; `shove_step` is a click's
  step; `check_shove` refuses a new Design Check error or a moved route
  no longer joining its pads. `Router` gains `add_in`, `shift`,
  `start_of`, `via_in_the_way` (and `via_fits` uses it, same answers),
  and `shoved`. Tracks finished with the Route tool are laid routes
  (`laid::lay_drawn`, in their net class's style), so they re-flow, can
  be pushed later and aren't merged by tidying. In the app
  (`sheet_view/shove_route.rs`), a blocked click pushes copper aside when
  **Push copper aside** is on (`push_aside.rs`, `push-aside.txt`, on by
  default; a check box under the Connections card's Engine row, Cmd-K
  `toggle-push-aside`): the preview shows the step clear, the moved
  copper as ghosts and "Pushes a track aside"; the moves wait with the
  route and go on with the track as one undo; Backspace forgets shoves
  for corners taken back; **V** starts a fresh route at the via; Tab
  routes round the copper as it will be. A 45° track walked round a 45°
  room keeps its walked corners, so only the stretch by the pusher
  moves. 36Keys as saved (9 tracks, 13 vias, 9 intact laid routes, 14
  connections needing a track): 9 tracks and no via may move (the laid
  vias are in pads); no click step from a pad is blocked by laid copper
  (13 by pads and holes, 1 by the keep-out, all still refused, now with
  "pads don't move"); of 18 new tracks 0.3 mm beside the laid tracks, 4
  shove and pass Design Check (depth 1, at most 0.18 mm), 10 meet pads, 2
  the keep-out, 2 a via in a pad; a shove takes at most 0.5 ms, 46 ms with
  its two Design Checks. Tests: `tests/shove.rs` (13), `shove/tests.rs`,
  `route/tests.rs`, `laid/tests.rs`, `push_aside.rs`. No drawing file
  format change.
- **2026-12-14 (R16b):** Route, Suggest and Best of all push copper
  aside (routing plan R16b). `Steer.push` (a run's `Pushable`, made once
  from the board it starts on) reaches `plan_connection_with`, which
  falls back to `suggest::plan_pushing` (`suggest/push.rs`) when the way
  across and the pour both fail: Maze's grid on `Router::without` the
  pushable copper, its room charged `PUSH_TOLL` (`Soft`), laid round
  fixed copper, then `shove` and `check_shove`; its reason follows the
  plain one ("…; pushing aside: …"). `Laying.shoved` holds the moves;
  `put` applies them first and `Router::lay` shifts them. Best of all
  (`candidates_every`), PathFinder and tree search take `push`; rip-up
  and tree search never take up a pushing laying; `Figures.moved` costs
  `PUSH_MM` (2 mm) a move and the summary says "· pushes N". In the app,
  with Push copper aside on, Suggest, Route, the Route buttons and Tab
  push; ghosts show the moved copper, a moved track fades, notes say
  "(pushed 2 tracks aside)". As the user asked, R16a changed too: anything
  but a pad may now be pushed, however it was placed (a track or via, laid,
  drawn by hand, pinned, or placed with V); pads, holes, keep-outs, vias in
  pads and copper met away from its ends stay; `check_shove` checks no joined pads come apart; a pushed 45°
  track hugs the pusher's room with 45° turns (`Shove::hug`) instead of
  keeping its walked corners. 36Keys: Best of all 4.75 s with push off
  and on (14/14, nothing moved); crowded with the shortest 7 laid first,
  2.77 s both ways, 7/7, nothing needed pushing; the pushing way asked
  directly routes 4 of 7 (moving at most one track, 0.71 mm) in
  82–185 ms each. Tests: `tests/push_route.rs` (9), `tests/shove.rs`
  (16), `route/tests.rs`, `suggest/tests.rs`. No drawing file format
  change. Known limit: the final tightening of a pushing way only goes
  round fixed copper, so a way can still be refused as crossing a
  pushable track (the plain reason stands).
- **2026-12-15 (R16 docs):** docs pass. `using.md` now says the
  Backspace/Esc behaviour of a pushing track, where the push check box
  sits (under the Engine row), that Best of all and Fix faulty push too,
  and the pushing note for the Route tool. `CLAUDE.md` names `push.rs`
  under `suggest/`. The R16b entry says anything but a pad may be pushed
  and records the known limit above. Checklists in `routing_algorithms_plan.md`
  were all ticked already.
- **2026-12-15 (R16 tidy):** the pushing way no longer cuts across
  the copper it pushes (R16b's known limit). `plan_pushing` threads,
  bands and makes 45° its grid way on `Router::squeezing` the pushable
  copper (a router that lets a route, or a via, come within a hair of
  that copper, `KEEPOUT_ROOM`, but never over it) instead of on
  `Router::without` it, so the band is pulled tight up against a
  pushable track rather than across it, and the shove pushes it the full
  gap. The grid's shut cells and via fits come from that router too, and
  the laying's record is made again (`record_again`) round the copper as
  pushed. `Router::without` and push.rs's own soft-copper checks went.
  36Keys (now 39 tracks, 46 vias, 23 laid routes; 2 connections left):
  the pushing way asked directly routes 2 of 2 (was 1). Cleared in
  memory, the shortest 11 laid by Suggest, then the pushing way on each
  of the other 14: 11 routed and 3 refused by pads or no room (was 4
  routed, 9 refused as crossing, 1 by a pad), 18–174 ms each. Tests:
  `tests/push_route.rs`
  `a_pushing_way_is_pulled_tight_round_pushable_copper_not_across_it`,
  `route/tests.rs`
  `a_squeezing_router_lets_a_route_up_to_its_copper_but_not_over`
  (replacing the `without` test). No drawing file format change.

- **2026-12-15 (pop-up by the click):** the pop-up that appeared far from a
  clicked track was the mini-toolbar, centred above the track's whole
  bounds. `mini_toolbar::place` takes an optional click point (window
  pixels): the row goes just above it (`CLICK_ABOVE`, below it with no room),
  centred and clamped to the canvas. `SheetView.mini_click` holds the click
  in sheet mm with the ids it selected, set by `on_mouse_down` after a left
  click that leaves something selected (`note_mini_click`), mapped through
  the view each frame so it follows pan and zoom, and ignored once the
  selection differs (rubber band, Select All, Find, undo keep the old
  placement). Tests in `mini_toolbar.rs`: a click puts the row above it,
  below it near the top, inside the area by an edge. No file format change.
- **2026-12-15 (doubled vias):** auto-routing never leaves two vias of
  one net on top of each other. On 36Keys three pads of U1 (XIAO, top)
  had two vias each, 0.16–0.26 mm apart, all on the switch nets sw2,
  sw3 and sw18: one laid by the route from U1's pad to U2's (the same
  footprint on the bottom, its pad 0.16 mm off U1's), at U2's pad's
  middle, and one by the route from the switch to U1's pad. The cause:
  `topo::via_fits` (the search's via check, also used by
  `laid::vias_to_pads`, which moves an end via to the pad's middle, by
  Maze, PathFinder, pushing and joining through a pour) only asked
  `Router::via_in_the_way`, which skips the route's own net's copper
  (`Start::owns`), so a second same-net via could go anywhere, even onto
  the first; and the search never knew the end pad's via already
  reached every layer. Now `Router::own_via_in_the_way` refuses a via
  within `fab.via_gap` of a via of its own net (different nets as
  before), and `Aim::new` gives an end pad with a via of its net over
  its middle that via's layers too (`suggest::pad_via_layers`), so the
  route arrives on any of them and reuses it: Suggest, the Route
  buttons, Tab, Best of all, Re-route and Fix faulty all go through
  it. `Reroute::take_away` keeps a via another track still meets (a
  route reusing it), and `put_back` doesn't put it twice. Trim Dead
  Copper merges same-net vias that overlap or sit closer than the via
  gap first (`trim::merge_vias`: the one at a pad's middle kept, else
  the one more tracks meet; the other's tracks moved onto it; their
  route records dropped), counted in `Trimmed.vias_merged` ("Merged 3
  doubled vias"). Design Check's spacing (`copper_index::spacing`) now
  measures vias against vias: of one net they want the via gap ("two
  vias of one net are … apart"), of different nets the larger of that
  and the nets' gap. 36Keys, read-only, in memory: as saved, 3 pairs
  (now 3 Design Check errors, before 0); Trim merges 3 vias and removes
  the 4 short tracks left with no length, still to route 8 before and
  after, 0 pairs and 0 errors after. Suggest on every connection with
  the tracks and vias cleared: 23 of 38 routed either way, 45 vias and
  0 pairs (before the fix 50 vias and 1 pair). Re-routing each laid
  route on its own, twice round: 0 pairs after each round (the count
  still to route moves by a few as before the fix: Re-route's own
  behaviour, not vias). Tests: `tests/doubled_vias.rs` (a route to a
  pad with a via of its net reuses it; re-routing twice adds no second
  via in the pad; Design Check flags two vias of one net too close),
  `trim::tests::two_overlapping_vias_of_one_net_merge_into_one`; each
  fails without the fix. No drawing file format change.

- 2026-12-15 — Dragging a via. Pressing a via (not with shift/⌘) and
  dragging moves it, taking along the track ends on it: `Board::ends_on_via`
  (each track on a layer the via reaches with an end within its ring) and
  `Board::move_via` in `track_edit.rs`. In the app, `BoardDrag::Via`
  (`track_drag.rs`: `press_via`, `drag_via`, `end_via_drag`) moves in
  pitch steps from where the via was, one undo, and tidies the moved
  tracks on release. A via over a pad still picks the footprint. Tests:
  `track_edit::tests::dragging_a_via_takes_the_track_ends_on_it_along`,
  `a_blind_via_takes_only_the_ends_on_its_layers`. No drawing file format
  change.

- 2026-12-15 — One via in a pad, in its middle. On 36Keys, U1 pad 23
  (top) and U2 pad 24 (bottom), a reversible pair, had two vias of
  their net in them: one joining the faces with a top stub to the
  middle, the other at the end of an Inner(2) route with a top stub of
  its own. The cause: the search puts a via in the middle of a triangle
  of free space, and `laid::vias_to_pads` moves an end via to the pad's
  middle only where one fits, which a via already in the pad stops
  (`own_via_in_the_way`); and `Aim::new` reused only a via over the
  pad's middle (`suggest::pad_via_layers`), so a via elsewhere in the
  pad was never used and a second went beside it. Now
  `suggest::pad_via` (replacing `pad_via_layers`) gives an end pad's
  via of its net wherever in the pad: one over the middle as before
  (the end stays at the middle), else the one nearest it, and the
  route ends at that via on any of its layers (`Aim`'s end moves to
  it; `Ready::shape` takes the ends from the `Aim`, so the record's end
  is the via's point, on no pad). Trim Dead Copper merges two vias of
  one net or more in one pad (same span, on a layer of the pad) into
  one (`trim::merge_pad_vias`, `pad_merge`): the one in the middle
  kept, else the one more tracks meet, moved to the middle where a via
  fits (clear of other nets' copper, keep-outs and the net's other
  vias by the via gap, and inside every pad the vias were in); the
  others' track corners move onto it, each moved piece checked clear
  (`Router::in_the_way`), and tracks left lying all in a pad holding it
  go. It's undone for that pad if the pads joined change.
  `Trimmed.vias_centred` counts the moves ("moved 1 via to its pad's
  middle"). 36Keys, read-only, in memory, Trim: 35 tracks, 40 vias, 10
  still to route, 0 Design Check errors before; 33, 39, 10, 0 after,
  the pad with one via at its middle and the Inner(2) track ending
  there. Laying that route again with the old via still in the pad
  ends it at that via, with no new via. Tests: `tests/doubled_vias.rs`
  (`a_route_into_a_pad_uses_a_via_of_its_net_off_the_pad_middle`,
  `trimming_merges_two_vias_in_a_pad_into_one_in_its_middle`), each
  failing without the fix. No drawing file format change.
- 2026-12-15 — Track angles, and icons for the board's choices. The 45°
  style was already each net class's default, but `band::diagonal::redraw`
  kept the any-angle piece wherever neither two-piece bend to the next
  corner was clear: 36Keys, cleared and routed again in memory, had 38
  off-angle pieces (382 mm) routed one by one and 21 (321 mm) negotiated.
  Now it first steps towards that corner, halving the step down to
  0.02 mm (`step_towards`), taking the longest step a bend reaches, and
  goes on from there; the same runs have none (22 and 23 of 38 routed
  either way). `rules::board_style` (every class's style when they
  agree) and `set_board_style` (each built-in class set, the drawing's
  own following their base; 45° saves nothing) back a **Track angles**
  row in the Connections card's Advanced fold (`angles_row`, undoable,
  putting away suggestions and candidates). New icons (`TeardropOn`/
  `Off`, `PlaceAuto`/`PlaceByHand`, `Angles45`/`AnyAngle`) show the
  Teardrops, Placing and Track angles choices (`segmented::choice_icon`),
  named in their tooltips. Tests: `rules::tests::the_board_style_sets_
  every_class_at_once`, `band::tests::a_piece_no_bend_reaches_is_stepped_
  along_at_45`. No drawing file format change.
- 2026-12-15 — Best of all as an engine choice, icons for Engine and Show.
  `engine::BEST` (`engine/best.rs`) routes a connection with each engine
  (only those that can be steered when a guide or painted layer is
  given), costs each laying as Compare would one connection
  (`laying_cost`: length, vias, bends, detour, copper pushed aside), and
  keeps the cheapest; with none, the first engine's reason. It's a choice,
  not an engine: `engines()` is unchanged (so Compare never runs it),
  `choices()` adds it for the Engine row and `by_id`, and with it chosen
  `compare_engines` runs every engine in order. The Engine row and the
  Connections card's Show toggles show icons (`EngineTopo`, `EngineMaze`,
  `EngineBest`, `ShowBundle`, `ShowCongestion`, `ShowRouter`), named in
  their tooltips. Tests: `engine::tests::best_of_all_is_a_choice_but_not_
  an_engine`, `best_of_all_keeps_the_cheapest_engines_route`, and `best`
  read back from `engine.txt`. No drawing file format change.

### 2026-12-15 — Reversible footprints' pads routed

- Same-numbered pads of one footprint stayed joined even when they were surface pads on opposite faces (the Kailh PG1350 reversible socket's front and back copies of pins 1 and 2), so no connection joined them and they were never routed. `board_copper::joined_inside` now leaves such pairs apart; through-hole and same-face pads are joined as before. No file or library change.

### 2026-12-16 — Linked swaps for twins

- Two parts back to back on opposite faces, their numbered surface pads lying on one another (36Keys's U1 on top and U2 flipped under it), are twins: `swaps::twins` finds them from the board's copper, each with the twin's pin under each pin. Suggestions never swap a twin's pins alone: `Swap::Linked` swaps them with the twin's pins under them, as one undo, only when the twin's swap sets allow it; `apply` notes each part's swap. A twin's pads joined to the pads under them by vias (and nothing else) still move. Typing a twin's Pin swaps gives its twin the mapped sets (`twin_sets`), and the card names the twin. No saved field. On a copy of 36Keys with pins 4-11 and 15-30 swappable, taking the best suggestion each time went from 92 crossings to 16 in 19 swaps. Tests: `tests/swaps.rs` (twins found, linked swap keeps the pins lined up, vias, the twin's sets, `twin_sets`).

### 2026-12-16 — Compact swap rows

- The Swaps list shows each swap short (`swaps::short`: "U1 6↔23 · U2 9↔24") with a short gain (`Suggestion::gain_short`: "−12 crossings · −15.1 mm") and a small ⇄ button (`Icon::SwapPins`), so long linked swaps fit the panel. Swap notes now say the short form; a linked swap's notes share it, and Swaps to review shows notes in a row with the same words as one row (`swaps::review_groups`) with a ✓ button that reviews them together, as one undo. No saved field. Tests: `tests/swaps.rs`.

### 2026-12-16 — Swappable pins ringed on the sheet

- Pins that can swap get an orange ring on the sheet (`settings::canvas::SWAPPABLE`), apart from the filled dot on pins swapped and not yet reviewed. `swaps::swappable` gives them by placed part: the pins of a part's own sets (a plain two-pin part's ends aren't ringed), and for a twin only pins whose pin under them can swap with the pin under another of their set. Test: `tests/swaps.rs` (`swappable_pins_are_those_that_can_really_trade`).

### 2026-12-16 — A swappable pin lit with its twin's

- Pointing at a ringed (swappable) pin on the sheet lights it with a bold ring, and the pin under it on its twin with it (`swaps::pin_pair`; the app's `swappable_pin_at`, kept in `SheetView::pin_lit`, drawn from `Overlay::pins_lit`). Test: `tests/swaps.rs`.

### 2026-12-18 — GPUI 0.3.0

- GPUI moved from 0.2.2 to 0.3.0. The platform backend is now its own crate, `gpui_platform` (pinned with GPUI); the app starts from `gpui_platform::application()`. Its `font-kit` feature must be on: without it macOS draws no text at all. Changes that followed: `open_window` is async (the window's opening failure is reported when it lands), `AsyncApp::update` returns its value instead of a `Result`, `Window::focus` and `Modifiers::secondary` take the app, `ShapedLine::paint` takes an alignment, `Window::paint_svg` takes optional SVG data, `Corner` is `Anchor`, scroll-wheel events are `ScrollEvent`/`on_scroll`, and menus carry `disabled`. `KeyBinding::new` no longer reads `secondary-`, so the app's key equivalents go through `bind` in `main.rs` (`KeyBinding::load`). No saved field; nothing the user sees changes.

### 2026-12-18 — A notification when routing finishes unseen

- A routing job (`run_routing`: Route, Suggest, Sketch, Re-route and the rest) that ran 5 s or more and ends with its window not in front posts a system notification (`sheet_view/job_notice.rs`, GPUI 0.3's `show_system_notification`): the job's label and drawing as title, its new toolbar note (or "Done.") as body. It's tagged by the window's view, so a newer one replaces the last; clicking it brings that window to the front (`on_job_notice_clicked`, set up in `main`). A stopped job says nothing. Notifications need the app bundle; the bare debug binary skips them. No saved field. Tests: `job_notice.rs`.

### 2026-12-18 — Settling routes notify too

- Routes settling after a move (`reflow_live.rs`'s `start_settle`, timed from when settling began, across starts again) post the same notification when they took 5 s or more with the window in the background: "Settling routes finished", saying how many routes were laid again (`job_notice::reflow_body`). `tell_job_done` now takes the body. Compare's engine runs already went through `run_routing`, so they notified already; File ▸ Compare With has no long work. No saved field. Tests: `job_notice.rs`.

### 2026-12-18 — Open Recent greyed out when empty

- File ▸ Open Recent is a disabled submenu (GPUI 0.3's `Menu::disabled`) while there are no recent files, in place of a "No Recent Files" item tied to an action with no handler (`NoRecentFiles`, gone).

### 2026-12-18 — Text centred by GPUI, badges sized to their text

- `draw_face_centered` lets GPUI centre the line (`TextAlign::Center` in a zero-wide box, new in GPUI 0.3) instead of working out its left edge. The board's note badges (a blocked route's reason, what a route pushes, the topological preview's note, a suggestion's crossing note) go through `draw_badge`, sized to the text as drawn (`text_width`) rather than guessed from the number of characters, and a bus's tooltip is as wide as its widest line.

### 2026-12-18 — Icon buttons named for VoiceOver

- The toolbar's buttons (`toolbar_button`) and the cards' icon buttons (`cards::icon_button`) carry GPUI 0.3's accessibility: role Button, their tooltip name as label (the toolbar's help line as description), selected when lit, and an accessible Click that does what a click does. Checked in the app: the buttons show in the macOS accessibility tree by name, and pressing **Via** through it picks the via tool.

### 2026-12-18 — App-level tests on GPUI's test platform

- `ecad-app` takes GPUI's `test-support` as a dev-dependency, for tests of the app itself on GPUI's test platform (no screen). The key equivalents moved into `key_bindings` in `main.rs`; tests there check they parse (`KeyBinding::new` with `secondary-` panicked at startup after GPUI 0.3, unseen by any test: the test fails on it), that `secondary-` is ⌘ on macOS and Ctrl elsewhere, and that the menus build. They only read the state folder. Turning the feature on rebuilds GPUI's Metal shaders, so the build needs `metal` reachable through `xcrun` (Xcode, or the Metal toolchain's `usr/bin` on `PATH`).

### 2026-12-18 — Tab between card fields

- While a card's field is being typed into, **Tab** commits it and starts the next field (**Shift-Tab** the one before, wrapping round), its text selected. Each field registers itself while drawn (`SheetView::tab_stop`, called from `edit_box` and the other card field rows: Board, Placement, the selected parts', footprints' rotation, copper, draft, shape, Arrange, title block), in drawing order, and the list is cleared at the start of each render (`sheet_view/tab_stops.rs`). A field not registered (a sheet label, Find, a sheet tab's name) keeps its old Tab behaviour; while routing (no field being edited) Tab still lays the route. Checked in the app on the Board card. Tests: `tab_stops.rs`.

### 2026-12-19 — K1: KiCad board import, core

- `kicad::import_board` reads a `.kicad_pcb` (KiCad 6 to 10) as a drawing: the board on its own first page (auto-place off), a stand-in schematic after it, and the board's footprints as a map for `BoardCopper::new`, with notes on what didn't come in exactly. In `kicad/board/`: `placed.rs` turns each placed footprint back into library form (the footprint's angle taken off pad and text angles, which are absolute in a board file; a bottom one mirrored in y back to its top form and placed bottom-side turned θ + 180°), numbers pads (kept when all are whole numbers from 1, else natural order with the KiCad name as the pin name), and shares one footprint between placements whose pads match (`R_0603~2` when they don't); `outline.rs` joins `Edge.Cuts` (on the board and in footprints) into the outline and cut-outs (keep-outs for everything); `copper.rs` reads tracks, arcs as short lines, vias with blind spans, zones per layer and rule areas as keep-outs; `stand_in.rs` makes a `pin_table::symbol` box per part with a stub and label on each pin that shares a net, fifty parts to a page. Nets come by name in KiCad 10 (`(net "GND")`, no table) or by number before. The design and what changed from the first sketch (angles keep their sign; KiCad flips about its own x axis, not y) are in `routing_evals_plan.md`. No saved field.
- Fixes found on the way: the S-expression reader decodes UTF-8 (`µ`, `Ω` came in garbled) and `\n`; the shared pad reader drops pads with no copper (KiCad's paste windows became copper pads in `.kicad_mod` import too); `BoardCopper` joins a track to a pad whose centre it runs over, as KiCad does, not only one with a corner on the pad, unless the track is already another net's (left apart, so the spacing check still reports the short: `reroute_hole.rs`'s straight track over R3's pad).
- Tests: `tests/kicad_board.rs` on seven hand-written boards in `tests/fixtures/kicad/` (two parts with track and vias, a bottom part turned 90° with a pad turned 30°, BGA names and a pad named 0, an arc outline with cut-outs, zones and rule areas, four layers with a blind via, KiCad 10's net names and arcs), unit tests in `kicad/board/`, and an ignored one reading any board from `ECAD_KICAD_BOARD`. On a real 4-layer KiCad 10 board (229 pads, 728 tracks, 122 vias, 20 pours) it imports in 15 ms and all but 4 connections join; those 4 go through stitching vias that only a pour reaches, which eCad's fill doesn't yet take as the pour's (K2).

### 2026-12-19 — Vias keep a net

- `Via::net` (drawing revision 21): the net a via is on when no pad's copper reaches it. A stitching via that only a pour reaches used to have no net, so the fill kept clear of it as another net's copper and never joined it. `BoardCopper::via_nets` holds each via's net index, and `net_of_group` gives a group that no pad reaches its via's net, so the fill, the ratsnest and Design Check all see it. The KiCad importer keeps each via's net from the file. The board's **Stitching vias ▸ Add them** puts its vias on the pour's net.
- `BoardCopper` also joins a via to a track whose copper overlaps the via's ring with no corner inside it, as KiCad does, unless they're on different nets (left apart, so it's still a short).
- On the real KiCad 10 board, every connection now joins; it was 4 open. Tests: `format.rs` (`a_via_keeps_its_net_at_revision_twenty_one`, fixture `drawing-v2-r21.json`), `kicad_board.rs` (`stitching.kicad_pcb`: an overlapping via and a stitching via joined through two pours; a via overlapping another net's track left apart).

### 2026-12-19 — K2: corpus check

- `tests/kicad_corpus.rs` (ignored; `ECAD_CORPUS` names a clone of punkfab/pcb-corpus) imports every `boards/*/board.kicad_pcb` and checks that the designer's routing leaves nothing unrouted, with the pours as KiCad filled them; that every net KiCad has on two pins or more is on as many pins in eCad, and no others; and that `unrouted.kicad_pcb` has the same parts and pads and no tracks or vias of its own. `ECAD_CORPUS_ONLY` checks some boards and prints each open connection, `ECAD_CORPUS_SKIP` skips some. All 235 boards in 15 s in release: 229 pass, and 6 KiCad 5 files are left out for K5 (`LEFT_OUT`). It began at 96.
- `BoardImport::fills`: KiCad's own fill of each pour from the file (`filled_polygon`), as `pour::Fill`s, to check against. eCad's own fill differs (thermal spokes where KiCad joins solidly, spokes that don't fit) and took 12 minutes on one board of 1,231 small pours, so the check doesn't use it.
- `BoardCopper` joins copper that overlaps, as KiCad does: tracks side by side, a track's edge over a pad, a via's ring over a pad, stacked pads. An overlap joins once both sides are known to be on one net (each join can tell the next); copper of no net joins only where it links two groups of one net, so a stray that a widened track runs into stays a clearance problem (`pour_link.rs`). A fill piece joins what it touches (copper over its edge too, as a thermal spoke ends on a pad's side) but never another net's, and each piece is a node, so two pours of one net whose fills meet are joined. Pairs far apart are skipped by their boxes.
- The importer, from what failed: copper drawings with a net (`gr_line`, `gr_arc`, `gr_curve`, a shape's edge) are tracks and filled ones pours (`outline::shape_points`, shared with the outline); a track's layer can be KiCad 9's `(layers "B.Cu" "B.Mask")`; an SMD pad's `(drill (offset …))` moves its copper; pads that share a name but not a net are a pin per net, and a nameless pad on a net a pin of its own (`placed.rs`); a net KiCad calls `unconnected-(…)` gets labels when it is on two pins; a custom pad on a board is its anchor plus a same-numbered pad per shape (`footprint::placed_pad_pieces`: a line as a bar, a circle round, anything else the box round it), where the one box round it all shorted an antenna to the tracks under it. Library footprint import keeps the box. No saved field.
- Tests: `kicad_board.rs` (tracks side by side and a via ring over a pad, stacked pads, copper drawings and mask-layer tracks, an SMD pad's offset, shared and nameless pad names, an `unconnected-` net on two pins, a custom pad as pieces, two fills meeting and one touching another net's pad).

### 2026-12-19 — K3: KiCad board rules

- `BoardImport::add_rules(project, custom)` (`kicad/board/rules.rs`) reads a board's `.kicad_pro`: its minimums as the board's own fab limits (`Fab::Custom`; KiCad's one clearance as the gap, pad, via and plated-hole gaps), the `Default` class as the board's track width and clearance (and the Power and Ground classes' width, which eCad would otherwise widen), each other class as a `NetClass` on Signal, and each net its class from assignments, wildcard patterns or KiCad 6's lists (several, in KiCad 8+, as one class `"A + B"` taking each rule by priority). `BoardImport::relaxed` holds the rules the project sets below an error. Notes for what doesn't come in: `.kicad_dru` rules, via sizes per class, patterns that match nothing, footprints with their own clearance. The mapping and findings are in `routing_evals_plan.md`. No saved field.
- Fixes found by the check: Design Check measures round-cornered and oval pads to their rounded copper (`PadSite::exact_distance_to_segment`; routing keeps the square); two vias are held to the fab's hole gap between their holes, of any net, where two of one net were held to the via gap between their copper; the shared KiCad pad reader had the drill offset backwards (KiCad's offset moves the copper off the hole, so `.kicad_mod` import is fixed too).
- Tests: `kicad_board.rs` (`a_project_files_rules_come_in_as_the_boards`, with `fixtures/kicad/two_parts.kicad_pro`), unit tests in `rules.rs` (wildcards, defaults, where a net's classes come from), the slot's offset in `kicad/mod.rs`, and the ignored `kicad_corpus.rs` `clean_boards_meet_their_own_rules`: of the 77 boards that pass KiCad's DRC, none breaks its own rules in eCad's check (11 with custom rules reported apart, 6 known differences listed with why; it began at 63 failing). K2's check still passes 229 of 235.

### 2026-12-19 — K4: KiCad board import in the app

- **File ▸ Import ▸ KiCad Board…** (and the command *Import KiCad Board…*; `SheetView::import_kicad_board` in `sheet_view/files.rs`) opens a `.kicad_pcb` as a new drawing, reads the `.kicad_pro` and `.kicad_dru` beside it through `BoardImport::add_rules`, saves the board's footprints into `Library/Footprints` and prints the notes. `BoardImport::name_footprints_after` (`kicad/board/rename.rs`) names each footprint `<board> <name>` in the map, the placements and the stand-in parts, so none overwrites the user's own. No saved field.
- Tests: `kicad_board.rs` (`footprints_named_after_the_board_in_the_map_the_placements_and_the_parts`).

### 2026-12-19 — K5: KiCad 5 boards

- `import_board` reads KiCad 5 boards: `module` is a footprint (`kicad::board::footprints` and `is_footprint`, used by the placed parts, the outline and a footprint's own zones); a zone's `filled_polygon` with no `layer` is the zone's own. A board from before KiCad 6 (file version before 20211014, or with a `module`) carries its rules in the file: `rules::from_file` turns its `(net_class … (add_net …))` and `(setup (trace_min …) (via_min_size …) (via_min_drill …))` into the project file's JSON and runs the same `apply` as K3, so classes, the Default width and gap, each net's class and the fab minimums come in (the least class clearance is the gap, there being no board-wide one; a class's via size is noted only when unlike Default's). A project file beside it still applies after. No saved field.
- Tests: `kicad_board.rs` (`a_kicad_5_board_comes_in_with_its_classes_and_routed`, `fixtures/kicad/kicad5.kicad_pcb`: modules, an old-style `gr_arc` corner, a fill with no layer, net classes and setup), and the ignored corpus check, now 235 of 235 with `LEFT_OUT` empty. PCBench wasn't cloned, so its boards weren't run.

### 2026-12-19 — E1a: the routing eval's runner

- New workspace member `crates/ecad-eval`, binary `ecad-eval` (on `ecad-core`, `serde`, `serde_json`, `anyhow`, `libc`). `ecad-eval one --board <id> --router <r>` prints one JSON result line; `ecad-eval run --name <n> [--routers] [--boards] [--steps]` routes corpus boards (`ECAD_CORPUS` or `--corpus`) one at a time in process and writes `eval/<n>/` in cargo's target folder: `run.json` (commits, dirty tree, routers, budget, machine, start), `results.jsonl`, `notes/<board>.txt`. A board is made ready (`board::Ready`: `unrouted.kicad_pcb`, `add_rules` with `.kicad_pro`/`.kicad_dru`, `pour::fill_board`, the connections wanted, the problem keys it starts with), routed by `route` (`candidates_every`, both engines, the best by `best_first`), `suggest-topo`, `suggest-maze` (`suggest_steered`) or `pathfinder` (`suggest_negotiated`), stopped after `--steps` asks to go on (default 5,000, set from first runs: enough for every medium board), and judged (`judge::judge`: laid with `suggest::put`, refilled, open counted, new problems split into `GATE`, the board's relaxed rules and the rest, `figures_of`'s measures, a copper hash). `suggest::figures_of` is now public. What changed from the design, and what the first runs showed (concave outlines crossed, pour joins cut by later tracks, `route` 92 s on a 28-connection board, fills fast), is in `routing_evals_plan.md` under E1a. No saved field.
- Tests: `crates/ecad-eval/src/tests.rs`: `two_parts.kicad_pcb` (with its `.kicad_pro`) and `four_layer.kicad_pcb`, tracks and vias taken out, routed by every router: all routed, gate 0, the same copper hash twice; the budget stops a router; a result line reads back. First corpus runs: `0rax__esphome-xiao-base__pcb` with every router, and nine medium boards with no limit.

### 2026-12-20 — E1b: the eval's children, budgets, pictures and repeats

- `ecad-eval run` now routes in children (`pool::run`), `--jobs` at once (default half the cores): each `ecad-eval one --child` prints `stage <name>` lines and its result line; the parent kills one at `--limit`, or its seconds budget (20 minutes for steps) plus 5 minutes' grace (`killed`, with the stage), writes `crashed` with the exit status and stderr tail for one that dies without a line, and holds each child's stdin so they stop when `run` does. `peak_mb` is `ru_maxrss` in MiB. `--seconds` (wall time) is the other budget (`result::Budget` holds one or the other). `picture::draw` makes `svg/<board>.<router>.svg` (`--pictures failed|all`): open connections as red lines, gate problems as red rings. `--resume` keeps every line written; `--repeat N` writes `results.<k>.jsonl` per pass and `repeat.txt` (copper differences apart from status ones), with a copper hash per way (`Way.copper`); `--extra` takes `.ecad` drawings (`board::Ready::from_ecad`, copper stripped). Biggest boards first.
- A leak fixed in `ecad-core`: `BoardCopper::unrouted_of` took nets from a `HashMap` into one union-find, so where copper shorts two nets one net's ratsnest hid the other's connections, differently each run; now net by net, in order, each from its own groups.
- Done without a full corpus run (it takes days at 10 jobs); E2 does it. Repeats after the fix: 98 pairs on the biggest boards at 600 steps, 20 small at 5,000, and a 36Keys scratch copy on every router: no copper differs. The biggest 30 boards at 600 steps, clean / breaking rules / open / killed: `route` 2/3/18/6, `suggest-topo` 3/3/18/5, `suggest-maze` 3/3/18/5, `pathfinder` 1/1/25/3; routed 3,891, 5,098, 5,327 and 537 connections; peak 540, 229, 190 and 592 MiB. Slowest fills 175 s (sizif128, and as long to refill) and 150 s (Junco). Details, and the boards always killed, in `routing_evals_plan.md` under E1b. No saved field.
- Tests: `board_copper::a_short_doesnt_hide_another_nets_connection`; in `crates/ecad-eval/src/tests.rs`, `a_router_stops_at_its_seconds`, `a_picture_draws_what_is_open`, `a_repeat_lists_what_differs`, `flags_take_switches_and_one_budget`. Kill, crash (SIGABRT), resume and no-orphans tried by hand; K2/K3 pass on all 235 boards.

### 2026-12-20 — E1c: the routing eval on EC2 spot

- `scripts/aws/eval_ec2.sh` (with `make eval-ec2 NAME= ARGS= HOURS= TYPE= RESUME=1 YES=1` and `make eval-ec2-sweep`): rents one spot box, Melbourne first then Sydney (`c8g.24xlarge` by default, 96 vCPUs, the biggest Graviton under the 128-vCPU spot quota), uploads the working tree, runs `setup/eval.sh` (packages, rustup, the corpus at the laptop's corpus commit, `cargo build --release -p ecad-eval`), starts `ecad-eval run` under nohup with `--jobs $(nproc)` unless asked otherwise, pulls `evals/<name>/` home every 5 minutes, and on every exit pulls once more and terminates; a deadman of `--hours` + 1 kills the box if the laptop goes. `--resume` carries a run on after spot takes the box. `lib/` is sarm's (region, pricing, key pair, security group, launch loop, upload), renamed.
- `ecad-eval`'s `run.json` takes `ECAD_EVAL_COMMIT`, `ECAD_EVAL_DIRTY` and `ECAD_EVAL_MACHINE` (a tree with no `.git`; Graviton's `/proc/cpuinfo` has no model name), then `lscpu`.
- `make help` lists targets with digits in their names.
- Tried on EC2: 5 small boards on `c8g.4xlarge`, every copper hash the same as the laptop's; 30 small with `--repeat 2`, no differences; Ctrl-C mid-run (found the start's ssh never returning, and the watchdog's sleep left behind: fixed); 120 small × 4 routers on `c8g.24xlarge` at 96 jobs in 252 s. Nothing left running after. Details in `routing_evals_plan.md` under E1c. No saved field.

### 2026-12-20 — E1c test 2, and the box sized to the jobs

- E1c's test 2 on `c8g.24xlarge`: E1b's biggest boards (32, `--boards` matching parts of ids) at 600 steps, `--repeat 2`, 64 jobs, 256 lines. The box was terminated from outside at 214 lines; `make eval-ec2 ... RESUME=1` ran only the 42 left. No copper or status differs between passes, every copper hash matches the laptop's 117 pairs, and the kills per router are the same; a job's route time is 1.19x the M3 Pro's. About $3. Details in `routing_evals_plan.md` under E1c.
- `scripts/aws/eval_ec2.sh` picks the instance type when `--type` isn't given (`pick_type`): the smallest c8g with a vCPU per job at once (16 to 96 vCPUs), the jobs being `--jobs` capped at what's left to run. No saved field.

### 2026-12-20 — Eval runs in the repo, git-ignored

- `ecad-eval run` writes `evals/<name>/` at the repo's root (`main::evals_dir`; `ECAD_EVAL_DIR` moves it), not cargo's `target/eval/`, which `~/.cargo/config.toml`'s `target-dir` had put in `~/Code/.target_dir`. `/evals/` is in `.gitignore`: the pictures are the corpus boards' geometry, under their licences. `eval_ec2.sh` pulls into the same folder. Earlier runs moved there. No saved field.

### 2026-12-20 — E1c test 3 cut to `core`, 52 boards

- Plan only (`routing_evals_plan.md`, E1c test 3, E2, E3b): the first baseline run is `core`, not all 235 boards. `core` is 10 boards per stratum (easy / medium / hard × two / four layers; both of easy four-layer), the next by FNV-1a 64 of the id after the quarter E3b's held-out will take, so 52 boards, 21% of the connections, `quick` inside it and held-out never seen. About 5 hours and $5 at most on EC2, against most of a day and $17. `baseline.json` will be a `core` run; `train` runs confirm far-reaching changes. Test 3's session writes `crates/ecad-eval/core.txt` and first makes `--boards` take a whole id as that board only (three of `core`'s names match a second board). No code or saved field.

### 2026-12-20 — E1c test 3 on one box at 64 jobs; regions as two lanes

- Plan only (`routing_evals_plan.md`, E1c and E2): the `core` baseline runs on one Melbourne `c8g.24xlarge` with `--jobs 64` and `TYPE` given (`pick_type` would pick a 64-vCPU box for 64 jobs). No child passes 25 minutes, so it is four rounds, at most about 100 minutes, not the 5 hours first written. 64 and not 96 because the kill is wall time and big boards' children use more than a core. Sydney has its own 128-vCPU spot quota, so a comparison's two runs (before and after a change) go one per region at once, each whole; one run isn't split across boxes. No code or saved field.

### 2026-12-20 — `core` list; `--boards` takes a whole id as one board

- `crates/ecad-eval/core.txt`: the 52 ids of `core` (`routing_evals_plan.md`, E3b), one a line, made from the corpus manifest by the plan's rule (six strata, FNV-1a 64 order, skip the held-out quarter, take 10). `ecad-eval run --boards` now names a board alone when an entry is its whole id (`picked` in `main.rs`); other entries still match every id holding them. Before, three of `core`'s names (`fanpico`, `minuet`, `sizif128`) each took a second board; now `--boards $(paste -sd, crates/ecad-eval/core.txt)` gives exactly 52, which `eval_ec2.sh`'s `pick_type` count already assumed. Test `a_whole_id_in_boards_names_that_board_alone`. No saved field.

### 2026-12-20 — E1c test 3: the `core` run on EC2

- `make eval-ec2 NAME=core TYPE=c8g.24xlarge HOURS=3 ARGS='--boards <core.txt> --jobs 64 --pictures failed'` in Melbourne at b96e958: 52 boards × 4 routers at 5,000 steps, 208 lines. The eval took 26 minutes, the box 29, about $0.25 of spot; no interruption, nothing left running. Clean / breaking rules / open / killed: `route` 6 / 10 / 29 / 7 (4,147 connections routed, peak 336 MiB); `suggest-topo` 5 / 8 / 37 / 2 (5,225, 261 MiB); `suggest-maze` 7 / 9 / 34 / 2 (5,401, 261 MiB); `pathfinder` 6 / 26 / 18 / 2 (5,596, 852 MiB). On the 45 boards all four finished, `route` routes 86.5%, `pathfinder` 84.9%, `suggest-maze` 83.7%, `suggest-topo` 82.1%. 13 kills, all at the 1,500 s limit in routing: one medium board (`Mitayi-Pico-RP2040-r0.4`, 126 connections) and `sizif128` for every router, five hard boards for `route` alone; no easy board, and the hard ones are not all killed. Details and the odd medium board in `routing_evals_plan.md` under E1c. No code or saved field.

### 2026-12-20 — Routing runs work the board out once per route put

- A profile of `GuitarPedalSTM32` (samply, `ecad-eval one`) showed about 6% of `suggest-topo`'s time in the route search and half in `suggest::joined`, which filled the pours and built the whole `BoardCopper` (and its `Netlist`) afresh for every connection; `pour_link::through_pour` built the same copper again. `Pours` now keeps the board's copper beside its fills (`Pours::with_copper`), cleared with them by `Pours::put`, and the schematic's `Netlist` for the whole run, since routes put don't change it. `joined`, `pour_way` and `reroute::pour_pad` take the copper from it. `BoardCopper::with_netlist` and `pour::fill_board_with` take a netlist already made; `with_fills` and `fill_board` are unchanged for other callers. The copper laid is the same: old against new on six corpus boards × four routers gave the same `copper` hash and `open` in all 24; CPU 1,040 s → 854 s (1.22×, from 1.1× to 1.8× a run). What's left per route put is the refill and one copper build; the topological map's rebuild is next. No saved field. Existing tests (`pour_link`, `suggest_trial`, `negotiate`, `engine_choice`) cover it.

### 2026-12-20 — A refill fills only the pours a route comes near

- `pour::fill::fill_zone` took every other net's pad, track, via and teardrop on its layer from its area, so its boolean overlay grew with the whole board. It now keeps only the contours whose box meets the area's box (`bounds`, `meets`); the rest can't reach it. Its inputs (area, what it keeps clear of, spokes, anchors) are gathered first (`Inputs`) and filled by `fill_from`; `FillMemo` keeps each pour's last inputs and fill, and a pour whose inputs are the same as last time keeps its fill. `Pours` holds a `FillMemo` for the whole run and passes it to `fill_board_with` (now with a `memo` argument; `fill_board` and `fill_zones` pass none). Old against new on the same six boards × four routers: the same `copper` hash and `open` in all 24; CPU 989 s → 625 s against the code before the last entry (1.58×, from 1.2× to 2.8× a run). Where a ground pour covers the board most routes still refill it; the topological map's rebuild (a third of what's left on `GuitarPedalSTM32`) is next. No saved field. Existing pour tests (`pour::tests`, `pour::stitch`, `pour_link`, `keepouts`) cover the fills.

### 2026-12-20 — Maps made from the same copper share their free space

- Routing a connection made a `topo::Map` across (`engine::stage::Ready::new`) and, on a net with a pour, one at each end (`pour_link::End::reaches`); each built every layer's `FreeSpace` (the board less other nets' copper, an overlay and a constrained Delaunay triangulation) afresh. They are mostly the same: a route's own net is left out of each, so the two ends and the route across see the same obstacles. `FreeSpace::new` now gathers what it's made from (`SpaceKey`: the layer, the board's outline, the edge strips and obstacles) and takes the space from the router's `SpaceMemo`, the last eight worked out, when one was made from exactly the same; `FreeSpace::build` works out the rest. A `Router` holds the memo, shared by its clones (`Router::spaces`). Old against new on the same six boards × four routers: the same `copper` hash and `open` in all 24; CPU 986 s → 495 s against the code before these three entries (1.99×, from 1.5× to 3.9× a run). On `GuitarPedalSTM32` what's left is refilling (a third), the pour joins in `BoardCopper` (`touching`, `piece_contains`, a fifth) and maps (a fifth). No saved field. Existing tests (`topo::tests`, `band::tests`, `laid::tests`, `suggest_trial`, `engine_choice`) cover the maps.

### 2026-12-20 — Asking of a pour's piece looks only near the question

- `pour::piece_contains` copied the whole piece into new vectors before each even-odd test; it now tests the points as they are (`pour::ring_holds`, the same arithmetic as `outlines::shape_contains`). `BoardCopper::touching` asked every contour and every edge of a piece about each pad, track and via near it, and a ground pour's piece covers the board with a hole for every pad. It now files the piece once (`FiledPiece`): each contour's box, grown by `RING_SLACK` (1 nm, far more than the test's rounding, so a point outside is outside the contour), and its edges by the 1 mm squares they cover (`EDGE_CELL`); only contours whose box holds a point, and edges in the squares a piece of copper covers, are asked. The answers are the same. Old against new on the same six boards × four routers: the same `copper` hash and `open` in all 24; CPU 980 s → 452 s against the code before these four entries (2.17×). No saved field. Existing tests (`pour_link`, `pour::tests`, `checks::tests`, `kicad_board`) cover the pour joins.

### 2026-12-20 — PathFinder's searches run on every core, its ways unchanged

- `engine::negotiate::negotiate` searched each lane in turn. Round 1's searches are now all made at once (`in_parallel`, a thread per core taking the next search as it finishes one) and taken in turn: present and history are 0 then, so every step costs 1 whatever is marked and no search depends on another. A later round first searches each fighting lane at once with the others, on the crowd as the round found it less the lane's own net's marks (`Own`, which `Price` takes off; `lift` always takes them off for its search); then, in turn, keeps that search unless a way of another net moved earlier in the round has a mark in its window (`Area::meets`), and searches again if one did. So the ways are those of one search at a time. `Job::style_of` is now `Sync` (and the closures given to `route_with` and `route_along`), so a job can be shared by threads. On the six boards PathFinder alone, one run at a time: the same `copper` hash in all six; wall time 39.2 s → 32.3 s (1.21×), CPU 43.7 s → 61.9 s (searches made again are spent twice). The eval measures CPU and runs many boards at once, so there this costs more than it saves; it helps one routing run in the app. No saved field. `tests/negotiate.rs` passes as before.

### 2026-12-20 — E2: compare two eval runs, and `baseline.json`

- `ecad-eval compare <base> <new> [--router r] [--md file] [--fail-on-worse] [--anyway] [--corpus dir]` (`compare.rs`): each side is a run under `evals/`, a run folder, or a `baseline.json`. Per router, on the boards in both: a one-line verdict (better or worse by the first that differs of fewer breaking rules, more clean, open ratio, quality ratio), the totals base and new (clean, breaking rules, open, failed, routed, CPU median / p90 / total, peak MiB) for all boards and a row per corpus split and stackup (`splits.json`, `groups.json`, with `--corpus` or `ECAD_CORPUS`), the three ratios, then each board worse (red on a terminal) and better (green), with both lines' numbers and the picture, the count the same, and boards in one run only. A time ratio over 1.25 is said first. Different budgets or settings refuse unless `--anyway`; a different machine or job count leaves the times out. `--fail-on-worse` exits 1 when a board's verdict dropped.
- `score.rs`: `Verdict` (failed, breaks rules, open, clean), `quality` (length + `VIA_MM` per via, clean boards only), `Totals`, `Ratios` (geometric means of `(open+1)` ratios, quality ratios on boards clean in both, CPU ratios on boards of 1 s or more), `Change` (a board's reasons worse or better: verdict, open, a gate rule that rose, quality past 1.02, CPU over 1.5× and 2 s more) and `run_verdict`.
- `ecad-eval baseline <run> [--out file]` writes `crates/ecad-eval/baseline.json`: the run's header (the corpus path left out) and a line per board × router with the verdict and what compare needs, no geometry, sorted, one line each so it diffs per board. A seconds budget refuses.
- Checked on test 3's run: `compare core core` is all the same, with totals matching its table, and the corpus rows give 12 / 20 / 20 boards. Against test 2's 600-step run it refuses for the budgets and, with `--anyway`, lists `byrantech__laptop__keyboard` worse (open 31 → 35). Tests in `tests.rs`: `a_verdict_is_the_first_that_applies`, `ratios_are_geometric_means_with_one_added_to_open`, `a_run_against_itself_is_the_same`, `different_budgets_refuse_unless_asked`, `a_worse_board_is_listed_when_the_totals_are_better`, `a_baseline_reads_back_as_the_lines_compare_needs`. No saved field.

### 2026-12-20 — `baseline.json` from a `core` run after the speedups

- `make eval-ec2 NAME=core2` as test 3 (52 `core` boards × 4 routers, 5,000 steps, 64 jobs on a Melbourne `c8g.24xlarge`) at 8792d4e: 208 lines, 28 minutes of the box, about $0.25; terminated, spot request cancelled, its security group queued for the next sweep. Against test 3 (`compare core core2`): the same copper hash on all 195 lines finished in both, CPU time ratio 0.49 (`route`), 0.29 (`suggest-topo`), 0.41 (`suggest-maze`), 0.47 (`pathfinder`). Kills 13 → 5 (`sizif128` for every router, `ghoul` for `route`); `Mitayi-Pico-RP2040-r0.4` now finishes for all four. Clean / breaking rules / open / failed: `route` 6 / 11 / 33 / 2 (5,378 of 6,272 routed); `suggest-topo` 5 / 8 / 38 / 1 (5,296 of 6,643); `suggest-maze` 7 / 9 / 35 / 1 (5,484); `pathfinder` 6 / 27 / 18 / 1 (5,691). PathFinder's peak memory went from 852 to 4,066 MiB on `Z280-SBC`, and 2 to 5 times on its other big boards: its searches now run a thread per core, each with its own state.
- `run_verdict` now decides first on fewer boards failed: a board killed before that finishes breaking a rule was called worse ("1 more breaking rules"). Test `a_board_that_finishes_where_it_was_killed_is_better`. `ecad-eval baseline core2` wrote `crates/ecad-eval/baseline.json` (208 lines, no geometry, no machine paths); compared with `core2` it is all the same. No saved field.

### 2026-12-20 — PathFinder's threads are capped under the eval

- Since PathFinder's searches went on every core, the `core2` run (64 children at once on a 96-core c8g.24xlarge) showed its peak memory 2–5× what it was on big boards: `Z280-SBC` 852 → 4,066 MiB, `kit-dev-coldfire` 511 → 2,343, `zx-multisound` 669 → 2,189. Each child spawned 96 threads and each thread holds a search's state for its lane's window (about 65 MiB a thread on `Z280-SBC`, from 1, 3 and 12 threads on an M3 Pro); and a later round built every fighting lane's `Own` (its net's marks on its window, a byte per window state) before searching any, so all of them were held at once.
- `in_parallel` now runs on `engine::threads()`: `ECAD_THREADS` if set to a count, else a thread per core, so the app is unchanged. `ecad-eval run --threads N` sets it for each child, by default the cores over `--jobs` (at least 1: 1 on the EC2 box at 64 jobs), and `run.json` keeps it (`threads`; 0 in runs before, every core each). `compare` names each side's threads and leaves the times out when they differ. A round's `Own` is now made by the thread that searches its lane and dropped after (about 190 MiB less on `Z280-SBC` at 12 threads).
- Six corpus boards, PathFinder, 5,000 steps, 4 jobs × 3 threads on the M3 Pro, against `core2`: the same `copper` hash on all six; peak `Z280-SBC` 4,066 → 1,190 MiB, `kit-dev-coldfire` 2,343 → 910, `zx-multisound` 2,190 → 805, `laptop__keyboard` 1,947 → 481, `fanpico` 1,419 → 420, `ErgoSNM_right` 1,367 → 424. `Z280-SBC` alone at 1 thread: 939 MiB, the same copper. `core2`'s CPU and peak numbers (and `baseline.json`) are from every core each, so a `core` run at this commit would refresh them. No saved field in a drawing. Test: `different_thread_counts_leave_the_times_out`.

### 2026-12-20 — `baseline.json` again, with PathFinder on one thread a child

- `make eval-ec2 NAME=core3` as `core2` at 0c84482 (after the thread cap): `run.json` says 1 thread a child (96 cores, 64 jobs). 208 lines, 28 minutes of the box, about $0.25; terminated, its spot request cancelled. `compare core2 core3 --anyway` is all the same for every router: the same `copper` hash on all 203 lines finished in both, the same kills (`sizif128` for every router, `ghoul` for `route`). Peak memory: `pathfinder` 4,066 → 868 MiB, `route` 1,414 → 358 MiB (its Candidates run PathFinder too); the suggests unchanged at 260. CPU summed over finished lines about the same (`pathfinder` 2,350 → 2,270 s). `ecad-eval baseline core3` rewrote `crates/ecad-eval/baseline.json`. No code or saved field.

### 2026-12-20 — E3a: routing's prices and limits in one `Tuning`

- `ecad-core/src/tuning.rs`: `Tuning`, in groups `maze`, `negotiate`, `topo`, `rip_up`, `cost`, `best`, `push`, a field each for the 31 constants the plan names, plus `maze.margin` (was `MAZE_MARGIN`) and `best.mcts_reach` (Tree search's reach, which was `RIP_REACH`). The constants are gone; code reads `tuning::current()` (a process-wide `OnceLock`, the default unless `tuning::set` came first). The maze's search, the topological search, PathFinder's rounds and `Figures::cost` read it once per call. The `//!` lists the other constants in the routing folders and why each stayed one. `Tuning::from_json` reads a settings file naming only what it changes (unknown names refuse); `Tuning::changes` is what one changes from the default, as compact JSON. Never in a drawing.
- `ecad-eval one` and `run` take `--settings file.json`: `run` reads it first (a bad file stops the run), writes its changes as `run.json`'s `settings`, and gives the file to each child, which sets it before routing. `compare` refuses runs with different settings unless `--anyway`. `score::quality` takes the via's price from `tuning`.
- Checked on the laptop: 24 `core` boards × 4 routers, before (1c31214) and after, the same copper, every way's copper, open, gate, steps and vias on all 96 lines. With `{"topo": {"via_cost": 10.0}}`, `suggest-topo` on six of them: 3 worse, recorded and refused by `compare` as planned. Two `route` lines differ from `core3` (EC2) both before and after E3a, at any thread count: the laptop and Graviton break a tie between two ways differently (see the plan's E3a). Tests: `tuning::tests::the_default_is_the_old_constants` (field by field), `a_settings_file_changes_only_what_it_names`. No saved field.

### 2026-12-20 — E3b: the splits, committed before any tuning

- `crates/ecad-eval/src/split.rs`: `Splits` (`held-out`, `train`, `quick`, `core`, each sorted, and the corpus commit), `Splits::deal` (six strata of easy / medium / hard × two / four layers, each by FNV-1a 64 of the id: the first quarter to the nearest, a half down, is held-out, the rest train, the next 10 core and 5 quick), `strata` (from the corpus's `splits.json` and `groups.json`; a board in no stratum or two refuses) and `committed` (the file, carried in the binary).
- `ecad-eval split [--out file] [--check]` wrote `crates/ecad-eval/splits.json` from the corpus at 1e999b4: held-out 59, train 176, quick 27, core 52. `--check` deals again and fails on a difference. `run --split <name>` runs one split (`all`, every board), `--boards` picking within it. `core` is exactly `core.txt`'s 52, so `core.txt` is gone; `eval_ec2.sh` counts `--split`'s boards to size the box. Changing `splits.json` from now takes a progress-log entry saying why.
- Tests: `the_split_rule_takes_a_quarter_of_each_stratum_by_hash`, `the_committed_splits_nest_and_core_is_the_baselines_boards` (with `ECAD_CORPUS`, deals the corpus again). Checked: `split --check` passes, and `run --split quick` with `--boards` routed only the quick board named. No saved field.

### 2026-12-20 — E3c: `ecad-eval tune`

- `crates/ecad-eval/src/tune.rs`: `Knob` (`group.field=v1,v2,…`), `trials` (the default, then each value alone, or every mix with `--grid`; each checked by `Tuning::from_json` before anything runs), `Row` (a trial's totals and ratios against the default's run, one router, on the boards in both), `rank` (Scoring's order: fewer failed, fewer breaking rules, more clean, open ratio, quality ratio), `table`, `held_out_fails` (the plan's held-out test, with no more failed added), `looks` and `look_entry` for `crates/ecad-eval/tuning.md`.
- `ecad-eval tune --name <n> --router r --knob … [--grid] [--split quick|train|held-out] [--train <n>]` runs each trial as a resumed `run` under `evals/<n>/<label>` with its settings file, and writes the ranked table to `evals/<n>/tune.md`. On held-out it takes one value and appends a numbered look to `tuning.md`. `--knob` may be given more than once (`Flags` keeps repeated `--knob`s a line each).
- Checked on seven small `quick` boards with `suggest-topo` and `topo.via_cost=1.5,6.0`: three runs, the table, a rerun that resumes with nothing to run, and refusals for two values on held-out and for a misspelt field. Tests: `a_knob_takes_values_and_refuses_what_tuning_has_not`, `knobs_may_be_given_twice`, `a_tune_ranks_by_scorings_order_and_held_out_wants_no_worse`. No saved field.

### 2026-12-20 — E3c: the first search, PathFinder's present price, dropped

- `ecad-eval tune` on `pathfinder`, at 5aea9ca, on the laptop (M3 Pro, 6 jobs × 2 threads, 5,000 steps). `quick` (`e3c-negotiate-quick`, 27 boards): `negotiate.present_first` 0.25 / 1.0 / 2.0 and `present_growth` 1.25 / 2.0 / 3.0 one at a time; against the default's clean 3, breaking rules 15, open 9, every value moved one or two boards, every open ratio was 1.004–1.087, and the higher prices were 0.83–0.91 of the time. `train` (`e3c-negotiate-train`, 176): `present_first=0.25` clean 21 → 20, breaking rules 73 → 68, open 81 → 87, open ratio 0.975, time 1.067; `present_first=1.0` breaking rules 73 → 79. `held-out` (`e3c-negotiate-heldout`, 59, look 2 in `crates/ecad-eval/tuning.md`): 0.25 fails, clean 12 → 10, breaking rules 28 → 29, open ratio 1.060. Not kept; `Tuning::default()` unchanged, so no new baseline.
- `crates/ecad-eval/tuning.md` committed with its first two looks (look 1, `topo.via_cost=2.0` for `suggest-topo`, also failed and is marked not kept). Two of ten looks at held-out used. No code or saved field.

### 2026-12-20 — E3c: the via's price for the topological router, dropped

- `ecad-eval tune` on `suggest-topo` at 5aea9ca, on the laptop (6 jobs, 5,000 steps), alongside the PathFinder search, so the time ratios are rough. `quick` (`via-quick`): `topo.via_cost` 1.0 / 1.5 / 2.0 / 4.5 / 6.0 against 3.0; 1.5 best (breaking rules 5 → 3, open ratio 0.874, time 1.13), 6.0 worst. `train` (`via-train`, 176): 2.0 best (clean 20 → 23, breaking rules 26 → 24, open ratio 0.946, quality 1.007), 1.5 breaking rules 26 → 28. `held-out` (`via-held-out`, look 1): 2.0 fails, clean 9 → 8, breaking rules 10 → 12, one board failed. Route on `train` with 2.0 (`via-train-route`): clean 24 → 28, breaking rules 33 → 39. Not kept.
- Two boards panic in spade with `via_cost` 2.0 ("Failed to locate position. This is a bug in spade."): `transistorfet__computie__k30-SBC` (`suggest-topo`, held-out) and `flypie__Ace-2019__acez180` (Route, train). Fixed in the 2026-12-21 entry on spade's `locate`. No code or saved field.

### 2026-12-21 — Route's candidates: the lay button says how many, and Lay best so far

- The candidates card's lay button now says what it lays: "Lay all 12" when the way shown routed every connection, else "Lay 30 of 40 routed" (`candidates_card::lay_label`); it still lays every connection that way routed, as one undo, and leaves the rest to route. It was "Lay route 1", which read as one route.
- While Route is still trying ways, **Lay best so far** sits beside Stop once any way has routed something: it stops the run, keeps what was found, shows the best and lays it (`SheetView::lay_best_so_far`). Stop still puts them all away.
- Test: `the_lay_button_says_how_many_it_lays`. No saved field.

### 2026-12-21 — The topological map no longer panics in spade's `locate`

- E3c's tuning search with `topo.via_cost` 2.0 made two corpus boards panic with spade's "Failed to locate position. This is a bug in spade.": `transistorfet__computie__k30-SBC` with `suggest-topo` and `flypie__Ace-2019__acez180` with `route`. The panic came from `FreeSpace::faces_at`, called by `Map::find`, not from building the triangulation. The map was valid, with no NaN, no near-duplicate corners and every triangle's middle found. But spade 2.15's `locate` walks from the vertex it last found (rotate round a vertex, then jump to the one opposite), and in a constrained triangulation that walk can go round until its loop guard panics. On the captured free space (11,091 corners) it panicked from 2,790 of its vertices as start. Cut down, 21 corners in four contours still do it from 12 vertices. That's spade's bug, not bad geometry; via cost only changed which free space and start vertex came up.
- `topo/space.rs`: `faces_at` no longer calls spade's `locate`. `Seeds` files each inner triangle under a grid cell by its middle (about four to a cell, in one flat list shared by clones). `FreeSpace::locate` starts from a triangle in the point's cell (or the nearest ring of cells with one) and searches neighbouring triangles nearest the point first until one holds it, so it always ends. Spade's exact `side_query` decides inside, on a side, or on a corner, and the faces come back as before. A point off the grid has none.
- Both boards now finish (`ok`). `run --split quick --routers suggest-topo`, before (5aea9ca) against after, 5,000 steps on the M3 Pro: `compare` says the same on all 27 boards, the same `copper` hash on each. `sizif128` peaked at 868 MiB before and 2,419 after in those runs, but alone (every core) it peaks at 2,453 MiB before and 2,286 after, with the same copper, so its peak follows the run's threads, not this change. Test: `topo::space::tests::faces_at_finds_a_point_spades_walk_loops_on` (the 21 corners; it also checks spade's walk still loops, so it says when `locate` could come back). No saved field.

### 2026-12-21 — L1: how much a part store would save

- A probe (outside the repo) on copies of `36Keys.ecad` and two older drawings (`keyboard.ecad`, `Test.ecad`): the share of each body that is linked copies' `items`, and whether each linked copy rebuilds exactly from its library file (`link.apply` on the definition's unit, then `sync_labels`).
- **36Keys:** 166 parts; 144 are plain drawing (wires, labels), 18 are the key switches, and only 3 are linked to the library (two `XIAO-nRF54l15-SMD`, one battery). The switches are identical but **not linked** (none has a `link`), so a store keyed by library link doesn't touch them. The 3 linked copies are 16% of the body (23 KB of 145 KB), and none rebuilds exactly: the library files have moved on since they were placed, and their 70 differing items are 15 KB, so saving the difference would save little. Under the plan as written, 36Keys would save nothing today.
- **Best case**, if every linked copy and 17 of the 18 switches were saved by reference: the gzipped file goes from 18.8 KB to 15.7 KB (17% smaller), and the text form from 423 KB to 246 KB (42%). gzip already finds most of the repetition; the text form, which isn't compressed, is where saving parts once would show.
- **Older drawings** (`keyboard`, `Test`): linked copies are 81–85% of their bodies, but those files are 25 KB and 19 KB.
- Going by the numbers, the plan as written isn't worth doing; whether to revise it (store identical copies once whether or not they're linked, for the text form) or drop it is the user's call, noted in `part_store_plan.md`. No code change, no saved field.

### 2026-12-21 — Part store plan revised

- After L1, `part_store_plan.md` now also keeps the footprints the board uses in the drawing (L2, revision 22), so a drawing opens whole, board included, without the library. And it shares a shape between identical copies whether or not they're linked (L3, version 3), which is what reaches 36Keys' key switches. L4 marks footprints and copies that are behind the library and updates them. No code change.

### 2026-12-21 — L2: a drawing keeps the footprints its board uses

- `Drawing::footprints` (drawing revision 22): the drawing's own copy of each footprint its board uses, keyed by the name its placements and board parts give. `footprints.rs` gains `used_names`, `look_up` (the drawing's copy, else the library's), `for_board` (every used one, for the copper, checks and Gerbers), `kept` (what to save: one for each used name, from what has been loaded or else the drawing's copy, unused ones left out), `keeps` and `replace` (a footprint just saved to the library in place of the drawing's copy, under its own name or a KiCad-style `Library:Name`).
- The app: `cache_board_footprints`, `ensure_board_footprints` and the board's load in `render` go through `look_up`, so the drawing's copy wins everywhere `footprint_cache` is read. `keep_footprints` runs before Save and autosave, so a drawing saved before this gains its footprints the next time it's saved. Save Footprint, editing a footprint from the Library activity (the drawing edited from), Notch pads clear of holes and Import KiCad Footprint replace the drawing's copy; Import KiCad Board puts the board's footprints in the new drawing. `ecad-eval`'s `from_ecad` takes the drawing's own footprints over `Library/`'s.
- A footprint edited in the library no longer reaches other drawings by itself; L4 is to mark and update them.
- Fixture `drawing-v2-r22.json`; tests `a_drawing_keeps_its_footprints_at_revision_twenty_two` (`format.rs`) and `tests/drawing_footprints.rs`: every pad without a library, the drawing's copy over the library's, an older drawing keeping its footprints when saved, unused ones left out and the loaded one kept, and replacing under a KiCad-style name. The app's save and replace paths have no test of their own (GPUI); they call the tested `kept`, `keeps` and `replace`.

### 2026-12-21 — L3: each part's shape saved once (drawing version 3)

- `part_store.rs`: `reduce` (run by `document::write_drawing` and `write_drawing_text` on the saved body) finds components that look the same and saves their shape once in `shapes`; each copy keeps `shape` (`of`, `offset`, `rotation` in degrees, `mirrored`) and `changed` (`[index, primitive]` for its own items) in place of `items`. `expand` (run by `read_drawing` before the body is read) puts the items back. The model in memory doesn't change.
- Which copies share: each copy's `Placement` is its first pin's place, turned so it faces along +x (`facing`), then a quarter turn or none, flipped or not, whichever of the eight gives the `key` that sorts first. So copies turned to any angle (rotation in degrees, at the user's asking) or flipped share one shape, linked or not. The key leaves out field labels and pins' numbers, names, types and no-connect marks, so swapped and marked copies still match. Whole quarter turns move points exactly (`turn`); other turns use `rotate`. Shapes' points are on a 1e-10 mm grid and turns on 1e-12°, so saving again gives the same bytes.
- Lossless by check: every reduced copy is rebuilt as it's written and must come back within `CLOSE` (1e-9 mm and radians, `close`); one that doesn't, whose `changed` would be most of it, or whose shape only it would use, is saved whole. An angle that comes back a whole turn apart goes in `changed` rather than being rewritten. Parts in `grouped_from` and blocks' parts share too.
- The key's fields are sorted before it's written out: the workspace build turns on serde_json's `preserve_order`, where removing a field moves the last one into its place, so a pin with a no-connect mark keyed differently from one without (caught only by `make check`, not `cargo test -p ecad-core`).
- `DRAWING_VERSION` 3, revision 0; `migrate` 2 → 3 is a no-op; `newer_note` only counts revisions of the version this app writes.
- 36Keys (a copy): the text form from 422 KB to 294 KB; 18 parts from 2 shapes, with 69 items of their own (mostly labels); gzipped 19.6 KB, with the two footprints L2 added (21.6 KB after L2 alone). It comes back the same and its text is stable on re-saving.
- Fixture `drawing-v3.json` (three switches: as drawn, turned 30°, turned and flipped); tests `version_three_saves_each_shape_copies_share_once` (`format.rs`, and the newer-note test now checks a version 2 file isn't "newer") and `tests/part_store.rs`: copies at different places, turned by quarter turns and flipped, turned 30° and 47.5°, a copy's own edits kept, a copy edited past its shape and a lone part saved whole, groups' and blocks' parts, the same bytes on saving again, and a missing shape refused by the part's id.

### 2026-12-21 — L4: marking what's behind the library

- The Library activity marks a footprint whose library file differs from the open drawing's copy (`footprints::behind`, through `kept_copy`) with **Update** (`SheetView::update_footprint_from_library`: `footprints::replace`, one undo step, the footprint cache cleared) and **Keep** (`keep_footprint`, a `footprints_kept` set cleared when the library is read again). A library part some of whose linked copies its file would redraw differently has **Update copies** (`part_library::copies_behind`, which rebuilds each copy on its own with `refresh_copies` and compares the drawing with `part_store::close`, labels left out; the button runs `refresh_copies`).
- A note at the head of each list names what the drawing keeps that the library lacks: `footprints::only_in_drawing` (by the last `:` segment, ignoring case) and `part_library::links_missing`.
- New `sheet_view/library_behind.rs` (the checks, actions, note and `row_action` button); rows in `library.rs` and `library_rows.rs`. No saved field.
- Not in the design check, unlike the plan: it has no finding that isn't a problem.
- Tests: `tests/behind_library.rs` (a footprint behind and not, by case; footprints only in the drawing; copies behind before and after `refresh_copies`, a moved label not counting; missing library parts named once).

### 2026-12-21 — Part store plan finished

- L1–L4 are done, so `part_store_plan.md` is deleted: roadmap Stage 12 ticked, `CLAUDE.md`'s open plans and the two module docs that pointed at it updated. Its decisions live on in `file-formats.md` (version 3, `footprints`, `shapes`) and `library.md` (the drawing's footprints, the Library marks). No code change.

### 2026-12-21 — New app icon

- `Resources/eCad.icns` replaces the blue spheres with a schematic sheet and its board side by side: a resistor on the sheet, that resistor's footprint on the board, on a graphite tile.
- Drawn from `Resources/eCad-icon.svg` on Apple's 1024 grid (824 px body, a soft shadow from 128 px up). 16 and 32 px come from `eCad-icon-small.svg`: the same cards, upright, with fewer and heavier strokes, so they stay sharp in lists and the menu bar.
- The `.icns` holds a PNG for every slot (`icp4`–`ic14`, 16 px to 512 px @2x). The SVGs were turned into PNGs in a browser and packed with a short script, not `iconutil`; to redraw, export each size from the SVGs and run `iconutil -c icns` on an `.iconset`. No code change; `make app` copies it as before.

### 2026-12-21 — Pours card with icons

- The Pours card shows its settings by pictures instead of words: Show's four shades (solid, see-through, faint, hatched) as icons, so the strip no longer runs off the card; the net, priority, gap and spokes each behind a small icon with its name in a tooltip, priority, gap and spokes on one line; the layers with their colour dots; Islands as two icons beside the fill's area.
- Nine new icons, drawn in `render/icons_pour.rs` (`ShadeSolid`…`ShadeHatched`, `PourPriority`, `PourGap`, `PourSpokes`, `IslandsRemove`, `IslandsKeep`). `PourShade` gives its icon and tooltip; `Choice::into_content` lets a chooser wrap a choice (the layer swatches).

### 2026-12-21 — Candidates as a table; Lay beside Route again

- Route's ways are listed as a table instead of cards: way, Done, mm, Vias and a score bar (the best quality over the way's, so the best fills it), each cell shaded green, amber or red by where it falls between its column's best and worst. A heading sorts by its column, best first; ↑ ↓ step in the order shown. Done shades by connections left unrouted, red text for clashes. Names are shortened ("Topo · Short"), the full name and figures in tooltips. Five rows before Show all.
- While ways are listed, Route all's place holds **Lay all N**, **↻ Route again** and **×** (mid-run, **Lay best so far** and **Stop**), so laying sits beside routing.
- `sheet_view/candidates_card.rs`: `SortBy`, `ordered`, `shade`, `short_name`, `candidate_table`, `SheetView::candidate_buttons` (used by `connections_card`); `palette::ERROR_BG`. No saved field.
- Tests: `table_tests` (cells shade by their column's range; short names).

### 2026-12-21 — Route button with states; resume a stopped run

- The Route button goes through four states in one place: Idle (▶ Route all), Running (fills as the run goes, ■ stops it and keeps the ways found), Stopped (▶ Resume carries on, ×), Done (Lay, ×). Lay best so far and Route again are gone; the toolbar no longer shows Route's run (other routing jobs still show there). The ways come into the table as they're found.
- Core: `suggest::candidates_every_from` carries a run on from a `Resume` (the ways found and the stages finished), skipping the finished stages: each engine with each order (with its rip-up twin), then Bus, PathFinder, Tree search. A stage cut short runs again from its start. `candidates_every` is it from the start.
- App: `candidates_card::route_button`, `SheetView::run_candidates` / `resume_candidates`, `Candidates` keeps what it routes, the engines and push, and how far it reached; `routing_job::run_routing_at` starts progress partway and can leave the toolbar to the card (`card_job_progress`). New icons `Icon::Play`, `Icon::Stop`. No saved field.
- Tests: `tests/candidates.rs` `a_run_stopped_and_carried_on_finds_what_one_let_run_does`.

### 2026-12-21 — Route button counts in percent

- The Route button said how many ways were done ("Routing 7 / 18"), which sat at 0 while the first way ran. It now says how far the run has got as a percentage of connections routed ("Routing 38%", "Resume 38%"), which moves with every connection, held below 100 until the run ends. `candidates_card::percent`. No saved field.
- Tests: `table_tests::the_route_button_counts_every_connection`.

### 2026-12-21 — Open files sent by Finder and `open -a`

- macOS sends a file opened from Finder or `open -a` as an open-URL event, not a command-line argument, so eCad ignored it and reopened the head of the recent list. `main` now queues those URLs (`Application::on_open_urls`, an `async_channel`): at launch the first one is the drawing `load_initial` opens; later ones (and any others at launch) each open in a new window (`open_file_window`). `open_files::paths` turns `file://` URLs into paths, decoding `%20` and the like. Part of UI plan step 4's Finder `open_urls`. No saved field.
- Tests: `open_files::tests` (`file_urls_become_decoded_paths`, `other_urls_and_stray_percents_are_handled`). Checked in the built app: `open -a` at launch and while running each opened the file asked for.

### 2026-12-21 — Pin swaps on routed pins

- Swaps were only suggested for pads with nothing on them. Now a routed pin can swap: `swap_rip::held` finds each run of tracks and vias from a moved pad (through copper only, `BoardCopper::touch`) that reaches a pad staying put, which would join two nets once the pad moved; those go with the swap (`Suggestion::rip_tracks` / `rip_vias`, `swaps::take`). Copper reaching only pads that move together (a stub, a twin's vias) stays. A routed swap is scored with its pins detached (`swap_rip::detach`), before and after (`Score::better_than`); islands over 600 pieces (ground) are skipped. Suggestions sort by crossings undone, then copper deleted, then length. The Swaps row says "deletes 2 tracks · 1 via" and has a Route button that swaps, deletes and routes the two nets again. 36Keys: 8 suggestions in 21 ms (debug), 6 on routed pins; taking one leaves no shorts. No saved field.
- Tests: `tests/swaps.rs` `a_routed_pin_swaps_and_its_tracks_go_with_it`, `a_stub_reaching_no_other_pad_moves_with_its_pad` (was `a_pad_with_a_track_on_it_stays_put`); `swap_rip::tests`.

### 2026-12-21 — A via in pads overlapping on opposite faces

- Two pads of one net at one spot on opposite faces (footprints on both sides) were never routed: `suggest::end_pads` picked the same pad for both ends of the connection, so `suggest::joined` called it made and the Route buttons skipped it, and a route asked for came back empty. `end_pads` now prefers a pair of pads not joined yet before any same-net pair.
- Pads that overlap on opposite faces, at one spot or offset, are now joined by one via lying all inside both pads' copper, with no track: `suggest::overlap` (`overlap_via` finds the spot nearest halfway between the pads' middles where `topo::via_fits`; `holds_disc` tests a via against a pad's rectangle, rounding and notches; `overlap_laying`). `route_along` tries it before any engine, so every way of routing gets it. Like a via in a pad down to a pour, the laying has no record to re-flow. Too little overlap, or nowhere it fits: routed as before. No saved field.
- Tests: `tests/stacked_pads.rs` (same spot, routed elsewhere, offset, a keep-out moving the via, too little overlap, no room), each engine; `suggest::overlap::tests`. 36Keys has no such connection.

### 2026-12-21 — Topological tries vias at the route's ends

- The topological search only tried a via in the middle of each free-space face, and on open board a face is big, so a route between pads on opposite faces ran out to a far-off via and back (24.4 mm for pads 10 mm apart; Maze laid 10 mm). `topo::Map::find` now also tries a via at the start or the end, in the faces that hold them: a via at an end pad goes in its middle anyway (`laid::vias_to_pads`). No saved field.
- Tests: `tests/stacked_pads.rs` `pads_apart_on_opposite_faces_take_the_short_way_down` (each engine). Quick split measured against the commit before (`evals/topo-ends-before`, `evals/topo-ends-after`).

### 2026-12-21 — Finished plans deleted; the server plan

- Deleted `schematic_plan.md`, `ui_plan.md`, `routing_algorithms_plan.md` and `routing_evals_plan.md` (all in git history before this commit). Their few open items are in the roadmap's new Later list: interface pairing and length rules on the board, the AI datasheet helper, design review mode, a SPICE run, the UI plan's Later list and its five hand checks.
- `docs/evals.md` keeps what the eval plan said that's still in use: the KiCad import's conventions, running, judging, scoring, compare and the baseline, how a routing change is measured, the splits and tuning rules, EC2 runs, and what's left for later. Module docs, `Makefile`, `eval_ec2.sh` and `tuning.md` point there now; earlier log entries still name the deleted plans.
- Roadmap: E1–E3 ticked (built and in use), Stage 13 the server (A1–A7) in the new `docs/server_plan.md`: one API over `ecad-core` (`ecad-api`), reached over MCP, HTTP with a generated OpenAPI spec, and the command line (`ecad-server`); read-only first, then routing jobs, then edits.
- No code changed beyond `//!` docs.

### 2026-12-21 — Server plan A1: design

- `server_plan.md`'s A1 filled in from reading `sheet_view/`: each command's core calls and what the app does around them (footprint look-ups, `auto_place::synced` every frame, fills, `derived.rs`'s copper and connections, reflowing after moves, undo), the `SheetView` methods A6 needs with a verdict each (moved as is, split, or left out of v1), how a job stops and reports (`candidates_every_from`'s callbacks on a `std::thread`), and the crates.
- Changed from the outline: no `dfm` command (its problems are in `check`); `gerber`, `drill` and `pick_place` are one `manufacturing` export; `job.wait` added for MCP progress; `import_kicad_board` doesn't write the library; `apply_fix` runs Annotate and refuses Route; MCP is plain JSON-RPC on `std`, not `rmcp`; reply types are `ecad-api`'s own, so core takes no schemars; `UNDO_LIMIT` moves to core in A2.
- Crates counted against the lock: schemars adds nothing (GPUI has it); axum and tokio add 15 crates plus tokio; rmcp would add 12 and tokio.
- No code changed.

### 2026-12-22 — Server plan: glue moved, not copied

- A1 gains "Glue moved into core": what the app does around its core calls moves into core in the step that first needs it, and the app calls it there, so `ecad-api` copies none of it. A2: `History` and `UNDO_LIMIT` (new `history.rs`), `Derived::work_out` (new `derived.rs`), `footprints::cache`, `refresh` and `keep`, `cost::plated_drills`, `Svg::drawing_page`. A5: `suggest/job.rs`'s `Job` (engine order, `done` and `stop`, resume) and `suggest::lay`.
- A2 and A5 now touch the app a little; their tests add core tests for each moved piece and a run of the app.
- No code changed.

### 2026-12-22 — A2: `ecad-api`, eCad's commands with no window

- New `crates/ecad-api`: `Api::call(Command) -> Result<Reply, ApiError>`, with sessions (`session.rs`), paths kept under the given folders (`paths.rs`), and 17 commands: `open`, `new`, `save`, `save_as`, `close`, `sessions`, `import_kicad_board`, `info`, `parts`, `nets`, `net`, `connections`, `text_form`, `diff`, `check`, `costs`, `export`. The list in `command.rs` makes the enum, the replies and the spec. The reading commands take a session, or a path opened for that call only.
- New `crates/ecad-server`, with `spec` only: it writes `docs/api/openapi.json`, and a test fails when that is stale.
- Moved from the app into core, and called there by both: `history::History` and `UNDO_LIMIT`, `derived::Derived::work_out`, `footprints::Cache` with `refresh`, `found` and `keep`, `cost::plated_drills`, `Svg::drawing_page`, `kicad::import_board_file`. The app behaves as before: its tests pass, and undo, redo, History's branches, the cost card, teardrops and SVG export were looked at running, on a copy of 36Keys.
- No outside crates added to the lock. No saved field.
- Tests: `ecad-api/tests/api.rs` (a board imported, saved and read, its Design Check and Gerbers against core's own, the refusals, the spec), `ecad-core/tests/moved_glue.rs`, and `history.rs`'s own.

### 2026-12-22 — A3: MCP over stdio

- `ecad-server mcp [--root DIR]... [--library DIR]`: plain JSON-RPC over stdio, a message a line, no rmcp or tokio. `initialize`, `ping`, `tools/list` and `tools/call` are answered; notifications never are. One tool per command: its description from the doc comment (`CommandInfo::description`, which `spec.rs` uses too), its input schema from the arguments' type, made to stand alone (the argument struct is the top level, its `$defs` come with it).
- Revision: `initialize` answers with the client's 2025-11-25, 2025-06-18, 2025-03-26 or 2024-11-05, else 2025-11-25. The newest revision, 2026-07-28, is stateless (`server/discover`, no `initialize`) and isn't served.
- A bad argument or a failed command is a tool result with `isError: true` and the `ApiError` as JSON; an unknown tool or a missing `name` is a JSON-RPC error. Parse errors, invalid requests and unknown methods get the JSON-RPC codes.
- `export` without `to` sends up to 32 KiB inline; more is written to `ecad-exports/` under the first root and the paths returned. `Writer` (a cloneable line writer with `notify`) is ready for A5's progress notifications.
- `options.rs` takes `--root` and `--library` off the arguments for A4's `http` and `call` to share.
- Tests: `ecad-server/tests/mcp.rs` runs the built binary on pipes (handshake and versions, tool list, `open` and `nets` on a fixture, bad arguments, outside root, protocol edges); unit tests for the line parser, options, tool schemas (every `$ref` resolves inside its own schema) and the large export.
- No saved field. The OpenAPI spec is unchanged.

### 2026-12-22 — A4: HTTP and `call`

- `ecad-server http [--addr 127.0.0.1:7878] [--token t] [--root DIR]... [--library DIR]`: `POST /v1/<command>` with the command's JSON and `GET /openapi.json`, on axum 0.8 and tokio (the fewest features). A non-loopback address without `--token` is refused at startup. With a token, every path needs `Authorization: Bearer`, checked in constant time; `/openapi.json` is no exception.
- A page the user visits can't drive a local server: no CORS headers, POSTs must be `application/json`, a body over 1 MiB is refused, and on loopback with no token a `Host` that isn't local is refused (DNS rebinding).
- Errors are always an `ApiError` body, with the status `ErrorCode::http_status` gives (400, 403, 404, 409, 500; also 401, 405, 413, 415). New code `unauthorized`, for the token and the host. The spec lists the statuses and an optional bearer scheme, and `GET /openapi.json`, and was regenerated.
- One handler takes every request, so unknown commands, bad JSON and wrong methods get `ApiError` bodies. `Api` is behind an async mutex and each command runs on `spawn_blocking`, so a slow command doesn't stop sockets being served; A5's `job.wait` will be answered before the lock. A panic in a command is a `failed` reply. `run.rs` runs a command by name for MCP, HTTP and `call`.
- `ecad-server call <command> [json] [--root] [--library]`: one command on a fresh `Api`, the reply on stdout. Exit 1 on an `ApiError` (JSON on stderr) and when `check` finds errors (warnings alone are 0); 2 for a usage mistake.
- New crates in the lock: axum 0.8.9, axum-core, hyper 1.13, hyper-util, tower, tower-layer, tower-service, http-body-util, httparse, httpdate, matchit, mime, sync_wrapper, tokio-macros. tokio was in the lock; it now builds here. The MCP path is unchanged (no tokio).
- Tests: `ecad-server/tests/http.rs` runs the binary on a random port over a `TcpStream` (A3's calls, statuses and error bodies, the token, foreign Host, content type, no CORS headers, body limit, parallel calls, non-local bind); `tests/call.rs` (exit codes); unit tests for the guards, options and `run.rs`. A flaky shared folder in A3's `mcp/call.rs` tests is fixed.
- No saved field.

### 2026-12-22 — A5: routing jobs

- The route job moved from the app into core: `suggest/job.rs`. `Job` holds what was asked (drawing, footprints, connections, engines, push), its state (running, stopped, done, failed), how far it's got and the ways found; `start` begins it or carries it on and gives a `Run` for the caller's thread; `stop`, `status`, `found` and `wait` work from anywhere. `engine_order` and `percent` moved with it. The app's Route card and the server's `route` both run on it.
- Everything a job shares is behind one lock, and each run has a number. This mends a race in the app: after a quick Stop then Resume, the old thread, still scoring a way, could hand it over to the new run. Ways put away now always stop their run; a resumed run keeps the footprints it began with.
- `suggest::lay` puts every route found on the board. The app's Lay and Accept all, and a candidate's scoring, use it.
- `candidates.rs` `keep`: a way of a name already there is dropped. Ways that lay nothing have no copper to compare, so one from a stage cut short was listed twice after carrying on. A run not stopped finds what it did before.
- `ecad-api`: ten commands (27 in all): `route`, `job_status`, `job_wait`, `job_stop`, `job_resume`, `candidates`, `lay`, `undo`, `redo`, `history`. One job a session; while it runs the drawing can be read, checked, exported and saved, and changing it is a `conflict`. `Session::change` is one undo step with the board brought in step, for A6's edits too; the revision goes up with every change, undo and redo included. The spec was regenerated.
- `ecad-server`: `job_wait` leaves the server answering. Over HTTP it waits without the `Api`, and a client that hangs up frees its thread; over MCP it has its own thread (`mcp/waits.rs`), sends `notifications/progress` when the call has a token, and ends with no reply on `notifications/cancelled`. `call` refuses the commands that need a session.
- Tests: `suggest/job/tests.rs` (stopped at every step and carried on is the same copper as one run, also where nothing can be routed; overtaken, dropped and panicking runs), `candidates_card/tests.rs` (the Route card on GPUI's test platform), `ecad-api` `routing/tests.rs` (a job held running) and `tests/routing.rs` (end to end against core), and routing in `ecad-server`'s `tests/mcp.rs`, `http.rs` and `call.rs`. New fixtures `crossed.kicad_pcb` and `ladder.kicad_pcb`. The built server was tried over MCP and with curl; the app wasn't looked at running.
- No saved field.

### 2026-12-22 — A6: edits

- Moved from the app into core, and called there by both: moving, turning, flipping and deleting by id (`placement_edit.rs`), a part's fields on every unit (`part_edit.rs`, with `InspectorField`), a net class's values (`net_props.rs`, with `ClassPick`), and the pieces the Route tool finishes a track with (`draw_track.rs`). The app behaves as before: 18 tests of its edits (`sheet_view/edit_tests.rs`) were written against the old code first and pass unchanged.
- New in core: `laid::settle` lays the routes of moved parts again and says which it left and why (changed by hand, no way); `draw_track` draws a track whole, or refuses it; `trim::remove_net_copper` takes some nets' tracks and vias. `Fnv` moved to `fnv.rs`; saved fingerprints are the same, and a test pins one.
- `Issue::fix_key` and `Suggestion::key` name a fix and a swap with a hash of what they would do, so an old one never does something else.
- `ecad-api`: 13 commands (40 in all). The edits: `move_part`, `rotate_part`, `flip_part`, `set_field`, `set_net_property`, `delete`, `add_track`, `remove_copper`, `swap_pins`, `annotate`, `apply_fix`. To read what they take: `copper` and `swaps`; `check` gives each fix's `fix_key`, and `net` the net's priority, pair and lengths. Each edit is one undo step, all or nothing; one that changes nothing is no step and leaves the revision. The reply says which routes followed, which were left, and which nets opened.
- Mended in `parts`: a placement's rotation is in degrees, not radians, and every unit of a part shows its placement.
- `ecad-server`: the MCP instructions tell of the edits, `copper` and `swaps` are marked read-only, and `call` refuses the edits, which need a session. The spec was regenerated.
- Tests: `ecad-core/tests/settle.rs` and `draw_track.rs`, unit tests in the new modules, `ecad-api/tests/editing.rs` and `editing_schematic.rs` (each edit against core, undone to the same text; no-ops, refusals, stale keys), and an edit over MCP and HTTP in `ecad-server`'s tests. The built server was tried over MCP on a copy of 36Keys: every edit made and undone, then two kept, saved and read back. The app wasn't looked at running.
- No saved field.

### 2026-12-22 — A7: docs

- `docs/server.md` (new): what the server is, how to build it, the three ways in with the `call` exit codes and HTTP statuses, the options and safety rules, sessions and revisions, all 40 commands in one table, a routing and an editing walk-through, exports, adding it to Claude Code, and a CI example.
- `docs/using.md`: a short section pointing to `server.md`.
- `CLAUDE.md`: the `ecad-api` entry points to `server.md`. `roadmap.md`: Stage 13 ticked.
- The walk-throughs and examples were run on a release build over `mcp` and `http`, on copies of core's fixtures (`crossed.kicad_pcb`, `drawing-v1.json`, `drawing-v3.json`). Not run: a `token` over a non-loopback address, the HTTP 500 status, `claude mcp add`, and the edits not in the walk-throughs.
- No code changed. No saved field.

### 2026-12-22 — Nothing saved over unseen

- The app and the server could have one file open, and the last to save won. Now each keeps a mark of the file as it last read or wrote it (`file_mark.rs`: `FileMark`, `changed`; `document::save_drawing_as` gives the new one) and looks before it writes.
- `ecad-api`: `save` is a `conflict` when the file was changed outside the session, and `save_as` when there's another file there, unless `overwrite`. A file in which only the view differs (`Session::check_file`) isn't a conflict, since the app saves the view when it's only looked around in; the app's view is kept.
- App: `sheet_view/file_watch.rs`. The file is looked at every 2 seconds and before each save. Changed outside, autosave waits and a bar asks: Reload (one undo step, so undo goes back) or Keep Mine. Saving a library part mid-edit doesn't write over it either.
- Tests no longer write the user's `recent.txt`.
- The look and the write aren't one step, so two saves within the same moment can still meet.
- Tests: `file_mark.rs`, `sheet_view/file_watch/tests.rs`, `ecad-api/tests/file_changes.rs`.
- No saved field.

### 2026-12-22 — Large replies over MCP

- `text_form` of 36Keys was a 490 KB reply, far more than an agent can take in, and only `export` had a limit. Now any reply over 32 KiB is written under `ecad-exports/` in the first root (`mcp/large.rs`), and what's sent is its small fields, what was left out and the path. For 36Keys' `text_form` that's 246 bytes; its other reading commands fit as they were.
- `read_written`, a tool of MCP's own, gives such a file 24 KiB at a time, for clients that can't open files. It reads only in that folder.
- The folder isn't written to if it's a link to somewhere else. If a reply can't be written, the call still succeeds, since the edit was made.
- HTTP and `call` are as they were.
- Tests: `mcp/large.rs`, `ecad-server/tests/mcp.rs`.
- No saved field.

### 2026-12-22 — Improve: swaps and reroutes judged by routing (core)

- `suggest::improve` tries moves on a copy of the board over and over, routing again what each took up, and keeps those that make the whole board score better: a swap `swaps::suggest` lists (asked of the board bare of the router's copper, and as it is), two of the best together, or a route much longer than straight laid before the routes across its line. With no move that helps it steps to the best try up to 3% worse, at most 4 times in a row. `Improve { budget, finish }`: about the most connections routed, and whether to end by routing everything afresh with `candidates_every`. Nothing is random; stopped, it gives the best so far.
- `BoardScore` scores whole boards. A way's score divides by the straight length of its own connections, which a swap changes, so a good swap could score worse. Here every board of a run is divided by one length, the given board's ratsnest with no tracks. The worst detour and the room to spare are left out, and an open connection is charged its straight length.
- Only routes the router laid and nobody changed are taken up, and not those of nets with a pair or a length to keep. A swap that needs a hand-drawn track gone isn't tried.
- `swaps::moving` gives what a swap moves and rips, whether or not it helps. A via joining a twin's pad to the pad under it has no route record; it stays and goes along with the swap (taken for hand-drawn copper, it had stopped every swap on routed twins).
- Its limits are `tuning::Improve`.
- On copies of 36Keys, scores within one board only: as saved (4 open), Route's ways give 1.092 and Improve 1.090. With no tracks, 1.094 and 1.092. With the twins' pins scrambled and no tracks, 1.099 and 1.056 (1393.6 mm and 72 vias to 1336.3 mm and 70), in about 1,500 routings and 65 s. Design Check found nothing new on the first and last; the second got one acid trap, as Route alone does there; the score doesn't look for them.
- Not in the app, the server or the eval yet. No saved field.
- Tests: four in `tests/swaps.rs` (`improve_…`): ends swapped and routed the same twice, a hand-drawn track left, stopped at every step, routed twins swapped.

### 2026-12-22 — Improve in the eval

- `ecad-eval`'s fifth router, `improve`: `suggest::improve` with every engine and no `finish`, held to `--steps` and to the steps Route takes to finish that board (`routers::route_steps`), since Route ends well under the cap on most boards. A line's `swaps` says how many swaps it made.
- `judge::judge_drawing` judges a board as a router left it, for pins swapped: only its new copper is measured, and its straight length is its own ratsnest's. `compare --router improve --base-router route` sets one router against another.
- Improve's fills are kept between tries (`FillMemo`), so a pour nothing came near isn't filled again.
- `quick` and a copy of 36Keys (28 boards, 5,000 steps, 6 jobs of 1 thread, Apple M3 Pro), `route` → `improve`: clean 4 → 12, breaking rules 4 → 2, open 19 → 12, failed 1 → 2; open ratio 0.561 (26 boards), quality ratio 0.982 (4), time ratio 2.92 (24). By the eval's order that's **worse**, for the one more failed. 36Keys: 1346.3 mm and 58 vias → 1339.3 mm and 65, 2 swaps, 6 times the CPU.
- The time ratio is over the 1.25 limit though the steps are the same: some of Route's steps route nothing, and Improve fills, checks and scores the board at every try. So this doesn't show yet how much of the gain is the loop's and how much is time.
- The boards it lost: `Mitayi-Pico-RP2040` was killed at the time limit while routing (Route took 605 s of CPU). `Pi5_M2_Hat` got a track off the board, which `BoardScore` doesn't look for. `Z280-SBC` left 176 open against 80: both engines' first passes have clashes, clashes come before open in the score, so both lost to the empty board and it built up from nothing. `soleil` (24 → 29) and `tGB-prog` (20 → 24) have no clashes; Route's other ways make more of their connections than Improve's two first passes and its moves do.
- Not run on `core`, and `baseline.json` is unchanged: it has no `improve` lines, so `compare` against it lists that router as in the new run only.
- Tests, in `ecad-eval`'s `tests.rs`: every router test takes `improve` too; its steps against Route's; a board judged the same as the suggestions laid on it; a router compared with another. No saved field.

### 2026-12-22 — Improve: clashes, the board's edge and time per try

- A board all but routed no longer loses to an empty one for a clash. After every routing, the routes that break a rule the given board didn't are taken up again (of each clash's routes, the last laid), and the board is judged without them. What's open is then routed from the best of the first passes too, by each engine.
- `BoardScore::broken` (was `clashes`) counts what a fab would fail that a route can break: too close, too narrow, off the board or near its edge, in a keep-out. Before it counted only the first.
- Less work per try: the copper worked out to score a board is kept for finding its moves, and a connection left open is tried again only when something taken up was near its line. In every router, `Pours` works the fills out only for nets that have a pour (`Pours::reach`), and rip-up keeps its nets and fills between tries.
- `improve-fixed`, run as `improve-quick` was (28 boards, 5,000 steps, 6 jobs of 1 thread). `route` lays the same copper on the 27 boards it finishes, time ratio 0.69. `improve` against itself before: **better**, breaking rules 2 → 0, clean 12 → 13, open ratio 0.945, time ratio 0.69.
- `route` → `improve` now: clean 4 → 13, breaking rules 4 → 0, failed 1 → 2, open ratio 0.506 (26 boards), quality ratio 0.988 (4), time ratio 3.17 (24). Still **worse** by the eval's order, for the one more failed, and still over the 1.25 limit: Route got faster by as much as Improve did. In samples of three boards 81–88% of Improve's time is now under its routing calls, so more would have to come from the search or from fewer tries.
- The one more failed is `Z280-SBC`, killed at the 1,500 s limit. Given the time (2,621 s of CPU) it leaves 33 open and breaks no rules, where Route leaves 80 and breaks 13. `soleil` (24 → 26) and `tGB-prog` (20 → 21) still leave more open than Route.
- Not run on `core`; `baseline.json` is unchanged. No saved field.
- Tests, in `improve/tests.rs`: of two routes that clash the last is taken up, and the board scores better without it; a track off the board or near its edge counts as broken.

### 2026-12-22 — Improve in the app and the server

- App: **Improve** beside Route in the Connections card, and in ⌘K (`sheet_view/improve_card.rs`). It works on the whole board, on a copy. The card shows the board now beside the best so far, and its swaps; Stop, Resume, **Keep** (one undo) and × stand where Route's buttons do. Track, vias and score are shaded better or worse only when as much is routed on both. There are no ghosts of the new routes: you see them once you keep it, and can undo.
- Core: `suggest/job.rs` is now generic over its `Work`, so Improve (`suggest/job/improve.rs`) has the route job's lock, run numbers, stop and resume. `Improve::from` carries on from an earlier best board. `improve_steps` is what it gets unless told: Route's steps for the whole board, as in the eval.
- An autosave puts the view and footprints into the drawing, which made it a new `Arc`; by the check Route's ways use, that would have dropped a run that takes minutes. Improve compares what the drawing holds (`Asked::still`).
- `ecad-api`: `improve` (41 commands). `job_status`, `job_wait`, `job_stop` and `job_resume` work on it, and `lay` puts its board on. A job's status has two new fields, `kind` and `improved`. `candidates` refuses an Improve job. The spec was regenerated.
- Looked at running on a copy of 36Keys: started, stopped, resumed, kept (4 to route → 0) and undone. The built server did the same over MCP.
- Not run through the eval: the search itself is unchanged.
- No saved field.
- Tests: `suggest/job/improve/tests.rs` (as a direct call; stopped at every step; what still fits), `improve_card/tests.rs` on GPUI's test platform, `ecad-api`'s `routing/tests.rs` and `tests/routing.rs`.

### 2026-12-22 — Re-route keeps the cheaper way

- Re-route laid a run between two pads again even when the new way was longer; only stubs into a pour were compared. Now `suggest::reroute_using` keeps the old copper unless the new way costs less: length, vias at `topo.via_cost`, bends at `cost.bend_mm` and `cost.sharp_mm`. A via another route shares isn't counted.
- Old copper that breaks a rule laying it again could put right (`reroute::faulty`, from Design Check) is replaced whatever it costs. It's judged on the board as it is by then, so copper isn't put back across a route just laid. Fix faulty (`reroute_each`) still always lays its routes again.
- App: with several routes the note says how many were laid again; tracks kept stay selected.
- Not run through the eval: no router there uses Re-route.
- No saved field.
- Tests: `tests/pour_link.rs` (`a_run_…`): the cheapest way kept, a detour laid shorter, a run through other copper laid again though longer.

### 2026-12-22 — Routing cases with known answers (E4)

- `ecad-eval cases`: small boards whose answer is known (fewest left open, fewest vias, and copper that shows it), routed by every router in one process and graded per family, with no corpus. `cases::Case` is a case, `Case::witness` checks its copper with the eval's own judge, `cases::grade::Grade` grades a line. It writes a run folder, so `compare` works on two.
- 26 drawn cases in five families (`crates/ecad-eval/cases/*.txt`: gap, order, crossing, edge, impossible), and planted boards (`cases::planted`): copper grown at random round what's laid, its ends the pads, at 5, 10, 20 and 40 nets, on two layers, one, and one packed tighter.
- First run (seeds 1–3, 5,000 steps): the same copper twice on all 310 results. Right on drawn cases: Route and Improve 21 of 26, topological alone 18, Maze 13, PathFinder 13. On packed one-layer boards of 40 nets, connections routed: Route 99%, Improve 99%, PathFinder 98%, Maze 75%, topological 74%.
- Found, not fixed: on a board that isn't a rectangle every router cuts across a notch, slit or inner corner, off the board. The search maps know the edge, but the check used to straighten a track (`Router::in_the_way`) looks only at copper. And no router takes a legal way at 45° between two corners 0.707 mm apart: the topological map grows pads with square corners (`grown_rectangle`).
- Tried and dropped: planted boards with whole nets placed at random (every router routed nearly all), and roomy two-layer ones (likewise).
- `cases/known.txt` lists the failures known on drawn cases; `make check` fails on a new or worse one.
- No router changed, so not run through the corpus. No saved field.
- Tests: `ecad-eval`'s `cases/tests.rs`: every witness holds, no drawn case worse than known, a seed makes the same board, what the reader refuses, the grades.

### 2026-12-22 — Routes keep to a board that isn't a rectangle

- A route's track was straightened across a notch, slit or inner corner, off the board: the search kept to the board, but the shaping after it looked only at copper. `Router` now carries the board's outline, and `Router::clear_of_edge` holds each straightened piece to the fab's edge gap: in `band::tighten`, the 45° redraw (`band/diagonal.rs`) and a re-flow, which finds the way afresh when its old way round would now leave the board.
- A piece from a pad nearer the edge than that gap may be as near as the pad is, and no nearer.
- `ecad-eval cases`, `edge`: Route, Improve and topological alone 1 → 5 of 5, Maze and PathFinder 0 → 3; the two they miss are openings as narrow as the `gap` ones they miss. The same copper as before on every other case. `cases/known.txt` is shorter by those.
- Not covered: tracks drawn by hand, a bundle's lanes, length tuning and push and shove still check only copper.
- `train` on EC2 (176 boards, 5,000 steps, 64 jobs of 1 thread, `c8g.24xlarge`, `--limit 600`; `edge-train-before` → `edge-train-after`): **better** for all four routers. Problems at the board's edge or off it: Route 44 → 0, topological 34 → 0, Maze 40 → 0, PathFinder 41 → 0. Route: breaking rules 31 → 14, clean 25 → 29, open ratio 0.995, quality ratio 1.000, time ratio 1.007. `core` on the laptop says the same (Route 15 → 0, clean 6 → 8, time ratio 1.030).
- Worse for Route: `GB-BENCH-G1` leaves 125 open, was 98, with 2 rule problems, was 15 (its step budget stops it both times), and `BLDCM-MCU` 34, was 32, with 2, was 5. Why is in “Why Route left more open on two boards”, below.
- `baseline.json` isn't written again: that takes a `core` run on EC2.
- No saved field.
- Tests: `route/tests.rs` (`a_track_keeps_to_the_board_and_off_its_edge`), `band/tests.rs` (`a_path_round_a_notch_isnt_straightened_across_it`), and the drawn cases.

### 2026-12-22 — Shorten Tracks

- **Edit ▸ Shorten Tracks** (and ⌘K) lays the router's routes again where that's shorter: the selected tracks' routes, or the whole board. It runs in Improve's card (`improve_card::start_shorten`), with its Stop, Resume, Keep and undo.
- Core: `suggest::improve/shorten.rs`, asked for with `Improve::shorten` (`Shorten { only }`) and as a job with `job::improve::Asked::shorten`. The worst route over its shortest is laid again first (`reroute::cheaper_way`), kept when it costs less and the whole board scores better, round and round until none is; then `moves::right_of_way`, without the swaps. The whole board is trimmed of dead copper first. A try must save 0.05 mm, where Improve's 0.0005 of the score is over half a millimetre on 36Keys. `shorten_steps` is what it gets unless told.
- For some routes only, `Whole::keep_to` limits what a move may take up to those routes and whatever was laid since, so carrying on after a stop keeps to them too.
- On copies of 36Keys: as saved (4 open), 1193.5 mm, 59 vias and 129 bends to 1189.7, 57 and 105 in 11 s; with its tracks cleared and routed once by the default engine, 1397.4 mm, 79 vias and 198 bends to 1344.3, 64 and 151 in 15 s. Design Check found no errors before or after either.
- Not run through the eval, and not a server command yet. No saved field.
- Tests: `improve/tests.rs` (wandering routes laid shorter, only those asked for, hand-changed tracks and open connections left), `job/improve/tests.rs` (some routes only, stopped and carried on), `improve_card/tests.rs`.

### 2026-12-22 — Finished plans tidied away

- Deleted `docs/server_plan.md` (A1–A7 done) and `Plan.md` (the Swift-era feature plan); both are in git history before this commit. This page lost the port's phases, goals and first architecture, and keeps the decisions and the log.
- Checked the old phases against the code: what isn't built is in the roadmap's Later list (server, platforms, board, library and window items).
- No code changed beyond a `//!` doc. No saved field.

### 2026-12-22 — Why Route left more open on two boards

- `GB-BENCH-G1` (98 → 125 open) and `BLDCM-MCU` (32 → 34) after routes were kept off the board's edge. The routing isn't much worse; Route picks the wrong way of those it found. Every way was judged as the eval judges, on the laptop, at 0029686 and 8c2b0c9.
- `best_first` puts fewest clashes first, whatever is left open, and the count isn't Design Check's (`candidates::clearance`). It counts any gap more than 0.0001 mm short, where the router (`CopperIndex`) and Design Check let 0.001 mm go: on both boards every clash counted, in every way, is short by less than 0.001 mm, so none is a real one. And it never looks at vias against vias: every rule problem left on both boards is two via holes of one net too close, and none was counted.
- `BLDCM-MCU`: “Topological · Shortest first · Rip-up” leaves 13 open and breaks nothing, but counts 19 clashes, so it loses to “Bottom first” (0 counted), and Tree search starts from that one. Keeping off the edge cost Bottom first 5 connections (4 with rip-up), and Tree search got back all but 2. It was as wrong before: 32 open with 5 problems.
- `GB-BENCH-G1`: “Maze · Longest first” went from 0 counted clashes to 8, all under 0.001 mm, so Route fell to “Topological · Longest first · Rip-up”. Maze's own way still leaves 98 open. On the laptop, where “Topological · Shortest first” counts 0 rather than EC2's 2, Route's pick leaves 81 open both before and after: the last bits of `libm` decide it.
- Fixed in the next entry.

### 2026-12-22 — Route ranks its ways by Design Check's rules

- `Candidate::clashes` now counts the rules a fab would fail that a way breaks, as Design Check finds them (too close, too narrow, off the board or near its edge, in a keep-out), less those the board broke before. The count is `suggest/breaks.rs`, moved out of Improve's `whole.rs`, so both rank by the same one. `clearance` keeps only the room to spare. A way's note says "2 problems" where it said "2 clashes".
- `core` on EC2 (`core4` at 1b3c2e4 → `breaks-core`), Route: **better**. Boards breaking rules 5 → 1, clean 8 → 8, connections routed 5,393 → 5,437 of 6,272, open ratio 0.976, time ratio 1.010. Improve is the same on all 52.
- `train` on EC2 (`edge-train-after` → `breaks-train`, `--limit 600`), Route: **better**. Breaking rules 14 → 2, clean 29 → 31, routed 18,366 → 18,529 of 21,355, open ratio 0.978, time ratio 1.007. The engines alone lay the same copper as before, but for `kharon386` with PathFinder, killed at the limit this time.
- `BLDCM-MCU`: 34 open and 2 problems → 14 and none, as Tree search now starts from a good way.
- Worse for Route, each looked into. `PowerRiser`, `temper`, `eternal-keypad` and `Bad-Thing` leave 1 to 3 more open and break nothing: the way picked before had 3 to 8 problems it wasn't charged for. `stm32g070` (33 → 37) had 1. `Z280-SBC` (80 → 85) breaks 10 rules, was 13.
- `SCAN2000` (8 → 16 open, no problems either way): the way picked now routes 295 of 300 where the last routed 287, but more is open once the pours are filled again. Ways are ranked by what they routed, not by what's open after filling. Not changed.
- `GB-BENCH-G1` on EC2 is as it was, 125 open with 2 problems: rules broken come before everything, so a way with 2 problems and 325 routed beats one with 5 and 414. Taking up the routes at fault before ranking, as Improve does, would settle it. Not changed.
- `baseline.json` is from `breaks-core`, run from the change before it was committed (so it says dirty). It has Improve's lines now, and takes in the board's edge change too. The first try at `core4` was lost to a spot interruption after 9 minutes.
- No saved field.
- Tests: `suggest/breaks.rs` (a gap short by under 0.001 mm isn't counted, via holes too close are, what was there before isn't).

### 2026-12-22 — Route ranks its ways by what's left open

- Before a way is scored, its routes that break a rule are taken up (`suggest::breaks::take_up_faulty`, at most `CLEARINGS` times): of each rule's routes the one laid last. They count as unrouted and say why. A route that pushed copper aside stays, as taking it up can't put that copper back. So `Candidate::clashes` is only what that couldn't mend.
- Ways are then ranked by `Candidate::open`, the connections open on the whole board once the way is laid and the pours filled again, not by how many it routed: a track can cut a pour that joined others. `candidates::Judge` scores every way of a run and keeps the fills between them (`FillMemo`).
- The score's tip says how many are left open, and the server's `WayRow` has `open` (`docs/api/openapi.json`).
- `core` on EC2 (`breaks-core` → `pick-c2-core`), Route: **better**. Clean 8 → 16, breaking rules 1 → 0, connections routed 5,437 → 5,545 of 6,272, open ratio 0.749, time ratio 1.019. 22 boards better, 30 the same, none worse. The engines alone, PathFinder and Improve lay the same copper on all 52.
- It costs copper: over the 50 boards that finished, vias 3,799 → 5,061 and track 76.8 → 85.4 m. On the 8 clean both times the quality ratio is 1.000.
- The boards that led to this: `GB-BENCH-G1` 125 open with 2 problems → 70 and none; `SCAN2000` 16 → 8 open (both on the laptop, `pick-c2-few`, against EC2's `breaks-train`). `Z280-SBC`: 85 open with 10 problems → 60 and none.
- `train` on EC2 (`--limit 600`), the two changes one at a time, Route: **better** each time; the engines alone and Improve are the same on all 176.
  - Routes at fault taken up (`breaks-train` → `pick-c1-train`): breaking rules 2 → 0, clean 31 → 31, routed 18,529 → 18,615 of 21,355, open ratio 0.991, time ratio 1.002. `GB-BENCH-G1` 125 → 72 open. Worse: `Mitayi-Pico-D1` 23 → 24, which the ranking puts back.
  - Ranked by what's left open (`pick-c1-train` → `pick-c2-train`): clean 31 → 51, routed 18,615 → 18,846, open ratio 0.792, time ratio 1.018, 63 boards better. Vias 10,793 → 13,995. Worse: `PowerRiser` 7 → 10 (10 before both) and `usbpd_powerbank` 14 → 15. Tree search starts from the best-ranked way, now another one, and routed less from it (138 → 123, 75 → 74).
  - `core` one at a time (`pick-c1-core` between): the first alone is better too, breaking rules 1 → 0, open ratio 0.983, none worse.
- `baseline.json` is from `pick-c2-core`, run from the change before it was committed (so it says dirty).
- No saved field.
- Tests: `suggest/breaks.rs` (a route with via holes too close is taken up, of two that clash the last laid goes unless it pushed, a way that cuts a pour ranks below one that doesn't).

### 2026-12-22 — A plan for a learned demand map

- `docs/demand_map_plan.md` (D1–D5): an experiment with a very small model that predicts where copper will be wanted, so Maze leaves room for later nets. Each step has a gate that stops the work if it fails, and D1 needs no model. In the roadmap as Stage 14. No code yet.

### 2026-12-22 — A perfect demand map doesn't help Maze enough (D1)

- `engine::demand::DemandMap` says how much of each cell copper will want, and Maze pays more to cross it (`tuning.demand`), given one with `Steer::with_demand`. Only the eval's `maze-perfect` and `maze-hand` routers give it one (`ecad-eval`'s `maps.rs`), so the app and server route as before; plain Maze lays the same copper.
- The question was whether to train a small model to draw such a map. The gate failed, so no: with a map drawn from the known answer, the one-layer planted boards leave 78 connections open at best (83 without, 50 asked for), and 13 two-layer boards of `quick` 297 (303 without), with one more breaking rules.
- Why: the way found is pulled tight afterwards, back into the room it left. Even paid to follow its own path in the answer, Maze leaves 58 open; PathFinder, which holds each way's room as copper while it lays the others, leaves 6. The table is in `docs/demand_map_plan.md`.
- No saved field.
- Tests: `engine/demand.rs` (what a map holds, what it costs), `engine/tests.rs` (`maze_leaves_room_where_copper_is_wanted`), `tuning.rs`.

### 2026-12-22 — PathFinder's routes of one net share a via

- PathFinder broke rules on 24 of `core`'s 52 boards, 155 times. All of those looked at (152, on 23 boards) were two vias' holes too close, mostly of one net: ways of one net share room in the rounds, so two could choose a via in the same place, and both were drilled.
- Now a way is laid to its net's via already there (`suggest::negotiate::lay_sharing`): cut at that via, and only the pieces between places the board doesn't join yet are laid, each with its own record (`Laying::join`). If a via is still too close (`vias_clear`), the way is refused and Maze routes it.
- Every check that a via fits counts the fab's hole gap as well as the copper's (`Router::hole_needs`), for all the routers, and so do PathFinder's rounds (`Crowd::stamp_pieces`). The new via's hole is taken as a route's own (`suggest::via_drill`). Pushing copper aside doesn't check the hole gap yet.
- If the route that owns a shared via is taken up, or laid afresh when its part moves, the other route is left open there and the ratsnest shows it, as with a via in a pad.
- `core` on the laptop, the 51 boards that finished, before → after. PathFinder: breaking rules 24 → 0, open 941 → 942, clean 6 → 7, same time. (Only refusing such vias left 1,012 open.) Topological: 2 → 0, open 1,308 → 1,299. Maze: 4 → 2, open 1,149 → 1,154; the two left are tracks crossing, another fault. The cases are the same for these three.
- Route and Improve against `pick-c2-core` (EC2), on the boards both finished; the run was stopped with 5 of its 104 left, all killed at their limit in the baseline too. Route, 50 boards: open 727 → 707, ratio 0.989, 3 better and 1 worse (`door_bell` 13 → 14), 16 clean and none breaking rules, as before. Improve, 46 boards: open 442 → 444, 1 better and 2 worse, 22 clean and none breaking.
- `baseline.json` isn't written again yet: it wants a full run.
- No saved field.
- Tests: `tests/negotiate.rs` (`ways_of_one_net_share_a_via`), `route/tests.rs` (`a_vias_hole_keeps_the_fabs_hole_gap`), `engine/tests.rs` (`a_via_marks_the_fabs_hole_gap`).

### 2026-12-22 — Route runs its ways at the same time

- Route tried its ways one after another, on about 1.5 cores of 12. Now each engine with each order, Bus and PathFinder run at once, each from the board as it is. Tree search still comes last, as it starts from what the others found. Compare and the server's routing go the same way.
- `suggest/crew.rs`: a stage tells its steps and ways (`Event`), and `candidates::ways` hears the stages in the old order. So the ways, the step count, a budget's end and where a stop leaves off are the same as before, whatever the threads do. `ECAD_THREADS` (`engine::threads`) caps the stages at once; with 1 they run in turn on the caller's thread.
- PathFinder is only wanted where no way is clean, so it starts once the first way has ended and isn't, and is dropped when a later one is. `engine::negotiate` takes a `Needed`, asked before each of the searches it makes at once, so one dropped or stopped gives up without waiting for them all.
- On the laptop (M3 Pro, 12 cores), 12 boards with Route, before → after: 199 s → 84 s, 2.4 times as fast (1.7 to 3.3 a board); 36Keys 6.1 s → 2.2 s. `Z280-SBC` at 5,000 steps 299 s → 109 s. With `--threads 3`, 2.0 times. Every way has the same copper hash and every board the same steps, at 12 threads on all 13; the 12 were also the same at 1 and 3 threads.
- It costs memory (`Z280-SBC` 648 → 949 MiB, small boards up to about twice) and up to about a fifth more CPU on boards of 10 s or more. A run stopped in its first ways can take longer than before: they share the chip with ways that aren't heard (`Z280-SBC` stopped at 700 steps, 31 s → 40 s).
- With `--threads 1`, as on EC2, Route takes as long as it did at 1 thread, so `baseline.json` stands. Not run through `core`.
- The slowest way now sets the time, usually Maze with the longest first. Next: rebuilding the map for each connection, and asking whether a via fits cell by cell.
- No saved field.
- Tests: `suggest/crew.rs` (heard in order whichever ends first, one nobody follows stops, a panic carries on), and the job tests that stop at every step and carry on. The app's `stopped_partway_the_ways_found_stay_and_resume_finds_the_rest` now stops by steps done, not by the engine's third connection.

### 2026-12-23 — Via and free-triangle checks done in one go

- Maze asked whether a via fits cell by cell, each time looking up the copper near it: about a third of its time, more where a search failed. Now `engine::maze::no_vias` marks the cells where none fits over what's in the way, as `blocked_for` does for tracks. PathFinder's rounds and pushing aside use it too. What a via needs from each shape is in one place, `Router::via_needs`.
- Each triangle of a layer's free space was tested against every outline. Now triangles reached from one another without crossing a fixed side are taken together, and one is tested for all (`topo::space::free_faces`); each is still tested where sides cross and can't all be fixed.
- Route on the laptop at 12 threads, 12 boards: 83.6 s → 49.4 s, 1.7 times as fast (1.1 to 2.9 a board); 36Keys 2.2 s → 1.5 s. The same copper in every way on all 12.
- `quick` with each engine alone (90 s a board at most, 1 thread): the same copper on all 75 lines that finished both times. Maze 1.5 times as fast, PathFinder 1.2, Topological 1.1; two boards PathFinder was killed on now finish. Not run through `core`.
- No saved field.
- Tests: `engine/tests.rs` (`where_no_via_fits_is_as_asked_cell_by_cell`), `topo/space.rs` (`triangles_found_together_are_as_asked_one_by_one`).

### 2026-12-23 — Maze looks round the end before it searches

- Maze searches from the start, so with the end boxed in it looked at every cell the start can reach before giving up. That was most of its time on crowded boards: 92% on `Cyclometer_v1`, 68% on `moco-rd501`. The boxed-in side was a handful of cells: 203 looked at from the smaller sides against 26 million.
- `engine/reach.rs`: `find_path` first spreads out from the end, over at most `LOOK_FIRST` states. If it runs out, there's no way, and what's left is where the way gets stuck, which rip-up and the reason shown go by: the cell nearest the end that the start can reach (`Grid::cut_off`), found by trying cells round the end, nearest first. It's the point the whole search gave, but where two cells are exactly as near.
- Route on the laptop at 12 threads, 12 boards: 49.4 s → 37.5 s; `Cyclometer_v1` 15.2 s → 5.5 s. Boards where everything routes gain nothing. With the two entries before, 199 s → 37.5 s, 5.3 times as fast.
- `quick`, each engine alone (90 s a board at most) and Route (2,500 steps, 150 s at most): the same copper on all 102 lines that finished both times. Those runs shared the machine, so their times aren't given. Not run through `core`; with the copper the same, `baseline.json` stands but for its times.
- No saved field.
- Tests: `engine/tests.rs` (`a_look_round_the_end_first_finds_what_the_search_alone_does`: 400 random grids, the same way or the same place stuck).

### 2026-12-23 — Free space worked out when it's needed; a cheaper queue

- Set out to speed up PathFinder, which Route waits for on crowded boards. The two changes that paid help every engine a little instead.
- `topo::Map` works out a layer's free space when a search first needs it (`Map::when_needed`, `work_out`), not every layer's up front: Maze needs only the layers its way runs on, and none when it finds no way. `Map::new` still works out every layer, for the preview and re-flow.
- Maze's queue (`engine/maze.rs`, `Open`) compares the estimate and cost as one integer, with no branch. It's the same heap making the same choices: where two states tie, the heap's order decides the way, so another kind of queue would change copper.
- Route on the laptop at 12 threads, 12 boards: 37.5 s → 35.6 s (`36Keys-now` 1.5 s → 1.4 s, `moco-rd501` 15.7 s → 14.9 s).
- `quick`, each engine alone (90 s a board at most) and Route (2,500 steps, 150 s at most): the same copper on all 102 lines that finished both times. Not run through `core`.
- Tried and dropped, the copper the same but no faster:
  - PathFinder making a search again only when a way moved over a cell it had asked the price of, not anywhere in its window. On `moco-rd501` 226 of 290 were still made again (274 before), and noting the cells cost what that saved. Making the next few again at once was slower still.
  - Maze's memory for each state asked for as zeros, so only what's touched is made ready.
- No saved field.
- Tests: `topo/tests.rs` (a map worked out when needed finds the same, and only works out what it uses), `engine/maze.rs` (the queue's order).

### 2026-12-23 — PathFinder stops when it's losing or stuck

- On crowded boards Route waited for PathFinder long after the other ways had ended. It's worth having: over 46 boards where it runs, it changed what Route kept on 10, mostly for the better. So it's stopped early, not left out.
- After round 1 it knows how many connections have no way even with the board to themselves (`Going::Never`). When a way that breaks no rule leaves fewer open, Route drops it (`Listener::beats`, `Event::AtLeastOpen`), and counts its steps as if it had run. That's asked by the listener, with every other way heard, so it doesn't depend on the threads. Not with push aside on: pushing can route those. It isn't quite proof (a pour filled again could join one), but PathFinder never left fewer open than that on the 46.
- `negotiate.stall` counts from a present factor of `stall_from` (25, round 12), not from the cap (100, round 16), and is 5, not 6. A plain "8 rounds without fewer fights" was tried first and was wrong: `crowded()` in the tests fights for 9 rounds and settles in the 10th.
- Route, 12 boards picked for it (three slow ones, some where PathFinder wins), 3 at once on 4 threads: the same copper kept on every one. `analog-toolkit` 86 s → 50 s, `dogema48_cfx` 42 s → 14 s, `minuet` 53 s → 39 s, `usbpd_powerbank` 10 s → 3 s; the rest about the same. Not run through `quick` or `core`: `baseline.json`'s steps for Route and its lines for PathFinder may differ now.
- No saved field.
- Tests: `tests/pathfinder_left_out.rs` (dropped, its steps counted, kept with push aside), `tests/negotiate.rs` (`pathfinder_stops_when_its_rounds_stop_helping`).

### 2026-12-23 — A plan for breeding boards

- `docs/breeding_plan.md` (G1–G5): an experiment with a genetic algorithm on top of the routers. It crosses two whole routed boards, some nets from one laid in the other, and the routers mend what no longer fits. Each step has a gate that stops the work if it fails; G1 asks whether boards can be crossed at all, and G2 whether crossing helps or only the extra searching. In the roadmap as Stage 15. No code yet.

### 2026-12-23 — Crossing boards, and clearing room, don't earn their keep (G1, G2)

- `suggest/improve/breed.rs` crosses two routed boards: a net's copper from one laid in the other, the other's routes that clash with it taken up, and what's open routed again. The eval's `cross-trials` tries it on Route's ways, beside taking the same net up and routing it afresh. On 21 `core` boards a crossed child beat both parents on 16, but crossing bettered the best way less often for its CPU (0.46 a second against 0.53), which fails G1's gate. So no population was built. Its best children were better, though, on 13 boards against 3; that was only looked at afterwards.
- Improve can also clear room (`Improve::clear`, off but in the eval): the routes nearest a connection that's open are taken up and it's routed first. `clear` against `improve-more`, the same without it, at twice Improve's CPU: open ratio 0.979 where 0.95 was asked, 2 boards better and 2 worse. G2's gate fails, so G3 to G5 are stopped.
- Improve from Route's best way leaves 321 open where Improve from an empty board leaves 365, at the same CPU with Route's counted (ratio 0.916, 9 better, 5 worse).
- The eval writes a trace of the best board at each CPU time, and `compare --at-cpu` reads two routers' at the same one.
- `moves::wanted` puts a connection a move is for first though it was open before. No move Improve made till now was for one, so its copper is the same (Improve and Route on 5 boards, against `pick-c2-quick`).
- Nothing changes in the app or the server. No saved field.
- Tests: `suggest/improve/tests.rs` (a child has what each parent lacks, a clash takes up the first's route, copper drawn by hand stays, a connection room is cleared for goes first), the eval's `tests.rs` (a trace read at a CPU time, and what carries on from Route ends no worse and repeats).

### 2026-12-23 — A population of boards, bred (G2, reopened)

- `suggest/improve/population.rs`: 8 routed boards, begun from Route's ways. Each child is two boards crossed or one changed, routed again, and takes the place of the board most like it if it scores better. Reopened after G1's gate failed, because its best children were better, which was seen only afterwards; G2's gate is as it was first written.
- On `core`'s 21 boards at twice Improve's CPU, three seeds: open ratio 0.778 to 0.860 against `improve-more`, and 0.883 to 0.945 against `breed-none`, the same without crossing. 306 to 309 open against 315 and 327 to 329. No board fails or breaks a rule. The gate (0.95) passes.
- At Improve's own CPU it gains nothing over `improve-more` (0.982 to 1.011), and at twice it the gain is mostly in finishing boards with few left open.
- `ecad-eval run --at-cpu <times> --cpu-of <run>` stops a run by CPU. SplitMix64 moved from the eval's `cases/planted.rs` to core's `random.rs`.
- Nothing changes in the app or the server. No saved field.
- Tests: `suggest/improve/tests.rs` (a population joins what no way did, repeats, and stopped at once gives back the best way), `random.rs`, the eval's `tests.rs` (`breed` and `breed-none` end no worse than Route and repeat).

### 2026-12-23 — Breeding on threads, with pin swaps, stopped and carried on (G3)

- `suggest/improve/population.rs` makes children on threads (`crew.rs`) and judges them in the order drawn, each drawn from the population as it was 12 children before. The copper is the same on 1, 3 and 12 threads (22 of `quick`'s boards; the slowest five weren't compared), and on 26 boards run twice. 12 threads take about a sixth of the time of 1.
- Pin swaps are on: a board is crossed only with one whose pads are on the same nets, and otherwise tries one of its swaps.
- Stopped, `breed` hands back its population (`Bred::population`), and carried on from it ends as if it hadn't been stopped.
- Swaps to try from another board were ordered by a key made of ids, so runs didn't repeat. The gate found it; they're now in the order made.
- `Try` holds its copper in an `Arc`, to go between threads. The eval's line has `variety`, how unlike the boards bred ended.
- Nothing changes in the app or the server. No saved field.
- Tests: `suggest/improve/tests.rs` (the same on 1, 3 and 12 threads; stopped anywhere and carried on), `population.rs` (the order of swaps), `tests/swaps.rs` (boards bred swap pins and list the swaps the board has).

### 2026-12-23 — Narrow ends at tight pads

- A 0.5 mm track can't leave a 0.5 mm pitch pin. Of the connections that failed with a board to themselves (8 boards), 3 in 4 routed with a 0.1 mm track. So one with no way at its net's width is now tried again narrow, and its full width laid from where that first fits (`suggest/neck.rs`, `with_narrow_ends`), by every engine.
- It started as a look at whether finer cells where a board is crowded (a quadtree) would help. Cells of 0.05 mm cost PathFinder 3.9 times the CPU and took Route only from 410 open to 393 on `quick`, so that wasn't built.
- `tuning.narrow.reach` (3 mm, 0 for never) is how far from its pad a track may be narrow. The narrowest is the fab's minimum, 0.1 mm or what the net's current needs (`rules::NarrowEnds`), and it's widened again in steps of 0.05 mm to what fits.
- One route, one record: its first and last tracks may be narrower than `LaidRoute::width`. So taking up, re-routing, Improve and undo take all of it, and an older eCad reads it. `record_again` counts a narrow end and the track it runs into as one leg.
- Re-flow keeps the way round and the vias (`neck::along_again`), and a route moved into a tight place may gain a narrow end (`neck::afresh`).
- PathFinder tries those its rounds found no way for once more at the end, and `Going::Never` leaves out nets that may narrow, or Route could drop it too soon.
- `narrow_ends` on nets, built-in classes and the drawing's own (**saved**, drawing revision 1): yes unless it says no. Never for a differential pair. In the net card (**At pads**), the Rules card, and the API (`narrow_ends`, `narrow_to`).
- Design Check accepts an allowed narrow end. On a supply net (by class or by name) with no current set it warns, saying to set the current.
- Tests: `tests/narrow_ends.rs`, `tests/format.rs`, `rules/mod.rs`, `ecad-api/tests/editing_schematic.rs`. `tests/pathfinder_left_out.rs` turns it off, as a net that may narrow isn't given up on.
- Measured off → on, connections open and boards clean, no new board breaking rules anywhere:
  - `core` (51 boards; `sizif128` is always stopped at the limit): Route 769 → 617, clean 16 → 16, CPU 1.10; PathFinder 941 → 721, clean 7 → 7.
  - `train`: Route 2808 → 2452, clean 51 → 53, CPU 1.18; PathFinder 6650 → 5928, clean 25 → 28.
  - `held-out` (looks 3 and 4 in `tuning.md`): Route 1524 → 1442 but clean 23 → 22, which fails the rule for keeping a value; PathFinder 2912 → 2782, clean 14 → 14.
- Worse on `core` with Route: `sc14cvmdect-devboard` 3 → 5, `power` 7 → 8, `ghoul` 60 → 64. Not looked into. Likely a connection that takes a narrow end is no longer one rip-up makes room for, and sits in another's way.
- PathFinder on `16Ch-Sensor-Hub` takes 557 s (534 before), nearly all of it filling its pours again after each route, so it went past `train`'s limit. Given longer it leaves 49 open, not 60.
- `baseline.json` is an EC2 run of five routers from before this, and wasn't written again.
- The net card's and Rules card's new controls weren't seen in the running app.

### 2026-12-23 — Narrow ends only after rip-up

- Laid in turn, a narrow end took room a later connection needed, and never had room made for it, as it hadn't failed. That's why a few boards got worse with them. Now a way does all it can at full width, rip-up too, and only then tries those still open with narrow ends (`rip_up::Pass::narrow`, `Steer::full_width`). Nothing laid is lost to one, so a way can't leave more open than with none.
- In Route only the rip-up twin of each way has them; Improve's rip-up has them last too, and so does each rollout of Tree search. PathFinder did already. Suggest and Bus still take connections in turn.
- Route, no narrow ends → these, no board breaking rules:
  - `core` (51 boards): 769 → 626 open (617 in turn), clean 16 → 16, open ratio 0.836, time 1.15. No board worse; `power` 7 → 6 and `sc14cvmdect-devboard` 3 → 2, which were 8 and 5 in turn.
  - `train` (the 166 finished both times in 600 s): 2609 → 2301 open (2278 in turn), clean 51 → 54 (53 in turn), open ratio 0.885, time 1.10. One board worse, `OtterCastAudioV2` 67 → 68, stopped by its steps both times. `ghoul` and `kharon386_main_42508b` went past 600 s with other work on the laptop; given 1,200 s they took about 305 s each and left 59 (60) and 127 (139).
- Tried and dropped: one more rip-up after, with narrow ends allowed. On 23 boards of `quick` 171 open, not 180, but 1.37 times the CPU, over the limit of 1.25.
- Not run on `held-out` again: look 3 there is what pointed to this, so it's no longer a fair test of it.
- No saved field.
- Tests: `tests/narrow_ends.rs` (rip-up makes room first; only the rip-up ways narrow). `tests/mcts.rs` and `tests/rip_up.rs` count tries at full width only.

### 2026-12-23 — Vias that couldn't be selected

- With a track selected, a press on the via at its end took hold of the track's corner, and Delete then took the track. The via is picked now (`SheetView::board_via_at`, `press_selected_track`).
- A via in a pad always gave its footprint. A second click there, let go without a drag, picks the via (`via_in_pad`); dragging still moves the footprint.
- No saved field.
- Tests: `sheet_view/edit_tests.rs` (`a_via_is_picked_and_deleted_with_its_track_selected`, `a_second_click_picks_the_via_in_a_pad`).

### 2026-12-23 — Tidying the code's structure

- Nothing routes, checks or saves differently, but for the two changes to the editor below.
- Routing's shared types left `suggest/`, so `engine`, `laid`, `shove` and `route` no longer use it: `request/` has `Request`, `Setup` and `Why` (`diagnose`), `engine/` has `cost.rs`, `neck.rs`, `overlap.rs` and `along.rs`. `suggest` still gives them out under the old names.
- `ecad-eval`'s `main.rs` is split: `flags.rs`, `corpus.rs`, `system.rs`, and a file per command in `commands/`.
- `polygon_contains`, `segment_distance` and `path_length` are in `geometry.rs`, in place of copies.
- Long functions split: Design Check (`design_check::Sheets`), copper's groups (`board_copper/join.rs`), PathFinder (`negotiate::Talks`), Bus (`bus::Work`), and the editor's `render` (`sheet_view/canvas_scene.rs`).
- `SheetView::edit` makes an edit as one undo step, for the 45 or so edits that took a step and dropped it when nothing changed. **Changed:** such an edit used to lose the steps to redo and mark the drawing unsaved; now it leaves both. Drags, and edits that always change something, still call `push_undo`.
- `SheetView`'s state is grouped, 166 fields to 114: `Tool` (the tool in hand, with its corners), `Viewport`, `OpenCards`, `LibraryPanel`, `DraftSettings`.
- **Changed:** there's one tool at a time. W with the Via tool on, say, left both on. Taking one up puts the last away; Pan still leaves a board tool in hand, to go on after. Opening another drawing puts any tool away.
- No saved field.
- Tests: `sheet_view/edit_tests.rs` (`an_edit_that_changes_nothing_leaves_redo_and_the_saved_mark`, `taking_up_a_tool_puts_the_last_away`), `sheet_view/tool.rs`. `ecad-eval cases --steps 200` gave the same 310 results before and after, times aside.

### 2026-12-23 — Delete All Tracks and Vias works again

- The tidying before this cut the lines that did the deleting from `SheetView::delete_all_copper`, so it asked and then did nothing. They're back, through `edit`. Every other edit the tidying touched was compared with how it was before; none had lost anything.
- No saved field.
- Tests: `sheet_view/edit_tests.rs` (`deleting_all_copper_is_one_step`).

### 2026-12-23 — Route goes on while the view moves, and is drawn as it goes

- Zooming or panning during a Route run dropped it a second or so later. Autosave wrote the view into the drawing, which gave it a new identity, as an edit does. Now only the copy that's saved has the live view (`SheetView::drawing_to_save`), and `view_saved` is the view last saved. So Suggest's ghosts stay too, and connections, pours and Check aren't worked out again after each move.
- A save can also put the footprints the board uses into the drawing. Route and Suggest do that before they start (`keep_footprints`), so a save during a run changes nothing.
- While Route runs, the board shows it (`SheetView::routes_shown`): the first way's connections as each is laid (`Event::Laid`, `Job::laying`), then the best way found so far. They can't be clicked or laid until it ends or is stopped. ■ leaves the best way shown. Before the first way is whole, there's none to leave.
- What's routed is the same: the crew only tells of each connection laid.
- Improve doesn't draw its best board as it goes.
- No saved field.
- Tests: `candidates_card/tests.rs` (`moving_the_view_and_saving_it_leaves_the_run_going`, `the_run_is_drawn_as_it_goes`), `suggest/job/tests.rs` (`the_first_way_can_be_seen_growing`).

### 2026-12-23 — No flash of connections while pours refill, and Swap all

- After an edit, a swap say, connections made through a pour on another layer showed as unrouted until the refill landed: with no fills to go by, a pour joins only its net's pads on its own layer, not vias. Now the last fills count until then (`SheetView::standing_fills`), in the ratsnest and in Design Check (`fills_to_check`). A pour whose net or layer changed doesn't stand in.
- A pad that has just been put on a pour's net can still show as unrouted until the refill, as the last fill keeps clear of it.
- On 36Keys routed, with a ground and a supply pour, the first swap listed showed 26 connections to route and then 6; now 6 at once.
- **Swap all**, beside Swaps in the Connections card and in Cmd-K (`suggest::swap_all`, `SheetView::start_swap_all`): makes the best swap over and over until none is left, on a background thread, as one undo.
- Swaps that delete tracks go in rounds: swapped until none is left, what they opened routed again every way, and kept only if the whole board scores better, as Improve scores it; else the swaps are tried one at a time and the first that's better is kept. Swapping and routing until none is listed never ends: on 36Keys 20 swaps were listed, then after each round 7, 7, 11, 12, 31, and the board got worse from the second.
- Copper drawn or changed by hand, and nets with a pair or a length to keep, stay, as in Improve.
- 36Keys unrouted: 9 swaps, 37 crossings to 18, in 54 ms. Routed: 3 swaps, 1386 mm to 1382, 187 bends to 178, in 5.5 s; pressed again, nothing changes.
- The Connections card said "Length -0" with nothing left to route.
- No saved field. Not in the server's commands.
- Tests: `sheet_view/edit_tests.rs` (`a_refill_leaves_pads_joined_through_a_pour`, `swap_all_is_one_step`), `tests/swaps.rs` (`swap_all_leaves_no_swap_that_deletes_nothing`, `swap_all_leaves_tracks_drawn_by_hand`, `swap_all_swaps_routed_pins_and_routes_them_again`).

### 2026-12-23 — Lay when done

- **Lay when done**, a box under the Route button (and `toggle-lay-when-done` in Cmd-K): a Route run that gets to its end lays its best way itself, as one undo, instead of waiting for Lay (`SheetView::candidates_done`). Off by default; kept in `lay-when-done.txt` in the state folder (`lay_when_done.rs`).
- It lays nothing when the run is stopped (it does once resumed to the end), when the board changed meanwhile, or when the best way breaks a rule: that one stays as ghosts, and the card says so.
- Improve still waits for Keep.
- No saved field.
- Tests: `sheet_view/candidates_card/tests.rs` (`lay_when_done_lays_at_the_end_only`, `lay_when_done_leaves_a_board_changed_meanwhile`), `lay_when_done.rs`.

### 2026-12-23 — The swap list shows Swap all at work

- Swap all only said "Swapping…" in the toolbar, and what it did in a grey line, so on a routed board it looked as if it did nothing. Now the Swaps list follows it: the swap it's on highlighted, those done gone from the top, a line above saying which of how many and how many are kept, **Stop** in place of the button, and the result under the heading (`swap_card.rs`: `swaps_at_work`, `stage_text`, `swap_noted`).
- `suggest::swap_all` tells where it's got to (`SwapStage`, `SwapDoing`).
- No saved field.
- Tests: `tests/swaps.rs` (`swap_all_swaps_routed_pins_and_routes_them_again`, the stages told).

### 2026-12-24 — Building without Xcode

- `make app` failed with "metal shader compilation failed" once Xcode was uninstalled and macOS updated: GPUI's build compiled its shaders with `xcrun metal`, which the Command Line Tools lack. `gpui_platform` now has `runtime_shaders` on (root `Cargo.toml`), so macOS compiles the shaders when eCad starts, and no build needs `metal` or Xcode any more (the 2026-12-18 note that `test-support` needs it no longer holds).
- No saved field.
- Tests: none new; `make app` built with only the Command Line Tools, and the app opened a copy of 36Keys and drew its board and sheet.

### 2026-12-24 — Vias in pads, and the routing options at the top

- **Vias in pads**, a row of two icons: the router may put a via in a pad of its own net, as before, or keeps them beside pads. `Board::vias_in_pads`, on unless saved as `false`; carried by `BoardCopper::vias_in_pads` and asked in one place, `Router::via_needs`, so both engines, PathFinder, pushing, pour stubs and the via joining overlapping pads all keep to it. A pushed via (`Router::in_barred_pad`) and stitching suggestions (`BoardCopper::bars_via`) do too. Vias placed by hand don't.
- Topological only tried a via in the middle of a triangle or of an end pad, so with pads barred it went 25 mm round for two stacked pads. It now also tries the places just beside the end pads (`topo::search::beside_pads`), only when vias are kept out of pads: with them allowed nothing about routing changed, so the eval wasn't run.
- 36Keys with its tracks and vias taken off, Shortest first (74 connections, all routed each time): Topological 1417 mm and 85 vias (43 touching a pad) with vias in pads, 1525 mm and 95 (none) without; Maze 1375 mm and 70 (31), 1411 mm and 92 (none).
- The Connections card's **Options** (was Advanced, at the bottom) are at its top and open to begin with: Track angles, Engine, Push aside (icons now, not a check box), Vias in pads and Show, their icons in line (`engine_row::option_row`, `SEGMENT_PAD`). Whether they're open is saved in the drawing's view (`Cards::routing_options`).
- A drawing left on Route opened again on Layers: the view kept only the old tabs' names, and Route, Pours and Cost all fold onto Board. It now keeps the panel's own id too (`ViewState::activity`, `Activity::opened`).
- Drawing revision 2 (of version 3). `toggle-vias-in-pads` in Cmd-K. Not in the server's commands, but it routes by what the drawing says.
- Tests: `tests/stacked_pads.rs` (`with_vias_kept_out_of_pads_the_via_goes_beside_them`), `tests/pour_link.rs` (`a_pad_boxed_in_takes_a_via_in_the_pad`), `tests/format.rs` (`revision_two_of_version_three_keeps_vias_out_of_pads`, `a_view_from_before_the_routing_options_has_them_open`), `sheet_view/edit_tests.rs` (`keeping_vias_out_of_pads_is_one_undo`, `the_route_panel_opens_as_it_was_left`), `activity.rs` (`a_saved_activity_opens_again`).

### 2026-12-24 — Options in a card of its own

- Folding **Connections** in the Route activity hid **Options** too, as they were inside it. Options is now a card of its own above Connections (`SheetView::routing_options_card`), and each folds by itself.
- No saved field: `Cards::routing_options` still says whether it's open.
- Tests: none new.

### 2026-12-24 — Breeding: G4 passes on `core` and a sample of `train`

- `breed` against `improve-more`, both read at 3 × Improve's CPU, pin swaps on: open ratio 0.892, 0.867 and 0.882 with the three seeds (0.95 asked), 29, 31 and 29 boards clean against 25, quality ratio 0.952 to 0.958, none failed or breaking a rule. 46 boards; the numbers and the worse boards are in `docs/breeding_plan.md`, G4.
- In connections it's 16 to 22 of the 261 open, mostly boards that were nearly done; at Improve's own time it's no better.
- Run on EC2 by `scripts/aws/breeding_g4.sh`. Spot lost three boxes, so `eval_ec2.sh --script` can now be resumed and sets up detached from the ssh, and an on-demand box finished it.
- `train` was sampled, not run whole: 30 boards drawn by a fixed seed before the run, one seed of breeding, on the laptop. Open ratio 0.891 on 27 of them, 15 clean against 13, quality ratio 0.988, no board with more open. `breeding_g4.sh` takes `ONLY`, `SEEDS`, `JOBS` and `LIMIT` for it.
- `held-out` is still to do; the app and server are unchanged.
- No saved field. No Rust changed.
- Tests: none new.

### 2026-12-24 — Only swaps that make the whole board better are listed

- The Swaps list went by straight lines, a routed pin scored as though unrouted, so many swaps left the board worse once routed again: on 36Keys 3 of the 6 listed, on a copy with other routes 13 of 20. Now each is first tried on a copy of the board and what it opens routed again every way, and it's listed only if the whole board scores better, as Swap all judges (`improve/worth.rs`). A swap of pins not routed yet must break no more rules, and improve the ratsnest once the pours follow the nets.
- The app checks them in the background (`sheet_view/swap_trial.rs`), about 0.25 s each on 36Keys, once the board has been still 0.4 s, until five are found; a change stops it. The list fills in as it goes.
- A row's Route button lays the routes the swap was judged by, with the swap as one undo. Before, it routed again with one engine, which could come out worse.
- The server's `swaps` lists only those too. It says how many there were (`suggested`) and how many it tried (`checked`): a call holds the whole API, so it stops after 20 s, and the next call on the session carries on (`copper::judged`, kept in the session's `Worked`).
- The app and the server share it in core: `suggest::SwapsJudged` is how far down the list the judging has got and what it kept, stopped and carried on with; `Worthy::make` makes a swap and lays its routes. The server's `swap_pins` takes `lay` to do that in one undo step, and is refused if the board would be no better.
- No saved field.
- Tests: `tests/swaps.rs` (`a_swap_that_leaves_the_board_worse_isnt_worthy`, `a_swap_of_pins_not_routed_is_worthy_with_nothing_to_lay`), `sheet_view/edit_tests.rs` (`swaps_are_checked_then_made_as_one_undo`), `ecad-api` `tests/editing.rs` (`a_swap_that_leaves_the_board_worse_isnt_listed`), `copper.rs` (`swaps_out_of_time_are_carried_on_with`).

### 2026-12-24 — Breeding: G4 passes on `held-out`

- The one look at `held-out` (look 5 in `crates/ecad-eval/tuning.md`): `breed` against `improve-more` at 3 × Improve's CPU has an open ratio of 0.839, 0.828 and 0.831 with the three seeds (0.95 asked), 33, 34 and 34 boards clean against 28, quality ratio 0.991 to 0.996, none failed or breaking a rule. So G4 passes, and G5, the app, is next.
- On 50 of the 59 boards: Improve didn't finish the other nine in 25 minutes. At Improve's own time breeding is no better.
- For G5: plain Improve routed one board whole (`southerly_ca3258`) that breeding didn't with any seed, so the app should start from the board it's given and never hand back a worse one.
- Run at `a26527e`, before "List only swaps that make the whole board better". The app and server are unchanged.
- No saved field. No Rust changed.
- Tests: none new.

### 2026-12-24 — One via for two routes to a pad

- Two routes to one pad each put a via beside it: a via was reused only when it was in the pad. Now a route that has vias is also tried to a via already joined to either end pad, and kept there when it has fewer vias and costs less (`engine/share.rs`, called by `route_along`, so by every tool but those following a guide; PathFinder's ways through `engine::share_vias`).
- What's joined to a pad is asked of the copper (`BoardCopper::touch`), as a router grown through a run doesn't join the groups at a route's two ends. Room PathFinder only holds is marked (`Router::hold`), so no route ends at it.
- A route ending at another's via would come loose if that one were taken up: rip-up and tree search take both (`rip_up::leaning`), and Re-route keeps the old copper if the new way would leave the other loose. A route whose end is a via starts on all its layers when laid again (`request::end_layers`). Deleting the route with the via leaves the other open, and the ratsnest shows it.
- 36Keys, a copy with its copper taken off, all 74 routed and clean before and after: Topological 94 → 69 vias, Maze 91 → 58, PathFinder 93 → 65, Route 93 → 67. Route's length went 1408 → 1473 mm, so its quality is a little worse (1547 → 1573 mm with vias weighed): the score picked another way for its worst detour, which is a 0.16 mm hop between stacked pads.
- The cases are the same for all four. `quick` on the laptop was still running when this was committed. On the 8 or 9 boards both sides had finished, none breaking a rule, before → after: Topological open 439 → 417 (ratio 0.940), vias 862 → 799; Maze 322 → 320 (0.992), 964 → 900; PathFinder 215 → 225 (1.068), 990 → 927; Route 180 → 181 (1.117), 1391 → 1107. CPU time is the same. PathFinder's and Route's worse boards (`moco-rd501`, `ESP-Hiro`, `sc14cvmdect-devboard`) are not looked at yet, and `core` hasn't been run.
- No saved field.
- Tests: `tests/doubled_vias.rs` (`two_routes_to_one_pad_share_a_via_outside_it`, `laying_a_route_again_never_leaves_one_at_its_via_loose`, `a_shared_via_joins_the_right_one_of_two_stacked_pads`), `suggest/tests.rs` (`a_route_ending_at_a_taken_up_routes_via_goes_with_it`).

### 2026-12-24 — PathFinder keeps its own ways

- The full `quick` run (26 boards; `zx-sizif-128` is killed before and after) showed PathFinder worse for ending its routes at shared vias: open 390 → 415, 12 boards worse and 3 better. Its ways are settled together, and one laid elsewhere takes room the others were settled round. So they're left as they are, and `engine::share_vias` is gone; only a connection PathFinder hands to Maze may still end at a shared via.
- `quick` against the commit before vias were shared, before → after. PathFinder: open 390 → 385, 1,714 → 1,707 vias. Topological: 670 → 639 (ratio 0.922), 1,918 → 1,754. Maze: 523 → 517 (1.015), 1,925 → 1,839. Route: 346 → 347 (1.003), 2,628 → 2,323 vias and 42,808 → 41,751 mm; 6 boards better and 5 worse. CPU time no higher for any.
- Rules broken: none, but for one by Maze on `Z280-SBC` (copper too close), which it didn't break before. Route, which tries Maze too, breaks none there.
- 36Keys: PathFinder is back to 93 vias; Route is 67 as before.
- `core` hasn't been run, nor `baseline.json` written again.
- No saved field.
- Tests: none new.

### 2026-12-24 — A via moves to its pad's middle only if the way on is clear

- `laid::vias_to_pads` moves a via that lands off-centre on an end pad to the pad's middle. It checked that the via fits there, but not that the leg on the via's other layer still had a clear way from its new start: with another net's track between the two spots, that leg crossed it. Now the via stays where the search put it unless the moved leg is clear of copper and the board's edge.
- This was Maze's broken rule on `Z280-SBC`, and also its known crossings on `fanpico`, `BLDCM-Power` and `planted40.dense-1`: all four now break none, with as many connections routed. The item is off `docs/evals.md`'s list.
- `quick` (26 boards, four routers): the copper is the same but on `Z280-SBC`, where Maze goes from 1 broken rule to 0 (56 open both ways) and Route from 46 open to 41. No router breaks a rule on any board. Route in all: 347 → 342 open, 2,323 → 2,326 vias.
- `cases`: `planted40.dense-1` by Maze is now clean; no other result changes.
- `core` hasn't been run, nor `baseline.json` written again.
- No saved field.
- Tests: `laid/tests.rs` (`a_via_on_an_end_pad_moves_to_its_middle_only_if_the_way_on_stays_clear`).

### 2026-12-24 — Improve, Quick or Thorough

- **Improve** has a choice under its button: **Quick**, as before, or **Thorough**, which breeds boards (G5 of `docs/breeding_plan.md`). Thorough does what Quick does, routes the board afresh every way, then breeds from the best of all those (`suggest::thorough`, `improve/thorough.rs`), so it never ends worse than its first part. The card says which part it's at. Kept in `improve-effort.txt` in the state folder; `toggle-improve-effort` in Cmd-K. The server's `improve` takes `effort`.
- Stopped, a thorough run carries on where it was: `job::Work` has a `Kept`, what a job needs to carry on beyond what it shows, and for Improve that's `Progress`, handed over after every child. `Breed` takes boards to start from (`Start`) rather than Route's ways.
- On 17 of `core`'s smaller boards (`thorough` in the eval, `g5-try`): 22 connections open against Quick's 26, none with more; boards whole both ways 3.8% better by length and vias. About 5½ times the CPU, but under twice the time on 12 cores.
- `baseline.json` hasn't been written again.
- No saved field.
- Tests: `improve/tests.rs` (`a_thorough_run_stopped_anywhere_carries_on`, `a_board_with_nothing_the_router_may_take_up_comes_back_as_it_was`), `job/improve/tests.rs` (`a_thorough_job_says_what_it_is_at_and_carries_on_from_there`), `improve_card/tests.rs` (`thorough_says_what_it_is_at_and_is_kept_the_same_way`), `improve_effort.rs`, `ecad-api` `tests/routing.rs` (`improving_thoroughly_takes_more_steps_and_routes_it_all`).

### 2026-12-24 — Improve shows its best board as it runs

- While **Improve** or **Shorten Tracks** runs, and until it's kept or put away, the canvas draws the best board so far in place of the drawing's: tracks, vias, pours, teardrops, ratsnest and the picked net (`improve_card/better.rs`, `SheetView::better_shown`, read by `canvas_scene.rs`). Before, only the card's figures changed.
- Its pours and connections are worked out on a background thread, one board at a time, so boards found faster than that are passed over for the latest.
- The drawing doesn't change until Keep, and clicks still go by it. While a track is being routed by hand the drawing's own board shows.
- No saved field.
- Tests: `improve_card/tests.rs` (`the_canvas_shows_the_better_board_until_its_put_away`, `a_better_board_found_while_one_is_shown_takes_its_place`).

### 2026-12-24 — Re-route to match the options

- The Options card has **Re-route … to match** when routes laid earlier don't go by the options now: a via in a pad with vias kept out, or a piece off 0/45/90° on a net kept to those. It lays just those again, as one undo (`suggest::Rematch`, `suggest/rematch.rs`; `sheet_view/rematch_row.rs`; `reroute-to-match` in Cmd-K). An option loosened (`Loosened`, kept in the view, not saved) offers the routes it might shorten, once; only a better way is kept, a via beside a pad counting 0.5 mm worse than one in it.
- Routes meeting at a via move together. What a group taken up leaves open is routed pad to pad, and the group goes back if that fails or leaves more open on the whole board, pours filled as they really are. Groups are looked for afresh after each, as one may be laid to a via the next is to move.
- Vias joining pads with no track (back to back, or a pad over a pour) have no route record, so one in a pad counts as the router's unless a hand-drawn track meets it.
- **Re-route** on one track kept a cheaper old way even when it went against the options, so it never moved a via out of a pad. It does now (`rematch::breaks_options`).
- On copies of 36Keys, turning vias in pads off: 15 in pads → 3 (two met by hand-drawn tracks, one with no other way), and 34 → 0 on the partial one; none left open, no rule broken, 1 to 3 s.
- It doesn't trim dead copper after, as Re-route does: whole routes are taken up, so none leaves a dead end.
- The eval wasn't run: Route, Improve and the engines are unchanged.
- No saved field.
- Tests: `tests/rematch.rs`, `edit_tests.rs` (`routes_are_laid_again_to_match_the_options_as_one_undo`).

### 2026-12-24 — Trim keeps copper joined by overlap

- **Trim Dead Copper** (and Re-route and Fix faulty, which trim after) could take away copper in use. The board joins copper that overlaps, but Trim only saw a track meet something at a corner. On 36Keys the via by U2.19 is on the middle of the inner track from SW9.2, 0.11 mm off its line, so Trim took the track for a dead end and left the connection open.
- A track now also meets a via, pad or track it's joined to where their copper overlaps with no corner there, at the point it comes nearest (`trim::overlaps`, `nearest_place`); a via counts such tracks, and pads its ring is on. Two vias too close aren't merged when that would leave a track loose from one's ring.
- No saved field.
- Tests: `tests/trim_overlaps.rs`.

### 2026-12-24 — Improve's effort as icons

- **Quick** and **Thorough** are dials, a quarter and three quarters full (`Icon::EffortQuick`, `Icon::EffortThorough`), named in their tooltips. They stand beside the **Improve** button on a row of its own in the Connections card, under Route's (`SheetView::improve_row`), with no "Improve" label. The button takes the width of an option's name (`engine_row::NAME_W`), so the dials line up with the Options card's icons.
- No saved field.
- Tests: none new; how it looks was checked in the app.

### 2026-12-24 — Improve's result is harder to lose

- While **Improve** or **Shorten Tracks** runs, and until its board is kept or put away, the Connections card doesn't show Swaps, Nudges, Fix faulty, Sketch or Paint layer: each changes the board, which drops the result, and they stood just under **Keep**. Swaps to review, the card below, lists its swaps without their ticks for the same reason. A Swap all going keeps its Stop, and a Sketch or suggestions already there stay.
- Any other change to the drawing still drops it, but the card now says so, after whatever the change itself said (`SheetView::check_improving`, `improve_card::dropped_note`).
- Stopped, its button says **Resume** with no percent. Stopping goes back to the last board kept, so "Improving 2%" became "Resume 0%", as if work were lost.
- Route's button says "Route 2" for the connections selected, not "Route 2 selected", which was cut off.
- No saved field.
- Tests: `improve_card/tests.rs` (`an_edit_that_drops_a_better_board_says_so_after_its_own_note`, `a_save_leaves_it_running_and_an_edit_drops_it`).

### 2026-12-24 — No cost line in the Connections card

- The Connections card's "To make: ×2.5 · 3–4 days · …" line is gone (`cost_line`): it didn't say what the figures were relative to. The **Cost and lead time** card, in the Cost activity, has them with that explained.
- No saved field.
- Tests: none new; the figures' own are in `ecad-core/tests/cost.rs`.

### 2026-12-24 — The Route panel, tidied

- **Re-route … to match** is dimmed, and does nothing, while Improve or Route's list is up; it was hidden, so everything below jumped (`rematch_row`).
- A line under the **Engine** row says Route tries every engine and the other tools use the one chosen.
- A connection between two pads of one name says which is which, by face, else by place as the board is seen: "SW6.2 top → bottom" (`connections_panel::ends_text`).
- With nothing left to route the Connections card leaves out To route, Crossings and Length, all 0.
- Route, Resume and Stop have the same size of text as the buttons beside them (`candidates_card::route_button`).
- No saved field.
- Tests: `connections_panel.rs` (`pads_of_one_name_are_told_apart`), `edit_tests.rs` (`routes_are_laid_again_to_match_the_options_as_one_undo`).

### 2026-12-24 — How a run is going

- While **Route**, **Improve** or **Shorten Tracks** runs, and until what it found is kept or put away, the Connections card shows how it's going in place of a button that filled up (`sheet_view/run_progress.rs`): a bar for each stage, ticked once over (Thorough has three); a line stepping down at each new best; what's left to route, or the score once all is routed; and how long since it last got better. Improve's percent said little, as its steps are only the most it may take.
- A job notes each new best and when, its stops left out (`suggest::job::Course`, `Job::course`). A thorough run's stage says how much of its own steps it has had (`ImproveJob::stage_part`).
- Its buttons are at the right of its title, **×** first: last, it stood where **Stop** had been, and a double click lost what was found.
- It's the first step towards one Route button with options (what to route, which stage to stop after, what may change).
- No saved field.
- Tests: `run_progress.rs`, `job/improve/tests.rs`, `job/tests.rs`.

### 2026-12-24 — One Route button

- **Route** and **Improve** are one button, with three rows of icons above it (`sheet_view/route_button.rs`): **What** (open connections, selected, whole board), **Stop after** (Route, Improve, Combine) and **May change** (laid routes, pins). They're kept in `route-button.txt` (`route_choice.rs`); `improve-effort.txt` isn't read any more. Quick and Thorough are gone from the app.
- A thorough run goes Route, Improve, Combine (`improve/thorough.rs`); it was Improve, Route, Combine. `Effort::Route` and `Effort::Routed` end after the first and the second. Level in the eval over two seeds: 37 and 38 of 47 boards whole against 36 and 37, 92 and 93 connections open against 90 and 89 ([`breeding_plan.md`](breeding_plan.md), Route first).
- A run can be held to some connections and routes, or to pins as they are (`improve/scope.rs`). Connections are kept as the pads they'd join, as moves change which two pads the ratsnest draws between. With Selected, pins stay: a swap can move nets that aren't.
- Stopping after Route with nothing to take up is still Route's own job, with its ways to choose from, now folded under **Other ways**. The rest run on a copy of the board and are kept as one.
- **Lay when done** keeps what such a run finds, too.
- Improve on its own from the board given is still what the server's `improve` does unless told `thorough`.
- Found by trying it in the app: with the connections picked in the list routed, the button went on to offer the rest of their net, as a pick also lights a pad (`SheetView::selected_pad_net` leaves that pad out); and a board with no tracks had "-0" mm of them.
- No saved field.
- Tests: `route_button/tests.rs`, `route_choice.rs`, `improve/tests.rs` (`only_the_connections_and_routes_picked_are_touched`, `a_scopes_steps_count_only_what_it_may_route`, `routed_ends_after_improve_no_better_than_going_on_to_breed`), `tests/swaps.rs` (`pins_told_to_stay_do_and_the_board_is_still_improved`), `improve_card/tests.rs`.

### 2026-12-25 — Options, Actions, Connections

- The Route activity has every choice in **Options**, every button in a new **Actions** card under it (`sheet_view/route_actions.rs`), and the lists in **Connections**. What, Stop after and May change moved up into Options; Route, how a run is going, Re-route to match, Select none, Fix faulty, Swap all, Sketch, Paint layer and the line saying what came of the last one are in Actions. Actions doesn't fold, and a long list of connections no longer pushes the buttons down. A button for one swap, nudge or length stays on its row.
- **Lay when done** is a row of icons, **When done**: lay it (`Icon::LayDown`) or look first (`Icon::Eye`), still kept in `lay-when-done.txt`.
- Swap all's note shows with the other notes, so `SheetView::swap_noted` is gone.
- Route's icon is a winding track with a longer way over the top, fainter (`Icon::RouteWays`; `icons_actions::faint_shape` is the first part of an icon in a second strength), in place of `Icon::Play`. The line under the Engine row, that Route tries them all, is gone.
- The other actions are icons in one row after Route (`route_actions::action_icon`): `Icon::Rematch` and `Icon::Fix` with a count on the corner, `Icon::SwapPins`, `Icon::Pencil`, `Icon::Paint`, `Icon::SelectNone`. A pad's and the Route tool's cards keep Sketch and Paint layer in words.
- No saved field.

### 2026-12-25 — Route is an icon too

- The Route button is an icon like those after it, with how many connections it would route on its corner; its words ("Route 21", "Route board") are its tooltip's title. `candidates_card::route_button` is gone for `route_actions::action_icon`. With no words all seven actions fit in one row.
- The counts are grey, and of faulty tracks pale red (`activity_bar::count_dot`), as blue and red together drew the eye off the buttons.
- No saved field.

### 2026-12-25 — Trim and Shorten in the Actions card

- Trim Dead Copper and Shorten Tracks moved from the Edit menu to icons in the Actions card (`route_actions::tidy_icons`, `Icon::Trim`, `Icon::Shorten`), as what came of them already showed there; both are still in Cmd-K. They're there when the board has copper, or routes, for them (`can_trim`, `can_shorten`) and not while a run on a copy of the board is listed. Delete All Tracks and Vias… stays in Edit, away from a stray click.
- Eight icons fit in a row; the ninth, Select none, goes under.
- No saved field. Tests: when they're there, in `improve_card/tests.rs`.

### 2026-12-25 — Less text round the Actions buttons

- What came of the last action goes after a few seconds, 4 and a bit more per letter, from when it can first be seen (`note_fade.rs`, `SheetView::time_note`); in the details of a selected track too, which show the same note.
- With nothing to do Route is dimmed and its tooltip says why (`route_button::route_why_not`), where a line stood in its place. That some vias must stay in pads is in the tooltip of Vias in pads.
- No saved field. Tests: `route_button/tests.rs`.

### 2026-12-25 — Connections in tabs, Best of all first

- The Connections card has a tab each for Open, Lengths (when there are any), Swaps and Nudges (`connections_panel::Tab`, `segmented::tabs`), with counts; the three number boxes are a line in its heading (`routability_line`; the boxes stay above a selected footprint's details). Swap all opens the Swaps tab. A swap is one line (`swap_card::swap_text`), the rest in its tooltip.
- A long list scrolls in the card with a bar (`scroll_box.rs`), in place of "Show all". The connections are a `uniform_list`, so only the rows seen are made. The bar can't be dragged.
- Best of all is first in the Engine row (`engine::choices`) and the app's default (`route_engine::chosen`). The core's own default, for the server, the eval and tools that steer, is still Topological.
- No new saved field; `connections_all` is no longer used and written `false`. Tests: `scroll_box.rs`, `edit_tests.rs`, `route_engine.rs`.

### 2026-12-25 — Improve has its own button

- Improve is an icon after Route (`route_button::improve_button`, with Stop after's own `Icon::StopImprove`), and ⌘K's Improve routing is the same: `Effort::Quick`, the search from the board as it is with no Route before it, whatever Stop after says. It keeps to the routes selected, if any (`improve_scope`). Its run is one stage, named Improve.
- May change's pins now matters wherever Route stops, as Improve goes by it.
- The action buttons are 26 px wide, 3 apart, so nine fit in a row.
- No saved field. Tests: `route_button/tests.rs`.

### 2026-12-25 — Board colours, and keeping them when flipped

- The front copper is red and the back blue, as KiCad, LibrePCB, Eagle and most community themes have them, on a dark slate board (`settings::board`). Gold on the grey-green board had a contrast of 1.06 to 1; every copper colour now has 4 to 1 or better. Inner layers are green, violet, orange, teal, pink and olive, picked to be told apart with red-green colour blindness on boards of up to four layers. Through-hole pads and vias are gold, being on every layer.
- Red being the front's, keep-outs are pink, and refused steps, crossings and stuck routes yellow. Ghosts, sketches and a pour's outline that were dark blue are pale, to show on the dark board.
- Pours are filled in a darker shade of their layer's colour (`pour::pour_shade`), so a solid pour on both faces stays dark and the tracks between show.
- What's painted when is `render::board::coats`: by face rather than by part, as one footprint may have pads on both. The near pour used to go over the near face's pads and silkscreen. The active layer's tracks and pads are lifted over the pours, still under the near face's tracks and parts.
- Keep colours when flipped, in the Layers card and Cmd-K: the second line of `layer-look.txt` (`layer_look::LayerLook`); `CopperLook::flipped` is whether the colours are turned over, apart from `from_below`, which is where things are.
- No saved field. Tests: `render/board.rs`, `layer_look.rs`.

### 2026-12-25 — Colour themes for the board

- `board_theme.rs`: `BoardTheme` (eCad, KiCad, Altium, EasyEDA, LibrePCB, Nord) and the `BoardColours` each draws in: board, faces, inner layers, what's plated through, holes and their walls, silkscreen on each face, the other drawing layers, and how dark pours are. The other programs' are from their own defaults. What's the same in every theme (paper, keep-outs, ratsnest, marks) stays in `settings::board`.
- `CopperLook` carries the theme, so everything painted through `BoardToSheet` follows it; footprints in the library, the picker and the arrange sketch do too.
- Chosen from the Colours row of the board's settings (`sheet_view/theme_menu.rs`). Its info panel is `render/theme_sample.rs`, a small board filled and painted by the same code as a real one, so it can't differ from what's chosen.
- eCad's own vias have a dark hole, as a pale one ran into the gold ring. The back's silkscreen has its own colour, turned over with the copper's, and the far face's drawing is half as strong as the near's rather than 0.3, as it was lost under a solid pour.
- Kept in `layer-look.txt` as a `theme` line. No saved field. Tests: `board_theme.rs`, `layer_look.rs`, `render/board.rs`, `render/theme_sample.rs`.

### 2026-12-25 — The other layers in grey

- `LayerMode::Grey`, a fourth choice beside Show, Dim and Hide: the active layer is the only copper in colour. Dimmed copper had a contrast on the board of 1.1 to 1.8; grey has 1.7 to 3.2, in every theme.
- `BoardColours::quiet` gives the grey: as light as the colour is, held within a middle range, as a pure blue would be nearly black. `BoardToSheet`'s `layer_…` methods draw a layer in its colour or grey as `LayerView::greys` says; routes and suggestions being shown keep their colours. What goes through the board keeps its colour, or in a theme with none for it has the active layer's.
- Drawing revision 3 (version 3): the view's `layer_grey`, beside `layer_mode` as `"dim"`, as an app from before can't open a drawing with a mode it doesn't know. Fixture `drawing-v3-r3.json`; tests in `tests/format.rs`, `layer_view.rs`, `board_theme.rs` and `render/board.rs`.
- A drawing opens on the layer it was left on: `apply_view_state` set the active layer but not the tools', which is what `active_layer` goes by, so it opened on the top and greyed the wrong ones. Test in `edit_tests.rs`.
- The Colours menu opens beside its button. Under it, near the window's foot it moved up over the button, and a double click picked the theme it landed on; the names now pass over the second press too.

### 2026-12-25 — The Layers activity laid out as Route's, and a guide to panels

- `docs/panel-design.md`: what makes the Route panel work, as rules for the others: cards that each answer one question, a quiet name then a control on one line, strips of pictures, and hints in tooltips.
- Layers has three cards. View (`view_card.rs`): Others, Copper, From below and Colours, where a switch in the Layers heading, two check boxes and a row of the board's settings were; Others and From below are drawn as two layers, one over the other, in the theme's colours. Layers (`layers_panel.rs`): rows 22 px high as Connections', and an eye's tooltip says what ⌥-click does, for the line that stood above. Board (`board_card.rs`, from `panels.rs`): width and height on one row, and what can't be set here two quiet lines at the foot.
- `option_row` is in `cards.rs` for every panel; `segmented::drop_down` is new; `check_box` had no other use and is gone.
- No saved field: whether View and Board are open isn't kept.

### 2026-12-25 — The Pours activity laid out by the panel guide

- Four cards for one long one (`pours_panel.rs`): View, Actions, Pours (a line each) and the picked pour's settings (`pour_card.rs`), which were in the list for every pour and again in the details on the right. The details no longer have them; clicking a pour's copper opens the activity.
- Actions are icons as Route's: `Look::Off` is a faint one that can't be used, its tooltip saying why. New icons Shape it, Fill the whole board and Stitching vias; the small pictures that stood for Priority, Gap and Spokes are gone, now they have names.
- Past four layers the pour's Layer is a stepper (`segmented::stepped`): there's no room for more beside its name.
- A stitching suggestion holds only for the fills it was worked out from. It used to stay up, rings and all, after the pour's net or layer changed.
- No saved field.

### 2026-12-25 — The PCB's details laid out by the panel guide

- `details_card.rs` has the pieces: a card that folds (which are shut is `OpenCards::details_shut`, not saved), a row with a narrower name as this panel is 280 px wide, X and Y on one row, a layer picked, and the Actions card. The guide has a section on it.
- A footprint's details are in `footprint_details.rs`, from `panels.rs`: its own card, the pad picked, Actions, and last the whole board's routability, which was above them. Free or Locked is Moving, as Position is now X and Y. Numbers have no trailing zeros.
- Tracks and vias (`copper_panel.rs`): the net is in the heading, what can't be changed is at the foot, and a track's corners are a row each. Re-route, Sketch, Paint layer and a piece's Split here and Delete are icons; Re-route is faint, saying why, where the button used to go. New icons `Reroute` and `SplitTrack`.
- The same for several footprints, Arrange (on the schematic too), keep-outs, the footprint drawing tools and what they drew, and pads near holes. The drawing tools' hints are in their buttons' tooltips, so the pad tools, with nothing to set, have no card.
- No saved field.

### 2026-12-25 — eCad runs in a browser, and has its own fonts (W1)

- `make web` builds the app as WebAssembly into `build/web`, and `make serve-web` serves it. It opens a sample drawing; there are no files, menus or threads yet (W2 to W4). What each browser did is in `docs/web_plan.md`.
- Inter and JetBrains Mono are built in on every platform (`fonts.rs`), so the Mac app's text is no longer SF Pro and Menlo. Turned text uses them too, and SVG exports name them first.
- `prompt.rs` asks the app's questions in its window where there's no system dialog: the web and Linux.
- `web_time::Instant` for `std`'s, which panics in a browser, and `topo` works on one thread there.
- Found by using it: the caret read its text style while painting, when a popup's style is gone, so Cmd-K stopped the web version. It's read a step earlier now.
- CI builds the web version on Linux.
- No saved field. Tests: turned text finds every weight, and only GPUI's two font names are answered with fonts.

### 2026-12-25 — A drag no longer joins two nets

- Wires that follow a dragged part bend one at a time, so two could end up along the same column: dragging the sample's J1 made +3V and GND one net. When the drag ends, `follow/apart.rs` works out which net each following wire should be in, and lays any that touches another net a different way. If there's no other way, the drag goes back to where it began.
- A pin, label or wire dropped on a connection still joins it: only the wires that follow are laid again, not what was moved.
- The wire router keeps to the grid and the sample's labels are off it, so ways with up to two corners are tried beside the router's. The one picked is short, with few corners, clear of parts, and leaves its own net in one piece.
- Arrange, tidying the sheet and moving a part by its details get this too, as they use `Follow`. While the drag is going on the wires can still lie over each other.
- No saved field. Tests in `follow/apart/tests.rs`: J1's case, J1 dropped all round, and a pin that should join.

### 2026-12-25 — Routing runs on web workers in a browser (W4)

- The web version is built with shared memory, so GPUI runs our jobs on web workers and the page stays live, with progress and Stop as on the Mac. The site has to send two headers for it; `web/serve.py`, which `make serve-web` now uses, does.
- `ecad-core/src/threads.rs`: a `Team` shares out the work inside a job, where `std::thread::scope` was used. On a desktop that's what it still is. In a browser it claims workers started with the page (`threads/pool.rs`, `workers.rs`) and never waits for more, so work inside work can't get stuck. `threads::lock` is for locks the screen takes too, as a page's thread may not wait.
- Two things in the web's `std` made it slow, found with the browser's profiler: one lock round all memory (`allocator.rs` gives each thread its own stock), and a perfectly rounded `hypot` done in software (`hypot.rs`). A 122-connection board went from 22 s to 7 s; the Mac takes 5.4 s. The numbers are in `docs/web_plan.md`.
- The page says so if the headers are missing, and warns if the browser can only route on the page's own thread.
- The Connections list has ↔ between two parts for ⇄, which Inter hasn't got and a browser drew as a box.
- Routing on the Mac is unchanged. No saved field. Tests: `threads.rs`, `threads/pool.rs`, `allocator.rs`, `hypot.rs`.

### 2026-12-25 — The web version can be published on Cloudflare (W6, in part)

- `make site` makes `build/site` from the web build, with files named after their contents so browsers can keep them, and `make deploy-web` publishes it at `ecad.do.id.au` and checks it. It needs `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. The settings are `web/wrangler.jsonc` and `web/_headers`.
- `.github/workflows/web.yml` does the same from GitHub's Actions tab, by hand.
- First published by hand the same day, from a build made while W2 was under way. No saved field.

### 2026-12-25 — The web version keeps and opens files (W2)

- `ecad_core::disk` is `std::fs` on a desktop, and on the web a map of files (`disk/memory.rs`) that `web_page.rs` and `web/files.js` load from the browser's IndexedDB and write back. Everything the app reads or writes goes through it. A new drawing gets a file at its first autosave.
- `file_dialogs.rs` asks for every file and place to save. On the web, Open lists the drawings kept in the browser or takes a file, Save downloads a copy too, and exports download, several as a zip (`zip::archive`).
- `starter_library::update` brings the starter library in, and later a newer one, without undoing what the user has changed or deleted.
- A drawing open in two tabs shows the changed-outside bar in the second.
- The Mac app does as before. No saved field. Tests: `disk/memory.rs`, `zip.rs`, `starter_library.rs`.

### 2026-12-25 — The web version has menus, and takes text as a browser gives it (W3)

- `menus.rs` holds the menus, and `in_a_page` what a browser can do of them: no New Window, Quit or library folder, and New Drawing instead. `sheet_view/menu_button.rs` drops them down from the toolbar where there's no menu bar (web, Linux, Windows). Cmd-K leaves out the same commands and says Ctrl where that's the key.
- `sheet_view/text_input.rs`: on the web a text field gets its text from the browser, so pasting, accents and emoji work. Keys the app uses don't reach the browser too.
- `SheetView::once_saved` saves the drawing before another takes its place, and asks only if it can't.
- The pin table reads the clipboard async on every platform.
- The Mac app's menus are as before. No saved field. Tests: `menus.rs`, `text_input.rs`, `commands_index.rs`.

### 2026-12-25 — The web version is smaller, and says when it crashes (W5)

- `Cargo.toml` has a `web` profile, which `make web` builds with: all but `ecad-core` and its geometry crates are built for size. 19.5 MB, 4.3 with brotli, and routing is as fast.
- `web/index.html` shows how much has loaded, and tells a phone it needs a larger screen before sending it anything large.
- `web_page::tell_of_crashes` tells the page of a panic on any thread; `web/files.js` saves what it can, says so and offers to load again, or with a new drawing (`web_page::wants_new`).
- `threads::lock` on a page gives up after two seconds if a worker has been lost (`threads::worker_lost`), so the page can say so rather than hang.
- `wasm-opt` isn't tried yet. No saved field. Test: `threads.rs`.

### 2026-12-25 — `wasm-opt` tried on the web version, and not used

- It takes the wasm from 19.5 MB to 18.0, but what a visitor downloads grows by 2 to 3%, and routing is at best about 5% faster. The numbers are in `docs/web_plan.md`.
- `make web` is unchanged. No saved field.

### 2026-12-25 — A drawing opens fitted to the window

- Every sheet starts fitted when a drawing is opened, in a new window or the same one, rather than at its saved zoom and pan (`SheetView::open_view_state`). The page, panels and selection still come back.
- Fit, with nothing picked, now shows what's drawn on the sheet and not its border and title block (`content_area`); an empty sheet shows whole. The area is worked out when the fit begins, so editing doesn't move the view.
- Closing a library edit still goes back to the zoom you had (`apply_view_state`), and each sheet keeps its zoom while the drawing is open.
- No saved field: the zoom and pan are still saved, but not used on opening. Tests in `edit_tests.rs`: `a_drawing_opens_fitted_to_the_window`, `fitting_shows_whats_drawn_not_the_title_block`.

### 2026-12-25 — The activity bar greys nothing out

- Greyed labels looked disabled, though a click on one works and switches sides. `SheetView::activity_bar` now draws every label alike, apart from the chosen and floating ones; the tooltip still says which side one is on ("Route (on the board)").
- No saved field. No new tests: only the ink changed.

### 2026-12-25 — The Tidy and History activities are never empty

- Both only said which menu item to choose until it was chosen. Now each has its card whenever it's open.
- **Tidy** lists what tidying the sheet would change (`SheetView::tidy_card`), worked out once per change and not during a drag (`tidy_found`). Its ghosts show only while the activity is open. There's an **Annotate Parts…** button, counting the parts with no number. Cancel is gone, and kinds with nothing to do aren't listed.
- A problem's offered fix now shows before Tidy's ghosts, which would otherwise hide it.
- **History** shows the steps at once, or says there are none yet (`timeline_card`). Saved versions are listed when the card is first drawn, and afresh each time the activity is opened (`list_versions`). Done is gone.
- No saved field. Tests in `edit_tests.rs`: `the_tidy_activity_shows_its_changes_only_while_open`, `the_history_activity_has_a_card_without_the_menu`.

### 2026-12-25 — The server's exports stay in their folder

- `export`'s `name` went into the path as given, so `../x` or a full path wrote outside the server's folders. It must now be a plain name (`export::plain_name`), and each file's place is checked by `Roots::resolve`, links followed.
- **Changed:** a file that's there already is a `conflict` unless `overwrite` is sent, as with `save_as`. Nothing is written if any is refused. Over MCP, `ecad-exports/` is still written over.
- No saved field. Test in `ecad-api/tests/api.rs`: `an_export_stays_in_its_folder_and_replaces_nothing_unasked`.

### 2026-12-25 — Nothing unsaved is left without asking

- On a desktop, New, Open and Import dropped a drawing with no file, and the last second or so of edits to one with a file; Quit and closing the window did too. Now `sheet_view/leaving.rs` saves first (`all_saved`) and asks about what it can't save (`leave`), for `once_saved`, `may_close` and `quit`.
- Logging out or quitting from the Dock can't be asked about, so `autosave_all` runs then: a drawing with no file is still lost.
- Tests have a state folder of their own (`paths::state_dir`), so they never touch the user's recent list.
- No saved field. Tests: `sheet_view/leaving/tests.rs`.

### 2026-12-25 — A text-form drawing stays text however it's opened

- One opened at launch, from Finder or on the command line was compressed by its first autosave: only `load_path` looked at the form. `SheetView::new` does now.
- No saved field. Test in `file_watch/tests.rs`: `a_file_in_the_text_form_is_saved_as_text_again`.

### 2026-12-25 — Files made to use up the stack or memory are refused

- A KiCad file with lists hundreds of thousands deep ran out of stack, which ends the app or the server with no way to catch it. `kicad::parse` now stops at 200 deep.
- `gzip::decompress` stops at 256 MB, so a small file can't unpack until the memory runs out.
- No saved field. Tests in `sexpr.rs` and `gzip.rs`.

### 2026-12-25 — KiCad imports start clean and replace nothing unasked

- A schematic import kept the last drawing's routing job, history branches, tool and text form, as it reset fields by hand. New and both drawing imports now go through `SheetView::show_unsaved`, which uses `clear_for_drawing`.
- Symbols and footprints go in the library through `sheet_view/library_import.rs`: each is written in one step (`fsutil::write_atomic`), and one that would replace a different file asks first (`put_in_library`). A board's footprints are written in one step too; they're named after the board, so aren't asked about.
- No saved field. Tests: `library_import/tests.rs`, and `an_import_leaves_nothing_of_the_drawing_before_it` in `edit_tests.rs`.

### 2026-12-25 — What goes wrong is said in the window

- Failed saves, opens, exports and imports were only logged, which nobody sees from Finder. `sheet_view/messages.rs` has a bar along the bottom for them: `problem` stays until OK, `not_saved` until a save works, and `notice` (how an import went) for a few seconds.
- `problems::tell` is for where there's no window yet: starting up, a file from Finder, an export being written. The window in use shows it when it next draws.
- Exports are written in one step (`fsutil::write_atomic`).
- No saved field. Tests: `messages.rs`.

### 2026-12-25 — One nightly everywhere, and CI on every push to main

- `rust-toolchain.toml` names one day's nightly rather than whichever is newest. The Makefile and both workflows read it from there.
- `build.yml` runs on pushes to main again, checks the formatting too, and drops a run when a newer push comes.
- No saved field, no new tests.
