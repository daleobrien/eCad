---
name: gortex-ecad-gerberwriter
description: "Work in the eCad · GerberWriter area — 90 symbols across 2 files (87% cohesion)"
---

# eCad · GerberWriter

90 symbols | 2 files | 87% cohesion

## When to Use

Use this skill when working on files in:
- `eCad/BoardRouting.swift`
- `eCad/Gerber.swift`

## Key Files

| File | Symbols |
|------|---------|
| `eCad/BoardRouting.swift` | gerber |
| `eCad/Gerber.swift` | drill, bottomSilk, h, net, notes, ... |

## Entry Points

- `eCad/Gerber.swift::ManufacturingExport.make`

## Connected Communities

- **eCad · SheetView** (11 cross-edges)
- **eCad · image** (4 cross-edges)
- **eCad · BoardCopper** (2 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-70")
explore(operation:"context", task:"understand eCad · GerberWriter", format:"gcx")
relations(operation:"usages", target:{symbol:"eCad/Gerber.swift::ManufacturingExport.make"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
