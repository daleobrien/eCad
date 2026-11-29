---
name: gortex-ecad-core-src-2-dirs-rect
description: "Work in the ecad-core/src +2 dirs · Rect area — 58 symbols across 6 files (70% cohesion)"
---

# ecad-core/src +2 dirs · Rect

58 symbols | 6 files | 70% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/state.rs`
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/geometry.rs`
- `crates/ecad-core/src/primitive/extent.rs`
- `crates/ecad-core/src/shape_edit.rs`
- `crates/ecad-core/src/text_layout.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/state.rs` | selection_bounds |
| `crates/ecad-core/src/board.rs` | outline, clearance, default_board_is_an_80_by_50_rectangle, content, zones, ... |
| `crates/ecad-core/src/geometry.rs` | min_y, from_corners, new, Rect, y, ... |
| `crates/ecad-core/src/primitive/extent.rs` | a, text_box, bounds, points_bounds, outline_bounds, ... |
| `crates/ecad-core/src/shape_edit.rs` | item, rect_of |
| `crates/ecad-core/src/text_layout.rs` | piece_bounds, piece_bounds_cover_level_and_turned_text, height, piece |

## Connected Communities

- **ecad-core/src +6 dirs · new** (15 cross-edges)
- **src/primitive · pin_label_boxes** (3 cross-edges)
- **ecad-core/src +6 dirs · NetStyle** (1 cross-edges)
- **ecad-core/src +2 dirs · distance** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-39")
explore(operation:"context", task:"understand ecad-core/src +2 dirs · Rect", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
