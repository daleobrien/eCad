---
name: gortex-src-model-4-dirs
description: "Work in the src/model +4 dirs area — 46 symbols across 6 files (60% cohesion)"
---

# src/model +4 dirs

46 symbols | 6 files | 60% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/main.rs`
- `crates/ecad-core/src/document.rs`
- `crates/ecad-core/src/model/drawing.rs`
- `crates/ecad-core/src/model/pages.rs`
- `crates/ecad-core/src/primitive/transform.rs`
- `crates/ecad-core/tests/schematic.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/main.rs` | load_initial |
| `crates/ecad-core/src/document.rs` | path, load_drawing |
| `crates/ecad-core/src/model/drawing.rs` | default, nets_labelled_on_two_pages_are_off_page, name, pages, new, ... |
| `crates/ecad-core/src/model/pages.rs` | a_label_on_a_new_sheet_makes_its_net_off_page |
| `crates/ecad-core/src/primitive/transform.rs` | move_by, d |
| `crates/ecad-core/tests/schematic.rs` | label, pin, number, same_labels_join_across_pages, wires_end_to_end_merge, ... |

## Entry Points

- `crates/ecad-core/tests/schematic.rs::moving_a_placed_part_moves_its_link`
- `crates/ecad-core/tests/schematic.rs::wire_joins_two_pins`
- `crates/ecad-core/tests/schematic.rs::same_labels_join_across_pages`
- `crates/ecad-core/tests/schematic.rs::new_parts_take_the_lowest_free_number`
- `crates/ecad-core/src/model/drawing.rs::nets_labelled_on_two_pages_are_off_page`

## Connected Communities

- **ecad-core/src +3 dirs · PrimitiveKind** (12 cross-edges)
- **src/sheet_view +6 dirs** (4 cross-edges)
- **ecad-core/src · new · netlist** (3 cross-edges)
- **ecad-core · LibraryLink** (2 cross-edges)
- **ecad-core/src +3 dirs · unwrap** (2 cross-edges)
- **src/sheet_view +5 dirs** (2 cross-edges)
- **ecad-core/src +6 dirs · new** (2 cross-edges)
- **src/model · rename_page** (1 cross-edges)
- **ecad-app/src · file_name** (1 cross-edges)
- **ecad-core/src · new · mod** (1 cross-edges)
- **ecad-core/src · CopperLayer** (1 cross-edges)
- **ecad-core/src · manufacturing** (1 cross-edges)
- **ecad-core/src +6 dirs · NetStyle** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-69")
explore(operation:"context", task:"understand src/model +4 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/tests/schematic.rs::moving_a_placed_part_moves_its_link"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
