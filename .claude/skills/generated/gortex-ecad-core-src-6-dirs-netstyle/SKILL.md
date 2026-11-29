---
name: gortex-ecad-core-src-6-dirs-netstyle
description: "Work in the ecad-core/src +6 dirs · NetStyle area — 179 symbols across 21 files (65% cohesion)"
---

# ecad-core/src +6 dirs · NetStyle

179 symbols | 21 files | 65% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/main.rs`
- `crates/ecad-app/src/paths.rs`
- `crates/ecad-app/src/render/labels.rs`
- `crates/ecad-app/src/render/mod.rs`
- `crates/ecad-app/src/sheet_view/board.rs`
- `crates/ecad-app/src/sheet_view/commands.rs`
- `crates/ecad-app/src/sheet_view/mod.rs`
- `crates/ecad-app/src/sheet_view/state.rs`
- `crates/ecad-app/src/sheet_view/toolbar.rs`
- `crates/ecad-app/src/toolbar/item.rs`
- `crates/ecad-app/src/toolbar/layout.rs`
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/document.rs`
- `crates/ecad-core/src/follow.rs`
- `crates/ecad-core/src/model/drawing.rs`
- `crates/ecad-core/src/model/item.rs`
- `crates/ecad-core/src/model/part.rs`
- `crates/ecad-core/src/pintable.rs`
- `crates/ecad-core/src/primitive/labels.rs`
- `crates/ecad-core/src/segment_drag.rs`
- `crates/ecad-core/src/text_layout.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/main.rs` | Clone, path, PartialEq, OpenRecentFile, Debug |
| `crates/ecad-app/src/paths.rs` | Data, Kind, State, Copy, Eq |
| `crates/ecad-app/src/render/labels.rs` | Metrics, ascent, height, width |
| `crates/ecad-app/src/render/mod.rs` | off_page, page_count, title, page_index, sheet, ... |
| `crates/ecad-app/src/sheet_view/board.rs` | id, cx, field, start_placement_field_edit |
| `crates/ecad-app/src/sheet_view/commands.rs` | toolbar_context |
| `crates/ecad-app/src/sheet_view/mod.rs` | block, cx, new, Rotation, label, ... |
| `crates/ecad-app/src/sheet_view/state.rs` | oy, board_selection, zoom, selection, before, ... |
| `crates/ecad-app/src/sheet_view/toolbar.rs` | LineWidth, Colour, ToolbarPopup, LineStyle |
| `crates/ecad-app/src/toolbar/item.rs` | ToolbarContext, drawing_tools_stay_out_of_the_pcb_and_routing_out_of_the_schematic, fits, Pcb, name, ... |
| `crates/ecad-app/src/toolbar/layout.rs` | FlexibleSpace, parse, context, parsing_skips_unknown_misplaced_and_repeated_items, default_layouts_only_hold_items_that_fit, ... |
| `crates/ecad-core/src/board.rs` | layer, id, Oval, net, Deserialize, ... |
| `crates/ecad-core/src/document.rs` | version, format, FileInfo |
| `crates/ecad-core/src/follow.rs` | item, Contact, wire, part, horizontal_first, ... |
| `crates/ecad-core/src/model/drawing.rs` | date, company, PageView, title, other, ... |
| `crates/ecad-core/src/model/item.rs` | SignalGround, Chassis, Label, ALL, Ground, ... |
| `crates/ecad-core/src/model/part.rs` | PartField, name, info, group, link, ... |
| `crates/ecad-core/src/pintable.rs` | Package, Layout, PowerLeft, Split |
| `crates/ecad-core/src/primitive/labels.rs` | NetSymbol, every_symbol_points_the_same_way, axis, segments, solid, ... |
| `crates/ecad-core/src/segment_drag.rs` | wire, original, at, Tap, Follower, ... |
| `crates/ecad-core/src/text_layout.rs` | axis, text_distance, SymbolAxis |

## Entry Points

- `crates/ecad-core/src/primitive/labels.rs::every_symbol_points_the_same_way`

## Connected Communities

- **src/sheet_view +2 dirs** (2 cross-edges)
- **ecad-core/src +3 dirs · PrimitiveKind** (2 cross-edges)
- **ecad-core/src +6 dirs · new** (2 cross-edges)
- **src/sheet_view +5 dirs** (2 cross-edges)
- **src/sheet_view +6 dirs** (1 cross-edges)
- **ecad-core/src +3 dirs · unwrap** (1 cross-edges)
- **ecad-core/src · pt · geometry** (1 cross-edges)
- **ecad-app/src · key** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-26")
explore(operation:"context", task:"understand ecad-core/src +6 dirs · NetStyle", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/primitive/labels.rs::every_symbol_points_the_same_way"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
