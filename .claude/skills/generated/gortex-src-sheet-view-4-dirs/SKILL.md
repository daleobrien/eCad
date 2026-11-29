---
name: gortex-src-sheet-view-4-dirs
description: "Work in the src/sheet_view +4 dirs area — 85 symbols across 13 files (62% cohesion)"
---

# src/sheet_view +4 dirs

85 symbols | 13 files | 62% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/board.rs`
- `crates/ecad-app/src/sheet_view/commands.rs`
- `crates/ecad-app/src/sheet_view/edit.rs`
- `crates/ecad-app/src/sheet_view/find.rs`
- `crates/ecad-app/src/sheet_view/follow.rs`
- `crates/ecad-app/src/sheet_view/input.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/sheet_tabs.rs`
- `crates/ecad-app/src/text_edit.rs`
- `crates/ecad-core/src/model/drawing.rs`
- `crates/ecad-core/src/model/part.rs`
- `crates/ecad-core/src/primitive/part.rs`
- `crates/ecad-core/tests/schematic.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/board.rs` | start_board_field_edit, board_mouse_up, field, w, h, ... |
| `crates/ecad-app/src/sheet_view/commands.rs` | group_selection |
| `crates/ecad-app/src/sheet_view/edit.rs` | part, field, set_ink_width, start_field_edit, width, ... |
| `crates/ecad-app/src/sheet_view/find.rs` | cx, set_page, index |
| `crates/ecad-app/src/sheet_view/follow.rs` | finish_follow, drag_selection, d, finish_segment_drag |
| `crates/ecad-app/src/sheet_view/input.rs` | on_mouse_up, cx |
| `crates/ecad-app/src/sheet_view/mod.rs` | page_mut, Scale, PinNumber, Footprint, Datasheet, ... |
| `crates/ecad-app/src/sheet_view/sheet_tabs.rs` | sheet_tab, cx, index, cx, start_page_rename, ... |
| `crates/ecad-app/src/text_edit.rs` | into_text |
| `crates/ecad-core/src/model/drawing.rs` | number_parts, used, parts |
| `crates/ecad-core/src/model/part.rs` | parse_reference_forms, text, parse_reference |
| `crates/ecad-core/src/primitive/part.rs` | sync_labels |
| `crates/ecad-core/tests/schematic.rs` | parse_reference_handles_the_forms |

## Connected Communities

- **src/sheet_view +5 dirs** (13 cross-edges)
- **src/sheet_view +3 dirs · child** (4 cross-edges)
- **ecad-app/src · key** (3 cross-edges)
- **src/sheet_view +6 dirs** (2 cross-edges)
- **ecad-app/src · TitleField** (2 cross-edges)
- **ecad-core/src +6 dirs · new** (2 cross-edges)
- **ecad-core/src +2 dirs · Rect** (1 cross-edges)
- **ecad-core/src +3 dirs · page** (1 cross-edges)
- **src/model · rename_page** (1 cross-edges)
- **src/sheet_view · TabAction** (1 cross-edges)
- **src/primitive +2 dirs** (1 cross-edges)
- **src/model +4 dirs** (1 cross-edges)
- **src/sheet_view +1 dirs · run_find** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-15")
explore(operation:"context", task:"understand src/sheet_view +4 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
