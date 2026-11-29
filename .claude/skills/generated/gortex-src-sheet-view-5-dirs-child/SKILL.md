---
name: gortex-src-sheet-view-5-dirs-child
description: "Work in the src/sheet_view +5 dirs · child area — 243 symbols across 25 files (78% cohesion)"
---

# src/sheet_view +5 dirs · child

243 symbols | 25 files | 78% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/board.rs`
- `crates/ecad-app/src/sheet_view/board_layers.rs`
- `crates/ecad-app/src/sheet_view/caret.rs`
- `crates/ecad-app/src/sheet_view/dialogs.rs`
- `crates/ecad-app/src/sheet_view/edit.rs`
- `crates/ecad-app/src/sheet_view/follow.rs`
- `crates/ecad-app/src/sheet_view/input.rs`
- `crates/ecad-app/src/sheet_view/library.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/panels.rs`
- `crates/ecad-app/src/sheet_view/placing.rs`
- `crates/ecad-app/src/sheet_view/shape_panel.rs`
- `crates/ecad-app/src/sheet_view/sheet_panel.rs`
- `crates/ecad-app/src/sheet_view/sheet_tabs.rs`
- `crates/ecad-app/src/sheet_view/toolbar.rs`
- `crates/ecad-app/src/sheet_view/view.rs`
- `crates/ecad-app/src/text_edit.rs`
- `crates/ecad-core/src/kicad/footprint.rs`
- `crates/ecad-core/src/kicad/mod.rs`
- `crates/ecad-core/src/kicad/schematic.rs`
- `crates/ecad-core/src/kicad/sexpr.rs`
- `crates/ecad-core/src/kicad/symbol.rs`
- `crates/ecad-core/src/line_style.rs`
- `crates/ecad-core/src/model/part.rs`
- `crates/ecad-core/src/primitive/labels.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/board.rs` | cx, board_mouse_up |
| `crates/ecad-app/src/sheet_view/board_layers.rs` | board, layers_row, cx |
| `crates/ecad-app/src/sheet_view/caret.rs` | caret_on, target, cx, before, after, ... |
| `crates/ecad-app/src/sheet_view/dialogs.rs` | pin_dialog, cx |
| `crates/ecad-app/src/sheet_view/edit.rs` | style, cx, set_ink_style |
| `crates/ecad-app/src/sheet_view/follow.rs` | finish_follow |
| `crates/ecad-app/src/sheet_view/input.rs` | on_mouse_up, window, cx, cx, ev, ... |
| `crates/ecad-app/src/sheet_view/library.rs` | folder_rows, new, part_names_drop_the_extension_and_folders, rel, depth, ... |
| `crates/ecad-app/src/sheet_view/mod.rs` | p, _cx, cx, render, hit_test, ... |
| `crates/ecad-app/src/sheet_view/panels.rs` | cx, inspector_panel, check_panel, cx, cx, ... |
| `crates/ecad-app/src/sheet_view/placing.rs` | placing_preview, cx, position, placing_click |
| `crates/ecad-app/src/sheet_view/shape_panel.rs` | item, section, symbol_button, title, style, ... |
| `crates/ecad-app/src/sheet_view/sheet_panel.rs` | sheet_details, cx |
| `crates/ecad-app/src/sheet_view/sheet_tabs.rs` | tab_menu, sheet_tabs, cx, cx, index |
| `crates/ecad-app/src/sheet_view/toolbar.rs` | popup_control, layer_stepper, cx, children, width_control, ... |
| `crates/ecad-app/src/sheet_view/view.rs` | render, cx, window |
| `crates/ecad-app/src/text_edit.rs` | left |
| `crates/ecad-core/src/kicad/footprint.rs` | text, import_footprint |
| `crates/ecad-core/src/kicad/mod.rs` | default, rejects_a_non_footprint, parses_lists_and_atoms, stroke_types_become_line_styles, rejects_an_unclosed_list |
| `crates/ecad-core/src/kicad/schematic.rs` | name, root, notes, paper_size, text, ... |
| `crates/ecad-core/src/kicad/sexpr.rs` | is_space, List, children, items, i, ... |
| `crates/ecad-core/src/kicad/symbol.rs` | mirror_x, stroke_style, import_symbols, primitives_from, point_expr, ... |
| `crates/ecad-core/src/line_style.rs` | DashDot, Solid, ALL, Dashed, Dotted, ... |
| `crates/ecad-core/src/model/part.rs` | info, new, items |
| `crates/ecad-core/src/primitive/labels.rs` | can_fill, can_style |

## Entry Points

- `crates/ecad-app/src/sheet_view/view.rs::SheetView.render`
- `crates/ecad-app/src/sheet_view/panels.rs::SheetView.board_panel`
- `crates/ecad-app/src/sheet_view/panels.rs::SheetView.inspector_panel`
- `crates/ecad-app/src/sheet_view/dialogs.rs::SheetView.pin_dialog`
- `crates/ecad-core/src/kicad/schematic.rs::import_schematic`

## Connected Communities

- **src/sheet_view +5 dirs · clear** (56 cross-edges)
- **ecad-core/src +6 dirs · len** (16 cross-edges)
- **ecad-core/src +6 dirs · new** (15 cross-edges)
- **src/primitive +3 dirs** (13 cross-edges)
- **ecad-app/src · key** (12 cross-edges)
- **src/sheet_view +2 dirs · ToolbarItem** (5 cross-edges)
- **ecad-core/src +2 dirs · run** (4 cross-edges)
- **ecad-core/src +4 dirs** (4 cross-edges)
- **ecad-core/src +5 dirs** (4 cross-edges)
- **ecad-core/src · manufacturing** (4 cross-edges)
- **ecad-core/src +2 dirs · distance** (4 cross-edges)
- **ecad-app/src · TitleField** (4 cross-edges)
- **ecad-core/src · new** (3 cross-edges)
- **ecad-core/src +3 dirs** (3 cross-edges)
- **src/primitive +2 dirs** (3 cross-edges)
- **ecad-core/src · problems** (2 cross-edges)
- **src/sheet_view +1 dirs · drop_library_part** (2 cross-edges)
- **ecad-core · PinType** (2 cross-edges)
- **ecad-core · parse_reference** (1 cross-edges)
- **ecad-core/src · CopperLayer** (1 cross-edges)
- **src/sheet_view +1 dirs · RightTab** (1 cross-edges)
- **ecad-core/src · pattern** (1 cross-edges)
- **ecad-core/src · pt** (1 cross-edges)
- **src/sheet_view · placing_move** (1 cross-edges)
- **src/sheet_view +1 dirs · run_find** (1 cross-edges)
- **src/sheet_view · model_at_screen** (1 cross-edges)
- **ecad-app/src · paint_icon** (1 cross-edges)
- **src/sheet_view · paint_preview** (1 cross-edges)
- **ecad-core/src · page** (1 cross-edges)
- **ecad-core/src +1 dirs** (1 cross-edges)
- **ecad-core/src · NetStyle** (1 cross-edges)
- **src/sheet_view · on_scroll** (1 cross-edges)
- **ecad-core/src +2 dirs · Rect** (1 cross-edges)
- **ecad-core/src · ShapeField** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-35")
explore(operation:"context", task:"understand src/sheet_view +5 dirs · child", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-app/src/sheet_view/view.rs::SheetView.render"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
