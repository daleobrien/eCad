---
name: gortex-src-sheet-view-5-dirs
description: "Work in the src/sheet_view +5 dirs area — 180 symbols across 20 files (66% cohesion)"
---

# src/sheet_view +5 dirs

180 symbols | 20 files | 66% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/board.rs`
- `crates/ecad-app/src/sheet_view/board_layers.rs`
- `crates/ecad-app/src/sheet_view/edit.rs`
- `crates/ecad-app/src/sheet_view/files.rs`
- `crates/ecad-app/src/sheet_view/find.rs`
- `crates/ecad-app/src/sheet_view/follow.rs`
- `crates/ecad-app/src/sheet_view/history.rs`
- `crates/ecad-app/src/sheet_view/input.rs`
- `crates/ecad-app/src/sheet_view/library.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/panels.rs`
- `crates/ecad-app/src/sheet_view/placing.rs`
- `crates/ecad-app/src/sheet_view/sheet_tabs.rs`
- `crates/ecad-app/src/sheet_view/state.rs`
- `crates/ecad-app/src/text_edit.rs`
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/geometry.rs`
- `crates/ecad-core/src/gerber/writer.rs`
- `crates/ecad-core/src/model/drawing.rs`
- `crates/ecad-core/src/primitive/edit.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/board.rs` | bp, sheet, cx, cycle_route_layer, board_contains, ... |
| `crates/ecad-app/src/sheet_view/board_layers.rs` | set_layer_count, count, cx |
| `crates/ecad-app/src/sheet_view/edit.rs` | item, cx, cx, start_edit, definition, ... |
| `crates/ecad-app/src/sheet_view/files.rs` | import_kicad_schematic, load_path, cx, path, cx |
| `crates/ecad-app/src/sheet_view/find.rs` | cx, part, point, cx, page, ... |
| `crates/ecad-app/src/sheet_view/follow.rs` | p, snap_for_wire |
| `crates/ecad-app/src/sheet_view/history.rs` | push_undo |
| `crates/ecad-app/src/sheet_view/input.rs` | ev, cx, on_mouse_move |
| `crates/ecad-app/src/sheet_view/library.rs` | toggle_folder, rel, cx |
| `crates/ecad-app/src/sheet_view/mod.rs` | Band, model_at, recorded, recorded, current, ... |
| `crates/ecad-app/src/sheet_view/panels.rs` | tab, show_inspector_tab |
| `crates/ecad-app/src/sheet_view/placing.rs` | kind, at, cx, position, cx, ... |
| `crates/ecad-app/src/sheet_view/sheet_tabs.rs` | from, cx, move_sheet, index, cx, ... |
| `crates/ecad-app/src/sheet_view/state.rs` | remember_page_view, fold_library_categories, recall_page_view |
| `crates/ecad-app/src/text_edit.rs` | insert, s |
| `crates/ecad-core/src/board.rs` | layers |
| `crates/ecad-core/src/geometry.rs` | snapped, grid |
| `crates/ecad-core/src/gerber/writer.rs` | on, clear |
| `crates/ecad-core/src/model/drawing.rs` | used_indices |
| `crates/ecad-core/src/primitive/edit.rs` | snaps_control_point, index |

## Connected Communities

- **ecad-core/src +6 dirs · new** (17 cross-edges)
- **src/sheet_view +6 dirs** (14 cross-edges)
- **ecad-core/src +2 dirs · distance** (11 cross-edges)
- **src/sheet_view +4 dirs** (10 cross-edges)
- **ecad-core/src +3 dirs · PrimitiveKind** (4 cross-edges)
- **ecad-core/src +2 dirs · Rect** (3 cross-edges)
- **src/model · rename_page** (3 cross-edges)
- **ecad-core/src · CopperLayer** (3 cross-edges)
- **ecad-core/src +3 dirs · unwrap** (3 cross-edges)
- **ecad-core/src · manufacturing** (2 cross-edges)
- **src/sheet_view · placing_move** (2 cross-edges)
- **ecad-core · LibraryLink** (2 cross-edges)
- **src/sheet_view +3 dirs · child** (2 cross-edges)
- **ecad-app/src · key** (1 cross-edges)
- **ecad-app/src · save** (1 cross-edges)
- **src/model +4 dirs** (1 cross-edges)
- **ecad-core/src · pt · geometry** (1 cross-edges)
- **ecad-core/src +2 dirs · pt** (1 cross-edges)
- **ecad-core · PinType** (1 cross-edges)
- **src/sheet_view · fit_zoom** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-41")
explore(operation:"context", task:"understand src/sheet_view +5 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
