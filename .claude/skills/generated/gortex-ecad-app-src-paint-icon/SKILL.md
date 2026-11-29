---
name: gortex-ecad-app-src-paint-icon
description: "Work in the ecad-app/src · paint_icon area — 103 symbols across 4 files (93% cohesion)"
---

# ecad-app/src · paint_icon

103 symbols | 4 files | 93% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/render/icons.rs`
- `crates/ecad-app/src/render/icons_actions.rs`
- `crates/ecad-app/src/render/primitives.rs`
- `crates/ecad-app/src/sheet_view/toolbar.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/render/icons.rs` | cx, for_kind, a, Settings, top, ... |
| `crates/ecad-app/src/render/icons_actions.rs` | action_shape, sp, dashed, y1, sp, ... |
| `crates/ecad-app/src/render/primitives.rs` | color, cx, size_px, draw_text_centered, window, ... |
| `crates/ecad-app/src/sheet_view/toolbar.rs` | icon_canvas, icon, color |

## Connected Communities

- **src/render · draw_text_left** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-6")
explore(operation:"context", task:"understand ecad-app/src · paint_icon", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
