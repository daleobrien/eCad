---
name: gortex-ecad-core-src-6-dirs-len
description: "Work in the ecad-core/src +6 dirs · len area — 266 symbols across 17 files (68% cohesion)"
---

# ecad-core/src +6 dirs · len

266 symbols | 17 files | 68% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/render/board.rs`
- `crates/ecad-app/src/render/labels.rs`
- `crates/ecad-app/src/render/mod.rs`
- `crates/ecad-app/src/render/primitives.rs`
- `crates/ecad-app/src/sheet_view/edit_overlay.rs`
- `crates/ecad-app/src/sheet_view/library.rs`
- `crates/ecad-app/src/sheet_view/state.rs`
- `crates/ecad-app/src/text_edit.rs`
- `crates/ecad-core/src/board_copper.rs`
- `crates/ecad-core/src/follow.rs`
- `crates/ecad-core/src/gerber/manufacturing.rs`
- `crates/ecad-core/src/gerber/mod.rs`
- `crates/ecad-core/src/kicad/mod.rs`
- `crates/ecad-core/src/line_style.rs`
- `crates/ecad-core/src/primitive/arc.rs`
- `crates/ecad-core/src/segment_drag.rs`
- `crates/ecad-core/src/wiretidy.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/render/board.rs` | draw_silk, footprints, layer_color, bs, cx, ... |
| `crates/ecad-app/src/render/labels.rs` | color, draw_pieces, view, measure, window, ... |
| `crates/ecad-app/src/render/mod.rs` | selection, sp, View, zoom, handles, ... |
| `crates/ecad-app/src/render/primitives.rs` | size_px, view, color, width, width, ... |
| `crates/ecad-app/src/sheet_view/edit_overlay.rs` | edit_overlay |
| `crates/ecad-app/src/sheet_view/library.rs` | rel, the_tree_groups_parts_into_their_folders, folders, Folder, build_tree, ... |
| `crates/ecad-app/src/sheet_view/state.rs` | apply_view_state, state |
| `crates/ecad-app/src/text_edit.rs` | word_right |
| `crates/ecad-core/src/board_copper.rs` | distance_to_segment, b, a |
| `crates/ecad-core/src/follow.rs` | is_lone_wire, part |
| `crates/ecad-core/src/gerber/manufacturing.rs` | styled_polylines, primitive_polylines, steps, p, steps, ... |
| `crates/ecad-core/src/gerber/mod.rs` | dashed_silk_is_split_into_dashes |
| `crates/ecad-core/src/kicad/mod.rs` | imports_a_footprint, imports_a_through_hole_pad, imports_symbols |
| `crates/ecad-core/src/line_style.rs` | is_solid |
| `crates/ecad-core/src/primitive/arc.rs` | is_full_circle |
| `crates/ecad-core/src/segment_drag.rs` | lone_wire, finish, page, part |
| `crates/ecad-core/src/wiretidy.rs` | d, at_start, moving_end, points |

## Entry Points

- `crates/ecad-app/src/render/board.rs::paint_board`
- `crates/ecad-app/src/sheet_view/library.rs::the_tree_groups_parts_into_their_folders`

## Connected Communities

- **ecad-core/src +6 dirs · new** (32 cross-edges)
- **src/sheet_view +5 dirs · child** (7 cross-edges)
- **ecad-core/src +2 dirs · distance** (7 cross-edges)
- **ecad-app/src · key** (4 cross-edges)
- **ecad-core/src +2 dirs · Rect** (4 cross-edges)
- **ecad-core/src +3 dirs** (3 cross-edges)
- **src/sheet_view +5 dirs · clear** (3 cross-edges)
- **src/render · from_path** (2 cross-edges)
- **ecad-core/src · pattern** (2 cross-edges)
- **src/model · ViewState** (1 cross-edges)
- **src/primitive +3 dirs** (1 cross-edges)
- **ecad-core/src · pt** (1 cross-edges)
- **ecad-core/src · NetStyle** (1 cross-edges)
- **src/primitive +2 dirs** (1 cross-edges)
- **ecad-app/src · TitleField** (1 cross-edges)
- **src/sheet_view +2 dirs · num** (1 cross-edges)
- **ecad-core/src · new** (1 cross-edges)
- **ecad-core/src · manufacturing** (1 cross-edges)
- **src/primitive · pin_label_boxes** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-4")
explore(operation:"context", task:"understand ecad-core/src +6 dirs · len", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-app/src/render/board.rs::paint_board"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
