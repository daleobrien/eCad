---
name: gortex-src-sheet-view-2-dirs
description: "Work in the src/sheet_view +2 dirs area — 65 symbols across 7 files (79% cohesion)"
---

# src/sheet_view +2 dirs

65 symbols | 7 files | 79% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/commands.rs`
- `crates/ecad-app/src/sheet_view/edit.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/placing.rs`
- `crates/ecad-app/src/sheet_view/toolbar.rs`
- `crates/ecad-app/src/toolbar/item.rs`
- `crates/ecad-core/src/primitive/part.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/commands.rs` | ItemState, active_if, item, selected_placements, active, ... |
| `crates/ecad-app/src/sheet_view/edit.rs` | on, set_wire_mode, cx |
| `crates/ecad-app/src/sheet_view/mod.rs` | zoom_by, factor |
| `crates/ecad-app/src/sheet_view/placing.rs` | cancel_placing, start_placing, kind, cx |
| `crates/ecad-app/src/sheet_view/toolbar.rs` | item, toolbar_button, cx, icon |
| `crates/ecad-app/src/toolbar/item.rs` | ZoomToFit, ZoomIn, Flip, Via, Check, ... |
| `crates/ecad-core/src/primitive/part.rs` | is_wiring |

## Connected Communities

- **src/sheet_view +5 dirs** (8 cross-edges)
- **src/sheet_view +6 dirs** (4 cross-edges)
- **src/sheet_view +3 dirs · child** (3 cross-edges)
- **ecad-core/src +6 dirs · NetStyle** (3 cross-edges)
- **ecad-app/src · paint_icon** (3 cross-edges)
- **ecad-core/src +6 dirs · new** (2 cross-edges)
- **src/sheet_view · fit_zoom** (2 cross-edges)
- **ecad-core/src +3 dirs · page** (1 cross-edges)
- **src/sheet_view +1 dirs · RightTab** (1 cross-edges)
- **src/sheet_view · on_scroll** (1 cross-edges)
- **src/sheet_view +4 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-25")
explore(operation:"context", task:"understand src/sheet_view +2 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
