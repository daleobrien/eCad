---
name: gortex-ecad-kicadimport
description: "Work in the eCad · KiCadImport area — 149 symbols across 5 files (92% cohesion)"
---

# eCad · KiCadImport

149 symbols | 5 files | 92% cohesion

## When to Use

Use this skill when working on files in:
- `eCad/Footprint.swift`
- `eCad/KiCadImport.swift`
- `eCad/Model.swift`
- `eCad/Primitive+Geometry.swift`
- `eCad/SheetView.swift`

## Key Files

| File | Symbols |
|------|---------|
| `eCad/Footprint.swift` | Pad, Footprint, Shape, center, r, ... |
| `eCad/KiCadImport.swift` | start, primitives, mirror, number, file, ... |
| `eCad/Model.swift` | radius, kind, field, pinType, number, ... |
| `eCad/Primitive+Geometry.swift` | template |
| `eCad/SheetView.swift` | place |

## Entry Points

- `eCad/KiCadImport.swift::KiCadImport.primitives_L202`

## Connected Communities

- **eCad · SheetView** (15 cross-edges)
- **eCad · LibraryViewController** (1 cross-edges)
- **eCad +1 dirs · PartInfo** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-71")
explore(operation:"context", task:"understand eCad · KiCadImport", format:"gcx")
relations(operation:"usages", target:{symbol:"eCad/KiCadImport.swift::KiCadImport.primitives_L202"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
