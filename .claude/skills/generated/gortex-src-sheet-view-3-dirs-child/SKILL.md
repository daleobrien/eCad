---
name: gortex-src-sheet-view-3-dirs-child
description: "Work in the src/sheet_view +3 dirs · child area — 201 symbols across 20 files (79% cohesion)"
---

# src/sheet_view +3 dirs · child

201 symbols | 20 files | 79% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/board_layers.rs`
- `crates/ecad-app/src/sheet_view/caret.rs`
- `crates/ecad-app/src/sheet_view/dialogs.rs`
- `crates/ecad-app/src/sheet_view/edit.rs`
- `crates/ecad-app/src/sheet_view/input.rs`
- `crates/ecad-app/src/sheet_view/library.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/panels.rs`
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
- `crates/ecad-core/src/primitive/labels.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/board_layers.rs` | cx, layers_row, board |
| `crates/ecad-app/src/sheet_view/caret.rs` | 0, after, window, target, edit, ... |
| `crates/ecad-app/src/sheet_view/dialogs.rs` | cx, pin_dialog |
| `crates/ecad-app/src/sheet_view/edit.rs` | cx, color, set_ink_style, style, cx, ... |
| `crates/ecad-app/src/sheet_view/input.rs` | cx, ev, on_mouse_down, window |
| `crates/ecad-app/src/sheet_view/library.rs` | library_panel, folder_rows, depth, cx, folder, ... |
| `crates/ecad-app/src/sheet_view/mod.rs` | label, hit_test, cx, _cx, active, ... |
| `crates/ecad-app/src/sheet_view/panels.rs` | issues, check_panel, inspector_panel, cx, cx, ... |
| `crates/ecad-app/src/sheet_view/shape_panel.rs` | item, title, id, cx, section, ... |
| `crates/ecad-app/src/sheet_view/sheet_panel.rs` | sheet_details, cx |
| `crates/ecad-app/src/sheet_view/sheet_tabs.rs` | cx, sheet_tabs |
| `crates/ecad-app/src/sheet_view/toolbar.rs` | popup_control, toolbar, toolbar_control, to_rgba, cx, ... |
| `crates/ecad-app/src/sheet_view/view.rs` | window, render, cx |
| `crates/ecad-app/src/text_edit.rs` | left |
| `crates/ecad-core/src/kicad/footprint.rs` | text, import_footprint |
| `crates/ecad-core/src/kicad/mod.rs` | parses_lists_and_atoms, default, rejects_a_non_footprint, rejects_an_unclosed_list, stroke_types_become_line_styles |
| `crates/ecad-core/src/kicad/schematic.rs` | ImportResult, notes, paper_size, name, text, ... |
| `crates/ecad-core/src/kicad/sexpr.rs` | parse, SExpr, i, items, name, ... |
| `crates/ecad-core/src/kicad/symbol.rs` | filled, name, e, units, placement, ... |
| `crates/ecad-core/src/primitive/labels.rs` | can_fill, can_style |

## Entry Points

- `crates/ecad-app/src/sheet_view/view.rs::SheetView.render`
- `crates/ecad-app/src/sheet_view/panels.rs::SheetView.board_panel`
- `crates/ecad-app/src/sheet_view/panels.rs::SheetView.inspector_panel`
- `crates/ecad-app/src/sheet_view/dialogs.rs::SheetView.pin_dialog`
- `crates/ecad-core/src/kicad/schematic.rs::import_schematic`

## Connected Communities

- **src/sheet_view +5 dirs** (31 cross-edges)
- **ecad-core/src +3 dirs · PrimitiveKind** (20 cross-edges)
- **src/sheet_view +6 dirs** (17 cross-edges)
- **src/sheet_view +4 dirs** (14 cross-edges)
- **ecad-core/src +6 dirs · new** (13 cross-edges)
- **ecad-app/src · key** (13 cross-edges)
- **ecad-core/src +3 dirs · unwrap** (7 cross-edges)
- **ecad-app/src · TitleField** (6 cross-edges)
- **ecad-core/src +6 dirs · NetStyle** (4 cross-edges)
- **ecad-core/src +2 dirs · distance** (4 cross-edges)
- **ecad-core/src · manufacturing** (4 cross-edges)
- **src/sheet_view +2 dirs** (4 cross-edges)
- **src/primitive +2 dirs** (3 cross-edges)
- **ecad-core/src · new · mod** (3 cross-edges)
- **ecad-core/src · problems** (3 cross-edges)
- **src/sheet_view +1 dirs · ShapeField** (2 cross-edges)
- **src/model +4 dirs** (2 cross-edges)
- **src/sheet_view · fit_zoom** (2 cross-edges)
- **ecad-core/src · new · netlist** (2 cross-edges)
- **ecad-core · PinType** (2 cross-edges)
- **src/sheet_view · symbol_button** (2 cross-edges)
- **src/sheet_view +3 dirs · num** (2 cross-edges)
- **src/sheet_view +1 dirs · toggle_pin_names** (2 cross-edges)
- **src/sheet_view · DialogField** (1 cross-edges)
- **src/kicad** (1 cross-edges)
- **src/sheet_view +1 dirs · RightTab** (1 cross-edges)
- **ecad-core/src · pattern** (1 cross-edges)
- **src/sheet_view +1 dirs · run_find** (1 cross-edges)
- **ecad-app/src · paint_icon** (1 cross-edges)
- **src/sheet_view · placing_move** (1 cross-edges)
- **src/sheet_view · paint_preview** (1 cross-edges)
- **ecad-core/src · CopperLayer** (1 cross-edges)
- **ecad-core/src +1 dirs** (1 cross-edges)
- **ecad-core/src · pt · design_check** (1 cross-edges)
- **src/sheet_view +1 dirs · drop_library_part** (1 cross-edges)
- **src/sheet_view · on_scroll** (1 cross-edges)
- **ecad-core/src · run** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-44")
explore(operation:"context", task:"understand src/sheet_view +3 dirs · child", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-app/src/sheet_view/view.rs::SheetView.render"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
