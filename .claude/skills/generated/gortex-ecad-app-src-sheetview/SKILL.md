---
name: gortex-ecad-app-src-sheetview
description: "Work in the ecad-app/src · SheetView area — 78 symbols across 4 files (78% cohesion)"
---

# ecad-app/src · SheetView

78 symbols | 4 files | 78% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/main.rs`
- `crates/ecad-app/src/sheet_view/files.rs`
- `crates/ecad-app/src/sheet_view/history.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/main.rs` | with_sheet, drawing, cx, cx, f, ... |
| `crates/ecad-app/src/sheet_view/files.rs` | cx, export_manufacturing, cx, open |
| `crates/ecad-app/src/sheet_view/history.rs` | undo, after_history, redo |
| `crates/ecad-app/src/sheet_view/mod.rs` | viewport_w, undo, board_drag, toolbar_popup, page_index, ... |

## Entry Points

- `crates/ecad-app/src/main.rs::main`

## Connected Communities

- **src/sheet_view +5 dirs · clear** (10 cross-edges)
- **ecad-core/src +4 dirs** (7 cross-edges)
- **ecad-app/src · save** (3 cross-edges)
- **ecad-core/src +2 dirs · run** (2 cross-edges)
- **src/sheet_view +2 dirs · num** (1 cross-edges)
- **ecad-core/src +5 dirs** (1 cross-edges)
- **ecad-core/src · manufacturing** (1 cross-edges)
- **ecad-core/src +6 dirs · len** (1 cross-edges)
- **ecad-app/src · push** (1 cross-edges)
- **src/sheet_view +2 dirs · csv** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-1")
explore(operation:"context", task:"understand ecad-app/src · SheetView", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-app/src/main.rs::main"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
