---
name: gortex-ecad-1-dirs-netlist
description: "Work in the eCad +1 dirs · Netlist area — 91 symbols across 4 files (81% cohesion)"
---

# eCad +1 dirs · Netlist

91 symbols | 4 files | 81% cohesion

## When to Use

Use this skill when working on files in:
- `eCad/DesignCheck.swift`
- `eCad/Netlist.swift`
- `eCad/WireTidy.swift`
- `eCadTests/eCadTests.swift`

## Key Files

| File | Symbols |
|------|---------|
| `eCad/DesignCheck.swift` | supplyStyles, points, DesignIssue, add, page, ... |
| `eCad/Netlist.swift` | wires, ItemRef, union, pinName, name, ... |
| `eCad/WireTidy.swift` | collinearUnion, hasOtherConnection, movingEnd, covers, joinEnds |
| `eCadTests/eCadTests.swift` | testKiCadFootprintNames |

## Entry Points

- `eCad/Netlist.swift::Netlist.<init>`

## Connected Communities

- **eCad · SheetView** (9 cross-edges)
- **eCad · BoardCopper** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-75")
explore(operation:"context", task:"understand eCad +1 dirs · Netlist", format:"gcx")
relations(operation:"usages", target:{symbol:"eCad/Netlist.swift::Netlist.<init>"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
