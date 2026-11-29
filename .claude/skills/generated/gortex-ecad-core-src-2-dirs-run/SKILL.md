---
name: gortex-ecad-core-src-2-dirs-run
description: "Work in the ecad-core/src +2 dirs · run area — 80 symbols across 7 files (66% cohesion)"
---

# ecad-core/src +2 dirs · run

80 symbols | 7 files | 66% cohesion

## When to Use

Use this skill when working on files in:
- `crates/ecad-app/src/sheet_view/files.rs`
- `crates/ecad-app/src/sheet_view/follow.rs`
- `crates/ecad-core/src/design_check.rs`
- `crates/ecad-core/src/line_style.rs`
- `crates/ecad-core/src/model/part.rs`
- `crates/ecad-core/src/netlist.rs`
- `crates/ecad-core/src/wiretidy.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/ecad-app/src/sheet_view/files.rs` | export_netlist, cx |
| `crates/ecad-app/src/sheet_view/follow.rs` | is_connection_point, p |
| `crates/ecad-core/src/design_check.rs` | index, drawing, prefix, flags_an_unconnected_pin, part, ... |
| `crates/ecad-core/src/line_style.rs` | name |
| `crates/ecad-core/src/model/part.rs` | default |
| `crates/ecad-core/src/netlist.rs` | title, p, r, escape_kicad, drawing, ... |
| `crates/ecad-core/src/wiretidy.rs` | has_other_connection, a, p, a, b, ... |

## Connected Communities

- **ecad-core/src +2 dirs · distance** (7 cross-edges)
- **ecad-core/src +6 dirs · len** (6 cross-edges)
- **ecad-core/src +4 dirs** (4 cross-edges)
- **ecad-core/src · manufacturing** (3 cross-edges)
- **src/sheet_view +2 dirs · ToolbarItem** (2 cross-edges)
- **ecad-core/src +3 dirs** (2 cross-edges)
- **ecad-core/src · pt** (2 cross-edges)
- **src/sheet_view +1 dirs · run_find** (2 cross-edges)
- **ecad-core/src +6 dirs · new** (1 cross-edges)
- **src/sheet_view +2 dirs · csv** (1 cross-edges)
- **src/primitive +3 dirs** (1 cross-edges)
- **src/sheet_view +5 dirs · child** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-43")
explore(operation:"context", task:"understand ecad-core/src +2 dirs · run", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
