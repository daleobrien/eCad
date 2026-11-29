---
name: gortex-ecad-core-src-2-dirs-rect
description: "Work in the ecad-core/src +2 dirs · Rect area — 73 symbols across 6 files (71% cohesion)"
---

# ecad-core/src +2 dirs · Rect

73 symbols | 6 files | 71% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/state.rs`
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/geometry.rs`
- `crates/ecad-core/src/primitive/extent.rs`
- `crates/ecad-core/src/shape_edit.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/mod.rs` | selection_center, selection |
| `crates/ecad-app/src/sheet_view/state.rs` | avail_h, fit_zoom, sheet_area_centre, h, zoom_to_fit, ... |
| `crates/ecad-core/src/board.rs` | default_board_is_an_80_by_50_rectangle, thickness, outline, vias, content_and_frame_add_a_margin_and_scale, ... |
| `crates/ecad-core/src/geometry.rs` | y, x, d, inset, x, ... |
| `crates/ecad-core/src/primitive/extent.rs` | bounds, points, p, points_bounds, a, ... |
| `crates/ecad-core/src/shape_edit.rs` | item, rect_of |

## Connected Communities

- **ecad-core/src +6 dirs · new** (13 cross-edges)
- **src/primitive · pin_label_boxes** (3 cross-edges)
- **ecad-core/src · NetStyle** (1 cross-edges)
- **src/sheet_view +5 dirs · clear** (1 cross-edges)
- **ecad-core/src +2 dirs · distance** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-30")
explore(operation:"context", task:"understand ecad-core/src +2 dirs · Rect", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
