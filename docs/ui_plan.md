# UI plan (U): focus, activities, palettes

The window has grown by adding cards to the right panel: one Board tab now
holds Layers, Cost, Connections (Engine, Compare, Route all, Suggest,
Sketch, Bundle, ...), Pours and more, so it scrolls a lot and some rows no
longer fit. The toolbar holds schematic and PCB tools side by side, and the
menus keep growing.

This plan splits the UI by role:

- **Focus** (schematic or board) decides which tools, activities and
  commands are offered. The schematic and the PCB share one sheet, so
  focus comes from what was clicked or selected, not from a mode switch.
- **Activities (left)**, "what am I doing": Library, Layers, Route, Check,
  Pours, ... One at a time in the left panel, each with the full height.
- **Floating palettes**: any activity can be torn off the panel and float
  over the canvas, rolled up, docked again, or parked while focus doesn't
  suit it.
- **Properties (right)**, "what is this": only the selection, short.
- **Cmd-K** reaches every action; a **mini-toolbar** next to the selection
  holds its two or three likeliest actions.

Phases are **U1–U8**. Each is one commit-sized step that leaves
`make check` passing and the app usable. Each says which model should run
it.

## Wireframes

Key: activity bar `Li` Library, `La` Layers, `Ro` Route, `Ck` Check, `Po`
Pours and keep-outs, `Va` Variants and BOM, `Co` Cost, `Hi` History.
`>` marks the open activity; lower case is greyed out (doesn't suit the
focus). `::` is a palette's grip, `[^]` tears it off, `[-]` rolls it up,
`[x]` closes it. Plain ASCII only, so the frames line up in any font.

```
1. Board focus, everything docked
+-----------------------------------------------------------------------+
| Undo Redo | Track Via Pour Keepout | Top v |(Board: Top)| 22 left     |
+---+-------------------+-----------------------------+-----------------+
| Li| :: ROUTE  [-][^]  |                             | PROPERTIES      |
| La| Engine: Topo v    |                             | Track  sw13     |
|>Ro| [Route all]       |     +----------------+      | Width  0.25 v   |
| Ck| [Suggest][Sketch] |     | Re-route Width |      | Layer  Top v    |
| Po| -- to route 22 -- |     +----------------+      | [Re-route]      |
| Va| sw13  86mm    [>] |      ========o              |                 |
| Co| sw17  62mm    [>] |                             | > Laid route    |
| Hi| sw16  34mm    [>] |                             | > Net class     |
+---+-------------------+-----------------------------+-----------------+

2. Board focus, Route and Layers torn off as floating palettes
+-----------------------------------------------------------------------+
| Undo Redo | Track Via Pour Keepout | Top v |(Board: Top)| 22 left     |
+---+-------------------------------------------------+-----------------+
| Li|                                                 | PROPERTIES      |
| La|  +-:: ROUTE ---[-][x]+   +-:: LAYERS ---[x]+    | Track  sw13     |
|>Ro|  | Engine: Topo v    |   | o Top     [eye] |    | Width  0.25 v   |
| Ck|  | [Route all]       |   | o Bottom  [eye] |    | Layer  Top v    |
| Po|  | sw13  86mm   [>]  |   +-----------------+    | [Re-route]      |
| Va|  | sw17  62mm   [>]  |                          |                 |
| Co|  +-------------------+     ========o            |                 |
| Hi|                                                 |                 |
+---+-------------------------------------------------+-----------------+

3. Schematic focus: board palettes step aside
+-----------------------------------------------------------------------+
| Undo Redo | Wire Net Label Bus Part |  (Schematic)  | 4 errors        |
+---+-------------------+-----------------------------+-----------------+
|>Li| :: LIBRARY  [^]   |        [Route] [Layers]     | PROPERTIES      |
| la| Search...         |        ^ parked tabs        | Part   U1       |
| ro| > Connectors      |                             | Value  RP2040   |
| Ck| > MCUs            |   +--U1-----+               | Footpr QFN56 v  |
| po|   RP2040          |   |         |               | [Show on board] |
| Va|   ATmega328       |   +---------+               |                 |
| Co| > Passives        |                             | > Datasheet     |
| Hi|                   |                             | > Pin swaps     |
+---+-------------------+-----------------------------+-----------------+

4. Cmd-K: every action, filtered by focus
+---------------------------------------------------------------------+
|            +------------------------------------------+             |
|            | > rou                                    |             |
|            |------------------------------------------|             |
|            | Route all            Route    Board      |             |
|            | Re-route selection   Route    Cmd-R      |             |
|            | Show Route palette   Palette             |             |
|            | Rough layout         Tools    (schematic)|             |
|            +------------------------------------------+             |
+---------------------------------------------------------------------+

5. A palette and its states
   expanded                 rolled up            parked tab
  +-:: ROUTE ---[-][^][x]+  +-:: ROUTE --[+]+    [Route 22]
  | ...                  |  +---------------+
  +----------------------+
```

## Design

### Focus

```rust
// crates/ecad-app/src/focus.rs (pure, tested)
pub(crate) enum Focus { Schematic, Board }
```

- Today `SheetView::toolbar_context` (`sheet_view/commands.rs`) and
  `clicked_tab` (`sheet_view/panels.rs`) each work out "on the board" from
  `routing`, `pour_drawing`, `placing_via`, `draft_tool`,
  `board_selection` and `in_pcb`. U1 moves that into one
  `SheetView::focus()` and makes both use it, so `ToolbarContext` follows
  `Focus` (`Pcb` = `Board`).
- Focus changes three things together: the toolbar's tools (the existing
  per-context layouts), which activities are live, and what Cmd-K lists
  first.
- A chip in the toolbar shows it: `(Board: Top)` with the active layer, or
  `(Schematic)`. Clicking it toggles focus by hand (sets `in_pcb`, clears
  the other side's selection only if it must).
- With no board in the drawing, focus is always `Schematic` and the chip
  is hidden.

### Activities

An activity is a named panel with a body that renders like today's cards.

```rust
// crates/ecad-app/src/activity.rs (pure, tested)
pub(crate) enum Activity {
    Library, Layers, Route, Check, Pours, Tidy,
    Variants, Cost, Changes, Calculators, History,
}
impl Activity {
    pub fn id(self) -> &'static str;          // "route", saved in layouts
    pub fn name(self) -> &'static str;        // "Route"
    pub fn short(self) -> &'static str;       // "Ro", activity bar label
    pub fn suits(self, focus: Focus) -> bool; // live for this focus
}
pub(crate) const ALL: &[Activity] = ...;      // activity bar order
```

Where today's cards go (the rest of each card's code stays where it is;
only its caller moves):

| Activity | Cards today | Suits |
|---|---|---|
| Library | the left library panel | both |
| Layers | board settings, layer list, `board_settings` | Board |
| Route | `connections_card` (Engine, Compare, Route all, Suggest, Sketch, Bundle, Congestion, New router, Swaps, Nudges, Lengths) | Board |
| Check | the Check tab (`check_panel`), `rules_card`, waivers | both |
| Pours | `pours_card`, keep-out card | Board |
| Tidy | `tidy_card`, `annotate_card`, arrange | Schematic |
| Variants | `variants_card`, BOM | both |
| Cost | `cost_card`, DFM | Board |
| Changes | `compare_card` (File > Compare With...) | both |
| Calculators | `calculator_card` | both |
| History | `timeline_card` | both |

The activity bar shows a badge where one helps: Check's error count,
Route's connections left, Changes' count. The status pill stays, smaller.

### Properties

The right panel shows only the selection: part details, pin table,
`net_card`, footprint and notch rows, `part_swaps_card`,
`part_variant_card`, `block_card`, `replace_card`, interfaces, datasheet,
a track's routing buttons, a keep-out's or pour's fields.

- Key fields first; the rest in folded groups (`fold_heading`) whose open
  state is remembered per group.
- Nothing selected: a summary of the sheet (and the board, if there is
  one): size, layers, counts, with links to the activities that edit them.
- A part selected in one view gets "Show on board" / "Show in schematic".
- `RightTab` (Details/Check/Board) goes away: Check and Board become
  activities.

### Palettes

Any activity can be in one of four places:

| State | Where | How it gets there |
|---|---|---|
| Docked | the left panel (one at a time) | clicking it in the activity bar |
| Floating | over the canvas, at a saved position and size | `[^]`, or dragging its header off the panel |
| Rolled up | floating, title bar only | `[-]`; `[+]` opens it again |
| Parked | a small tab at the canvas's top edge | automatic when focus stops suiting it; clicking the tab brings it back for now |

- Dropping a floating palette on the left panel docks it again; `[x]`
  closes it (it stays in the activity bar).
- Palettes float **inside the main window** (an overlay above the canvas,
  below menus and dialogs). Separate OS windows for a second screen are
  later, not in this plan.
- A palette is kept on screen when the window shrinks (clamped, never lost
  off an edge).
- Several palettes may float at once; clicking one raises it.

The layout is the user's, never saved in a drawing. It's kept per focus in
the [state folder](../crates/ecad-app/src/paths.rs), the same way
`engine.txt` and `toolbar-<context>.txt` are:
`workspace-schematic.txt` and `workspace-board.txt`, one line per
activity that isn't plain docked, e.g.

```
docked route
float layers 820 140 220 180
rolled check 40 400 260 300
```

A missing or unreadable file means the default (everything docked, the
left panel on Library).

### Cmd-K

A command palette over the canvas: type to filter, arrows and Return to
run, Escape to close.

- Its list is a registry of commands: every menu action, every activity
  ("Show Route palette"), and the buttons of the activities that matter
  (Route all, Suggest, Run Design Check, Add pour, ...).
- Each command has a name, a group, an optional shortcut, and which focus
  it suits. Ones that suit the focus come first; ones that don't run
  anyway if picked, switching focus first.
- Fuzzy match on name and group; the last few commands run are listed
  first on an empty query.
- Menus shrink to eCad, File, Edit, View, Help. Export moves under File,
  Tools' items become commands (and stay reachable from their activities).

### Mini-toolbar

A small row of two or three buttons floating just above the selection,
kept clear of it and on screen. What it holds follows the selection:

| Selection | Buttons |
|---|---|
| A laid track | Re-route, Width, Delete |
| A pad or ratsnest line | Route, Tab |
| A part on the board | Rotate, Flip, Show in schematic |
| A part in the schematic | Rotate, Replace, Show on board |
| A wire | Net name, Delete |

It hides while dragging and while a tool is active. It shows even when
Properties has the same buttons, because it is closer to the pointer. A
View menu item turns it off.

## Phases

### U1: one focus

*Recommended model: Sonnet.*

*Done 2026-12-12: `focus.rs` as planned. `clicked_tab` is left alone: it looks at `in_pcb` only, so using `focus()` would change what it returns with no board. The chip sits at the right end, before the routing status, because the layer picker is only in the PCB layout and the chip shows in both. Clicking to Schematic puts away routing, pour, via and footprint tools and the board selection, as Escape would.*

- [x] Add `crates/ecad-app/src/focus.rs` with `Focus` and a pure
  `fn focus_from(state: FocusInputs) -> Focus` taking the six flags and
  whether there's a board; `SheetView::focus()` builds the inputs.
- [x] `toolbar_context` and `clicked_tab` use `focus()`; no behaviour
  change.
- [x] The focus chip in the toolbar (right of the layer picker): text as
  above, click toggles; hidden with no board.
- [x] Tests: each flag alone gives `Board`; none gives `Schematic`; no
  board always gives `Schematic`.
- [x] Check by hand: click the schematic then the board; the chip and the
  toolbar follow, and the chip toggles back.

### U2: Properties, selection only

*Recommended model: Opus* (deciding, card by card, what is property and
what is activity takes judgement; keep every control reachable).

*Done 2026-12-12: `activity.rs` (the enum, `id`, `name`, `short`, `suits`, `ALL`, tests) came forward from U3. `properties_panel(side: Focus, cx)` takes the side, so the Details tab keeps the schematic's selection and the Board tab the board's whatever the focus; U3 passes `focus()`. `activity_body` wraps `activity_card`, which gives `None` where an activity has nothing now, so the old tabs stack only what was there. Properties: part details, several parts' details (with Arrange folded at their foot: it acts on the selection, so it stays there), shape and group details, `net_card`, `block_card`, `part_variant_card`, `part_swaps_card`, footprint and notch rows, placement fields, pad details and routing, track and via details, a picked pour's or keep-out's card, drafts and the footprint tool's settings, the routability strip while footprints are picked, Find and Replace and the pin table (both take the panel over, as before), and with nothing picked the sheet's details or a footprint being edited. Activities: Layers = Board heading + `board_settings` (+ the Layers card in `activity_body`; the Board tab still pins it on top), Cost = `cost_card`, Route = `connections_card` + `swapped_card`, Pours = `pours_card`, Check = `rules_card` (the Check tab stays as is: it needs the report worked out while rendering), Tidy = `annotate_card` else `tidy_card` (still taking Details over while open), Variants = `variants_card`, Changes = `compare_card`, History = `timeline_card`, Calculators = `calculator_card` for the one selected part (it's per part: mixed, kept in the activity), Library = a line pointing at the left panel. Details keeps History and Changes above the properties and Variants, Swaps to review and Calculator below, as before; the one visible move is the Calculator card, now after the part's Variant and Pin swaps cards rather than before. Nothing selected adds a quiet summary (parts on the sheet, nets; board size, layers, tracks, vias) under Sheet Details and at the top of the Board tab. Folded groups already remember open or closed per group (a flag each, kept in the view state), so nothing new was needed.*

- [x] Split `inspector_panel` and `board_panel` (`sheet_view/panels.rs`)
  into `properties_panel` (selection cards as listed above) and per-
  activity bodies `fn activity_body(&mut self, a: Activity, cx) ->
  AnyElement`, each calling today's card functions unchanged.
- [x] Until U3 lands, the old tabs stay: Details shows `properties_panel`;
  Board shows the board activities' bodies stacked as now.
- [x] Nothing selected: the summary.
- [x] Folded groups remember open/closed per group (in memory is enough).
- [x] Tests: none for rendering; keep every existing test passing.
- [x] Check by hand: select a part, a track, a pour, nothing; every
  control that was there is still reachable.

### U3: the activity bar and left panel

*Recommended model: Sonnet.*

*Done 2026-12-12: `activity_bar.rs` draws the bar (36 px, two-letter buttons with tooltips, the chosen one lit, greyed when the focus doesn't suit, badges: Check's errors, Route's connections to route) and the left panel (`:: NAME [–][↑]`, the two buttons drawn but inert with "coming" tooltips, body scrolling; the library keeps its own header and scrolling rows). `show_library` is now `show_left`; the bar's pure click logic is `activity::bar_click` / `switch_for`. The library is `library_body` (Library activity), Check's list `check_content` plus the rules card (Check activity); `RightTab`, `show_inspector_tab`, `clicked_tab`, `inspector_panel`, `board_panel` and its Layers pin are gone, the right panel is `properties_panel(focus())`. Call sites: clicks, drags and tools on the board and sheet (board_input, draft, pour_tool, keepout_tool, nudge_drag, input, block_card, Find and Replace, pin table) show Properties; Add Pour, Tidy Sheet, Annotate, Compare With, History, the status pill and the toolbar's Layers, PCB Settings and Check buttons open Pours, Tidy, Changes, History, Check and Layers; the Check list's "Show connections" opens Route (switching focus). Arrange's ghosts follow the focus. Deviations: the saved view state keeps its old `inspector_tab` field (no format change): Check saves as Check, Layers/Route/Pours/Cost as Board, the rest as Details; loading maps Check to Check, Board/Layers to Layers and Details/Title to Library, and `show_inspector` is still Properties. Layers' card no longer pins above the board's other cards. "Swaps to review" for the schematic is only in Route (board focus); Variants and Calculators are in their activities, not under the sheet's details. The toolbar's Library and Inspector buttons are now "Left Panel" and "Properties".*

- [x] `crates/ecad-app/src/activity.rs` as in the design, with tests:
  ids unique, every activity in `ALL`, `suits` as in the table.
- [x] A narrow activity bar at the window's left edge; the left panel
  shows the chosen activity's body under its title row (`:: NAME [-][^]`,
  the buttons inert until U4).
- [x] The library moves into the Library activity; `show_library` becomes
  "left panel shown".
- [x] Activities that don't suit the focus are greyed in the bar; choosing
  one switches focus.
- [x] Badges: Check errors, Route connections left.
- [x] `RightTab` and the right panel's tabs are removed; every
  `show_inspector_tab(RightTab::Board | Check)` call opens the matching
  activity instead (`sheet_view/board_input.rs`, `check_panel.rs`,
  `check_status.rs`, `block_card.rs`, `annotate_panel.rs`,
  `arrange_panel.rs`, `commands.rs`).
- [ ] Check by hand: every activity opens and works; clicking a Design
  Check error still shows it; the status pill opens Check.
  *Checked 2026-12-12 on a copy of the 36Keys board, U1–U3 together. Fixed
  what it found: the left panel widened to 300 px (`LEFT_PANEL_WIDTH`) with
  the Route card's rows wrapping and Check's titles wrapping; badges sit
  under their labels; the toolbar's tools give way so the focus chip and
  status always show; the board's empty Properties has a heading and a
  hint; an activity restored on launch brings its focus. Not tried yet: an
  issue's Show, and the status pill opening Check.*

### U4: floating palettes

*Recommended model: Opus* (drag, drop and layering in GPUI).

*Done 2026-12-12: `palettes.rs` as planned, with its own small `Rect` (window pixels) and `Parked(Rect)` keeping the rect it will come back to (the text form writes `parked route x y w h`); besides the listed operations it has `float_at` (tearing off at the pointer), `show` (raise and unroll), `move_to`, `resize` (no smaller than 180 × 100), `hit` and `back_to_front`. `to_text` writes only the activities not docked, front first; `from_text` accepts `docked <id>` and skips unknown activities, bad numbers and repeats. `sheet_view/palette_view.rs` draws the palettes as the window's last child, so above the panels, toolbar and sheet tabs, while menus and popups (deferred) stay above them. A palette's header is `:: NAME [–][↓][×]` (`+` when rolled up); its body is `activity_body` (Library's `library_body`), scrolling, with a resize corner. While a header, corner or the docked title row is dragged, a sheet over the whole window takes the pointer; release over the activity bar or left panel (even while the panel is hidden) docks the palette and shows it there. Decisions: when the panel's activity floats, the panel goes away (`left_shown()` is `show_left` and the chosen activity docked; insets and hit-testing use it); the toolbar's left-panel button then opens the first docked activity. In the docked title row `–` hides the panel, since a docked panel has nothing to roll up to. A floating activity's bar button is outlined in the accent colour; clicking it, or anything that opens that activity (`open_activity`: the status pill, Add Pour, the footprint picker...), raises and unrolls the palette instead of docking it. Closing docks it without showing it. Palettes `occlude` the canvas, and `in_chrome` counts them too; a canvas drag that runs over a palette still gets its moves and release (the palette passes them on). They are clamped on every render, so a shrinking window keeps each title bar reachable (60 px of it inside, never above the toolbar). Hiding or showing the panel refits the view, as the panel button always has; tearing off and docking don't, and also end a fitted view (`hold_view`), so the drawing stays still on screen rather than refitting into the new space.*

- [x] A pure `crates/ecad-app/src/palettes.rs`: `Place { Docked,
  Floating(Rect), Rolled(Rect), Parked }`, `Palettes` (a place per
  activity, the front-to-back order) with `tear_off`, `dock`, `roll`,
  `close`, `raise`, `drop_at(point, panel_rect)`, `clamp(window)`, and
  `to_text` / `from_text` in the format above. Tests for each, including a
  round trip and a bad line ignored.
- [x] Render floating and rolled palettes as an overlay above the canvas:
  header with grip and buttons, body = `activity_body`, a resize corner.
- [x] Dragging the header moves it; dropping over the left panel docks it.
  `[^]` floats a docked one beside the panel.
- [x] Canvas input ignores clicks that land on a palette.
- [ ] Check by hand: tear off Route and Layers, route from the floating
  Route palette, roll it up, dock it again, shrink the window.

### U5: parking and remembered layouts

*Recommended model: Sonnet.*

*Done 2026-12-12: `Place::Parked` is now `Parked { rect, rolled }`, so a rolled-up palette comes back rolled up; the text form is `parked <id> x y w h` and `parked-rolled <id> x y w h` (the U4 `parked` line still reads). `Palettes::apply_focus` parks floating and rolled palettes whose activity doesn't suit the focus and returns parked ones that do; `unpark` (a tab click) makes one Floating again, raised and rolled down, without touching the focus, and the next `apply_focus` that doesn't suit it parks it again. Docked activities never park: the left panel's activity stays as it is even if it doesn't suit the new focus. The view keeps `workspace_focus` (none before the first render) and `workspace_kept` (the layout as last written); each render `sync_workspace` compares `focus()` with it. On a change it writes the layout to the old focus's file, reads the new focus's file if there is one (it already holds the other side's palettes parked), then runs `apply_focus` anyway so a file that disagrees is put right; with no file the current palettes just park or return. The first render reads the starting focus's file. `keep_workspace` runs after `clamp_palettes` and writes the current focus's file whenever the layout differs from the last one written, but never while a palette is being dragged, so a move or resize writes once, at its end; tear-off, roll, dock, close, raise, tab click and clamping all go through it. `workspace.rs` mirrors `route_engine.rs` (`load` gives `None` for a missing or unreadable file, `save` ignores failures). Tabs are drawn by `palette_view.rs` in a row just below the toolbar after the activity bar and left panel (dashed outline, name and Check/Route badge count); `over_palette`, so `in_chrome`, counts them, and they occlude the canvas. A parked activity's bar button has a dashed dim outline; clicking it, or anything that opens the activity (`open_activity`), unparks it (the bar click also hands the focus over, as for a floating one). Loaded layouts are clamped by the existing per-render clamp. `Activity::id` and the palettes' U5 dead_code allows are gone.*
  *Fixed after a hand check: a focus change replaced the whole layout with the other focus's file, so the side being left was dropped instead of parked (no tabs). Now `Palettes::entering` takes only the activities that belong solely to the new side from its file and keeps the rest as they are, so the side being left parks and a palette for both sides stays put.*

- [x] `Palettes::apply_focus(focus)`: floating palettes that don't suit
  park; parked ones that do come back to where they were. Tests.
- [x] Parked tabs along the canvas's top edge; clicking one shows the
  palette until focus changes again.
- [x] Load and save `workspace-<focus>.txt` (on change, like `engine.txt`);
  switching focus switches layout.
- [ ] Check by hand: float Route, click into the schematic (it parks),
  back to the board (it returns where it was); quit and reopen (kept).

### U6: Cmd-K

*Recommended model: Sonnet.*

*Done 2026-12-12: `commands_index.rs` (pure, tested) holds `Command { id, name, group, shortcut, suits }` with `Suits { Both, Schematic, Board }`, the `COMMANDS` registry (55 commands: File 16, Edit 5, View 6, Tools 10, Activity 11, Route 5, Check 1, Pours 1) and `matches(query, focus, recent)`: ranked name prefix, word start, letters in the name, letters in the group, letters in group and name together; ties go to commands that suit the focus, then by name; an empty query lists `recent` (latest first) then the rest, suiting ones first. Also `remember` and the recent list's text form. `sheet_view/command_palette.rs` maps id to what runs (`run_for`, tested to cover every command): menu commands dispatch the same gpui action with `window.dispatch_action`, activities (and Run Design Check, which opens Check; the check itself is live) call `show_activity`, the toolbar's own buttons (left panel, Properties, Draw pour outline) call `perform`, and the activity buttons (Route all, Suggest, Compare, Sketch, Paint layer, Switch Focus) call the same methods as the buttons (`route_all` is new: the Connections card's closure, named). A command that doesn't suit the focus calls `toggle_focus` first (activities use `show_activity`'s own switch); a Board command does nothing on a drawing with no board. The overlay is a deferred (priority 2) clear sheet with the panel on it, 520 px wide below the toolbar, up to 12 rows (name, group with "other side" when it'll switch focus, shortcut); typing uses the library search's `TextEdit` approach, with `on_key` handing every key to it first while open. The last 8 commands run are kept in `recent-commands.txt` in the state folder. Menus are now eCad, File (Export already a submenu), Edit, View. After review, items that had no other home went back into menus: the KiCad imports to a new File ▸ Import submenu, New Part from Pin Table… and Upgrade Files… to File, Annotate Parts…, Tidy Sheet…, Route Tracks, Add Copper Pour and Draw Keep-out Area to Edit. New actions: `CommandPalette` (bound to ⌘K), `ZoomIn`, `ZoomOut`, `ZoomToFit`, `ToggleLeftPanel`, `ToggleProperties`, for View. Deviations: there is no Help menu, because the app has no help item to put in it (nothing opens docs/using.md today); "Add pour" is the existing Tools command Add Copper Pour (the Pours button on the card adds the same pour) and "Draw pour outline" is the toolbar's Pour tool; Export items are named "Export BOM (CSV)" etc. because the submenu's name is lost in the list; Open Recent isn't a command (its entries change). The Tools menu's items are all commands (group "Tools") and still in their activities or toolbars; none is lost, and no key binding pointed at it.*

- [x] A pure `crates/ecad-app/src/commands_index.rs`: `Command { id, name,
  group, shortcut, suits }`, the registry, and `fn matches(query, focus,
  recent) -> Vec<&Command>` (fuzzy, focus first, recent on empty). Tests.
- [x] Fill it from the menu actions in `main.rs` (`menus()`), the
  activities, and the activity buttons listed in the design; each runs
  what its button or menu item runs now.
- [x] The palette overlay, Cmd-K to open; keys as in the design.
- [x] Trim the menus to eCad, File (with Export), Edit, View, Help; every
  removed item must be a command. Update key bindings that pointed at
  removed menus only if they break.
- [ ] Check by hand: run Route all, Run Design Check, Show Layers palette
  from Cmd-K, in each focus.

### U7: the mini-toolbar

*Recommended model: Sonnet.*

*Done 2026-12-12: `mini_toolbar.rs` (pure, tested) has `SelectionKind` (None, Track, PadOrRatsnest, BoardPart, SchematicPart, Wire), `MiniAction`, `mini_actions(kind)` as the table, `place` (centred above the selection, below it if no room above, clamped to the canvas area) and the on/off choice in `mini-toolbar.txt` (default on). `sheet_view/mini_toolbar_view.rs` works out the kind from the selection on the focused side (a picked pad wins over its footprint; a lone track; a lone footprint; on the schematic a lone part with details, or a lone wire; anything else shows nothing), draws the row as an absolute overlay after the palettes, and counts in `in_chrome` through `over_mini_toolbar`. Buttons run: Re-route = Properties' Re-route (`reroute_track`; left out when the track can't be re-routed); Width = Properties open and the track's Width box in edit; Delete = the Delete key (`delete_board_selection` / `delete_selection`); Route = the Connections card's Route on the connections from the pad (a note says if none are left); Tab = `start_route_at` the pad then `accept_topo`, which is what Tab does while routing (routing stays on, so the row hides); Rotate = R / the toolbar's Rotate; Flip = the toolbar's Other Side; Replace = Edit ▸ Find and Replace (`start_replace`); Net name = Properties open and the net card's name box in edit; Show in schematic = `reveal` on the footprint's part (other sheet too, centred, selected); Show on board = select the part's footprint on the board's sheet and centre it. Hides while a sheet, board or palette drag is on, with routing, pour or keep-out drawing, via placing, a footprint tool, Sketch or Paint, wires, no-connect, placing a shape or pan on, a routing job running, a library edit open, Cmd-K open, the selection out of the canvas, or the mini-toolbar off. View ▸ Show or Hide Mini-toolbar and the Cmd-K command `toggle-mini-toolbar` flip it. Deviations: there's no selectable ratsnest line, so "a pad or ratsnest line" is a picked pad (what clicking a connection row picks); Replace opens the one replace there is (the whole drawing's Find and Replace), as there's no per-part replace; Width opens a typed box in Properties, not a chooser; the track kind covers hand-drawn tracks too, with Re-route only if the track can be re-laid.*

- [x] A pure `fn mini_actions(selection summary) -> Vec<MiniAction>` per
  the table; tests.
- [x] Draw it above the selection's bounds in screen space, clamped to the
  canvas, hidden while dragging or with a tool active.
- [x] A View menu item (and command) to turn it off, remembered in the
  state folder.
- [ ] Check by hand: select each kind in the table; the buttons work.

### U8: docs

*Recommended model: Haiku.*

*Done 2026-12-12: `using.md` rewritten for the window: the focus chip and how focus is decided, the activities and the cards each holds (under Panels and activities), floating and parked palettes, Properties, Cmd-K and the mini-toolbar. Stale names (right panel, Details, sidebar, Tools menu) changed; the feature paragraphs are kept in their sections. Stage 9 ticked in `roadmap.md`. `CLAUDE.md` already listed the new files and panels' role, so it is unchanged. U1–U7 each had a progress entry; U8 adds its own.*

- [x] `docs/using.md`: rewrite the window tour (focus, activities,
  palettes, Properties, Cmd-K, mini-toolbar); move each card's text under
  its activity. Keep the existing per-feature paragraphs.
- [x] `docs/roadmap.md`: tick Stage 9.
- [x] `CLAUDE.md`: `focus.rs`, `activity.rs`, `palettes.rs`,
  `commands_index.rs` in the `ecad-app/src` map; panels' new roles.
- [x] A progress log entry in `docs/rust-port-plan.md` per phase (each
  phase adds its own; U8 checks they're there).

## Later

- Palettes as separate OS windows (a second screen).
- User-made activities: pin any card into a custom palette.
- A bottom dock for wide tables (Check results, Compare candidates) if the
  left panel proves too narrow for them.
- Customisable activity bar order, like the toolbar's.
