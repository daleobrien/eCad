---
name: gortex-src-sheet-view-3-dirs-num
description: "Work in the src/sheet_view +3 dirs · num area — 110 symbols across 5 files (79% cohesion)"
---

# src/sheet_view +3 dirs · num

110 symbols | 5 files | 79% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/render/labels.rs`
- `crates/ecad-app/src/sheet_view/files.rs`
- `crates/ecad-app/src/sheet_view/toolbar.rs`
- `crates/ecad-core/src/model/color.rs`
- `crates/ecad-core/src/svg.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/render/labels.rs` | Default |
| `crates/ecad-app/src/sheet_view/files.rs` | export_svg, cx |
| `crates/ecad-app/src/sheet_view/toolbar.rs` | palette |
| `crates/ecad-core/src/model/color.rs` | luminance, b, RGBA, g, from_rgb8, ... |
| `crates/ecad-core/src/svg.rs` | bezier, c, sheet_h, page, sheet_h, ... |

## Connected Communities

- **ecad-core/src +6 dirs · new** (9 cross-edges)
- **src/sheet_view +6 dirs** (8 cross-edges)
- **src/sheet_view +3 dirs · child** (2 cross-edges)
- **ecad-core/src +6 dirs · NetStyle** (2 cross-edges)
- **ecad-core/src +3 dirs · PrimitiveKind** (2 cross-edges)
- **ecad-core/src · pattern** (1 cross-edges)
- **ecad-core/src +2 dirs · distance** (1 cross-edges)
- **src/sheet_view · export_text** (1 cross-edges)
- **ecad-core/src +3 dirs · unwrap** (1 cross-edges)
- **src/model +4 dirs** (1 cross-edges)
- **ecad-core/src +2 dirs · pt** (1 cross-edges)
- **src/primitive +2 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-65")
explore(operation:"context", task:"understand src/sheet_view +3 dirs · num", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
