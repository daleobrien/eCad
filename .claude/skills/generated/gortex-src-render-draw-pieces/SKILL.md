---
name: gortex-src-render-draw-pieces
description: "Work in the src/render · draw_pieces area — 50 symbols across 1 files (79% cohesion)"
---

# src/render · draw_pieces

50 symbols | 1 files | 79% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/render/labels.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/render/labels.rs` | view, cx, new, color, text, ... |

## Connected Communities

- **src/sheet_view +6 dirs** (4 cross-edges)
- **src/render · from_path** (2 cross-edges)
- **ecad-app/src · paint_icon** (2 cross-edges)
- **src/render · draw_text_left** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-7")
explore(operation:"context", task:"understand src/render · draw_pieces", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
