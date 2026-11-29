---
name: gortex-ecad-core-src-3-dirs-primitivekind
description: "Work in the ecad-core/src +3 dirs · PrimitiveKind area — 97 symbols across 13 files (50% cohesion)"
---

# ecad-core/src +3 dirs · PrimitiveKind

97 symbols | 13 files | 50% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/edit.rs`
- `crates/ecad-app/src/sheet_view/follow.rs`
- `crates/ecad-app/src/sheet_view/placing.rs`
- `crates/ecad-core/src/design_check.rs`
- `crates/ecad-core/src/model/item.rs`
- `crates/ecad-core/src/model/part.rs`
- `crates/ecad-core/src/netlist.rs`
- `crates/ecad-core/src/pintable.rs`
- `crates/ecad-core/src/primitive/edit.rs`
- `crates/ecad-core/src/primitive/part.rs`
- `crates/ecad-core/src/primitive/template.rs`
- `crates/ecad-core/src/primitive/transform.rs`
- `crates/ecad-core/src/svg.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/edit.rs` | cx, wire_click, cx, p, click_count, ... |
| `crates/ecad-app/src/sheet_view/follow.rs` | p, is_connection_point |
| `crates/ecad-app/src/sheet_view/placing.rs` | at, kind, new_item, placing_preview |
| `crates/ecad-core/src/design_check.rs` | number, y, x, pin, prefix, ... |
| `crates/ecad-core/src/model/item.rs` | Arc3pt, kind, title, Arc2pt, line_style, ... |
| `crates/ecad-core/src/model/part.rs` | datasheet, PartInfo, index, name, value, ... |
| `crates/ecad-core/src/netlist.rs` | points, crossing_wires_do_not_connect, kicad_netlist_lists_components_and_nodes, pt, wire, ... |
| `crates/ecad-core/src/pintable.rs` | prefix, layout, number, rows, pin_type, ... |
| `crates/ecad-core/src/primitive/edit.rs` | simplify_drops_collinear_corners |
| `crates/ecad-core/src/primitive/part.rs` | pin_indices, has_pins |
| `crates/ecad-core/src/primitive/template.rs` | kind, template |
| `crates/ecad-core/src/primitive/transform.rs` | mirroring_a_pin_flips_its_direction, mirror, about_x |
| `crates/ecad-core/src/svg.rs` | page_has_structure_and_shapes |

## Entry Points

- `crates/ecad-core/src/netlist.rs::kicad_netlist_lists_components_and_nodes`
- `crates/ecad-core/src/netlist.rs::same_labels_join_across_pages`
- `crates/ecad-core/src/svg.rs::page_has_structure_and_shapes`

## Connected Communities

- **ecad-core/src +6 dirs · new** (19 cross-edges)
- **src/sheet_view +6 dirs** (9 cross-edges)
- **src/model +4 dirs** (3 cross-edges)
- **ecad-core/src · new · netlist** (3 cross-edges)
- **src/sheet_view +5 dirs** (3 cross-edges)
- **ecad-core/src +3 dirs · page** (2 cross-edges)
- **src/sheet_view +4 dirs** (2 cross-edges)
- **ecad-core/src +2 dirs · distance** (2 cross-edges)
- **ecad-core/src · run** (2 cross-edges)
- **ecad-core/src +2 dirs · pt** (1 cross-edges)
- **src/sheet_view +3 dirs · num** (1 cross-edges)
- **ecad-core/src · pt · design_check** (1 cross-edges)
- **src/sheet_view +3 dirs · child** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-59")
explore(operation:"context", task:"understand ecad-core/src +3 dirs · PrimitiveKind", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/netlist.rs::kicad_netlist_lists_components_and_nodes"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
