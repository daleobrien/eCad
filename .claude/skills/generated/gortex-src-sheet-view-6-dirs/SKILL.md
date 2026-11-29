---
name: gortex-src-sheet-view-6-dirs
description: "Work in the src/sheet_view +6 dirs area — 197 symbols across 18 files (63% cohesion)"
---

# src/sheet_view +6 dirs

197 symbols | 18 files | 63% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/render/board.rs`
- `crates/ecad-app/src/render/labels.rs`
- `crates/ecad-app/src/render/mod.rs`
- `crates/ecad-app/src/render/primitives.rs`
- `crates/ecad-app/src/sheet_view/board.rs`
- `crates/ecad-app/src/sheet_view/edit_overlay.rs`
- `crates/ecad-app/src/sheet_view/library.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/state.rs`
- `crates/ecad-app/src/text_edit.rs`
- `crates/ecad-core/src/board_copper.rs`
- `crates/ecad-core/src/follow.rs`
- `crates/ecad-core/src/gerber/manufacturing.rs`
- `crates/ecad-core/src/kicad/mod.rs`
- `crates/ecad-core/src/primitive/arc.rs`
- `crates/ecad-core/src/primitive/edit.rs`
- `crates/ecad-core/src/segment_drag.rs`
- `crates/ecad-core/src/wiretidy.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/render/board.rs` | window, from_below, bs, view, footprints, ... |
| `crates/ecad-app/src/render/labels.rs` | p, cx, width, draw_net_label, window, ... |
| `crates/ecad-app/src/render/mod.rs` | h, paint_page, text, sheet_h, band, ... |
| `crates/ecad-app/src/render/primitives.rs` | window, view, y0, fill_circle, window, ... |
| `crates/ecad-app/src/sheet_view/board.rs` | cx, delete_board_selection |
| `crates/ecad-app/src/sheet_view/edit_overlay.rs` | edit_overlay |
| `crates/ecad-app/src/sheet_view/library.rs` | build_tree, entries, rel, rel, Folder, ... |
| `crates/ecad-app/src/sheet_view/mod.rs` | view |
| `crates/ecad-app/src/sheet_view/state.rs` | apply_view_state, state |
| `crates/ecad-app/src/text_edit.rs` | word_right |
| `crates/ecad-core/src/board_copper.rs` | distance_to_segment, a, b |
| `crates/ecad-core/src/follow.rs` | is_lone_wire, part |
| `crates/ecad-core/src/gerber/manufacturing.rs` | p, primitive_polylines, steps |
| `crates/ecad-core/src/kicad/mod.rs` | imports_symbols, imports_a_footprint, imports_a_through_hole_pad |
| `crates/ecad-core/src/primitive/arc.rs` | is_full_circle |
| `crates/ecad-core/src/primitive/edit.rs` | simplify_wire |
| `crates/ecad-core/src/segment_drag.rs` | part, lone_wire, page, finish |
| `crates/ecad-core/src/wiretidy.rs` | at_start, is_wire_part, d, moving_end, points, ... |

## Entry Points

- `crates/ecad-app/src/render/board.rs::paint_board`
- `crates/ecad-app/src/sheet_view/library.rs::the_tree_groups_parts_into_their_folders`

## Connected Communities

- **ecad-core/src +6 dirs · new** (30 cross-edges)
- **ecad-core/src +2 dirs · distance** (8 cross-edges)
- **src/sheet_view +5 dirs** (6 cross-edges)
- **src/sheet_view +3 dirs · child** (5 cross-edges)
- **ecad-app/src · key** (4 cross-edges)
- **src/render · draw_pieces** (4 cross-edges)
- **ecad-core/src +2 dirs · Rect** (4 cross-edges)
- **ecad-core/src +2 dirs · pt** (3 cross-edges)
- **ecad-core/src · pt · geometry** (2 cross-edges)
- **ecad-core/src · pattern** (2 cross-edges)
- **src/render · draw_text_left** (2 cross-edges)
- **ecad-core/src · new · mod** (1 cross-edges)
- **src/primitive · pin_label_boxes** (1 cross-edges)
- **ecad-app/src · paint_icon** (1 cross-edges)
- **src/model · ViewState** (1 cross-edges)
- **ecad-app/src · TitleField** (1 cross-edges)
- **ecad-core/src · run** (1 cross-edges)
- **src/sheet_view +3 dirs · num** (1 cross-edges)
- **src/primitive +2 dirs** (1 cross-edges)
- **ecad-core/src · manufacturing** (1 cross-edges)
- **ecad-core/src +6 dirs · NetStyle** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-5")
explore(operation:"context", task:"understand src/sheet_view +6 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-app/src/render/board.rs::paint_board"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
