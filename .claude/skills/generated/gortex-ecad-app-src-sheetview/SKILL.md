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
| `crates/ecad-app/src/main.rs` | main, path, name, open_window, with_sheet, ... |
| `crates/ecad-app/src/sheet_view/files.rs` | cx, export_manufacturing, open, cx |
| `crates/ecad-app/src/sheet_view/history.rs` | redo, undo, after_history |
| `crates/ecad-app/src/sheet_view/mod.rs` | library_collapsed, SheetView, route_cursor, ink_width, ink_color, ... |

## Entry Points

- `crates/ecad-app/src/main.rs::main`

## Connected Communities

- **src/sheet_view +5 dirs** (7 cross-edges)
- **ecad-core/src +3 dirs · unwrap** (6 cross-edges)
- **ecad-app/src · save** (3 cross-edges)
- **src/model +4 dirs** (2 cross-edges)
- **ecad-app/src · key** (2 cross-edges)
- **src/sheet_view +1 dirs · csv** (1 cross-edges)
- **src/sheet_view · export_text** (1 cross-edges)
- **ecad-core/src +6 dirs · NetStyle** (1 cross-edges)
- **src/sheet_view +6 dirs** (1 cross-edges)
- **ecad-app/src · push** (1 cross-edges)
- **src/sheet_view +3 dirs · num** (1 cross-edges)
- **ecad-core/src · run** (1 cross-edges)
- **ecad-core/src · manufacturing** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-1")
explore(operation:"context", task:"understand ecad-app/src · SheetView", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-app/src/main.rs::main"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
