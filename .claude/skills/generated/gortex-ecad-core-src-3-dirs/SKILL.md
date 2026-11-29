---
name: gortex-ecad-core-src-3-dirs
description: "Work in the ecad-core/src +3 dirs area — 98 symbols across 7 files (74% cohesion)"
---

# ecad-core/src +3 dirs

98 symbols | 7 files | 74% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/render/labels.rs`
- `crates/ecad-app/src/sheet_view/toolbar.rs`
- `crates/ecad-core/src/board_copper.rs`
- `crates/ecad-core/src/follow.rs`
- `crates/ecad-core/src/model/color.rs`
- `crates/ecad-core/src/model/drawing.rs`
- `crates/ecad-core/src/shape_edit.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/render/labels.rs` | Default |
| `crates/ecad-app/src/sheet_view/toolbar.rs` | palette |
| `crates/ecad-core/src/board_copper.rs` | contains, unrouted, find, to, RatsnestLine, ... |
| `crates/ecad-core/src/follow.rs` | at, a_pin_part_way_along_a_wire_gets_a_new_wire_when_moved, selection, move_by, connection_target, ... |
| `crates/ecad-core/src/model/color.rs` | g, g, RGBA, INK, r, ... |
| `crates/ecad-core/src/model/drawing.rs` | name, Page, board, parts |
| `crates/ecad-core/src/shape_edit.rs` | text_has_words_and_an_angle_but_no_width |

## Entry Points

- `crates/ecad-core/src/follow.rs::a_bus_that_others_tap_into_stays_put_and_gets_a_new_wire`
- `crates/ecad-core/src/follow.rs::pulling_touching_pins_apart_lays_a_wire`
- `crates/ecad-core/src/follow.rs::a_pin_part_way_along_a_wire_gets_a_new_wire_when_moved`
- `crates/ecad-core/src/follow.rs::a_wire_on_a_moving_pin_stretches_with_it`
- `crates/ecad-core/src/follow.rs::a_pin_dropped_just_short_snaps_on`

## Connected Communities

- **ecad-core/src +6 dirs · len** (18 cross-edges)
- **ecad-core/src +2 dirs · distance** (12 cross-edges)
- **ecad-core/src +6 dirs · new** (7 cross-edges)
- **src/primitive +3 dirs** (5 cross-edges)
- **src/sheet_view +5 dirs · clear** (3 cross-edges)
- **ecad-core/src · ShapeField** (3 cross-edges)
- **ecad-core/src +4 dirs** (2 cross-edges)
- **ecad-core/src +2 dirs · run** (2 cross-edges)
- **src/sheet_view +5 dirs · child** (2 cross-edges)
- **src/sheet_view +2 dirs · ToolbarItem** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-27")
explore(operation:"context", task:"understand ecad-core/src +3 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/follow.rs::a_bus_that_others_tap_into_stays_put_and_gets_a_new_wire"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
