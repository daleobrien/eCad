---
name: gortex-src-sheet-view-2-dirs-num
description: "Work in the src/sheet_view +2 dirs · num area — 93 symbols across 3 files (82% cohesion)"
---

# src/sheet_view +2 dirs · num

93 symbols | 3 files | 82% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/files.rs`
- `crates/ecad-core/src/model/color.rs`
- `crates/ecad-core/src/svg.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/files.rs` | cx, export_svg |
| `crates/ecad-core/src/model/color.rs` | luminance |
| `crates/ecad-core/src/svg.rs` | out, sheet_h, out, num, w, ... |

## Entry Points

- `crates/ecad-core/src/svg.rs::page_has_structure_and_shapes`

## Connected Communities

- **ecad-core/src +6 dirs · new** (10 cross-edges)
- **ecad-core/src +6 dirs · len** (8 cross-edges)
- **src/sheet_view +5 dirs · child** (5 cross-edges)
- **ecad-core/src · NetStyle** (2 cross-edges)
- **src/primitive +3 dirs** (2 cross-edges)
- **ecad-core/src +3 dirs** (1 cross-edges)
- **ecad-core/src · pattern** (1 cross-edges)
- **src/sheet_view +2 dirs · csv** (1 cross-edges)
- **ecad-core/src +2 dirs · distance** (1 cross-edges)
- **src/primitive +2 dirs** (1 cross-edges)
- **ecad-core/src +4 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-55")
explore(operation:"context", task:"understand src/sheet_view +2 dirs · num", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/svg.rs::page_has_structure_and_shapes"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
