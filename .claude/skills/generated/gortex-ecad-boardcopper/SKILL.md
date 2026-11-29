---
name: gortex-ecad-boardcopper
description: "Work in the eCad · BoardCopper area — 72 symbols across 1 files (85% cohesion)"
---

# eCad · BoardCopper

72 symbols | 1 files | 85% cohesion

## When to Use

Use this skill when working on files in:
- `eCad/BoardRouting.swift`

## Key Files

| File | Symbols |
|------|---------|
| `eCad/BoardRouting.swift` | bottom, d4, d3, net, problems, ... |

## Connected Communities

- **eCad · SheetView** (3 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-64")
explore(operation:"context", task:"understand eCad · BoardCopper", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
