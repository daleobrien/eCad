---
name: gortex-ecad-partinspectorviewcontroller
description: "Work in the eCad · PartInspectorViewController area — 106 symbols across 3 files (90% cohesion)"
---

# eCad · PartInspectorViewController

106 symbols | 3 files | 90% cohesion

## When to Use

Use this skill when working on files in:
- `eCad/Model.swift`
- `eCad/PartInspectorViewController.swift`
- `eCad/Primitive+Geometry.swift`

## Key Files

| File | Symbols |
|------|---------|
| `eCad/Model.swift` | title, label, defaultName, pointsUp, title, ... |
| `eCad/PartInspectorViewController.swift` | netPart, datasheetButton, field, fieldsTable, index, ... |
| `eCad/Primitive+Geometry.swift` | setLabel, setPinNames, showsLabel |

## Entry Points

- `eCad/PartInspectorViewController.swift::PartInspectorViewController.loadView`

## Connected Communities

- **eCad · SheetView** (12 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-76")
explore(operation:"context", task:"understand eCad · PartInspectorViewController", format:"gcx")
relations(operation:"usages", target:{symbol:"eCad/PartInspectorViewController.swift::PartInspectorViewController.loadView"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
