---
name: gortex-ecad-core-src-2-dirs-pt
description: "Work in the ecad-core/src +2 dirs · pt area — 76 symbols across 5 files (75% cohesion)"
---

# ecad-core/src +2 dirs · pt

76 symbols | 5 files | 75% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/follow.rs`
- `crates/ecad-core/src/board_copper.rs`
- `crates/ecad-core/src/follow.rs`
- `crates/ecad-core/src/model/drawing.rs`
- `crates/ecad-core/src/shape_edit.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/follow.rs` | begin_follow |
| `crates/ecad-core/src/board_copper.rs` | find, p, x, parent, contains |
| `crates/ecad-core/src/follow.rs` | color, page, lay_contact_wires, color, pin_part, ... |
| `crates/ecad-core/src/model/drawing.rs` | parts, name, board, Page |
| `crates/ecad-core/src/shape_edit.rs` | text_has_words_and_an_angle_but_no_width |

## Entry Points

- `crates/ecad-core/src/follow.rs::a_bus_that_others_tap_into_stays_put_and_gets_a_new_wire`
- `crates/ecad-core/src/follow.rs::pulling_touching_pins_apart_lays_a_wire`
- `crates/ecad-core/src/follow.rs::a_pin_part_way_along_a_wire_gets_a_new_wire_when_moved`
- `crates/ecad-core/src/follow.rs::a_wire_on_a_moving_pin_stretches_with_it`
- `crates/ecad-core/src/follow.rs::a_pin_dropped_just_short_snaps_on`

## Connected Communities

- **src/sheet_view +6 dirs** (19 cross-edges)
- **ecad-core/src +2 dirs · distance** (11 cross-edges)
- **ecad-core/src +3 dirs · PrimitiveKind** (6 cross-edges)
- **ecad-core/src +6 dirs · new** (5 cross-edges)
- **src/sheet_view +1 dirs · ShapeField** (3 cross-edges)
- **ecad-core/src · run** (2 cross-edges)
- **ecad-core/src +3 dirs · unwrap** (2 cross-edges)
- **src/sheet_view +5 dirs** (2 cross-edges)
- **src/model +4 dirs** (2 cross-edges)
- **src/sheet_view +4 dirs** (1 cross-edges)
- **src/sheet_view +2 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-36")
explore(operation:"context", task:"understand ecad-core/src +2 dirs · pt", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/follow.rs::a_bus_that_others_tap_into_stays_put_and_gets_a_new_wire"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
