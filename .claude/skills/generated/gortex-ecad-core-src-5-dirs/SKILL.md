---
name: gortex-ecad-core-src-5-dirs
description: "Work in the ecad-core/src +5 dirs area — 173 symbols across 19 files (64% cohesion)"
---

# ecad-core/src +5 dirs

173 symbols | 19 files | 64% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/main.rs`
- `crates/ecad-app/src/paths.rs`
- `crates/ecad-app/src/render/labels.rs`
- `crates/ecad-app/src/render/mod.rs`
- `crates/ecad-app/src/sheet_view/commands.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/sheet_tabs.rs`
- `crates/ecad-app/src/sheet_view/state.rs`
- `crates/ecad-app/src/sheet_view/toolbar.rs`
- `crates/ecad-app/src/toolbar/item.rs`
- `crates/ecad-app/src/toolbar/layout.rs`
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/document.rs`
- `crates/ecad-core/src/follow.rs`
- `crates/ecad-core/src/model/drawing.rs`
- `crates/ecad-core/src/model/part.rs`
- `crates/ecad-core/src/pintable.rs`
- `crates/ecad-core/src/segment_drag.rs`
- `crates/ecad-core/src/text_layout.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/main.rs` | Clone, PartialEq, path, OpenRecentFile, Debug |
| `crates/ecad-app/src/paths.rs` | Eq, Kind, Copy, Data, State |
| `crates/ecad-app/src/render/labels.rs` | width, ascent, height, Metrics |
| `crates/ecad-app/src/render/mod.rs` | PageContext, off_page, page_index, page, title, ... |
| `crates/ecad-app/src/sheet_view/commands.rs` | toolbar_context |
| `crates/ecad-app/src/sheet_view/mod.rs` | label, X, cx, drawing, display_name, ... |
| `crates/ecad-app/src/sheet_view/sheet_tabs.rs` | MoveRight, Insert, MoveLeft, TabAction, Delete, ... |
| `crates/ecad-app/src/sheet_view/state.rs` | before, ViewSnap, zoom, board_selection, oy, ... |
| `crates/ecad-app/src/sheet_view/toolbar.rs` | ToolbarPopup, LineWidth, Colour, LineStyle |
| `crates/ecad-app/src/toolbar/item.rs` | drawing_tools_stay_out_of_the_pcb_and_routing_out_of_the_schematic, context, ToolbarContext, Pcb, fits, ... |
| `crates/ecad-app/src/toolbar/layout.rs` | 0, FlexibleSpace, the_default_schematic_toolbar_matches_the_swift_app, parse, Space, ... |
| `crates/ecad-core/src/board.rs` | Deserialize, Via, id, Serialize, id, ... |
| `crates/ecad-core/src/document.rs` | FileInfo, format, version |
| `crates/ecad-core/src/follow.rs` | part, item, Contact, fixed, horizontal_first, ... |
| `crates/ecad-core/src/model/drawing.rs` | PageView, TitleBlock, zoom, date, centre, ... |
| `crates/ecad-core/src/model/part.rs` | name, value, group, prefix, index, ... |
| `crates/ecad-core/src/pintable.rs` | PowerLeft, Package, Split, Layout |
| `crates/ecad-core/src/segment_drag.rs` | Follower, at_start, wire, Tap, original, ... |
| `crates/ecad-core/src/text_layout.rs` | text_distance, axis, SymbolAxis |

## Connected Communities

- **src/sheet_view +5 dirs · clear** (1 cross-edges)
- **ecad-core/src +6 dirs · len** (1 cross-edges)
- **ecad-core/src +4 dirs** (1 cross-edges)
- **src/sheet_view +2 dirs · ToolbarItem** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-19")
explore(operation:"context", task:"understand ecad-core/src +5 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
