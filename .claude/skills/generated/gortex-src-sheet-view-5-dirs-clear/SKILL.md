---
name: gortex-src-sheet-view-5-dirs-clear
description: "Work in the src/sheet_view +5 dirs · clear area — 344 symbols across 25 files (73% cohesion)"
---

# src/sheet_view +5 dirs · clear

344 symbols | 25 files | 73% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/library_location.rs`
- `crates/ecad-app/src/sheet_view/board.rs`
- `crates/ecad-app/src/sheet_view/board_layers.rs`
- `crates/ecad-app/src/sheet_view/commands.rs`
- `crates/ecad-app/src/sheet_view/dialogs.rs`
- `crates/ecad-app/src/sheet_view/edit.rs`
- `crates/ecad-app/src/sheet_view/files.rs`
- `crates/ecad-app/src/sheet_view/find.rs`
- `crates/ecad-app/src/sheet_view/follow.rs`
- `crates/ecad-app/src/sheet_view/history.rs`
- `crates/ecad-app/src/sheet_view/input.rs`
- `crates/ecad-app/src/sheet_view/library.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/placing.rs`
- `crates/ecad-app/src/sheet_view/shape_panel.rs`
- `crates/ecad-app/src/sheet_view/sheet_tabs.rs`
- `crates/ecad-app/src/sheet_view/state.rs`
- `crates/ecad-app/src/text_edit.rs`
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/geometry.rs`
- `crates/ecad-core/src/gerber/writer.rs`
- `crates/ecad-core/src/model/drawing.rs`
- `crates/ecad-core/src/primitive/edit.rs`
- `crates/ecad-core/src/primitive/part.rs`
- `crates/ecad-core/src/primitive/transform.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/library_location.rs` | library_root |
| `crates/ecad-app/src/sheet_view/board.rs` | bottom, step_route_layer, toggle_routing, cx, resize_board, ... |
| `crates/ecad-app/src/sheet_view/board_layers.rs` | set_layer_count, cx, count |
| `crates/ecad-app/src/sheet_view/commands.rs` | explode_selection, group_selection |
| `crates/ecad-app/src/sheet_view/dialogs.rs` | pin_dialog_key, window, open_pin_dialog, ev, cx, ... |
| `crates/ecad-app/src/sheet_view/edit.rs` | width, cx, toggle_fill, copy, item, ... |
| `crates/ecad-app/src/sheet_view/files.rs` | cx, cx, cx, import_kicad_footprint, path, ... |
| `crates/ecad-app/src/sheet_view/find.rs` | reveal, index, point, page, cx, ... |
| `crates/ecad-app/src/sheet_view/follow.rs` | snap_for_wire, drag_selection, p, d, begin_follow, ... |
| `crates/ecad-app/src/sheet_view/history.rs` | push_undo |
| `crates/ecad-app/src/sheet_view/input.rs` | cx, on_key, ev, cx, ev, ... |
| `crates/ecad-app/src/sheet_view/library.rs` | cx, rel, toggle_folder |
| `crates/ecad-app/src/sheet_view/mod.rs` | 0, Field, p, part, Description, ... |
| `crates/ecad-app/src/sheet_view/placing.rs` | at, cx, kind, place_at |
| `crates/ecad-app/src/sheet_view/shape_panel.rs` | part, part, style, start_shape_edit, cx, ... |
| `crates/ecad-app/src/sheet_view/sheet_tabs.rs` | start_page_rename, cx, delete_sheet, index, cx, ... |
| `crates/ecad-app/src/sheet_view/state.rs` | recall_page_view, fold_library_categories, capture_view, remember_page_view, current_page_view, ... |
| `crates/ecad-app/src/text_edit.rs` | text, s, insert, new, into_text |
| `crates/ecad-core/src/board.rs` | layers |
| `crates/ecad-core/src/geometry.rs` | snapped, grid |
| `crates/ecad-core/src/gerber/writer.rs` | clear, on |
| `crates/ecad-core/src/model/drawing.rs` | parts, used_indices, number_parts, used |
| `crates/ecad-core/src/primitive/edit.rs` | index, snaps_control_point |
| `crates/ecad-core/src/primitive/part.rs` | shows_pin_names, set_pin_names, sync_labels, visible |
| `crates/ecad-core/src/primitive/transform.rs` | move_by, d, mirror, about_x |

## Connected Communities

- **ecad-core/src +6 dirs · new** (35 cross-edges)
- **ecad-core/src +6 dirs · len** (19 cross-edges)
- **ecad-core/src +2 dirs · distance** (13 cross-edges)
- **src/sheet_view +5 dirs · child** (13 cross-edges)
- **ecad-core/src +2 dirs · Rect** (9 cross-edges)
- **src/sheet_view +2 dirs · ToolbarItem** (6 cross-edges)
- **src/model · rename_page** (4 cross-edges)
- **ecad-core/src +4 dirs** (4 cross-edges)
- **ecad-core/src · CopperLayer** (3 cross-edges)
- **ecad-app/src · TitleField** (3 cross-edges)
- **ecad-app/src · key** (2 cross-edges)
- **ecad-core/src · manufacturing** (2 cross-edges)
- **ecad-core · LibraryLink** (2 cross-edges)
- **ecad-core/src · page** (2 cross-edges)
- **src/primitive +3 dirs** (2 cross-edges)
- **src/sheet_view · placing_move** (2 cross-edges)
- **ecad-core · resistor** (1 cross-edges)
- **ecad-core/src +3 dirs** (1 cross-edges)
- **src/sheet_view · collect_parts** (1 cross-edges)
- **src/sheet_view +1 dirs · run_find** (1 cross-edges)
- **ecad-core · PinType** (1 cross-edges)
- **ecad-app/src · save** (1 cross-edges)
- **ecad-core/src +2 dirs · run** (1 cross-edges)
- **ecad-core/src · ShapeField** (1 cross-edges)
- **src/primitive +2 dirs** (1 cross-edges)
- **src/sheet_view · model_at_screen** (1 cross-edges)
- **ecad-core · parse_reference** (1 cross-edges)
- **src/primitive · pin_label_boxes** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-32")
explore(operation:"context", task:"understand src/sheet_view +5 dirs · clear", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
