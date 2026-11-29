---
name: gortex-ecad-core-src-run
description: "Work in the ecad-core/src · run area — 45 symbols across 4 files (56% cohesion)"
---

# ecad-core/src · run

45 symbols | 4 files | 56% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-core/src/design_check.rs`
- `crates/ecad-core/src/line_style.rs`
- `crates/ecad-core/src/netlist.rs`
- `crates/ecad-core/src/wiretidy.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-core/src/design_check.rs` | item, part, is_supply, run, point, ... |
| `crates/ecad-core/src/line_style.rs` | name |
| `crates/ecad-core/src/netlist.rs` | drawing, summary, r, drawing, net_of, ... |
| `crates/ecad-core/src/wiretidy.rs` | b, p, has_other_connection, a, covers, ... |

## Connected Communities

- **src/sheet_view +6 dirs** (4 cross-edges)
- **ecad-core/src +3 dirs · unwrap** (4 cross-edges)
- **ecad-core/src +2 dirs · distance** (4 cross-edges)
- **ecad-core/src +2 dirs · pt** (2 cross-edges)
- **src/sheet_view +2 dirs** (2 cross-edges)
- **ecad-core/src · manufacturing** (2 cross-edges)
- **src/sheet_view +1 dirs · run_find** (2 cross-edges)
- **ecad-core/src +6 dirs · new** (1 cross-edges)
- **ecad-core/src · new · netlist** (1 cross-edges)
- **ecad-core/src +3 dirs · PrimitiveKind** (1 cross-edges)
- **ecad-core/src · pt · design_check** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-32")
explore(operation:"context", task:"understand ecad-core/src · run", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
