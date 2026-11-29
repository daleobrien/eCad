---
name: gortex-ecad-core-src-manufacturing
description: "Work in the ecad-core/src · manufacturing area — 50 symbols across 6 files (77% cohesion)"
---

# ecad-core/src · manufacturing

50 symbols | 6 files | 77% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-core/src/board.rs`
- `crates/ecad-core/src/board_copper.rs`
- `crates/ecad-core/src/gerber/manufacturing.rs`
- `crates/ecad-core/src/gerber/writer.rs`
- `crates/ecad-core/src/kicad/mod.rs`
- `crates/ecad-core/src/model/part.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-core/src/board.rs` | board_parts, board_page_index, is_bottom |
| `crates/ecad-core/src/board_copper.rs` | has_layer, layer |
| `crates/ecad-core/src/gerber/manufacturing.rs` | comment, lcsc, BomLine, name, files, ... |
| `crates/ecad-core/src/gerber/writer.rs` | xy, width, current, p, polygon, ... |
| `crates/ecad-core/src/kicad/mod.rs` | imports_a_schematic |
| `crates/ecad-core/src/model/part.rs` | reference, reference_before_and_after_annotation |

## Entry Points

- `crates/ecad-core/src/gerber/manufacturing.rs::manufacturing`
- `crates/ecad-core/src/kicad/mod.rs::imports_a_schematic`

## Connected Communities

- **ecad-core/src +6 dirs · new** (6 cross-edges)
- **src/sheet_view +5 dirs** (5 cross-edges)
- **src/sheet_view +6 dirs** (4 cross-edges)
- **ecad-core/src · problems** (3 cross-edges)
- **ecad-core/src · CopperLayer** (1 cross-edges)
- **ecad-core/src +3 dirs · unwrap** (1 cross-edges)
- **ecad-core/src · pattern** (1 cross-edges)
- **src/sheet_view +3 dirs · child** (1 cross-edges)
- **ecad-core/src +3 dirs · PrimitiveKind** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-40")
explore(operation:"context", task:"understand ecad-core/src · manufacturing", format:"gcx")
relations(operation:"usages", target:{symbol:"crates/ecad-core/src/gerber/manufacturing.rs::manufacturing"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
