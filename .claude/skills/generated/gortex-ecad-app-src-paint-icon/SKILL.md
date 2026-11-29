---
name: gortex-ecad-app-src-paint-icon
description: "Work in the ecad-app/src · paint_icon area — 96 symbols across 3 files (93% cohesion)"
---

# ecad-app/src · paint_icon

96 symbols | 3 files | 93% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/render/icons.rs`
- `crates/ecad-app/src/render/icons_actions.rs`
- `crates/ecad-app/src/sheet_view/toolbar.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/render/icons.rs` | fill, icon_poly, sp, bounds, r, ... |
| `crates/ecad-app/src/render/icons_actions.rs` | icon, x1, x0, b, x1, ... |
| `crates/ecad-app/src/sheet_view/toolbar.rs` | icon_canvas, color, icon |

## Connected Communities

- **ecad-core/src +6 dirs · len** (3 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-5")
explore(operation:"context", task:"understand ecad-app/src · paint_icon", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
