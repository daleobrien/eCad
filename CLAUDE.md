# eCad — folder map

Rust/GPUI schematic + PCB editor (port of the Swift app). `make check` must pass
with no warnings: `cargo fmt`, `clippy -D warnings`, tests.

## Top level

- `crates/ecad-core/` — UI-free model, geometry, file formats, exports (tested)
- `crates/ecad-app/` — the GPUI app (binary `ecad`)
- `Library/` — parts library (`.ecadpart`), footprints in `Library/Footprints`
- `docs/` — user guide (`using.md`), `library.md`, port plan + progress log (`rust-port-plan.md`)
- `Resources/` — macOS bundle `Info.plist` and icon
- `eCad/`, `eCad.xcodeproj/`, `eCadTests/` — old Swift app, reference only (not built)
- `build/` — generated (`make app` → `build/eCad.app`, old Xcode output); ignore
- `Plan.md` — Swift-era feature plan

## ecad-core/src

- `model/` — the saved data: `color` (RGBA), `item` (Primitive + kinds/styles), `part` (Part, PartInfo, LibraryLink), `drawing` (Page, Drawing, ViewState)
- `primitive/` — item/part behaviour: traits `Extent` (bounds, hit distance) and `Transform` (move, rotate, mirror) in `traits.rs`; `template`, `edit` (control points), `arc`, `labels` (pins, net symbols), `part`
- `geometry.rs` — Pt, Rect, Geometry helpers
- `document.rs` — load/save, file envelope, versions, migrations
- `netlist.rs`, `wiretidy.rs` — nets, junctions; wire merging/segment maths
- `follow.rs`, `segment_drag.rs` — wiring that follows part/segment drags
- `grouping.rs`, `shape_edit.rs`, `line_style.rs`, `text_layout.rs`
- `board.rs`, `board_copper.rs`, `footprints.rs` — PCB model, connectivity/DRC
- `gerber/`, `svg.rs`, `bom.rs` — exports; `kicad/` — KiCad import
- `design_check.rs`, `pintable.rs`, `fsutil.rs` (atomic write), `gzip.rs`

## ecad-app/src

- `main.rs` — actions, menus, key bindings, window
- `sheet_view/` — the editor: `mod.rs` (state, types), `view.rs` (render),
  `input.rs` (mouse/keys), `edit.rs` (edits, commit), `panels.rs` /
  `shape_panel.rs` / `sheet_panel.rs` (right panel), `sheet_tabs.rs` (sheet tabs), `toolbar.rs` +
  `commands.rs` (toolbar UI/actions), `board.rs` (PCB), `follow.rs` (drag wiring),
  `files.rs` (open/save/export/import), `library.rs`, `dialogs.rs` (New IC),
  `find.rs`, `history.rs` (undo), `state.rs` (view/zoom), `caret.rs`
- `render/` — painting: `primitives.rs`, `labels.rs` (text), `board.rs`, `icons*.rs`, `title.rs`
- `toolbar/` — toolbar items and layouts (pure, tested)
- `text_edit.rs` (caret editing), `paths.rs`, `library_location.rs`, `recent.rs`
